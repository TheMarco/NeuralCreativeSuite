//! A real read-only MCP child process on each native runner. The same test
//! executable doubles as a small, deterministic server (no external service).
use hub_core::{mcp::DirectorySession, Error, Hub, Result};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    sync::{Arc, Mutex},
    time::Duration,
};

fn serve() {
    assert!(env::var_os("CARGO_MANIFEST_DIR").is_none());
    assert_eq!(
        env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap()
            .canonicalize()
            .unwrap(),
        env::current_dir().unwrap().canonicalize().unwrap()
    );
    // Reproduce the case where a launcher starts another process that
    // keeps the staged executable and working directory open.
    let mut helper = std::process::Command::new(env::current_exe().unwrap())
        .arg("--sample-helper")
        .spawn()
        .unwrap();
    for line in io::stdin().lock().lines() {
        let msg: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let result = match msg["method"].as_str().unwrap() {
            "server/discover" => {
                json!({"serverInfo":{"name":"Studio sample","version":"1"},"capabilities":{"tools":{}}})
            }
            "tools/list" => {
                json!({"tools":[{"name":"read_palette","inputSchema":{"type":"object"}}]})
            }
            _ => panic!("Unexpected method"),
        };
        println!(
            "{}",
            json!({"jsonrpc":"2.0","id":msg["id"],"result":result})
        );
        io::stdout().flush().unwrap();
    }
    let _ = helper.wait();
}

type Db = Arc<Mutex<Hub>>;
async fn prepare(s: &mut DirectorySession, db: &Db, config: &Value) -> Result<Value> {
    let start = s
        .request(db.clone(), "servers.start", config.clone())
        .await?;
    for _ in 0..500 {
        let current = s.request(db.clone(), "servers.poll", start.clone()).await?;
        if current["phase"] == "ready" {
            return Ok(start);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("Local program did not complete")
}

async fn connect(s: &mut DirectorySession, db: &Db, config: &Value) -> Result<Value> {
    let start = prepare(s, db, config).await?;
    s.request(db.clone(), "servers.progress", start).await
}

async fn test() {
    let temp = tempfile::tempdir().unwrap();
    let mut hub = Hub::open(temp.path()).unwrap();
    hub.request("manager", "test", "settings.set", &json!({"offline":false}))
        .unwrap();
    let db = Arc::new(Mutex::new(hub));
    let program = temp
        .path()
        .join(format!("Sample server{}", env::consts::EXE_SUFFIX));
    fs::copy(env::current_exe().unwrap(), &program).unwrap();
    let mut s = DirectorySession::default();
    let request = json!({"path":program,"args":["--sample-stdio"]});
    let mut config = s
        .request(db.clone(), "servers.inspect", request)
        .await
        .unwrap();
    config["provider"] = json!("custom.stdio");
    config["mode"] = json!("stdio");
    config["local"] = json!(true);
    config["label"] = json!("Sample");
    let late = prepare(&mut s, &db, &config).await.unwrap();
    let mut state = json!({"offline": false});
    s.snapshot(&mut state).unwrap();
    assert_eq!(state["servers"], json!([]));
    s.request(db.clone(), "servers.cancel", late.clone())
        .await
        .unwrap();
    assert_eq!(
        s.request(db.clone(), "servers.progress", late).await,
        Err(Error("CONNECTION_EXPIRED"))
    );
    let connected = connect(&mut s, &db, &config).await.unwrap();
    let params = json!({"account":connected["account"]["id"]});
    let result = s
        .request(db.clone(), "servers.tools", params.clone())
        .await
        .unwrap();
    assert_eq!(result["tools"], json!(["read_palette"]));
    assert_eq!(
        s.request(db.clone(), "servers.recheck", params.clone())
            .await,
        Err(Error("LOCAL_APPROVAL"))
    );
    s.request(db.clone(), "servers.disconnect", params)
        .await
        .unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(program)
        .unwrap()
        .write_all(b"changed")
        .unwrap();
    assert_eq!(
        connect(&mut s, &db, &config).await,
        Err(Error("PROGRAM_CHANGED"))
    );
    println!("Verified local approval, discovery, disconnect and changed-file refusal.");
}

fn main() {
    if env::args().nth(1).as_deref() == Some("--sample-helper") {
        std::thread::sleep(Duration::from_secs(8));
    } else if env::args().nth(1).as_deref() == Some("--sample-stdio") {
        serve();
    } else {
        let sandbox = tempfile::tempdir().unwrap();
        // The test process has one thread at this point and owns this directory.
        for key in ["TMPDIR", "TEMP", "TMP"] {
            env::set_var(key, sandbox.path());
        }
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(test());
        assert!(
            !fs::read_dir(sandbox.path())
                .unwrap()
                .flatten()
                .any(|item| item
                    .file_name()
                    .to_string_lossy()
                    .starts_with("neuralhub-local-")),
            "Staged server files were left behind"
        );
    }
}
