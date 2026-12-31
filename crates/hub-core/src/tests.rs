use super::*;
use tempfile::TempDir;
fn new() -> (TempDir, Hub) {
    let d = tempfile::tempdir().unwrap();
    let h = Hub::open(d.path()).unwrap();
    (d, h)
}
fn req(h: &mut Hub, app: &str, m: &str, p: Value) -> Result<Value> {
    h.request(app, "session1", m, &p).map(|v| v.value)
}
fn plan(h: &mut Hub, app: &str, op: &str, args: Value) -> (Value, String) {
    let cn = h.grant(app, catalog::lookup(op).unwrap()).unwrap().0;
    let intent = id();
    let v=req(h,app,"calls.prepare",json!({"connectionId":cn,"operation":op,"operationRevision":1,"args":args,"inputIds":[],"intentId":intent})).unwrap();
    (json!({"intentId":intent,"planId":v["planId"]}), cn)
}
fn run(h: &mut Hub, app: &str, p: &Value) -> Work {
    let w = h
        .request(app, "session1", "calls.commit", p)
        .unwrap()
        .work
        .unwrap();
    h.dispatch(&w).unwrap();
    h.finish(&w, catalog::execute(w.op, &w.args)).unwrap();
    w
}
#[test]
fn private_results_replay_and_revocation() {
    let (d, mut h) = new();
    let (p, cn) = plan(
        &mut h,
        "vektor",
        "icon.search.v1",
        json!({"query":"camera"}),
    );
    let w = run(&mut h, "vektor", &p);
    let j = h.job("vektor", &w.job).unwrap();
    let a = j["artifacts"][0]["id"].as_str().unwrap();
    assert!(h.job("chroma", &w.job).is_err());
    assert!(h.ticket("chroma", "s", a).is_err());
    let t = h.ticket("vektor", "s", a).unwrap();
    assert!(h
        .redeem("vektor", "other", t["ticket"].as_str().unwrap())
        .is_err());
    let t = h.ticket("vektor", "s", a).unwrap();
    assert!(h
        .redeem("vektor", "s", t["ticket"].as_str().unwrap())
        .is_ok());
    assert!(h
        .redeem("vektor", "s", t["ticket"].as_str().unwrap())
        .is_err());
    let t = h.ticket("vektor", "s", a).unwrap();
    let change = json!({"connectionId":cn,"app":"vektor","enabled":false,"expectedEpoch":1});
    assert!(req(&mut h, "chroma", "grants.set", change.clone()).is_err());
    req(&mut h, "manager", "grants.set", change.clone()).unwrap();
    assert!(req(&mut h, "manager", "grants.set", change).is_err());
    assert!(h.job("vektor", &w.job).is_err());
    assert!(h
        .redeem("vektor", "s", t["ticket"].as_str().unwrap())
        .is_err());
    assert!(h.grant("chroma", w.op).is_ok());
    drop(h);
    let mut h = Hub::open(d.path()).unwrap();
    assert!(h.job("vektor", &w.job).is_err());
    assert_eq!(
        req(&mut h, "vektor", "calls.commit", p.clone()).unwrap()["replayed"],
        true
    );
    assert_eq!(
        req(
            &mut h,
            "vektor",
            "calls.commit",
            json!({"intentId":p["intentId"],"planId":id()})
        ),
        Err(Error("INTENT_CONFLICT"))
    );
}
#[test]
fn lost_reply_never_dispatches_twice() {
    for sent in [false, true] {
        let (d, mut h) = new();
        let (p, _) = plan(
            &mut h,
            "chroma",
            "palette.local.v1",
            json!({"seed":"#16697a"}),
        );
        let w = h
            .request("chroma", "s", "calls.commit", &p)
            .unwrap()
            .work
            .unwrap();
        if sent {
            h.dispatch(&w).unwrap()
        }
        drop(h);
        for _ in 0..3 {
            let mut h = Hub::open(d.path()).unwrap();
            let r = h.request("chroma", "s", "calls.commit", &p).unwrap();
            assert!(r.work.is_none());
            assert_eq!(
                r.value["state"],
                if sent { "outcome_unknown" } else { "failed" }
            );
            assert!(h.dispatch(&w).is_err())
        }
    }
}
#[test]
fn composer_bound_to_editor_and_codec() {
    let (_d, mut h) = new();
    for (app, kind, op, args) in [
        (
            "chroma",
            "paletteRoles.v1",
            "palette.local.v1",
            json!({"seed":"#16697A"}),
        ),
        (
            "vektor",
            "svg.v1",
            "icon.search.v1",
            json!({"query":"star"}),
        ),
        (
            "audacity",
            "audio.wav.v1",
            "audio.tone.v1",
            json!({"frequency":440,"duration":1}),
        ),
        (
            "ovp",
            "image.png.v1",
            "image.swatch.v1",
            json!({"seed":"#16697a"}),
        ),
    ] {
        let o = req(
            &mut h,
            app,
            "composer.open",
            json!({"acceptedKinds":[kind],"localContextId":id(),"inputIds":[]}),
        )
        .unwrap();
        let submit = json!({"id":o["id"],"operation":op,"args":args});
        assert!(req(&mut h, app, "composer.submit", submit.clone()).is_err());
        let w = h
            .request("manager", "manager", "composer.submit", &submit)
            .unwrap()
            .work
            .unwrap();
        assert!(req(&mut h, "manager", "composer.submit", submit).is_err());
        h.db.execute(
            "UPDATE offers SET expires=0 WHERE id=?",
            [o["id"].as_str().unwrap()],
        )
        .unwrap();
        h.dispatch(&w).unwrap();
        h.finish(&w, catalog::execute(w.op, &w.args)).unwrap();
        let status = req(&mut h, app, "composer.status", json!({"id":o["id"]})).unwrap();
        assert_eq!(status["output"]["kind"], kind);
        let ack = json!({"id":o["id"],"receipt":id()});
        for _ in 0..2 {
            req(&mut h, app, "artifacts.ack", ack.clone()).unwrap();
        }
        assert!(req(
            &mut h,
            app,
            "artifacts.ack",
            json!({"id":o["id"],"receipt":id()})
        )
        .is_err());
    }
}
#[test]
fn offline_consent_and_override() {
    let (_d, mut h) = new();
    assert!(req(
        &mut h,
        "vektor",
        "operations.describe",
        json!({"operation":"image.swatch.v1"})
    )
    .is_err());
    assert!(req(
        &mut h,
        "manager",
        "preview.run",
        json!({"operation":"palette.generate.v1","args":{"seed":"#123456"},"consent":"once"})
    )
    .is_err());
    req(&mut h, "manager", "settings.set", json!({"offline":false})).unwrap();
    let (p, _) = plan(
        &mut h,
        "vektor",
        "palette.generate.v1",
        json!({"seed":"#123456"}),
    );
    assert!(req(&mut h, "vektor", "calls.commit", p).is_err());
    let o = req(
        &mut h,
        "vektor",
        "composer.open",
        json!({"acceptedKinds":["paletteRoles.v1"],"inputIds":[],"localContextId":id()}),
    )
    .unwrap();
    let mut s = json!({"id":o["id"],"operation":"palette.generate.v1","args":{"seed":"#123456","raw":{"model":"raster"}},"consent":"once"});
    assert!(req(&mut h, "manager", "composer.submit", s.clone()).is_err());
    s["args"] = json!({"seed":"#123456"});
    let w = h
        .request("manager", "s", "composer.submit", &s)
        .unwrap()
        .work
        .unwrap();
    h.dispatch(&w).unwrap();
    assert!(h.permitted(&w));
    req(&mut h, "manager", "settings.set", json!({"offline":true})).unwrap();
    assert!(!h.permitted(&w));
}
#[test]
fn newer_database_is_untouched() {
    let (d, h) = new();
    h.db.pragma_update(None, "user_version", 99).unwrap();
    drop(h);
    assert!(matches!(
        Hub::open(d.path()),
        Err(Error("VERSION_MISMATCH"))
    ));
    let db = rusqlite::Connection::open(d.path().join("hub.sqlite3")).unwrap();
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
            .unwrap(),
        99
    );
}

