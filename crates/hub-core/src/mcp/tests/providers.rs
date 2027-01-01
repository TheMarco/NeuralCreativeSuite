//! Simulate only the service. Requests run through Hub's actual configuration,
//! callback, credential, MCP transport, directory and account lifecycle.
use super::*;

const KEY: &str = "fixture-partial";

async fn verified_config(id: &str, mode: &str) -> Config {
    let mut args = json!({"provider":id,"mode":mode});
    if id == "custom.http" {
        args["address"] = json!("https://server.example/mcp");
    }
    if matches!(mode, "key" | "token") {
        args["secret"] = if id == "chroma.scenario" && mode == "key" {
            json!("fixture:secret")
        } else {
            json!(KEY)
        };
    }
    let mut config = Config::parse(args).unwrap();
    if mode == "oauth" {
        let (credential, expires) = oauth::sign_in_tests::directory_grant(&config.profile).await;
        config.credential = Some(credential);
        config.expires = Some(expires);
    }
    config
}

fn expected_header(id: &str, mode: &str) -> &'static str {
    match (id, mode) {
        ("chroma.scenario", "key") => "authorization: Basic Zml4dHVyZTpzZWNyZXQ=",
        ("chroma.magnific", "key") => "x-magnific-api-key: fixture-partial",
        ("chroma.hedra", "key") => "x-api-key: fixture-partial",
        ("chroma.fal", "key") => "authorization: Key fixture-partial",
        (_, "token" | "oauth") | ("chroma.replicate" | "chroma.huggingface", "key") => {
            "authorization: Bearer fixture-partial"
        }
        (_, "none") => "",
        _ => panic!("Review the credential format for {id} / {mode}"),
    }
}

async fn list_fixture(listener: TcpListener, expected: &'static str, count: usize) {
    for page in 0..3 {
        let (socket, headers, body) = read(&listener).await;
        let credentials: Vec<_> = headers
            .lines()
            .filter(|line| {
                line.starts_with("authorization:")
                    || line.starts_with("x-magnific-api-key:")
                    || line.starts_with("x-api-key:")
            })
            .collect();
        if expected.is_empty() {
            assert!(credentials.is_empty());
        } else {
            assert_eq!(credentials, [expected]);
        }
        assert!(!headers.contains("fixture-refresh"));
        assert!(!body.to_string().contains("fixture"));
        let result = if page == 0 {
            assert_eq!(body["method"], "server/discover");
            json!({"capabilities":{"tools":{}}})
        } else {
            assert_eq!(body["method"], "tools/list");
            let range = if page == 1 {
                0..count / 2
            } else {
                count / 2..count
            };
            let tools = range
                .map(|index| {
                    json!({"name":format!("tool-{index:03}"),
                "description":"Should never reach the UI","inputSchema":{"type":"object"}})
                })
                .collect::<Vec<_>>();
            if page == 1 {
                assert!(body["params"].get("cursor").is_none());
                json!({"tools":tools,"nextCursor":"next"})
            } else {
                assert_eq!(body["params"]["cursor"], "next");
                json!({"tools":tools})
            }
        };
        let message = json!({"jsonrpc":"2.0","id":body["id"],"result":result}).to_string();
        send(socket, 200, "Content-Type: application/json\r\n", &message).await;
    }
}

async fn exercise(db: &Db, id: &str, mode: &str) {
    let mut config = verified_config(id, mode).await;
    let count = match id {
        "chroma.magnific" => 334,
        "audio.elevenlabs" => 292,
        "audio.suno" => 42,
        "chroma.scenario" => 33,
        _ => 3,
    };
    // Substitute only the network destination AFTER validating the named
    // profile. Hub's IPC never allows users to send credentials to loopback.
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.endpoint = Some(Url::parse(&format!("http://{}/mcp", l.local_addr().unwrap())).unwrap());
    config.local = true;
    let mut directory = DirectorySession::default();
    let pending = directory
        .start(config, "fixture-id".into(), Policy(db.clone()))
        .unwrap();
    let ((), result) = tokio::join!(
        list_fixture(l, expected_header(id, mode), count),
        finish(&mut directory, db, &pending)
    );
    let summary = result.unwrap();
    assert_eq!(summary["account"]["provider"], id);
    assert_eq!(summary["account"]["count"], count);
    assert_eq!(summary["account"]["mode"], mode);
    let params = json!({"account":"fixture-id"});
    let list = directory
        .request(db.clone(), "servers.tools", params.clone())
        .await
        .unwrap();
    assert_eq!(list["tools"].as_array().unwrap().len(), count);
    let mut snapshot = json!({});
    directory.snapshot(&mut snapshot).unwrap();
    for output in [list, snapshot, summary] {
        let text = output.to_string();
        for secret in [
            KEY,
            "fixture-refresh",
            "fixture-code",
            "fixture:secret",
            "Zml4dHVyZTpzZWNyZXQ=",
            "Should never reach",
        ] {
            assert!(!text.contains(secret), "{id} {mode} returned private data");
        }
    }
    if mode == "oauth" {
        let saved = &mut directory.accounts.get_mut("fixture-id").unwrap().config;
        saved.local = false;
        saved.expires = Some(now() - 1);
        let mut expired = json!({});
        directory.snapshot(&mut expired).unwrap();
        assert_eq!(expired["servers"][0]["expired"], true);
        assert!(directory.accounts["fixture-id"].config.credential.is_none());
        assert_eq!(
            directory
                .request(db.clone(), "servers.recheck", params.clone())
                .await,
            Err(Error("AUTH_REQUIRED"))
        );
    }
    directory
        .request(db.clone(), "servers.disconnect", params.clone())
        .await
        .unwrap();
    assert_eq!(
        directory.request(db.clone(), "servers.tools", params).await,
        Err(MISSING)
    );
}

