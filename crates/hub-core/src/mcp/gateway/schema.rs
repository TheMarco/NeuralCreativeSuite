//! A bounded JSON Schema subset. Construct a fresh schema from supported
//! constraints. Never evaluate a provider-supplied pattern, URI or reference.
use super::*;
fn allowed_name(k: &str) -> bool {
    let compact = k.to_ascii_lowercase().replace(['_', '-'], "");
    creative::safe_name(k)
        && ![
            "apikey",
            "cookie",
            "secret",
            "auth",
            "passwd",
            "password",
            "token",
            "bearer",
            "webhook",
            "callback",
            "endpoint",
            "base64",
            "accesskey",
            "privatekey",
            "filepath",
            "signedurl",
            "credential",
            "header",
            "payment",
            "billing",
            "quoteonly",
            "confirmedquote",
            "creditceiling",
            "approval",
            "consent",
            "redirect",
            "connectionstring",
        ]
        .iter()
        .any(|x| compact.contains(x))
        && !matches!(
            compact.as_str(),
            "file"
                | "path"
                | "uri"
                | "url"
                | "env"
                | "command"
                | "binary"
                | "bytes"
                | "teamid"
                | "accountid"
                | "userid"
        )
}
fn literal(v: &Value) -> bool {
    v.is_number()
        || v.is_boolean()
        || v.is_null()
        || v.as_str().is_some_and(|s| {
            s.len() <= 120
                && !s.contains("://")
                && !s.starts_with('/')
                && !s.contains("..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.- /:+".contains(&b))
        })
}
pub(super) fn project(s: &Value) -> Option<Value> {
    let mut remaining = 160usize;
    let view = node(s, 0, &mut remaining)?;
    if view["type"] != "object" {
        return None;
    }
    Some(view)
}
fn node(s: &Value, depth: usize, left: &mut usize) -> Option<Value> {
    if depth > 6 || *left == 0 || !s.is_object() {
        return None;
    }
    *left -= 1;
    if [
        "$ref",
        "$dynamicRef",
        "$recursiveRef",
        "x-mcp-header",
        "allOf",
        "not",
        "if",
        "pattern",
        "patternProperties",
        "dependencies",
        "dependentRequired",
        "dependentSchemas",
        "contains",
        "prefixItems",
        "contentEncoding",
        "contentSchema",
    ]
    .iter()
    .any(|k| s.get(k).is_some())
    {
        return None;
    }
    let mut view = json!({});
    for k in ["oneOf", "anyOf"] {
        if let Some(union) = s.get(k) {
            if s.get("type").is_some()
                || s.get("enum").is_some()
                || s.get("properties").is_some()
                || s.get("const").is_some()
            {
                return None;
            }
            let a = union.as_array()?;
            if a.is_empty() || a.len() > 8 {
                return None;
            }
            view[k] = Value::Array(
                a.iter()
                    .map(|v| node(v, depth + 1, left))
                    .collect::<Option<_>>()?,
            );
            return Some(view);
        }
    }
    let kind = if let Some(a) = s["type"].as_array() {
        if a.len() != 2 || !a.contains(&Value::String("null".into())) {
            return None;
        }
        a.iter().find(|v| *v != "null")?.as_str()?
    } else if let Some(ty) = s["type"].as_str() {
        ty
    } else if s["properties"].is_object() {
        "object"
    } else if s["const"].is_string()
        || s["enum"]
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_string))
    {
        "string"
    } else {
        return None;
    };
    view["type"] = s.get("type").cloned().unwrap_or(json!(kind));
    if let Some(items) = s.get("enum") {
        let a = items.as_array()?;
        if a.is_empty() || a.len() > 128 || !a.iter().all(literal) {
            return None;
        }
        view["enum"] = items.clone()
    }
    if let Some(v) = s.get("const") {
        if !literal(v) {
            return None;
        }
        view["const"] = v.clone()
    }
    match kind {
        "object" => {
            view["properties"] = json!({});
            view["additionalProperties"] = json!(false);
            let mut required = vec![];
            if let Some(r) = s.get("required") {
                for v in r.as_array()? {
                    required.push(v.as_str()?);
                }
            }
            if required.len() > 48 {
                return None;
            }
            if let Some(props) = s.get("properties") {
                if props.as_object()?.len() > 96 {
                    return None;
                }
                for (k, p) in props.as_object()? {
                    if !allowed_name(k) {
                        continue;
                    }
                    if depth > 0
                        && (creative::selector(k) || creative::auxiliary_format(k).is_some())
                    {
                        return None;
                    }
                    if let Some(safe) = node(p, depth + 1, left) {
                        view["properties"][k] = safe;
                    } else if creative::selector(k) || creative::auxiliary_format(k).is_some() {
                        return None;
                    }
                }
            }
            if required.iter().any(|k| view["properties"].get(k).is_none()) {
                return None;
            }
            view["required"] = json!(required);
            view["maxProperties"] = json!(s["maxProperties"].as_u64().unwrap_or(48).min(48));
            if let Some(n) = s["minProperties"].as_u64() {
                view["minProperties"] = json!(n)
            }
        }
        "array" => {
            view["items"] = node(&s["items"], depth + 1, left)?;
            view["maxItems"] = json!(s["maxItems"].as_u64().unwrap_or(64).min(64));
            if let Some(n) = s["minItems"].as_u64() {
                view["minItems"] = json!(n)
            }
            if s["uniqueItems"] == true {
                view["uniqueItems"] = json!(true)
            }
        }
        "string" => {
            view["maxLength"] = json!(s["maxLength"].as_u64().unwrap_or(8192).min(8192));
            if let Some(n) = s["minLength"].as_u64() {
                view["minLength"] = json!(n)
            }
            if s["format"] == "uuid" {
                view["format"] = json!("uuid")
            }
            if matches!(
                s["format"].as_str(),
                Some("uri" | "uri-reference" | "url" | "password" | "email" | "binary" | "byte")
            ) {
                return None;
            }
        }
        "integer" | "number" => {
            for k in [
                "minimum",
                "maximum",
                "exclusiveMinimum",
                "exclusiveMaximum",
                "multipleOf",
            ] {
                if let Some(n) = s.get(k) {
                    if !n.is_number() {
                        return None;
                    }
                    view[k] = n.clone();
                }
            }
        }
        "boolean" | "null" => {}
        _ => return None,
    }
    Some(view)
}