#[test]
fn handoff_is_explicit_scoped_and_revocable_on_either_side() {
    for revoke in ["chroma", "ovp"] {
        let (dir, mut hub) = new();
        let (p, cn) = plan(
            &mut hub,
            "chroma",
            "image.swatch.v1",
            json!({"seed":"#228877"}),
        );
        let work = run(&mut hub, "chroma", &p);
        let args = json!({"jobId":work.job,"recipient":"ovp"});
        assert!(req(&mut hub, "chroma", "handoffs.create", args.clone()).is_err());
        assert!(hub.job("ovp", &work.job).is_err());
        let sent = req(&mut hub, "manager", "handoffs.create", args.clone()).unwrap();
        assert_eq!(
            sent["id"],
            req(&mut hub, "manager", "handoffs.create", args).unwrap()["id"]
        );
        let oid = json!({"id":sent["id"]});
        assert!(req(&mut hub, "audacity", "composer.status", oid.clone()).is_err());
        let offer = req(&mut hub, "ovp", "composer.status", oid.clone()).unwrap();
        assert_eq!(offer["output"]["source"], "NeuralChroma");
        let asset = field(&offer["artifact"], "id").unwrap();
        let ticket = hub.ticket("ovp", "x", asset).unwrap();
        assert!(hub
            .redeem("ovp", "x", field(&ticket, "ticket").unwrap())
            .is_ok());
        let ticket = hub.ticket("ovp", "x", asset).unwrap();
        req(
            &mut hub,
            "manager",
            "grants.set",
            json!({"connectionId":cn,"app":revoke,"expectedEpoch":1,"enabled":false}),
        )
        .unwrap();
        assert!(hub
            .redeem("ovp", "x", field(&ticket, "ticket").unwrap())
            .is_err());
        drop(hub);
        let mut hub = Hub::open(dir.path()).unwrap();
        assert!(hub.ticket("ovp", "x", asset).is_err());
        assert!(!matches!(req(&mut hub,"ovp","composer.status",oid),Ok(v) if v["state"]=="ready"));
        assert_eq!(hub.job("chroma", &work.job).is_ok(), revoke == "ovp");
    }
}
#[test]
fn v1_upgrade_has_a_consistent_backup_and_no_repeat() {
    let d = tempfile::tempdir().unwrap();
    let old = rusqlite::Connection::open(d.path().join("hub.sqlite3")).unwrap();
    old.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    old.execute_batch(include_str!("base.sql")).unwrap();
    old.execute_batch(include_str!("ledger.sql")).unwrap();
    old.execute("UPDATE settings SET value=0 WHERE key='offline'", [])
        .unwrap();
    assert!(Hub::open(d.path()).unwrap().online());
    drop(old);
    assert!(Hub::open(d.path()).unwrap().online());
    let files: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("pre-v2"))
        .collect();
    assert_eq!(files.len(), 1);
    let backup = rusqlite::Connection::open(files[0].path()).unwrap();
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(!backup
        .query_row("SELECT value FROM settings WHERE key='offline'", [], |r| {
            r.get::<_, bool>(0)
        })
        .unwrap());
}

