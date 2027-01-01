//! Single local worker. Unlike provider jobs these requests exist only in memory.
//! The broker authenticates the editor before creating a Session. Never accept
//! an identity, file, prompt template, network destination or command from it.
use crate::{
    model::{self, Runtime},
    Db,
};
use hub_client::wire::id;
use hub_core::{catalog::APPS, Error};
use neural_help::Selection;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Error>;
const INVALID: Error = Error("INVALID_PARAMS");
const BUSY: Error = Error("HELP_BUSY");
const DENIED: Error = Error("GRANT_REQUIRED");
const UNAVAILABLE: Error = Error("HELP_UNAVAILABLE");
const TTL: Duration = Duration::from_secs(90);
const RETAIN: Duration = Duration::from_secs(30);

fn revision() -> String {
    let spec = model::manifest();
    format!("{}.{}", spec.sha256, spec.license_sha256)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Access {
    enabled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Revoke {
    editor: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Handle {
    id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Install {
    license_sha256: String,
    source: Source,
}
#[derive(PartialEq, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Source {
    Download,
    Studio,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    apps: Vec<String>,
    sha256: String,
}

fn decode<T: serde::de::DeserializeOwned>(p: Value) -> Result<T> {
    if !p.is_object() {
        return Err(INVALID);
    }
    serde_json::from_value(p).map_err(|_| INVALID)
}

struct Job {
    id: String,
    session: String,
    created: Instant,
    stop: Arc<AtomicBool>,
    phase: Phase,
}

enum Phase {
    Waiting(Selection),
    Running,
    Ready(usize),
    Cancelled,
    Failed,
}
impl Job {
    fn pending(&self) -> bool {
        matches!(self.phase, Phase::Waiting(_) | Phase::Running)
    }
    fn cancel(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.phase = Phase::Cancelled;
    }
}

#[derive(Copy, Clone, PartialEq)]
enum Task {
    Install(Source),
    Remove,
}
struct Admin {
    task: Task,
    stop: Arc<AtomicBool>,
}
#[derive(Default)]
struct State {
    // At most one live slot per enrolled editor, including its queued text.
    jobs: HashMap<String, Job>,
    driving: bool,
    admin: Option<Admin>,
    issue: Option<String>,
    damaged: bool,
}

impl State {
    fn expire(&mut self) {
        self.jobs.retain(|_, job| {
            let lifetime = if job.pending() { TTL } else { RETAIN };
            if job.created.elapsed() >= lifetime {
                job.cancel();
                false
            } else {
                true
            }
        });
    }
    fn forget(&mut self, app: &str) {
        if let Some(mut job) = self.jobs.remove(app) {
            job.cancel();
        }
    }
    fn revoke_all(&mut self) {
        for (_, mut job) in self.jobs.drain() {
            job.cancel()
        }
    }
}

#[derive(Clone)]
pub struct Service(Arc<Inner>);
struct Inner {
    db: Db,
    model: Runtime,
    state: Mutex<State>,
}
pub struct Session {
    service: Service,
    app: String,
    session: String,
}
impl Drop for Session {
    fn drop(&mut self) {
        let mut state = self.service.0.state.lock().unwrap();
        if state
            .jobs
            .get(&self.app)
            .is_some_and(|job| job.session == self.session)
        {
            state.forget(&self.app);
        }
    }
}
impl Session {
    pub async fn request(&self, method: String, params: Value) -> std::io::Result<Result<Value>> {
        let (service, app, session) =
            (self.service.clone(), self.app.clone(), self.session.clone());
        tokio::task::spawn_blocking(move || {
            if app == "manager" && method == "settings.set" {
                service.settings(&session, &params)
            } else {
                service.request(&app, &session, &method, params)
            }
        })
        .await
        .map_err(|_| hub_client::wire::invalid())
    }
}

impl Service {
    pub fn new(db: Db, model: Runtime) -> Self {
        Self(Arc::new(Inner {
            db,
            model,
            state: Mutex::default(),
        }))
    }
    pub fn session(&self, app: &str, session: &str) -> Session {
        Session {
            service: self.clone(),
            app: app.to_owned(),
            session: session.to_owned(),
        }
    }
    pub fn busy(&self) -> bool {
        self.0.state.lock().unwrap().driving
    }
    pub fn expire(&self) {
        self.0.state.lock().unwrap().expire()
    }
    pub fn shutdown(&self) {
        let mut state = self.0.state.lock().unwrap();
        state.revoke_all();
        if let Some(admin) = &state.admin {
            admin.stop.store(true, Ordering::Release)
        }
    }

    // Serialize the offline transition with admission. No model verification,
    // inference, copy or download ever holds the database or state mutex.
    pub fn settings(&self, sid: &str, params: &Value) -> Result<Value> {
        let state = self.0.state.lock().unwrap();
        let value = self
            .0
            .db
            .lock()
            .unwrap()
            .request("manager", sid, "settings.set", params)?
            .value;
        if value["offline"] == true {
            if let Some(admin) = state
                .admin
                .as_ref()
                .filter(|a| a.task == Task::Install(Source::Download))
            {
                admin.stop.store(true, Ordering::Release);
            }
        }
        Ok(value)
    }

    fn enabled(&self, app: &str) -> Result<bool> {
        self.0.db.lock().unwrap().help_enabled(app, &revision())
    }
    fn apps(&self) -> Result<Vec<String>> {
        let db = self.0.db.lock().unwrap();
        let mut enabled = vec![];
        for name in APPS {
            if db.help_enabled(name, &revision())? {
                enabled.push(name.to_owned())
            }
        }
        Ok(enabled)
    }
    fn status(&self, app: &str, state: &State) -> Result<Value> {
        let status = self.0.model.status();
        let enabled = self.enabled(app)?;
        let ready = status.unavailable.is_none()
            && status.installed
            && !state.damaged
            && state.admin.is_none();
        Ok(
            json!({"installed":status.installed,"ready":ready,"enabled":enabled,
            "available":status.unavailable.is_none(),"revision":revision(),
            "maxQuestionBytes":neural_help::MAX_QUESTION,"maxCandidates":neural_help::MAX_CANDIDATES}),
        )
    }
    fn request(&self, app: &str, sid: &str, method: &str, params: Value) -> Result<Value> {
        let mut state = self.0.state.lock().unwrap();
        state.expire();
        if app == "manager" {
            return self.manage(&mut state, method, params);
        }
        if !APPS.contains(&app) {
            return Err(Error("PEER_DENIED"));
        }
        match method {
            "help.status" => {
                decode::<Empty>(params)?;
                self.status(app, &state)
            }
            "help.access" => {
                let Access { enabled } = decode(params)?;
                if enabled && self.status(app, &state)?["ready"] != true {
                    return Err(UNAVAILABLE);
                }
                self.0
                    .db
                    .lock()
                    .unwrap()
                    .help_access(app, &revision(), enabled)?;
                if !enabled {
                    state.forget(app)
                }
                self.status(app, &state)
            }
            "help.select" => {
                if !self.enabled(app)? {
                    return Err(DENIED);
                }
                let input: Selection = decode(params)?;
                if !self.0.model.accepts(&input) {
                    return Err(INVALID);
                }
                if state.jobs.get(app).is_some_and(Job::pending) {
                    return Err(BUSY);
                }
                if self.status(app, &state)?["ready"] != true {
                    return Err(UNAVAILABLE);
                }
                let id = id();
                state.jobs.insert(
                    app.to_owned(),
                    Job {
                        id: id.clone(),
                        session: sid.to_owned(),
                        created: Instant::now(),
                        stop: Arc::default(),
                        phase: Phase::Waiting(input),
                    },
                );
                self.start(&mut state);
                Ok(json!({"id":id}))
            }
            "help.cancel" | "help.result" => {
                let handle: Handle = decode(params)?;
                if handle.id.len() != 32 || !handle.id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(INVALID);
                }
                let Some(job) = state
                    .jobs
                    .get_mut(app)
                    .filter(|job| job.session == sid && job.id == handle.id)
                else {
                    return Ok(json!({"state":"expired"}));
                };
                if method == "help.cancel" {
                    job.cancel()
                }
                Ok(match job.phase {
                    Phase::Waiting(_) | Phase::Running => json!({"state":"pending"}),
                    Phase::Cancelled => json!({"state":"cancelled"}),
                    Phase::Failed => json!({"state":"failed"}),
                    Phase::Ready(choice) => json!({"state":"ready","choice":choice}),
                })
            }
            _ => Err(Error("METHOD_NOT_FOUND")),
        }
    }

    fn manage(&self, state: &mut State, method: &str, params: Value) -> Result<Value> {
        let spec = model::manifest();
        match method {
            "help.info" => {
                decode::<Empty>(params)?;
                let mut value = json!(self.0.model.info());
                value["enabledApps"] = json!(self.apps()?);
                value["offline"] = json!(!self.0.db.lock().unwrap().online());
                value["studioCopy"] = json!(self.0.model.legacy_available());
                value["issue"] = json!(state.issue);
                value["operation"] = json!(state.admin.as_ref().map(|a| match a.task {
                    Task::Install(Source::Studio) => "copy",
                    Task::Install(Source::Download) => "download",
                    Task::Remove => "remove",
                }));
                Ok(value)
            }
            "help.install" => {
                let request: Install = decode(params)?;
                if request.license_sha256 != spec.license_sha256 {
                    return Err(Error("HELP_TERMS"));
                }
                let task = Task::Install(request.source);
                if let Some(active) = &state.admin {
                    if active.task == task && !active.stop.load(Ordering::Acquire) {
                        return Ok(json!({"started":true}));
                    }
                    return Err(BUSY);
                }
                let status = self.0.model.status();
                if status.unavailable.is_some() {
                    return Err(UNAVAILABLE);
                }
                if status.installed {
                    return Ok(json!({"installed":true}));
                }
                if request.source == Source::Download && !self.0.db.lock().unwrap().online() {
                    return Err(Error("OFFLINE"));
                }
                if request.source == Source::Studio && !self.0.model.legacy_available() {
                    return Err(UNAVAILABLE);
                }
                self.0.db.lock().unwrap().forget_help_access()?;
                state.admin = Some(Admin {
                    task,
                    stop: Arc::default(),
                });
                state.issue = None;
                self.start(state);
                Ok(json!({"started":true}))
            }
            "help.stop" => {
                decode::<Empty>(params)?;
                if let Some(admin) = state
                    .admin
                    .as_ref()
                    .filter(|a| matches!(a.task, Task::Install(_)))
                {
                    admin.stop.store(true, Ordering::Release)
                }
                Ok(json!({}))
            }
            "help.revoke" => {
                let Revoke { editor } = decode(params)?;
                self.0
                    .db
                    .lock()
                    .unwrap()
                    .help_access(&editor, &revision(), false)?;
                state.forget(&editor);
                Ok(json!({}))
            }
            "help.remove" => {
                let mut request: Remove = decode(params)?;
                if state.admin.is_some() {
                    return Err(BUSY);
                }
                let mut active = self.apps()?;
                request.apps.sort();
                active.sort();
                if request.sha256 != spec.sha256 || request.apps != active {
                    return Err(Error("HELP_RECONFIRM"));
                }
                self.0.db.lock().unwrap().forget_help_access()?;
                state.revoke_all();
                state.admin = Some(Admin {
                    task: Task::Remove,
                    stop: Arc::default(),
                });
                state.issue = None;
                self.start(state);
                Ok(json!({"started":true}))
            }
            _ => Err(Error("METHOD_NOT_FOUND")),
        }
    }

    fn start(&self, state: &mut State) {
        if state.driving {
            return;
        }
        state.driving = true;
        let service = self.clone();
        std::thread::spawn(move || service.drive());
    }

    fn drive(&self) {
        loop {
            let mut state = self.0.state.lock().unwrap();
            state.expire();
            if let Some(task) = &state.admin {
                let op = task.task;
                let stop = task.stop.clone();
                drop(state);
                let result = match op {
                    Task::Remove => self.0.model.remove(),
                    Task::Install(source) => self.0.model.install(
                        &model::manifest().license_sha256,
                        source == Source::Studio,
                        stop,
                    ),
                };
                let mut state = self.0.state.lock().unwrap();
                state.admin = None;
                if result.is_ok() {
                    state.damaged = false
                }
                state.issue = result.err().filter(|s| s != model::CANCELLED);
                continue;
            }
            let Some((app, job)) = state
                .jobs
                .iter_mut()
                .filter(|(_, job)| matches!(job.phase, Phase::Waiting(_)))
                .min_by_key(|(_, job)| job.created)
            else {
                state.driving = false;
                return;
            };
            let (app, handle, stop) = (app.clone(), job.id.clone(), job.stop.clone());
            let Phase::Waiting(input) = std::mem::replace(&mut job.phase, Phase::Running) else {
                unreachable!()
            };
            drop(state);
            let result = self.0.model.complete(&input, stop);
            let mut state = self.0.state.lock().unwrap();
            state.expire();
            if result.as_ref().err().map(String::as_str) == Some(model::INVALID) {
                state.damaged = true;
                state.issue = Some(model::INVALID.into());
                state.revoke_all();
            }
            if let Some(job) = state
                .jobs
                .get_mut(&app)
                .filter(|j| j.id == handle && matches!(j.phase, Phase::Running))
            {
                job.created = Instant::now();
                job.phase = match result {
                    Ok(choice) => Phase::Ready(choice),
                    Err(_) => Phase::Failed,
                };
            }
        }
    }
}

#[cfg(test)]
mod tests;
