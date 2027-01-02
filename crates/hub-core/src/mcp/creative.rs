//! Manager dispatch for approved actions and policy-checked read operations.
//! Never proxy arbitrary tools or return provider JSON to an editor.
use super::*;
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::time::Instant;

const DENIED: Error = Error("POLICY_DENIED");
const STALE: Error = Error("SCHEMA_CHANGED");

#[derive(Clone)]
pub(super) struct Action {
    pub name: String,
    pub token: String,
    pub op: &'static catalog::Operation,
    pub(super) fields: Vec<Value>,
    pub(super) declared: bool,
    pub(super) schema: [u8; 32],
    pub(super) video_quote: bool,
    pub(super) contract: Option<Arc<gateway::Contract>>,
}

pub(super) fn tokens(s: &str) -> String {
    let mut out = String::new();
    let mut lower = false;
    for c in s.chars() {
        if !c.is_ascii_alphanumeric() || (lower && c.is_ascii_uppercase()) {
            out.push(' ');
        }
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        }
        lower = c.is_ascii_lowercase();
    }
    out
}

pub(super) fn output(
    tool: &Value,
    selector_kind: Option<&'static str>,
) -> Option<(&'static str, bool)> {
    let name = tokens(tool["name"].as_str()?);
    let words = name.split_whitespace().collect::<Vec<_>>();
    // Require an explicit creative action. A name that merely contains "audio"
    // might refer to billing, deletion, transcription or account management.
    if words.iter().any(|w| {
        matches!(
            *w,
            "delete"
                | "remove"
                | "list"
                | "get"
                | "find"
                | "search"
                | "update"
                | "status"
                | "upload"
                | "transcribe"
                | "publish"
                | "share"
                | "webhook"
                | "account"
                | "subscription"
                | "key"
                | "clone"
                | "project"
                | "voiceoverproject"
                | "train"
                | "modeldelete"
                | "history"
                | "workspace"
                | "register"
                | "invite"
                | "payment"
                | "user"
                | "admin"
                | "wait"
                | "cancel"
                | "token"
                | "send"
                | "post"
                | "add"
                | "library"
                | "agent"
                | "profile"
                | "voiceclone"
                | "thumbnail"
                | "prompt"
                | "caption"
                | "task"
                | "job"
                | "attach"
                | "convertcredits"
                | "report"
                | "metadata"
                | "settings"
                | "description"
                | "preview"
                | "tag"
                | "tags"
                | "transcript"
                | "subtitles"
                | "analyze"
                | "analyse"
                | "moderate"
                | "moderation"
                | "embedding"
                | "embeddings"
                | "template"
                | "tokenize"
        )
    }) {
        return None;
    }
    let target = words
        .iter()
        .rposition(|s| *s == "to")
        .map(|i| &words[i + 1..]);
    if tool["annotations"]["destructiveHint"] == true {
        return None;
    }
    let parse = |s: &str| match s {
        "image" | "images" | "photo" | "png" | "illustration" | "txt2img" | "img2img" => {
            Some("image.png.v1")
        }
        "audio" | "music" | "song" | "sound" | "sounds" | "sfx" | "speech" | "tts" | "wav" => {
            Some("audio.wav.v1")
        }
        "video" | "videos" | "animation" | "mp4" | "txt2vid" | "img2vid" => Some("video.mp4.v1"),
        "svg" | "vector" | "vectorize" => Some("svg.v1"),
        _ => None,
    };
    let mut kinds = target
        .unwrap_or(&words)
        .iter()
        .filter_map(|s| parse(s))
        .collect::<Vec<_>>();
    if kinds.contains(&"svg.v1") {
        kinds.retain(|k| *k != "image.png.v1");
    }
    let mut declared = vec![];
    let schema = &tool["outputSchema"];
    for m in [
        &schema["contentMediaType"],
        &schema["properties"]["mimeType"]["const"],
        &schema["properties"]["data"]["contentMediaType"],
    ] {
        if let Some(mime) = m.as_str() {
            declared.push(match mime {
                "image/png" | "image/jpeg" | "image/webp" => "image.png.v1",
                "image/svg+xml" => "svg.v1",
                "audio/wav" | "audio/mpeg" | "audio/mp3" | "audio/x-wav" => "audio.wav.v1",
                "video/mp4" => "video.mp4.v1",
                _ => return None,
            });
        }
    }
    if let Some(props) = schema["properties"].as_object() {
        if !props.is_empty()
            && props.keys().all(|k| {
                matches!(
                    tokens(k).trim(),
                    "job id"
                        | "id"
                        | "status"
                        | "task id"
                        | "request id"
                        | "message"
                        | "success"
                        | "status url"
                        | "poll url"
                )
            })
        {
            return None;
        }
    }
    let conversion = target.is_some()
        && words.first().is_some_and(|w| {
            matches!(
                *w,
                "text"
                    | "image"
                    | "audio"
                    | "video"
                    | "speech"
                    | "convert"
                    | "photo"
                    | "svg"
                    | "voice"
            )
        });
    if declared.is_empty()
        && !words.iter().any(|w| {
            matches!(
                *w,
                "generate"
                    | "generation"
                    | "create"
                    | "render"
                    | "synthesize"
                    | "synthesis"
                    | "upscale"
                    | "vectorize"
                    | "colourize"
                    | "colorize"
                    | "tts"
                    | "txt2img"
                    | "txt2vid"
                    | "img2vid"
                    | "img2img"
            )
        })
        && !conversion
    {
        return None;
    }
    if let Some(selected) = selector_kind {
        if !kinds.is_empty() && !kinds.contains(&selected) {
            return None;
        }
        declared.push(selected);
    }
    let verified = !declared.is_empty();
    if verified {
        kinds = declared;
    }
    kinds.dedup();
    (kinds.len() == 1).then(|| (kinds[0], verified))
}

