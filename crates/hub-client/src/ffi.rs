//! Native SDK. Never expose the raw request channel in a renderer.
use super::*;
use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CStr, CString},
    sync::{Arc, Mutex},
    thread,
};
use tokio::sync::oneshot;
#[repr(C)]
pub struct Buffer {
    data: *mut u8,
    len: usize,
}
impl Buffer {
    fn from_json(v: &Value) -> Self {
        let b = v.to_string().into_bytes().into_boxed_slice();
        let len = b.len();
        Self {
            data: Box::into_raw(b).cast(),
            len,
        }
    }
}
#[no_mangle]
pub unsafe extern "C" fn hub_buffer_free(buf: Buffer) {
    if !buf.data.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
            buf.data, buf.len,
        )))
    }
}
type Callback = extern "C" fn(*mut c_void, Buffer);
type Tasks = Arc<Mutex<HashMap<u64, Option<oneshot::Sender<()>>>>>;
struct Task {
    number: u64,
    data: Vec<u8>,
    callback: Callback,
    context: usize,
    cancel: oneshot::Receiver<()>,
}
pub struct Handle {
    sender: std::sync::mpsc::SyncSender<Task>,
    tasks: Tasks,
    worker: thread::JoinHandle<()>,
}
pub(crate) fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
}
#[no_mangle]
pub extern "C" fn hub_client_open() -> *mut Handle {
    let (sender, receiver) = std::sync::mpsc::sync_channel::<Task>(32);
    let tasks: Tasks = Arc::default();
    let pending = tasks.clone();
    let worker = thread::spawn(move || {
        let rt = runtime();
        let mut c = None;
        while let Ok(t) = receiver.recv() {
            let result:Result<Value>=rt.block_on(async{
 let p=wire::parse(&t.data).map_err(|_|"INVALID_REQUEST")?;
 let method=p["method"].as_str().ok_or("INVALID_REQUEST")?;
 tokio::select!{biased;
 _=t.cancel=>Err("CANCEL_PENDING".into()),
 v=async{if c.is_none(){c=Some(Client::open().await?)}c.as_mut().unwrap().request(method,p["params"].clone()).await}=>v}
 });
            // A domain error is a complete reply. Keep the manager’s account session alive.
            if c.as_ref().is_some_and(|client| client.broken) {
                c = None
            }
            pending.lock().unwrap().remove(&t.number);
            let msg = match result {
                Ok(v) => json!({"result":v}),
                Err(e) => json!({"error":e}),
            };
            (t.callback)(t.context as *mut c_void, Buffer::from_json(&msg))
        }
    });
    Box::into_raw(Box::new(Handle {
        sender,
        tasks,
        worker,
    }))
}
#[no_mangle]
pub unsafe extern "C" fn hub_client_request(
    h: *mut Handle,
    number: u64,
    data: *const u8,
    len: usize,
    cb: Callback,
    ctx: *mut c_void,
) -> bool {
    if h.is_null() || data.is_null() || len > wire::MAX {
        return false;
    }
    let handle = &*h;
    let mut tasks = handle.tasks.lock().unwrap();
    if tasks.len() >= 32 || tasks.contains_key(&number) {
        return false;
    }
    let (tx, cancel) = oneshot::channel();
    let task = Task {
        number,
        data: std::slice::from_raw_parts(data, len).to_vec(),
        callback: cb,
        context: ctx as usize,
        cancel,
    };
    if handle.sender.try_send(task).is_err() {
        return false;
    }
    tasks.insert(number, Some(tx));
    true
}
#[no_mangle]
pub unsafe extern "C" fn hub_client_cancel(h: *mut Handle, number: u64) {
    if let Some(h) = h.as_ref() {
        if let Some(tx) = h
            .tasks
            .lock()
            .unwrap()
            .get_mut(&number)
            .and_then(Option::take)
        {
            let _ = tx.send(());
        }
    }
}
#[no_mangle]
pub unsafe extern "C" fn hub_client_close(h: *mut Handle) {
    if h.is_null() {
        return;
    }
    let h = Box::from_raw(h);
    drop(h.sender);
    h.tasks.lock().unwrap().clear();
    let _ = h.worker.join();
}
fn inbox(app: &str) -> Result<PathBuf> {
    // A development override must isolate the editor's receipt journal too.
    #[cfg(debug_assertions)]
    if std::env::var_os("NEURAL_HUB_DEV_ROOT").is_some() {
        let dir = platform::root()
            .map_err(unavailable)?
            .join("inboxes")
            .join(app);
        platform::private(&dir).map_err(unavailable)?;
        return Ok(dir);
    }
    let root = dirs::data_local_dir()
        .ok_or("HUB_UNAVAILABLE")?
        .join(format!(
            "NeuralHub-{}-{}",
            app,
            if cfg!(debug_assertions) {
                "development"
            } else {
                "stable"
            }
        ));
    platform::private(&root).map_err(unavailable)?;
    Ok(root)
}
fn safe_offer(handle: &str) -> Result<()> {
    if handle.len() != 32 || !handle.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("INVALID_ARTIFACT".into());
    }
    Ok(())
}
fn write_record(root: &std::path::Path, path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(unavailable)?;
    std::io::Write::write_all(&mut tmp, bytes).map_err(unavailable)?;
    tmp.as_file().sync_all().map_err(unavailable)?;
    tmp.persist_noclobber(path)
        .map_err(|_| "ALREADY_RECEIVED")?;
    #[cfg(unix)]
    std::fs::File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(unavailable)?;
    Ok(())
}
fn media_path(root: &std::path::Path, handle: &str, ext: &str, provider: bool) -> Result<PathBuf> {
    safe_offer(handle)?;
    let folder = root.join(handle);
    platform::private(&folder).map_err(unavailable)?;
    let name = match ext {
        "wav" if provider => "Hub Audio.wav",
        "png" if provider => "Hub Image.png",
        "wav" => "Reference Tone.wav",
        "png" => "Color Card.png",
        "mp4" => "Hub Video.mp4",
        _ => return Err("UNSUPPORTED_OUTPUT".into()),
    };
    Ok(folder.join(name))
}
fn checked_file(path: &std::path::Path, a: &Asset) -> Result<()> {
    let meta = path.symlink_metadata().map_err(unavailable)?;
    if !meta.is_file() || meta.len() != a.bytes || a.bytes > 200 << 20 {
        return Err("INVALID_ARTIFACT".into());
    }
    let mut hash = Sha256::new();
    let mut file = std::fs::File::open(path).map_err(unavailable)?;
    std::io::copy(&mut file, &mut hash).map_err(unavailable)?;
    if hex::encode(hash.finalize()) != a.sha256 {
        return Err("INVALID_ARTIFACT".into());
    }
    Ok(())
}
// Recover pending acknowledgements without listing or reopening expired offers.
async fn reconcile_import(c: &mut Client, root: &std::path::Path, handle: &str) -> Result<()> {
    safe_offer(handle)?;
    if c.app != "ovp" {
        return Err("PEER_DENIED".into());
    }
    let record = root.join(format!("{handle}.import"));
    let meta = record.symlink_metadata().map_err(unavailable)?;
    if !meta.is_file() || meta.len() != 64 {
        return Err("INVALID_ARTIFACT".into());
    }
    let digest = std::fs::read_to_string(&record).map_err(unavailable)?;
    if !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("INVALID_ARTIFACT".into());
    }
    c.finish(handle, Some(&digest)).await?;
    std::fs::rename(&record, root.join(format!("{handle}.accepted"))).map_err(unavailable)?;
    Ok(())
}
async fn flush_imports(c: &mut Client) -> Result<()> {
    let root = inbox("ovp")?;
    let entries = std::fs::read_dir(&root)
        .map_err(unavailable)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let k = name.strip_suffix(".import")?;
            safe_offer(k).ok()?;
            Some(k.to_owned())
        });
    for k in entries.take(32) {
        if let Err(e) = reconcile_import(c, &root, &k).await {
            if e == "HUB_UNAVAILABLE" {
                return Err(e);
            }
        }
    }
    Ok(())
}
async fn review(handle: String, receipt: Option<String>) -> Result<()> {
    safe_offer(&handle)?;
    let root = inbox("ovp")?;
    let record = root.join(format!("{handle}.import"));
    let accepted = root.join(format!("{handle}.accepted"));
    if accepted.exists() {
        let transaction = receipt.ok_or("ALREADY_RECEIVED")?;
        let meta = accepted.symlink_metadata().map_err(unavailable)?;
        if !meta.is_file() || meta.len() != 64 {
            return Err("INVALID_ARTIFACT".into());
        }
        let digest = hex::encode(Sha256::digest(transaction.as_bytes()));
        if std::fs::read_to_string(accepted).map_err(unavailable)? != digest {
            return Err("CONFLICT".into());
        }
        return Ok(());
    }
    if let Some(value) = receipt {
        // The editor's durable transaction id is not provider metadata. Only
        // its opaque digest crosses the control channel.
        let digest = hex::encode(Sha256::digest(value.as_bytes()));
        if !record.exists() {
            write_record(&root, &record, digest.as_bytes())?
        }
        if std::fs::read_to_string(&record).map_err(unavailable)? != digest {
            return Err("CONFLICT".into());
        }
        let mut c = Client::open().await?;
        if c.app != "ovp" {
            return Err("PEER_DENIED".into());
        }
        reconcile_import(&mut c, &root, &handle).await?;
    } else {
        if record.exists() {
            reconcile_import(&mut Client::open().await?, &root, &handle).await?;
            return Err("ALREADY_RECEIVED".into());
        }
        let mut c = Client::open().await?;
        if c.app != "ovp" {
            return Err("PEER_DENIED".into());
        }
        let offer = c.status(&handle).await?;
        let asset = offer
            .artifact
            .filter(|_| offer.state == "ready")
            .ok_or("LEASE_EXPIRED")?;
        let ext = match asset.content_type.as_str() {
            "image/png" => "png",
            "audio/wav" => "wav",
            "video/mp4" => "mp4",
            _ => return Err("UNSUPPORTED_OUTPUT".into()),
        };
        let provider = offer
            .output
            .as_ref()
            .is_some_and(|out| out["providerMedia"] == true);
        checked_file(&media_path(&root, &handle, ext, provider)?, &asset)?;
        if c.status(&handle).await?.state != "ready" {
            return Err("LEASE_EXPIRED".into());
        }
    }
    Ok(())
}
#[no_mangle]
pub unsafe extern "C" fn hub_intake(handle: *const c_char, receipt: *const c_char) -> bool {
    if handle.is_null() {
        return false;
    }
    let id = CStr::from_ptr(handle).to_string_lossy().into_owned();
    let token =
        (!receipt.is_null()).then(|| CStr::from_ptr(receipt).to_string_lossy().into_owned());
    thread::spawn(move || runtime().block_on(review(id, token)))
        .join()
        .is_ok_and(|r| r.is_ok())
}
async fn compose(kinds: Vec<String>, existing: bool) -> Result<Value> {
    let mut c = Client::open().await?;
    if c.app == "ovp" {
        flush_imports(&mut c).await?
    }
    let handle = if existing {
        let s = c.request("state.snapshot", json!({})).await?;
        s["requests"]
            .as_array()
            .and_then(|a| {
                a.iter().find(|o| {
                    o["state"] == "ready"
                        && o["kinds"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|k| kinds.iter().any(|x| k == x)))
                })
            })
            .and_then(|o| o["id"].as_str())
            .ok_or("NO_PENDING_OFFER")?
            .to_string()
    } else {
        c.create(&kinds, &id()).await?
    };
    let offer = c.observe(&handle).await?;
    receive_offer(c, handle, offer, kinds).await
}

