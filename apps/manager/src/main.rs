#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(any(target_os = "linux", windows))]
mod desktop;
mod sign_in;

use hub_client::Client;
use serde_json::Value;
use tauri::{Emitter, Manager};
use tokio::sync::Mutex;
fn authorize(window: &tauri::WebviewWindow) -> Result<(), String> {
    let u = window.url().map_err(|_| "PEER_DENIED")?;
    if window.label() != "main"
        || !matches!(
            (u.scheme(), u.host_str()),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        )
    {
        return Err("PEER_DENIED".into());
    }
    Ok(())
}
#[tauri::command]
async fn hub(
    window: tauri::WebviewWindow,
    client: tauri::State<'_, Mutex<Option<Client>>>,
    method: String,
    params: Value,
) -> Result<Value, String> {
    authorize(&window)?;
    #[cfg(any(target_os = "linux", windows))]
    match method.as_str() {
        "apps.status" => return desktop::apps(None).await,
        "apps.kitUpdates" => return desktop::updates(false).await,
        "apps.onlineUpdates" => return desktop::updates(true).await,
        "apps.releases" => return sign_in::releases(),
        "apps.launch" => {
            let editor = params["editor"].as_str().ok_or("PEER_DENIED")?.to_owned();
            return desktop::apps(Some(editor)).await;
        }
        _ => {}
    }
    if !matches!(
        method.as_str(),
        "state.snapshot"
            | "servers.inspect"
            | "servers.start"
            | "servers.poll"
            | "servers.progress"
            | "servers.approve"
            | "servers.register"
            | "servers.cancel"
            | "servers.tools"
            | "servers.diagnostics"
            | "servers.actions"
            | "servers.quote"
            | "servers.create"
            | "servers.recheck"
            | "servers.forgetUnavailable"
            | "servers.disconnect"
            | "jobs.get"
            | "handoffs.create"
            | "composer.submit"
            | "preview.run"
            | "grants.set"
            | "jobs.cancel"
            | "settings.set"
            | "help.info"
            | "help.install"
            | "help.stop"
            | "help.remove"
            | "help.revoke"
            | "diagnostics.export"
            | "storage.prune"
    ) {
        return Err("POLICY_DENIED".into());
    }
    let mut guard = client.lock().await;
    if guard.is_none() {
        *guard = Some(Client::open().await?)
    }
    let v = guard.as_mut().unwrap().request(&method, params).await;
    if v.as_ref().is_err_and(|e| e == "HUB_UNAVAILABLE") {
        *guard = None
    }
    drop(guard);
    if matches!(method.as_str(), "servers.poll" | "servers.progress") {
        return v.and_then(sign_in::progress);
    }
    v
}
fn main() {
    let context = tauri::generate_context!();
    #[cfg(any(target_os = "linux", windows))]
    let context = {
        desktop::check_mode();
        let mut ctx = context;
        if desktop::configure(&mut ctx) {
            return desktop::setup_window(ctx);
        }
        ctx
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
                // Ignore launch arguments. Only an authenticated snapshot may
                // choose a view or select a pending editor request.
                let _ = w.emit("hub-wake", ());
            }
        }))
        .manage(Mutex::new(None::<Client>))
        .invoke_handler(tauri::generate_handler![hub])
        .run(context)
        .expect("Neural Hub window could not open")
}
