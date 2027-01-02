//! Reviewed variants of multi-purpose tools that can price a single output
//! without submitting it. Provider data can narrow the contract or disable it,
//! never opt a tool into automatic previews or open up arbitrary parameters.
use super::*;
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Rule {
    kind: String,
    selectors: BTreeMap<String, String>,
    prompt_limit: u64,
    parameters: Value,
    omit: Vec<String>,
}

pub(super) fn rule(provider: &str, name: &str) -> Option<&'static Rule> {
    static RULES: LazyLock<BTreeMap<String, BTreeMap<String, Rule>>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("estimates.json")).expect("bundled estimate contracts")
    });
    RULES.get(provider)?.get(name)
}

pub(super) fn project(
    rule: &Rule,
    tool: &Value,
    input: &Value,
    output: Option<Value>,
    hash: [u8; 32],
) -> Option<Action> {
    let raw = &tool["inputSchema"];
    let props = &raw["properties"];
    let out = &tool["outputSchema"]["properties"];
    let declared = &input["properties"];
    let count = &declared["generations_count"];
    let preview = &declared["estimate_only"];
    if tool["annotations"]["destructiveHint"] != false
        || raw["additionalProperties"] != false
        || preview["type"] != "boolean"
        || props["estimate_only"]["default"] != false
        || schema::validate(preview, &json!(true)).is_err()
        || schema::validate(preview, &json!(false)).is_err()
        || count["type"] != "integer"
        || schema::validate(count, &json!(1)).is_err()
        || declared["prompt"]["type"] != "string"
        || props["model_parameters"]["type"] != "object"
        || props["model_parameters"]["additionalProperties"] != true
        || props["model_parameters"].get("properties").is_some()
        || declared["model_parameters"]["type"] != "object"
        || out["estimate"]["properties"]["credits"]["type"] != "number"
        || out["flow_id"]["type"] != "string"
        || out["session_ids"]["items"]["type"] != "string"
        || out["generation_links"]["items"]["properties"]["download_url"]["type"] != "string"
    {
        return None;
    }
    let mut form = json!({
        "prompt": declared["prompt"],
        "generations_count": {"type":"integer", "const":1},
        "model_parameters": {"type":"object", "properties":rule.parameters, "additionalProperties":false}
    });
    form["prompt"]["minLength"] =
        json!(declared["prompt"]["minLength"].as_u64().unwrap_or(1).max(1));
    form["prompt"]["maxLength"] = json!(declared["prompt"]["maxLength"]
        .as_u64()?
        .min(rule.prompt_limit));
    for (key, value) in &rule.selectors {
        let field = &declared[key];
        if field["type"] != "string"
            || !field["enum"].is_array()
            || schema::validate(field, &json!(value)).is_err()
        {
            return None;
        }
        form[key] = json!({"type":"string","enum":[value]});
    }
    // Exact top-level input set. No pre-existing document, callback, foreign
    // account, output multiplicity or pricing switch can be supplied by an editor.
    for (key, field) in props.as_object()? {
        if form.get(key).is_none()
            && key != "estimate_only"
            && (!rule.omit.contains(key) || field.get("default").is_some_and(|v| !v.is_null()))
        {
            return None;
        }
    }
    if raw["required"]
        .as_array()?
        .iter()
        .any(|k| form.get(k.as_str().unwrap_or("")).is_none())
    {
        return None;
    }
    let required: Vec<_> = form.as_object()?.keys().cloned().collect();
    let view = schema::project(&json!({"type":"object","properties":form,"required":required}))?;
    let name = tool["name"].as_str()?;
    let op = catalog::DELIVERIES.iter().find(|o| o.kind == rule.kind)?;
    let mut contract = Contract::build(view, output, Step::Generate, true, name)?;
    if !contract.generated.is_empty() || !contract.bindings.is_empty() {
        return None;
    }
    contract.estimate_only = true;
    let mut action = custom(name, op, hash, Arc::new(contract));
    action.declared = true;
    Some(action)
}