async fn receive_offer(
    mut c: Client,
    handle: String,
    offer: Offer,
    kinds: Vec<String>,
) -> Result<Value> {
    if offer.state != "ready" {
        return Err("REQUEST_ENDED".into());
    }
    let mut output = offer.output.ok_or("INVALID_ARTIFACT")?;
    let kind = output["kind"]
        .as_str()
        .ok_or("INVALID_ARTIFACT")?
        .to_owned();
    if !kinds.contains(&kind) {
        return Err("UNSUPPORTED_OUTPUT".into());
    }
    safe_offer(&handle)?;
    let root = inbox(&c.app)?;
    let record = root.join(format!("{handle}.json"));
    let imported = root.join(format!("{handle}.import"));
    if c.app == "ovp" && root.join(format!("{handle}.accepted")).is_file() {
        return Err("ALREADY_RECEIVED".into());
    }
    if c.app == "ovp" && imported.is_file() {
        reconcile_import(&mut c, &root, &handle).await?;
        return Err("ALREADY_RECEIVED".into());
    }
    if record.is_file() && c.app != "ovp" {
        c.finish(&handle, Some(&handle)).await?;
        return Err("ALREADY_RECEIVED".into());
    }
    let mut result = json!({"id":handle});
    match (kind.as_str(), offer.artifact) {
        ("paletteRoles.v1", None) => {
            output = json!({"kind":kind,"theme":output["theme"],"roles":output["roles"]})
        }
        ("svg.v1", Some(a)) if a.content_type == "image/svg+xml" => {
            let mut b = vec![];
            c.receive(&a, &mut b, 32768).await?;
            output = json!({"kind":kind,"svg":String::from_utf8(b).map_err(|_|"INVALID_ARTIFACT")?})
        }
        ("audio.wav.v1" | "image.png.v1" | "video.mp4.v1", Some(a)) => {
            let ext = match (kind.as_str(), a.content_type.as_str()) {
                ("audio.wav.v1", "audio/wav") => "wav",
                ("image.png.v1", "image/png") => "png",
                ("video.mp4.v1", "video/mp4") if c.app == "ovp" => "mp4",
                _ => return Err("INVALID_ARTIFACT".into()),
            };
            let path = media_path(&root, &handle, ext, output["providerMedia"] == true)?;
            if path.exists() {
                checked_file(&path, &a)?;
            } else {
                let tmp = tempfile::NamedTempFile::new_in(&root).map_err(unavailable)?;
                let mut f = tokio::fs::File::from_std(tmp.reopen().map_err(unavailable)?);
                c.receive(&a, &mut f, if ext == "png" { 64 << 20 } else { 200 << 20 })
                    .await?;
                f.sync_all().await.map_err(unavailable)?;
                drop(f);
                tmp.persist_noclobber(&path).map_err(unavailable)?;
            }
            result["path"] = json!(path);
            result["digest"] = json!(a.sha256);
        }
        _ => return Err("UNSUPPORTED_OUTPUT".into()),
    }
    result["output"] = output;
    // Durable, app-local inbox. Acknowledging a copy is separate from approving a document edit.
    if !record.exists() {
        write_record(
            &root,
            &record,
            &serde_json::to_vec(&result).map_err(unavailable)?,
        )?
    }
    if c.app != "ovp" {
        let _ = c.finish(&handle, Some(&handle)).await;
    }
    Ok(result)
}
/// Locate the manuals belonging to the enrolled Mac manager without starting
/// the broker, looking up an arbitrary installed copy, or opening a browser.
#[cfg(target_os = "macos")]
fn guide_directory() -> Option<CString> {
    let registry = Registry::load(&platform::root().ok()?).ok()?;
    let manager = registry.builds.iter().find(|b| b.role == "manager")?;
    registry.identify(&manager.path).ok()?;
    if !manager.path.ends_with("Contents/MacOS/neural-manager") {
        return None;
    }
    let root = manager
        .path
        .parent()?
        .parent()?
        .join("Resources/SuiteGuides");
    if !root.is_dir() || root.canonicalize().ok()? != root {
        return None;
    }
    CString::new(root.to_str()?).ok()
}

