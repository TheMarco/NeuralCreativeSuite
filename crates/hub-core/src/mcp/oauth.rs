//! Interactive OAuth for a reviewed MCP origin. No client secrets in the app,
//! no embedded browser, no redirect following and no token in a progress reply.
use super::*;
use crate::auth::{hosted_path, Attempt, Exchange, Registration, HOSTED_CLIENT_ID};
use net::{address, bounded, client, network_error, status, Credential};
use std::collections::BTreeSet;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use url::Url;
use zeroize::Zeroizing;

const META: Error = Error("OAUTH_METADATA");
const CLIENT: Error = Error("CLIENT_ID_REQUIRED");
const LOGIN: Error = Error("AUTH_REQUIRED");
const DENIED: Error = Error("SIGN_IN_DENIED");
const EXPIRED: Error = Error("SIGN_IN_TIMEOUT");

async fn json_response(res: reqwest::Response) -> Result<Value> {
    status(res.status().as_u16())?;
    if !net::mime(&res).eq_ignore_ascii_case("application/json") {
        return Err(META);
    }
    let data = bounded(res, 128 << 10).await?;
    hub_client::wire::parse(&data).map_err(|_| META)
}
async fn metadata(policy: &Policy, base: &Url, paths: &[String]) -> Result<Value> {
    for path in paths {
        let mut url = base.clone();
        url.set_path(path);
        policy.check()?;
        let req = client(&url, false)
            .await?
            .get(url)
            .header("Accept", "application/json");
        policy.check()?;
        let res = req.send().await.map_err(network_error)?;
        if matches!(res.status().as_u16(), 404 | 405) {
            continue;
        }
        return json_response(res).await;
    }
    Err(META)
}
fn listed(value: &Value, needle: &str) -> bool {
    value
        .as_array()
        .is_some_and(|a| a.iter().any(|item| item == needle))
}
fn url(v: &Value) -> Result<Url> {
    address(v.as_str().ok_or(META)?, false).map_err(|_| META)
}
fn resource_and_issuer(p: &Profile, endpoint: &Url, doc: &Value) -> Result<(String, Url)> {
    let resource = url(&doc["resource"])?;
    let expected = if p.id == "custom.http" {
        doc["authorization_servers"]
            .as_array()
            .and_then(|items| items.iter().find_map(|v| url(v).ok()))
            .ok_or(META)?
    } else {
        address(p.issuer.ok_or(META)?, false)?
    };
    if resource != *endpoint
        && !(p.id == "chroma.replicate" && resource.as_str() == "https://mcp.replicate.com/")
    {
        return Err(META);
    }
    if !doc["authorization_servers"]
        .as_array()
        .is_some_and(|list| list.iter().any(|e| url(e).as_ref() == Ok(&expected)))
    {
        return Err(META);
    }
    Ok((doc["resource"].as_str().ok_or(META)?.to_owned(), expected))
}

struct Metadata {
    resource: String,
    issuer: Url,
    authorize: Url,
    token: Url,
    registration: Option<Url>,
    cimd: bool,
    require_issuer: bool,
    refresh_supported: bool,
    offline_scope: bool,
    scopes: BTreeSet<String>,
}
fn validate(p: &Profile, resource: String, issuer: Url, doc: &Value) -> Result<Metadata> {
    let authorize = url(&doc["authorization_endpoint"])?;
    let token = url(&doc["token_endpoint"])?;
    let eleven = p.id == "audio.elevenlabs"
        && authorize.as_str() == "https://elevenlabs.io/app/oauth/authorize";
    if url(&doc["issuer"])? != issuer
        || token.origin() != issuer.origin()
        || (p.id != "custom.http" && !eleven && authorize.origin() != issuer.origin())
        || !listed(&doc["code_challenge_methods_supported"], "S256")
        || doc
            .get("response_types_supported")
            .is_some_and(|r| !listed(r, "code"))
    {
        return Err(META);
    }
    let registration = if doc.get("registration_endpoint").is_some()
        && doc
            .get("token_endpoint_auth_methods_supported")
            .is_none_or(|m| listed(m, "none"))
    {
        let reg = url(&doc["registration_endpoint"])?;
        if reg.origin() != issuer.origin() {
            return Err(META);
        }
        Some(reg)
    } else {
        None
    };
    let scopes = p
        .scope
        .split_ascii_whitespace()
        .map(str::to_owned)
        .collect();
    Ok(Metadata {
        resource,
        issuer,
        authorize,
        token,
        registration,
        scopes,
        cimd: doc["client_id_metadata_document_supported"] == true,
        refresh_supported: listed(&doc["grant_types_supported"], "refresh_token"),
        offline_scope: listed(&doc["scopes_supported"], "offline_access"),
        require_issuer: doc["authorization_response_iss_parameter_supported"] == true,
    })
}
// Pasting a built-in address must preserve its reviewed issuer, scope and any
// provider-specific grant rules. Keep the account's custom label and URL.
fn profile_for(p: &Profile, endpoint: &Url) -> Result<Profile> {
    if p.id == "custom.http" {
        for card in catalog::cards("manager")
            .iter()
            .filter(|v| v["offline"] != true)
        {
            let known = Profile::reviewed(field(card, "id")?)?;
            if address(known.address, false).as_ref() == Ok(endpoint) {
                return known.issuer.is_some().then_some(known).ok_or(META);
            }
        }
    }
    Ok(p.clone())
}