#[tokio::test]
async fn all_remote_authentication_modes_reach_the_directory_without_exposing_credentials() {
    let (_dir, db) = database(true);
    let mut providers = HashSet::new();
    let mut browsers = 0;
    for profile in profiles::definitions().unwrap().as_array().unwrap() {
        let id = profile["id"].as_str().unwrap();
        // Google has pinned schemas verified by its separate live test.
        if matches!(
            id,
            "google.design" | "chroma.comfyui-local" | "audio.tts-local" | "custom.stdio"
        ) {
            continue;
        }
        providers.insert(id.to_owned());
        for value in profile["modes"].as_array().unwrap() {
            let mode = value.as_str().unwrap();
            if mode == "oauth" {
                browsers += 1
            }
            timeout(Duration::from_secs(8), exercise(&db, id, mode))
                .await
                .unwrap_or_else(|_| panic!("timeout: {id} / {mode}"));
        }
    }
    assert_eq!(providers.len(), 12);
    assert_eq!(browsers, 11);
}

#[test]
fn scenario_requires_both_parts_and_higgsfield_uses_its_mcp_credentials() {
    for value in [
        "only-key",
        ":secret",
        "key:",
        "key:bad\nvalue",
        "key:contains space",
    ] {
        assert!(
            Config::parse(json!({"provider":"chroma.scenario","mode":"key","secret":value}))
                .is_err()
        );
    }
    assert!(
        Config::parse(json!({"provider":"chroma.higgsfield","mode":"key","secret":KEY})).is_err()
    );
    for url in ["http://127.0.0.1:8188/mcp", "https://other.example/mcp"] {
        assert!(Config::parse(json!({"provider":"chroma.scenario","address":url,"mode":"key","secret":"fixture:secret"})).is_err());
    }
}

#[tokio::test]
async fn reconnect_replaces_exactly_one_verified_account_only_on_success() {
    let (_d, db) = database(true);
    let mut directory = DirectorySession::default();
    let mut ids = vec![];
    for label in ["Work", "Personal"] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut args = call_url(&listener);
        args["label"] = json!(label);
        let pending = directory
            .request(db.clone(), "servers.start", args)
            .await
            .unwrap();
        let ((), res) = tokio::join!(
            list_fixture(listener, "", 3),
            finish(&mut directory, &db, &pending)
        );
        ids.push(res.unwrap()["account"]["id"].as_str().unwrap().to_owned());
    }
    assert_ne!(ids[0], ids[1]);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut args = call_url(&listener);
    args["label"] = json!("New work");
    args["replaceAccount"] = json!("not-this-session");
    assert_eq!(
        directory
            .request(db.clone(), "servers.start", args.clone())
            .await,
        Err(MISSING)
    );
    args["replaceAccount"] = json!(ids[0]);
    args["provider"] = json!("chroma.comfyui-local");
    assert_eq!(
        directory
            .request(db.clone(), "servers.start", args.clone())
            .await,
        Err(BAD)
    );
    args["provider"] = json!("custom.http");
    let pending = directory
        .request(db.clone(), "servers.start", args.clone())
        .await
        .unwrap();
    let (request, _, _) = read(&listener).await;
    directory
        .request(db.clone(), "servers.cancel", pending)
        .await
        .unwrap();
    drop(request);
    assert_eq!(directory.accounts[&ids[0]].config.label, "Work");
    for (status, kind) in [
        (401, "AUTH_REQUIRED"),
        (403, "SCOPE_REQUIRED"),
        (429, "RATE_LIMITED"),
    ] {
        let pending = directory
            .request(db.clone(), "servers.start", args.clone())
            .await
            .unwrap();
        let (request, _, body) = read(&listener).await;
        let response =
            json!({"jsonrpc":"2.0","id":body["id"],"error":{"code":status,"message":"ignored"}});
        send(
            request,
            200,
            "Content-Type: application/json\r\n",
            &response.to_string(),
        )
        .await;
        assert_eq!(
            finish(&mut directory, &db, &pending).await,
            Err(Error(kind))
        );
        assert_eq!(directory.accounts[&ids[0]].config.label, "Work");
        assert_eq!(directory.accounts[&ids[0]].directory.names.len(), 3);
    }
    let pending = directory
        .request(db.clone(), "servers.start", args)
        .await
        .unwrap();
    let ((), res) = tokio::join!(
        list_fixture(listener, "", 4),
        finish(&mut directory, &db, &pending)
    );
    assert_eq!(res.unwrap()["account"]["id"], ids[0]);
    assert_eq!(directory.accounts.len(), 2);
    assert_eq!(directory.accounts[&ids[0]].directory.names.len(), 4);
    assert_eq!(directory.accounts[&ids[0]].config.label, "New work");
    assert_eq!(directory.accounts[&ids[0]].failure, None);
    assert_eq!(directory.accounts[&ids[1]].config.label, "Personal");
    assert_eq!(directory.accounts[&ids[1]].directory.names.len(), 3);
}