#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn hub_guide_directory() -> *mut c_char {
    guide_directory().map_or(std::ptr::null_mut(), CString::into_raw)
}

#[no_mangle]
pub extern "C" fn hub_open_connections() -> bool {
    thread::spawn(|| {
        runtime().block_on(async {
            Client::open()
                .await?
                .request("manager.open", json!({"view":"connections"}))
                .await
        })
    })
    .join()
    .is_ok_and(|v| v.is_ok())
}
#[no_mangle]
pub unsafe extern "C" fn hub_compose(kinds: *const c_char, existing: bool) -> *mut c_char {
    if kinds.is_null() {
        return std::ptr::null_mut();
    }
    let kinds = CStr::from_ptr(kinds)
        .to_string_lossy()
        .split(',')
        .map(str::to_string)
        .collect();
    let result = thread::spawn(move || runtime().block_on(compose(kinds, existing)))
        .join()
        .unwrap_or_else(|_| Err("HUB_UNAVAILABLE".into()));
    CString::new(result.unwrap_or_else(|e| json!({"error":e})).to_string())
        .unwrap()
        .into_raw()
}
#[no_mangle]
pub unsafe extern "C" fn hub_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s))
    }
}
#[no_mangle]
pub unsafe extern "C" fn hub_inventory(audio: bool, data: *const u8, len: usize) -> *mut c_char {
    if data.is_null() || len > 8 << 20 {
        return std::ptr::null_mut();
    }
    let v = crate::inventory::inspect(
        if audio {
            crate::inventory::Source::AudioMac
        } else {
            crate::inventory::Source::Chroma
        },
        std::slice::from_raw_parts(data, len),
    );
    CString::new(v.to_string()).unwrap().into_raw()
}

