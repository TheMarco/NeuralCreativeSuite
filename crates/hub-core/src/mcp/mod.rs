//! The native manager owns one DirectorySession per authenticated IPC session.
//! No editor or renderer gets a general MCP proxy. No raw response enters SQLite.
mod agent;
pub(crate) use agent::AgentDirectory;
mod creative;
mod dreamina;
mod gateway;
mod local;
mod media;
mod net;
mod oauth;
mod pricing;
mod profiles;
mod protocol;
mod releases;
mod saved;
pub use releases::MacDownload;
pub use saved::drain_renewal;
#[cfg(test)]
mod tests;
use super::*;
use net::{Credential, Http};
use profiles::Profile;
use protocol::{notification, probe_error, Directory, Transport, MODERN};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::mpsc, task::JoinHandle, time::timeout};
use url::Url;
use zeroize::Zeroizing;

type Db = Arc<Mutex<Hub>>;
const MISSING: Error = Error("CONNECTION_EXPIRED");
const BAD: Error = Error("INVALID_PARAMS");
const OFFLINE: Error = Error("OFFLINE");
#[derive(Clone)]
struct Policy(Db);
impl Policy {
    fn check(&self) -> Result<()> {
        if self.0.lock().map_err(|_| OFFLINE)?.online() {
            Ok(())
        } else {
            Err(OFFLINE)
        }
    }
}

/// Fetch public Mac release metadata under the same network policy as the
/// directory. Never accept a destination, headers or device details from IPC.
/// The manager validates compatibility and constructs repository links itself.
pub async fn mac_updates(db: Db, app: &str, params: &Value) -> Result<Value> {
    let index = update_index(
        db,
        app,
        params,
        "https://themarco.github.io/NeuralCreativeSuite/macos-updates.json",
    )
    .await?;
    if cfg!(target_os = "macos") && !cfg!(debug_assertions) {
        releases::validate_index(&index)?;
    }
    Ok(index)
}

const DESKTOP_INDEX: &str = "https://themarco.github.io/NeuralCreativeSuite/desktop-updates.json";

/// Windows and Linux have a separate, compact signed notice list. The native
/// manager verifies the kit key and installed receipts before exposing offers.
pub async fn desktop_updates(db: Db, app: &str, params: &Value) -> Result<Value> {
    update_index(db, app, params, DESKTOP_INDEX).await
}

async fn update_index(db: Db, app: &str, params: &Value, url: &'static str) -> Result<Value> {
    if app != "manager" {
        return Err(Error("PEER_DENIED"));
    }
    keys(params, &[])?;
    let policy = Policy(db);
    policy.check()?;
    let endpoint = net::address(url, false)?;
    // The SDK allows ten seconds for the entire round trip, including DNS.
    timeout(Duration::from_secs(8), async {
        let client = net::client(&endpoint, false).await?;
        policy.check()?;
        let response = client
            .get(endpoint)
            .send()
            .await
            .map_err(net::network_error)?;
        if response.status() == reqwest::StatusCode::NOT_FOUND
            && url == DESKTOP_INDEX
            && hub_client::platform::testing_kit()
        {
            policy.check()?;
            return Err(Error("NO_PUBLISHED_LIST"));
        }
        if response.status() != reqwest::StatusCode::OK
            || !net::mime(&response).eq_ignore_ascii_case("application/json")
        {
            return Err(Error("UNREACHABLE"));
        }
        let data = net::bounded(response, 32_768).await?;
        policy.check()?;
        hub_client::wire::parse(&data).map_err(|_| Error("INVALID_RESPONSE"))
    })
    .await
    .map_err(|_| Error("UNREACHABLE"))?
}

enum Phase {
    Review {
        resource: String,
        issuer: String,
        login: String,
        scopes: String,
    },
    Checking,
    Register {
        document: Value,
        cimd: bool,
    },
    Browser(Option<Url>),
}
struct Progress {
    phase: Arc<Mutex<Phase>>,
    client: mpsc::Receiver<String>,
}
impl Progress {
    fn stage(&self, phase: Phase) {
        *self.phase.lock().unwrap() = phase
    }
}

