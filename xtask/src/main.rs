use hub_client::{
    platform::{self, Build, Registry},
    wire::{self, id, Asset},
    Client,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
fn build(role: &str, path: &Path) -> Build {
    let path = path.canonicalize().expect("missing binary");
    Build {
        role: role.into(),
        sha256: platform::digest(&path).unwrap(),
        path,
        version: env!("CARGO_PKG_VERSION").into(),
    }
}
fn run(prog: &str, args: &[&str]) {
    assert!(
        Command::new(prog).args(args).status().unwrap().success(),
        "command failed: {prog} {args:?}"
    );
}
fn schemas(write: bool) {
    let schema = schemars::schema_for!(wire::Offer);
    let s = serde_json::to_string_pretty(&schema).unwrap() + "\n";
    let mut fields = String::new();
    for name in ["Offer", "Asset"] {
        let v = serde_json::to_value(&schema).unwrap();
        let node = if name == "Offer" {
            &v
        } else {
            &v["$defs"][name]
        };
        fields.push_str(&format!("export interface {name} {{\n"));
        for (k, t) in node["properties"].as_object().unwrap() {
            let ty = if t.get("anyOf").is_some() {
                "Asset | null"
            } else {
                match t["type"].as_str() {
                    Some("string") => "string",
                    Some("integer") => "number",
                    _ => "unknown",
                }
            };
            fields.push_str(&format!("  {k}: {ty}\n"));
        }
        fields.push_str("}\n");
    }
    for (p, content) in [
        ("fixtures/offer.schema.json", s),
        ("packages/contracts-ts/index.ts", fields),
    ] {
        if write {
            fs::create_dir_all(Path::new(p).parent().unwrap()).unwrap();
            fs::write(p, content).unwrap()
        } else {
            assert_eq!(
                fs::read_to_string(p).unwrap(),
                content,
                "run cargo xtask generate"
            )
        }
    }
}
fn bin(name: &str) -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}
fn install(root: &Path, extra: Vec<Build>, interactive: bool) {
    if !cfg!(debug_assertions) {
        panic!("development only");
    }
    // Share the SwiftUI installer's lock, including when Register.command
    // explicitly replaces a complete development enrollment.
    let path = root.join("setup.lock");
    assert!(!path.is_symlink(), "Invalid setup lock");
    let guard = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)
        .expect("Open setup lock");
    guard.try_lock().expect("Another installer is running");
    let mut builds = vec![build("broker", &bin("neural-hubd"))];
    if interactive {
        let manager = bin("neural-manager");
        #[cfg(target_os = "macos")]
        assert!(
            manager
                .parent()
                .is_some_and(|p| p.ends_with("Contents/MacOS")),
            "Use scripts/build-macos.sh on Mac to select SwiftUI"
        );
        builds.push(build("manager", &manager));
        let runtime = bin("neural-help-model");
        if runtime.is_file() {
            builds.push(build("help-runtime", &runtime));
        }
    }
    builds.extend(extra);
    for (index, entry) in builds.iter().enumerate() {
        assert!(
            !builds[..index]
                .iter()
                .any(|b| b.path == entry.path || b.role == entry.role),
            "Each enrolled executable must have one distinct identity"
        );
    }
    let file = tempfile::NamedTempFile::new_in(root).unwrap();
    serde_json::to_writer_pretty(
        file.as_file(),
        &Registry {
            domain: "development".into(),
            builds,
        },
    )
    .unwrap();
    file.as_file().sync_all().unwrap();
    file.persist(root.join("enrollment.json")).unwrap();
}
#[cfg(all(unix, debug_assertions))]
mod stdio_fixture;
async fn media_sample(mut c: Client, epoch: &Value) -> Value {
    let mut result = json!({"app":c.app,"epoch":epoch});
    match c.app.as_str() {
        "audacity" => {
            let v = c
                .request(
                    "composer.open",
                    json!({"acceptedKinds":["audio.wav.v1"],"localContextId":id(),"inputIds":[]}),
                )
                .await
                .unwrap();
            result["offer"] = v["id"].clone();
        }
        "manager" => {
            #[cfg(all(unix, debug_assertions))]
            {
                result["stdio"] = stdio_fixture::run(&mut c).await;
            }
            let pending = c.request("state.snapshot", json!({})).await.unwrap();
            let open = &pending["requests"][0];
            assert_eq!(open["app"], "audacity");
            let v=c.request("composer.submit",json!({"id":open["id"],"operation":"audio.tone.v1","args":{"frequency":440,"duration":1}})).await.unwrap();
            for _ in 0..200 {
                let s = c.request("state.snapshot", json!({})).await.unwrap();
                if s["jobs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|j| j["jobId"] == v["jobId"] && j["state"] == "ready")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let p = json!({"jobId":v["jobId"],"recipient":"ovp"});
            let offer = c.request("handoffs.create", p.clone()).await.unwrap();
            assert_eq!(
                c.request("handoffs.create", p).await.unwrap()["id"],
                offer["id"]
            );
            result["offer"] = offer["id"].clone();
        }
        "ovp" => {
            let snapshot = c.request("state.snapshot", json!({})).await.unwrap();
            let offers = snapshot["requests"].as_array().unwrap();
            assert_eq!(offers.len(), 1);
            let handle = offers[0]["id"].as_str().unwrap();
            let offer = c.observe(handle).await.unwrap();
            assert_eq!(offer.output.unwrap()["source"], "Audacity Studio");
            let asset = offer.artifact.unwrap();
            let mut bytes = vec![];
            c.receive(&asset, &mut bytes, 1 << 20).await.unwrap();
            assert_eq!(&bytes[..4], b"RIFF");
            assert_eq!(bytes.len(), 48000 * 2 + 44);
            let receipt = id();
            c.finish(handle, Some(&receipt)).await.unwrap();
            c.finish(handle, Some(&receipt)).await.unwrap();
            assert!(c.finish(handle, Some(&id())).await.is_err());
            result["samples"] = json!(48000);
        }
        _ => panic!("unexpected demo principal"),
    }
    result
}
async fn sample() -> Value {
    let mut c = Client::open()
        .await
        .expect("connecting verified demo client");
    let health = c.request("health.get", json!({})).await.unwrap();
    if !matches!(c.app.as_str(), "vektor" | "chroma") {
        return media_sample(c, &health["epoch"]).await;
    }
    let mut results = vec![];
    for (op, args) in [
        ("icon.search.v1", json!({"query":"star"})),
        ("palette.local.v1", json!({"seed":"#16697A"})),
    ] {
        let d = c
            .request("operations.describe", json!({"operation":op}))
            .await
            .unwrap();
        let intent = id();
        let plan=c.request("calls.prepare",json!({"operation":op,"operationRevision":1,"args":args,"inputIds":[],"intentId":intent,"connectionId":d["connectionId"]})).await.unwrap();
        let commit = json!({"planId":plan["planId"],"intentId":intent});
        let receipt = c.request("calls.commit", commit.clone()).await.unwrap();
        assert_eq!(
            c.request("calls.commit", commit).await.unwrap()["replayed"],
            true
        );
        let job = loop {
            let j = c
                .request("jobs.get", json!({"jobId":receipt["jobId"]}))
                .await
                .unwrap();
            if j["state"] == "ready" {
                break j;
            }
            assert!(matches!(
                j["state"].as_str(),
                Some("queued" | "dispatching")
            ));
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        if op == "icon.search.v1" {
            let asset: Asset = serde_json::from_value(job["artifacts"][0].clone()).unwrap();
            let mut bytes = vec![];
            c.receive(&asset, &mut bytes, 32768).await.unwrap();
            assert!(String::from_utf8(bytes).unwrap().contains("<path"));
        } else {
            assert_eq!(job["output"]["roles"]["primary"], "#16697A")
        }
        results.push(job["output"]["kind"].clone());
    }
    assert!(c.request("diagnostics.export", json!({})).await.is_err());
    json!({"app":c.app,"epoch":health["epoch"],"results":results})
}
async fn demo() {
    #[cfg(debug_assertions)]
    println!("{}", hub_core::conformance::rehearse().unwrap());
    run(
        "cargo",
        &["build", "--locked", "--quiet", "-p", "neural-hubd"],
    );
    let dir = tempfile::Builder::new()
        .prefix("hub-demo")
        .tempdir()
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    }
    std::env::set_var("NEURAL_HUB_DEV_ROOT", &root);
    platform::private(&root).unwrap();
    let mut builds = vec![build("vektor", &std::env::current_exe().unwrap())];
    let mut clients = vec![];
    for role in ["chroma", "audacity", "manager", "ovp"] {
        let path = root.join(format!("{role}{}", std::env::consts::EXE_SUFFIX));
        fs::copy(std::env::current_exe().unwrap(), &path).unwrap();
        builds.push(build(role, &path));
        clients.push(path)
    }
    install(&root, builds, false);
    let start = Instant::now();
    let mut child = tokio::process::Command::new(bin("neural-hubd"))
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    for _ in 0..150 {
        if platform::connect(&platform::endpoint(&root).unwrap())
            .await
            .is_ok()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    println!("Broker available after {} ms", start.elapsed().as_millis());
    let a = sample().await;
    println!("{a}");
    for path in clients {
        let b = Command::new(path)
            .env("NEURAL_TEST_CANARY", "test-value")
            .arg("sample")
            .output()
            .unwrap();
        assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
        let b: Value = serde_json::from_slice(&b.stdout).unwrap();
        assert_eq!(a["epoch"], b["epoch"]);
        assert_ne!(a["app"], b["app"]);
        println!("{b}");
    }
    child.kill().await.unwrap();
    let sock = platform::endpoint(&root).unwrap();
    let _ = fs::remove_file(&sock);
    #[cfg(unix)]
    let _ = fs::remove_dir(sock.parent().unwrap());
}
#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        #[cfg(all(unix, debug_assertions))]
        Some("fixture-stdio" | "fixture-slow") => stdio_fixture::serve(args[1] == "fixture-slow"),
        #[cfg(all(unix, debug_assertions))]
        Some("fixture-media") => stdio_fixture::media_server(),
        #[cfg(all(unix, debug_assertions))]
        Some("media-check" | "agent-check") => {
            stdio_fixture::media_check(args[1] == "agent-check").await
        }
        #[cfg(all(unix, debug_assertions))]
        None if std::env::var_os("NEURAL_HUB_DEV_ROOT").is_some()
            && std::path::Path::new(&args[0]).ends_with("neural-manager") =>
        {
            // Opening the test approval UI has no effect in the disposable profile.
        }
        Some("demo") => demo().await,
        Some("sample") => println!("{}", sample().await),
        Some("generate") => schemas(true),
        Some("enroll") => {
            let root = platform::root().unwrap();
            install(
                &root,
                args[2..]
                    .iter()
                    .map(|a| {
                        let (role, path) = a.split_once('=').expect("app=/absolute/path");
                        assert!(hub_core::catalog::APPS.contains(&role));
                        build(role, Path::new(path))
                    })
                    .collect(),
                true,
            );
            println!("Enrolled isolated development builds in {}", root.display())
        }
        Some("verify") => {
            schemas(false);
            run(
                "node",
                &["--experimental-strip-types", "tools/catalog/check.ts"],
            );
            if cfg!(windows) {
                run("cmd", &["/C", "npm", "test", "--prefix", "tools/catalog"]);
            } else {
                run("npm", &["test", "--prefix", "tools/catalog"]);
            }
            run("cargo", &["fmt", "--all", "--", "--check"]);
            run(
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ],
            );
            run("cargo", &["test", "--workspace", "--locked"]);
            demo().await;
        }
        _ => panic!("cargo xtask generate | enroll [app=path...] | demo | verify"),
    }
}
