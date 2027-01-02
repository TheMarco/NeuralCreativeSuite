use super::*;

fn metadata_for(p: &Profile, hosted: bool) -> Metadata {
    let issuer = address(p.issuer.unwrap_or("https://issuer.example"), false).unwrap();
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
    let endpoint = address(
        if p.id == "custom.http" {
            "https://server.example/mcp"
        } else {
            p.address
        },
        false,
    )
    .unwrap();
    let spelling = if p.id == "chroma.bfl" {
        p.address.trim_end_matches('/')
    } else {
        endpoint.as_str()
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
        ("audio.elevenlabs", "flows user_read"),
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
        ("audio.elevenlabs", "user_read"),
        ("audio.elevenlabs", "flows user_read convai_write"),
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

/// Complete a real browser callback on loopback with an inert grant. No
/// external registration, consent or token service is contacted in this test.
pub(in crate::mcp) async fn directory_grant(p: &Profile) -> (Credential, i64) {
    let dynamic = matches!(
        p.id,
        "recraft.remote"
            | "chroma.scenario"
            | "chroma.replicate"
            | "custom.http"
            | "dreamina.remote"
    );
    let meta = metadata_for(p, !dynamic);
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let mut redirect = Attempt::callback(listener.local_addr().unwrap().port()).unwrap();
    let client = if dynamic {
        let doc = registration_document(&redirect, false);
        assert_eq!(doc["redirect_uris"], json!([redirect.as_str()]));
        assert_eq!(doc["token_endpoint_auth_method"], "none");
        "fixture-native"
    } else {
        redirect.set_path(hosted_path(&meta.issuer).unwrap());
        HOSTED_CLIENT_ID
    };
    let new_attempt = || {
        Attempt::with_resource(
            test_registration(&meta, client),
            redirect.clone(),
            meta.resource.clone(),
        )
        .unwrap()
    };
    for denied in [true, false] {
        let (attempt, url) = new_attempt();
        let fields = url.query_pairs().collect::<BTreeMap<_, _>>();
        let query = if denied {
            format!(
                "state={}&error=access_denied&iss={}",
                fields["state"], meta.issuer
            )
        } else {
            format!(
                "state={}&iss=https://other.example&code=bad",
                fields["state"]
            )
        };
        assert!(attempt
            .accept(
                redirect.authority(),
                &format!("{}?{query}", redirect.path())
            )
            .is_err());
    }
    let (attempt, url) = new_attempt();
    let fields = url.query_pairs().collect::<BTreeMap<_, _>>();
    let expected = match p.id {
        "chroma.fal" | "chroma.hedra" | "chroma.higgsfield" | "recraft.remote" => "openid",
        "chroma.huggingface" => "openid read-mcp",
        "chroma.scenario" | "chroma.replicate" | "chroma.bfl" => "",
        "chroma.magnific" => "mcp:custom-audience openid",
        "audio.elevenlabs" => "flows user_read",
        "audio.suno" => "api:v0",
        "dreamina.remote" => "canvas:mcp:read canvas:mcp:write",
        "custom.http" => "",
        _ => panic!("Unreviewed browser connection {}", p.id),
    };
    assert_eq!(
        fields.get("scope").map(|v| v.as_ref()).unwrap_or(""),
        expected,
        "{}",
        p.id
    );
    assert_eq!(fields["resource"], meta.resource);
    assert_eq!(fields["client_id"], client);
    assert_eq!(fields["redirect_uri"], redirect.as_str());
    assert_eq!(fields["code_challenge_method"], "S256");
    let browser = async {
        let mut socket = TcpStream::connect(redirect.authority()).await.unwrap();
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query
            .append_pair("code", "fixture-code")
            .append_pair("state", &fields["state"])
            .append_pair("iss", meta.issuer.as_str().trim_end_matches('/'));
        let message = format!(
            "GET {}?{} HTTP/1.1\r\nHost: {}\r\n\r\n",
            redirect.path(),
            query.finish(),
            redirect.authority()
        );
        socket.write_all(message.as_bytes()).await.unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).await.unwrap();
        assert!(reply.contains("Sign-in received") && reply.contains("Cache-Control: no-store"));
        assert!(!reply.contains("fixture-code") && !reply.contains(fields["state"].as_ref()));
    };
    let (exchange, _) = tokio::join!(callback(listener, attempt, &redirect), browser);
    let exchange = exchange.unwrap();
    let form = url::form_urlencoded::parse(exchange.body.as_bytes()).collect::<BTreeMap<_, _>>();
    assert_eq!(form["code"], "fixture-code");
    assert_eq!(form["resource"], meta.resource);
    assert_eq!(form["client_id"], client);
    assert!(form["code_verifier"].len() >= 43);
    let grant = match p.id {
        "chroma.scenario" => "email profile offline_access",
        "chroma.higgsfield" => "openid offline_access",
        "chroma.magnific" => "email profile openid offline_access mcp:custom-audience",
        "audio.suno" => "api:v0 visuals",
        _ => expected,
    };
    let reply = json!({"access_token":"fixture-partial","token_type":"Bearer","expires_in":300,
        "scope":grant,"refresh_token":"fixture-refresh"});
    let mut excess = reply.clone();
    excess["scope"] = json!(format!("{grant} unrelated:write"));
    assert_eq!(
        parse_token(p, &exchange, excess).err(),
        Some(Error("OAUTH_SCOPE_MISMATCH"))
    );
    let (credential, expires) = parse_token(p, &exchange, reply).unwrap();
    assert!(expires > now() && expires <= now() + 300_000);
    (credential, expires)
}

#[test]
fn malformed_and_expired_grants_are_rejected_before_listing() {
    let profile = Profile::reviewed("audio.suno").unwrap();
    let meta = metadata_for(&profile, true);
    let exchange = Exchange {
        token: meta.token,
        body: Zeroizing::new(String::new()),
        scopes: meta.scopes,
    };
    let parse = |value| parse_token(&profile, &exchange, value).map(|(_, time)| time);
    for invalid in [
        json!({}),
        json!([]),
        json!("unavailable"),
        Value::Null,
        json!(false),
        json!({"access_token":"test","token_type":"Other"}),
        json!({"access_token":"test","token_type":"Bearer","scope":[]}),
        json!({"access_token":"","token_type":"Bearer"}),
    ] {
        assert!(parse(invalid).is_err());
    }
    let token = json!({"access_token":"test","token_type":"Bearer","scope":"api:v0 visuals"});
    for bad in [
        json!(0),
        json!(-1),
        json!("0"),
        json!("expired"),
        json!([]),
        json!(1.9),
        json!(false),
        Value::Null,
    ] {
        let mut invalid = token.clone();
        invalid["expires_in"] = bad.clone();
        assert!(
            parse(invalid).is_err(),
            "unexpected acceptance of expires_in={bad}"
        );
    }
    for ttl in [json!("120"), json!(120)] {
        let mut valid = token.clone();
        valid["expires_in"] = ttl;
        let start = now();
        let end = parse(valid).unwrap();
        assert!((start + 120_000..=now() + 120_000).contains(&end));
    }
    let start = now();
    let end = parse(token).unwrap();
    assert!((start + 3_600_000..=now() + 3_600_000).contains(&end));
}

#[test]
fn remember_preserves_provider_defaults_or_extends_a_read_scope() {
    let profile = Profile::reviewed("custom.http").unwrap();
    for (read, remember, expected) in [
        (false, true, None),
        (true, true, Some("offline_access read")),
        (true, false, Some("read")),
    ] {
        let mut meta = metadata_for(&profile, false);
        meta.refresh_supported = true;
        meta.offline_scope = true;
        if read {
            meta.scopes.insert("read".into());
        }
        configure_renewal(&mut meta, &profile, remember);
        let (_, url) = Attempt::begin(test_registration(&meta, "client"), 4312).unwrap();
        assert_eq!(
            url.query_pairs()
                .find(|(k, _)| k == "scope")
                .map(|(_, v)| v.into_owned())
                .as_deref(),
            expected
        );
    }
}