// An editor supplies context using its authenticated document identity. The
// provider receives only explicitly reviewed tool arguments, never this scope.
async fn agent_call(request: Value) -> Result<Value> {
    if request.as_object().is_none_or(|o| o.len() != 3) || !request["arguments"].is_object() {
        return Err("INVALID_PARAMS".into());
    }
    let name = request["name"].as_str().ok_or("INVALID_PARAMS")?;
    let context = request["context"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 512)
        .ok_or("INVALID_PARAMS")?;
    let body = json!({"name":name,"arguments":request["arguments"],"context":hex::encode(Sha256::digest(context.as_bytes()))});
    let mut c = Client::open().await?;
    if c.app == "manager" {
        return Err("PEER_DENIED".into());
    }
    if name == "hub_import_result" && c.app == "ovp" {
        flush_imports(&mut c).await?
    }
    let mut response = c.request("agent.invoke", body.clone()).await;
    if matches!(&response,Err(e) if e=="MANAGER_REQUIRED")
        && matches!(name, "hub_list_providers" | "hub_list_tools")
    {
        c.open_manager(None).await?;
        for _ in 0..20 {
            sleep(Duration::from_millis(150)).await;
            response = c.request("agent.invoke", body.clone()).await;
            if !matches!(&response,Err(e) if e=="MANAGER_REQUIRED") {
                break;
            }
        }
    }
    let mut response = response?;
    if (name == "hub_execute_tool" && response["state"] == "awaitingApproval"
        || name == "hub_prepare_plan"
            && response["jobs"]
                .as_array()
                .is_some_and(|a| a.iter().any(|j| j["state"] == "awaitingApproval")))
        && c.open_manager(None).await.is_err()
    {
        response["openManager"] = json!(true);
    }
    if name != "hub_import_result" {
        return Ok(response);
    }
    let handle = response["jobId"]
        .as_str()
        .ok_or("INVALID_REQUEST")?
        .to_owned();
    safe_offer(&handle)?;
    let offer = c.status(&handle).await?;
    let kinds = match c.app.as_str() {
        "ovp" => vec!["audio.wav.v1", "image.png.v1", "video.mp4.v1"],
        "vektor" => vec!["svg.v1"],
        "chroma" => vec!["image.png.v1"],
        "audacity" => vec!["audio.wav.v1"],
        _ => return Err("PEER_DENIED".into()),
    };
    receive_offer(
        c,
        handle,
        offer,
        kinds.into_iter().map(String::from).collect(),
    )
    .await
}

const AGENT_TOOLS: &str = include_str!("../../../bindings/agent-tools.json");
#[no_mangle]
pub extern "C" fn hub_agent_tools() -> *mut c_char {
    CString::new(AGENT_TOOLS).unwrap().into_raw()
}

/// Caller passes a NUL-terminated UTF-8 JSON object on a dedicated worker.
/// On import the response is for the native editor alone. Never forward it.
#[no_mangle]
pub unsafe extern "C" fn hub_agent_call(request: *const c_char) -> *mut c_char {
    if request.is_null() {
        return std::ptr::null_mut();
    }
    let bytes = CStr::from_ptr(request).to_bytes();
    let result = if bytes.len() > 131072 {
        Err("QUOTA_EXCEEDED".into())
    } else if let Ok(v) = serde_json::from_slice(bytes) {
        thread::spawn(move || runtime().block_on(agent_call(v)))
            .join()
            .unwrap_or_else(|_| Err("HUB_UNAVAILABLE".into()))
    } else {
        Err("INVALID_PARAMS".into())
    };
    CString::new(result.unwrap_or_else(|e| json!({"error":e})).to_string())
        .unwrap()
        .into_raw()
}