pub(super) fn structured(s: &Value) -> bool {
    s["properties"].as_object().is_none_or(|p| {
        p.is_empty()
            || p.values().any(|v| {
                matches!(v["type"].as_str(), Some("object" | "array"))
                    || v.get("oneOf").is_some()
                    || v["enum"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|c| !c.is_string() && !c.is_null()))
            })
    })
}
pub(super) fn has_selector(s: &Value) -> bool {
    s["properties"].as_object().is_some_and(|p| {
        p.keys()
            .any(|k| creative::selector(k) || creative::auxiliary_format(k).is_some())
    })
}
pub(super) fn bind(view: &mut Value, a: &Action, rich: bool) -> bool {
    let props = view["properties"].as_object_mut().unwrap();
    props.retain(|k, _| {
        creative::auxiliary_format(k).is_none_or(|kind| kind == a.op.kind)
            && (rich || a.fields.iter().any(|f| f["name"] == *k))
    });
    let mut required = vec![];
    for f in &a.fields {
        let name = f["name"].as_str().unwrap();
        if f["required"] == true {
            required.push(name.to_owned())
        }
        if let Some(rule) = props.get_mut(name) {
            if !rich {
                // Scalar forms cannot send explicit nulls or blank strings.
                if let Some(inner) = rule["anyOf"]
                    .as_array()
                    .and_then(|a| a.iter().find(|v| v["type"] != "null"))
                {
                    *rule = inner.clone()
                }
                rule["type"] = f["type"].clone();
                if f["type"] == "string" && rule["minLength"].as_u64().unwrap_or(0) == 0 {
                    rule["minLength"] = json!(1)
                }
            }
            if f["choices"].as_array().is_some_and(|v| !v.is_empty()) {
                rule["enum"] = f["choices"].clone()
            }
        }
    }
    if required.iter().any(|k| !props.contains_key(k)) || props.is_empty() {
        return false;
    }
    if rich
        && props
            .keys()
            .any(|k| creative::selector(k) && !a.fields.iter().any(|f| f["name"] == *k))
    {
        return false;
    }
    view["required"] = json!(required);
    true
}

