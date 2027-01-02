//! Offline replay. Real HTTP, broker policies, job ledger and media validation,
//! with a provider that has no profile, adapter or preinstalled tool identifiers.
use super::*;
use crate::mcp::tests::{database, read, send};
use base64::{engine::general_purpose::STANDARD, Engine};
use tokio::net::TcpListener;
fn new_tools() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/gateway/directory.json"
    ))
    .unwrap()
}
#[tokio::test]
async fn unfamiliar_provider_reaches_an_editor_and_delivers_only_validated_media() {
    exercise_workflow(false).await
}
#[tokio::test]
async fn remembered_receipts_recover_after_broker_restart_and_directory_refresh() {
    exercise_workflow(true).await
}
async fn exercise_workflow(restart: bool) {
    let (dir, db) = database(true);
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/mcp", socket.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut calls = 0;
        let responses: Value =
            serde_json::from_str(include_str!("../../../../../fixtures/gateway/replies.json"))
                .unwrap();
        while calls < 4 {
            let (s, _, p) = read(&socket).await;
            let result = match p["method"].as_str().unwrap() {
                "server/discover" => {
                    json!({"serverInfo":{"name":"Unfamiliar","version":"1"},"capabilities":{"tools":{}}})
                }
                "tools/list" => new_tools(),
                "tools/call" => {
                    let step = &responses[calls];
                    let q = &p["params"];
                    assert_eq!(q["name"], step["name"]);
                    assert_eq!(q["arguments"], step["expected"]);
                    calls += 1;
                    if calls == 4 {
                        let png = catalog::execute(
                            catalog::lookup("image.swatch.v1").unwrap(),
                            &json!({"seed":"#336699"}),
                        )
                        .unwrap()
                        .media
                        .unwrap()
                        .1;
                        json!({"structuredContent":{"image_base64":STANDARD.encode(png)}})
                    } else {
                        json!({"structuredContent":step["reply"]})
                    }
                }
                _ => panic!("no other MCP methods"),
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
    let mut manager = DirectorySession::default();
    let config = Config::parse(
        json!({"provider":"custom.http","mode":"none","local":true,"address":url,
            "trustRoutineReads":!restart}),
    )
    .unwrap();
    let account = id();
    manager.accounts.insert(
        account.clone(),
        config.verify(None, Policy(db.clone())).await.unwrap(),
    );
    if restart {
        // Model an already unlocked test credential store. No real OS vault
        // or network credentials are used for the loopback provider.
        manager.saved.key = Some(Zeroizing::new(vec![37; 32]));
        let revision = id();
        db.lock()
            .unwrap()
            .db
            .execute(
                "INSERT INTO remembered_servers VALUES(?,?,x'00')",
                rusqlite::params![account, revision],
            )
            .unwrap();
        manager.accounts.get_mut(&account).unwrap().revision = Some(revision);
    }
    manager.publish(&db).unwrap();
    let manual = db
        .lock()
        .unwrap()
        .request(
            "chroma",
            "session",
            "composer.open",
            &json!({"localContextId":id(),"acceptedKinds":["image.png.v1"],"inputIds":[]}),
        )
        .unwrap()
        .value;
    let selections = manager
        .actions(db.clone(), &json!({"id":manual["id"]}))
        .unwrap();
    assert!(
        selections["actions"].as_array().unwrap().is_empty(),
        "manual picker must not offer an agent-only workflow"
    );
    let context = id();
    let call = |ctx: &str, method: &str, args: Value| {
        db.lock().unwrap().agent_invoke(
            "chroma",
            &json!({"name":method,"context":ctx,"arguments":args}),
        )
    };
    let invoke = |method: &str, args: Value| call(&context, method, args).unwrap();
    let list = invoke("hub_list_tools", json!({"providerId":account}));
    let tools = list["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4, "{list}");
    let tool = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["toolId"].clone();
    let schema = invoke(
        "hub_get_tool_schema",
        json!({"toolId":tool("start_image_job")}),
    );
    assert_eq!(
        schema["inputSchema"]["properties"]["options"]["properties"]["steps"]["maximum"],
        30
    );
    assert!(!schema.to_string().contains("canary"));
    let mut previous = Value::Null;
    for name in [
        "list_models",
        "start_image_job",
        "get_job_status",
        "download_image_result",
    ] {
        let token = tool(name);
        let args = match name {
            "list_models" => json!({}),
            "start_image_job" => {
                json!({"prompt":"sky","options":{"model":previous["models"][0]["name"],"steps":20,"tones":["blue","red"]}})
            }
            "get_job_status" => json!({"jobId":previous["jobId"]}),
            _ => json!({"resourceId":previous["resourceId"]}),
        };
        let params = json!({"toolId":token,"requestId":id(),"arguments":args});
        if name == "start_image_job" {
            for (k, v) in [
                ("steps", json!(31)),
                ("tones", json!(["oops"])),
                ("callbackUrl", json!("https://example.org")),
            ] {
                let mut bad = params.clone();
                bad["arguments"]["options"][k] = v;
                assert!(call(&context, "hub_execute_tool", bad).is_err());
            }
        }
        if name == "get_job_status" {
            let mut forged = params.clone();
            forged["arguments"]["jobId"] = json!("provider-private-job");
            assert!(call(&context, "hub_execute_tool", forged).is_err());
            assert!(call(&id(), "hub_execute_tool", params.clone()).is_err());
        }
        let offer = invoke("hub_execute_tool", params.clone());
        let job = json!({"jobId":offer["jobId"]});
        let auto = !restart && name != "start_image_job";
        let expected = if auto { "automatic" } else { "once" };
        let schema = invoke("hub_get_tool_schema", json!({"toolId":token}));
        assert_eq!(schema["approval"], expected, "{name}");
        assert_eq!(schema["approval"], offer["approval"]);
        assert_eq!(
            tools.iter().find(|t| t["toolId"] == token).unwrap()["approval"],
            expected
        );
        assert_eq!(
            offer["state"],
            if auto { "queued" } else { "awaitingApproval" }
        );
        assert_eq!(offer, invoke("hub_execute_tool", params.clone()));
        let snapshot = db
            .lock()
            .unwrap()
            .request("manager", "s", "state.snapshot", &json!({}))
            .unwrap()
            .value;
        assert_eq!(
            snapshot["requests"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == offer["jobId"]),
            !auto
        );
        let review = manager
            .actions(db.clone(), &json!({"id":offer["jobId"]}))
            .unwrap();
        let consent = json!({"id":offer["jobId"],"account":account,"token":token,"args":args,"consent":"once"});
        if auto {
            assert_eq!(review["actions"], json!([]));
            assert!(manager.create(db.clone(), &consent).is_err());
            timeout(Duration::from_secs(1), manager.automatic_requested())
                .await
                .unwrap();
            manager.process_automatic(db.clone()).unwrap();
            manager.process_automatic(db.clone()).unwrap();
        } else {
            assert_eq!(review["actions"].as_array().unwrap().len(), 1);
            assert_eq!(
                serde_json::from_str::<Value>(
                    review["actions"][0]["proposalText"].as_str().unwrap()
                )
                .unwrap(),
                args
            );
            assert!(manager.start_read(db.clone(), &consent).is_err());
            let mut changed = consent.clone();
            changed["args"]["other"] = json!(true);
            assert!(manager.create(db.clone(), &changed).is_err());
            manager.create(db.clone(), &consent).unwrap();
        }
        assert!(manager.create(db.clone(), &consent).is_err());
        let mut done = Value::Null;
        for _ in 0..300 {
            done = invoke("hub_job_status", job.clone());
            if !matches!(done["state"].as_str(), Some("dispatching" | "queued")) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(invoke("hub_execute_tool", params), done);
        assert!(call(&id(), "hub_job_status", job.clone()).is_err());
        for private in ["canary", "provider-private", "https://", "Bearer"] {
            assert!(!done.to_string().contains(private), "{done}")
        }
        if name == "download_image_result" {
            assert_eq!(done["state"], "ready", "{done}");
            assert_eq!(invoke("hub_import_result", job.clone())["state"], "ready");
            let description = || invoke("hub_get_tool_schema", json!({"toolId":token}));
            assert_eq!(description()["compatibility"], "experimental");
            db.lock()
                .unwrap()
                .request(
                    "chroma",
                    "session",
                    "artifacts.ack",
                    &json!({"id":job["jobId"],"receipt":id()}),
                )
                .unwrap();
            assert_eq!(description()["compatibility"], "verified");
            assert_eq!(invoke("hub_job_status", job)["state"], "received");
        } else {
            assert_eq!(done["state"], "completed", "{name} {done}");
            assert!(call(&context, "hub_import_result", job).is_err());
            previous = done["result"].clone();
            if name == "start_image_job" && restart {
                let status = || invoke("hub_job_status", json!({"jobId":offer["jobId"]}));
                let sealed: Vec<u8> = db
                    .lock()
                    .unwrap()
                    .db
                    .query_row("SELECT sealed FROM agent_receipts", [], |row| row.get(0))
                    .unwrap();
                assert!(!String::from_utf8_lossy(&sealed).contains("7853399"));
                let reopen = || {
                    let fresh = Hub::open(dir.path()).unwrap();
                    *db.lock().unwrap() = fresh;
                };
                reopen();
                manager.saved.key = Some(Zeroizing::new(vec![11; 32]));
                manager.publish(&db).unwrap();
                assert_eq!(status()["error"], "REFERENCE_EXPIRED");
                reopen();
                manager.saved.key = Some(Zeroizing::new(vec![37; 32]));
                let provider = manager.accounts.get_mut(&account).unwrap();
                let source = provider
                    .directory
                    .actions
                    .iter_mut()
                    .find(|a| a.name == name)
                    .unwrap();
                source.token = id();
                let fingerprint = source.schema;
                source.schema = [0; 32];
                manager.publish(&db).unwrap();
                assert_eq!(status()["error"], "REFERENCE_EXPIRED");
                manager
                    .accounts
                    .get_mut(&account)
                    .unwrap()
                    .directory
                    .actions
                    .iter_mut()
                    .find(|a| a.name == name)
                    .unwrap()
                    .schema = fingerprint;
                manager.publish(&db).unwrap();
                assert_eq!(status(), done);
                assert!(call(&id(), "hub_job_status", json!({"jobId":offer["jobId"]})).is_err());
                // A document cannot borrow a receipt by changing the stored context.
                let update = |ctx: &str| {
                    db.lock()
                        .unwrap()
                        .db
                        .execute(
                            "UPDATE agent_requests SET context=? WHERE offer=?",
                            rusqlite::params![ctx, offer["jobId"].as_str().unwrap()],
                        )
                        .unwrap()
                };
                let outsider = id();
                update(&outsider);
                reopen();
                manager.publish(&db).unwrap();
                let other =
                    call(&outsider, "hub_job_status", json!({"jobId":offer["jobId"]})).unwrap();
                assert_eq!(other["error"], "REFERENCE_EXPIRED");
                update(&context);
                reopen();
                manager.publish(&db).unwrap();
                assert_eq!(status(), done);
            }
        }
    }
    server.await.unwrap();
    if !restart {
        let consents: i64 = db
            .lock()
            .unwrap()
            .db
            .query_row("SELECT count(*) FROM consents", [], |row| row.get(0))
            .unwrap();
        assert_eq!(consents, 1, "only generation recorded a user approval");
    }
    let item = json!({"toolId":tool("list_models"),"arguments":{}});
    // The restart fixture rotated the generation token during a refresh.
    let fresh = invoke("hub_list_tools", json!({"providerId":account}));
    let render = fresh["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["step"] == "generate")
        .unwrap();
    let generation = json!({"toolId":render["toolId"],"arguments":{"prompt":"sky","options":{"model":"Aurora","steps":5,"tones":["blue"]}}});
    let plan = json!({"requestId":id(),"items":[item,generation,item]});
    let mut invalid = plan.clone();
    invalid["items"][1]["arguments"]["oops"] = json!(true);
    assert!(call(&context, "hub_prepare_plan", invalid).is_err());
    assert_eq!(
        invoke("hub_list_jobs", json!({}))["jobs"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let prepared = invoke("hub_prepare_plan", plan.clone());
    assert_eq!(prepared, invoke("hub_prepare_plan", plan.clone()));
    assert_eq!(
        prepared["jobs"][0]["state"],
        if restart {
            "awaitingApproval"
        } else {
            "queued"
        }
    );
    assert_eq!(prepared["jobs"][1]["state"], "awaitingApproval");
    let group = json!({"planId":prepared["planId"]});
    assert_eq!(prepared, invoke("hub_list_jobs", group.clone()));
    assert_eq!(
        call(&id(), "hub_list_jobs", group.clone()).unwrap()["jobs"],
        json!([])
    );
    let mut conflict = plan;
    conflict["items"].as_array_mut().unwrap().pop();
    assert!(call(&context, "hub_prepare_plan", conflict).is_err());
    let first = json!({"jobId":prepared["jobs"][0]["jobId"]});
    assert!(call(&id(), "hub_cancel_job", first.clone()).is_err());
    let cancelled = invoke("hub_cancel_job", first);
    assert_eq!(cancelled["state"], "cancelled");
    assert_eq!(cancelled["providerCancellationConfirmed"], false);
    let report = manager
        .diagnostics(db.clone(), &json!({"account":account}))
        .unwrap();
    for secret in [
        "sky",
        "canary",
        "provider-private",
        "Bearer",
        "e8ff0de0",
        "7853399",
        "ref_",
        account.as_str(),
        context.as_str(),
    ] {
        assert!(!report["report"].as_str().unwrap().contains(secret));
    }
    assert_eq!(
        report["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["verified"] == json!(["chroma"]))
            .count(),
        1
    );
    let schema = manager
        .diagnostics(
            db.clone(),
            &json!({"account":account,"toolId":tool("get_job_status")}),
        )
        .unwrap();
    assert!(schema["schema"]
        .as_str()
        .unwrap()
        .contains("x-hub-reference"));
    if !restart {
        // Nothing from a cancelled batch or revoked grant may be dispatched.
        let mut hub = db.lock().unwrap();
        let op = catalog::DELIVERIES
            .iter()
            .find(|o| o.kind == "image.png.v1")
            .unwrap();
        let (connection, epoch) = hub.grant("chroma", op).unwrap();
        hub.set_grant(&json!({"connectionId":connection,"app":"chroma","enabled":false,"expectedEpoch":epoch})).unwrap();
        drop(hub);
        manager.process_automatic(db.clone()).unwrap();
        assert!(invoke("hub_list_jobs", group.clone())["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|j| j["state"] == "cancelled"));
    }
    if restart {
        let jobs = invoke("hub_list_jobs", json!({}));
        let receipt = jobs["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["step"] == "generate" && j["state"] == "completed")
            .unwrap();
        let read = || invoke("hub_job_status", json!({"jobId":receipt["jobId"]}));
        assert!(read()["result"]["jobId"].is_string());
        let access = |enabled: bool| {
            let mut hub = db.lock().unwrap();
            let snapshot = hub
                .request("manager", "session", "state.snapshot", &json!({}))
                .unwrap()
                .value;
            let grant = snapshot["connections"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["operation"] == "mcp.image.v1")
                .unwrap();
            hub.set_grant(&json!({"connectionId":grant["id"],"app":"chroma","enabled":enabled,"expectedEpoch":grant["epoch"]})).unwrap();
        };
        access(false);
        assert!(read()["result"].is_null());
        access(true);
        assert_eq!(read()["error"], "REFERENCE_EXPIRED");
    }
    manager
        .request(db.clone(), "servers.disconnect", json!({"account":account}))
        .await
        .unwrap();
    let after = invoke("hub_list_jobs", group);
    assert!(after["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .all(|j| j["state"] == "cancelled"));
    assert!(db.lock().unwrap().agent.pending.is_empty());
    let hub = db.lock().unwrap();
    assert!(!hub
        .db
        .prepare("SELECT 1 FROM agent_receipts")
        .unwrap()
        .exists([])
        .unwrap());
    let count: i64 = hub
        .db
        .query_row("SELECT COUNT(*) FROM artifacts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    let raw: String = hub
        .db
        .query_row("SELECT group_concat(descriptor) FROM results", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(!raw.contains("provider-private") && !raw.contains("canary") && !raw.contains("sky"));
}

#[test]
fn typed_wire_ids_and_client_request_keys_stay_private() {
    let input = schema::project(&json!({"type":"object","properties":{
        "task":{"type":"string","enum":["text-to-image"]},
        "clientRequestId":{"type":"string","format":"uuid"}
    },"required":["task","clientRequestId"]}))
    .unwrap();
    let c = Contract::build(input, None, Step::Generate, false, "generate_image").unwrap();
    let draft = json!({"task":"text-to-image"});
    assert!(c.bindings.is_empty());
    assert!(c.input["properties"].get("clientRequestId").is_none());
    schema::validate(&c.input, &draft).unwrap();
    let wire = c.finalize(draft).unwrap();
    assert!(uuid::Uuid::parse_str(wire["clientRequestId"].as_str().unwrap()).is_ok());
    let schema=schema::project(&json!({"type":"object","required":["id"],"properties":{"id":{"type":"string","maxLength":12}}})).unwrap();
    let c = Contract::build(schema, None, Step::Status, true, "get_prediction").unwrap();
    assert_eq!(c.bindings["id"], "prediction");
    schema::validate(&c.input, &json!({"id":format!("ref_{}",id())})).unwrap();
    assert!(c.finalize(json!({"id":"provider-id-is-too-long"})).is_err());
    assert!(c.finalize(json!({"id":"private-id"})).is_ok());
}

#[test]
fn third_party_audio_workflows_do_not_expose_management_tools() {
    let tools = json!([
        {"name":"text_to_speech","inputSchema":{"type":"object","properties":{"text":{"type":"string"},"voice_id":{"type":"string"}},"required":["text","voice_id"]},"outputSchema":{"contentMediaType":"audio/wav"}},
        {"name":"list_voices","inputSchema":{"type":"object","properties":{}}},
        {"name":"delete_voice","inputSchema":{"type":"object","properties":{}},"outputSchema":{"contentMediaType":"audio/wav"}},
        {"name":"create_api_key","inputSchema":{"type":"object","properties":{}},"outputSchema":{"contentMediaType":"audio/wav"}},
        {"name":"list_admin_voices","inputSchema":{"type":"object","properties":{}}}
    ]);
    let mut actions = vec![];
    extend("custom.http", tools.as_array().unwrap(), &mut actions);
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[1].step(), Step::Catalog);
    assert!(actions.iter().all(|a| a.op.kind == "audio.wav.v1"));
    assert!(Config::parse(
        json!({"provider":"custom.http","mode":"none","address":"https://www.dreamina.com/mcp"})
    )
    .is_err());
}

#[test]
fn approval_depends_on_effects_schema_and_trust_not_a_provider_or_read_hint() {
    let cfg = Config::parse(json!({"provider":"dreamina.remote","mode":"oauth"})).unwrap();
    let custom = Config::parse(
        json!({"provider":"custom.http","address":"https://unreviewed.example/mcp","mode":"none"}),
    )
    .unwrap();
    let basis = new_tools()["tools"][1].clone();
    let decision = |tool: Value| {
        let mut actions = vec![];
        extend("unknown", &[basis.clone(), tool.clone()], &mut actions);
        actions.iter().find(|a| a.name == tool["name"]).map(|a| {
            assert_ne!(custom.approval(a), Approval::Automatic);
            cfg.approval(a)
        })
    };
    let query = json!({"name":"list_models","inputSchema":{"type":"object","properties":{
        "mode":{"type":"string"},"detail":{"type":"string"},"model":{"type":"string"},"resourceType":{"type":"string"}}}});
    assert_eq!(decision(query.clone()), Some(Approval::Automatic));
    let lookup = json!({"name":"creative_get_model_schema","inputSchema":{"type":"object",
        "required":["model_id","node_type"],"properties":{
            "model_id":{"type":"string"},"node_type":{"type":"string"}}}});
    assert_eq!(decision(lookup), Some(Approval::Automatic));
    let mut annotated = query.clone();
    annotated["description"] =
        json!("Lists models, pricing, cost estimates and credits available for generation.");
    assert_eq!(decision(annotated), Some(Approval::Automatic));
    // Optional unsupported inputs never cross either validation boundary.
    let mut filtered = query.clone();
    filtered["inputSchema"]["properties"]["pageToken"] = json!({"type":"string"});
    filtered["inputSchema"]["properties"]["options"] = json!({"$ref":"#/$defs/Filters"});
    assert_eq!(decision(filtered.clone()), Some(Approval::Automatic));
    let mut actions = vec![];
    extend("unknown", &[basis.clone(), filtered.clone()], &mut actions);
    let read = actions.iter().find(|a| a.name == "list_models").unwrap();
    for key in ["pageToken", "options"] {
        let bad = json!({(key):"injected"});
        assert!(read.validate(&bad).is_err());
        assert!(read.contract.as_ref().unwrap().finalize(bad).is_err());
    }
    let mut variants = vec![];
    filtered["inputSchema"]["properties"]["confirmedQuote"] = json!({"type":"integer","default":2});
    variants.push(filtered);
    for name in [
        "list_models_and_generate",
        "creative_get_model_schema_and_submit",
        "launch_get_model_schema",
        "get_model_update",
        "submit_quote",
        "purchase_models",
        "list_models_erase",
    ] {
        let mut tool = query.clone();
        tool["name"] = json!(name);
        variants.push(tool);
    }
    for key in [
        "prompt",
        "overwrite",
        "confirm",
        "payment",
        "callbackUrl",
        "launch",
    ] {
        let mut tool = query.clone();
        tool["inputSchema"]["properties"][key] = json!({"type":"boolean"});
        variants.push(tool);
    }
    for (key, value) in [
        ("annotations", json!({"readOnlyHint":false})),
        (
            "annotations",
            json!({"readOnlyHint":true,"destructiveHint":true}),
        ),
        ("annotations", json!({"readOnlyHint":true,"billable":true})),
        ("_meta", json!({"some.vendor/cost":{"units":1}})),
        ("description", json!("Consumes two credits per request.")),
    ] {
        let mut tool = query.clone();
        tool[key] = value;
        variants.push(tool);
    }
    for tool in variants {
        assert_ne!(decision(tool.clone()), Some(Approval::Automatic), "{tool}");
    }
    let mut paid = basis.clone();
    paid["annotations"] = json!({"readOnlyHint":true});
    let mut actions = vec![];
    extend("unknown", &[paid], &mut actions);
    assert_eq!(cfg.approval(&actions[0]), Approval::Once("possibleCharge"));
    let estimate = json!({"name":"estimate_cost","inputSchema":{"type":"object","properties":{"model":{"type":"string"}}}});
    assert_eq!(decision(estimate), Some(Approval::Automatic));
    let refusal = json!({"name":"delete_image","annotations":{"readOnlyHint":true},"inputSchema":{"type":"object","properties":{}}});
    assert_eq!(decision(refusal), None);
}

#[test]
fn one_shot_preview_is_broker_owned_and_only_status_is_free() {
    let tools: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../../fixtures/gateway/one-shot.json"
    ))
    .unwrap();
    let profile = "audio.elevenlabs";
    let cfg = Config::parse(json!({"provider":profile,"mode":"oauth"})).unwrap();
    let mut actions = vec![];
    extend(profile, &tools, &mut actions);
    let generate = actions.iter().find(|a| a.step() == Step::Generate).unwrap();
    assert_eq!(cfg.approval(generate), Approval::QuoteThenOnce);
    assert!(cfg.prices(generate));
    let different = Config::parse(json!({"provider":"dreamina.remote","mode":"oauth"})).unwrap();
    assert!(!different.prices(generate));
    assert!(!generate.manual());
    let args = json!({"model_id":"eleven_text_to_sound_v3","node_type":"sfx","generations_count":1,
        "prompt":"crystal drop","model_parameters":{"duration_seconds":2,"loop":false}});
    generate.validate(&args).unwrap();
    for (k, v) in [
        ("estimate_only", json!(false)),
        ("flow_id", json!("injected")),
        ("node_type", json!("sandbox")),
        ("model_id", json!("other")),
        ("generations_count", json!(2)),
        ("model_parameters", json!({"duration_seconds":31})),
        ("model_parameters", json!({"command":"inject"})),
    ] {
        let mut bad = args.clone();
        bad[k] = v;
        assert!(generate.validate(&bad).is_err(), "{k}");
    }
    let status = actions.iter().find(|a| a.step() == Step::Status).unwrap();
    assert_eq!(cfg.approval(status), Approval::Automatic);
    assert!(status
        .validate(&json!({"flow_id":"private","session_ids":["private"]}))
        .is_err());
    let mut other = vec![];
    extend("custom.http", &tools, &mut other);
    assert!(!other.iter().any(|a| a.estimate_only()));
    for path in [
        "/inputSchema/properties/estimate_only/default",
        "/inputSchema/properties/node_type/enum",
        "/outputSchema/properties/estimate/properties/credits/type",
    ] {
        let mut drift = tools.clone();
        *drift[0].pointer_mut(path).unwrap() = Value::Null;
        let mut other = vec![];
        extend(profile, &drift, &mut other);
        assert!(!other.iter().any(|a| a.step() == Step::Generate));
    }
}

// Exercise the real manager wakeup, pricing, submission and receipt path.
// This local MCP serves only a generated test tone. No credentials or network
// are used beyond the test process's loopback listener.
#[tokio::test]
async fn priced_flow_has_no_failed_dialog_and_one_review_before_wav_delivery() {
    let (_dir, db) = database(true);
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/mcp", socket.local_addr().unwrap());
    let tools: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../../fixtures/gateway/one-shot.json"
    ))
    .unwrap();
    let mut actions = vec![];
    extend("audio.elevenlabs", &tools, &mut actions);
    let generate = actions
        .iter()
        .find(|a| a.step() == Step::Generate)
        .unwrap()
        .token
        .clone();
    let status = actions
        .iter()
        .find(|a| a.step() == Step::Status)
        .unwrap()
        .token
        .clone();
    let task = tokio::spawn(async move {
        let mut count = 0;
        let mut preview = Value::Null;
        while count < 5 {
            let (s, _, p) = read(&socket).await;
            let result = match p["method"].as_str().unwrap() {
                "server/discover" => {
                    json!({"serverInfo":{"name":"Replay","version":"1"},"capabilities":{"tools":{}}})
                }
                "tools/list" => json!({"tools":tools}),
                "tools/call" => {
                    count += 1;
                    let args = &p["params"]["arguments"];
                    let name = &p["params"]["name"];
                    if count < 5 {
                        assert_eq!(name, "creative_generate_in_flow");
                        assert_eq!(args["estimate_only"], count < 4);
                        assert_eq!(args["generations_count"], 1);
                        assert_eq!(args["model_parameters"]["duration_seconds"], 2);
                    }
                    let body = match count {
                        1 => json!({"estimate":{"price_cents":1}}),
                        2 | 3 => {
                            if count == 2 {
                                preview = args.clone();
                            } else {
                                assert_eq!(args, &preview);
                            }
                            json!({"estimate":{"generations_count":1,"credits":4,"price_cents":1.25,"currency":"USD","blocking_errors":[]}})
                        }
                        4 => {
                            preview["estimate_only"] = json!(false);
                            assert_eq!(args, &preview);
                            json!({"flow_id":"opaque-flow","session_ids":["opaque-session"],"all_completed":false,"poll_after_seconds":1})
                        }
                        _ => {
                            assert_eq!(name, "creative_get_flow_run_status");
                            assert_eq!(
                                args,
                                &json!({"flow_id":"opaque-flow","session_ids":["opaque-session"]})
                            );
                            let wav = catalog::execute(
                                catalog::lookup("audio.tone.v1").unwrap(),
                                &json!({"duration":2,"frequency":440}),
                            )
                            .unwrap()
                            .media
                            .unwrap()
                            .1;
                            json!({"all_completed":true,"has_failures":false,"audio_base64":STANDARD.encode(wav)})
                        }
                    };
                    json!({"structuredContent":body})
                }
                _ => panic!("Unexpected MCP method"),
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
    let mut cfg = Config::parse(json!({"provider":"audio.elevenlabs","mode":"oauth"})).unwrap();
    cfg.endpoint = Some(Url::parse(&endpoint).unwrap());
    cfg.profile.address = Box::leak(endpoint.into_boxed_str());
    cfg.local = true;
    cfg.trust_reads = true;
    let account = id();
    let mut manager = DirectorySession::default();
    manager.accounts.insert(
        account.clone(),
        Account {
            config: cfg,
            at: now(),
            failure: None,
            revision: None,
            next_attempt: 0,
            followup: saved::Followup::Idle,
            directory: Directory {
                revision: MODERN,
                legacy_sse: false,
                names: vec![],
                actions,
            },
        },
    );
    manager.publish(&db).unwrap();
    let ctx = id();
    let call = |name: &str, args: Value| {
        db.lock()
            .unwrap()
            .agent_invoke("ovp", &json!({"name":name,"arguments":args,"context":ctx}))
            .unwrap()
    };
    let visible = || {
        db.lock()
            .unwrap()
            .request("manager", "s", "state.snapshot", &json!({}))
            .unwrap()
            .value["requests"]
            .as_array()
            .unwrap()
            .len()
    };
    let args = json!({"model_id":"eleven_text_to_sound_v3","node_type":"sfx","generations_count":1,
        "prompt":"crystal drop","model_parameters":{"duration_seconds":2,"loop":false}});
    let mut previous = Value::Null;
    for index in 0..3 {
        let (token, input) = if index == 2 {
            (
                status.clone(),
                json!({"flow_id":previous["flow_id"],"session_ids":previous["session_ids"]}),
            )
        } else {
            (generate.clone(), args.clone())
        };
        let request = json!({"toolId":token,"arguments":input,"requestId":id()});
        let start = call("hub_execute_tool", request.clone());
        let job = json!({"jobId":start["jobId"]});
        assert_eq!(start["state"], "queued", "{start}");
        assert_eq!(visible(), 0);
        manager.process_automatic(db.clone()).unwrap();
        let wait = || async {
            timeout(Duration::from_secs(10), async {
                loop {
                    let v = call("hub_job_status", job.clone());
                    if !matches!(
                        v["state"].as_str(),
                        Some("dispatching" | "queued" | "running" | "validating")
                    ) {
                        break v;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap()
        };
        let result = wait().await;
        match index {
            0 => {
                assert_eq!(result["state"], "failed", "{result}");
                assert_eq!(result["error"], "ESTIMATE_CURRENCY");
                assert_eq!(visible(), 0);
            }
            1 => {
                assert_eq!(result["state"], "awaitingApproval", "{result}");
                assert_eq!(visible(), 1);
                assert_eq!(result["quote"]["estimateText"], "4 credits · USD 0.0125");
                assert!(result["quote"].get("approvalId").is_none());
                let review = manager
                    .actions(db.clone(), &json!({"id":job["jobId"]}))
                    .unwrap();
                let price = &review["actions"][0]["reviewEstimate"];
                assert_eq!(price["estimateText"], result["quote"]["estimateText"]);
                let approval = json!({"id":job["jobId"],"account":account,"token":token,"args":args,"consent":"once","priceKind":"estimate","approvalId":price["approvalId"]});
                manager.create(db.clone(), &approval).unwrap();
                assert!(manager.create(db.clone(), &approval).is_err());
                let done = wait().await;
                assert_eq!(done["state"], "completed", "{done}");
                assert!(!done.to_string().contains("opaque-"));
                assert_eq!(call("hub_execute_tool", request), done);
                previous = done["result"].clone();
            }
            _ => {
                assert_eq!(result["state"], "ready", "{result}");
                assert_eq!(call("hub_import_result", job.clone())["state"], "ready");
                db.lock()
                    .unwrap()
                    .request(
                        "ovp",
                        "s",
                        "artifacts.ack",
                        &json!({"id":job["jobId"],"receipt":id()}),
                    )
                    .unwrap();
                assert_eq!(call("hub_job_status", job)["state"], "received");
            }
        }
    }
    task.await.unwrap();
    assert_eq!(
        db.lock()
            .unwrap()
            .db
            .query_row("SELECT count(*) FROM consents", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}
