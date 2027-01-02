//! Project the supported portion of a provider's MCP directory into editor
//! actions. No arbitrary method names, tools/call passthrough or URL inputs.
//! A single policy classifies helper calls. Every call needs a live media grant.
use super::*;
use creative::{tokens, Action};
use sha2::{Digest, Sha256};

mod diagnostics;
mod estimates;
mod policy;
pub(super) use policy::Approval;
mod results;
mod schema;
pub(super) use results::{body, inspect, Cache, Scope};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Generate,
    Catalog,
    Setup,
    Quote,
    Status,
    Collect,
}
impl Step {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Generate => "generate",
            Self::Catalog => "catalog",
            Self::Setup => "setup",
            Self::Quote => "quote",
            Self::Status => "status",
            Self::Collect => "download",
        }
    }
}
pub(super) struct Contract {
    pub input: Value,
    wire: Value,
    generated: Vec<String>,
    pub(super) bindings: BTreeMap<String, &'static str>,
    pub output: Option<Value>,
    pub step: Step,
    pub structured: bool,
    policy: Approval,
    // Controlled by the built-in contract only, never by an MCP annotation.
    estimate_only: bool,
}

pub(super) fn registered_estimate(provider: &str, name: &str) -> bool {
    estimates::rule(provider, name).is_some()
}

fn restricted(name: &str) -> bool {
    let compact = name.to_ascii_lowercase().replace(['-', '_', '.'], "");
    !name
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        || [
            "delete",
            "remove",
            "destroy",
            "cancel",
            "transfer",
            "publish",
            "share",
            "invite",
            "payment",
            "billing",
            "account",
            "purchase",
            "subscription",
            "grant",
            "admin",
            "team",
            "credential",
            "password",
            "token",
            "secret",
            "apikey",
            "auth",
            "webhook",
            "callback",
            "upload",
            "profile",
            "history",
            "clone",
            "train",
            "workspace",
            "settings",
            "register",
            "execute",
            "shell",
            "script",
            "proxy",
            "unsafe",
            "url",
            "sendemail",
            "checkout",
            "refund",
            "invoice",
            "accesskey",
            "transaction",
        ]
        .iter()
        .any(|k| compact.contains(k))
}

fn step(tool: &Value) -> Option<Step> {
    let name = tool["name"].as_str()?;
    if restricted(name) || tool["annotations"]["destructiveHint"] == true {
        return None;
    }
    let text = tokens(name);
    let words: Vec<_> = text.split_whitespace().collect();
    let has = |keys: &[&str]| words.iter().any(|w| keys.contains(w));
    let read = has(&[
        "get",
        "list",
        "read",
        "describe",
        "find",
        "search",
        "enumerate",
        "fetch",
        "lookup",
        "query",
        "check",
        "poll",
        "wait",
    ]);
    if has(&["quote", "estimate", "pricing"]) && !has(&["generate", "render", "run", "submit"]) {
        return Some(Step::Quote);
    }
    if has(&["download", "retrieve", "collect"])
        || (read
            && has(&[
                "result",
                "results",
                "output",
                "outputs",
                "artifact",
                "artifacts",
            ]))
    {
        return Some(Step::Collect);
    }
    if has(&["status", "statuses", "progress"])
        || (read
            && has(&[
                "job",
                "task",
                "operation",
                "prediction",
                "generation",
                "render",
            ]))
    {
        return Some(Step::Status);
    }
    if read
        && has(&[
            "model",
            "models",
            "voice",
            "voices",
            "styles",
            "formats",
            "capabilities",
            "presets",
            "parameters",
            "resolutions",
            "ratios",
            "engines",
            "samplers",
            "languages",
            "options",
            "catalog",
        ])
    {
        return Some(Step::Catalog);
    }
    if has(&["create", "new", "initialize"]) && has(&["canvas", "project", "draft", "session"]) {
        return Some(Step::Setup);
    }
    None
}
fn inferred(name: &str) -> Option<&'static str> {
    tokens(name).split_whitespace().rev().find_map(|w| match w {
        "video" | "movie" | "animation" | "footage" | "clip" => Some("video.mp4.v1"),
        "image" | "photo" | "illustration" | "picture" | "artwork" => Some("image.png.v1"),
        "audio" | "speech" | "sound" | "music" | "voice" | "voices" | "tts" | "sfx" => {
            Some("audio.wav.v1")
        }
        "vector" | "svg" => Some("svg.v1"),
        _ => None,
    })
}
fn asynchronous(tool: &Value) -> Option<&'static str> {
    let name = tool["name"].as_str()?;
    let props = &tool["outputSchema"]["properties"];
    if !props
        .as_object()?
        .keys()
        .any(|n| results::ref_key(n).is_some())
        || !tokens(name).split_whitespace().any(|w| {
            matches!(
                w,
                "start"
                    | "submit"
                    | "generate"
                    | "render"
                    | "create"
                    | "synthesize"
                    | "queue"
                    | "make"
                    | "produce"
            )
        })
    {
        return None;
    }
    inferred(name)
}

