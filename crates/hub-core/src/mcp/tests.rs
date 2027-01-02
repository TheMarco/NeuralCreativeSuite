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

#[tokio::test]
async fn independent_editors_share_one_unknown_server_and_review_only_their_media() {
    exercise_editor_intake(false).await
}

#[tokio::test]
async fn agent_provider_round_trip_requires_exact_approval_and_document() {
    exercise_editor_intake(true).await
}
async fn exercise_editor_intake(agent: bool) {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::io::Read;
    let (_d, db) = database(true);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = call_url(&listener);
    config["trustRoutineReads"] = json!(agent);
    let fake = tokio::spawn(async move {
        let mut calls = vec![];
        while calls.len() < 4 {
            let (s, h, p) = read(&listener).await;
            assert!(!h.contains("authorization:"));
            let result = match p["method"].as_str().unwrap() {
                "server/discover" => {
                    json!({"serverInfo":{"name":"Mixed studio","version":"1"},"capabilities":{"tools":{}}})
                }
                "tools/list" => {
                    let mut tools=["creative_generate_speech","textToVideo","generate_image","unlisted_brush","delete_audio","list_images"].iter().map(|name|{
                        let mut tool=json!({"name":name,"description":"untrusted text","inputSchema":{"type":"object","required":["prompt"],"properties":{"prompt":{"type":"string"},"secret":{"type":"string","default":"do not forward"}}}});
                        if *name=="unlisted_brush"{tool["outputSchema"]=json!({"type":"object","properties":{"data":{"type":"string","contentMediaType":"image/svg+xml"}}});}
                        tool
                    }).collect::<Vec<_>>();
                    if agent {
                        tools.push(json!({"name":"list_models","inputSchema":{"type":"object","properties":{}}}));
                    }
                    json!({"tools":tools})
                }
                "tools/call" if agent && p["params"]["name"] == "list_models" => {
                    assert_eq!(p["params"]["arguments"], json!({}));
                    json!({"structuredContent":{"models":[{"name":"Atlas"}]}})
                }
                "tools/call" => {
                    assert_eq!(p["params"]["arguments"], json!({"prompt":"fixture"}));
                    let tool = p["params"]["name"].as_str().unwrap();
                    assert!(h
                        .to_lowercase()
                        .contains(&format!("mcp-name: {}", tool.to_lowercase())));
                    assert!(!calls.contains(&tool.to_string()));
                    calls.push(tool.to_string());
                    let (mime,body)=match tool{
                        "textToVideo"=>("video/mp4",include_bytes!("../../../../fixtures/editor/gray.mp4").to_vec()),
                        "unlisted_brush"=>("image/svg+xml",br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M2 3L6 8"/></svg>"#.to_vec()),
                        "creative_generate_speech"=>catalog::execute(catalog::lookup("audio.tone.v1").unwrap(),&json!({"frequency":220,"duration":0.1})).unwrap().media.unwrap(),
                        "generate_image"=>catalog::execute(catalog::lookup("image.swatch.v1").unwrap(),&json!({"seed":"#337788"})).unwrap().media.unwrap(),
                        _=>panic!("unapproved call")
                    };
                    json!({"content":[{"type":"resource","resource":{"mimeType":mime,"blob":STANDARD.encode(body)}}]})
                }
                _ => panic!("unexpected MCP method"),
            };
            let reply = json!({"jsonrpc":"2.0","id":p["id"],"result":result}).to_string();
            if p["method"] == "tools/call" && p["params"]["name"] == "textToVideo" {
                let note = format!(
                    "data: {}\n\n",
                    json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progress":1}})
                );
                send(
                    s,
                    200,
                    "Content-Type: text/event-stream\r\n",
                    &format!("{}data: {reply}\n\n", note.repeat(100)),
                )
                .await;
            } else {
                send(s, 200, "Content-Type: application/json\r\n", &reply).await;
            }
        }
    });
    let mut session = DirectorySession::default();
    let start = session
        .request(db.clone(), "servers.start", config)
        .await
        .unwrap();
    let connected = finish(&mut session, &db, &start).await.unwrap();
    let account = &connected["account"]["id"];
    assert_eq!(
        connected["account"]["editorTools"],
        json!({"ovp":3,"audacity":1,"vektor":1,"chroma":1})
    );
    let apps = [
        ("ovp", "video.mp4.v1", "video/mp4"),
        ("audacity", "audio.wav.v1", "audio/wav"),
        ("vektor", "svg.v1", "image/svg+xml"),
        ("chroma", "image.png.v1", "image/png"),
    ];
    let mut video_token = Value::Null;
    let mut last_asset = String::new();
    for (app, kind, mime) in apps {
        let request = |method: &str, p: Value| {
            db.lock()
                .unwrap()
                .request(app, "session", method, &p)
                .unwrap()
                .value
        };
        let context = id();
        let call =
            |name: &str, args: Value| json!({"name":name,"context":context,"arguments":args});
        let reject = |p: Value| {
            assert!(db
                .lock()
                .unwrap()
                .request(app, "session", "agent.invoke", &p)
                .is_err())
        };
        let offer = if agent {
            let providers = request("agent.invoke", call("hub_list_providers", json!({})));
            assert_eq!(providers["providers"][0]["providerId"], *account);
            let tools = request(
                "agent.invoke",
                call("hub_list_tools", json!({"providerId":account})),
            );
            let rows = tools["tools"].as_array().unwrap();
            assert_eq!(rows.len(), if app == "ovp" { 6 } else { 2 });
            let step = |name: &str| {
                rows.iter()
                    .find(|v| v["kind"] == kind && v["step"] == name)
                    .unwrap()
            };
            let lookup = step("catalog");
            assert_eq!(lookup["approval"], "automatic", "{app}");
            let lookup_call = call(
                "hub_execute_tool",
                json!({"toolId":lookup["toolId"],"requestId":id(),"arguments":{}}),
            );
            let receipt = request("agent.invoke", lookup_call);
            assert_eq!(receipt["state"], "queued", "{app}");
            timeout(Duration::from_secs(1), session.automatic_requested())
                .await
                .unwrap();
            session.process_automatic(db.clone()).unwrap();
            let poll = call("hub_job_status", json!({"jobId":receipt["jobId"]}));
            let result = timeout(Duration::from_secs(5), async {
                loop {
                    let status = request("agent.invoke", poll.clone());
                    if !matches!(status["state"].as_str(), Some("queued" | "dispatching")) {
                        break status;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(result["state"], "completed", "{app} {result}");
            assert_eq!(result["result"]["models"][0]["name"], "Atlas");
            let t = step("generate");
            assert_eq!(t["approval"], "once", "{app}");
            let schema = request(
                "agent.invoke",
                call("hub_get_tool_schema", json!({"toolId":t["toolId"]})),
            );
            assert_eq!(schema["inputSchema"]["required"], json!(["prompt"]));
            assert!(!schema.to_string().contains("secret"));
            let args =
                json!({"toolId":t["toolId"],"requestId":id(),"arguments":{"prompt":"fixture"}});
            let mut bad = args.clone();
            bad["arguments"]["secret"] = json!("no");
            reject(call("hub_execute_tool", bad));
            let mut injected = args.clone();
            injected["consent"] = json!("once");
            reject(call("hub_execute_tool", injected));
            let run = call("hub_execute_tool", args);
            let result = request("agent.invoke", run.clone());
            assert_eq!(result["state"], "awaitingApproval");
            let manager = db
                .lock()
                .unwrap()
                .request("manager", "session", "state.snapshot", &json!({}))
                .unwrap()
                .value;
            assert!(manager["requests"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["id"] == result["jobId"] && o["agent"] == true));
            assert_eq!(request("agent.invoke", run.clone()), result);
            let mut changed = run;
            changed["arguments"]["arguments"]["prompt"] = json!("changed");
            reject(changed);
            let job = json!({"jobId":result["jobId"]});
            reject(call("hub_import_result", job.clone()));
            let mut other = call("hub_job_status", job);
            other["context"] = json!(id());
            reject(other);
            json!({"id":result["jobId"]})
        } else {
            request(
                "composer.open",
                json!({"localContextId":id(),"acceptedKinds":["image.png.v1","svg.v1","audio.wav.v1","video.mp4.v1"],"inputIds":[]}),
            )
        };
        let params = json!({"id":offer["id"]});
        let actions = session
            .request(db.clone(), "servers.actions", params.clone())
            .await
            .unwrap();
        let list = actions["actions"].as_array().unwrap();
        assert_eq!(list.len(), if !agent && app == "ovp" { 3 } else { 1 });
        let action = list.iter().find(|act| act["kind"] == kind).unwrap();
        assert_eq!(action["fields"].as_array().unwrap().len(), 1);
        let mut create = json!({"id":offer["id"],"account":account,"token":action["token"],"args":{"prompt":"fixture"}});
        assert!(session
            .request(db.clone(), "servers.create", create.clone())
            .await
            .is_err());
        create["consent"] = json!("once");
        if agent {
            assert_eq!(action["agentEntries"], json!({"prompt":"fixture"}));
            let mut altered = create.clone();
            altered["args"]["prompt"] = json!("changed");
            assert_eq!(
                session.request(db.clone(), "servers.create", altered).await,
                Err(Error("POLICY_DENIED"))
            );
        }
        if app == "ovp" {
            video_token = action["token"].clone();
        } else {
            let mut wrong = create.clone();
            wrong["token"] = video_token.clone();
            assert_eq!(
                session.request(db.clone(), "servers.create", wrong).await,
                Err(Error("POLICY_DENIED"))
            );
        }
        assert!(db
            .lock()
            .unwrap()
            .request(app, "session", "servers.create", &create)
            .is_err());
        let mut hidden = create.clone();
        hidden["args"]["secret"] = json!("unexpected");
        assert_eq!(
            session.request(db.clone(), "servers.create", hidden).await,
            Err(BAD)
        );
        let job = session
            .request(db.clone(), "servers.create", create.clone())
            .await
            .unwrap();
        assert!(session
            .request(db.clone(), "servers.create", create)
            .await
            .is_err());
        let mut status = request("composer.status", params.clone());
        for _ in 0..300 {
            if status["state"] != "queued" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
            status = request("composer.status", params.clone());
        }
        assert_eq!(
            status["state"],
            "ready",
            "{status:?} {:?}",
            request("jobs.get", json!({"jobId":job["jobId"]}))
        );
        assert_eq!(status["output"]["kind"], kind);
        let inbox = request("state.snapshot", json!({}));
        let visible = inbox["requests"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["id"] == offer["id"]);
        assert_eq!(
            visible, !agent,
            "manual inbox must not consume a document's job"
        );
        if agent {
            for name in ["hub_job_status", "hub_import_result"] {
                let result = request("agent.invoke", call(name, json!({"jobId":offer["id"]})));
                assert_eq!(
                    result,
                    json!({"jobId":offer["id"],"state":"ready","error":null,
                        "kind":kind,"step":"generate","name":action["name"],"planId":null,
                        "approval":"once","approvalReason":"possibleCharge"})
                );
            }
        }
        assert_eq!(status["artifact"]["contentType"], mime);
        last_asset = field(&status["artifact"], "id").unwrap().into();
        let ticket = request("artifacts.open", json!({"artifactId":last_asset}));
        let (mut file, _) = db
            .lock()
            .unwrap()
            .redeem(app, "session", field(&ticket, "ticket").unwrap())
            .unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        assert_eq!(
            data.len() as u64,
            status["artifact"]["bytes"].as_u64().unwrap()
        );
        assert!(!db.lock().unwrap().can_read("manager", &last_asset));
        if app != "chroma" {
            request("artifacts.ack", json!({"id":offer["id"],"receipt":id()}));
        }
    }
    fake.await.unwrap();
    session
        .request(db.clone(), "servers.disconnect", json!({"account":account}))
        .await
        .unwrap();
    assert!(!db.lock().unwrap().can_read("chroma", &last_asset));
}

#[tokio::test]
async fn one_account_per_run_and_revoke_during_processing() {
    for mode in [
        "disconnect",
        "grant",
        "schema",
        "offline",
        "lost",
        "prose",
        "invalid_file",
    ] {
        let (_d, db) = database(true);
        let mut session = DirectorySession::default();
        let mut inputs = vec![];
        for index in 0..2 {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mut config = call_url(&listener);
            config["label"] = json!(format!("Choice {index}"));
            let (started, got_call) = tokio::sync::oneshot::channel();
            let fake = tokio::spawn(async move {
                for step in 0..5 {
                    let (s, _, p) = read(&listener).await;
                    let result = match p["method"].as_str().unwrap() {
                        "server/discover" => {
                            json!({"capabilities":{"tools":{}},"serverInfo":{"name":"test","version":"1"}})
                        }
                        "tools/list" => {
                            json!({"tools":[{"name":"generate_audio","inputSchema":{"type":"object",
                            "properties":{"text":{"type":if mode=="schema"&&step==3{"integer"}else{"string"}}}}}]})
                        }
                        "tools/call" => {
                            started.send(()).unwrap();
                            if mode == "prose" || mode == "invalid_file" {
                                let text = if mode == "prose" {
                                    "Accepted queue 15"
                                } else {
                                    "data:audio/wav;base64,QUJDRA=="
                                };
                                let reply = json!({"jsonrpc":"2.0","id":p["id"],"result":{"content":[{"type":"text","text":text}]}});
                                send(
                                    s,
                                    200,
                                    "Content-Type: application/json\r\n",
                                    &reply.to_string(),
                                )
                                .await;
                                return;
                            }
                            if mode == "lost" {
                                return;
                            }
                            tokio::time::sleep(Duration::from_secs(10)).await;
                            return;
                        }
                        _ => panic!("unexpected call"),
                    };
                    send(
                        s,
                        200,
                        "Content-Type: application/json\r\n",
                        &json!({"jsonrpc":"2.0","id":p["id"],"result":result}).to_string(),
                    )
                    .await;
                }
            });
            let start = session
                .request(db.clone(), "servers.start", config)
                .await
                .unwrap();
            let info = finish(&mut session, &db, &start).await.unwrap();
            inputs.push((info["account"]["id"].clone(), got_call, fake));
        }
        let req = |app, method, p: Value| {
            db.lock()
                .unwrap()
                .request(app, "test", method, &p)
                .unwrap()
                .value
        };
        let offer = req(
            "audacity",
            "composer.open",
            json!({"localContextId":id(),"inputIds":[],"acceptedKinds":["audio.wav.v1"]}),
        );
        let choices = session
            .request(db.clone(), "servers.actions", json!({"id":offer["id"]}))
            .await
            .unwrap();
        let rows = choices["actions"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        let (account, mut call, server) = inputs.pop().unwrap();
        let row = rows.iter().find(|r| r["account"] == account).unwrap();
        let mut p = json!({"id":offer["id"],"account":inputs[0].0,"token":row["token"],"args":{"text":"hello"},"consent":"once"});
        assert!(session
            .request(db.clone(), "servers.create", p.clone())
            .await
            .is_err());
        p["account"] = account.clone();
        session
            .request(db.clone(), "servers.create", p)
            .await
            .unwrap();
        if mode != "schema" {
            timeout(Duration::from_secs(2), &mut call)
                .await
                .unwrap()
                .unwrap();
        }
        match mode {
            "grant" => {
                let state = req("manager", "state.snapshot", json!({}));
                let cn = state["connections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|c| c["operation"] == "mcp.audio.v1")
                    .unwrap();
                req(
                    "manager",
                    "grants.set",
                    json!({"app":"audacity","connectionId":cn["id"],"expectedEpoch":cn["epoch"],"enabled":false}),
                );
            }
            "offline" => {
                req("manager", "settings.set", json!({"offline":true}));
            }
            "disconnect" => {
                session
                    .request(db.clone(), "servers.disconnect", json!({"account":account}))
                    .await
                    .unwrap();
            }
            _ => {}
        }
        let mut status = Value::Null;
        for _ in 0..200 {
            status = req("audacity", "composer.status", json!({"id":offer["id"]}));
            if status["state"] != "queued" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            status["state"] == "failed" || status["state"] == "cancelled",
            "{mode} {status}"
        );
        assert!(status["artifact"].is_null());
        if matches!(mode, "lost" | "prose" | "invalid_file") {
            let snapshot = req("manager", "state.snapshot", json!({}));
            assert_eq!(snapshot["jobs"][0]["state"], "outcome_unknown");
            if mode == "invalid_file" {
                assert_eq!(snapshot["jobs"][0]["error"], "RESULT_UNAVAILABLE");
            }
        }
        if mode == "schema" {
            assert!(call.try_recv().is_err());
        }
        assert!(inputs[0].1.try_recv().is_err());
        server.abort();
        inputs[0].2.abort();
    }
}
