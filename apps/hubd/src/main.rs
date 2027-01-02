#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod help;
mod model;
use hub_client::{
    platform::{self, Registry},
    wire::{self, id, invalid, Request},
};
use hub_core::{catalog, Error, Hub, Work};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::Semaphore,
    time::timeout,
};
type Db = Arc<Mutex<Hub>>;
#[cfg(target_os = "macos")]
mod mac_update;
struct Server {
    db: Db,
    help: help::Service,
    root: PathBuf,
    registry: Registry,
    global: Semaphore,
    local: HashMap<String, Semaphore>,
}
impl Server {
    // An editor can be installed after Hub has started. Load an atomic snapshot
    // on each new connection, keeping the running Hub's own identities fixed.
    // Registry::load also enforces the release signature outside development.
    fn registrations(&self) -> io::Result<Registry> {
        let current = Registry::load(&self.root)?;
        for role in ["broker", "manager", "help-runtime"] {
            if !current.builds.iter().filter(|b| b.role == role).eq(self
                .registry
                .builds
                .iter()
                .filter(|b| b.role == role))
            {
                return Err(platform::denied());
            }
        }
        Ok(current)
    }
    async fn schedule(self: Arc<Self>, w: Work) {
        let Ok(_local) = self.local[w.op.provider].acquire().await else {
            return;
        };
        let Ok(_global) = self.global.acquire().await else {
            return;
        };
        let db = self.db.clone();
        let backup = w.clone();
        let result = tokio::task::spawn_blocking(move || {
            db.lock().unwrap().dispatch(&w)?;
            let product = if w.op.local() {
                catalog::execute(w.op, &w.args)
            } else {
                tokio::runtime::Handle::current().block_on(hub_core::google::execute(
                    w.op.id,
                    &w.args,
                    || db.lock().unwrap().permitted(&w),
                ))
            };
            let mut hub = db.lock().unwrap();
            hub.finish(&w, product)
        })
        .await;
        if !matches!(result, Ok(Ok(()))) {
            for _ in 0..3 {
                if self.db.lock().unwrap().fail_local(&backup).is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
    async fn session<S: AsyncRead + AsyncWrite + Unpin>(
        self_arc: &Arc<Self>,
        mut s: S,
        peer: platform::Build,
    ) -> io::Result<()> {
        let this = self_arc;
        let app = peer.role.as_str();
        let session = id();
        let help = self_arc.help.session(app, &session);
        let mut ids = HashSet::new();
        let mut hello = false;
        let mut directory = hub_core::mcp::DirectorySession::default();
        let mut download = hub_core::mcp::MacDownload::default();
        loop {
            let v = {
                // Keep the same read future and deadline across wakeups. A
                // partially read IPC frame must never be dropped and restarted.
                let frame = timeout(
                    Duration::from_secs(if hello { 315 } else { 5 }),
                    wire::read(&mut s),
                );
                tokio::pin!(frame);
                loop {
                    tokio::select! {
                        result = &mut frame => break result??,
                        _ = directory.automatic_requested(), if hello && app == "manager" => {
                            directory.process_automatic(this.db.clone()).map_err(|_| invalid())?;
                        }
                    }
                }
            };
            let req = match serde_json::from_value::<Request>(v) {
                Ok(r) => r,
                Err(_) => {
                    wire::write(
                        &mut s,
                        &json!({"jsonrpc":"2.0","id":null,"error":wire::error("INVALID_REQUEST")}),
                    )
                    .await?;
                    return Ok(());
                }
            };
            if req.jsonrpc != "2.0"
                || req.id.is_empty()
                || req.id.len() > 96
                || ids.len() >= 65536
                || !ids.insert(req.id.clone())
            {
                return Err(invalid());
            }
            let p = &req.params;
            let result: Result<Value, Error> = if !hello {
                if req.method != "session.hello"
                    || p["build"] != peer.version
                    || p.get("appId").is_some()
                    || p.get("profileId").is_some()
                    || !p["versions"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|x| x == wire::VERSION))
                {
                    Err(Error("VERSION_MISMATCH"))
                } else {
                    hello = true;
                    Ok(
                        json!({"session":session,"version":wire::VERSION,"features":["composer","stream","events","help.select.v1"],"app":app}),
                    )
                }
            } else if req.method.starts_with("help.")
                || (app == "manager" && req.method == "settings.set")
            {
                help.request(req.method, req.params).await?
            } else if req.method == "updates.check" {
                hub_core::mcp::mac_updates(this.db.clone(), app, p).await
            } else if req.method == "updates.desktop" && cfg!(any(windows, target_os = "linux")) {
                hub_core::mcp::desktop_updates(this.db.clone(), app, p).await
            } else if req.method.starts_with("updates.") {
                download
                    .request(this.db.clone(), app, &this.root, &req.method, p)
                    .await
            } else if req.method == "editors.locate" && app == "manager" {
                // Native UI only. The caller may select an enrolled editor role,
                // never a path, launch option, project, command or custom scheme.
                let editor = p["editor"].as_str().unwrap_or_default().to_owned();
                let server = this.clone();
                tokio::task::spawn_blocking(move || {
                    if !catalog::APPS.contains(&editor.as_str()) {
                        return Err(Error("PEER_DENIED"));
                    }
                    let registry = server.registrations().map_err(|_| Error("PEER_DENIED"))?;
                    let registered = registry
                        .builds
                        .iter()
                        .find(|b| b.role == editor)
                        .ok_or(Error("EDITOR_MISSING"))?;
                    let build = registry
                        .identify(&registered.path)
                        .map_err(|_| Error("EDITOR_CHANGED"))?;
                    if build.role != editor {
                        return Err(Error("PEER_DENIED"));
                    }
                    Ok(json!({"binary":build.path}))
                })
                .await
                .map_err(|_| invalid())?
            } else if req.method.starts_with("servers.") && app == "manager" {
                directory
                    .request(this.db.clone(), &req.method, req.params)
                    .await
            } else if req.method == "transfer.read" {
                let t = p["ticket"].as_str().ok_or_else(invalid)?;
                let sid = p["session"].as_str().ok_or_else(invalid)?;
                let (file, asset) = this
                    .db
                    .lock()
                    .unwrap()
                    .redeem(app, sid, t)
                    .map_err(|_| invalid())?;
                let mut file = tokio::fs::File::from_std(file);
                let mut buf = vec![0; wire::CHUNK];
                let mut pos = 0;
                loop {
                    let n = file.read(&mut buf).await?;
                    if !this.db.lock().unwrap().can_read(app, &asset) {
                        return Err(invalid());
                    }
                    timeout(Duration::from_secs(10), async {
                        s.write_u64(pos).await?;
                        s.write_u32(n as u32).await?;
                        s.write_all(&buf[..n]).await
                    })
                    .await??;
                    if n == 0 {
                        return Ok(());
                    }
                    pos += n as u64;
                }
            } else if req.method == "manager.open" && app != "manager" {
                let route = this.db.lock().unwrap().navigate(app, p);
                route.and_then(|_| {
                    this.registry
                        .launch("manager")
                        .map(|_| json!({"opened":true}))
                        .map_err(|_| Error("HUB_UNAVAILABLE"))
                })
            } else {
                let db = this.db.clone();
                let who = app.to_string();
                let sid = session.clone();
                let extras = app == "manager" && req.method == "state.snapshot";
                let method = req.method;
                let params = req.params;
                match tokio::task::spawn_blocking(move || {
                    db.lock().unwrap().request(&who, &sid, &method, &params)
                })
                .await
                .map_err(|_| invalid())?
                {
                    Ok(reply) => {
                        if let Some(w) = reply.work {
                            tokio::spawn(this.clone().schedule(w));
                        }
                        let mut value = reply.value;
                        if extras {
                            directory
                                .maintain(this.db.clone(), &mut value)
                                .await
                                .map(|()| value)
                        } else {
                            Ok(value)
                        }
                    }
                    Err(e) => Err(e),
                }
            };
            let mut v = json!({"jsonrpc":"2.0","id":req.id});
            match result {
                Ok(value) => v["result"] = value,
                Err(e) => v["error"] = wire::error(e.0),
            }
            timeout(Duration::from_secs(10), wire::write(&mut s, &v)).await??;
            if !hello {
                return Ok(());
            }
        }
    }
}
fn lock(root: &Path) -> io::Result<fs::File> {
    let path = root.join("owner.lock");
    if path.is_symlink() {
        return Err(invalid());
    }
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    f.try_lock().map_err(io::Error::from)?;
    Ok(f)
}
#[tokio::main(worker_threads = 4)]
async fn main() -> io::Result<()> {
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077);
    }
    let root = platform::root()?;
    let _guard = lock(&root)?;
    #[cfg(target_os = "macos")]
    let update = mac_update::Guard::acquire(&root)?;
    let reg = Registry::load(&root)?;
    if reg
        .identify(&std::env::current_exe()?.canonicalize()?)?
        .role
        != "broker"
    {
        return Err(platform::denied());
    }
    let socket = platform::endpoint(&root)?;
    #[cfg(unix)]
    let listener = {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        if let Ok(m) = socket.symlink_metadata() {
            if !m.file_type().is_socket()
                || m.uid() != unsafe { libc::geteuid() }
                || tokio::net::UnixStream::connect(&socket).await.is_ok()
            {
                return Err(platform::denied());
            }
            fs::remove_file(&socket)?;
        }
        tokio::net::UnixListener::bind(&socket)?
    };
    #[cfg(windows)]
    let mut listener = platform::pipe(&socket, true)?;
    let db = Arc::new(Mutex::new(Hub::open(&root).map_err(|_| invalid())?));
    let help = help::Service::new(db.clone(), model::Runtime::new(&root, &reg));
    let server = Arc::new(Server {
        root: root.clone(),
        registry: reg,
        db,
        help,
        global: Semaphore::new(4),
        local: catalog::OPS
            .iter()
            .map(|op| (op.provider.to_string(), Semaphore::new(2)))
            .collect(),
    });
    let slots = Arc::new(Semaphore::new(64));
    let mut idle = std::time::Instant::now();
    let mut idle_tick = tokio::time::interval(Duration::from_secs(1));
    let mut cleanup = tokio::time::interval(Duration::from_secs(60));
    loop {
        #[cfg(unix)]
        let accept = async { listener.accept().await.map(|(s, _)| s) };
        #[cfg(windows)]
        let accept = async {
            listener.connect().await?;
            Ok::<_, io::Error>(std::mem::replace(
                &mut listener,
                platform::pipe(&socket, false)?,
            ))
        };
        tokio::select! {
        _=tokio::signal::ctrl_c()=>break,
        _=cleanup.tick()=>{server.help.expire();let _=server.db.lock().unwrap().prune();},
        _=idle_tick.tick()=>{
            if slots.available_permits()!=64 || server.help.busy() || server.db.lock().unwrap().busy() {
                idle=std::time::Instant::now()
            } else {
                #[cfg(any(target_os="linux",windows))]
                if platform::desktop::update_requested(&root) {break;}
                #[cfg(target_os="macos")]
                if update.requested() {break;}
                if idle.elapsed().as_secs()>=300 {break;}
            }
        }
        incoming=accept=>{
        let stream=incoming?;let Ok(slot)=slots.clone().try_acquire_owned()else{continue};
        idle=std::time::Instant::now();let server=server.clone();
        tokio::spawn(async move{let _slot=slot;
        let Ok(registry) = server.registrations() else { return };
        if let Ok(peer)=platform::peer(&stream,&registry){if peer.role=="manager"||catalog::APPS.contains(&peer.role.as_str()){let _=Server::session(&server,stream,peer).await;}}
        });
        }}
    }
    hub_core::mcp::drain_renewal().await;
    server.help.shutdown();
    while server.help.busy() {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    server
        .db
        .lock()
        .unwrap()
        .checkpoint()
        .map_err(|_| invalid())?;
    #[cfg(unix)]
    fs::remove_file(socket)?;
    Ok(())
}
