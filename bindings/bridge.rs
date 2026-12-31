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
    fn hub_inventory(audio: bool, data: *const u8, len: usize) -> *mut c_char;
}
pub fn inventory(bytes: &[u8]) -> Result<serde_json::Value,String> {
    let raw = unsafe { hub_inventory(false, bytes.as_ptr(), bytes.len()) };
    if raw.is_null() {return Err("Inventory too large.".into())}
    let result = unsafe {serde_json::from_slice(CStr::from_ptr(raw).to_bytes())};
    unsafe {hub_string_free(raw)}
    result.map_err(|_|"Invalid inventory result".into())
}
unsafe extern "C" {
    fn hub_intake(handle:*const c_char,receipt:*const c_char)->bool;
}
pub async fn intake(id:String,receipt:Option<String>)->Result<(),String> {
    tauri::async_runtime::spawn_blocking(move || {
        let id=CString::new(id).map_err(|_|"Invalid offer")?;
        let receipt=receipt.map(CString::new).transpose().map_err(|_|"Invalid receipt")?;
        if unsafe {hub_intake(id.as_ptr(),receipt.as_ref().map_or(std::ptr::null(),|r|r.as_ptr()))} {
            Ok(())
        } else {Err("The offer expired, changed or is no longer authorized.".to_string())}
    }).await.map_err(|_|"Neural Hub is unavailable.".to_string())?
}
