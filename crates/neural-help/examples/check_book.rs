//! Validate the exact in-process replies before embedding a guide in an editor.
use neural_help::manual;
use serde_json::{json, Value};
use std::{collections::BTreeMap, env, fs, path::PathBuf};

fn main() -> Result<(), String> {
    let root = PathBuf::from(env::args_os().nth(1).ok_or("Expected a book directory")?);
    let read = |name| fs::read(root.join(name)).map_err(|e| e.to_string());
    let host = read("host.json")?;
    let pack = read("book.json")?;
    let parse = |data: &[u8]| serde_json::from_slice::<Value>(data).map_err(|e| e.to_string());
    let config = parse(&host)?;
    let book = parse(&pack)?;
    let probes: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&read("questions.json")?).map_err(|e| e.to_string())?;
    let query = |mut request: Value| {
        request["scope"] = json!("example");
        let result = manual(&host, &pack, request.to_string().as_bytes())?;
        parse(result.as_bytes())
    };
    let list = query(json!({"catalog":true}))?;
    let list = list["related"].as_array().ok_or("Missing catalog")?;
    let mut issues = Vec::new();
    let mut count = 0;
    let mut steps = 0;
    for (index, link) in list.iter().enumerate() {
        let id = link["id"].as_str().ok_or("Missing topic id")?;
        let direct = query(json!({"topic":id,"browse":true}))?;
        let a = &direct["answer"];
        if a["source"] != *link || a["bookmark"]["index"] != 0 || !a["selection"].is_null() {
            return Err(format!("Bad reader link for {id}"));
        }
        if probes.get(id).is_none_or(Vec::is_empty) {
            issues.push(format!("No beginner question for {id}"));
        }
        let authored = &book["topics"][index];
        for (i, step) in authored["steps"]
            .as_array()
            .ok_or("Missing steps")?
            .iter()
            .enumerate()
        {
            let flags = step["requires"].as_array().cloned().unwrap_or_default();
            // Check each prerequisite in order, then the actual control.
            for n in 0..=flags.len() {
                let answer = query(json!({"topic":id,"index":i,"flags":flags[..n]}))?;
                let live = &answer["answer"]["steps"][i];
                let expected = if let Some(flag) = flags.get(n) {
                    &book["requirements"][flag.as_str().unwrap()]["target"]
                } else {
                    &step["target"]
                };
                if live["target"] != *expected || live["ready"] != (n == flags.len()) {
                    return Err(format!("Invalid route {id} step {} flag {n}", i + 1));
                }
            }
            steps += 1;
        }
    }
    for (expected, prompts) in &probes {
        for prompt in prompts {
            let reply = query(json!({"text":prompt}))?;
            let actual = reply["answer"]["source"]["id"]
                .as_str()
                .or_else(|| reply["reference"]["source"]["id"].as_str())
                .unwrap_or("-");
            if let Some(reference) = reply.get("reference") {
                let focus = reference["focus"].as_u64().ok_or("Missing focus")? as usize;
                if reference["passages"][focus].as_str().is_none() || !reply["answer"].is_null() {
                    return Err(format!("Bad excerpt for {actual}"));
                }
            }
            if actual != expected {
                issues.push(format!("{prompt:?}: expected {expected}, got {actual}"));
            }
            count += 1;
        }
    }
    if !issues.is_empty() {
        return Err(issues.join("\n"));
    }
    println!(
        "{} {} · {} topics, {steps} steps with prerequisites, {count} search checks",
        config["app"],
        config["platform"],
        list.len()
    );
    Ok(())
}
