use super::*;
use hub_core::Hub;

fn service(real: bool) -> (tempfile::TempDir, Service) {
    let root = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Hub::open(root.path()).unwrap()));
    let runtime = Runtime::fixture(root.path(), real);
    let s = Service::new(db, runtime);
    // Simulate a busy helper so we can inspect the waiting jobs deterministically.
    if !real {
        s.0.state.lock().unwrap().driving = true;
    }
    (root, s)
}

fn select() -> Value {
    json!({"question":"How do I change the color inside a shape?",
           "candidates":["Export a copy of your work.","Choose Fill to set the color inside the selected shape."]})
}

fn enable(s: &Service, app: &str) {
    let status = s
        .request(app, "config", "help.access", json!({"enabled":true}))
        .unwrap();
    assert_eq!(status["enabled"], true);
}

#[test]
fn role_offline_terms_and_disclosure_boundaries() {
    let (root, s) = service(false);
    assert_eq!(s.request("ovp", "A", "help.select", select()), Err(DENIED));
    for name in [
        "help.install",
        "help.info",
        "help.stop",
        "help.remove",
        "help.revoke",
    ] {
        assert_eq!(
            s.request("ovp", "A", name, json!({})),
            Err(Error("METHOD_NOT_FOUND"))
        );
    }
    assert!(s.request("manager", "C", "help.select", select()).is_err());
    assert!(s
        .request("manager", "C", "help.access", json!({"enabled":true}))
        .is_err());
    assert!(s
        .request(
            "ovp",
            "A",
            "help.access",
            json!({"enabled":true,"appId":"chroma"})
        )
        .is_err());
    enable(&s, "ovp");
    let local = s.request("ovp", "A", "help.status", json!({})).unwrap();
    assert_eq!(local["ready"], true);
    assert!(local.get("enabledApps").is_none());
    assert_eq!(
        s.request("vektor", "B", "help.status", json!({})).unwrap()["enabled"],
        false
    );
    for field in [
        "system",
        "appId",
        "profileId",
        "model",
        "path",
        "callback",
        "url",
    ] {
        let mut invalid = select();
        invalid[field] = json!("test");
        assert_eq!(s.request("ovp", "A", "help.select", invalid), Err(INVALID));
    }
    let db = s.0.db.lock().unwrap();
    assert!(!db.help_enabled("ovp", "new-revision").unwrap());
    drop(db);
    s.0.model.remove().unwrap();
    for (license, error) in [
        ("outdated", "HELP_TERMS"),
        (model::manifest().license_sha256.as_str(), "OFFLINE"),
    ] {
        assert_eq!(
            s.request(
                "manager",
                "C",
                "help.install",
                json!({"source":"download","licenseSha256":license})
            ),
            Err(Error(error))
        );
    }
    s.settings("C", &json!({"offline":false})).unwrap();
    let request = json!({"source":"download","licenseSha256":model::manifest().license_sha256});
    for _ in 0..2 {
        assert_eq!(
            s.request("manager", "C", "help.install", request.clone())
                .unwrap()["started"],
            true
        )
    }
    let stop =
        s.0.state
            .lock()
            .unwrap()
            .admin
            .as_ref()
            .unwrap()
            .stop
            .clone();
    assert!(!stop.load(Ordering::Acquire));
    s.settings("C", &json!({"offline":true})).unwrap();
    assert!(stop.load(Ordering::Acquire));
    drop(s);
    assert!(!Hub::open(root.path())
        .unwrap()
        .help_enabled("ovp", &revision())
        .unwrap());
}

