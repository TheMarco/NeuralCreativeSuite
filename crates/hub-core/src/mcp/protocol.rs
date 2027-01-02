//! MCP negotiation and bounded creative calls. Directory entries are untrusted names, never permissions.
use super::*;
use net::{Http, INVALID, LIMIT, TOO_LARGE};
use std::collections::HashSet;
pub(super) const MODERN: &str = "2026-07-28";
const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];
const LEGACY_ONLY: Error = Error("LEGACY_ONLY");
const INCOMPATIBLE: Error = Error("MCP_VERSION");
const SCHEMA: Error = Error("SCHEMA_CHANGED");

pub(super) enum Transport {
    Web(Box<Http>),
    Program(Box<local::Local>),
}

pub(super) fn notification(v: &Value) -> Result<bool> {
    if v["jsonrpc"] != "2.0" {
        return Err(INVALID);
    }
    if let Some(method) = v.get("method") {
        if v.get("id").is_some() {
            return Err(Error("INTERACTION_REQUIRED"));
        }
        if method == "notifications/tools/list_changed" {
            return Err(Error("DIRECTORY_CHANGED"));
        }
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn probe_error(v: &Value) -> Error {
    match v["error"]["code"].as_i64() {
        Some(-32022) => {
            if v["error"]["data"]["supported"]
                .as_array()
                .is_some_and(|versions| versions.iter().any(|n| LEGACY.iter().any(|v| n == v)))
            {
                LEGACY_ONLY
            } else {
                INCOMPATIBLE
            }
        }
        Some(-32029..=-32020) => INCOMPATIBLE,
        Some(401) => Error("AUTH_REQUIRED"),
        Some(403) => Error("SCOPE_REQUIRED"),
        Some(429) => Error("RATE_LIMITED"),
        _ => LEGACY_ONLY,
    }
}
fn message(method: &str, mut params: Value, version: &str) -> Value {
    if version == MODERN {
        params["_meta"] = json!({"io.modelcontextprotocol/protocolVersion":MODERN,
            "io.modelcontextprotocol/clientInfo":{"name":"NeuralHub","version":env!("CARGO_PKG_VERSION")},
            "io.modelcontextprotocol/clientCapabilities":{}});
    }
    let mut body = json!({"jsonrpc":"2.0","method":method,"params":params});
    if method != "notifications/initialized" {
        body["id"] = json!(id())
    }
    body
}

impl Transport {
    pub(super) async fn rpc(
        &mut self,
        version: &str,
        method: &str,
        params: Value,
    ) -> Result<Value> {
        let request = message(method, params, version);
        let probe = method == "server/discover";
        let mut reply = match self {
            Self::Web(http) => http.send(&request, version).await?,
            Self::Program(process) => timeout(
                Duration::from_secs(if probe {
                    3
                } else if method == "tools/call" {
                    150
                } else {
                    10
                }),
                process.send(&request),
            )
            .await
            .map_err(|_| {
                if probe {
                    process.abandon(&request);
                    LEGACY_ONLY
                } else {
                    Error("PROVIDER_TIMEOUT")
                }
            })??,
        };
        if request.get("id").is_none() {
            return Ok(Value::Null);
        }
        if notification(&reply)?
            || reply["id"] != request["id"]
                && !(probe && reply["id"].is_null() && reply["error"].is_object())
        {
            return Err(INVALID);
        }
        if let Some(err) = reply.get("error") {
            if reply.get("result").is_some() || !err["code"].is_i64() {
                return Err(INVALID);
            }
            if probe
                && (matches!(self, Self::Program(_))
                    || matches!(
                        err["code"].as_i64(),
                        Some(-32601 | -32602 | -32600 | -32000 | -32029..=-32020)
                    ))
            {
                return Err(probe_error(&reply));
            }
            return Err(match err["code"].as_i64() {
                Some(401) => Error("AUTH_REQUIRED"),
                Some(403) => Error("SCOPE_REQUIRED"),
                Some(429) => Error("RATE_LIMITED"),
                _ => Error("PROVIDER_ERROR"),
            });
        }
        if !reply["result"].is_object() {
            return Err(INVALID);
        }
        if reply["result"]["resultType"] == "input_required" {
            return Err(Error("INTERACTION_REQUIRED"));
        }
        Ok(reply["result"].take())
    }
    pub(super) async fn negotiate(&mut self, replicate: bool) -> Result<(&'static str, bool)> {
        let mut sse = false;
        let (version, info) = match self.rpc(MODERN, "server/discover", json!({})).await {
            Ok(info) => (MODERN, info),
            Err(e) if e == LEGACY_ONLY || (replicate && e == Error("ENDPOINT_MISSING")) => {
                if e == Error("ENDPOINT_MISSING") {
                    let Self::Web(h) = self else {
                        return Err(INVALID);
                    };
                    h.old_sse().await?;
                    sse = true;
                }
                let info=self.rpc(LEGACY[0],"initialize",json!({"protocolVersion":LEGACY[0],"capabilities":{},"clientInfo":{"name":"NeuralHub","version":env!("CARGO_PKG_VERSION")}})).await?;
                let version = LEGACY
                    .iter()
                    .copied()
                    .chain(sse.then_some("2024-11-05"))
                    .find(|v| info["protocolVersion"] == *v)
                    .ok_or(INCOMPATIBLE)?;
                self.rpc(version, "notifications/initialized", json!({}))
                    .await?;
                (version, info)
            }
            Err(e) => return Err(e),
        };
        // serverInfo is part of legacy initialize. Modern discover reports
        // supportedVersions and capabilities without a top-level serverInfo.
        if !info["capabilities"].is_object()
            || (version != MODERN && !info["serverInfo"]["name"].is_string())
        {
            return Err(INVALID);
        }
        if !info["capabilities"]["tools"].is_object() {
            return Err(Error("NO_TOOLS"));
        }
        Ok((version, sse))
    }

    pub(super) async fn invoke(
        &mut self,
        provider: &str,
        action: &creative::Action,
        args: Value,
        approved: Option<pricing::Approved>,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Value> {
        let (revision, _) = self.negotiate(provider == "chroma.replicate").await?;
        let result = async {
            let mut current = Vec::new();
            self.list(provider, revision, &mut current).await?;
            if !current.iter().any(|t| action.matches(t)) {
                return Err(SCHEMA);
            }
            if !guard() {
                return Err(Error("POLICY_DENIED"));
            }
            if action.video_quote {
                let approved = approved.ok_or(Error("QUOTE_REQUIRED"))?;
                return self.render_video(revision, &approved, guard).await;
            }
            let args = if action.estimate_only() {
                let approved = approved.ok_or(Error("QUOTE_REQUIRED"))?;
                self.recheck_estimate(revision, action, args, &approved, guard)
                    .await?
            } else {
                args
            };
            if !guard() {
                return Err(Error("POLICY_DENIED"));
            }
            // Never retry a generation. A lost reply may still mean a paid job.
            self.rpc(
                revision,
                "tools/call",
                json!({"name":action.name,"arguments":args}),
            )
            .await
            .map_err(|e| match e.0 {
                "AUTH_REQUIRED" | "SCOPE_REQUIRED" | "RATE_LIMITED" | "PROVIDER_ERROR" => e,
                _ => Error("OUTCOME_UNKNOWN"),
            })
        }
        .await;
        if let Self::Web(h) = self {
            h.close(revision).await;
        }
        result
    }

    pub async fn directory(&mut self, provider: &str) -> Result<Directory> {
        let (revision, legacy_sse) = self.negotiate(provider == "chroma.replicate").await?;
        let mut actions = Vec::new();
        let result = self.list(provider, revision, &mut actions).await;
        if let Self::Web(h) = self {
            h.close(revision).await;
        }
        Ok(Directory {
            revision,
            legacy_sse,
            names: result?,
            actions,
        })
    }

    pub(super) async fn list(
        &mut self,
        provider: &str,
        version: &str,
        actions: &mut Vec<creative::Action>,
    ) -> Result<Vec<String>> {
        let mut cursors = HashSet::new();
        let mut tools = vec![];
        let mut video = BTreeMap::new();
        let mut names = HashSet::new();
        let mut params = json!({});
        let mut size = 0;
        let mut checks = if provider == "google.design" {
            serde_json::from_str::<Value>(include_str!(
                "../../../../fixtures/google/discovery.json"
            ))?
        } else {
            json!({})
        };
        for _ in 0..50 {
            let page = self.rpc(version, "tools/list", params).await?;
            size += serde_json::to_vec(&page)?.len();
            if size > LIMIT {
                return Err(TOO_LARGE);
            }
            for tool in page["tools"].as_array().ok_or(INVALID)? {
                let name = tool["name"].as_str().ok_or(INVALID)?;
                if name.is_empty()
                    || name.len() > 128
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_./:-".contains(&b))
                    || !tool["inputSchema"].is_object()
                {
                    return Err(SCHEMA);
                }
                if names.len() >= 1000 {
                    return Err(TOO_LARGE);
                }
                if !names.insert(name.to_owned()) {
                    return Err(SCHEMA);
                }
                if let Some(schema) = checks.as_object_mut().unwrap().remove(name) {
                    if ["inputSchema", "outputSchema"]
                        .iter()
                        .any(|k| tool[*k] != schema[*k])
                    {
                        return Err(SCHEMA);
                    }
                }
                if provider == "dreamina.remote"
                    && dreamina::STEPS.contains(&name)
                    && tool["annotations"]["destructiveHint"] != true
                {
                    video.insert(name.to_owned(), tool["inputSchema"].clone());
                }
                if provider != "google.design"
                    && !(provider == "dreamina.remote" && name == "generate_video")
                {
                    tools.push(tool.clone());
                }
                // No display of untrusted descriptions, links, markup, instructions,
                // schemas, server icons or defaults. No $ref is ever resolved.
            }
            match page.get("nextCursor") {
                Some(Value::String(c))
                    if !c.is_empty() && c.len() <= 2048 && cursors.insert(c.clone()) =>
                {
                    params = json!({"cursor":c})
                }
                None | Some(Value::Null) => {
                    if !checks.as_object().unwrap().is_empty() {
                        return Err(SCHEMA);
                    }
                    let mut rows = names.into_iter().collect::<Vec<_>>();
                    if let Some(action) = dreamina::action(&video) {
                        actions.push(action);
                    }
                    gateway::extend(provider, &tools, actions);
                    rows.sort();
                    return Ok(rows);
                }
                _ => return Err(SCHEMA),
            }
        }
        Err(TOO_LARGE)
    }
}
pub(super) struct Directory {
    pub revision: &'static str,
    pub legacy_sse: bool,
    pub names: Vec<String>,
    pub actions: Vec<creative::Action>,
}
