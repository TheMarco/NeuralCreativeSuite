use hub_client::Client;
use serde_json::Value;
use tauri::Manager;
use tokio::sync::Mutex;
#[tauri::command]
async fn hub(
    window: tauri::WebviewWindow,
    client: tauri::State<'_, Mutex<Option<Client>>>,
    method: String,
    params: Value,
) -> Result<Value, String> {
    let u = window.url().map_err(|_| "PEER_DENIED")?;
    if window.label() != "main"
        || !matches!(
            (u.scheme(), u.host_str()),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        )
    {
        return Err("PEER_DENIED".into());
    }
    if !matches!(
        method.as_str(),
        "state.snapshot"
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
    v
}
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .manage(Mutex::new(None::<Client>))
        .invoke_handler(tauri::generate_handler![hub])
        .run(tauri::generate_context!())
        .expect("Neural Hub window could not open")
}