#[derive(Clone)]
struct Config {
    profile: Profile,
    label: String,
    mode: String,
    endpoint: Option<Url>,
    local: bool,
    program: Option<local::Program>,
    credential: Option<Credential>,
    expires: Option<i64>,
    manual: bool,
    remember: bool,
    trust_reads: bool,
    refresh: Option<oauth::RefreshGrant>,
}
impl Config {
    fn parse(mut v: Value) -> Result<Self> {
        let secret = match v.as_object_mut().ok_or(BAD)?.remove("secret") {
            Some(Value::String(s)) => Zeroizing::new(s),
            None => Zeroizing::new(String::new()),
            _ => return Err(BAD),
        };
        keys(
            &v,
            &[
                "provider",
                "mode",
                "label",
                "address",
                "local",
                "path",
                "args",
                "digest",
                "manual",
                "remember",
                "trustRoutineReads",
            ],
        )?;
        let p = Profile::reviewed(field(&v, "provider")?)?;
        let mode = field(&v, "mode")?;
        if !p.modes.contains(&mode) {
            return Err(BAD);
        }
        let label = v["label"].as_str().unwrap_or(p.name).trim();
        if label.is_empty()
            || label.chars().count() > 60
            || label.chars().any(|x| {
                x.is_control() || matches!(x,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return Err(Error("INVALID_LABEL"));
        }
        let local = v["local"] == true;
        let manual = v["manual"] == true;
        let (endpoint, program) = match p.id {
            "audio.tts-local" | "custom.stdio" => {
                if !local || v.get("address").is_some() {
                    return Err(Error("LOCAL_APPROVAL"));
                }
                let program = local::Program::parse(&v)?;
                if program.digest.len() != 64
                    || !program.digest.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err(Error("LOCAL_APPROVAL"));
                }
                (None, Some(program))
            }
            "custom.http" | "chroma.comfyui-local" => {
                if p.id == "chroma.comfyui-local" && !local {
                    return Err(Error("LOCAL_APPROVAL"));
                }
                let addr = net::address(v["address"].as_str().ok_or(BAD)?, local)?;
                // The built-in Dreamina route owns pricing and render approval.
                // Re-adding the same host as a custom provider must not strip those safeguards.
                if addr.host_str().is_some_and(|h| {
                    matches!(h.trim_end_matches('.'), "www.dreamina.com" | "dreamina.com")
                }) {
                    return Err(Error("USE_DREAMINA_PROFILE"));
                }
                if local && mode != "none" {
                    return Err(Error("LOCAL_APPROVAL"));
                }
                (Some(addr), None)
            }
            _ => {
                if local || v.get("address").is_some() || v.get("path").is_some() {
                    return Err(BAD);
                }
                (Some(net::address(p.address, false)?), None)
            }
        };
        let trust_reads = v["trustRoutineReads"] == true;
        if trust_reads && !matches!(p.id, "custom.http" | "chroma.comfyui-local") {
            return Err(BAD);
        }
        let remember = v["remember"] == true;
        if remember && (local || !matches!(mode, "oauth" | "token" | "key")) {
            return Err(BAD);
        }
        let credential = match mode {
            "key" if p.id == "chroma.scenario" => {
                use base64::{engine::general_purpose::STANDARD, Engine};
                if secret.len() > 12_288
                    || !secret.split_once(':').is_some_and(|(key, value)| {
                        Credential::valid_part(key) && Credential::valid_part(value)
                    })
                {
                    return Err(Error("INVALID_KEY"));
                }
                let encoded = Zeroizing::new(STANDARD.encode(secret.as_bytes()));
                Some(Credential::new("authorization", "Basic ", &encoded)?)
            }
            "key" => {
                let (name, prefix) = p.header.ok_or(BAD)?;
                Some(Credential::new(name, prefix, &secret)?)
            }
            "token" => Some(Credential::new("authorization", "Bearer ", &secret)?),
            _ if secret.is_empty() => None,
            _ => return Err(BAD),
        };
        Ok(Self {
            label: label.to_owned(),
            mode: mode.to_owned(),
            endpoint,
            program,
            local,
            manual,
            remember,
            trust_reads,
            refresh: None,
            credential,
            expires: None,
            profile: p,
        })
    }
    async fn verify(mut self, mut progress: Option<Progress>, policy: Policy) -> Result<Account> {
        policy.check()?;
        let mut t = if let Some(program) = self.program.clone() {
            Transport::Program(Box::new(local::Local::launch(program, &policy).await?))
        } else {
            let url = self.endpoint.clone().ok_or(BAD)?;
            if self.mode == "oauth" && self.credential.is_none() {
                let (key, until, refresh) = oauth::sign_in(
                    &self.profile,
                    &url,
                    self.manual,
                    self.remember,
                    progress.as_mut().ok_or(Error("AUTH_REQUIRED"))?,
                    &policy,
                )
                .await?;
                self.credential = Some(key);
                self.expires = Some(until);
                self.refresh = refresh;
            }
            Transport::Web(Box::new(
                Http::new(url, self.local, self.credential.clone(), policy.clone()).await?,
            ))
        };
        let directory = timeout(Duration::from_secs(40), t.directory(self.profile.id))
            .await
            .map_err(|_| Error("PROVIDER_TIMEOUT"))??;
        policy.check()?;
        Ok(Account {
            config: self,
            directory,
            at: now(),
            failure: None,
            revision: None,
            next_attempt: 0,
            followup: saved::Followup::Idle,
        })
    }
}
struct Account {
    config: Config,
    directory: Directory,
    at: i64,
    failure: Option<Error>,
    revision: Option<String>,
    next_attempt: i64,
    followup: saved::Followup,
}
impl Account {
    fn summary(&self, id: &str) -> Value {
        let c = &self.config;
        let host = c.endpoint.as_ref().map(Url::authority);
        let expired = c.expires.is_some_and(|t| t <= now());
        json!({"id":id,"provider":c.profile.id,"label":c.label,"verified":self.at,
            "mode":c.mode,"host":host,"revision":self.directory.revision,"legacy":self.directory.legacy_sse,
            "editorTools":self.counts(),"count":self.directory.names.len(),"local":c.local,"expires":c.expires,"expired":expired,
            "remembered":self.revision.is_some(),"trustRoutineReads":c.trust_reads,"saveFailed":c.remember && self.revision.is_none(),
            "renewable":c.refresh.is_some(),"error":self.failure.map(|e|e.0)})
    }
}
struct Pending {
    id: String,
    account: String,
    previous: Option<String>,
    recheck: bool,
    task: Option<JoinHandle<Result<Account>>>,
    phase: Arc<Mutex<Phase>>,
    sender: mpsc::Sender<String>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort()
        }
    }
}
#[derive(Default)]
pub struct DirectorySession {
    lifetime: Arc<tokio::sync::Notify>,
    accounts: BTreeMap<String, Account>,
    pending: Option<Pending>,
    saved: saved::Session,
}
impl DirectorySession {
    pub fn snapshot(&mut self, value: &mut Value) -> Result<()> {
        if value["offline"] == true {
            self.pending = None;
        }
        let mut rows = Vec::new();
        for (id, account) in &mut self.accounts {
            if account.config.expires.is_some_and(|t| t <= now()) {
                account.config.credential = None;
            }
            let info = account.summary(id);
            if let Some(cards) = value.get_mut("catalog").and_then(Value::as_array_mut) {
                let provider = account.config.profile.id;
                // Known providers are discovery suggestions. The live directory
                // can extend them, including for previously unknown servers.
                if !cards.iter().any(|c| c["id"] == provider) {
                    cards.push(json!({"id":provider,"name":account.config.profile.name,"apps":[],"category":"custom","description":"Connected MCP server","offline":false,"operations":[],"status":"unverified"}));
                }
                if let Some(card) = cards.iter_mut().find(|c| c["id"] == provider) {
                    if let Some(apps) = card["apps"].as_array_mut() {
                        for app in catalog::APPS {
                            if info["editorTools"][app].as_u64().unwrap_or(0) > 0
                                && !apps.iter().any(|v| v == app)
                            {
                                apps.push(json!(app));
                            }
                        }
                    }
                }
            }
            rows.push(info);
        }
        value["servers"] = Value::Array(rows);
        value["profiles"] = profiles::definitions()?;
        Ok(())
    }
    fn start(&mut self, config: Config, account: String, policy: Policy) -> Result<Value> {
        if self.pending.is_some() || self.saved.checking(&account) {
            return Err(Error("CONNECTION_BUSY"));
        }
        if !self.accounts.contains_key(&account) && self.accounts.len() >= 32 {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        policy.check()?;
        let phase = Arc::new(Mutex::new(Phase::Checking));
        let (sender, client) = mpsc::channel(1);
        let progress = Progress {
            phase: phase.clone(),
            client,
        };
        let task = tokio::spawn(async move {
            let guard = policy.clone();
            tokio::select! {
                v=timeout(Duration::from_secs(850),config.verify(Some(progress),policy))=>v.map_err(|_|Error("PROVIDER_TIMEOUT"))?,
                e=async{loop{
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    if let Err(e)=guard.check(){break e}
                }}=>Err(e)
            }
        });
        let tag = id();
        let v = json!({"attempt":tag});
        self.pending = Some(Pending {
            id: tag,
            previous: self.accounts.get(&account).and_then(|a| a.revision.clone()),
            recheck: false,
            account,
            task: Some(task),
            phase,
            sender,
        });
        Ok(v)
    }
    fn current(&self, p: &Value) -> Result<&Pending> {
        let attempt = field(p, "attempt")?;
        self.pending
            .as_ref()
            .filter(|t| t.id == attempt)
            .ok_or(MISSING)
    }
    async fn progress(&mut self, db: Db, p: &Value, poll_only: bool) -> Result<Value> {
        let pending = self.current(p)?;
        if !pending.task.as_ref().is_some_and(JoinHandle::is_finished) {
            let mut phase = pending.phase.lock().unwrap();
            return Ok(match &mut *phase {
                Phase::Review {
                    resource,
                    issuer,
                    login,
                    scopes,
                } => {
                    json!({"phase":"review","resource":resource,"issuer":issuer,"login":login,"scopes":scopes})
                }
                Phase::Checking => json!({"phase":"checking"}),
                Phase::Register { document, cimd } => {
                    json!({"phase":"registration","registration":document,"cimd":cimd})
                }
                Phase::Browser(url) => {
                    json!({"phase":"browser","authorize":url.take().map(String::from)})
                }
            });
        }
        // A desktop poll can race a Cancel click. Leave the completed task
        // (including its provisional credential) owned by the pending attempt
        // until the manager confirms the dialog is still active.
        if poll_only {
            return Ok(json!({"phase":"ready"}));
        }
        let mut pending = self.pending.take().ok_or(MISSING)?;
        let result = pending
            .task
            .take()
            .ok_or(MISSING)?
            .await
            .map_err(|_| Error("PROVIDER_ERROR"))?;
        match result {
            Ok(mut account) => {
                Policy(db.clone()).check()?;
                if account.config.profile.id == "google.design" {
                    db.lock().unwrap().google_enabled(true)?
                }
                self.finish_save(&db, &pending, &mut account).await?;
                let summary = account.summary(&pending.account);
                if !pending.recheck && self.accounts.contains_key(&pending.account) {
                    db.lock()
                        .map_err(|_| OFFLINE)?
                        .cancel_media(&pending.account)?;
                }
                self.accounts.insert(pending.account.clone(), account);
                Ok(json!({"phase":"connected","account":summary}))
            }
            Err(e) => {
                if let Some(a) = self.accounts.get_mut(&pending.account) {
                    if pending.recheck && e == Error("AUTH_REQUIRED") && a.config.refresh.is_some()
                    {
                        a.followup = saved::Followup::Renew;
                        a.next_attempt = 0;
                    }
                    a.failure = Some(e)
                }
                Err(e)
            }
        }
    }

    /// Only called for a manager peer after the broker verifies the executable.
    pub async fn request(&mut self, db: Db, method: &str, p: Value) -> Result<Value> {
        let result = self.manager_request(db.clone(), method, p).await;
        if result.is_ok()
            && matches!(
                method,
                "servers.poll" | "servers.disconnect" | "servers.recheck" | "servers.progress"
            )
        {
            self.publish(&db)?;
        }
        result
    }
    async fn manager_request(&mut self, db: Db, method: &str, p: Value) -> Result<Value> {
        match method {
            "servers.forgetUnavailable" => {
                self.saved
                    .forget_unavailable(&db, field(&p, "confirmation")?)?;
                Ok(json!({}))
            }
            "servers.inspect" => {
                keys(&p, &["path", "args"])?;
                let program = local::Program::parse(&p)?;
                tokio::task::spawn_blocking(move || local::inspect(program))
                    .await
                    .map_err(|_| BAD)?
            }
            "servers.start" => {
                let mut args = p;
                let replace = args.as_object_mut().ok_or(BAD)?.remove("replaceAccount");
                if args["provider"] == "custom.http" && args.get("address").is_none() {
                    let existing = replace
                        .as_ref()
                        .and_then(Value::as_str)
                        .and_then(|id| self.accounts.get(id))
                        .ok_or(BAD)?;
                    args["address"] = json!(existing.config.endpoint.as_ref().ok_or(BAD)?.as_str());
                }
                let c = Config::parse(args)?;
                // An explicit reconnect updates only this session's selected
                // account. A cancelled or failed check retains the prior list.
                let account = if let Some(previous) = replace {
                    let previous = previous.as_str().ok_or(BAD)?;
                    let account = self.accounts.get(previous).ok_or(MISSING)?;
                    if account.config.profile.id != c.profile.id {
                        return Err(BAD);
                    }
                    previous.to_owned()
                } else if c.profile.id == "google.design" {
                    String::from("google.design")
                } else {
                    id()
                };
                self.start(c, account, Policy(db))
            }
            "servers.poll" | "servers.progress" => {
                self.progress(db, &p, method == "servers.poll").await
            }
            "servers.approve" => {
                let pending = self.current(&p)?;
                let mut phase = pending.phase.lock().unwrap();
                let Phase::Review {
                    resource,
                    issuer,
                    login,
                    scopes,
                } = &*phase
                else {
                    return Err(MISSING);
                };
                if p["resource"] != *resource
                    || p["issuer"] != *issuer
                    || p["login"] != *login
                    || p["scopes"] != *scopes
                {
                    return Err(BAD);
                }
                pending
                    .sender
                    .try_send("approved".into())
                    .map_err(|_| BAD)?;
                *phase = Phase::Checking;
                Ok(json!({}))
            }
            "servers.register" => {
                let pending = self.current(&p)?;
                let mut phase = pending.phase.lock().unwrap();
                if !matches!(*phase, Phase::Register { .. }) {
                    return Err(MISSING);
                }
                let client = p["client"]
                    .as_str()
                    .filter(|c| !c.is_empty() && c.len() <= 1024)
                    .ok_or(BAD)?;
                pending.sender.try_send(client.into()).map_err(|_| BAD)?;
                *phase = Phase::Checking;
                Ok(json!({}))
            }
            "servers.cancel" => {
                self.current(&p)?;
                self.pending = None;
                Ok(json!({}))
            }
            "servers.actions" => self.actions(db, &p),
            "servers.diagnostics" => self.diagnostics(db, &p),
            "servers.quote" => self.request_quote(db, &p),
            "servers.create" => self.create(db, &p),
            "servers.tools" => {
                let account = field(&p, "account")?;
                let a = self.accounts.get(account).ok_or(MISSING)?;
                let mut info = a.summary(account);
                info["checking"] = json!(self.saved.checking(account));
                let mut matches = BTreeMap::<&str, Vec<&str>>::new();
                for action in &a.directory.actions {
                    let roles = matches.entry(&action.name).or_default();
                    for app in action.op.apps {
                        if !roles.contains(app) {
                            roles.push(app);
                        }
                    }
                }
                Ok(json!({"account":info,"tools":a.directory.names,"matches":matches}))
            }
            "servers.recheck" => {
                let account = field(&p, "account")?;
                let c = self.accounts.get(account).ok_or(MISSING)?.config.clone();
                if c.local {
                    return Err(Error("LOCAL_APPROVAL"));
                }
                if c.expires.is_some_and(|t| t <= now()) {
                    if let Some(a) = self
                        .accounts
                        .get_mut(account)
                        .filter(|a| a.config.refresh.is_some())
                    {
                        a.followup = saved::Followup::Renew;
                        a.next_attempt = 0;
                    }
                    return Err(Error("AUTH_REQUIRED"));
                }
                let v = self.start(c, account.into(), Policy(db))?;
                self.pending.as_mut().ok_or(MISSING)?.recheck = true;
                Ok(v)
            }
            "servers.disconnect" => {
                let account = field(&p, "account")?;
                if self.pending.as_ref().is_some_and(|x| x.account == account) {
                    self.pending = None;
                }
                if account == "google.design" {
                    db.lock().unwrap().google_enabled(false)?
                } else if !self.accounts.contains_key(account) {
                    return Err(MISSING);
                }
                db.lock().map_err(|_| OFFLINE)?.cancel_media(account)?;
                self.forget(&db, account)?;
                self.accounts.remove(account);
                Ok(json!({}))
            }
            _ => Err(Error("METHOD_NOT_FOUND")),
        }
    }
}

impl Hub {
    // Google needs no account. Disconnect is a durable opt-out across all three
    // operations. Drop previous "always" consent, but never re-enable a denied app.
    fn google_enabled(&mut self, enabled: bool) -> Result<()> {
        for op in catalog::OPS
            .iter()
            .filter(|op| op.provider == "google.design")
        {
            self.local(op)?;
        }
        let tx = self.db.transaction()?;
        if enabled {
            tx.execute("UPDATE connections SET state='ready',epoch=epoch+1 WHERE profile='user' AND definition='google.design' AND state='disabled'",[])?;
        } else {
            tx.execute("UPDATE connections SET state='disabled',epoch=epoch+1 WHERE profile='user' AND definition='google.design' AND state='ready'",[])?;
            tx.execute("UPDATE grants SET epoch=epoch+1,policy_ref=CASE WHEN policy_ref='always' THEN 'ask' ELSE policy_ref END WHERE profile='user' AND connection IN (SELECT id FROM connections WHERE profile='user' AND definition='google.design')",[])?;
            tx.execute("UPDATE jobs SET status='cancelled',revision=revision+1,updated_ms=? WHERE status IN ('queued','dispatching') AND connection IN (SELECT id FROM connections WHERE profile='user' AND definition='google.design')",[now()])?;
            tx.execute("UPDATE offers SET state='cancelled' WHERE state IN ('ready','queued') AND job IN (SELECT id FROM jobs WHERE connection IN (SELECT id FROM connections WHERE profile='user' AND definition='google.design'))",[])?;
        }
        tx.commit()?;
        if !enabled {
            self.plans.retain(|_, p| p.op.provider != "google.design");
        }
        Ok(())
    }
}
