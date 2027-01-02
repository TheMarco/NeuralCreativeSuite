//! The reviewed Dreamina server returns a quote and a job receipt before it
//! returns media. Keep private identifiers and the price confirmation in Hub.
#[cfg(test)]
use super::pricing::Request;
use super::pricing::{Approved, Cost, Ready};
use super::*;
use creative::Action;
use sha2::{Digest, Sha256};
use uuid::Uuid;
const DENIED: Error = Error("POLICY_DENIED");
const PRICE: Error = Error("UNVERIFIED_QUOTE");
const UNKNOWN: Error = Error("OUTCOME_UNKNOWN");
pub(super) const STEPS: [&str; 4] = [
    "create_canvas",
    "generate_video",
    "get_operation_statuses",
    "prepare_resource_download",
];

// A deliberately small one-output text-to-video form. Never accept IDs,
// references, quote flags, or a price from an agent.
pub(super) fn action(steps: &BTreeMap<String, Value>) -> Option<Action> {
    for (tool, keys) in STEPS.iter().zip([
        &["projectId", "name"][..],
        &[
            "projectId",
            "clientRequestId",
            "mode",
            "model",
            "prompt",
            "durationSeconds",
            "outputCount",
            "ratio",
            "resolution",
            "quoteOnly",
            "confirmedQuote",
            "planId",
        ],
        &[
            "projectId",
            "clientRequestIds",
            "submitIds",
            "waitForResult",
        ],
        &["projectId", "resourceId"],
    ]) {
        let input = steps.get(*tool)?;
        if input["type"] != "object"
            || keys.iter().any(|k| {
                let p = &input["properties"][k];
                !p.is_object() || p.get("x-mcp-header").is_some() || p.get("$ref").is_some()
            })
            || input["required"]
                .as_array()
                .is_some_and(|a| a.iter().any(|k| !keys.contains(&k.as_str().unwrap_or(""))))
        {
            return None;
        }
    }
    let props = &steps["generate_video"]["properties"];
    let ceiling = &props["confirmedQuote"]["type"];
    if steps["generate_video"]["required"]
        .as_array()
        .is_some_and(|a| a.iter().any(|k| k != "projectId" && k != "clientRequestId"))
        || ["projectId", "clientRequestId", "planId"]
            .iter()
            .any(|k| props[*k]["type"] != "string")
        || !(ceiling == "integer"
            || ceiling.as_array().is_some_and(|a| {
                a.iter().any(|t| t == "integer") && a.iter().all(|t| t == "integer" || t == "null")
            }))
        || props["quoteOnly"]["type"] != "boolean"
        || !props["mode"]["enum"].as_array()?.contains(&json!("t2v"))
    {
        return None;
    }
    let mut fields = json!({"mode":{"type":"string","enum":["t2v"]},"prompt":{"type":"string"},
        "model":{"type":"string"},"durationSeconds":{"type":"integer"},
        "resolution":{"type":"string","enum":["480p","720p","1080p","4k"]},
        "ratio":{"type":"string","enum":["16:9","9:16","1:1","4:3","3:4","21:9"]}});
    let required: Vec<_> = fields.as_object()?.keys().cloned().collect();
    for (key, rule) in fields.as_object_mut()? {
        if let Some(choices) = props[key]["enum"].as_array() {
            if let Some(ours) = rule["enum"].as_array_mut() {
                ours.retain(|v| choices.contains(v));
            }
        }
    }
    let mut a = Action::discover(
        &json!({"name":"generate_video","inputSchema":{"type":"object",
        "required":required,"properties":fields}}),
    )
    .pop()?;
    a.schema = Sha256::digest(serde_json::to_vec(steps).ok()?).into();
    a.video_quote = true;
    Some(a)
}
pub(super) fn check_settings(a: &Value) -> Result<()> {
    if !a["durationSeconds"]
        .as_u64()
        .is_some_and(|d| (1..=30).contains(&d))
        || !a["model"].as_str().is_some_and(|s| {
            s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
        || !a["prompt"]
            .as_str()
            .is_some_and(|s| s.chars().count() <= 4000)
    {
        return Err(BAD);
    }
    Ok(())
}

// A provider result can be structured MCP content or one JSON text block.
// Fail closed on ambiguity. No arbitrary text or URLs go to editor clients.
fn body(v: &Value) -> Result<Value> {
    let root = if v["structuredContent"].is_object() {
        v["structuredContent"].clone()
    } else {
        let mut texts = v["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["text"].as_str())
            .filter_map(|s| hub_client::wire::parse(s.as_bytes()).ok())
            .filter(Value::is_object);
        let body = texts.next().ok_or(Error("DREAMINA_RESPONSE"))?;
        if texts.next().is_some() {
            return Err(Error("DREAMINA_RESPONSE"));
        }
        body
    };
    Ok(root)
}

// Provider text can echo the shot, an account ID, or a signed URL. The
// ledger and agent receive only a numeric code and a known input name.
pub(super) fn submission_error(v: &Value) -> (Option<i32>, Option<&'static str>) {
    let Ok(root) = body(v) else {
        return (None, None);
    };
    let error = if root["error"].is_object() {
        &root["error"]
    } else {
        &root
    };
    let code = error["code"].as_i64().and_then(|c| i32::try_from(c).ok());
    let words = error["message"].as_str().unwrap_or_default();
    let known = [
        "confirmedQuote",
        "clientRequestId",
        "projectId",
        "planId",
        "nodeId",
        "model",
        "mode",
        "ratio",
        "resolution",
        "durationSeconds",
        "outputCount",
        "prompt",
        "quoteOnly",
    ];
    let field = known.into_iter().find(|k| {
        error["field"] == *k
            || words
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|word| word.eq_ignore_ascii_case(k))
    });
    (code, field)
}
fn payload(v: &Value) -> Result<Value> {
    let root = body(v)?;
    if v["isError"] == true || root["ok"] == false || !root["error"].is_null() {
        return Err(Error("PROVIDER_ERROR"));
    }
    Ok(if root["data"].is_object() {
        root["data"].clone()
    } else {
        root
    })
}
fn one(v: &Value) -> Result<&Value> {
    if let Some(items) = ["items", "operations", "statuses", "results"]
        .iter()
        .find_map(|k| v[k].as_array())
    {
        if items.len() != 1 {
            return Err(Error("DREAMINA_RESULT_COUNT"));
        }
        Ok(&items[0])
    } else {
        Ok(v)
    }
}
// A quoteOnly preview isn't a frozen plan. A preview may also replay a
// submitted or unresolved request, which must NEVER authorize a new render.
fn pricing(response: &Value, args: Value) -> Result<Ready> {
    let value = payload(response)?;
    match value["status"].as_str() {
        Some("quoted") => {}
        Some("submitted" | "unknown") => return Err(UNKNOWN),
        _ => return Err(PRICE),
    }
    if args["quoteOnly"] != true
        || args["outputCount"] != 1
        || ["nodeId", "planId", "confirmedQuote"]
            .iter()
            .any(|k| args.get(*k).is_some())
        || value["quoteOnly"] == false
    {
        return Err(PRICE);
    }
    let needs_confirmation = value["confirmationRequired"].as_bool().ok_or(PRICE)?;
    let credits = checked_credits(&value, &args)?;
    Ok(Ready {
        cost: Cost::Credits(credits),
        needs_confirmation,
        args,
    })
}

fn checked_credits(value: &Value, args: &Value) -> Result<u64> {
    let item = one(value)?;
    for key in ["clientRequestId", "projectId"] {
        if !args[key].as_str().is_some_and(identifier) || value[key] != args[key] {
            return Err(Error("QUOTE_MISMATCH"));
        }
    }
    let credits = value["quotedCredits"]
        .as_f64()
        .filter(|n| (0.0..=9_007_199_254_740_991.0).contains(n) && n.fract() == 0.0)
        .ok_or(PRICE)? as u64;
    // Reject contradictory totals or settings, even inside a second envelope.
    for q in [
        value,
        item,
        &value["quote"],
        &value["creditQuote"],
        &item["quote"],
        &value["creditConfirmation"],
    ] {
        if !q.is_object() {
            continue;
        }
        for key in [
            "quotedCredits",
            "totalMaxCredits",
            "minimumCreditCeiling",
            "requiredCredits",
            "totalCredits",
            "maxCredits",
        ] {
            if q.get(key)
                .is_some_and(|v| v.as_f64() != Some(credits as f64))
            {
                return Err(PRICE);
            }
        }
        if q["quote"].is_number() && q["quote"].as_f64() != Some(credits as f64)
            || q["items"].as_array().is_some_and(|a| {
                a.len() != 1
                    || a[0]
                        .get("maxCredits")
                        .is_some_and(|n| n.as_f64() != Some(credits as f64))
            })
            || q["consumptionSubject"]
                .get("kind")
                .is_some_and(|k| k != "personal")
        {
            return Err(PRICE);
        }
        for key in [
            "durationSeconds",
            "model",
            "ratio",
            "resolution",
            "outputCount",
            "projectId",
            "clientRequestId",
            "prompt",
            "mode",
        ] {
            if q.get(key).is_some_and(|v| v != &args[key]) {
                return Err(Error("QUOTE_MISMATCH"));
            }
        }
    }
    Ok(credits)
}

impl Approved {
    fn submission(&self, response: &Value) -> Result<Value> {
        let fresh = pricing(response, self.preview.args.clone())?;
        if fresh.cost != self.preview.cost
            || fresh.needs_confirmation != self.preview.needs_confirmation
        {
            return Err(Error("QUOTE_CHANGED"));
        }
        self.current()?;
        let mut args = fresh.args;
        args["quoteOnly"] = json!(false);
        Ok(args)
    }

    // Only a *non-preview* confirmation_required receipt can freeze a plan.
    // This is the same operation and approval. Never replay a submitted job.
    fn confirmation(&self, receipt: &Value) -> Result<Value> {
        if receipt["status"] != "confirmation_required"
            || receipt["quoteOnly"] == true
            || receipt["confirmationRequired"] == false
            || receipt["confirmable"] == false
        {
            return Err(PRICE);
        }
        let args = &self.preview.args;
        let credits = checked_credits(receipt, args)?;
        if Cost::Credits(credits) != self.preview.cost {
            return Err(Error("QUOTE_CHANGED"));
        }
        let plan = receipt["planId"]
            .as_str()
            .filter(|s| identifier(s))
            .ok_or(PRICE)?;
        self.current()?;
        // A frozen plan still validates the full generation form. Keep every
        // approved input, including the original canvas and idempotency key.
        // Never reconstruct the prompt from provider-supplied text.
        let mut confirm = args.clone();
        confirm["quoteOnly"] = json!(false);
        confirm["planId"] = json!(plan);
        confirm["confirmedQuote"] = json!(credits);
        Ok(confirm)
    }
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
impl Transport {
    async fn step(
        &mut self,
        revision: &str,
        tool: &str,
        args: Value,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Value> {
        if !guard() {
            return Err(DENIED);
        }
        self.rpc(
            revision,
            "tools/call",
            json!({"name":tool,"arguments":args}),
        )
        .await
    }
    pub(super) async fn price_video(
        &mut self,
        revision: &str,
        action: &Action,
        mut args: Value,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Ready> {
        let mut current = vec![];
        self.list("dreamina.remote", revision, &mut current).await?;
        if !current.iter().any(|t| action.matches(t)) {
            return Err(Error("SCHEMA_CHANGED"));
        }
        let project = Uuid::new_v4().to_string();
        let canvas = self
            .step(
                revision,
                "create_canvas",
                json!({"projectId":project,"name":"Neural Hub · Video"}),
                guard,
            )
            .await?;
        let receipt = payload(&canvas).map_err(|_| Error("CANVAS_FAILED"))?;
        if receipt["projectId"] != project && receipt["project"]["projectId"] != project {
            return Err(Error("CANVAS_MISMATCH"));
        }
        args["clientRequestId"] = json!(Uuid::new_v4().to_string());
        args["projectId"] = json!(project);
        args["quoteOnly"] = json!(true);
        args["outputCount"] = json!(1);
        let response = self
            .step(revision, "generate_video", args.clone(), guard)
            .await?;
        pricing(&response, args)
    }

    async fn start_video(
        &mut self,
        revision: &str,
        approved: &Approved,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Value> {
        approved.current()?;
        // Recheck the *same* canvas, identity and inputs. Neither the price
        // preview nor its recheck can supply a planId or an edit target.
        let recheck = self
            .step(
                revision,
                "generate_video",
                approved.preview.args.clone(),
                guard,
            )
            .await?;
        let preview = payload(&recheck)?;
        if matches!(preview["status"].as_str(), Some("submitted" | "unknown")) {
            // The provider already knows this operation. Only poll it.
            for k in ["projectId", "clientRequestId"] {
                if preview[k] != approved.preview.args[k] {
                    return Err(UNKNOWN);
                }
            }
            return Ok(recheck);
        }
        let args = approved.submission(&recheck)?;
        let submit = self
            .step(revision, "generate_video", args, guard)
            .await
            .map_err(|e| if e == DENIED { e } else { UNKNOWN })?;
        if submit["isError"] == true {
            return Ok(submit);
        }
        let receipt = payload(&submit).map_err(|_| UNKNOWN)?;
        if receipt["status"] != "confirmation_required" {
            return Ok(submit);
        }
        let confirm = approved.confirmation(&receipt)?;
        // One continuation, never a retry. No loop on another challenge,
        // a lost reply or a provider failure.
        self.step(revision, "generate_video", confirm, guard)
            .await
            .map_err(|e| if e == DENIED { e } else { UNKNOWN })
    }

    pub(super) async fn render_video(
        &mut self,
        revision: &str,
        approved: &Approved,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Value> {
        let project = approved.preview.args["projectId"].clone();
        let request = approved.preview.args["clientRequestId"].clone();
        let reply = self.start_video(revision, approved, guard).await?;
        if reply["isError"] == true {
            // The creative dispatcher extracts only the safe diagnostic.
            return Ok(reply);
        }
        let data = payload(&reply).map_err(|_| UNKNOWN)?;
        let first = one(&data)?;
        for object in [&data, first] {
            if object.get("clientRequestId").is_some_and(|v| v != &request)
                || object.get("projectId").is_some_and(|v| v != &project)
                || matches!(
                    object["status"].as_str(),
                    Some("quoted" | "confirmation_required")
                )
            {
                return Err(UNKNOWN);
            }
        }
        let submit = first["submitId"].as_str().filter(|s| identifier(s));
        let mut poll = json!({"projectId":project,"waitForResult":false});
        if let Some(key) = submit {
            poll["submitIds"] = json!([key])
        } else {
            poll["clientRequestIds"] = json!([request])
        }
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let reply = self
                .step(revision, "get_operation_statuses", poll.clone(), guard)
                .await
                .map_err(|e| if e == DENIED { e } else { UNKNOWN })?;
            let data = payload(&reply).map_err(|_| UNKNOWN)?;
            let row = one(&data)?;
            if row.get("projectId").is_some_and(|v| v != &project)
                || row.get("clientRequestId").is_some_and(|v| v != &request)
                || submit.is_some_and(|s| row.get("submitId").is_some_and(|v| v != s))
            {
                return Err(UNKNOWN);
            }
            if let Some(resource) = completed_resource(row)? {
                let receipt = self
                    .step(
                        revision,
                        "prepare_resource_download",
                        json!({"projectId":project,"resourceId":resource}),
                        guard,
                    )
                    .await?;
                let download = payload(&receipt).map_err(|_| Error("RESULT_UNAVAILABLE"))?;
                if download.get("resourceId").is_some_and(|v| v != resource) {
                    return Err(Error("RESULT_UNAVAILABLE"));
                }
                for obj in [
                    &download,
                    &download["download"],
                    &download["media"],
                    &download["video"],
                    &download["files"][0],
                    &download["downloads"][0],
                ] {
                    for key in [
                        "downloadUrl",
                        "url",
                        "download_url",
                        "signedUrl",
                        "mediaUrl",
                        "videoUrl",
                        "downloadURL",
                    ] {
                        if let Some(s) = obj[key].as_str().filter(|s| s.starts_with("https://")) {
                            return Ok(json!({"structuredContent":{"video_url":s}}));
                        }
                    }
                }
                return Err(Error("RESULT_UNAVAILABLE"));
            }
        }
    }
}
fn completed_resource(row: &Value) -> Result<Option<&str>> {
    let resource = &row["resources"][0];
    let mut ready = false;
    for s in [
        &row["state"],
        &row["status"],
        &row["generationState"],
        &row["generationStatus"],
        &resource["state"],
        &resource["status"],
    ] {
        match s.as_str().unwrap_or_default().to_ascii_lowercase().as_str() {
            "failed" | "rejected" | "cancelled" | "canceled" | "awaiting_confirmation" => {
                return Err(Error("DREAMINA_REJECTED"))
            }
            "unknown" | "absent" => return Err(UNKNOWN),
            "completed" | "succeeded" | "success" | "ready" | "done" | "generated" | "finished" => {
                ready = true
            }
            "pending" | "running" | "processing" | "in_progress" => ready = false,
            _ => {}
        }
    }
    if !ready {
        return Ok(None);
    }
    let id = resource["resourceId"]
        .as_str()
        .or_else(|| row["resourceId"].as_str())
        .or_else(|| row["resourceIds"][0].as_str())
        .or_else(|| row["outputs"][0]["resourceId"].as_str())
        .or_else(|| row["result"]["resourceId"].as_str())
        .filter(|s| identifier(s))
        .ok_or(Error("RESULT_UNAVAILABLE"))?;
    Ok(Some(id))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::{database, read, send};
    use tokio::net::TcpListener;
    fn settings() -> Value {
        json!({"mode":"t2v","model":"seedance_2.0_fast","durationSeconds":4,
            "ratio":"16:9","prompt":"One silver bird","resolution":"480p"})
    }
    fn preview_args() -> Value {
        let mut args = settings();
        args["projectId"] = json!("abc");
        args["clientRequestId"] = json!("xyz");
        args["outputCount"] = json!(1);
        args["quoteOnly"] = json!(true);
        args
    }
    fn estimated(credits: u64) -> Value {
        json!({"structuredContent":{"status":"quoted","projectId":"abc","clientRequestId":"xyz",
            "confirmationRequired":true,"quotedCredits":credits,"planId":"preview_plan","nodeId":"preview_node"}})
    }
    fn schemas() -> BTreeMap<String, Value> {
        let mut map = BTreeMap::new();
        for (step,fields) in STEPS.iter().zip([
            "name projectId",
            "projectId clientRequestId mode model prompt durationSeconds outputCount ratio resolution quoteOnly confirmedQuote nodeId planId",
            "projectId clientRequestIds submitIds waitForResult",
            "projectId resourceId"
        ]) {
            let mut schema=json!({"type":"object","properties":{},"required":["projectId"]});
            for f in fields.split_whitespace() {
                schema["properties"][f]=match f {
                    "mode"=>json!({"type":"string","enum":["i2v","t2v"]}),
                    "quoteOnly"|"waitForResult"=>json!({"type":"boolean"}),
                    "prompt"=>json!({"type":["string","null"]}),
                    "durationSeconds"=>json!({"type":["number","null"]}),
                    "outputCount"=>json!({"type":["integer","null"]}),
                    "confirmedQuote"=>json!({"type":["integer","null"]}),
                    "clientRequestIds"|"submitIds"=>json!({"type":"array","items":{"type":"string"}}),
                    _=>json!({"type":"string"})
                };
            }
            map.insert((*step).into(),schema);
        }
        map
    }
    #[test]
    fn quote_is_private_exact_and_expires() {
        let mut schemas = schemas();
        let a = action(&schemas).unwrap();
        let args = settings();
        a.validate(&args).unwrap();
        for (key, value) in [
            ("confirmedQuote", json!({})),
            ("planId", json!("injected")),
            ("nodeId", json!("edit")),
            ("clientRequestId", json!("replace")),
            ("quoteOnly", json!(false)),
            ("projectId", json!("existing")),
            ("mode", json!("i2v")),
            ("durationSeconds", json!(-1)),
        ] {
            let mut changed = args.clone();
            changed[key] = value;
            assert!(a.validate(&changed).is_err());
        }
        let mut with_refs = schemas.clone();
        let props = &mut with_refs.get_mut("generate_video").unwrap()["properties"];
        props["nodeId"] = json!({"type":["string","null"]});
        props["planId"] = json!({"type":"string","x-mcp-header":"private"});
        assert!(action(&with_refs).is_none());
        let mut different = schemas.clone();
        different.get_mut("generate_video").unwrap()["properties"]["confirmedQuote"]["type"] =
            json!(["object", "null"]);
        assert!(action(&different).is_none());
        let ready = pricing(&estimated(9), preview_args()).unwrap();
        assert_eq!(ready.args, preview_args());
        let mut conflict = estimated(9);
        conflict["structuredContent"]["totalMaxCredits"] = json!(21);
        assert!(pricing(&conflict, preview_args()).is_err());
        schemas.remove("create_canvas");
        assert!(action(&schemas).is_none());
        let mut review = json!({"account":"acct","token":a.token,"args":args,"approvalId":"private","priceKind":"estimate"});
        let mut q = Request {
            account: "acct".into(),
            token: a.token.clone(),
            args: args.clone(),
            approval: "private".into(),
            epoch: 3,
            expires: now() + 10_000,
            result: None,
        };
        assert!(q.approved(&review, 3).is_err());
        for bad in [
            json!({"totalMaxCredits":9,"items":[{"maxCredits":30}]}),
            json!({"totalMaxCredits":9,"resolution":"720p"}),
            json!({"totalMaxCredits":10}),
        ] {
            let mut reply = estimated(9);
            reply["structuredContent"]["quote"] = bad;
            assert!(pricing(&reply, preview_args()).is_err());
        }
        q.result = Some(pricing(&estimated(9), preview_args()));
        assert_eq!(q.summary(false)["priceKind"], "estimate");
        assert!(!q.summary(false).to_string().contains("preview_plan"));
        assert_eq!(q.summary(false)["credits"], 9);
        assert!(!q.summary(false).to_string().contains("private"));
        let mut legacy = review.clone();
        legacy.as_object_mut().unwrap().remove("priceKind");
        assert!(q.approved(&legacy, 3).is_err());
        assert!(q.approved(&review, 3).is_ok());
        assert!(q.approved(&review, 4).is_err());
        for (key, val) in [
            ("approvalId", json!("wrong")),
            ("priceKind", json!(null)),
            ("account", json!("other")),
            ("token", json!("old")),
        ] {
            let mut other = review.clone();
            other[key] = val;
            assert!(q.approved(&other, 3).is_err());
        }
        q.expires = now() - 1;
        assert!(q.approved(&review, 3).is_err());
        q.expires = now() + 10_000;
        review["args"]["durationSeconds"] = json!(10);
        assert!(q.approved(&review, 3).is_err());
    }

    #[test]
    fn rejected_submission_retains_only_code_and_known_field() {
        let reply = json!({"isError":true,"structuredContent":{"code":40018,"message":"Invalid confirmedQuote for private user at https://example.org/id","logId":"private","retryable":true}});
        assert_eq!(
            submission_error(&reply),
            (Some(40018), Some("confirmedQuote"))
        );
        let unsafe_reply = json!({"isError":true,"content":[{"type":"text","text":json!({"field":"private","code": "private","message":"secret"}).to_string()}]});
        assert_eq!(submission_error(&unsafe_reply), (None, None));
    }
    #[test]
    fn live_credit_format_binds_the_canvas_and_rejects_fractional_or_ambiguous_totals() {
        let args = preview_args();
        for (number, valid) in [
            (json!(9), true),
            (json!(9.0), true),
            (json!(0), true),
            (json!(9.5), false),
            (json!(-1), false),
            (json!("9"), false),
        ] {
            let mut reply = estimated(9);
            reply["structuredContent"]["quotedCredits"] = number;
            assert_eq!(pricing(&reply, args.clone()).is_ok(), valid);
            reply["structuredContent"]["quotedCredits"] = json!(9);
            reply["structuredContent"]["clientRequestId"] = json!("other");
            assert!(pricing(&reply, args.clone()).is_err());
        }
        let data = json!({"operations":[{"status":"SUCCESS","resources":[{"resourceId":"resource_13","status":"ready"}]}]});
        assert_eq!(
            completed_resource(one(&data).unwrap()).unwrap(),
            Some("resource_13")
        );
    }
    fn approved_preview() -> Approved {
        Approved {
            preview: pricing(&estimated(16), preview_args()).unwrap(),
            expires: now() + 60_000,
        }
    }

    #[test]
    fn frozen_confirmation_requires_the_approved_identity_settings_and_price() {
        let mut approval = approved_preview();
        let mut receipt = estimated(16)["structuredContent"].clone();
        assert!(approval.confirmation(&receipt).is_err());
        receipt["status"] = json!("confirmation_required");
        receipt["planId"] = json!("frozen_plan");
        assert!(pricing(&json!({"structuredContent":receipt}), preview_args()).is_err());
        for (key, bad) in [
            ("planId", json!(null)),
            ("quoteOnly", json!(true)),
            ("projectId", json!("different")),
            ("clientRequestId", json!("different")),
            ("durationSeconds", json!(8)),
            ("quotedCredits", json!(17)),
            ("confirmationRequired", json!(false)),
            ("outputCount", json!(2)),
            ("status", json!("unknown")),
        ] {
            let mut other = receipt.clone();
            other[key] = bad;
            assert!(approval.confirmation(&other).is_err(), "{key}");
        }
        let mut changed = estimated(16);
        changed["structuredContent"]["confirmationRequired"] = json!(false);
        assert_eq!(approval.submission(&changed), Err(Error("QUOTE_CHANGED")));
        approval.expires = now() - 1;
        assert_eq!(
            approval.submission(&estimated(16)),
            Err(Error("QUOTE_EXPIRED"))
        );
        assert_eq!(approval.confirmation(&receipt), Err(Error("QUOTE_EXPIRED")));
    }

    // A finite wire transcript. Any extra provider call will fail the test.
    async fn replay_start(steps: Vec<(Value, Value)>) -> Result<Value> {
        let (_dir, db) = database(true);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/mcp", listener.local_addr().unwrap())).unwrap();
        let fake = tokio::spawn(async move {
            for (expected, result) in steps {
                let (socket, _, p) = read(&listener).await;
                assert_eq!(p["params"]["name"], "generate_video");
                assert_eq!(p["params"]["arguments"], expected);
                let reply = json!({"jsonrpc":"2.0","id":p["id"],"result":result});
                send(
                    socket,
                    200,
                    "Content-Type: application/json\r\n",
                    &reply.to_string(),
                )
                .await;
            }
        });
        let mut t = Transport::Web(Box::new(
            Http::new(url, true, None, Policy(db)).await.unwrap(),
        ));
        let result = t.start_video(MODERN, &approved_preview(), &|| true).await;
        timeout(Duration::from_secs(2), fake)
            .await
            .unwrap()
            .unwrap();
        result
    }

    #[tokio::test]
    async fn only_a_matching_frozen_plan_can_complete_the_same_approval() {
        let mut submit = preview_args();
        submit["quoteOnly"] = json!(false);
        // Confirmation can require prompt, model and all the original inputs.
        let mut confirm = submit.clone();
        confirm["planId"] = json!("frozen_plan");
        confirm["confirmedQuote"] = json!(16);
        let mut challenge = estimated(16);
        challenge["structuredContent"]["status"] = json!("confirmation_required");
        challenge["structuredContent"]["planId"] = json!("frozen_plan");
        let submitted = json!({"structuredContent":{"status":"submitted","submitId":"job_1"}});
        let stages = vec![
            (preview_args(), estimated(16)),
            (submit.clone(), challenge.clone()),
            (confirm, submitted.clone()),
        ];
        assert_eq!(replay_start(stages).await, Ok(submitted));
        challenge["structuredContent"]["quotedCredits"] = json!(17);
        assert_eq!(
            replay_start(vec![(preview_args(), estimated(16)), (submit, challenge)]).await,
            Err(Error("QUOTE_CHANGED"))
        );
    }

    #[tokio::test]
    async fn recheck_never_resubmits_or_spends_after_a_changed_estimate() {
        for value in [15, 17] {
            assert_eq!(
                replay_start(vec![(preview_args(), estimated(value))]).await,
                Err(Error("QUOTE_CHANGED"))
            );
        }
        for status in ["submitted", "unknown"] {
            let mut replay = estimated(16);
            replay["structuredContent"]["status"] = json!(status);
            assert!(matches!(pricing(&replay, preview_args()), Err(UNKNOWN)));
            assert_eq!(
                replay_start(vec![(preview_args(), replay.clone())]).await,
                Ok(replay)
            );
        }
        let mut submit = preview_args();
        submit["quoteOnly"] = json!(false);
        let rejected =
            json!({"isError":true,"structuredContent":{"code":2,"field":"clientRequestId"}});
        let reply = replay_start(vec![
            (preview_args(), estimated(16)),
            (submit, rejected.clone()),
        ])
        .await;
        assert_eq!(reply, Ok(rejected));
    }

    #[tokio::test]
    async fn planned_approvals_are_one_use_and_expire_or_cancel_while_waiting() {
        let (_dir, db) = database(true);
        let account = id();
        let mut manager = DirectorySession::default();
        let a = action(&schemas()).unwrap();
        let token = a.token.clone();
        let config=Config::parse(json!({"provider":"custom.http","mode":"none","local":true,"address":"http://127.0.0.1:1/mcp"})).unwrap();
        let directory = Directory {
            revision: protocol::MODERN,
            legacy_sse: false,
            names: vec![a.name.clone()],
            actions: vec![a],
        };
        manager.accounts.insert(
            account.clone(),
            Account {
                config,
                directory,
                at: now(),
                failure: None,
                revision: None,
                next_attempt: 0,
                followup: saved::Followup::Idle,
            },
        );
        manager.publish(&db).unwrap();
        let ctx = id();
        let call = |method: &str, args: Value| {
            db.lock()
                .unwrap()
                .agent_invoke(
                    "ovp",
                    &json!({"name":method,"context":ctx,"arguments":args}),
                )
                .unwrap()
        };
        let item = json!({"toolId":token,"arguments":settings()});
        let plan = call(
            "hub_prepare_plan",
            json!({"requestId":id(),"items":[item,item,item]}),
        );
        let slots = db.lock().unwrap().media_jobs.clone();
        let held = slots.try_acquire_many_owned(2).unwrap();
        let mut approvals = vec![];
        for job in plan["jobs"].as_array().unwrap() {
            let job = job["jobId"].as_str().unwrap();
            let approval = id();
            let mut hub = db.lock().unwrap();
            let epoch = hub.agent.pending[job].epoch;
            hub.agent.quotes.insert(
                job.into(),
                Request {
                    account: account.clone(),
                    token: token.clone(),
                    args: settings(),
                    approval: approval.clone(),
                    epoch,
                    expires: now() + 60000,
                    result: Some(pricing(&estimated(16), preview_args())),
                },
            );
            approvals.push(json!({"id":job,"account":account,"token":token,"args":settings(),"consent":"once","priceKind":"estimate","approvalId":approval}));
        }
        let mut wrong = approvals[0].clone();
        wrong["approvalId"] = approvals[1]["approvalId"].clone();
        assert!(manager.create(db.clone(), &wrong).is_err());
        db.lock()
            .unwrap()
            .agent
            .quotes
            .get_mut(approvals[1]["id"].as_str().unwrap())
            .unwrap()
            .expires = now() + 250;
        for approval in &approvals[..2] {
            manager.create(db.clone(), approval).unwrap();
            assert!(manager.create(db.clone(), approval).is_err());
            let state = call("hub_job_status", json!({"jobId":approval["id"]}));
            assert_eq!(state["state"], "queued");
            assert!(!state
                .to_string()
                .contains(approval["approvalId"].as_str().unwrap()));
        }
        let first = json!({"jobId":approvals[0]["id"]});
        assert_eq!(call("hub_cancel_job", first.clone())["state"], "cancelled");
        let second = json!({"jobId":approvals[1]["id"]});
        for _ in 0..100 {
            if call("hub_job_status", second.clone())["state"] != "queued" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(call("hub_job_status", second)["error"], "QUOTE_EXPIRED");
        drop(held);
        tokio::task::yield_now().await;
        assert_eq!(call("hub_job_status", first)["state"], "cancelled");
        manager
            .request(db.clone(), "servers.disconnect", json!({"account":account}))
            .await
            .unwrap();
        assert!(db.lock().unwrap().agent.quotes.is_empty());
        assert!(manager.create(db, &approvals[2]).is_err());
    }
    #[tokio::test]
    async fn quote_then_one_submit_followed_by_status_and_download() {
        let (_d, db) = database(true);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/mcp", listener.local_addr().unwrap())).unwrap();
        let schemas = schemas();
        let a = action(&schemas).unwrap();
        let fake = tokio::spawn(async move {
            let mut quote = Value::Null;
            let mut project = Value::Null;
            for stage in [
                "server/discover",
                "tools/list",
                "create_canvas",
                "quote",
                "recheck",
                "generate_video",
                "get_operation_statuses",
                "prepare_resource_download",
            ] {
                let (s, _, p) = read(&listener).await;
                let args = &p["params"]["arguments"];
                let name = &p["params"]["name"];
                if stage == "server/discover" || stage == "tools/list" {
                    assert_eq!(p["method"], stage);
                } else if !matches!(stage, "quote" | "recheck") {
                    assert_eq!(name, stage)
                }
                let result = match stage {
                    "server/discover" => {
                        json!({"serverInfo":{"name":"Replay","version":"1"},"capabilities":{"tools":{}}})
                    }
                    "tools/list" => {
                        json!({"tools":schemas.iter().map(|(k,v)|json!({"name":k,"inputSchema":v})).collect::<Vec<_>>() })
                    }
                    "create_canvas" => {
                        project = args["projectId"].clone();
                        Uuid::parse_str(project.as_str().unwrap()).unwrap();
                        json!({"structuredContent":{"data":{"project":{"projectId":project}}}})
                    }
                    "quote" | "recheck" => {
                        assert_eq!(name, "generate_video");
                        if stage == "recheck" {
                            assert_eq!(args, &quote, "recheck the exact preview before rendering");
                        }
                        assert_eq!(args["quoteOnly"], true);
                        assert_eq!(args["projectId"], project);
                        assert_eq!(args["outputCount"], 1);
                        assert!(args.get("confirmedQuote").is_none());
                        quote = args.clone();
                        let price = json!({"quotedCredits":9,"confirmationRequired":false,"clientRequestId":args["clientRequestId"],"projectId":project,"planId":"plan_a","nodeId":"node_a","submitId":"job-1","savedDraftVersion":4,"status":"quoted"});
                        json!({"content":[{"type":"text","text":price.to_string()}]})
                    }
                    "generate_video" => {
                        // A quoted preview cannot confirm a plan or edit a node.
                        quote["quoteOnly"] = json!(false);
                        assert_eq!(args, &quote);
                        json!({"structuredContent":{"status":"submitted","projectId":project,
                            "clientRequestId":args["clientRequestId"],"submitId":"job-1"}})
                    }
                    "get_operation_statuses" => {
                        assert_eq!(args["submitIds"], json!(["job-1"]));
                        json!({"structuredContent":{"items":[{"submitId":"job-1","state":"completed","resources":[{"resourceId":"resource_1","state":"ready"}]}]}})
                    }
                    _ => {
                        assert_eq!(args["resourceId"], "resource_1");
                        json!({"structuredContent":{"download":{"url":"https://example.org/review.mp4"}}})
                    }
                };
                let reply = json!({"jsonrpc":"2.0","id":p["id"],"result":result});
                send(
                    s,
                    200,
                    "Content-Type: application/json\r\n",
                    &reply.to_string(),
                )
                .await;
            }
        });
        // Run the real policy and manager wakeup against a loopback receipt.
        // A normal fixed profile cannot override the provider origin.
        let mut config =
            Config::parse(json!({"provider":"dreamina.remote","mode":"oauth"})).unwrap();
        config.profile.address = Box::leak(url.to_string().into_boxed_str());
        config.endpoint = Some(url.clone());
        config.local = true;
        let account = id();
        let mut manager = DirectorySession::default();
        manager.accounts.insert(
            account.clone(),
            Account {
                config,
                at: now(),
                failure: None,
                revision: None,
                next_attempt: 0,
                followup: saved::Followup::Idle,
                directory: Directory {
                    revision: MODERN,
                    legacy_sse: false,
                    names: vec![a.name.clone()],
                    actions: vec![a.clone()],
                },
            },
        );
        manager.publish(&db).unwrap();
        let ctx = id();
        let call = |method: &str, args: Value| {
            db.lock()
                .unwrap()
                .agent_invoke(
                    "ovp",
                    &json!({"name":method,"context":ctx,"arguments":args}),
                )
                .unwrap()
        };
        let params = json!({"requestId":id(),"toolId":a.token,"arguments":settings()});
        let proposed = call("hub_execute_tool", params.clone());
        assert_eq!(proposed["approval"], "quoteThenOnce");
        let job = proposed["jobId"].as_str().unwrap();
        let slots = db.lock().unwrap().media_jobs.clone();
        let held = slots.try_acquire_many_owned(2).unwrap();
        timeout(Duration::from_secs(1), manager.automatic_requested())
            .await
            .unwrap();
        manager.process_automatic(db.clone()).unwrap();
        assert!(db.lock().unwrap().agent.quotes.is_empty());
        drop(held);
        timeout(Duration::from_secs(1), manager.automatic_requested())
            .await
            .unwrap();
        manager.process_automatic(db.clone()).unwrap();
        let status = timeout(Duration::from_secs(5), async {
            loop {
                let status = call("hub_job_status", json!({"jobId":job}));
                if status["quote"]["state"] != "pricing" {
                    break status;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(status["state"], "awaitingApproval");
        assert_eq!(status["quote"]["credits"], 9, "{status}");
        assert!(status["quote"].get("approvalId").is_none());
        assert_eq!(call("hub_execute_tool", params), status);
        manager.process_automatic(db.clone()).unwrap();
        let mut request = json!({"id":job,"account":account,"token":a.token,"args":settings(),"consent":"once","priceKind":"estimate"});
        assert!(manager.create(db.clone(), &request).is_err());
        let ready = {
            let h = db.lock().unwrap();
            assert!(!h.busy());
            let quote = &h.agent.quotes[job];
            request["approvalId"] = quote.summary(true)["approvalId"].clone();
            quote
                .approved(&request, h.agent.pending[job].epoch)
                .unwrap()
        };
        let mut t = Transport::Web(Box::new(
            Http::new(url, true, None, Policy(db)).await.unwrap(),
        ));
        assert_eq!(t.render_video(MODERN, &ready, &|| false).await, Err(DENIED));
        let result = t.render_video(MODERN, &ready, &|| true).await.unwrap();
        assert_eq!(
            result["structuredContent"]["video_url"],
            "https://example.org/review.mp4"
        );
        fake.await.unwrap();
    }
}
