use neural_help::{manual, Book, Host, Selection, MAX_INPUT};
use serde_json::{json, Value};

fn fixture() -> (Value, Value) {
    let host = json!({"app":"audio","version":"1.2.3","locale":"en","platform":"mac","targets":["wave","volume","save"],"flags":["range"]});
    let pack = json!({
    "app":"audio","version":"1.2.3","locale":"en","platform":"mac","schema":1,"revision":"a",
    "requirements":{"range":{"target":"wave","instruction":"Drag across the loud words first."}},
    "topics":[
        {"id":"gain","title":"Quiet part of a recording","phrases":["too loud","quieter","loud words","volume","recording"],
         "summary":"Change only the selected words.","glossary":{"gain":"Gain changes loudness."},
         "steps":[
            {"label":"Select","instruction":"Drag across the words.","detail":"Only the highlight will change.","target":"wave"},
            {"label":"Adjust gain","instruction":"Reduce gain.","detail":"Listen and undo if necessary.","target":"volume","requires":["range"]}]},
        {"id":"export","title":"Export a copy","phrases":["export","share file"],"summary":"Keep the project.",
         "steps":[{"label":"Save","instruction":"Export.","detail":"Check the copy.","target":"save"}]}
    ]});
    (host, pack)
}
fn ask(request: Value) -> Value {
    let (host, pack) = fixture();
    let response = manual(
        host.to_string().as_bytes(),
        pack.to_string().as_bytes(),
        request.to_string().as_bytes(),
    )
    .unwrap();
    serde_json::from_str(&response).unwrap()
}

