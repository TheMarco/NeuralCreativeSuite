use super::*;
use std::collections::HashSet;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};
pub(super) fn database(online: bool) -> (tempfile::TempDir, Db) {
    let d = tempfile::tempdir().unwrap();
    let mut hub = Hub::open(d.path()).unwrap();
    if online {
        hub.request("manager", "m", "settings.set", &json!({"offline":false}))
            .unwrap();
    }
    (d, Arc::new(Mutex::new(hub)))
}
#[tokio::test]
async fn update_checks_require_the_manager_no_arguments_and_online_mode() {
    let (_d, db) = database(false);
    assert_eq!(
        desktop_updates(db.clone(), "manager", &json!({})).await,
        Err(OFFLINE)
    );
    assert_eq!(
        desktop_updates(db.clone(), "ovp", &json!({})).await,
        Err(Error("PEER_DENIED"))
    );
    assert_eq!(
        desktop_updates(db.clone(), "manager", &json!({"url":"https://example.com"})).await,
        Err(BAD)
    );
    assert_eq!(
        mac_updates(db.clone(), "manager", &json!({})).await,
        Err(OFFLINE)
    );
    assert_eq!(
        mac_updates(db.clone(), "chroma", &json!({})).await,
        Err(Error("PEER_DENIED"))
    );
    assert_eq!(
        mac_updates(db, "manager", &json!({"url":"https://example.com"})).await,
        Err(BAD)
    );
}