// Do this after the last page. A list_models helper on page 1 may support
// a renderer on page 3. Give it only the grants of that renderer.
pub(super) fn extend(provider: &str, tools: &[Value], actions: &mut Vec<Action>) {
    let mut helpers = Vec::new();
    let mut remaining = 2 * 1024 * 1024usize;
    for tool in tools {
        let Some(name) = tool["name"].as_str() else {
            continue;
        };
        if tool["annotations"]["destructiveHint"] == true || restricted(name) {
            continue;
        }
        let step = step(tool);
        let base = if step.is_some() {
            vec![]
        } else {
            Action::discover(tool)
        };
        let rich = schema::project(&tool["inputSchema"]);
        let Some(input) = rich else { continue };
        let structured = schema::structured(&input);
        let output = schema::output(&tool["outputSchema"]);
        let cost = input.to_string().len() + output.as_ref().map_or(0, |v| v.to_string().len());
        if cost > remaining || cost > 48 * 1024 {
            continue;
        }
        remaining -= cost;
        let hash = Sha256::digest(serde_json::to_vec(tool).unwrap_or_default()).into();
        // A registered multi-purpose generator must pass its narrower contract.
        // Never fall through to a generic action if the server schema changes.
        if let Some(rule) = estimates::rule(provider, name) {
            if let Some(action) = estimates::project(rule, tool, &input, output, hash) {
                actions.push(action);
            }
            continue;
        }
        if let Some(s) = step {
            if provider == "dreamina.remote"
                && !matches!(
                    s,
                    Step::Catalog | Step::Setup | Step::Collect | Step::Status
                )
            {
                continue;
            }
            if let Some(mut c) = Contract::build(input, output, s, true, name) {
                c.policy = policy::classify(tool, &c);
                helpers.push((name, hash, Arc::new(c)));
            }
            continue;
        }
        if !base.is_empty() {
            for mut a in base {
                let mut view = input.clone();
                // Carry over the original media-specific selector restrictions.
                if !schema::bind(&mut view, &a, structured) {
                    continue;
                }
                let Some(c) =
                    Contract::build(view, output.clone(), Step::Generate, structured, name)
                else {
                    continue;
                };
                if c.structured {
                    a.fields.clear();
                }
                a.contract = Some(Arc::new(c));
                actions.push(a);
            }
        } else {
            let kind = asynchronous(tool).or_else(|| creative::output(tool, None).map(|k| k.0));
            if let Some(kind) = kind {
                if schema::has_selector(&input) {
                    continue;
                }
                if let Some(op) = catalog::DELIVERIES.iter().find(|o| o.kind == kind) {
                    let Some(contract) = Contract::build(input, output, Step::Generate, true, name)
                    else {
                        continue;
                    };
                    actions.push(custom(name, op, hash, Arc::new(contract)));
                }
            }
        }
    }
    for (name, hash, contract) in helpers {
        for op in catalog::DELIVERIES {
            if inferred(name).is_some_and(|kind| kind != op.kind)
                || !actions
                    .iter()
                    .any(|a| a.op.kind == op.kind && a.step() == Step::Generate)
            {
                continue;
            }
            if actions.len() >= 1024 {
                return;
            }
            actions.push(custom(name, op, hash, contract.clone()));
        }
    }
}
fn custom(
    name: &str,
    op: &'static catalog::Operation,
    schema: [u8; 32],
    contract: Arc<Contract>,
) -> Action {
    Action {
        name: name.to_owned(),
        token: id(),
        op,
        fields: vec![],
        declared: false,
        schema,
        video_quote: false,
        contract: Some(contract),
    }
}
impl Contract {
    fn build(
        input: Value,
        output: Option<Value>,
        step: Step,
        structured: bool,
        name: &str,
    ) -> Option<Self> {
        let mut public = input.clone();
        let mut generated = vec![];
        let mut bindings = BTreeMap::new();
        let props = public["properties"].as_object_mut()?;
        let keys = props.keys().cloned().collect::<Vec<_>>();
        for k in keys {
            let rule = &props[&k];
            let normalized = k.to_ascii_lowercase().replace('_', "");
            if matches!(step, Step::Generate | Step::Setup | Step::Quote)
                && (matches!(normalized.as_str(), "clientrequestid" | "requestid")
                    || (step == Step::Setup
                        && matches!(normalized.as_str(), "projectid" | "canvasid")))
            {
                if rule["type"] != "string" || rule["maxLength"].as_u64().is_some_and(|v| v < 36) {
                    return None;
                }
                generated.push(k.clone());
                props.remove(&k);
                continue;
            }
            let class = if k == "id" && matches!(step, Step::Status | Step::Collect) {
                tokens(name)
                    .split_whitespace()
                    .find_map(|word| results::ref_key(&format!("{word}id")))
            } else if matches!(normalized.as_str(), "task" | "resource" | "job")
                && (rule["enum"].is_array() || step == Step::Generate)
            {
                None
            } else {
                results::ref_key(&k)
            };
            if let Some(class) = class {
                bindings.insert(k.clone(), class);
                let handle =
                    json!({"type":"string","minLength":36,"maxLength":36,"x-hub-reference":class});
                let rule = props.get_mut(&k)?;
                if rule["type"] == "array" {
                    rule["items"] = handle;
                } else {
                    *rule = handle;
                }
            }
        }
        public["required"]
            .as_array_mut()?
            .retain(|v| !generated.iter().any(|k| k == v));
        if matches!(step, Step::Status | Step::Collect) && bindings.is_empty() {
            return None;
        }
        let structured = structured || !bindings.is_empty() || !generated.is_empty();
        Some(Self {
            input: public,
            wire: input,
            policy: Approval::Once("unverifiedCostOrEffects"),
            estimate_only: false,
            output,
            step,
            structured,
            generated,
            bindings,
        })
    }
    pub(super) fn finalize(&self, mut args: Value) -> Result<Value> {
        for k in &self.generated {
            args[k] = json!(uuid::Uuid::new_v4().to_string());
        }
        schema::validate(&self.wire, &args)?;
        Ok(args)
    }
}
impl Action {
    pub(super) fn step(&self) -> Step {
        self.contract.as_ref().map_or(Step::Generate, |c| c.step)
    }
    pub(super) fn estimate_only(&self) -> bool {
        self.contract.as_ref().is_some_and(|c| c.estimate_only)
    }
    pub(super) fn priced(&self) -> bool {
        self.video_quote || self.estimate_only()
    }
    pub(super) fn manual(&self) -> bool {
        // A manual offer has no editor agent to consume the receipt and
        // propose the next step. The priced Dreamina route polls internally.
        self.step() == Step::Generate
            && !self.estimate_only()
            && self.contract.as_ref().is_none_or(|c| {
                c.bindings.is_empty()
                    && !c
                        .output
                        .as_ref()
                        .and_then(|s| s["properties"].as_object())
                        .is_some_and(|p| p.keys().any(|k| results::ref_key(k).is_some()))
            })
    }
    pub(super) fn structured(&self) -> bool {
        self.contract.as_ref().is_some_and(|c| c.structured)
    }
    pub(super) fn validate_contract(&self, args: &Value) -> Result<()> {
        if let Some(c) = &self.contract {
            schema::validate(&c.input, args)?;
        }
        Ok(())
    }
    pub(super) fn fingerprint(&self) -> String {
        hex::encode(self.schema)
    }
    pub(super) fn describe(&self, approval: Approval) -> Value {
        let mut row = json!({"name":self.name,"kind":self.op.kind,"step":self.step().name(),
            "schemaId":self.fingerprint(),
            "toolId":self.token,"declared":self.declared,"compatibility":"experimental"});
        approval.annotate(&mut row);
        if let Some(c) = &self.contract {
            row["inputSchema"] = c.input.clone();
            if let Some(output) = &c.output {
                row["outputSchema"] = output.clone();
            }
        } else {
            let mut schema =
                json!({"type":"object","properties":{},"required":[],"additionalProperties":false});
            for f in &self.fields {
                let k = f["name"].as_str().unwrap_or_default();
                let mut rule = json!({"type":f["type"]});
                if f["type"] == "string" {
                    rule["minLength"] = json!(1);
                    rule["maxLength"] = json!(8192);
                }
                if f["choices"].as_array().is_some_and(|a| !a.is_empty()) {
                    rule["enum"] = f["choices"].clone()
                }
                schema["properties"][k] = rule;
                if f["required"] == true {
                    schema["required"].as_array_mut().unwrap().push(json!(k))
                }
            }
            if self.video_quote {
                row["newCanvas"] = json!(true);
                row["outputCount"] = json!(1);
                schema["properties"]["durationSeconds"] =
                    json!({"type":"integer","minimum":1,"maximum":30});
                schema["properties"]["prompt"]["maxLength"] = json!(4000);
                schema["properties"]["model"]["maxLength"] = json!(100);
            }
            row["inputSchema"] = schema;
        }
        row
    }
}

#[cfg(test)]
mod tests;