// RFC 9728 permits a nonstandard metadata location in the Bearer challenge.
// Only follow same-origin HTTPS hints. Never send a credential during discovery.
fn challenge_url(endpoint: &Url, challenge: &str) -> Option<Url> {
    let mut bearer = false;
    let mut quoted = false;
    let mut escaped = false;
    for param in challenge.split(|c| {
        if escaped {
            escaped = false
        } else if c == '\\' && quoted {
            escaped = true
        } else if c == '"' {
            quoted = !quoted
        }
        c == ',' && !quoted
    }) {
        let mut param = param.trim();
        if let Some((scheme, rest)) = param
            .split_once(char::is_whitespace)
            .filter(|(scheme, rest)| !scheme.contains('=') && !rest.trim_start().starts_with('='))
        {
            bearer = scheme.eq_ignore_ascii_case("bearer");
            param = rest.trim_start();
        }
        let Some((k, v)) = param.split_once('=') else {
            continue;
        };
        if bearer && k.trim().eq_ignore_ascii_case("resource_metadata") {
            let raw = v.trim().strip_prefix('"')?.strip_suffix('"')?;
            if raw.len() > 2048
                || raw.contains(['#', '\\', '"'])
                || raw.chars().any(char::is_control)
            {
                return None;
            }
            let (base, query) = raw
                .split_once('?')
                .map_or((raw, None), |(a, b)| (a, Some(b)));
            let mut u = address(base, false).ok()?;
            u.set_query(query);
            return (u.origin() == endpoint.origin()).then_some(u);
        }
    }
    None
}
async fn challenged_metadata(endpoint: &Url, policy: &Policy) -> Result<Value> {
    policy.check()?;
    let http = client(endpoint, false).await?;
    let init = json!({"jsonrpc":"2.0","method":"initialize","id":1,"params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"NeuralHub","version":env!("CARGO_PKG_VERSION")}}});
    for request in [
        http.get(endpoint.clone()),
        http.post(endpoint.clone()).json(&init),
    ] {
        policy.check()?;
        let response = request
            .header("Accept", "application/json, text/event-stream")
            .send()
            .await
            .map_err(network_error)?;
        if let Some(hint) = response
            .headers()
            .get_all("www-authenticate")
            .iter()
            .find_map(|h| challenge_url(endpoint, h.to_str().ok()?))
            .filter(|_| response.status() == 401)
        {
            policy.check()?;
            // Same-origin, using the very same public DNS pin. A metadata
            // query is never forwarded to the server, browser or token endpoint.
            return json_response(
                http.get(hint)
                    .header("Accept", "application/json")
                    .send()
                    .await
                    .map_err(network_error)?,
            )
            .await;
        }
        if response.status().as_u16() == 429 {
            return Err(Error("RATE_LIMITED"));
        }
    }
    Err(META)
}

async fn discover(p: &Profile, endpoint: &Url, policy: &Policy) -> Result<Metadata> {
    let path = endpoint.path().trim_end_matches('/');
    let mut paths = vec![
        format!("/.well-known/oauth-protected-resource{path}"),
        "/.well-known/oauth-protected-resource".to_owned(),
    ];
    paths.dedup();
    // Prefer the server's advertised location. A website-wide document may
    // describe a different resource from the MCP mounted below it.
    let doc = if p.id == "custom.http" {
        match challenged_metadata(endpoint, policy).await {
            Ok(doc) => doc,
            Err(e)
                if matches!(
                    e.0,
                    "OAUTH_METADATA"
                        | "AUTH_REQUIRED"
                        | "ENDPOINT_MISSING"
                        | "UNREACHABLE"
                        | "NOT_MCP"
                ) =>
            {
                metadata(policy, endpoint, &paths).await?
            }
            Err(e) => return Err(e),
        }
    } else {
        metadata(policy, endpoint, &paths).await?
    };
    let (resource, issuer) = resource_and_issuer(p, endpoint, &doc)?;
    let suffix = issuer.path().trim_end_matches('/');
    let mut paths = vec![
        format!("/.well-known/oauth-authorization-server{suffix}"),
        format!("/.well-known/openid-configuration{suffix}"),
        format!("{suffix}/.well-known/openid-configuration"),
    ];
    paths.dedup();
    let server = metadata(policy, &issuer, &paths).await?;
    let mut meta = validate(p, resource, issuer, &server)?;
    if p.id == "custom.http" {
        // Never request the entire advertised set (it can include admin/write).
        // Prefer a single advertised directory/read scope to the provider default.
        for scope in ["tools:list", "mcp:tools:list", "mcp:read", "read"] {
            if listed(&doc["scopes_supported"], scope) {
                meta.scopes.insert(scope.into());
                break;
            }
        }
        // Our hosted client belongs to reviewed resource/issuer pairs only.
        meta.cimd = false;
    }
    Ok(meta)
}
fn public_client(s: &str, cimd: bool) -> Result<String> {
    if s.is_empty() || s.len() > 1024 || !s.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(CLIENT);
    }
    if s.contains("://") {
        let uri = address(s, false).map_err(|_| CLIENT)?;
        if !cimd || uri.path() == "/" {
            return Err(CLIENT);
        }
    }
    Ok(s.into())
}
fn registration_document(redirect: &Url, refresh: bool) -> Value {
    json!({"client_name":"Neural Hub","redirect_uris":[redirect.as_str()],"grant_types":if refresh { vec!["authorization_code","refresh_token"] } else {vec!["authorization_code"]},
        "response_types":["code"],"token_endpoint_auth_method":"none","application_type":"native"})
}
async fn automatic(
    policy: &Policy,
    endpoint: &Url,
    redirect: &Url,
    refresh: bool,
) -> Result<String> {
    policy.check()?;
    let req = client(endpoint, false)
        .await?
        .post(endpoint.clone())
        .json(&registration_document(redirect, refresh));
    policy.check()?;
    let res = req.send().await.map_err(network_error)?;
    if matches!(res.status().as_u16(), 400 | 401 | 403 | 404 | 405 | 422) {
        return Err(CLIENT);
    }
    let doc = json_response(res).await?;
    if doc.get("client_secret").is_some()
        || doc
            .get("token_endpoint_auth_method")
            .is_some_and(|s| s != "none")
        || doc
            .get("redirect_uris")
            .is_some_and(|a| !listed(a, redirect.as_str()))
    {
        return Err(CLIENT);
    }
    public_client(doc["client_id"].as_str().ok_or(CLIENT)?, false)
}

async fn registration(
    meta: &Metadata,
    redirect: &mut Url,
    policy: &Policy,
    progress: &mut Progress,
    manual: bool,
) -> Result<String> {
    if !manual {
        // Never send a user who chose browser sign-in to a developer form.
        if meta.cimd {
            if let Some(path) = hosted_path(&meta.issuer) {
                redirect.set_path(path);
                return Ok(HOSTED_CLIENT_ID.to_owned());
            }
        }
        return automatic(
            policy,
            meta.registration.as_ref().ok_or(CLIENT)?,
            redirect,
            meta.refresh_supported,
        )
        .await;
    }
    // Advanced users can explicitly choose a pre-registered public client.
    progress.stage(Phase::Register {
        document: registration_document(redirect, meta.refresh_supported),
        cimd: meta.cimd,
    });
    let value = timeout(Duration::from_secs(580), progress.client.recv())
        .await
        .map_err(|_| EXPIRED)?
        .ok_or(DENIED)?;
    public_client(&value, meta.cimd)
}

fn parse_request(bytes: &[u8]) -> Result<(&str, &str)> {
    let head = std::str::from_utf8(bytes).map_err(|_| DENIED)?;
    let mut lines = head.split("\r\n");
    let target = lines
        .next()
        .and_then(|s| s.strip_prefix("GET "))
        .and_then(|s| s.strip_suffix(" HTTP/1.1"))
        .ok_or(DENIED)?;
    if !target.starts_with("/callback/") || target.contains(['#', ' ', '\\']) || !target.is_ascii()
    {
        return Err(DENIED);
    }
    let mut host = None;
    for line in lines.take_while(|l| !l.is_empty()) {
        let (key, value) = line.split_once(':').ok_or(DENIED)?;
        if key.eq_ignore_ascii_case("Host") && host.replace(value.trim()).is_some() {
            return Err(DENIED);
        }
    }
    Ok((host.ok_or(DENIED)?, target))
}
async fn read_request(s: &mut TcpStream) -> Result<Zeroizing<Vec<u8>>> {
    let mut v = Zeroizing::new(Vec::new());
    let mut buf = Zeroizing::new([0; 1024]);
    while v.len() < 16384 {
        let n = s.read(&mut buf[..]).await.map_err(|_| DENIED)?;
        if n == 0 {
            return Err(DENIED);
        }
        v.extend_from_slice(&buf[..n]);
        if v.windows(4).any(|s| s == b"\r\n\r\n") {
            return Ok(v);
        }
    }
    Err(DENIED)
}
async fn callback(listener: TcpListener, attempt: Attempt, redirect: &Url) -> Result<Exchange> {
    for _ in 0..12 {
        let (mut stream, addr) = listener.accept().await.map_err(|_| DENIED)?;
        if !addr.ip().is_loopback() {
            continue;
        }
        let Ok(Ok(data)) = timeout(Duration::from_secs(2), read_request(&mut stream)).await else {
            continue;
        };
        let Ok((host, target)) = parse_request(&data) else {
            continue;
        };
        if host != redirect.authority()
            || target.split('?').next() != Some(redirect.path())
            || !attempt.matches_state(target)
        {
            continue;
        }
        let result = attempt.accept(host, target);
        let text = if result.is_ok() {
            "Sign-in received. Go back to Neural Hub to check your connection. You can close this tab."
        } else {
            "Sign-in was not completed. Return to Neural Hub to try again."
        };
        let reply=format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Security-Policy: default-src 'none'\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{text}",text.len());
        let _ = timeout(Duration::from_secs(1), stream.write_all(reply.as_bytes())).await;
        return result.map_err(|_| DENIED);
    }
    Err(DENIED)
}

fn validate_scopes(profile: &Profile, exchange: &Exchange, response: &Value) -> Result<()> {
    let mismatch = Error("OAUTH_SCOPE_MISMATCH");
    // RFC 6749 allows omission when the grant matches the request.
    let Some(grant) = response.get("scope") else {
        return Ok(());
    };
    let grant = grant.as_str().ok_or(mismatch)?;
    if exchange.check_scopes(grant).is_ok() {
        return Ok(());
    }
    // Scenario registers native public clients with these identity defaults
    // even when no scope was specified. Do not accept arbitrary extra grants.
    if profile.id == "chroma.scenario"
        && exchange.scopes.is_empty()
        && grant
            .split_ascii_whitespace()
            .all(|s| matches!(s, "email" | "profile" | "offline_access"))
    {
        return Ok(());
    }
    // These providers add fixed scopes to their native browser grants. Suno
    // requires API access even to list tools. Its profile-only grant gets a
    // 401. Keep every requested scope mandatory and reject unrelated extras.
    let defaults: &[&str] = match profile.id {
        "chroma.magnific" => &["email", "profile", "offline_access"],
        "audio.suno" => &["visuals", "offline_access"],
        "chroma.higgsfield" => &["offline_access"],
        _ => return Err(mismatch),
    };
    let access = grant
        .split_ascii_whitespace()
        .filter(|s| exchange.scopes.contains(*s) || !defaults.contains(s))
        .collect::<Vec<_>>()
        .join(" ");
    exchange.check_scopes(&access).map_err(|_| mismatch)
}

// This is stored only inside an authenticated encrypted account record.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct RefreshGrant {
    issuer: String,
    resource: String,
    token_url: String,
    client_id: String,
    scopes: BTreeSet<String>,
    secret: String,
}
impl Drop for RefreshGrant {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.secret.zeroize()
    }
}
impl RefreshGrant {
    fn exchange(&self, profile: &Profile, endpoint: &Url) -> Result<Exchange> {
        let issuer = address(&self.issuer, false)?;
        let token = address(&self.token_url, false)?;
        // Never rediscover a destination for a stored credential.
        resource_and_issuer(
            profile,
            endpoint,
            &json!({"resource":self.resource,"authorization_servers":[self.issuer]}),
        )?;
        if token.origin() != issuer.origin() || !Credential::valid_part(&self.secret) {
            return Err(META);
        }
        let body = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("grant_type", "refresh_token")
            .append_pair("client_id", &self.client_id)
            .append_pair("resource", &self.resource)
            .append_pair("refresh_token", &self.secret)
            .finish();
        Ok(Exchange {
            token,
            body: Zeroizing::new(body),
            scopes: self.scopes.clone(),
        })
    }
    pub(super) async fn renew(
        &mut self,
        p: &Profile,
        endpoint: &Url,
        policy: &Policy,
    ) -> Result<(Credential, i64)> {
        let selected = profile_for(p, endpoint)?;
        let exchange = self.exchange(&selected, endpoint)?;
        let (access, until, new_secret) = token(&selected, exchange, policy).await?;
        self.rotate(new_secret);
        Ok((access, until))
    }
    fn rotate(&mut self, new_secret: Option<Zeroizing<String>>) {
        if let Some(mut secret) = new_secret {
            std::mem::swap(&mut self.secret, &mut *secret)
        }
    }
}

