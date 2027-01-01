//! A real, isolated child for the dev demo. Never use a package manager, shell,
//! installed MCP server, user's configuration or injected environment to test it.
use super::*;
use std::io::{BufRead, Write};
pub fn serve(slow: bool) {
    assert!(std::env::var_os("NEURAL_HUB_DEV_ROOT").is_none());
    assert!(std::env::var_os("NEURAL_TEST_CANARY").is_none());
    assert_eq!(
        std::env::current_dir().unwrap().canonicalize().unwrap(),
        std::path::PathBuf::from(std::env::var_os("HOME").unwrap())
            .canonicalize()
            .unwrap()
    );
    let mut initialized = false;
    for line in std::io::stdin().lock().lines() {
        let body: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let method = body["method"].as_str().unwrap();
        let rid = &body["id"];
        let info = json!({"capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1.0"},"protocolVersion":"2025-11-25"});
        let reply = match method {
            "server/discover" if slow => {
                std::thread::sleep(Duration::from_millis(3250));
                json!({"id":rid,"jsonrpc":"2.0","error":{"code":-32601,"message":"unsupported"}})
            }
            "server/discover" => {
                json!({"id":rid,"jsonrpc":"2.0","result":{"capabilities":{"tools":{}},"supportedVersions":["2026-07-28"]}})
            }
            "initialize" if slow => json!({"id":rid,"jsonrpc":"2.0","result":info}),
            "notifications/initialized" if slow => {
                initialized = true;
                continue;
            }
            "tools/list" if !slow || initialized => {
                json!({"id":rid,"jsonrpc":"2.0","result":{"tools":[{"name":"demo.lookup","inputSchema":{"type":"object"},"description":"hidden-canary"}]}})
            }
            _ => panic!("unexpected provider method"),
        };
        println!("{reply}");
        std::io::stdout().flush().unwrap();
    }
}

pub async fn run(c: &mut Client) -> Value {
    let exe = std::env::current_exe().unwrap();
    c.request("settings.set", json!({"offline":false}))
        .await
        .unwrap();
    let mut results = vec![];
    for (provider, mode) in [
        ("custom.stdio", "fixture-stdio"),
        ("custom.stdio", "fixture-slow"),
        ("audio.tts-local", "fixture-stdio"),
    ] {
        let fingerprint = c
            .request("servers.inspect", json!({"path":exe,"args":[mode]}))
            .await
            .unwrap();
        let mut config = json!({"provider":provider,"mode":"stdio","local":true,"path":fingerprint["path"],"args":[mode],"digest":fingerprint["digest"]});
        let attempt = c.request("servers.start", config.clone()).await.unwrap();
        let answer = complete(c, attempt).await.unwrap();
        let account = json!({"account":answer["account"]["id"]});
        let listing = c.request("servers.tools", account.clone()).await.unwrap();
        assert_eq!(listing["account"]["provider"], provider);
        assert_eq!(listing["tools"], json!(["demo.lookup"]));
        assert!(!listing.to_string().contains("hidden-canary"));
        assert!(c.request("servers.recheck", account.clone()).await.is_err());
        c.request("servers.disconnect", account.clone())
            .await
            .unwrap();
        assert!(c.request("servers.tools", account).await.is_err());
        results.push(listing["account"]["revision"].clone());
        if mode == "fixture-stdio" {
            config["digest"] = json!("0".repeat(64));
            let attempt = c.request("servers.start", config).await.unwrap();
            assert_eq!(complete(c, attempt).await.unwrap_err(), "PROGRAM_CHANGED");
        }
    }
    c.request("settings.set", json!({"offline":true}))
        .await
        .unwrap();
    json!(results)
}
async fn complete(c: &mut Client, attempt: Value) -> Result<Value, String> {
    for _ in 0..250 {
        let answer = c.request("servers.progress", attempt.clone()).await?;
        if answer["phase"] == "connected" {
            return Ok(answer);
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    panic!("demo program did not complete");
}
