//! One decision for discovery, dispatch and diagnostics. No provider or editor
//! names here. Server hints may veto a read, never authorize a charge or write.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::mcp) enum Approval {
    Automatic,
    Once(&'static str),
    QuoteThenOnce,
}
impl Approval {
    pub(in crate::mcp) fn mode(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Once(_) => "once",
            Self::QuoteThenOnce => "quoteThenOnce",
        }
    }
    pub(in crate::mcp) fn reason(self) -> &'static str {
        match self {
            Self::Automatic => "routineRead",
            Self::Once(reason) => reason,
            Self::QuoteThenOnce => "pricedSubmission",
        }
    }
    pub(in crate::mcp) fn annotate(self, row: &mut Value) {
        row["approval"] = json!(self.mode());
        row["approvalReason"] = json!(self.reason());
    }
}
impl Config {
    pub(in crate::mcp) fn approval(&self, action: &Action) -> Approval {
        if self.program.is_some() {
            return Approval::Once("localProgram");
        }
        if action.priced() {
            return Approval::QuoteThenOnce;
        }
        if action.step() == Step::Generate {
            return Approval::Once("possibleCharge");
        }
        if action.step() == Step::Setup {
            return Approval::Once("possibleWrite");
        }
        // A server supplied by URL cannot confer trust on itself with a
        // persuasive tool name, metadata, previous delivery or readOnlyHint.
        let pinned = self.endpoint.as_ref().is_some_and(|endpoint| {
            !self.local
                && !self.profile.address.is_empty()
                && endpoint.as_str() == self.profile.address
        });
        if !pinned && !self.trust_reads {
            return Approval::Once("unverifiedEndpoint");
        }
        action
            .contract
            .as_ref()
            .map_or(Approval::Once("unverifiedCostOrEffects"), |c| c.policy)
    }
}

// Check the original wire schema, including optional fields omitted from
// the editor view. No arbitrary suffixes, write switches or command objects.
pub(super) fn classify(tool: &Value, c: &Contract) -> Approval {
    let annotations = &tool["annotations"];
    if tool.get("annotations").is_some_and(|a| !a.is_object())
        || annotations
            .get("destructiveHint")
            .is_some_and(|v| v != false)
    {
        return Approval::Once("ambiguousEffects");
    }
    if annotations.get("readOnlyHint").is_some_and(|v| v != true) {
        return Approval::Once("possibleWrite");
    }
    if let Some(reason) = metering(tool) {
        return Approval::Once(reason);
    }
    // These are compiled-in policy data, never fetched from a server.
    static READS: std::sync::LazyLock<BTreeMap<String, Query<'static>>> =
        std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("reads.json")).expect("bundled MCP read policy")
        });
    let Some(query) = READS.get(c.step.name()) else {
        return Approval::Once("unsupportedStep");
    };
    if !matches!(
        c.step,
        Step::Catalog | Step::Status | Step::Collect | Step::Quote
    ) || !c.generated.is_empty()
        || query.requires_reference == c.bindings.is_empty()
        || query.requires_reference != matches!(c.step, Step::Status | Step::Collect)
    {
        return Approval::Once("referencePolicy");
    }
    let name = tokens(tool["name"].as_str().unwrap_or_default());
    // Allow only a reviewed namespace before the verb. Searching for
    // a read verb anywhere would also accept e.g. submit_get_models.
    let mut words = name.split_whitespace();
    let first = words.next();
    let verb = if first == Some("creative") {
        words.next()
    } else {
        first
    };
    // "run" is a noun only in the exact, receipt-bound flow status query.
    let flow_status = c.step == Step::Status
        && words.clone().eq(["flow", "run", "status"])
        && c.bindings.get("flow_id") == Some(&"flow")
        && c.bindings.get("session_ids") == Some(&"session");
    if !verb.is_some_and(|v| query.verbs.contains(&v))
        || (!flow_status && !words.all(|w| query.terms.contains(&w)))
    {
        return Approval::Once("unrecognizedOperation");
    }
    // Compare the keys Hub can send. Projection drops optional fields
    // such as pagination tokens and unsupported filters. Required hidden
    // fields already reject the tool, and finalize rejects extra keys.
    let Some(wire) = c.wire["properties"].as_object() else {
        return Approval::Once("invalidInputs");
    };
    if let Some(props) = tool["inputSchema"]["properties"].as_object() {
        for (key, field) in props {
            if !wire.contains_key(key) && risky_omission(key, field) {
                return Approval::Once("hiddenEffectControl");
            }
        }
    }
    for (key, schema) in wire {
        if c.bindings.contains_key(key) {
            continue;
        }
        let control = key.to_ascii_lowercase().replace(['_', '-'], "");
        if !query.controls.contains(&control.as_str()) {
            return Approval::Once("unrecognizedControl");
        }
        if !matches!(
            schema["type"].as_str(),
            Some("string" | "integer" | "number" | "boolean")
        ) {
            return Approval::Once("complexControl");
        }
    }
    Approval::Automatic
}

// Hidden fields cannot be supplied or populated from defaults by Hub.
// An omitted billing or mutation switch can still change server behavior.
fn risky_omission(key: &str, field: &Value) -> bool {
    let key = key.to_ascii_lowercase().replace(['-', '_'], "");
    [
        "approv",
        "confirm",
        "consent",
        "charge",
        "credit",
        "cost",
        "billing",
        "payment",
        "purchase",
        "price",
        "quoteonly",
        "submit",
        "execute",
        "overwrite",
        "replace",
        "delete",
        "publish",
        "callback",
        "webhook",
        "upload",
        "write",
    ]
    .iter()
    .any(|part| key.contains(part))
        || field["default"] == true
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query<'a> {
    #[serde(borrow)]
    verbs: Vec<&'a str>,
    #[serde(borrow)]
    terms: Vec<&'a str>,
    #[serde(borrow)]
    controls: Vec<&'a str>,
    requires_reference: bool,
}

fn metering(tool: &Value) -> Option<&'static str> {
    // A catalog may describe the prices it lists. A price in a result
    // schema is different from a fee for invoking the lookup itself.
    for (key, value) in tool.as_object()? {
        if matches!(key.as_str(), "inputSchema" | "outputSchema" | "name") {
            continue;
        }
        let text = format!("{key} {value}").to_ascii_lowercase();
        if matches!(key.as_str(), "description" | "title") {
            if [
                "billable",
                "metered",
                "per call",
                "per request",
                "per lookup",
                "consumes ",
                "consume credits",
                "deduct",
                "charged",
                "charges ",
                "charge for",
                "a fee",
                "paid ",
                "costs ",
                "will cost",
                "spend credits",
                "requires credits",
                "overwrite",
                "deletes ",
            ]
            .iter()
            .any(|w| text.contains(w))
            {
                return Some("chargeOrWriteWarning");
            }
        } else if [
            "billable",
            "billing",
            "fee",
            "metering",
            "charge",
            "paid",
            "metered",
            "cost",
            "credits",
            "consume",
            "purchase",
            "deduct",
            "overwrite",
            "payment",
            "price",
        ]
        .iter()
        .any(|w| text.contains(w))
        {
            return Some("billingOrWriteMetadata");
        }
    }
    None
}
