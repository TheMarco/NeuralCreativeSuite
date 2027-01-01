use std::ffi::{c_char, CStr, CString};
#[link(name = "hub_client", kind = "static")]
unsafe extern "C" {
    fn hub_compose(kinds: *const c_char, existing: bool) -> *mut c_char;
    fn hub_string_free(s: *mut c_char);
}
pub async fn compose(kinds: &'static str, existing: bool) -> Result<serde_json::Value,String> {
    tauri::async_runtime::spawn_blocking(move || {
        let k = CString::new(kinds).map_err(|_| "Invalid operation")?;
        let raw = unsafe { hub_compose(k.as_ptr(), existing) };
        if raw.is_null() { return Err("Install Neural Hub to continue.".into()); }
        let result = unsafe { serde_json::from_slice::<serde_json::Value>(CStr::from_ptr(raw).to_bytes()) };
        unsafe { hub_string_free(raw); }
        let result = result.map_err(|_| "Invalid Hub response")?;
        if let Some(error) = result["error"].as_str() {
            return Err(match error {
                "ALREADY_RECEIVED" => "This item has already been received.",
                "NO_PENDING_OFFER" => "No media is waiting for this editor.",
                "REQUEST_ENDED" => "The creation request ended without a result.",
                "GRANT_REQUIRED" => "Review this editor’s access in Neural Hub.",
                "LEASE_EXPIRED" => "The request expired. Start a new request.",
                _ => "Install or reconnect Neural Hub to continue.",
            }.into());
        }
        Ok(result)
    }).await.map_err(|_| "Neural Hub is unavailable.".to_string())?
}
unsafe extern "C" {
    #[allow(dead_code)]
    fn hub_inventory(audio: bool, data: *const u8, len: usize) -> *mut c_char;
}
#[allow(dead_code)]
pub fn inventory(bytes: &[u8]) -> Result<serde_json::Value,String> {
    let raw = unsafe { hub_inventory(false, bytes.as_ptr(), bytes.len()) };
    if raw.is_null() {return Err("Inventory too large.".into())}
    let result = unsafe {serde_json::from_slice(CStr::from_ptr(raw).to_bytes())};
    unsafe {hub_string_free(raw)}
    result.map_err(|_|"Invalid inventory result".into())
}
unsafe extern "C" {
    #[allow(dead_code)]
    fn hub_intake(handle:*const c_char,receipt:*const c_char)->bool;
}
#[allow(dead_code)]
pub async fn intake(id:String,receipt:Option<String>)->Result<(),String> {
    tauri::async_runtime::spawn_blocking(move || {
        let id=CString::new(id).map_err(|_|"Invalid offer")?;
        let receipt=receipt.map(CString::new).transpose().map_err(|_|"Invalid receipt")?;
        if unsafe {hub_intake(id.as_ptr(),receipt.as_ref().map_or(std::ptr::null(),|r|r.as_ptr()))} {
            Ok(())
        } else {Err("The offer expired, changed or is no longer authorized.".to_string())}
    }).await.map_err(|_|"Neural Hub is unavailable.".to_string())?
}

unsafe extern "C" {
    fn hub_help(request: *const c_char) -> *mut c_char;
    fn hub_help_manual(host: *const c_char, book: *const c_char, request: *const c_char) -> *mut c_char;
}

fn help_reply(raw:*mut c_char) -> Result<serde_json::Value,String> {
    if raw.is_null() {return Err("Help is unavailable.".into())}
    let parsed = unsafe {serde_json::from_slice(CStr::from_ptr(raw).to_bytes())};
    unsafe {hub_string_free(raw)}
    parsed.map_err(|_|"Unable to read help.".into())
}

/// Editor-only, bounded operation allowlist in hub-client. No raw manager calls.
/// Use a separate native thread for the SDK's synchronous Tokio facade.
#[allow(dead_code)]
pub async fn help(request:serde_json::Value)->Result<serde_json::Value,String> {
    let (send,receive)=tauri::async_runtime::channel(1);
    std::thread::Builder::new().spawn(move||{
        let reply=CString::new(request.to_string()).map_err(|_|"Invalid request.".to_owned())
            .and_then(|q|help_reply(unsafe{hub_help(q.as_ptr())}));
        let _=send.blocking_send(reply);
    }).map_err(|_|"Help is busy.")?;
    let mut receive=receive;
    receive.recv().await.ok_or_else(||"Help is unavailable.".to_string())?
}

/// Both constants come from the native application, never from the webview.
#[allow(dead_code)]
pub fn manual(host:&'static str, book:&'static str, request:serde_json::Value)->Result<serde_json::Value,String>{
    let host=CString::new(host).map_err(|_|"Invalid controls.")?;
    let book=CString::new(book).map_err(|_|"Invalid manual.")?;
    let query=CString::new(request.to_string()).map_err(|_|"Invalid request.")?;
    help_reply(unsafe{hub_help_manual(host.as_ptr(),book.as_ptr(),query.as_ptr())})
}