#[test]
fn catalog_profiles_cover_every_server_and_pin_destinations() {
    let v = profiles::definitions().unwrap();
    let profiles = v.as_array().unwrap();
    let mut seen = HashSet::new();
    for row in profiles {
        let id = field(row, "id").unwrap();
        assert!(seen.insert(id));
        let mode = field(&json!({"m":row["modes"][0]}), "m")
            .unwrap()
            .to_string();
        if id == "custom.http" || id == "chroma.comfyui-local" || mode == "stdio" {
            continue;
        }
        let mut p = json!({"provider":id,"mode":mode});
        if mode == "key" {
            p["secret"] = json!("fixture")
        }
        let c = Config::parse(p.clone()).unwrap();
        assert_eq!(
            c.endpoint.unwrap(),
            Url::parse(row["address"].as_str().unwrap()).unwrap()
        );
        p["address"] = json!("https://example.com/mcp");
        assert!(Config::parse(p).is_err());
        for mode in row["modes"].as_array().unwrap() {
            let mut p = json!({"provider":id,"mode":mode});
            if mode == "key" || mode == "token" {
                assert!(Config::parse(p.clone()).is_err());
                p["secret"] = if id == "chroma.scenario" && mode == "key" {
                    json!("fixture:secret")
                } else {
                    json!("fake-test")
                };
            }
            assert!(Config::parse(p).is_ok(), "{id} {mode}")
        }
    }
    assert_eq!(profiles.len(), 17);
    for p in catalog::cards("manager")
        .iter()
        .filter(|p| p["offline"] != true)
    {
        assert!(seen.contains(p["id"].as_str().unwrap()))
    }
    assert!(Config::parse(json!({"provider":"chroma.bfl","mode":"none"})).is_err());
    assert!(
        Config::parse(json!({"provider":"chroma.bfl","mode":"key","secret":"old-key"})).is_err()
    );
    assert!(Config::parse(
        json!({"provider":"chroma.fal","mode":"key","secret":"test\r\nheader: value"})
    )
    .is_err());
}
#[test]
fn private_hosts_and_changed_legacy_targets_are_rejected() {
    for a in [
        "http://example.org",
        "https://host@public.net",
        "https://169.254.169.254/",
        "https://10.0.0.1",
        "https://[::ffff:127.0.0.1]/",
        "https://[::1]",
        "https://localhost",
        "https://user:secret@x.net",
        "https://public.net/mcp?token=t",
        "https://public.net#fragment",
        "https://127.1",
        "https://unix.local",
    ] {
        assert!(net::address(a, false).is_err(), "{a}")
    }
    assert!(net::address("https://example.org:443/mcp", false).is_ok());
    for a in [
        "http://127.1:80",
        "http://127.1",
        "http://0x7f000001",
        "http://0.0.0.0",
        "http://127.0.0.1.example.org",
        "https://example.org",
        "http://[::ffff:127.0.0.1]",
    ] {
        assert!(net::address(a, true).is_err(), "{a}")
    }
    for a in [
        "http://localhost:80/mcp",
        "http://localhost:8188",
        "http://127.0.0.1:8188/mcp",
        "http://[::1]:9123/",
    ] {
        assert!(net::address(a, true).is_ok(), "{a}")
    }
    let u = Url::parse("https://mcp.replicate.com/sse").unwrap();
    assert!(net::legacy_target(&u, "/messages/?session_id=abc-123").is_ok());
    for bad in [
        "https://evil.net/messages?session_id=a",
        "/delete?sessionId=1",
        "/messages?foo=a",
        "/messages?sessionId=1&sessionId=2",
        "/messages?sessionId=f%0a",
    ] {
        assert!(net::legacy_target(&u, bad).is_err())
    }
    assert!(local::Program::parse(&json!({"path":"","args":[]})).is_err());
    assert!(local::Program::parse(&json!({"path":"/tmp/fake","args":["--api-key"]})).is_err());
    assert!(local::inspect(local::Program {
        path: "/bin/zsh".into(),
        args: vec![],
        digest: "".into()
    })
    .is_err());
}
pub(super) async fn read(listener: &TcpListener) -> (TcpStream, String, Value) {
    let (mut conn, _) = listener.accept().await.unwrap();
    let mut reader = BufReader::new(&mut conn);
    let mut header = String::new();
    while !header.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut header).await.unwrap() > 0);
    }
    let lower = header.to_ascii_lowercase();
    let len: usize = lower
        .lines()
        .find_map(|s| s.strip_prefix("content-length: "))
        .unwrap_or("0")
        .parse()
        .unwrap();
    let mut b = vec![0; len];
    reader.read_exact(&mut b).await.unwrap();
    let json = if len == 0 {
        Value::Null
    } else {
        serde_json::from_slice(&b).unwrap()
    };
    (conn, header, json)
}
pub(super) async fn send(mut s: TcpStream, code: u16, extra: &str, body: &str) {
    let data = format!(
        "HTTP/1.1 {code} Reply\r\nConnection: close\r\n{extra}Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(data.as_bytes()).await.unwrap();
}
fn call_url(l: &TcpListener) -> Value {
    json!({"provider":"custom.http","mode":"none","local":true,"label":"Test server",
        "address":format!("http://{}/mcp",l.local_addr().unwrap())})
}
async fn finish(session: &mut DirectorySession, db: &Db, p: &Value) -> Result<Value> {
    for _ in 0..500 {
        let v = session
            .request(db.clone(), "servers.progress", p.clone())
            .await?;
        if v["phase"] == "connected" {
            return Ok(v);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("setup took too long")
}

#[tokio::test]
async fn loopback_session_verifies_tools_and_clears_access() {
    for provider in ["custom.http", "chroma.comfyui-local"] {
        check_loopback_directory(provider).await;
    }
}

async fn check_loopback_directory(provider: &str) {
    let (_d, db) = database(true);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = call_url(&l);
    config["provider"] = json!(provider);
    let fake = tokio::spawn(async move {
        for step in 0..3 {
            let (s, h, p) = read(&l).await;
            assert!(h.contains("mcp-protocol-version: 2026-07-28"));
            assert!(h.contains(&format!("mcp-method: {}", p["method"].as_str().unwrap())));
            assert!(!h.contains("authorization:"));
            assert_eq!(
                p["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"],
                MODERN
            );
            let result = match step {
                0 => {
                    assert_eq!(p["method"], "server/discover");
                    json!({"serverInfo":{"name":"My server","version":"1"},"capabilities":{"tools":{}}})
                }
                1 => {
                    assert_eq!(p["method"], "tools/list");
                    json!({"tools":[{"name":"alpha","description":"untrusted","inputSchema":{"type":"object"}}],"nextCursor":"page2"})
                }
                _ => {
                    assert_eq!(p["params"]["cursor"], "page2");
                    json!({"tools":[{"name":"beta","inputSchema":{"type":"object"}}]})
                }
            };
            let rpc = json!({"jsonrpc":"2.0","id":p["id"],"result":result}).to_string();
            if step == 1 {
                send(
                    s,
                    200,
                    "Content-Type: text/event-stream\r\n",
                    &format!(": hello\r\n\r\nevent: message\r\ndata: {rpc}\r\n\r\n"),
                )
                .await;
            } else {
                send(s, 200, "Content-Type: application/json\r\n", &rpc).await
            }
        }
    });
    let mut session = DirectorySession::default();
    let start = session
        .request(db.clone(), "servers.start", config)
        .await
        .unwrap();
    let v = finish(&mut session, &db, &start).await.unwrap();
    fake.await.unwrap();
    assert_eq!(v["account"]["count"], 2);
    let p = json!({"account":v["account"]["id"]});
    let tools = session
        .request(db.clone(), "servers.tools", p.clone())
        .await
        .unwrap();
    assert_eq!(tools["tools"], json!(["alpha", "beta"]));
    assert!(!tools.to_string().contains("untrusted"));
    let mut other = DirectorySession::default();
    assert_eq!(
        other.request(db.clone(), "servers.tools", p.clone()).await,
        Err(MISSING)
    );
    session
        .request(db.clone(), "servers.disconnect", p.clone())
        .await
        .unwrap();
    assert_eq!(
        session.request(db.clone(), "servers.tools", p).await,
        Err(MISSING)
    );
}
#[tokio::test]
async fn legacy_initialization_negotiates_and_closes_session() {
    let (_d, db) = database(true);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let config = call_url(&l);
    let fake = tokio::spawn(async move {
        for step in 0..5 {
            let (s, h, p) = read(&l).await;
            if step >= 2 {
                assert!(h.contains("mcp-session-id: example-a"));
                assert!(h.contains("mcp-protocol-version: 2025-06-18"))
            }
            match step {
                0 => send(s, 400, "", "").await,
                1 => {
                    assert_eq!(p["method"], "initialize");
                    let result = json!({"serverInfo":{"name":"Legacy"},"protocolVersion":"2025-06-18","capabilities":{"tools":{}}});
                    send(
                        s,
                        200,
                        "Content-Type: application/json\r\nMcp-Session-Id: example-a\r\n",
                        &json!({"jsonrpc":"2.0","id":p["id"],"result":result}).to_string(),
                    )
                    .await;
                }
                2 => {
                    assert_eq!(p["method"], "notifications/initialized");
                    assert!(p.get("id").is_none());
                    send(s, 202, "", "").await
                }
                3 => {
                    assert_eq!(p["method"], "tools/list");
                    send(
                        s,
                        200,
                        "Content-Type: application/json\r\n",
                        &json!({"jsonrpc":"2.0","id":p["id"],"result":{"tools":[]}}).to_string(),
                    )
                    .await
                }
                _ => {
                    assert!(h.starts_with("DELETE /mcp "));
                    send(s, 204, "", "").await
                }
            }
        }
    });
    let mut session = DirectorySession::default();
    let start = session
        .request(db.clone(), "servers.start", config)
        .await
        .unwrap();
    let v = finish(&mut session, &db, &start).await.unwrap();
    assert_eq!(v["account"]["revision"], "2025-06-18");
    fake.await.unwrap();
}
#[tokio::test]
async fn authentication_outage_and_modern_errors_never_downgrade() {
    let (_d, db) = database(true);
    for (code, kind) in [
        (401, "AUTH_REQUIRED"),
        (403, "SCOPE_REQUIRED"),
        (429, "RATE_LIMITED"),
        (503, "SERVICE_DOWN"),
        (302, "REDIRECT_BLOCKED"),
        (400, "MCP_VERSION"),
    ] {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let c = Config::parse(call_url(&l)).unwrap();
        let (sender, client) = mpsc::channel(1);
        let progress = Progress {
            phase: Arc::new(Mutex::new(Phase::Checking)),
            client,
        };
        let fake = async {
            let (s, _, p) = read(&l).await;
            send(s,code,"Content-Type: application/json\r\nLocation: https://example.com/\r\n",&json!({"jsonrpc":"2.0","id":p["id"],"error":{"code":-32022,"data":{"supported":["2030-01-01"]}}}).to_string()).await
        };
        let (_, result) = tokio::join!(fake, c.verify(Some(progress), Policy(db.clone())));
        assert_eq!(result.err(), Some(Error(kind)));
        drop(sender);
    }
}
#[tokio::test]
async fn offline_cancel_and_revoke_are_enforced() {
    let (_d, db) = database(false);
    let mut session = DirectorySession::default();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    assert_eq!(
        session
            .request(db.clone(), "servers.start", call_url(&l))
            .await,
        Err(OFFLINE)
    );
    db.lock()
        .unwrap()
        .request("manager", "m", "settings.set", &json!({"offline":false}))
        .unwrap();
    let start = session
        .request(db.clone(), "servers.start", call_url(&l))
        .await
        .unwrap();
    let (mut s, _, _) = read(&l).await;
    session
        .request(db.clone(), "servers.cancel", start.clone())
        .await
        .unwrap();
    assert_eq!(
        session.request(db.clone(), "servers.progress", start).await,
        Err(MISSING)
    );
    let mut byte = [0];
    assert_eq!(
        timeout(Duration::from_secs(2), s.read(&mut byte))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    session
        .request(
            db.clone(),
            "servers.disconnect",
            json!({"account":"google.design"}),
        )
        .await
        .unwrap();
    let mut h = db.lock().unwrap();
    let op = catalog::lookup("palette.generate.v1").unwrap();
    assert!(h.grant("chroma", op).is_err());
    assert!(h.grant("manager", op).is_err());
    h.google_enabled(true).unwrap();
    assert!(h.grant("chroma", op).is_ok());
    assert!(h
        .request("chroma", "s", "servers.start", &json!({}))
        .is_err());
}

mod providers;