#[test]
fn lookup_only_sends_text_candidates() {
    for text in [
        "How do I make just this bit quieter?",
        "make the reocrding quieter",
        "What is gain?",
    ] {
        let result = ask(json!({"scope":"doc-87","text":text,"flags":["range"]}));
        let answer = &result["answer"];
        assert_eq!(answer["source"]["id"], "gain");
        let input = &answer["selection"];
        assert_eq!(input.as_object().unwrap().len(), 2);
        assert_eq!(input["question"], text);
        assert_eq!(input["candidates"].as_array().unwrap().len(), 2);
        assert!(!input.to_string().contains("doc-87"));
        if text == "What is gain?" {
            assert_eq!(answer["definition"], "Gain changes loudness.");
        }
    }
    for text in [
        "Book a flight to Rome",
        "Can I paint a watercolor?",
        "Where is the button?",
    ] {
        let reply = ask(json!({"scope":"doc","text":text}));
        assert!(reply["answer"].is_null());
        assert_eq!(reply["related"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn live_readiness_controls_followups() {
    let start = ask(json!({"scope":"doc","text":"too loud"}));
    let reading = &start["answer"]["bookmark"];
    let next = ask(json!({"scope":"doc","text":"what next?","bookmark":reading}));
    assert_eq!(next["answer"]["bookmark"]["index"], 0);
    let guide = ask(json!({"scope":"doc","topic":"gain"}));
    let place = &guide["answer"]["bookmark"];
    let next = ask(json!({"scope":"doc","text":"what do I do next?","bookmark":place}));
    assert_eq!(next["answer"]["bookmark"]["index"], 1);
    assert_eq!(next["answer"]["steps"][1]["target"], "wave");
    assert_eq!(next["answer"]["steps"][1]["ready"], false);
    assert!(next["answer"]["selection"].is_null());
    let now = ask(json!({"scope":"doc","topic":"gain","index":1,"flags":["range"]}));
    assert_eq!(now["answer"]["steps"][1]["target"], "volume");
    let lost =
        ask(json!({"scope":"doc","text":"Where is it?", "bookmark":now["answer"]["bookmark"]}));
    assert_eq!(lost["answer"]["bookmark"]["state"], "blocked");
    for key in [
        "app", "version", "scope", "revision", "locale", "platform", "topic", "index",
    ] {
        let mut stale = place.clone();
        stale[key] = if key == "index" {
            json!(99)
        } else {
            json!("old")
        };
        assert!(ask(json!({"scope":"doc","text":"next","bookmark":stale}))["answer"].is_null());
    }
    assert_eq!(
        ask(json!({"scope":"doc","text":"How do I export?","bookmark":place}))["answer"]["source"]
            ["id"],
        "export"
    );
}

#[test]
fn fail_closed_on_incompatible_content_or_injected_actions() {
    let (host, pack) = fixture();
    let host: Host = serde_json::from_value(host).unwrap();
    for pointer in [
        "/revision",
        "/schema",
        "/app",
        "/version",
        "/locale",
        "/platform",
        "/topics/0/steps/0/target",
        "/requirements/range/target",
        "/topics/0/steps/1/requires/0",
        "/topics/0/id",
    ] {
        let mut bad = pack.clone();
        *bad.pointer_mut(pointer).unwrap() = if pointer == "/topics/0/id" {
            json!("export")
        } else {
            json!("file:///do-something")
        };
        assert!(
            Book::load(&host, &serde_json::to_vec(&bad).unwrap()).is_err(),
            "{pointer}"
        );
    }
    let mut bad = pack;
    bad["topics"][0]["steps"][0]["command"] = json!("delete");
    assert!(Book::load(&host, &serde_json::to_vec(&bad).unwrap()).is_err());
}

#[test]
fn only_one_in_range_letter_is_ever_a_choice() {
    let s = Selection::new("Which?".into(), vec!["First".into(), "Second".into()]).unwrap();
    assert_eq!(s.decode("B"), Some(1));
    assert_eq!(s.choice(2), None);
    for label in ["", "C", "AA", "A\n", "a", "B.", "A. First", "Z"] {
        assert_eq!(s.decode(label), None);
    }
    assert!(s.fits(100));
    assert!(!s.fits(MAX_INPUT));
    for bad in [
        json!({"question":"q","candidates":["ok"],"app":"different"}),
        json!({"question":"q","candidates":["ok"],"system":"invented"}),
        json!({"question":"q","candidates":["ok"],"path":"new"}),
        json!({"question":"q","candidates":["\0"]}),
        json!({"question":"q","candidates":["x".repeat(MAX_INPUT)]}),
        json!({"question":"q","candidates":vec!["a";24]}),
        json!({"question":"é".repeat(1025),"candidates":["a"]}),
        json!({"question":"q","candidates":[]}),
    ] {
        assert!(serde_json::from_value::<Selection>(bad).is_err());
    }
}

#[test]
fn browse_offline_and_advance_one_step_at_a_time() {
    let menu = ask(json!({"scope":"sample","catalog":true}));
    assert!(menu["answer"].is_null());
    assert_eq!(menu["related"][0]["id"], "gain");
    let question = ask(json!({"scope":"sample","text":"too loud"}));
    let step = &question["answer"]["steps"][1];
    assert_eq!(step["target"], "wave");
    assert_eq!(step["preview"]["instruction"], "Reduce gain.");
    assert!(step["preview"].get("target").is_none());
    let reply = |previous: &Value| {
        ask(json!({"scope":"sample","text":"next","bookmark":previous["answer"]["bookmark"]}))
    };
    let link = ask(json!({"scope":"sample","topic":"gain","browse":true}));
    assert!(link["answer"]["selection"].is_null());
    assert_eq!(reply(&link)["answer"]["bookmark"]["index"], 0);
    assert_eq!(reply(&reply(&link))["answer"]["bookmark"]["index"], 1);
    let first = reply(&question);
    assert_eq!(first["answer"]["bookmark"]["index"], 0);
    let second = reply(&first);
    assert_eq!(second["answer"]["bookmark"]["index"], 1);
    assert_eq!(second["answer"]["bookmark"]["state"], "blocked");
    assert_eq!(reply(&second)["answer"]["bookmark"]["state"], "blocked");
    let (host, pack) = fixture();
    let bad = json!({"scope":"sample","catalog":true,"text":"volume"});
    assert!(manual(
        host.to_string().as_bytes(),
        pack.to_string().as_bytes(),
        bad.to_string().as_bytes()
    )
    .is_err());
}