type Tokens = (Credential, i64, Option<Zeroizing<String>>);
async fn token(profile: &Profile, exchange: Exchange, policy: &Policy) -> Result<Tokens> {
    policy.check()?;
    let req = client(&exchange.token, false)
        .await?
        .post(exchange.token.clone())
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(exchange.body.to_string());
    policy.check()?;
    let res = req.send().await.map_err(network_error)?;
    if res.status().as_u16() == 408 {
        return Err(Error("PROVIDER_TIMEOUT"));
    }
    if res.status().as_u16() == 429 {
        return Err(Error("RATE_LIMITED"));
    }
    if res.status().is_client_error() {
        return Err(LOGIN);
    }
    parse_tokens(profile, &exchange, json_response(res).await?)
}

#[cfg(test)]
fn parse_token(profile: &Profile, exchange: &Exchange, object: Value) -> Result<(Credential, i64)> {
    parse_tokens(profile, exchange, object).map(|(k, t, _)| (k, t))
}
fn parse_tokens(profile: &Profile, exchange: &Exchange, mut object: Value) -> Result<Tokens> {
    let fields = object.as_object_mut().ok_or(LOGIN)?;
    let refresh = match fields.remove("refresh_token") {
        Some(Value::String(secret)) => {
            Some(Zeroizing::new(secret)).filter(|s| Credential::valid_part(s))
        }
        _ => None,
    };
    let Some(Value::String(s)) = fields.remove("access_token") else {
        return Err(LOGIN);
    };
    let s = Zeroizing::new(s);
    if !object["token_type"]
        .as_str()
        .is_some_and(|s| s.eq_ignore_ascii_case("bearer"))
    {
        return Err(LOGIN);
    }
    validate_scopes(profile, exchange, &object)?;
    // Some issuers serialize the lifetime as a decimal string. An absent
    // lifetime uses our session limit. Never extend an invalid or zero one.
    let seconds = match object.get("expires_in") {
        None => Some(3600),
        Some(Value::String(s)) if s.bytes().all(|b| b.is_ascii_digit()) => s.parse::<u64>().ok(),
        Some(value) => value.as_u64(),
    }
    .filter(|&seconds| seconds > 0)
    .ok_or(LOGIN)?
    .min(86400) as i64;
    Ok((
        Credential::new("authorization", "Bearer ", &s)?,
        now() + seconds * 1000,
        refresh,
    ))
}

