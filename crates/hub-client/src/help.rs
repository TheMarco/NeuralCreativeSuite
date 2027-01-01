//! Editor facade for optional help. Local retrieval never opens a client.
//! Each model question has a private connection and a process-local ticket.
//! The editor can stop waiting without blocking on a cold start or a hung peer.
use super::*;
use neural_help::Selection;
use serde::Deserialize;
use std::{
    ffi::{c_char, CStr, CString},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Status,
    Access { enabled: bool },
    Manage,
    Begin { selection: Selection },
    Poll { ticket: String },
    Cancel { ticket: String },
}

struct Pending {
    ticket: String,
    stop: Arc<Cancellation>,
    started: Instant,
    reply: Option<Value>,
}

#[derive(Default)]
struct Cancellation {
    flag: AtomicBool,
    wake: tokio::sync::Notify,
}
impl Cancellation {
    fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
        self.wake.notify_one();
    }
}

// A new ticket may replace a cancelled one immediately. Serialize the wire
// operations so the old connection finishes cancelling before the new submit.
static DISPATCH: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

impl Client {
    async fn select_help(&mut self, input: Selection, stop: &Cancellation) -> Result<usize> {
        // A client talking to an old Hub or a disabled profile must never
        // transmit the question. This preflight runs for every new request.
        if !self.help_v1 {
            return Err("VERSION_MISMATCH".into());
        }
        let status = self.request("help.status", json!({})).await?;
        if status["enabled"] != true || status["ready"] != true || stop.flag.load(Ordering::Acquire)
        {
            return Err("HELP_UNAVAILABLE".into());
        }
        let answer = self.request("help.select", json!(&input)).await?;
        let handle = answer["id"].as_str().ok_or("INVALID_REQUEST")?;
        let start = Instant::now();
        loop {
            if stop.flag.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(90) {
                let _ = self.request("help.cancel", json!({"id":handle})).await;
                return Err("HELP_CANCELLED".into());
            }
            let reply = self.request("help.result", json!({"id":handle})).await?;
            match reply["state"].as_str() {
                Some("pending") => tokio::select! {
                    _=sleep(Duration::from_millis(120))=>(),
                    _=stop.wake.notified()=>(),
                },
                Some("ready") => {
                    return reply["choice"]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .and_then(|n| input.choice(n))
                        .ok_or_else(|| "INVALID_REQUEST".into())
                }
                _ => return Err("HELP_UNAVAILABLE".into()),
            }
        }
    }
}

fn begin(input: Selection) -> Result<Value> {
    let ticket = id();
    let stop = Arc::new(Cancellation::default());
    let mut pending = PENDING.lock().unwrap();
    if let Some(old) = pending.as_ref() {
        if old.started.elapsed() < Duration::from_secs(100) && old.reply.is_none() {
            return Err("HELP_BUSY".into());
        }
        old.stop.cancel()
    }
    let id = ticket.clone();
    let cancel = stop.clone();
    std::thread::Builder::new()
        .spawn(move || {
            let outcome = crate::ffi::runtime().block_on(timeout_selection(input, &cancel));
            let mut active = PENDING.lock().unwrap();
            if let Some(request) = active.as_mut().filter(|p| p.ticket == id) {
                request.reply = Some(match outcome {
                    Ok(index) => json!({"state":"ready","choice":index}),
                    Err(_) => json!({"state":"failed"}),
                });
            }
        })
        .map_err(unavailable)?;
    *pending = Some(Pending {
        ticket: ticket.clone(),
        stop,
        started: Instant::now(),
        reply: None,
    });
    Ok(json!({"ticket":ticket}))
}

async fn timeout_selection(input: Selection, cancel: &Cancellation) -> Result<usize> {
    let _permit = tokio::select! {
        _=cancel.wake.notified()=>return Err("HELP_CANCELLED".into()),
        p=timeout(Duration::from_secs(4), DISPATCH.acquire())=>p.map_err(unavailable)?.map_err(unavailable)?,
    };
    if cancel.flag.load(Ordering::Acquire) {
        return Err("HELP_CANCELLED".into());
    }
    timeout(Duration::from_secs(95), async {
        Client::open().await?.select_help(input, cancel).await
    })
    .await
    .map_err(unavailable)?
}

fn call(action: Action) -> Result<Value> {
    match action {
        Action::Begin { selection } => begin(selection),
        Action::Poll { ref ticket } | Action::Cancel { ref ticket } => {
            let mut guard = PENDING.lock().unwrap();
            let Some(active) = guard.as_ref().filter(|p| p.ticket == *ticket) else {
                return Ok(json!({"state":"expired"}));
            };
            if matches!(action, Action::Cancel { .. }) {
                active.stop.cancel();
                *guard = None;
                return Ok(json!({"state":"cancelled"}));
            }
            if let Some(reply) = active.reply.clone() {
                *guard = None;
                return Ok(reply);
            }
            Ok(json!({"state":"pending"}))
        }
        _ => crate::ffi::runtime().block_on(async {
            let mut client = Client::open().await?;
            if !client.help_v1 {
                return Err("VERSION_MISMATCH".into());
            }
            match action {
                Action::Status => client.request("help.status", json!({})).await,
                Action::Access { enabled } => {
                    client
                        .request("help.access", json!({"enabled":enabled}))
                        .await
                }
                Action::Manage => client.request("manager.open", json!({"view":"help"})).await,
                _ => unreachable!(),
            }
        }),
    }
}

unsafe fn read<'a>(raw: *const c_char, max: usize) -> Result<&'a [u8]> {
    if raw.is_null() {
        return Err("INVALID_PARAMS".into());
    }
    let data = CStr::from_ptr(raw).to_bytes();
    if data.len() > max {
        return Err("INVALID_PARAMS".into());
    }
    Ok(data)
}

fn encode(result: Result<String>) -> *mut c_char {
    CString::new(result.unwrap_or_else(|e| json!({"error":e}).to_string()))
        .map_or(std::ptr::null_mut(), CString::into_raw)
}

/// # Safety
/// Pass a NUL-terminated JSON string. Free once with hub_string_free. Blocking
/// calls belong on native worker queues outside a Tokio runtime.
#[no_mangle]
pub unsafe extern "C" fn hub_help(request: *const c_char) -> *mut c_char {
    encode((|| {
        let input = read(request, 256 * 1024)?;
        let action = serde_json::from_slice(input).map_err(|_| "INVALID_PARAMS")?;
        call(action).map(|v| v.to_string())
    })())
}

/// # Safety
/// All three strings must be NUL-terminated UTF-8 JSON. The application embeds
/// the first two inputs. No Hub connection is made. Free with hub_string_free.
#[no_mangle]
pub unsafe extern "C" fn hub_help_manual(
    host: *const c_char,
    book: *const c_char,
    query: *const c_char,
) -> *mut c_char {
    encode((|| {
        neural_help::manual(
            read(host, 65536)?,
            read(book, 4 << 20)?,
            read(query, 16384)?,
        )
    })())
}