#[test]
fn jobs_cannot_cross_editors_sessions_or_permission_epochs() {
    let (_root, s) = service(false);
    let mut handles = vec![];
    for app in APPS {
        enable(&s, app);
        let owner = s.session(app, "one");
        let id = s.request(app, "one", "help.select", select()).unwrap();
        assert_eq!(s.request(app, "other", "help.select", select()), Err(BUSY));
        handles.push((app, owner, id))
    }
    for (app, _, ticket) in &handles {
        for other in APPS {
            for method in ["help.result", "help.cancel"] {
                let sid = if *app == other { "other" } else { "one" };
                assert_eq!(
                    s.request(other, sid, method, ticket.clone()).unwrap()["state"],
                    "expired"
                );
            }
        }
        assert_eq!(
            s.request(app, "one", "help.result", ticket.clone())
                .unwrap()["state"],
            "pending"
        );
    }
    let (app, guard, ticket) = handles.pop().unwrap();
    let stop = s.0.state.lock().unwrap().jobs[app].stop.clone();
    drop(guard);
    assert!(stop.load(Ordering::Acquire));
    assert_eq!(
        s.request(app, "one", "help.result", ticket).unwrap()["state"],
        "expired"
    );
    let (app, _guard, ticket) = handles.pop().unwrap();
    for _ in 0..2 {
        assert_eq!(
            s.request(app, "one", "help.cancel", ticket.clone())
                .unwrap()["state"],
            "cancelled"
        );
    }
    let (app, _guard, ticket) = handles.pop().unwrap();
    s.request("manager", "M", "help.revoke", json!({"editor":app}))
        .unwrap();
    enable(&s, app);
    assert_eq!(
        s.request(app, "one", "help.result", ticket).unwrap()["state"],
        "expired"
    );
    let (app, _guard, ticket) = handles.pop().unwrap();
    s.0.state.lock().unwrap().jobs.get_mut(app).unwrap().created -= TTL;
    assert_eq!(
        s.request(app, "one", "help.result", ticket).unwrap()["state"],
        "expired"
    );
}

fn idle(s: &Service) {
    let start = Instant::now();
    while s.busy() {
        assert!(start.elapsed() < Duration::from_secs(120));
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "requires an existing licensed model and the signed or locally built helper"]
fn offline_copy_and_real_parallel_selection() {
    let (root, s) = service(true);
    let info = s.request("manager", "M", "help.info", json!({})).unwrap();
    assert_eq!(info["offline"], true);
    assert_eq!(info["studioCopy"], true);
    assert_eq!(info["status"]["installed"], false);
    s.request(
        "manager",
        "M",
        "help.install",
        json!({"source":"studio","licenseSha256":info["model"]["licenseSha256"]}),
    )
    .unwrap();
    idle(&s);
    let info = s.request("manager", "M", "help.info", json!({})).unwrap();
    assert_eq!(info["issue"], Value::Null);
    assert_eq!(info["status"]["installed"], true);
    assert_eq!(info["enabledApps"], json!([]));
    let mut handles = vec![];
    for app in APPS {
        enable(&s, app);
        let ticket = s.request(app, "a", "help.select", select()).unwrap();
        handles.push((app, ticket));
    }
    let (first, ticket) = handles.remove(0);
    s.request(first, "a", "help.cancel", ticket.clone())
        .unwrap();
    idle(&s);
    assert_eq!(
        s.request(first, "a", "help.result", ticket).unwrap()["state"],
        "cancelled"
    );
    for (app, ticket) in handles {
        assert_eq!(
            s.request(app, "a", "help.result", ticket).unwrap(),
            json!({"state":"ready","choice":1})
        );
    }
    let remove = |apps: Value| {
        s.request(
            "manager",
            "m",
            "help.remove",
            json!({"sha256":model::manifest().sha256,"apps":apps}),
        )
    };
    assert_eq!(remove(json!([])), Err(Error("HELP_RECONFIRM")));
    remove(json!(APPS)).unwrap();
    idle(&s);
    assert!(s.0.model.legacy_available());
    assert!(!s.0.model.status().installed);
    assert!(s.apps().unwrap().is_empty());
    drop(s);
    let data = std::fs::read(root.path().join("hub.sqlite3")).unwrap();
    assert!(!String::from_utf8_lossy(&data).contains("color inside a shape"));
}
