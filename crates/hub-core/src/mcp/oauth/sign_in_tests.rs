use super::*;

fn metadata_for(p: &Profile, hosted: bool) -> Metadata {
    let issuer = address(p.issuer.unwrap(), false).unwrap();
    let authorize = if p.id == "audio.elevenlabs" {
        "https://elevenlabs.io/app/oauth/authorize".to_owned()
    } else {
        issuer.join("authorize").unwrap().to_string()
    };
    let doc = json!({
        "issuer":issuer.as_str(), "authorization_endpoint":authorize,
        "token_endpoint":issuer.join("token").unwrap().as_str(),
        "code_challenge_methods_supported":["S256"],
        "authorization_response_iss_parameter_supported":true,
        "client_id_metadata_document_supported":hosted
    });
    let endpoint = address(p.address, false).unwrap();
    let spelling = if p.id == "chroma.bfl" {
        p.address.trim_end_matches('/')
    } else {
        p.address
    };
    let (resource, issuer) = resource_and_issuer(
        p,
        &endpoint,
        &json!({"resource":spelling,"authorization_servers":[issuer.as_str()]}),
    )
    .unwrap();
    validate(p, resource, issuer, &doc).unwrap()
}

fn test_registration(m: &Metadata, client: &str) -> Registration {
    Registration {
        issuer: m.issuer.clone(),
        resource: address(&m.resource, false).unwrap(),
        authorize: m.authorize.clone(),
        token: m.token.clone(),
        client_id: client.into(),
        scopes: m.scopes.clone(),
        require_issuer: m.require_issuer,
    }
}

#[tokio::test]
async fn hosted_sign_in_uses_the_published_identity_and_an_issuer_specific_path() {
    let doc: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../website/neural-hub.json"
    )))
    .unwrap();
    assert_eq!(doc["client_id"], HOSTED_CLIENT_ID);
    let (_d, db) = super::super::tests::database(true);
    let policy = Policy(db);
    let (_, client) = mpsc::channel(1);
    let mut progress = Progress {
        phase: Arc::new(Mutex::new(Phase::Checking)),
        client,
    };
    let mut seen = BTreeSet::new();
    for path in doc["redirect_uris"].as_array().unwrap() {
        let base = Url::parse(path.as_str().unwrap()).unwrap();
        assert_eq!(base.host_str(), Some("127.0.0.1"));
        let id = base.path().strip_prefix("/callback/").unwrap();
        assert!(seen.insert(id.to_owned()));
        let profile = Profile::reviewed(id).unwrap();
        let meta = metadata_for(&profile, true);
        let mut redirect = Attempt::callback(49381).unwrap();
        let cid = registration(&meta, &mut redirect, &policy, &mut progress, false)
            .await
            .unwrap();
        assert_eq!(cid, HOSTED_CLIENT_ID);
        let mut expected = base.clone();
        expected.set_port(Some(49381)).unwrap();
        assert_eq!(expected, redirect);
        let reg = || test_registration(&meta, &cid);
        let mut other = redirect.clone();
        other.set_path(if id == "audio.elevenlabs" {
            "/callback/audio.suno"
        } else {
            "/callback/audio.elevenlabs"
        });
        assert!(Attempt::with_callback(reg(), other).is_err());
        assert!(
            Attempt::with_callback(test_registration(&meta, "other"), redirect.clone()).is_err()
        );
        assert!(
            Attempt::with_resource(reg(), redirect.clone(), "https://other.example/".into())
                .is_err()
        );
        let (attempt, auth) =
            Attempt::with_resource(reg(), redirect.clone(), meta.resource.clone()).unwrap();
        let params = auth.query_pairs().collect::<BTreeMap<_, _>>();
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["redirect_uri"], redirect.as_str());
        assert_eq!(params["resource"], meta.resource);
        let target = format!(
            "{}?state={}&iss={}&code=fixture",
            redirect.path(),
            params["state"],
            meta.issuer
        );
        let exchange = attempt.accept(redirect.authority(), &target).unwrap();
        let form =
            url::form_urlencoded::parse(exchange.body.as_bytes()).collect::<BTreeMap<_, _>>();
        assert_eq!(form["redirect_uri"], redirect.as_str());
        assert_eq!(form["client_id"], HOSTED_CLIENT_ID);
        assert_eq!(form["resource"], meta.resource);
        assert!(!form.contains_key("client_secret"));
    }
    assert_eq!(seen.len(), 8);
    // A missing registration option must not turn a normal sign-in into a developer form.
    let p = Profile::reviewed("audio.elevenlabs").unwrap();
    let mut redirect = Attempt::callback(49381).unwrap();
    let result = registration(
        &metadata_for(&p, false),
        &mut redirect,
        &policy,
        &mut progress,
        false,
    )
    .await;
    assert_eq!(result, Err(CLIENT));
    assert!(matches!(*progress.phase.lock().unwrap(), Phase::Checking));
}

#[test]
fn provider_grants_remain_scoped_to_the_requested_directory_access() {
    let check = |id: &str, scope: Value| {
        let p = Profile::reviewed(id).unwrap();
        let meta = metadata_for(&p, false);
        let exchange = Exchange {
            token: meta.token,
            body: Zeroizing::new(String::new()),
            scopes: meta.scopes,
        };
        let mut reply = json!({"access_token":"fixture","token_type":"Bearer","expires_in":300,"refresh_token":"discard"});
        if scope != Value::Null {
            reply["scope"] = scope
        }
        parse_token(&p, &exchange, reply).map(|_| ())
    };
    for (id, scope) in [
        ("chroma.scenario", "email offline_access profile"),
        ("chroma.scenario", "profile email"),
        ("audio.suno", "api:v0"),
        ("audio.suno", "api:v0 visuals"),
        ("audio.suno", "offline_access visuals api:v0"),
        ("chroma.higgsfield", "offline_access openid"),
        ("audio.elevenlabs", "user_read"),
        ("chroma.magnific", "mcp:custom-audience openid"),
        (
            "chroma.magnific",
            "openid email profile mcp:custom-audience offline_access",
        ),
    ] {
        check(id, json!(scope)).unwrap();
        check(id, Value::Null).unwrap();
        assert_eq!(
            check(id, json!(format!("{scope} admin"))),
            Err(Error("OAUTH_SCOPE_MISMATCH"))
        );
    }
    for (id, scope) in [
        ("audio.suno", "offline_access"),
        ("audio.suno", "profile:read"),
        ("audio.suno", "visuals"),
        ("audio.suno", "api:v0 visuals credits:spend"),
        ("audio.suno", "api:v0 visuals library:write"),
        ("chroma.magnific", "openid mcp:custom-audience visuals"),
        ("chroma.scenario", "profile projects:write"),
        ("chroma.replicate", "profile email"),
        ("audio.elevenlabs", "user_read text_to_speech"),
        ("chroma.magnific", "openid"),
        ("chroma.magnific", "openid profile email offline_access"),
        (
            "chroma.magnific",
            "profile email offline_access mcp:custom-audience",
        ),
        (
            "chroma.magnific",
            "openid mcp:custom-audience credits:spend",
        ),
    ] {
        assert_eq!(check(id, json!(scope)), Err(Error("OAUTH_SCOPE_MISMATCH")));
    }
    assert!(check("audio.suno", json!(["api:v0", "visuals"])).is_err());
    assert_eq!(status(403), Err(Error("SCOPE_REQUIRED")));
}
