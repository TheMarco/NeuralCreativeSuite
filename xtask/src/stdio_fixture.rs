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

// The native intake test launches this executable as an unlisted MCP program.
// Its four tools carry no provider IDs or meaningful tool names.
pub fn media_server() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use hub_core::catalog;
    let media = [
        ("a", "image/png"),
        ("b", "audio/wav"),
        ("c", "video/mp4"),
        ("d", "image/svg+xml"),
    ];
    for line in std::io::stdin().lock().lines() {
        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let result = match v["method"].as_str().unwrap() {
            "server/discover" => {
                json!({"serverInfo":{"name":"test","version":"1"},"capabilities":{"tools":{}}})
            }
            "tools/list" => json!({"tools":media.iter().map(|(id,mime)|json!({
                "name":id,"inputSchema":{"type":"object","properties":{"prompt":{"type":"string"}},"required":["prompt"]},
                "outputSchema":{"type":"object","properties":{"data":{"type":"string","contentMediaType":mime}}}
            })).collect::<Vec<_>>() }),
            "tools/call" => {
                assert_eq!(v["params"]["arguments"], json!({"prompt":"offline test"}));
                let name = v["params"]["name"].as_str().unwrap();
                let file=match name {
                    "a"=>catalog::execute(catalog::lookup("image.swatch.v1").unwrap(),&json!({"seed":"#336699"})).unwrap().media.unwrap().1,
                    "b"=>catalog::execute(catalog::lookup("audio.tone.v1").unwrap(),&json!({"duration":0.25,"frequency":440})).unwrap().media.unwrap().1,
                    "c"=>include_bytes!("../../fixtures/editor/gray.mp4").to_vec(),
                    "d"=>br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8"/></svg>"#.to_vec(),
                    _=>panic!("unexpected tool")
                };
                json!({"structuredContent":{"data":STANDARD.encode(file)}})
            }
            _ => panic!("unexpected method"),
        };
        println!("{}", json!({"jsonrpc":"2.0","id":v["id"],"result":result}));
        std::io::stdout().flush().unwrap();
    }
}

pub async fn media_check(agent: bool) {
    assert!(std::env::var_os("NEURAL_HUB_DEV_ROOT").is_some());
    let mut c = Client::open().await.unwrap();
    if c.app != "manager" {
        let kinds = match c.app.as_str() {
            "audacity" => vec!["audio.wav.v1"],
            "ovp" => vec!["video.mp4.v1", "image.png.v1", "audio.wav.v1"],
            "chroma" => vec!["image.png.v1", "paletteRoles.v1"],
            "vektor" => vec!["svg.v1", "paletteRoles.v1"],
            _ => panic!("unexpected editor"),
        };
        c.request(
            "composer.open",
            json!({"acceptedKinds":kinds,"localContextId":id(),"inputIds":[]}),
        )
        .await
        .unwrap();
        return;
    }
    c.request("settings.set", json!({"offline":false}))
        .await
        .unwrap();
    let exe = std::env::current_exe().unwrap();
    let fp = c
        .request(
            "servers.inspect",
            json!({"path":exe,"args":["fixture-media"]}),
        )
        .await
        .unwrap();
    let start=c.request("servers.start",json!({"provider":"custom.stdio","mode":"stdio","local":true,"path":fp["path"],"args":fp["args"],"digest":fp["digest"]})).await.unwrap();
    let info = complete(&mut c, start).await.unwrap();
    assert_eq!(
        info["account"]["editorTools"],
        json!({"audacity":1,"ovp":3,"chroma":1,"vektor":1})
    );
    if agent {
        // Only a disposable development profile and our own fixture are used.
        // Wait for all four enrolled processes to submit their own requests.
        for _ in 0..600 {
            let snapshot = c.request("state.snapshot", json!({})).await.unwrap();
            if snapshot["requests"]
                .as_array()
                .unwrap()
                .iter()
                // Plan proposals are deliberately withdrawn by each receiver.
                // Only the subsequent single request is a fixture approval.
                .filter(|r| r["state"] == "open" && r["planId"].is_null())
                .count()
                == 4
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    let requests = c.request("state.snapshot", json!({})).await.unwrap();
    let offers = requests["requests"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|offer| offer["state"] == "open")
        .collect::<Vec<_>>();
    assert_eq!(offers.len(), 4);
    for offer in offers {
        let allowed = c
            .request("servers.actions", json!({"id":offer["id"]}))
            .await
            .unwrap();
        let actions = allowed["actions"].as_array().unwrap();
        let target = match offer["app"].as_str().unwrap() {
            "chroma" => "a",
            "audacity" => "b",
            "ovp" => "c",
            "vektor" => "d",
            _ => panic!(),
        };
        assert_eq!(actions.len(), if !agent && target == "c" { 3 } else { 1 });
        let t = actions.iter().find(|v| v["name"] == target).unwrap();
        assert_eq!(t["program"]["digest"], fp["digest"]);
        if agent {
            assert_eq!(t["agentEntries"], json!({"prompt":"offline test"}));
        }
        let job=c.request("servers.create",json!({"id":offer["id"],"account":t["account"],"token":t["token"],"programDigest":fp["digest"],"args":{"prompt":"offline test"},"consent":"once"})).await.unwrap();
        for i in 0..300 {
            let s = c.request("state.snapshot", json!({})).await.unwrap();
            let j = s["jobs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["jobId"] == job["jobId"])
                .unwrap();
            if j["state"] == "ready" {
                break;
            }
            assert!(
                i < 299 && (j["state"] == "dispatching" || j["state"] == "queued"),
                "{j}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}
