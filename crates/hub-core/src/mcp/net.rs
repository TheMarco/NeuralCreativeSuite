use super::*;
use reqwest::{
    header::{HeaderName, HeaderValue},
    Client, Response,
};
use std::net::IpAddr;
use url::{Host, Url};
use zeroize::Zeroizing;

pub(super) const LIMIT: usize = 4 << 20;
pub(super) const INVALID: Error = Error("NOT_MCP");
pub(super) const DENIED: Error = Error("UNSAFE_ADDRESS");
pub(super) const UNREACHABLE: Error = Error("UNREACHABLE");
pub(super) const TOO_LARGE: Error = Error("QUOTA_EXCEEDED");

pub(super) fn address(text: &str, local: bool) -> Result<Url> {
    if text.len() > 2048
        || text.contains(['\\', '?', '#', '@'])
        || text.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(DENIED);
    }
    let url = Url::parse(text).map_err(|_| DENIED)?;
    let host = url.host().ok_or(DENIED)?;
    let original = text
        .split_once("://")
        .ok_or(DENIED)?
        .1
        .split('/')
        .next()
        .unwrap_or("");
    // URL normalizes an explicit default port away. Keep the exact host
    // comparison so alternate spellings of IP addresses remain invalid.
    let original = match url.scheme() {
        "https" => original.strip_suffix(":443").unwrap_or(original),
        "http" => original.strip_suffix(":80").unwrap_or(original),
        _ => original,
    };
    if !original.eq_ignore_ascii_case(url.authority())
        || url.port() == Some(0)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(DENIED);
    }
    match host {
        Host::Domain("localhost") => {
            if !local {
                return Err(DENIED);
            }
        }
        Host::Domain(n) => {
            if local
                || !n.contains('.')
                || n.ends_with('.')
                || n.ends_with(".local")
                || n.ends_with(".localhost")
            {
                return Err(DENIED);
            }
        }
        Host::Ipv4(ip) => {
            if !(if local {
                ip.octets() == [127, 0, 0, 1]
            } else {
                crate::google::public(ip.into())
            }) {
                return Err(DENIED);
            }
        }
        Host::Ipv6(ip) => {
            if !(if local {
                ip.is_loopback()
            } else {
                crate::google::public(ip.into())
            }) {
                return Err(DENIED);
            }
        }
    }
    if url.scheme() != "https" && !(local && url.scheme() == "http") {
        return Err(DENIED);
    }
    Ok(url)
}

