//! Windows and Linux entry points. The installer is a separately named copy of
//! the signed manager with its own webview and no normal Hub IPC commands.
use hub_client::platform::{self, desktop, Registry};
use serde_json::{json, Value};
#[cfg(target_os = "linux")]
use std::fs;
use std::{
    env, io,
    path::{Path, PathBuf},
};

const SETUP: &str = "Install Neural Hub";
const INVALID: &str = "This kit could not be verified. Extract the entire archive and try again.";

fn kit() -> io::Result<PathBuf> {
    let exe = env::current_exe()?.canonicalize()?;
    if exe.file_stem() != Some(SETUP.as_ref()) {
        return Err(platform::denied());
    }
    Ok(exe.parent().ok_or_else(platform::denied)?.join("Packages"))
}

#[cfg(target_os = "linux")]
fn shortcut(manager: &Path) -> io::Result<()> {
    use std::io::Write;
    let data = dirs::data_dir()
        .ok_or_else(platform::denied)?
        .join("applications");
    fs::create_dir_all(&data)?;
    let name = if platform::testing_kit() {
        "Neural Hub (Test)"
    } else {
        "Neural Hub"
    };
    let id = if platform::testing_kit() {
        "studio.neural.hub.testing"
    } else {
        "studio.neural.hub"
    };
    let binary = manager.to_str().ok_or_else(platform::denied)?;
    if binary.chars().any(char::is_control) {
        return Err(platform::denied());
    }
    let mut command = String::new();
    // The desktop entry string is unescaped before the Exec field is tokenized.
    for ch in binary.chars() {
        match ch {
            '\\' => command.push_str(r"\\\\"),
            '%' => command.push_str("%%"),
            '$' | '`' | '"' => {
                command.push_str(r"\\");
                command.push(ch);
            }
            _ => command.push(ch),
        }
    }
    let icon = manager.with_file_name("NeuralHub.png");
    let mut entry = tempfile::NamedTempFile::new_in(&data)?;
    writeln!(entry,"[Desktop Entry]\nType=Application\nName={name}\nExec=\"{command}\"\nIcon={}\nCategories=Graphics;AudioVideo;\nTerminal=false",icon.display().to_string().replace('\\',r"\\"))?;
    entry
        .persist(data.join(format!("{id}.desktop")))
        .map_err(|e| e.error)?;
    Ok(())
}

#[cfg(windows)]
fn shortcut(manager: &Path) -> io::Result<()> {
    use std::{os::windows::process::CommandExt, process::Command};
    let root = env::var_os("SystemRoot").ok_or_else(platform::denied)?;
    let system = Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let label = if platform::testing_kit() {
        "Neural Hub (Test).lnk"
    } else {
        "Neural Hub.lnk"
    };
    let path = manager
        .to_str()
        .ok_or_else(platform::denied)?
        .strip_prefix(r"\\?\")
        .ok_or_else(platform::denied)?;
    // Pass only data through the environment. No executable path is interpolated
    // into PowerShell, including on systems with unusual user profile names.
    let status = Command::new(system)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
        $ErrorActionPreference = 'Stop'
        $link = [IO.Path]::Combine([Environment]::GetFolderPath('Programs'),$env:NH_NAME)
        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut($link)
        $shortcut.TargetPath = $env:NH_BINARY
        $shortcut.WorkingDirectory = [IO.Path]::GetDirectoryName($env:NH_BINARY)
        $shortcut.Arguments = ''
        $shortcut.Save()
    "#,
        ])
        .env("NH_NAME", label)
        .env("NH_BINARY", path)
        .creation_flags(0x08000000)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("Start menu shortcut could not be created"))
    }
}
fn install() -> io::Result<Value> {
    let (registry, repaired) = desktop::install(&kit()?)?;
    let manager = registry
        .builds
        .iter()
        .find(|b| b.role == "manager")
        .ok_or_else(platform::denied)?;
    registry.identify(&manager.path)?;
    Ok(
        json!({"shortcut":shortcut(&manager.path).is_ok(),"manager":manager.path,"repaired":repaired}),
    )
}