pub(super) fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
        && !matches!(name, "constructor" | "prototype" | "__proto__")
        && !tokens(name).split_whitespace().any(|w| {
            matches!(
                w,
                "token"
                    | "secret"
                    | "password"
                    | "authorization"
                    | "cookie"
                    | "key"
                    | "callback"
                    | "webhook"
                    | "path"
                    | "file"
                    | "url"
                    | "uri"
                    | "headers"
                    | "credentials"
                    | "apikey"
                    | "auth"
            )
        })
}
// Some MCPs expose a single creative tool and select the output medium
// through an enum. Only offer that portion of the enum to each editor.
pub(super) fn selector(name: &str) -> bool {
    matches!(
        tokens(name).trim(),
        "media type"
            | "output type"
            | "output kind"
            | "output format"
            | "mime type"
            | "output mime type"
            | "format"
    )
}
// A soundtrack or preview format does not declare the main output.
pub(super) fn auxiliary_format(name: &str) -> Option<&'static str> {
    match tokens(name).trim() {
        "audio format" => Some("audio.wav.v1"),
        "video format" => Some("video.mp4.v1"),
        "image format" => Some("image.png.v1"),
        _ => None,
    }
}
fn media_kind(value: &str) -> Option<&'static str> {
    let lower = value.to_ascii_lowercase();
    match lower.split('_').next()? {
        "audio" | "speech" | "wav" | "mp3" | "audio/wav" | "audio/mpeg" => Some("audio.wav.v1"),
        "video" | "mp4" | "video/mp4" => Some("video.mp4.v1"),
        "image" | "png" | "jpg" | "jpeg" | "webp" | "image/png" | "image/jpeg" | "image/webp" => {
            Some("image.png.v1")
        }
        "svg" | "vector" | "image/svg+xml" => Some("svg.v1"),
        _ => None,
    }
}
// Use the same schema for discovery and for the form. In particular, a
// nullable enum must not degrade into a free-text media selector.
fn field_schema(p: &Value) -> Option<&Value> {
    let supported = |s: &Value| {
        !["$ref", "x-mcp-header", "oneOf", "allOf"]
            .iter()
            .any(|key| s.get(key).is_some())
    };
    if !supported(p) {
        return None;
    }
    let Some(union) = p.get("anyOf") else {
        return Some(p);
    };
    if p.get("enum").is_some() || p.get("type").is_some() {
        return None;
    }
    let mut variants = union.as_array()?.iter().filter(|v| v["type"] != "null");
    let only = variants.next()?;
    (variants.next().is_none() && supported(only) && only.get("anyOf").is_none()).then_some(only)
}
fn property(name: &str, p: &Value, required: bool, kind: &str) -> Option<Value> {
    if !safe_name(name) {
        return None;
    }
    // JSON Schema also permits a nullable primitive to be encoded as a
    // type array. Keep a single unambiguous non-null choice for the form.
    let ty = match &p["type"] {
        Value::Array(types) => {
            let mut variants = types.iter().filter(|ty| *ty != "null");
            let ty = variants.next()?.as_str()?;
            if variants.next().is_some() {
                return None;
            }
            ty
        }
        ty => ty.as_str()?,
    };
    if !matches!(ty, "string" | "integer" | "number" | "boolean") {
        return None;
    }
    let mut choices = Vec::new();
    if let Some(v) = p.get("enum") {
        if ty != "string" {
            return None;
        }
        for c in v.as_array()? {
            if c.is_null()
                && p["type"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|t| t == "null"))
            {
                continue;
            }
            let s = c.as_str()?;
            if !s.is_empty()
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.- /:+".contains(&b))
            {
                choices.push(s);
            }
        }
        if choices.is_empty() || choices.len() > 64 {
            return None;
        }
    }
    let mut required = required;
    if (selector(name) || auxiliary_format(name) == Some(kind))
        && choices.iter().any(|value| media_kind(value).is_some())
    {
        choices.retain(|s| media_kind(s) == Some(kind));
        if choices.is_empty() {
            return None;
        }
        required = true;
    }
    Some(json!({"name":name,"type":ty,"required":required,"choices":choices}))
}
impl Action {
    pub fn discover(tool: &Value) -> Vec<Self> {
        let mut output_kinds = Vec::new();
        if let Some(props) = tool["inputSchema"]["properties"].as_object() {
            for (name, p) in props {
                if selector(name) {
                    let Some(p) = field_schema(p) else {
                        return vec![];
                    };
                    for value in p["enum"].as_array().into_iter().flatten() {
                        if let Some(k) = value.as_str().and_then(media_kind) {
                            if !output_kinds.contains(&k) {
                                output_kinds.push(k);
                            }
                        }
                    }
                }
            }
        }
        if let Some((kind, declared)) = output(tool, None) {
            if !output_kinds.is_empty() && !output_kinds.contains(&kind) {
                return vec![];
            }
            return Self::parse(tool, kind, declared).into_iter().collect();
        }
        if !tool["outputSchema"].is_null() {
            return vec![];
        }
        let name = tokens(tool["name"].as_str().unwrap_or(""));
        if !name
            .split_whitespace()
            .any(|w| matches!(w, "generate" | "create" | "render" | "synthesize"))
        {
            return vec![];
        }
        output_kinds
            .into_iter()
            .filter_map(|kind| {
                // Apply the same destructive-tool and ambiguous-name exclusions.
                let (found, _) = output(tool, Some(kind))?;
                Self::parse(tool, found, true)
            })
            .collect()
    }
    fn parse(tool: &Value, kind: &str, declared: bool) -> Option<Self> {
        let op = catalog::DELIVERIES.iter().find(|op| op.kind == kind)?;
        let schema = &tool["inputSchema"];
        if schema["type"] != "object"
            || ["$ref", "anyOf", "oneOf", "allOf"]
                .iter()
                .any(|k| schema.get(k).is_some())
        {
            return None;
        }
        let mut fields = vec![];
        let mut required = vec![];
        if let Some(list) = schema.get("required") {
            for v in list.as_array()? {
                required.push(v.as_str()?);
            }
        }
        for (name, p) in schema["properties"].as_object()? {
            if auxiliary_format(name).is_some_and(|format| format != kind) {
                // The final required-field check rejects missing mandatory inputs.
                continue;
            }
            let Some(p) = field_schema(p) else {
                if selector(name) || auxiliary_format(name) == Some(kind) {
                    return None;
                }
                continue;
            };
            if let Some(f) = property(name, p, required.contains(&name.as_str()), kind) {
                fields.push(f);
            } else if (selector(name) || auxiliary_format(name) == Some(kind))
                && p["enum"].as_array().is_some_and(|items| {
                    items
                        .iter()
                        .any(|v| v.as_str().and_then(media_kind).is_some())
                })
            {
                return None;
            }
        }
        if fields.is_empty()
            || fields.len() > 24
            || required
                .iter()
                .any(|n| !fields.iter().any(|f| f["name"] == *n))
        {
            return None;
        }
        Some(Self {
            name: tool["name"].as_str()?.into(),
            token: id(),
            fields,
            op,
            declared,
            video_quote: false,
            contract: None,
            schema: Sha256::digest(serde_json::to_vec(tool).ok()?).into(),
        })
    }
    pub(super) fn validate(&self, args: &Value) -> Result<()> {
        self.validate_contract(args)?;
        if self.structured() {
            return Ok(());
        }
        if self.video_quote {
            dreamina::check_settings(args)?;
        }
        let obj = args.as_object().ok_or(BAD)?;
        if obj.is_empty()
            || obj
                .keys()
                .any(|k| !self.fields.iter().any(|f| f["name"] == *k))
        {
            return Err(BAD);
        }
        for f in &self.fields {
            let Some(a) = obj.get(field(f, "name")?) else {
                if f["required"] == true {
                    return Err(BAD);
                }
                continue;
            };
            let valid = match field(f, "type")? {
                "string" => a
                    .as_str()
                    .is_some_and(|v| !v.trim().is_empty() && v.len() <= 8192),
                "number" => a.is_number(),
                "integer" => a.is_i64(),
                "boolean" => a.is_boolean(),
                _ => false,
            };
            let choices = f["choices"].as_array().ok_or(BAD)?;
            if !valid || (!choices.is_empty() && !choices.contains(a)) {
                return Err(BAD);
            }
        }
        Ok(())
    }
}
impl Account {
    pub(super) fn usable(&self) -> bool {
        self.at > 0 && self.failure.is_none() && self.config.expires.is_none_or(|t| t > now())
    }
    pub(super) fn counts(&self) -> Value {
        let mut out = json!({});
        for app in catalog::APPS {
            out[app] = json!(self
                .directory
                .actions
                .iter()
                .filter(|a| a.op.eligible(app) && self.usable() && a.manual())
                .count());
        }
        out
    }
}

