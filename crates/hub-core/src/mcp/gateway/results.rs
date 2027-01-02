//! Bounded, data-only projection of intermediate results. Actual provider
//! identifiers stay here. References cannot cross an account or document.
use super::*;
const GONE: Error = Error("REFERENCE_EXPIRED");
const MAX_ITEMS: usize = 128;
const TTL: i64 = 30 * 60_000;
const REFERENCE_TTL: i64 = 24 * 60 * 60_000;
fn normalized(k: &str) -> String {
    k.to_ascii_lowercase().replace(['_', '-'], "")
}
pub(in crate::mcp) fn ref_key(k: &str) -> Option<&'static str> {
    Some(match normalized(k).trim_end_matches('s') {
        "jobid" | "job" => "job",
        "operationid" | "operationref" => "operation",
        "resourceid" | "resource" => "resource",
        "taskid" | "task" => "task",
        "artifactid" | "assetid" | "outputid" | "resultid" | "fileid" => "asset",
        "requestid" | "clientrequestid" => "request",
        "submitid" => "submit",
        "predictionid" => "prediction",
        "generationid" | "renderid" => "generation",
        "projectid" | "canvasid" => "project",
        "nodeid" => "node",
        "draftid" => "draft",
        "sessionid" => "session",
        "flowid" => "flow",
        "planid" => "plan",
        "quoteid" => "quote",
        _ => return None,
    })
}
pub(super) fn visible(key: &str) -> bool {
    matches!(
        normalized(key).as_str(),
        "items"
            | "results"
            | "operations"
            | "jobs"
            | "resources"
            | "outputs"
            | "models"
            | "voices"
            | "options"
            | "choices"
            | "modelsupported"
            | "model"
            | "modelid"
            | "modelname"
            | "nodetype"
            | "parameters"
            | "numbertype"
            | "minvalue"
            | "maxvalue"
            | "promptmaxlength"
            | "allcompleted"
            | "hasfailures"
            | "pollafterseconds"
            | "voice"
            | "voiceid"
            | "name"
            | "displayname"
            | "languages"
            | "id"
            | "format"
            | "formats"
            | "supportedformats"
            | "outputformat"
            | "resolution"
            | "resolutions"
            | "ratios"
            | "ratio"
            | "supportedresolutions"
            | "duration"
            | "durations"
            | "durationseconds"
            | "minduration"
            | "maxduration"
            | "flags"
            | "flag"
            | "values"
            | "required"
            | "min"
            | "max"
            | "step"
            | "minlength"
            | "maxlength"
            | "mode"
            | "modes"
            | "type"
            | "kind"
            | "status"
            | "state"
            | "generationstate"
            | "progress"
            | "percent"
            | "percentage"
            | "done"
            | "ready"
            | "completed"
            | "retryafter"
            | "retryafterseconds"
            | "hasmore"
            | "count"
            | "outputcount"
            | "quotedcredits"
            | "totalmaxcredits"
            | "maxcredits"
            | "credits"
            | "cost"
            | "currency"
            | "unit"
            | "price"
            | "quote"
            | "confirmationrequired"
            | "code"
            | "retryable"
            | "styles"
            | "presets"
            | "capabilities"
            | "engines"
    )
}
fn identifier(v: &Value) -> bool {
    v.is_u64()
        || v.as_str().is_some_and(|s| {
            !s.is_empty()
                && s.len() <= 160
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
        })
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(in crate::mcp) struct Output {
    data: Value,
    refs: BTreeMap<String, (String, Value)>,
}
impl Output {
    fn project(
        &mut self,
        v: &Value,
        key: &str,
        step: Step,
        depth: u8,
        left: &mut usize,
    ) -> Option<Value> {
        if depth > 6 || *left == 0 {
            return None;
        }
        *left -= 1;
        if let Some(a) = v.as_array() {
            let array: Vec<_> = a
                .iter()
                .take(64)
                .filter_map(|x| self.project(x, key, step, depth + 1, left))
                .collect();
            return Some(Value::Array(array));
        }
        if let Some(o) = v.as_object() {
            let mut out = json!({});
            for (k, val) in o.iter().take(96) {
                if k.len() > 48
                    || !k
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                {
                    continue;
                }
                if k == "id" && step != Step::Catalog {
                    let field = match normalized(key).trim_end_matches('s') {
                        "task" => "taskId",
                        "operation" => "operationId",
                        "resource" => "resourceId",
                        "prediction" => "predictionId",
                        "job" => "jobId",
                        "output" => "outputId",
                        _ => continue,
                    };
                    if let Some(x) = self.project(val, field, step, depth + 1, left) {
                        out[field] = x
                    }
                } else if k == "data" && val.is_object() && depth == 0 {
                    if let Some(x) = self.project(val, "", step, depth + 1, left) {
                        out["result"] = x
                    }
                } else if (visible(k) || ref_key(k).is_some())
                    && !matches!(normalized(k).as_str(),"name"|"displayname"|"voice"|"id" if step!=Step::Catalog)
                {
                    if let Some(x) = self.project(val, k, step, depth + 1, left) {
                        out[k] = x
                    }
                }
            }
            return (!out.as_object()?.is_empty()).then_some(out);
        }
        if let Some(class) = ref_key(key) {
            if self.refs.len() >= 64 || !identifier(v) {
                return None;
            }
            let handle = format!("ref_{}", id());
            self.refs
                .insert(handle.clone(), (class.to_owned(), v.clone()));
            return Some(json!(handle));
        }
        let k = normalized(key);
        if matches!(
            k.as_str(),
            "items" | "results" | "outputs" | "operations" | "jobs" | "resources"
        ) {
            return None;
        }
        if step != Step::Catalog && v.is_string() {
            let value = v.as_str()?.to_ascii_lowercase();
            let safe = match k.as_str() {
                "status" | "state" | "generationstate" => phase(&value).is_some(),
                "currency" | "unit" => matches!(
                    value.as_str(),
                    "usd" | "eur" | "gbp" | "credit" | "credits" | "seconds" | "characters"
                ),
                _ => false,
            };
            return safe.then_some(json!(value));
        }
        if v.is_boolean() || v.is_number() {
            return Some(v.clone());
        }
        let s = v.as_str()?;
        if !matches!(
            k.as_str(),
            "name"
                | "displayname"
                | "id"
                | "voiceid"
                | "modelid"
                | "modelname"
                | "nodetype"
                | "numbertype"
                | "model"
                | "models"
                | "voice"
                | "voices"
                | "mode"
                | "modes"
                | "resolution"
                | "resolutions"
                | "ratios"
                | "ratio"
                | "formats"
                | "format"
                | "supportedformats"
                | "supportedresolutions"
                | "outputformat"
                | "languages"
                | "kind"
                | "type"
                | "flag"
                | "values"
                | "choices"
                | "styles"
                | "presets"
                | "engines"
                | "options"
        ) {
            return None;
        }
        if s.split_whitespace().count() > 5
            || s.is_empty()
            || s.len() > 96
            || s.contains("..")
            || s.starts_with('/')
            || s.contains("://")
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_ .-+:".contains(&b))
            || s.to_ascii_lowercase().starts_with("bearer ")
            || ["sk-", "sk_", "ghp_", "xoxb-", "eyJ"]
                .iter()
                .any(|p| s.starts_with(p))
        {
            return None;
        }
        Some(v.clone())
    }
}
pub(in crate::mcp) fn body(v: &Value) -> Option<Value> {
    if v["structuredContent"].is_object() {
        return Some(v["structuredContent"].clone());
    }
    let mut entries = v["content"]
        .as_array()?
        .iter()
        .filter_map(|c| c["text"].as_str())
        .filter(|t| t.len() <= 131072)
        .filter_map(|t| hub_client::wire::parse(t.as_bytes()).ok())
        .filter(Value::is_object);
    let body = entries.next()?;
    entries.next().is_none().then_some(body)
}
#[derive(PartialEq)]
enum Phase {
    Pending,
    Complete,
    Stopped,
}
fn phase(s: &str) -> Option<Phase> {
    Some(match s {
        "submitted" | "accepted" | "queued" | "waiting" | "pending" | "processing"
        | "in_progress" | "running" | "rendering" => Phase::Pending,
        "completed" | "complete" | "ready" | "finished" | "done" | "success" | "succeeded" => {
            Phase::Complete
        }
        "failed" | "rejected" | "cancelled" | "canceled" | "expired" | "error" | "unknown" => {
            Phase::Stopped
        }
        _ => return None,
    })
}
// Only media associated with a completed or stateless result can be final.
// Unknown, pending or failed states in recognized envelopes veto a preview.
fn unfinished(v: &Value, depth: u8, left: &mut usize) -> bool {
    if *left == 0 || depth > 8 {
        return true;
    }
    *left -= 1;
    if let Some(list) = v.as_array() {
        return list.iter().any(|n| unfinished(n, depth + 1, left));
    }
    v.as_object().is_some_and(|obj| {
        obj.iter().any(|(k, n)| match normalized(k).as_str() {
            "allcompleted" => n != true,
            "hasfailures" => n != false,
            "status" if n.is_null() && v["all_completed"] == true => false,
            "status" | "state" | "generationstate" => n
                .as_str()
                .is_none_or(|s| phase(&s.to_ascii_lowercase()) != Some(Phase::Complete)),
            "data" | "result" | "results" | "operations" | "operation" | "statuses" | "tasks"
            | "task" | "prediction" | "job" | "jobs" | "output" | "outputs" | "resources"
            | "resource" | "items" => unfinished(n, depth + 1, left),
            _ => false,
        })
    })
}
pub(in crate::mcp) fn inspect(v: &Value, step: Step, kind: &str) -> Result<Option<Output>> {
    if v["isError"] == true {
        return Err(Error("PROVIDER_ERROR"));
    }
    let Some(root) = body(v) else {
        if matches!(step, Step::Generate | Step::Status | Step::Collect)
            && media::has_candidates(v, kind)
        {
            return Ok(None);
        }
        return Err(if step == Step::Generate {
            Error("OUTCOME_UNKNOWN")
        } else {
            Error("UNSUPPORTED_OUTPUT")
        });
    };
    if root["ok"] == false || !root["error"].is_null() || root["has_failures"] == true {
        return Err(Error("PROVIDER_ERROR"));
    }
    let mut out = Output::default();
    let data = out.project(&root, "", step, 0, &mut 512);
    if matches!(step, Step::Generate | Step::Status | Step::Collect)
        && !unfinished(&root, 0, &mut 512)
    {
        // A generic dashboard link on a job receipt is not an artifact.
        let candidate = if out.refs.is_empty() {
            media::has_candidates(v, kind)
        } else {
            media::has_artifact(v, kind)
        };
        if candidate {
            return Ok(None);
        }
    }
    if step == Step::Generate && out.refs.is_empty() {
        return Err(Error("OUTCOME_UNKNOWN"));
    }
    out.data = data.ok_or(Error("UNSUPPORTED_OUTPUT"))?;
    if serde_json::to_vec(&out.data)?.len() > 32768 {
        return Err(Error("QUOTA_EXCEEDED"));
    }
    Ok(Some(out))
}

#[derive(serde::Serialize)]
pub(in crate::mcp) struct Scope {
    pub app: String,
    pub ctx: String,
    pub account: String,
    pub kind: &'static str,
    pub epoch: i64,
    pub fingerprint: String,
}
impl Scope {
    fn binding(&self, offer: &str, until: i64) -> Result<ring::aead::Aad<String>> {
        Ok(ring::aead::Aad::from(serde_json::to_string(&(
            "workflow-receipt-v1",
            offer,
            until,
            self,
        ))?))
    }
}
impl Output {
    pub(in crate::mcp) fn until(&self) -> i64 {
        now()
            + if self.refs.is_empty() {
                TTL
            } else {
                REFERENCE_TTL
            }
    }
    pub(in crate::mcp) fn seal(
        &self,
        scope: &Scope,
        offer: &str,
        until: i64,
        key: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        if self.refs.is_empty() {
            return Ok(None);
        }
        saved::protect(key, scope.binding(offer, until)?, self).map(Some)
    }
}
struct Entry {
    scope: Scope,
    until: i64,
    out: Output,
}
#[derive(Default)]
pub(in crate::mcp) struct Cache(BTreeMap<String, Entry>);
impl Cache {
    pub(in crate::mcp) fn expire(&mut self) {
        self.0.retain(|_, e| e.until > now())
    }
    pub(in crate::mcp) fn forget(&mut self, account: &str) {
        self.0.retain(|_, e| e.scope.account != account)
    }
    // The authenticated manager already unlocked the credential vault and
    // re-established the account. Restore only completed, unexpired receipts.
    pub(in crate::mcp) fn restore(
        &mut self,
        db: &rusqlite::Connection,
        account: &str,
        key: &[u8],
    ) -> Result<()> {
        let mut stmt=db.prepare("SELECT r.offer,r.expires,r.sealed,a.app,a.context,t.kind,t.fingerprint,j.permission_epoch
            FROM agent_receipts r JOIN agent_steps t ON t.offer=r.offer AND t.account=r.account
            JOIN agent_requests a ON a.offer=r.offer JOIN offers o ON o.id=r.offer AND o.app=a.app
            JOIN jobs j ON j.id=o.job AND j.app=a.app JOIN remembered_servers s ON s.id=r.account
            WHERE r.account=? AND r.expires>? AND o.state='accepted' ORDER BY r.rowid LIMIT 128")?;
        let mut rows = stmt.query(rusqlite::params![account, now()])?;
        while let Some(row) = rows.next()? {
            let offer: String = row.get(0)?;
            if self.0.contains_key(&offer) {
                continue;
            }
            let until = row.get(1)?;
            let kind: String = row.get(5)?;
            let Some(op) = catalog::DELIVERIES.iter().find(|o| o.kind == kind) else {
                continue;
            };
            let scope = Scope {
                app: row.get(3)?,
                ctx: row.get(4)?,
                account: account.to_owned(),
                kind: op.kind,
                fingerprint: row.get(6)?,
                epoch: row.get(7)?,
            };
            let Ok(output) = saved::unprotect(key, scope.binding(&offer, until)?, row.get(2)?)
            else {
                continue;
            };
            self.insert(offer, scope, output, until);
        }
        Ok(())
    }
    pub(in crate::mcp) fn insert(&mut self, offer: String, scope: Scope, out: Output, until: i64) {
        self.expire();
        if self.0.len() >= MAX_ITEMS {
            if let Some(k) = self
                .0
                .iter()
                .min_by_key(|(_, v)| v.until)
                .map(|(k, _)| k.clone())
            {
                self.0.remove(&k);
            }
        }
        self.0.insert(offer, Entry { scope, out, until });
    }
    pub(in crate::mcp) fn read(&self, h: &Hub, offer: &str) -> Result<Value> {
        let e = self.0.get(offer).ok_or(GONE)?;
        let op = catalog::DELIVERIES
            .iter()
            .find(|o| o.kind == e.scope.kind)
            .ok_or(GONE)?;
        if e.until <= now()
            || !h.online()
            || !h.agent.source_active(&e.scope)
            || h.grant(&e.scope.app, op)?.1 != e.scope.epoch
        {
            return Err(GONE);
        }
        Ok(e.out.data.clone())
    }
    pub(in crate::mcp) fn resolve(
        &self,
        h: &Hub,
        scope: &Scope,
        action: &Action,
        args: &Value,
    ) -> Result<Value> {
        let Some(contract) = &action.contract else {
            return Ok(args.clone());
        };
        let mut found = false;
        let mut result = args.clone();
        for (key, expected) in &contract.bindings {
            let Some(v) = result.get_mut(key) else {
                continue;
            };
            let values = match v {
                Value::Array(a) => a.as_mut_slice(),
                single => std::slice::from_mut(single),
            };
            for value in values {
                let handle = value.as_str().ok_or(GONE)?;
                let (e, (class, raw)) = self
                    .0
                    .values()
                    .find_map(|e| e.out.refs.get(handle).map(|r| (e, r)))
                    .ok_or(GONE)?;
                let s = &e.scope;
                if e.until <= now()
                    || s.ctx != scope.ctx
                    || s.app != scope.app
                    || s.kind != scope.kind
                    || s.epoch != scope.epoch
                    || s.account != scope.account
                    || !h.agent.source_active(s)
                    || class != *expected
                {
                    return Err(GONE);
                }
                *value = raw.clone();
                found = true;
            }
        }
        if matches!(contract.step, Step::Status | Step::Collect) && !found {
            return Err(GONE);
        }
        contract.finalize(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receipts_are_retained_and_untrusted_text_is_dropped() {
        let v = json!({"structuredContent":{"task":{"id":"secret"},"images":[],"status":"queued","url":"https://example.org/console"}});
        let out = inspect(&v, Step::Generate, "image.png.v1")
            .unwrap()
            .unwrap();
        assert_eq!(out.refs.len(), 1);
        assert!(out.data["task"]["taskId"]
            .as_str()
            .unwrap()
            .starts_with("ref_"));
        assert!(!out.data.to_string().contains("secret"));
        let bad = json!({"structuredContent":{"images":[],"status":"submitted"}});
        assert!(matches!(
            inspect(&bad, Step::Generate, "image.png.v1"),
            Err(Error("OUTCOME_UNKNOWN"))
        ));
        for step in [
            Step::Generate,
            Step::Catalog,
            Step::Status,
            Step::Quote,
            Step::Setup,
        ] {
            let payload = json!({"structuredContent":{"jobId":"canary","outputs":["canary"],"results":["canary"],"status":"read canary","state":"read canary","unit":"canary","code":"canary"}});
            let out = inspect(&payload, step, "image.png.v1").unwrap().unwrap();
            assert!(
                !out.data.to_string().contains("canary"),
                "{:?} {}",
                step,
                out.data
            );
        }
    }
    #[test]
    fn flow_receipts_keep_ids_private_and_accept_only_completed_typed_downloads() {
        let mut reply = json!({"structuredContent":{"flow_id":"private-1","session_ids":["private-2"],
            "all_completed":false,"has_failures":false, "poll_after_seconds":3,
            "generation_links":[{"kind":"audio","download_url":"https://example.org/result?signature=private-3"}]}});
        let receipt = inspect(&reply, Step::Generate, "audio.wav.v1")
            .unwrap()
            .unwrap();
        assert_eq!(receipt.refs.len(), 2);
        assert_eq!(receipt.data["poll_after_seconds"], 3);
        assert!(!receipt.data.to_string().contains("private"));
        reply["structuredContent"]["all_completed"] = json!(true);
        assert!(inspect(&reply, Step::Status, "audio.wav.v1")
            .unwrap()
            .is_none());
        assert!(inspect(&reply, Step::Status, "video.mp4.v1")
            .unwrap()
            .is_some());
        reply["structuredContent"]["has_failures"] = json!(true);
        assert!(inspect(&reply, Step::Status, "audio.wav.v1").is_err());
    }
    #[test]
    fn pending_previews_and_prose_receipts_never_look_like_finished_media() {
        for state in [
            "waiting",
            "rendering",
            "queued",
            "pending",
            "in_progress",
            "failed",
        ] {
            for step in [Step::Generate, Step::Status, Step::Collect] {
                let mut data = json!({"jobId":"job-17","generationState":state,"video_url":"https://example.org/preview.mp4"});
                for _ in 0..2 {
                    let v = json!({"structuredContent":data});
                    let receipt = inspect(&v, step, "video.mp4.v1").unwrap().unwrap();
                    assert_eq!(receipt.refs.len(), 1);
                    data = json!({"data":data});
                }
            }
        }
        let v =
            json!({"structuredContent":{"jobId":"private","url":"https://example.org/dashboard"}});
        assert!(inspect(&v, Step::Generate, "video.mp4.v1")
            .unwrap()
            .is_some());
        let text = json!({"content":[{"type":"text","text":"Job queued: abc"}]});
        assert!(matches!(
            inspect(&text, Step::Generate, "video.mp4.v1"),
            Err(Error("OUTCOME_UNKNOWN"))
        ));
    }
    #[test]
    fn only_completed_status_media_goes_to_the_validator() {
        let mut v = json!({"structuredContent":{"status":"processing","image_url":"https://example.org/private.png"}});
        let out = inspect(&v, Step::Status, "image.png.v1").unwrap().unwrap();
        assert_eq!(out.data, json!({"status":"processing"}));
        v["structuredContent"]["status"] = json!("completed");
        assert!(inspect(&v, Step::Status, "image.png.v1").unwrap().is_none());
    }
}