#[tauri::command]
async fn setup(window: tauri::WebviewWindow, action: String) -> Result<Value, String> {
    super::authorize(&window)?;
    match action.as_str() {
        "inspect"=>{
            let packages=desktop::inspect(&kit().map_err(|_|INVALID)?).map_err(|_|INVALID)?;
            Ok(json!({"packages":packages,"testing":platform::testing_kit()}))
        }
        "install"=>tauri::async_runtime::spawn_blocking(install).await.map_err(|_|INVALID)?
            .map_err(|e|if e.kind()==io::ErrorKind::WouldBlock {
                "Quit Neural Hub and your suite editors, let running jobs finish and close any other installer. Then try again.".into()
            } else {"Setup failed. Check the files, disk space and write permissions.".into()}),
        "open"=>{
            let registry=Registry::load(&platform::root().map_err(|_|INVALID)?).map_err(|_|INVALID)?;
            registry.launch("manager").map_err(|_|INVALID)?;
            let _=window.close();
            Ok(Value::Null)
        }
        "close"=>{let _=window.close();Ok(Value::Null)}
        _=>Err("POLICY_DENIED".into())
    }
}

pub fn configure(ctx: &mut tauri::Context<tauri::Wry>) -> bool {
    if platform::testing_kit() {
        ctx.config_mut().identifier =
            format!("studio.neural.hub.testing.k{}", platform::testing_id());
        ctx.config_mut().app.windows[0].title = "Neural Hub (Test)".into();
    }
    if kit().is_err() {
        return false;
    }
    let window = &mut ctx.config_mut().app.windows[0];
    window.title = SETUP.into();
    window.url = tauri::WebviewUrl::App("setup.html".into());
    window.width = 655.0;
    window.min_width = Some(510.0);
    window.height = 603.0;
    true
}

pub fn setup_window(ctx: tauri::Context<tauri::Wry>) {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![setup])
        .run(ctx)
        .expect("Cannot open setup");
}

/// Keep slow update requests off the manager's main broker connection.
pub async fn updates(online: bool) -> Result<Value, String> {
    let feed = if online {
        let mut client = hub_client::Client::open().await?;
        Some(client.request("updates.desktop", json!({})).await?)
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || {
        let offers = match feed {
            None => desktop::updates::local(),
            Some(value) => desktop::updates::published(value),
        }
        .map_err(|_| "INVALID_RELEASE")?;
        Ok(json!(offers))
    })
    .await
    .map_err(|_| "HUB_UNAVAILABLE")?
}

pub async fn apps(editor: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(id) = editor {
            desktop::launch_editor(&id).map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    "EDITOR_MISSING"
                } else {
                    "EDITOR_CHANGED"
                }
            })?;
            return Ok(Value::Null);
        }
        let root = platform::root().map_err(|_| "HUB_UNAVAILABLE")?;
        let reg = Registry::load(&root).map_err(|_| "HUB_UNAVAILABLE")?;
        let list = reg
            .builds
            .into_iter()
            .filter(|b| desktop::PACKAGES[1..].contains(&b.role.as_str()))
            .map(|b| json!({"id":b.role,"version":b.version,"present":b.path.is_file()}))
            .collect::<Vec<_>>();
        Ok(json!({"apps":list,"testing":platform::testing_kit()}))
    })
    .await
    .map_err(|_| "HUB_UNAVAILABLE")?
    .map_err(str::to_string)
}

// Native CI runs the actual manager and broker without driving a visible window.
// These entry points exist only in the isolated internal kit.
pub fn check_mode() {
    if !platform::testing_kit() {
        return;
    }
    if let Some(arg) = env::args_os().nth(1) {
        if arg == "--test-updates-none" || arg == "--test-updates-new" {
            let result = (|| -> io::Result<bool> {
                let feed = env::args_os().nth(2).ok_or_else(platform::denied)?;
                let bytes = std::fs::read(feed)?;
                let remote = desktop::updates::published(hub_client::wire::parse(&bytes)?)?;
                let local = desktop::updates::local()?;
                let expected = usize::from(arg == "--test-updates-new");
                Ok(remote.len() == expected
                    && local.len() == expected
                    && json!(remote) == json!(local))
            })();
            std::process::exit(if matches!(result, Ok(true)) { 0 } else { 1 });
        }
        if arg == "--test-install" && kit().is_ok() {
            std::process::exit(if matches!(install(),Ok(v) if v["shortcut"]==true) {
                0
            } else {
                1
            })
        }
        if arg == "--test-connection" && kit().is_err() {
            let ok = tauri::async_runtime::block_on(async {
                let mut client = hub_client::Client::open().await?;
                let state = client.request("state.snapshot", json!({})).await?;
                let help = client.request("help.info", json!({})).await?;
                if client.app != "manager"
                    || !state["catalog"].is_array()
                    || !help["model"].is_object()
                {
                    return Err(String::from("Unexpected manager response"));
                }
                Ok(())
            });
            std::process::exit(if ok.is_ok() { 0 } else { 1 })
        }
    }
}