// Output shape is a hint, never a policy grant. Do not relay descriptions,
// free-form defaults or the schema of an unrecognized output field.
pub(super) fn output(s: &Value) -> Option<Value> {
    let mut schema = project(s)?;
    let props = schema["properties"].as_object_mut()?;
    props.retain(|key, _| results::visible(key) || results::ref_key(key).is_some());
    if props.is_empty() {
        return None;
    }
    schema.as_object_mut()?.remove("required");
    Some(schema)
}
pub(super) fn validate(s: &Value, v: &Value) -> Result<()> {
    if valid(s, v, &mut 4096) {
        Ok(())
    } else {
        Err(BAD)
    }
}
fn length(s: &Value, n: usize, min: &str, max: &str) -> bool {
    s[min].as_u64().is_none_or(|a| a <= n as u64) && s[max].as_u64().is_none_or(|b| n as u64 <= b)
}
fn valid(s: &Value, v: &Value, budget: &mut i32) -> bool {
    *budget -= 1;
    if *budget < 0 {
        return false;
    }
    if s.get("const").is_some_and(|c| c != v)
        || s["enum"].as_array().is_some_and(|e| !e.contains(v))
    {
        return false;
    }
    if let Some(a) = s["anyOf"].as_array() {
        return a.iter().any(|t| valid(t, v, budget));
    }
    if let Some(a) = s["oneOf"].as_array() {
        return a.iter().filter(|t| valid(t, v, budget)).count() == 1 && *budget >= 0;
    }
    let ty = if let Some(a) = s["type"].as_array() {
        if v.is_null() {
            return a.iter().any(|t| t == "null");
        }
        a.iter().find_map(|t| t.as_str().filter(|s| *s != "null"))
    } else {
        s["type"].as_str()
    };
    match ty {
        Some("object") => v.as_object().is_some_and(|o| {
            length(s, o.len(), "minProperties", "maxProperties")
                && s["required"]
                    .as_array()
                    .is_none_or(|a| a.iter().all(|k| o.contains_key(k.as_str().unwrap_or(""))))
                && o.iter().all(|(k, x)| {
                    s["properties"]
                        .get(k)
                        .is_some_and(|rule| valid(rule, x, budget))
                })
        }),
        Some("array") => v.as_array().is_some_and(|a| {
            length(s, a.len(), "minItems", "maxItems")
                && a.iter().enumerate().all(|(i, x)| {
                    (s["uniqueItems"] != true || !a[..i].contains(x))
                        && valid(&s["items"], x, budget)
                })
        }),
        Some("string") => v.as_str().is_some_and(|text| {
            length(s, text.chars().count(), "minLength", "maxLength")
                && !text.contains('\0')
                && !text.contains("://")
                && !text.starts_with('/')
                && !text.starts_with("~/")
                && !text.starts_with("\\\\")
                && (s["format"] != "uuid" || uuid::Uuid::parse_str(text).is_ok())
        }),
        Some("integer" | "number") => v.as_f64().is_some_and(|x| {
            (ty != Some("integer") || v.is_i64())
                && s["minimum"].as_f64().is_none_or(|n| x >= n)
                && s["maximum"].as_f64().is_none_or(|n| x <= n)
                && s["exclusiveMinimum"].as_f64().is_none_or(|n| x > n)
                && s["exclusiveMaximum"].as_f64().is_none_or(|n| x < n)
                && s["multipleOf"]
                    .as_f64()
                    .is_none_or(|n| n > 0.0 && ((x / n).round() - x / n).abs() < 1e-9)
        }),
        Some("boolean") => v.is_boolean(),
        Some("null") => v.is_null(),
        _ => false,
    }
}