impl Hub {
    pub(super) fn destination(&self, offer: &str) -> Result<(String, Vec<String>)> {
        let (app, kinds): (String, String) = self
            .db
            .query_row(
                "SELECT app,kinds FROM offers WHERE id=? AND state='open' AND expires>?",
                params![offer, now()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(Error("LEASE_EXPIRED"))?;
        Ok((app, serde_json::from_str(&kinds)?))
    }

    fn queue_media(&mut self, offer: &str, account: &str, action: &Action) -> Result<Reply> {
        let (app, kinds) = self.destination(offer)?;
        let op = action.op;
        if !kinds.iter().any(|k| k == op.kind) || !op.eligible(&app) {
            return Err(DENIED);
        }
        let (cn, epoch) = self.grant(&app, op)?;
        let pid = id();
        let intent = id();
        // No prompts, credentials, URLs or raw MCP responses in the ledger.
        self.plans.insert(
            pid.clone(),
            Plan {
                cn,
                epoch,
                op,
                app: app.clone(),
                args: json!({"source":account,"tool":action.name}),
                intent: intent.clone(),
                until: Instant::now() + Duration::from_secs(30),
            },
        );
        let consent = if self.agent.automatic(offer) {
            Ok(())
        } else {
            self.consent(&pid, "once")
        };
        let r = consent
            .and_then(|_| self.commit(&app, &json!({"planId":pid,"intentId":intent}), Some(offer)));
        self.plans.remove(&pid);
        r
    }
}
impl DirectorySession {
    pub(super) fn actions(&self, db: Db, p: &Value) -> Result<Value> {
        keys(p, &["id"])?;
        let hub = db.lock().map_err(|_| OFFLINE)?;
        let (app, kinds) = hub.destination(field(p, "id")?)?;
        if hub.agent.automatic(field(p, "id")?) {
            return Ok(json!({"actions":[]}));
        }
        let proposal = hub.agent.pending.get(field(p, "id")?);
        let granted: Vec<_> = catalog::DELIVERIES
            .iter()
            .filter(|o| {
                o.eligible(&app) && kinds.iter().any(|k| k == o.kind) && hub.grant(&app, o).is_ok()
            })
            .map(|o| o.kind)
            .collect();
        let mut actions = vec![];
        let mut bytes = 0;
        if hub.online() {
            for (key, a) in self.accounts.iter().filter(|(_, a)| a.usable()) {
                for t in a
                    .directory
                    .actions
                    .iter()
                    .filter(|t| granted.contains(&t.op.kind))
                {
                    if proposal.is_none() && !t.manual() {
                        continue;
                    }
                    if let Some(draft) = proposal {
                        if draft.account != *key
                            || draft.token != t.token
                            || hub.grant(&app, t.op)?.1 != draft.epoch
                        {
                            continue;
                        }
                    }
                    let mut row = json!({"account":key,"token":t.token,"name":t.name,"kind":t.op.kind,"fields":t.fields,"declared":t.declared,"program":a.config.program.as_ref().map(|v|json!({"path":v.path,"args":v.args,"digest":v.digest}))});
                    let approval = a.config.approval(t);
                    approval.annotate(&mut row);
                    row["step"] = json!(t.step().name());
                    row["verified"] = json!(hub.verified(key, &app, t)?);
                    if t.structured() {
                        row["structured"] = json!(true);
                        row["schemaText"] = json!(serde_json::to_string_pretty(
                            &t.describe(approval)["inputSchema"]
                        )?);
                    }
                    if t.video_quote {
                        row["videoQuote"] = json!(true);
                    } else if t.estimate_only() {
                        row["estimateOnly"] = json!(true);
                    }
                    if let Some(draft) = proposal {
                        if t.estimate_only() {
                            if let Some(q) = hub
                                .agent
                                .quotes
                                .get(field(p, "id")?)
                                .filter(|q| q.valid() && matches!(q.result, Some(Ok(_))))
                            {
                                row["reviewEstimate"] = q.summary(true);
                            }
                        }
                        if t.structured() {
                            row["proposalText"] = json!(serde_json::to_string_pretty(&draft.args)?);
                        }
                        let mut entries = json!({});
                        for (k, v) in draft.args.as_object().ok_or(BAD)? {
                            entries[k] = json!(v
                                .as_str()
                                .map(String::from)
                                .unwrap_or_else(|| v.to_string()));
                        }
                        row["agentEntries"] = entries;
                    }
                    bytes += serde_json::to_vec(&row)?.len() + 1;
                    if bytes > 900_000 {
                        return Err(Error("QUOTA_EXCEEDED"));
                    }
                    actions.push(row);
                }
            }
        }
        Ok(json!({"actions":actions}))
    }
    pub(super) fn create(&self, db: Db, p: &Value) -> Result<Value> {
        keys(
            p,
            &[
                "id",
                "account",
                "token",
                "args",
                "consent",
                "programDigest",
                "approvalId",
                "priceKind",
            ],
        )?;
        if p["consent"] != "once" {
            return Err(DENIED);
        }
        self.start_action(db, p, false)
    }
    // Internal only. No RPC accepts an approval mode from an editor.
    pub(super) fn start_read(&self, db: Db, p: &Value) -> Result<Value> {
        self.start_action(db, p, true)
    }
    fn start_action(&self, db: Db, p: &Value, automatic: bool) -> Result<Value> {
        let account = field(p, "account")?;
        let a = self
            .accounts
            .get(account)
            .filter(|a| a.usable())
            .ok_or(MISSING)?;
        if let Some(program) = a.config.program.as_ref() {
            if p["programDigest"] != program.digest {
                return Err(Error("LOCAL_APPROVAL"));
            }
        }
        let action = a
            .directory
            .actions
            .iter()
            .find(|t| p["token"] == t.token)
            .ok_or(STALE)?
            .clone();
        action.validate(&p["args"])?;
        let args = p["args"].clone();
        let config = a.config.clone();
        let mut hub = db.lock().map_err(|_| OFFLINE)?;
        let offer = field(p, "id")?;
        if automatic != hub.agent.automatic(offer)
            || (automatic
                && (a.config.approval(&action) != gateway::Approval::Automatic
                    || !hub.agent.active(&action.token)))
        {
            return Err(DENIED);
        }
        let planned = action.video_quote
            && hub
                .db
                .prepare("SELECT 1 FROM agent_steps WHERE offer=? AND plan IS NOT NULL")?
                .exists([offer])?;
        let slots = hub.media_jobs.clone();
        // Individual calls still report busy immediately. A reviewed plan
        // can wait for capacity without asking the manager to resubmit.
        let permit = if planned {
            None
        } else {
            Some(
                slots
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| Error("CONNECTION_BUSY"))?,
            )
        };
        if let Some(revision) = &a.revision {
            if !hub
                .db
                .prepare("SELECT 1 FROM remembered_servers WHERE id=? AND revision=?")?
                .exists(params![account, revision])?
            {
                return Err(MISSING);
            }
        }
        if let Some(proposal) = hub.agent.pending.get(offer) {
            let (app, _) = hub.destination(offer)?;
            if proposal.account != account
                || proposal.token != action.token
                || proposal.args != args
                || hub.grant(&app, action.op)?.1 != proposal.epoch
            {
                return Err(DENIED);
            }
        }
        let scope = hub.agent.pending.get(offer).map(|d| gateway::Scope {
            app: String::new(),
            ctx: d.context.clone(),
            account: account.into(),
            kind: action.op.kind,
            epoch: d.epoch,
            fingerprint: action.fingerprint(),
        });
        let receipt_key = if a.revision.is_some() {
            self.saved.key.clone()
        } else {
            None
        };
        let mut scope = scope;
        if let Some(s) = scope.as_mut() {
            s.app = hub.destination(offer)?.0.clone();
        }
        if scope.is_none() && !action.manual() {
            return Err(DENIED);
        }
        let deadline = hub.agent.quotes.get(offer).map(|q| q.expires);
        let approved = if action.priced() {
            Some(
                hub.agent
                    .quotes
                    .get(offer)
                    .ok_or(Error("QUOTE_REQUIRED"))?
                    .approved(p, hub.grant(&hub.destination(offer)?.0, action.op)?.1)?,
            )
        } else {
            None
        };
        let args = if approved.is_some() {
            args
        } else if let Some(s) = &scope {
            hub.agent.cache.resolve(&hub, s, &action, &args)?
        } else if let Some(c) = &action.contract {
            if !c.bindings.is_empty() {
                return Err(DENIED);
            }
            c.finalize(args)?
        } else {
            args
        };
        let offer = offer.to_owned();
        let reply = hub.queue_media(&offer, account, &action)?;
        hub.agent.quotes.remove(&offer);
        hub.agent.pending.remove(&offer);
        let work = reply.work.ok_or(DENIED)?;

        if permit.is_some() {
            if let Err(error) = hub.dispatch(&work) {
                let _ = hub.fail_local(&work);
                return Err(error);
            }
        }
        drop(hub);
        tokio::spawn(async move {
            let _permit = if let Some(slot) = permit {
                slot
            } else {
                let wait = deadline.unwrap_or(0).saturating_sub(now()).max(0) as u64;
                let slot = timeout(Duration::from_millis(wait), slots.acquire_owned()).await;
                let Ok(mut hub) = db.lock() else { return };
                if hub.dispatch(&work).is_err() {
                    let _ = hub.fail_local(&work);
                    return;
                }
                let Ok(Ok(slot)) = slot else {
                    let _ = hub.finish(&work, Err(Error("QUOTE_EXPIRED")));
                    return;
                };
                slot
            };
            let guard = || {
                db.lock().is_ok_and(|h| {
                    h.permitted(&work) && (!automatic || h.agent.active(&action.token))
                })
            };
            let invoke = async {
                let policy = Policy(db.clone());
                let mut transport = if let Some(program) = config.program {
                    Transport::Program(Box::new(local::Local::launch(program, &policy).await?))
                } else {
                    let url = config.endpoint.ok_or(MISSING)?;
                    Transport::Web(Box::new(
                        Http::new(url, config.local, config.credential, policy.clone()).await?,
                    ))
                };
                transport
                    .invoke(config.profile.id, &action, args, approved, &guard)
                    .await
            };
            let mut submission_error = None;
            let mut projected = None;
            let run = async {
                let response = timeout(
                    Duration::from_secs(if action.video_quote { 900 } else { 215 }),
                    invoke,
                )
                .await
                .map_err(|_| Error("OUTCOME_UNKNOWN"))??;
                if !guard() {
                    return Err(DENIED);
                }
                if action.video_quote && response["isError"] == true {
                    submission_error = Some(dreamina::submission_error(&response));
                    return Err(Error("DREAMINA_SUBMISSION_REJECTED"));
                }
                if !action.video_quote {
                    if let Some(data) = gateway::inspect(&response, action.step(), work.op.kind)? {
                        if scope.is_none() {
                            return Err(Error("OUTCOME_UNKNOWN"));
                        }
                        projected = Some(data);
                        return Ok(catalog::Product {
                            output: json!({"intermediate":true,"step":action.step().name()}),
                            media: None,
                        });
                    }
                }
                timeout(
                    Duration::from_secs(150),
                    media::product(&response, work.op.kind, config.local, Policy(db.clone())),
                )
                .await
                .map_err(|_| Error("RESULT_UNAVAILABLE"))?
                .map_err(|e| {
                    if e == DENIED || e == OFFLINE {
                        e
                    } else {
                        Error("RESULT_UNAVAILABLE")
                    }
                })
            };
            let result = tokio::select! {
                v=run=>v,
                _=async{while guard(){tokio::time::sleep(Duration::from_millis(250)).await;}}=>Err(DENIED)
            };
            if let Ok(mut hub) = db.lock() {
                let deliver = hub.permitted(&work) && result.is_ok();
                let until = projected
                    .as_ref()
                    .map(|out| out.until())
                    .unwrap_or_default();
                // If vault protection is unavailable, retain the reference in
                // memory only. Never persist an unprotected fallback.
                let sealed = match (&scope, &projected, &receipt_key) {
                    (Some(s), Some(out), Some(key)) => {
                        out.seal(s, &offer, until, key).ok().flatten()
                    }
                    _ => None,
                };
                let receipt = sealed
                    .as_deref()
                    .map(|bytes| (offer.as_str(), bytes, until));
                if hub
                    .finish_report(&work, result, submission_error, receipt)
                    .is_err()
                {
                    let _ = hub.fail_local(&work);
                } else if deliver {
                    if let (Some(s), Some(out)) = (scope, projected) {
                        hub.agent.cache.insert(offer, s, out, until);
                    }
                }
            }
        });
        Ok(reply.value)
    }
}

impl Action {
    pub(super) fn matches(&self, other: &Self) -> bool {
        self.name == other.name
            && self.op.kind == other.op.kind
            && self.schema == other.schema
            && self.estimate_only() == other.estimate_only()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declaration_beats_generic_name_and_job_receipts_are_not_media() {
        let mut tool = json!({"name":"generate_image","inputSchema":{"type":"object","properties":{"prompt":{"type":"string"}}},"outputSchema":{"contentMediaType":"image/svg+xml"}});
        assert_eq!(Action::discover(&tool)[0].op.apps, &["vektor"]);
        tool["outputSchema"] = json!({"type":"object","properties":{"jobId":{"type":"string"},"status":{"type":"string"}}});
        assert!(Action::discover(&tool).is_empty());
    }
    #[test]
    fn soundtrack_options_do_not_turn_video_into_audio() {
        let mut tool = json!({"name":"generate_video","inputSchema":{"type":"object","required":["prompt"],"properties":{"prompt":{"type":"string"},"audio_format":{"type":"string","enum":["mp3","wav"]},"region":{"type":"string","x-mcp-header":"Region"}}}});
        for with_format in [false, true] {
            if with_format {
                tool["inputSchema"]["properties"]["output_format"] =
                    json!({"type":"string","enum":["mp4"]});
            }
            let actions = Action::discover(&tool);
            assert_eq!(actions.len(), 1);
            assert_eq!(actions[0].op.apps, &["ovp"]);
            assert!(actions[0]
                .fields
                .iter()
                .all(|f| f["name"] != "audio_format" && f["name"] != "region"));
        }
        for required in ["audio_format", "region"] {
            tool["inputSchema"]["required"] = json!(["prompt", required]);
            assert!(Action::discover(&tool).is_empty());
        }
    }
    #[test]
    fn nullable_type_arrays_keep_scalar_constraints_and_skip_ambiguous_inputs() {
        let mut tool = json!({"name":"generate_video","inputSchema":{"type":"object",
        "required":["prompt","durationSeconds"],"properties":{
            "prompt":{"type":["string","null"]},
            "durationSeconds":{"type":["null","integer"]},
            "output_format":{"type":["string","null"],"enum":[null,"mp4","mp3"]},
            "mixed":{"type":["integer","string","null"]},
            "nested":{"type":["object","null"]},
            "header":{"type":["string","null"],"x-mcp-header":"X-Request"}
        }}});
        let actions = Action::discover(&tool);
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        assert_eq!(action.fields.len(), 3);
        let mut args = json!({"prompt":"ink","durationSeconds":3,"output_format":"mp4"});
        assert!(action.validate(&args).is_ok());
        for (key, value) in [
            ("durationSeconds", json!(3.5)),
            ("prompt", Value::Null),
            ("output_format", json!("mp3")),
            ("mixed", json!("x")),
        ] {
            let mut bad = args.clone();
            bad[key] = value;
            assert!(action.validate(&bad).is_err());
        }
        args.as_object_mut().unwrap().remove("prompt");
        assert!(action.validate(&args).is_err());
        tool["inputSchema"]["required"] = json!(["mixed"]);
        assert!(Action::discover(&tool).is_empty());
    }
    #[test]
    fn nullable_format_is_bound_to_the_selected_delivery() {
        let mut tool = json!({"name":"generate_video","inputSchema":{"type":"object","required":["prompt"],"properties":{"prompt":{"type":"string"},"output_format":{"anyOf":[{"type":"string","enum":["mp4","mp3"]},{"type":"null"}],"default":null}}}});
        let actions = Action::discover(&tool);
        assert_eq!(actions.len(), 1);
        assert!(actions[0]
            .validate(&json!({"prompt":"x","output_format":"mp3"}))
            .is_err());
        assert!(actions[0]
            .validate(&json!({"prompt":"x","output_format":"mp4"}))
            .is_ok());
        tool["name"] = json!("generate_media");
        assert_eq!(Action::discover(&tool).len(), 2);
        tool["inputSchema"]["properties"]["output_format"]["anyOf"][0]["x-mcp-header"] =
            json!("Mode");
        assert!(Action::discover(&tool).is_empty());
    }
    #[test]
    fn generic_generator_never_exposes_the_wrong_output_mode() {
        let tool = json!({"name":"generate_media","inputSchema":{"type":"object","properties":{"prompt":{"type":"string"},"output_type":{"type":"string","enum":["video","audio","image","vector","text"]}}}});
        let actions = Action::discover(&tool);
        assert_eq!(actions.len(), 4);
        let audio = actions.iter().find(|a| a.op.eligible("audacity")).unwrap();
        assert!(audio.validate(&json!({"output_type":"video"})).is_err());
        assert!(audio.validate(&json!({"prompt":"missing output"})).is_err());
        assert!(audio.validate(&json!({"output_type":"audio"})).is_ok());
        assert!(actions
            .iter()
            .filter(|a| a.op.eligible("vektor"))
            .all(|a| a.op.kind == "svg.v1"));
    }
    #[test]
    fn mixed_provider_routes_by_output_not_input_or_vendor() {
        for (name, expected) in [
            ("creative_generate_speech", vec!["audacity", "ovp"]),
            ("audio-create", vec!["audacity", "ovp"]),
            ("textToVideo", vec!["ovp"]),
            ("image_to_video", vec!["ovp"]),
            ("video_to_audio", vec!["audacity", "ovp"]),
            ("create_svg", vec!["vektor"]),
            ("generate_image", vec!["chroma", "ovp"]),
            ("list_audio", vec![]),
            ("create_voice_clone", vec![]),
            ("delete_video", vec![]),
            ("generate_video_thumbnail", vec![]),
            ("generate_image_prompt", vec![]),
            ("attach_image_to_video", vec![]),
            ("create_image_and_audio", vec![]),
            ("speech_to_text", vec![]),
            ("search_models", vec![]),
        ] {
            let action = Action::discover(
                &json!({"name":name,"inputSchema":{"type":"object","required":["prompt"],"properties":{"prompt":{"type":"string"}}}}),
            );
            assert_eq!(
                action.first().map(|a| a.op.apps).unwrap_or_default(),
                expected,
                "{name}"
            );
        }
        assert!(catalog::cards("ovp")
            .iter()
            .any(|c| c["id"] == "dreamina.remote"));
        assert!(catalog::cards("vektor")
            .iter()
            .all(|c| c["category"] != "audio"));
        assert!(catalog::cards("audacity")
            .iter()
            .all(|c| c["id"] != "dreamina.remote"));
    }
}
