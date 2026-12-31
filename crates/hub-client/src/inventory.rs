//! Read only. No ordinary editor loader, secret lookup, networking or launcher.
use crate::wire;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
const LIMIT: usize = 8 << 20;
#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    Chroma,
    AudioMac,
}
pub fn inspect(src: Source, bytes: &[u8]) -> Value {
    if bytes.len() > LIMIT {
        return json!({"state":"oversize"});
    }
    if bytes.is_empty() {
        return json!({"state":"emptyFile"});
    }
    let Ok(doc) = wire::parse(bytes) else {
        return json!({"state":"corrupt"});
    };
    if src == Source::Chroma {
        if doc.get("schemaVersion").is_some_and(|v| v != 1) {
            return json!({"state":"unsupported"});
        }
        if !doc.is_object()
            || doc
                .as_object()
                .unwrap()
                .keys()
                .any(|k| !matches!(k.as_str(), "schemaVersion" | "servers"))
        {
            return json!({"state":"unsupported"});
        }
    }
    let Some(rows) = (if src == Source::Chroma {
        doc["servers"].as_array()
    } else {
        doc.as_array()
    }) else {
        return json!({"state":"corrupt"});
    };
    if rows.len() > 1000 {
        return json!({"state":"oversize"});
    }
    let key = |r: &Value| {
        r["id"]
            .as_str()
            .unwrap_or("")
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
    };
    let mut counts = HashMap::new();
    for r in rows {
        *counts.entry(key(r)).or_insert(0) += 1
    }
    let mut summary = BTreeMap::new();
    let mut items = vec![];
    for (i, r) in rows.iter().enumerate() {
        let action = if counts[&key(r)] > 1 {
            "collision"
        } else {
            disposition(src, r)
        };
        *summary.entry(action).or_insert(0) += 1;
        items.push(json!({"index":i,"action":action,"tools":r["cachedTools"].as_array().map_or(0,Vec::len)}));
    }
    json!({"state":"valid","count":rows.len(),"summary":summary,"items":items})
}
fn disposition(src: Source, r: &Value) -> &'static str {
    let Some(o) = r.as_object() else {
        return "blocked";
    };
    if !r["id"]
        .as_str()
        .is_some_and(|s| !s.trim().is_empty() && s.len() <= 128)
        || !r["name"].is_string()
    {
        return "blocked";
    }
    for k in o.keys() {
        let known = matches!(
            k.as_str(),
            "id" | "name"
                | "providerHint"
                | "transport"
                | "enabled"
                | "command"
                | "args"
                | "env"
                | "url"
                | "headers"
                | "oauth"
                | "timeoutSeconds"
                | "cachedTools"
                | "lastConnectedMs"
                | "lastServerInfo"
                | "lastError"
        ) || match src {
            Source::Chroma => k == "allowPrivateNetwork",
            Source::AudioMac => matches!(
                k.as_str(),
                "cachedContent" | "protocolVersion" | "supportsCompletions"
            ),
        };
        if !known {
            return "unknownFields";
        }
    }
    if o.get("enabled").is_some_and(|v| !v.is_boolean())
        || o.get("timeoutSeconds").is_some_and(|v| {
            !v.as_u64()
                .is_some_and(|t| ((if src == Source::Chroma { 10 } else { 15 })..=600).contains(&t))
        })
    {
        return "blocked";
    }
    if r["enabled"] == false {
        return "createDisabled";
    }
    if src == Source::AudioMac && r["command"] == "studio:mac-voices" {
        return "keepLocal";
    }
    if r["transport"] == "stdio" {
        return "reviewLocal";
    }
    if r.get("transport").is_some_and(|t| t != "http") {
        return "blocked";
    }
    if r["allowPrivateNetwork"] == true {
        return "reviewPrivate";
    }
    let Some(url) = r["url"].as_str() else {
        return "blocked";
    };
    if url.contains(['#', '?', '@', '\\'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return "blocked";
    }
    if url.starts_with("http://127.") || url.starts_with("http://localhost") {
        return "reviewLocal";
    }
    if !url.starts_with("https://") {
        return "blocked";
    }
    let endpoints: Value =
        serde_json::from_str(include_str!("../../../catalog/chroma.json")).unwrap();
    let entry = endpoints["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["url"] == url);
    if entry.is_none()
        && !(src == Source::AudioMac
            && matches!(
                url,
                "https://api.suno.com/mcp" | "https://api.elevenlabs.io/v1/mcp"
            ))
    {
        return "reviewCustom";
    }
    if o.get("oauth").is_some_and(|v| !v.is_null()) {
        return "reconnectOAuth";
    }
    if let Some(h) = o.get("headers") {
        let Some(slots) = h.as_object() else {
            return "blocked";
        };
        for (k, v) in slots {
            if !v.is_string()
                || !entry.is_some_and(|e| {
                    e["headerKey"]
                        .as_str()
                        .is_some_and(|s| !s.is_empty() && s.eq_ignore_ascii_case(k))
                })
            {
                return "blocked";
            }
        }
        if !slots.is_empty() {
            return "reenterKey";
        }
    }
    "reviewSetup"
}
#[test]
fn inventory_redaction() {
    let b=br#"{"servers":[{"id":"A a","name":"canary"},{"id":"a-a","name":"test"},{"id":"c","name":"test","enabled":false},{"id":"x","name":"test","url":"https://mcp.bfl.ai/mcp","headers":{"x-key":"CANARY"}},{"id":"y","name":"test","url":"https://mcp.bfl.ai/mcp","secret":1}]}"#;
    let v = inspect(Source::Chroma, b);
    assert_eq!(
        v["summary"],
        json!({"collision":2,"createDisabled":1,"reenterKey":1,"unknownFields":1})
    );
    assert!(!v.to_string().to_lowercase().contains("canary"));
    assert_eq!(
        inspect(Source::Chroma, br#"{"servers":[],"servers":[]}"#)["state"],
        "corrupt"
    );
    assert_eq!(inspect(Source::Chroma, br#"{}"#)["state"], "corrupt");
    assert_eq!(
        inspect(Source::Chroma, br#"{"schemaVersion":2,"servers":[]}"#)["state"],
        "unsupported"
    );
    assert_eq!(
        inspect(
            Source::AudioMac,
            br#"[{"name":"Voice","id":"x","command":"studio:mac-voices"}]"#
        )["summary"]["keepLocal"],
        1
    );
}
