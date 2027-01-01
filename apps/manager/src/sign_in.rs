//! Send the broker's one-time OAuth authorization link directly to the system
//! browser. Never accept a browser command or a destination from the webview.
use serde_json::Value;
use tauri::Url;

const FAILED: &str = "BROWSER_UNAVAILABLE";

#[cfg(any(windows, target_os = "linux"))]
pub fn releases() -> Result<Value, String> {
    let releases = Url::parse("https://github.com/TheMarco/NeuralCreativeSuite/releases")
        .map_err(|_| FAILED)?;
    if open(&releases) {
        Ok(Value::Null)
    } else {
        Err(FAILED.into())
    }
}

pub fn progress(mut reply: Value) -> Result<Value, String> {
    let link = reply.as_object_mut().and_then(|v| v.remove("authorize"));
    if let Some(Value::String(target)) = link {
        // hub-core has already pinned the origin to the selected profile's issuer.
        let url = Url::parse(&target).map_err(|_| FAILED)?;
        if reply["phase"] != "browser"
            || url.scheme() != "https"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || !open(&url)
        {
            return Err(FAILED.into());
        }
    }
    Ok(reply)
}

#[cfg(target_os = "linux")]
fn open(url: &Url) -> bool {
    gio::AppInfo::launch_default_for_uri(url.as_str(), None::<&gio::AppLaunchContext>).is_ok()
}

#[cfg(windows)]
fn open(url: &Url) -> bool {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        core::w,
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let address = url.as_str().encode_utf16().chain([0]).collect::<Vec<_>>();
    // SAFETY: both UTF-16 strings remain NUL-terminated throughout the call.
    let outcome = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            address.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    (outcome as isize) > 32
}

#[cfg(not(any(target_os = "linux", windows)))]
fn open(_: &Url) -> bool {
    // The shipping Mac manager uses its own NSWorkspace sign-in flow.
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_browser_phase_can_open_a_clean_https_url() {
        for target in [
            "file:///tmp/demo",
            "http://example.com",
            "https://user@example.com",
            "https://example.com/#fragment",
        ] {
            assert!(progress(json!({"phase":"browser","authorize":target})).is_err());
        }
        assert!(progress(json!({"phase":"connected","authorize":"https://example.com/"})).is_err());
        assert_eq!(
            progress(json!({"phase":"browser","authorize":null})).unwrap(),
            json!({"phase":"browser"})
        );
    }
}