pub(super) async fn client(url: &Url, local: bool) -> Result<Client> {
    address(url.as_str(), local)?;
    let host = url.host_str().ok_or(DENIED)?;
    let port = url.port_or_known_default().ok_or(DENIED)?;
    let addresses = match url.host().ok_or(DENIED)? {
        Host::Ipv4(ip) => vec![(IpAddr::V4(ip), port).into()],
        Host::Ipv6(ip) => vec![(IpAddr::V6(ip), port).into()],
        Host::Domain("localhost") if local => vec![
            ([127, 0, 0, 1], port).into(),
            (std::net::Ipv6Addr::LOCALHOST, port).into(),
        ],
        Host::Domain(domain) => timeout(
            Duration::from_secs(5),
            tokio::net::lookup_host((domain, port)),
        )
        .await
        .map_err(|_| UNREACHABLE)?
        .map_err(|_| UNREACHABLE)?
        .collect::<Vec<_>>(),
    };
    if addresses.is_empty() {
        return Err(UNREACHABLE);
    }
    if !addresses.iter().all(|a| {
        if local {
            a.ip().is_loopback()
        } else {
            crate::google::public(a.ip())
        }
    }) {
        return Err(DENIED);
    }
    Client::builder()
        .no_proxy()
        .https_only(!local)
        .user_agent(concat!("NeuralHub/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .resolve_to_addrs(host, &addresses)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| UNREACHABLE)
}
pub(super) fn network_error(e: reqwest::Error) -> Error {
    if e.is_timeout() {
        Error("PROVIDER_TIMEOUT")
    } else {
        UNREACHABLE
    }
}
pub(super) fn status(code: u16) -> Result<()> {
    match code {
        200..=299 => Ok(()),
        300..=399 => Err(Error("REDIRECT_BLOCKED")),
        401 => Err(Error("AUTH_REQUIRED")),
        403 => Err(Error("SCOPE_REQUIRED")),
        404 | 405 | 410 => Err(Error("ENDPOINT_MISSING")),
        429 => Err(Error("RATE_LIMITED")),
        500..=599 => Err(Error("SERVICE_DOWN")),
        _ => Err(INVALID),
    }
}
pub(super) fn mime(res: &Response) -> &str {
    res.headers()
        .get("content-type")
        .and_then(|x| x.to_str().ok())
        .and_then(|s| s.split(';').next())
        .unwrap_or("")
        .trim()
}
pub(super) async fn bounded(mut res: Response, max: usize) -> Result<Zeroizing<Vec<u8>>> {
    if res.content_length().is_some_and(|s| s > max as u64) {
        return Err(TOO_LARGE);
    }
    let mut out = Zeroizing::new(Vec::new());
    while let Some(c) = res.chunk().await.map_err(network_error)? {
        if out.len() + c.len() > max {
            return Err(TOO_LARGE);
        }
        out.extend_from_slice(&c);
    }
    Ok(out)
}

#[derive(Clone)]
pub(super) struct Credential {
    header: &'static str,
    // One cell per sign-in, shared by its in-flight requests. A new sign-in
    // always gets its own cell, even on the same provider and endpoint.
    value: Arc<Mutex<Zeroizing<String>>>,
}
impl Credential {
    pub(super) fn stored(&self) -> String {
        self.value.lock().unwrap().to_string()
    }
    pub(super) fn publish_rotation(&mut self, previous: Self) {
        if self.header == "authorization" && self.header == previous.header {
            let updated = self.value.lock().unwrap().clone();
            *previous.value.lock().unwrap() = updated;
            *self = previous;
        }
    }
    pub fn valid_part(secret: &str) -> bool {
        !secret.is_empty()
            && secret.len() <= 16384
            && secret.bytes().all(|b| b.is_ascii_graphic())
            && secret != "__KEYCHAIN__"
            && !secret.starts_with("__nc_")
    }
    pub fn new(header: &'static str, prefix: &str, secret: &str) -> Result<Self> {
        if !Self::valid_part(secret) {
            return Err(Error("INVALID_KEY"));
        }
        Ok(Self {
            header,
            value: Arc::new(Mutex::new(Zeroizing::new(format!("{prefix}{secret}")))),
        })
    }
    fn apply(&self, req: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder> {
        let mut v =
            HeaderValue::from_str(&self.value.lock().unwrap()).map_err(|_| Error("INVALID_KEY"))?;
        v.set_sensitive(true);
        Ok(req.header(HeaderName::from_static(self.header), v))
    }
}

pub(super) struct Http {
    pub url: Url,
    client: Client,
    policy: Policy,
    credential: Option<Credential>,
    session: Option<HeaderValue>,
    revision: String,
    legacy: Option<(Url, Events)>,
}

impl Http {
    pub async fn new(
        url: Url,
        local: bool,
        credential: Option<Credential>,
        policy: Policy,
    ) -> Result<Self> {
        policy.check()?;
        let client = client(&url, local).await?;
        Ok(Self {
            client,
            url,
            credential,
            policy,
            session: None,
            revision: "2025-11-25".into(),
            legacy: None,
        })
    }
    fn headers(&self, request: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder> {
        self.policy.check()?;
        match &self.credential {
            Some(c) => c.apply(request),
            None => Ok(request),
        }
    }
    pub async fn old_sse(&mut self) -> Result<()> {
        // Only the reviewed Replicate URL can opt in. No redirects, including on POST.
        if self.url.as_str() != "https://mcp.replicate.com/sse" {
            return Err(DENIED);
        }
        self.open_legacy_stream().await
    }
    async fn open_legacy_stream(&mut self) -> Result<()> {
        let res = self
            .headers(self.client.get(self.url.clone()))?
            .timeout(Duration::from_secs(220))
            .header("Accept", "text/event-stream")
            .send()
            .await
            .map_err(network_error)?;
        status(res.status().as_u16())?;
        let mut events = Events::new(res)?;
        let (event, data) = events.next().await?;
        if event != "endpoint" {
            return Err(INVALID);
        }
        let target = legacy_target(&self.url, &data)?;
        self.legacy = Some((target, events));
        Ok(())
    }
    pub async fn send(&mut self, body: &Value, version: &str) -> Result<Value> {
        let method = field(body, "method")?;
        let probe = method == "server/discover";
        let notice = body.get("id").is_none();
        if version != MODERN {
            self.revision = version.to_owned();
        }
        let dst = self.legacy.as_ref().map(|l| &l.0).unwrap_or(&self.url);
        let mut req = self
            .headers(self.client.post(dst.clone()))?
            .header("Accept", "application/json, text/event-stream");
        if self.legacy.is_none() {
            if version == MODERN {
                req = req.header("Mcp-Method", method);
                if method == "tools/call" {
                    req = req.header("Mcp-Name", field(&body["params"], "name")?);
                }
            }
            if method != "initialize" {
                req = req.header("Mcp-Protocol-Version", version);
            }
            if let Some(v) = &self.session {
                req = req.header("Mcp-Session-Id", v.clone())
            }
        }
        if method == "tools/call" {
            req = req.timeout(Duration::from_secs(150));
        }
        let res = req.json(body).send().await.map_err(network_error)?;
        let code = res.status().as_u16();
        let inspect = probe && matches!(code, 400 | 422);
        if !inspect {
            status(code)?
        }
        if let Some(s) = res.headers().get("mcp-session-id").filter(|_| !probe) {
            if s.is_empty()
                || s.len() > 256
                || !s.as_bytes().iter().all(u8::is_ascii_graphic)
                || res.headers().get_all("mcp-session-id").iter().count() != 1
            {
                return Err(INVALID);
            }
            if method == "initialize" {
                let mut s = s.clone();
                s.set_sensitive(true);
                self.session = Some(s);
            } else if self.session.as_ref() != Some(s) {
                return Err(INVALID);
            }
        }
        if notice {
            return Ok(Value::Null);
        }
        if let Some((_, events)) = &mut self.legacy {
            return events.response(body).await;
        }
        let json = mime(&res).eq_ignore_ascii_case("application/json");
        let v = if mime(&res).eq_ignore_ascii_case("text/event-stream") {
            Events::new(res)?.response(body).await?
        } else {
            let data = bounded(
                res,
                if probe {
                    256 << 10
                } else if method == "tools/call" {
                    32 << 20
                } else {
                    LIMIT
                },
            )
            .await?;
            let result = hub_client::wire::parse(&data);
            if inspect && (data.is_empty() || result.is_err() && !json) {
                return Err(Error("LEGACY_ONLY"));
            }
            if !json && !inspect {
                return Err(INVALID);
            }
            result.map_err(|_| INVALID)?
        };
        if inspect {
            return Err(probe_error(&v));
        }
        Ok(v)
    }
    pub async fn close(&mut self, version: &str) {
        if let Some(s) = self.session.take() {
            if let Ok(req) = self.headers(self.client.delete(self.url.clone())) {
                let _ = timeout(
                    Duration::from_secs(2),
                    req.header("mcp-session-id", s)
                        .header("mcp-protocol-version", version)
                        .send(),
                )
                .await;
            }
        }
    }
}
// The promise can be dropped while negotiating, timing out or cancelling.
// Terminate an allocated legacy session even on those paths. Never reconnect
// or send a close request after network access was withdrawn.
impl Drop for Http {
    fn drop(&mut self) {
        let Some(session) = self.session.take() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let Ok(req) = self.headers(self.client.delete(self.url.clone())) else {
            return;
        };
        let policy = self.policy.clone();
        let revision = self.revision.clone();
        runtime.spawn(async move {
            if policy.check().is_ok() {
                let _ = timeout(
                    Duration::from_secs(2),
                    req.header("mcp-session-id", session)
                        .header("mcp-protocol-version", revision)
                        .send(),
                )
                .await;
            }
        });
    }
}
pub(super) fn legacy_target(base: &Url, raw: &str) -> Result<Url> {
    if raw.len() > 2048
        || raw.contains(['\\', '#', '@'])
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(DENIED);
    }
    let u = base.join(raw).map_err(|_| DENIED)?;
    let pairs = u.query_pairs().collect::<Vec<_>>();
    if u.origin() != base.origin()
        || !matches!(
            u.path(),
            "/messages" | "/messages/" | "/sse/messages" | "/sse/messages/"
        )
        || !u.username().is_empty()
        || u.password().is_some()
        || pairs.len() != 1
        || !matches!(pairs[0].0.as_ref(), "sessionId" | "session_id")
        || pairs[0].1.is_empty()
        || pairs[0].1.len() > 256
        || !pairs[0]
            .1
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
    {
        return Err(DENIED);
    }
    Ok(u)
}

struct Events {
    response: Response,
    buffer: Vec<u8>,
    total: usize,
    offset: usize,
    limit: usize,
}
impl Events {
    fn new(response: Response) -> Result<Self> {
        if !mime(&response).eq_ignore_ascii_case("text/event-stream") {
            return Err(INVALID);
        }
        Ok(Self {
            response,
            buffer: Vec::new(),
            total: 0,
            offset: 0,
            limit: LIMIT,
        })
    }
    async fn next(&mut self) -> Result<(String, String)> {
        loop {
            if let Some((end, len)) =
                self.buffer[self.offset..]
                    .iter()
                    .enumerate()
                    .find_map(|(i, &b)| {
                        let j = i + self.offset;
                        if b == b'\n' && self.buffer.get(j + 1) == Some(&b'\n') {
                            Some((j, 2))
                        } else if b == b'\n' && self.buffer.get(j + 1..j + 3) == Some(b"\r\n") {
                            Some((j, 3))
                        } else {
                            None
                        }
                    })
            {
                let (kind, data) = event(&self.buffer[..end])?;
                self.buffer.drain(..end + len);
                self.offset = 0;
                if !data.is_empty() {
                    return Ok((kind, data));
                }
                continue;
            }
            self.offset = self.buffer.len().saturating_sub(2);
            let chunk = self
                .response
                .chunk()
                .await
                .map_err(network_error)?
                .ok_or(INVALID)?;
            self.total += chunk.len();
            if self.total > self.limit {
                return Err(TOO_LARGE);
            }
            self.buffer.extend(chunk);
        }
    }
    async fn response(&mut self, body: &Value) -> Result<Value> {
        if body["method"] == "tools/call" {
            self.limit = self.total + (32 << 20);
        }
        let cap = if body["method"] == "tools/call" {
            4096
        } else {
            64
        };
        for _ in 0..cap {
            let (kind, data) = self.next().await?;
            if !matches!(kind.as_str(), "" | "message") {
                return Err(INVALID);
            }
            let v = hub_client::wire::parse(data.as_bytes()).map_err(|_| INVALID)?;
            if notification(&v)? {
                continue;
            }
            if v["id"] != body["id"] {
                return Err(INVALID);
            }
            return Ok(v);
        }
        Err(TOO_LARGE)
    }
}
fn event(raw: &[u8]) -> Result<(String, String)> {
    let mut kind = "";
    let mut data = vec![];
    for line in std::str::from_utf8(raw).map_err(|_| INVALID)?.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(k) = line.strip_prefix("event:") {
            kind = k.trim()
        }
        if let Some(s) = line.strip_prefix("data:") {
            data.push(s.strip_prefix(' ').unwrap_or(s))
        }
        if data.len() > 4096 {
            return Err(TOO_LARGE);
        }
    }
    Ok((kind.into(), data.join("\n")))
}

#[cfg(test)]
mod tests;