#[test]
fn renew_expired_lease_without_forking_import_identity_and_ack_late() {
    let (dir, mut h) = new();
    let (p, _) = plan(
        &mut h,
        "audacity",
        "audio.tone.v1",
        json!({"duration":0.2,"frequency":330}),
    );
    let w = run(&mut h, "audacity", &p);
    let args = json!({"jobId":w.job,"recipient":"ovp"});
    let offer = req(&mut h, "manager", "handoffs.create", args.clone()).unwrap();
    let oid = field(&offer, "id").unwrap();
    let previous = req(&mut h, "ovp", "composer.status", json!({"id":oid})).unwrap();
    let asset = field(&previous["artifact"], "id").unwrap();
    let ticket = h.ticket("ovp", "s", asset).unwrap();
    h.db.execute("UPDATE offers SET expires=0 WHERE id=?", [oid])
        .unwrap();
    assert!(h.ticket("ovp", "s", asset).is_err());
    let renewed = req(&mut h, "manager", "handoffs.create", args.clone()).unwrap();
    assert_eq!(renewed["id"], oid);
    assert!(h
        .redeem("ovp", "s", field(&ticket, "ticket").unwrap())
        .is_err());
    let latest = req(&mut h, "ovp", "composer.status", json!({"id":oid})).unwrap();
    assert_ne!(latest["artifact"]["id"], asset);
    h.db.execute("UPDATE offers SET expires=0 WHERE id=?", [oid])
        .unwrap();
    h.db.execute("UPDATE artifacts SET expires_ms=0 WHERE app='ovp'", [])
        .unwrap();
    drop(h);
    let mut h = Hub::open(dir.path()).unwrap();
    let ack = json!({"id":oid,"receipt":id()});
    assert!(req(&mut h, "chroma", "artifacts.ack", ack.clone()).is_err());
    req(&mut h, "ovp", "artifacts.ack", ack.clone()).unwrap();
    req(&mut h, "ovp", "artifacts.ack", ack).unwrap();
    assert_eq!(
        req(&mut h, "manager", "handoffs.create", args),
        Err(Error("ALREADY_RECEIVED"))
    );
}

#[test]
fn connection_navigation_is_one_shot_and_cannot_authorize() {
    let (_d, mut h) = new();
    let view = json!({"view":"connections"});
    let before = req(&mut h, "chroma", "connections.list", json!({})).unwrap();
    assert!(h.navigate("other", &view).is_err());
    for p in [
        json!({"view":"connections","appId":"ovp"}),
        json!({"view":"connections","enabled":true}),
        json!({"view":"run"}),
        json!({"providerId":"suite.audio.tone"}),
    ] {
        assert!(h.navigate("chroma", &p).is_err());
    }
    h.navigate("chroma", &view).unwrap();
    for (role, value) in [
        ("ovp", Value::Null),
        ("manager", json!("chroma")),
        ("manager", Value::Null),
    ] {
        let state = req(&mut h, role, "state.snapshot", json!({})).unwrap();
        assert_eq!(state["manageAccess"], value);
    }
    assert_eq!(
        before,
        req(&mut h, "chroma", "connections.list", json!({})).unwrap()
    );
}
