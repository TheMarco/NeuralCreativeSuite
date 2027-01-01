//! Keyless Google Design. No endpoint, credentials, headers, model or URI from callers.
use crate::{
    catalog::{self, Product},
    Error, Result,
};
use hub_client::wire::{id, parse};
use serde_json::{json, Value};
use std::{collections::HashSet, net::IpAddr, time::Duration};
use std::{
    sync::{LazyLock, Mutex},
    time::Instant,
};
static CIRCUIT: LazyLock<Mutex<crate::circuit::Circuit>> = LazyLock::new(Default::default);
const HOST: &str = "design.googleapis.com";
const ENDPOINT: &str = "https://design.googleapis.com/mcp";
const LEGACY: &str = "2025-11-25";
const MODERN: &str = "2026-07-28";
const DIRECTORY: usize = 4 << 20;
pub(crate) fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_broadcast()
                || v.is_documentation()
                || a == 0
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && b == 0)
                || (a == 198 && (18..=19).contains(&b)))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b == 0xdb8 || b <= 0x1ff))
        }
    }
}
async fn connect() -> Result<reqwest::Client> {
    let addresses = tokio::net::lookup_host((HOST, 443))
        .await
        .map_err(|_| Error("OFFLINE"))?
        .collect::<Vec<_>>();
    if addresses.is_empty() || !addresses.iter().all(|a| public(a.ip())) {
        return Err(Error("POLICY_DENIED"));
    }
    reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .resolve_to_addrs(HOST, &addresses)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| Error("OFFLINE"))
}
fn decode(b: &[u8], sse: bool, rid: &str) -> Result<Value> {
    let v = if sse {
        let text = std::str::from_utf8(b)
            .map_err(|_| Error("SCHEMA_CHANGED"))?
            .replace("\r\n", "\n");
        let mut result = None;
        for ev in text.split("\n\n") {
            let data = ev
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .collect::<Vec<_>>()
                .join("\n");
            if data.is_empty() {
                continue;
            }
            let v = parse(data.as_bytes()).map_err(|_| Error("SCHEMA_CHANGED"))?;
            if v.get("id").is_some() {
                if result.is_some() {
                    return Err(Error("SCHEMA_CHANGED"));
                }
                result = Some(v)
            }
        }
        result.ok_or(Error("SCHEMA_CHANGED"))?
    } else {
        parse(b).map_err(|_| Error("SCHEMA_CHANGED"))?
    };
    if v["id"] != rid || v["jsonrpc"] != "2.0" || v.get("method").is_some() {
        return Err(Error("SCHEMA_CHANGED"));
    }
    Ok(v)
}
async fn post(
    client: &reqwest::Client,
    modern: bool,
    method: &str,
    mut params: Value,
) -> Result<Value> {
    let rid = id();
    let version = if modern { MODERN } else { LEGACY };
    let mut req = client
        .post(ENDPOINT)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", version);
    if modern {
        params["_meta"] = json!({"io.modelcontextprotocol/protocolVersion":version,"io.modelcontextprotocol/clientInfo":{"name":"NeuralHub","version":env!("CARGO_PKG_VERSION")},"io.modelcontextprotocol/clientCapabilities":{}});
        req = req.header("Mcp-Method", method);
        if let Some(name) = params["name"].as_str() {
            req = req.header("Mcp-Name", name)
        }
    }
    let notice = method == "notifications/initialized";
    let mut msg = json!({"jsonrpc":"2.0","method":method,"params":params});
    if !notice {
        msg["id"] = json!(rid)
    }
    let mut res = req
        .json(&msg)
        .send()
        .await
        .map_err(|_| Error("PROVIDER_TIMEOUT"))?;
    let code = res.status().as_u16();
    match code {
        401 | 403 => return Err(Error("AUTH_REQUIRED")),
        429 => {
            let wait = res
                .headers()
                .get("retry-after")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.parse().ok())
                .unwrap_or(30);
            CIRCUIT.lock().unwrap().defer(Instant::now(), wait);
            return Err(Error("RATE_LIMITED"));
        }
        200..=299 => {}
        400 if modern && method == "server/discover" => {}
        _ => return Err(Error("OFFLINE")),
    }
    if notice {
        return Ok(Value::Null);
    }
    if res.headers().contains_key("mcp-session-id") {
        return Err(Error("SCHEMA_CHANGED"));
    }
    let mime = res
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("");
    let sse = mime == "text/event-stream";
    if !sse && mime != "application/json" {
        return Err(Error("SCHEMA_CHANGED"));
    }
    let max = if method == "tools/list" {
        DIRECTORY
    } else {
        65536
    };
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| Error("PROVIDER_TIMEOUT"))? {
        if bytes.len() + chunk.len() > max {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        bytes.extend(chunk);
    }
    let v = decode(&bytes, sse, &rid)?;
    if v.get("error").is_some() {
        if method == "server/discover" && v["error"]["code"] == -32601 {
            return Err(Error("LEGACY_ONLY"));
        }
        return Err(Error("PROVIDER_ERROR"));
    }
    if code == 400 || !v["result"].is_object() {
        return Err(Error("SCHEMA_CHANGED"));
    }
    Ok(v["result"].clone())
}
async fn discover(client: &reqwest::Client, name: &str) -> Result<bool> {
    let modern = match post(client, true, "server/discover", json!({})).await {
        Ok(r) if r["capabilities"]["tools"].is_object() => true,
        Err(Error("LEGACY_ONLY")) => {
            let info=post(client,false,"initialize",json!({"protocolVersion":LEGACY,"clientInfo":{"name":"NeuralHub","version":env!("CARGO_PKG_VERSION")},"capabilities":{}})).await?;
            if info["protocolVersion"] != LEGACY || !info["capabilities"]["tools"].is_object() {
                return Err(Error("VERSION_MISMATCH"));
            }
            post(client, false, "notifications/initialized", json!({})).await?;
            false
        }
        Err(e) => return Err(e),
        _ => return Err(Error("VERSION_MISMATCH")),
    };
    let reviewed: Value =
        serde_json::from_str(include_str!("../../../fixtures/google/discovery.json"))?;
    let mut params = json!({});
    let mut seen = HashSet::new();
    let mut names = HashSet::new();
    let mut total = 0;
    let mut found = false;
    for _ in 0..50 {
        let r = post(client, modern, "tools/list", params).await?;
        total += r.to_string().len();
        if total > DIRECTORY {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        for tool in r["tools"].as_array().ok_or(Error("SCHEMA_CHANGED"))? {
            let n = tool["name"].as_str().ok_or(Error("SCHEMA_CHANGED"))?;
            if names.len() >= 1000 || !names.insert(n.to_owned()) {
                return Err(Error("SCHEMA_CHANGED"));
            }
            if n == name {
                if ["inputSchema", "outputSchema"]
                    .iter()
                    .any(|k| tool[*k] != reviewed[name][*k])
                {
                    return Err(Error("SCHEMA_CHANGED"));
                }
                found = true;
            }
        }
        match r.get("nextCursor") {
            None => {
                return if found {
                    Ok(modern)
                } else {
                    Err(Error("TOOL_MISSING"))
                }
            }
            Some(Value::String(c)) if c.len() <= 256 && seen.insert(c.clone()) => {
                params = json!({"cursor":c})
            }
            _ => return Err(Error("SCHEMA_CHANGED")),
        }
    }
    Err(Error("QUOTA_EXCEEDED"))
}
pub fn project(op: &str, args: &Value) -> Result<(&'static str, Value)> {
    let a = catalog::lookup(op)?.normalize(args)?;
    let (name, input) = match op {
        "palette.generate.v1" => ("generate_color_scheme", json!({"primaryKey":a["seed"]})),
        "icon.find.v1" => ("search_icons", json!({"tags":[a["query"]]})),
        "font.find.v1" => (
            "search_fonts",
            json!({"platform":"PLATFORM_WEB","languages":[a["query"]]}),
        ),
        _ => return Err(Error("POLICY_DENIED")),
    };
    Ok((name, input))
}
pub fn normalize(name: &str, r: &Value) -> Result<Value> {
    let bad = Error("UNSUPPORTED_OUTPUT");
    if name == "generate_color_scheme" {
        let s = &r["colorScheme"];
        let roles = s["namedColors"].as_object().ok_or(bad)?;
        if !matches!(s["theme"].as_str(), Some("LIGHT" | "DARK"))
            || !roles.contains_key("primary")
            || roles.len() > 128
            || roles.iter().any(|(k, v)| {
                k.is_empty()
                    || k.len() > 64
                    || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || !v.as_str().is_some_and(catalog::color)
            })
        {
            return Err(bad);
        }
        Ok(json!({"kind":"paletteRoles.v1","theme":s["theme"],"roles":roles}))
    } else {
        let (key, kind) = match name {
            "search_fonts" => ("fontFamilies", "fontMatches.v1"),
            "search_icons" => ("icons", "iconMatches.v1"),
            _ => return Err(bad),
        };
        let names = r[key].as_array().ok_or(bad)?;
        if names.len() > 4096
            || names.iter().any(|n| {
                !n.as_str().is_some_and(|s| {
                    !s.is_empty()
                        && s.len() <= 128
                        && s.chars().all(|c| c.is_alphanumeric() || " _-.".contains(c))
                })
            })
        {
            return Err(bad);
        }
        Ok(
            json!({"kind":kind,"matches":names.iter().take(100).collect::<Vec<_>>(),"total":names.len(),"availability":"namesOnly","source":"Google Design"}),
        )
    }
}
pub async fn execute(op: &str, args: &Value, permit: impl Fn() -> bool) -> Result<Product> {
    let (name, input) = project(op, args)?;
    if !permit() {
        return Err(Error("GRANT_REQUIRED"));
    }
    let generation = CIRCUIT.lock().unwrap().enter(Instant::now())?;
    let outcome = tokio::time::timeout(Duration::from_secs(45), run(name, input, permit))
        .await
        .unwrap_or(Err(Error("PROVIDER_TIMEOUT")));
    CIRCUIT
        .lock()
        .unwrap()
        .finish(generation, Instant::now(), outcome.as_ref().err().copied());
    outcome
}
async fn run(name: &'static str, input: Value, permit: impl Fn() -> bool) -> Result<Product> {
    let c = connect().await?;
    let modern = discover(&c, name).await?;
    let call = rmcp::model::CallToolRequestParams::new(name)
        .with_arguments(input.as_object().unwrap().clone());
    if !permit() {
        return Err(Error("GRANT_REQUIRED"));
    }
    let r = post(&c, modern, "tools/call", serde_json::to_value(call)?).await?;
    if r["isError"] == true {
        return Err(Error("TOOL_ERROR"));
    }
    let output = normalize(name, &r["structuredContent"])?;
    Ok(Product {
        output,
        media: None,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        for a in [
            "127.0.0.1",
            "::1",
            "::ffff:10.0.0.1",
            "169.254.169.254",
            "fe80::1",
            "100.64.0.1",
            "2002:7f00:1::",
        ] {
            assert!(!public(a.parse().unwrap()))
        }
    }
    #[test]
    fn palette() {
        let r = normalize(
            "generate_color_scheme",
            &serde_json::from_str(include_str!(
                "../../../fixtures/google/generate_color_scheme.json"
            ))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(r["theme"], "LIGHT");
        assert!(r["roles"]["primary"].is_string());
        assert!(project(
            "palette.generate.v1",
            &json!({"seed":"#16697A","model":"x"})
        )
        .is_err());
    }
    #[test]
    fn framing() {
        assert!(decode(
            b"data: {\"jsonrpc\":\"2.0\",\"id\":\"a\",\"result\":{}}\n\n",
            true,
            "a"
        )
        .is_ok());
    }
    #[tokio::test]
    #[ignore = "explicit synthetic, keyless live check"]
    async fn live() {
        for (op, a) in [
            ("palette.generate.v1", json!({"seed":"#16697A"})),
            ("icon.find.v1", json!({"query":"home"})),
            ("font.find.v1", json!({"query":"en_Latn"})),
        ] {
            match execute(op, &a, || true).await {
                Ok(v) => println!("{op} {}", v.output["kind"]),
                Err(e) => panic!("{op} {e:?}"),
            }
        }
    }
}
