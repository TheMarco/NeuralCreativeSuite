use neural_help::{manual, Book, Host, Selection, MAX_INPUT};
use serde_json::{json, Value};

fn fixture() -> (Value, Value) {
    let host = json!({"app":"audio","version":"1.2.3","locale":"en","platform":"mac","targets":["wave","volume","save"],"flags":["range"]});
    let pack = json!({
    "app":"audio","version":"1.2.3","locale":"en","platform":"mac","schema":1,"revision":"a",
    "requirements":{"range":{"target":"wave","instruction":"Drag across the loud words first.","recovery":"Drag in the waveform, below the ruler."}},
    "topics":[
        {"id":"gain","title":"Quiet part of a recording","phrases":["too loud","quieter","loud words","volume","recording"],
         "summary":"Change only the selected words.","glossary":{"gain":"Gain changes loudness."},
         "steps":[
            {"label":"Select","instruction":"Drag across the words.","detail":"Only the highlight will change.","target":"wave"},
            {"label":"Adjust gain","instruction":"Reduce gain.","detail":"Listen and undo if necessary.","recovery":"Check that only the loud words are selected.","target":"volume","requires":["range"]}]},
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

#[test]
fn a_follow_up_answers_the_actual_problem_without_skipping_or_calling_the_model() {
    let at = ask(json!({"scope":"doc","topic":"gain","index":1,"flags":["range"]}));
    let reply = |text: &str, selected: bool| {
        let flags = if selected { vec!["range"] } else { vec![] };
        let r = ask(
            json!({"scope":"doc","text":text, "flags":flags,"bookmark":at["answer"]["bookmark"]}),
        );
        let a = &r["answer"];
        assert_eq!(a["bookmark"]["index"], 1);
        assert!(a["selection"].is_null());
        a["advice"]["message"].as_str().unwrap().to_owned()
    };
    assert_eq!(reply("Where is that button?", true), "Reduce gain.");
    assert_eq!(
        reply("So what’s that mean?", true),
        "Listen and undo if necessary."
    );
    for q in [
        "That didn’t work.",
        "I tried that!",
        "I can’t click it",
        "Nothing changed",
    ] {
        assert_eq!(
            reply(q, true),
            "Check that only the loud words are selected."
        );
        assert_eq!(reply(q, false), "Drag in the waveform, below the ruler.");
    }
    assert_eq!(reply("Next", false), "Drag across the loud words first.");
    assert_eq!(reply("Next", true), "Listen and undo if necessary.");
    let another = ask(
        json!({"scope":"doc","text":"That didn't work. How do I export?","bookmark":at["answer"]["bookmark"]}),
    );
    assert!(another["answer"]["advice"].is_null());
}

#[test]
fn then_what_uses_the_live_guide_and_bare_what_does_not() {
    let start = ask(json!({"scope":"doc","topic":"gain","index":0}));
    for text in [
        "Then what?",
        "And then what?",
        "So then what?",
        "Then what please?",
    ] {
        let next = ask(json!({"scope":"doc","text":text,"bookmark":start["answer"]["bookmark"]}));
        assert_eq!(next["answer"]["bookmark"]["index"], 1);
        assert_eq!(next["answer"]["bookmark"]["state"], "blocked");
        let blocked = ask(json!({"scope":"doc","text":text,"bookmark":next["answer"]["bookmark"]}));
        assert_eq!(blocked["answer"]["advice"]["heading"], "Get ready first");
        let ready = ask(
            json!({"scope":"doc","text":text,"flags":["range"],"bookmark":start["answer"]["bookmark"]}),
        );
        assert_eq!(ready["answer"]["advice"]["heading"], "Next step");
    }
    assert_eq!(neural_help::intent("What?"), None);
}

#[test]
fn a_specific_step_can_be_highlighted_offline_but_never_skips_the_first_step() {
    let (host, mut book) = fixture();
    let run = |book: &Value| -> Value {
        serde_json::from_str::<Value>(
            &manual(
                host.to_string().as_bytes(),
                book.to_string().as_bytes(),
                br#"{"scope":"demo","text":"How do I use the volume knob?"}"#,
            )
            .unwrap(),
        )
        .unwrap()["answer"]
            .clone()
    };
    book["topics"][0]["steps"][1]["highlights"] = json!(["volume knob"]);
    book["topics"][0]["steps"][0]["highlights"] = json!(["volume"]);
    let a = run(&book);
    assert_eq!(a["focus"], 1);
    assert_eq!(a["directFocus"], true);
    assert!(a["selection"].is_null());
    assert_eq!(a["bookmark"]["index"], 0);
    assert_eq!(a["steps"][1]["ready"], false);
    book["topics"][0]["steps"][0]["highlights"] = json!(["volume knob"]);
    let a = run(&book);
    assert_eq!(a["directFocus"], false);
    assert!(a["selection"].is_object());
}

#[test]
fn reference_reading_stays_in_its_book_and_cannot_drive_the_editor() {
    let (host, mut pack) = fixture();
    pack["references"] = json!([{"id":"manual.routing","title":"Add a room return",
        "keywords":["reverb", "shared space"],
        "passages":["Choose Add Room Return to share reverb.", "Add a send on each track.", "Listen before applying."]}]);
    let run = |request: Value| -> Result<Value, String> {
        let raw = manual(
            host.to_string().as_bytes(),
            pack.to_string().as_bytes(),
            request.to_string().as_bytes(),
        )?;
        Ok(serde_json::from_str(&raw).unwrap())
    };
    let answer = run(json!({"scope":"private-doc","text":"How do I add reverb?"})).unwrap();
    assert!(answer["answer"].is_null());
    let page = &answer["reference"];
    assert_eq!(page["source"]["id"], "manual.routing");
    assert_eq!(page["focus"], 0);
    assert_eq!(
        page["selection"]["candidates"],
        pack["references"][0]["passages"]
    );
    assert!(!page["selection"].to_string().contains("private-doc"));
    assert!(page.get("steps").is_none() && page.get("target").is_none());
    let next = run(json!({"scope":"private-doc","text":"what next?","bookmark":page["bookmark"]}))
        .unwrap();
    assert_eq!(next["reference"]["focus"], 1);
    assert!(next["reference"]["selection"].is_null());
    for field in ["app", "platform", "revision", "scope", "version", "locale"] {
        let mut old = page["bookmark"].clone();
        old[field] = json!("different");
        let result =
            run(json!({"scope":"private-doc","text":"what next?","bookmark":old})).unwrap();
        assert!(result["reference"].is_null(), "reused stale {field}");
    }
    assert!(run(json!({"scope":"doc","topic":"manual.routing"})).is_err());
    let browse = run(json!({"scope":"doc","topic":"manual.routing","browse":true})).unwrap();
    assert_eq!(browse["reference"]["source"], page["source"]);
    assert!(browse["reference"]["selection"].is_null());
    // Same registry, different embedded bytes must invalidate the cached book.
    pack["references"][0]["target"] = json!("volume");
    assert!(manual(
        host.to_string().as_bytes(),
        pack.to_string().as_bytes(),
        br#"{"scope":"doc","catalog":true}"#
    )
    .is_err());
}

#[test]
fn matching_preserves_meaning_and_prefers_a_guided_task_on_a_tie() {
    let (host, mut pack) = fixture();
    pack["references"] = json!([
        {"id":"manual.noise","title":"Remove noise","passages":["Select the background noise."]},
        {"id":"manual.blank","title":"Blank","passages":["Start an empty canvas."]},
        {"id":"manual.gain","title":"Gain","passages":["Use the gain slider."]},
        {"id":"manual.guides","title":"Alignment guides","keywords":["guide"],"passages":["Open Guides and enter the coordinate."]}
    ]);
    let ask = |text: &str| {
        let raw = manual(
            host.to_string().as_bytes(),
            pack.to_string().as_bytes(),
            json!({"scope":"doc","text":text}).to_string().as_bytes(),
        )
        .unwrap();
        serde_json::from_str::<Value>(&raw).unwrap()
    };
    for q in ["remove voice", "black", "where do I see the weather?"] {
        let answer = ask(q);
        assert!(
            answer["reference"].is_null() && answer["answer"].is_null(),
            "{q}"
        );
    }
    assert_eq!(
        ask("How do I add a guide?")["reference"]["source"]["id"],
        "manual.guides"
    );
    assert_eq!(
        ask("How do I remove noise?")["reference"]["source"]["id"],
        "manual.noise"
    );
    assert_eq!(ask("Explain gain")["answer"]["source"]["id"], "gain");
}