fn configure_renewal(meta: &mut Metadata, profile: &Profile, remember: bool) {
    meta.refresh_supported &= remember;
    // An omitted scope requests the provider's default. Asking only for
    // offline_access would replace that default and lose tool access.
    if profile.id == "custom.http"
        && meta.refresh_supported
        && meta.offline_scope
        && !meta.scopes.is_empty()
    {
        meta.scopes.insert("offline_access".into());
    }
}

pub(super) async fn sign_in(
    profile: &Profile,
    endpoint: &Url,
    manual: bool,
    remember: bool,
    progress: &mut Progress,
    policy: &Policy,
) -> Result<(Credential, i64, Option<RefreshGrant>)> {
    let selected = profile_for(profile, endpoint)?;
    let mut meta = discover(&selected, endpoint, policy).await?;
    configure_renewal(&mut meta, &selected, remember);
    if profile.id == "custom.http" {
        policy.check()?;
        client(&meta.authorize, false).await?;
        progress.stage(Phase::Review {
            resource: meta.resource.clone(),
            issuer: meta.issuer.to_string(),
            login: meta.authorize.origin().ascii_serialization(),
            scopes: meta.scopes.iter().cloned().collect::<Vec<_>>().join(" "),
        });
        if timeout(Duration::from_secs(300), progress.client.recv())
            .await
            .map_err(|_| EXPIRED)?
            .as_deref()
            != Some("approved")
        {
            return Err(DENIED);
        }
        policy.check()?;
    }
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| Error("CALLBACK_UNAVAILABLE"))?;
    let mut redirect = Attempt::callback(listener.local_addr()?.port())?;
    let client_id = registration(&meta, &mut redirect, policy, progress, manual).await?;
    policy.check()?;
    let mut binding = RefreshGrant {
        issuer: meta.issuer.to_string(),
        resource: meta.resource.clone(),
        token_url: meta.token.to_string(),
        client_id: client_id.clone(),
        scopes: meta.scopes.clone(),
        secret: String::new(),
    };
    let reg = Registration {
        issuer: meta.issuer,
        resource: address(&meta.resource, false)?,
        authorize: meta.authorize,
        token: meta.token,
        client_id,
        scopes: meta.scopes,
        require_issuer: meta.require_issuer,
    };
    let approved = (profile.id == "custom.http").then(|| reg.authorize.origin());
    let (attempt, auth_url) = Attempt::with_review(reg, redirect.clone(), meta.resource, approved)?;
    progress.stage(Phase::Browser(Some(auth_url)));
    let exchange = timeout(
        Duration::from_secs(180),
        callback(listener, attempt, &redirect),
    )
    .await
    .map_err(|_| EXPIRED)??;
    progress.stage(Phase::Checking);
    let (key, until, refresh) = token(&selected, exchange, policy).await?;
    let renewal = refresh.filter(|_| remember).map(|mut s| {
        binding.secret = std::mem::take(&mut *s);
        binding
    });
    Ok((key, until, renewal))
}
#[cfg(test)]
pub(super) mod sign_in_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_requires_known_issuer_resource_and_pkce() {
        let p = Profile::reviewed("chroma.fal").unwrap();
        let endpoint = address(p.address, false).unwrap();
        let mut doc = json!({"resource":p.address,"authorization_servers":[p.issuer]});
        let (resource, issuer) = resource_and_issuer(&p, &endpoint, &doc).unwrap();
        doc["resource"] = json!("https://example.org/mcp");
        assert!(resource_and_issuer(&p, &endpoint, &doc).is_err());
        doc["resource"] = json!(p.address);
        doc["authorization_servers"] = json!(["https://example.org"]);
        assert!(resource_and_issuer(&p, &endpoint, &doc).is_err());
        let good = json!({"issuer":issuer.as_str(),"authorization_endpoint":issuer.join("authorize").unwrap().as_str(),"token_endpoint":issuer.join("token").unwrap().as_str(),"code_challenge_methods_supported":["S256"]});
        assert!(validate(&p, resource.clone(), issuer.clone(), &good).is_ok());
        for key in [
            "issuer",
            "authorization_endpoint",
            "registration_endpoint",
            "token_endpoint",
            "code_challenge_methods_supported",
        ] {
            let mut bad = good.clone();
            bad[key] = json!("https://example.org");
            assert!(validate(&p, resource.clone(), issuer.clone(), &bad).is_err());
        }
        assert!(parse_request(b"GET /callback/test?state=f HTTP/1.1\r\nHost: 127.0.0.1:1200\r\nHost: evil.example\r\n\r\n").is_err());
    }

    #[test]
    fn renewal_stays_on_the_approved_service_and_preserves_the_scope() {
        let custom = Profile::reviewed("custom.http").unwrap();
        let endpoint = address("https://www.dreamina.com/mcp", false).unwrap();
        let profile = profile_for(&custom, &endpoint).unwrap();
        let mut grant = RefreshGrant {
            resource: endpoint.to_string(),
            issuer: "https://dreamina.capcut.com".into(),
            token_url: "https://dreamina.capcut.com/oauth/token".into(),
            client_id: "native".into(),
            scopes: BTreeSet::from(["canvas:mcp:read".to_owned()]),
            secret: "fixture-old".into(),
        };
        let exchange = grant.exchange(&profile, &endpoint).unwrap();
        assert!(exchange.body.contains("grant_type=refresh_token"));
        assert!(!exchange.body.contains("code_verifier"));
        let mut response = json!({"token_type":"Bearer","access_token":"new-access","scope":"canvas:mcp:read","refresh_token":"fixture-next"});
        let (_, _, rotated) = parse_tokens(&profile, &exchange, response.clone()).unwrap();
        grant.rotate(rotated);
        grant.rotate(None);
        assert!(grant
            .exchange(&profile, &endpoint)
            .unwrap()
            .body
            .contains("refresh_token=fixture-next"));
        response["scope"] = json!("canvas:mcp:read canvas:mcp:write");
        assert!(parse_tokens(&profile, &exchange, response).is_err());
        assert!(grant
            .exchange(
                &profile,
                &address("https://other.example/mcp", false).unwrap()
            )
            .is_err());
        grant.token_url = "https://other.example/token".into();
        assert!(grant.exchange(&profile, &endpoint).is_err());
        let doc = registration_document(&Attempt::callback(45678).unwrap(), true);
        assert!(listed(&doc["grant_types"], "refresh_token"));
    }

    #[test]
    fn pasted_servers_bind_the_resource_and_preserve_reviewed_profiles() {
        let p = Profile::reviewed("custom.http").unwrap();
        let ep = address("https://other.example/mcp", false).unwrap();
        let challenge = r#"Basic realm="a,b", Bearer realm="auth", resource_metadata="https://other.example/protected?tenant=1""#;
        assert_eq!(
            challenge_url(&ep, challenge).unwrap().query(),
            Some("tenant=1")
        );
        let dreamina = address("https://www.dreamina.com/mcp", false).unwrap();
        let known = profile_for(&p, &dreamina).unwrap();
        assert_eq!(known.id, "dreamina.remote");
        assert_eq!(known.scope, "canvas:mcp:read canvas:mcp:write");
        let endpoint = address("https://other.example/mcp", false).unwrap();
        let mut doc =
            json!({"resource":endpoint.as_str(),"authorization_servers":["https://login.example"]});
        assert!(resource_and_issuer(&p, &endpoint, &doc).is_ok());
        assert!(resource_and_issuer(&p, &dreamina, &doc).is_err());
        doc["resource"] = json!(dreamina.as_str());
        assert!(resource_and_issuer(&known, &dreamina, &doc).is_err());
        assert!(challenge_url(
            &endpoint,
            r#"Bearer resource_metadata="https://other.example/authinfo""#
        )
        .is_some());
        assert!(challenge_url(
            &endpoint,
            r#"Bearer resource_metadata="https://evil.example/authinfo""#
        )
        .is_none());
    }

    #[tokio::test]
    #[ignore = "Read only public Dreamina metadata. No registration or account."]
    async fn dreamina_metadata() {
        let (_d, db) = crate::mcp::tests::database(true);
        let p = Profile::reviewed("dreamina.remote").unwrap();
        let ep = address(p.address, false).unwrap();
        let policy = Policy(db);
        let meta = discover(&p, &ep, &policy).await.unwrap();
        // Exercise the unlisted route on the same public server without
        // using a catalog shortcut or starting dynamic registration.
        let custom = Profile::reviewed("custom.http").unwrap();
        let discovered = discover(&custom, &ep, &policy).await.unwrap();
        assert_eq!(discovered.resource, meta.resource);
        assert_eq!(discovered.issuer, meta.issuer);
        assert_eq!(discovered.registration, meta.registration);
        assert!(meta.registration.is_some());
        assert_eq!(
            meta.scopes,
            BTreeSet::from(["canvas:mcp:read".to_owned(), "canvas:mcp:write".to_owned()])
        );
    }

    #[tokio::test]
    async fn browser_callback_is_single_use_and_never_echoes_code() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let redirect = Attempt::callback(listener.local_addr().unwrap().port()).unwrap();
        let issuer = address("https://provider.example", false).unwrap();
        let reg = Registration {
            resource: issuer.join("mcp").unwrap(),
            authorize: issuer.join("authorize").unwrap(),
            token: issuer.join("token").unwrap(),
            issuer: issuer.clone(),
            client_id: "test".into(),
            scopes: BTreeSet::new(),
            require_issuer: true,
        };
        let (attempt, url) = Attempt::with_callback(reg, redirect.clone()).unwrap();
        let state = url
            .query_pairs()
            .find(|(k, _)| k == "state")
            .unwrap()
            .1
            .into_owned();
        let browser = async {
            let mut socket = TcpStream::connect(redirect.authority()).await.unwrap();
            socket
                .write_all(
                    format!(
                        "GET {}?code=unrelated&state=other HTTP/1.1\r\nHost: {}\r\n\r\n",
                        redirect.path(),
                        redirect.authority()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            drop(socket);
            let mut socket = TcpStream::connect(redirect.authority()).await.unwrap();
            socket.write_all(format!("GET {}?code=fixture-code&state={state}&iss=https%3A%2F%2Fprovider.example HTTP/1.1\r\nHost: {}\r\n\r\n",redirect.path(),redirect.authority()).as_bytes()).await.unwrap();
            let mut bytes = String::new();
            socket.read_to_string(&mut bytes).await.unwrap();
            assert!(!bytes.contains("fixture-code"));
            assert!(!bytes.contains(&state));
        };
        let (result, _) = tokio::join!(callback(listener, attempt, &redirect), browser);
        let exchange = result.unwrap();
        assert!(exchange.body.contains("code=fixture-code"));
        assert!(exchange.body.contains("code_verifier="));
        assert!(TcpStream::connect(redirect.authority()).await.is_err());
    }

    #[tokio::test]
    #[ignore = "Optional public read-only checks. No tokens, browser, registration or tool invocation."]
    async fn public_provider_checks() {
        let d = tempfile::tempdir().unwrap();
        let mut hub = Hub::open(d.path()).unwrap();
        hub.request("manager", "m", "settings.set", &json!({"offline":false}))
            .unwrap();
        let db = Arc::new(Mutex::new(hub));
        let mut checks = tokio::task::JoinSet::new();
        for entry in profiles::definitions().unwrap().as_array().unwrap() {
            let profile = Profile::reviewed(entry["id"].as_str().unwrap()).unwrap();
            if !profile.address.starts_with("https:") {
                continue;
            }
            let db = db.clone();
            checks.spawn(async move {
                let url = address(profile.address, false).unwrap();
                let policy = Policy(db.clone());
                if profile.issuer.is_some() {
                    let meta = discover(&profile, &url, &policy)
                        .await
                        .unwrap_or_else(|e| panic!("{} discovery failed: {e:?}", profile.id));
                    let hosted = meta.cimd && hosted_path(&meta.issuer).is_some();
                    assert!(
                        hosted || meta.registration.is_some(),
                        "{} has no automatic browser sign-in path",
                        profile.id
                    );
                    let path = if hosted { "hosted" } else { "registration" };
                    eprintln!("{} metadata OK ({path}), login untested", profile.id);
                }
                let mut t =
                    Transport::Web(Box::new(Http::new(url, false, None, policy).await.unwrap()));
                let result = t
                    .directory(profile.id)
                    .await
                    .map(|d| (d.revision, d.names.len()));
                match result {
                    Ok((_, n)) if n > 0 => eprintln!("{} public tools: {n}", profile.id),
                    Err(Error("AUTH_REQUIRED")) if !profile.modes.contains(&"none") => {
                        eprintln!("{} sign-in required, tool list untested", profile.id)
                    }
                    other => panic!("{} unexpected discovery result: {other:?}", profile.id),
                }
            });
            if checks.len() >= 4 {
                checks.join_next().await.unwrap().unwrap();
            }
        }
        while let Some(r) = checks.join_next().await {
            r.unwrap();
        }
    }
}
