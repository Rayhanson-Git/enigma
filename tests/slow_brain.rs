//! acceptance/slow_brain.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use enigma_mcp::store::Store;
use serde_json::{Value, json};

fn set(f: &Fix, sw: Value) {
    std::fs::write(f.rig.state.join("switches.json"), common::lite_with(sw).to_string()).unwrap();
}

fn claims(f: &Fix, rel: &str, anchor: &str, texts: &[&str]) {
    let rows: Vec<(String, String, String)> = texts.iter().enumerate().map(|(i, t)| ("claim".to_string(), t.to_string(), format!("h-{rel}-{anchor}-{i}"))).collect();
    Store::open(&f.rig.state).unwrap().put_keys(rel, anchor, &rows).unwrap();
}

fn build(f: &Fix) -> String {
    enigma_mcp::facts::build(&enigma_mcp::vault::Vault::open(f.vault.path()).unwrap(), &f.rig.state, "2026-11-19").unwrap()
}

/// The sea chat (t1, t3, t5 dated 2026-01-01..03) in the store, with claims on all three exchanges.
fn fix() -> Fix {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat())]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    claims(&f, "Chats/Sea.md", "t1", &["2026-01-01: The harbour pilot is Ana."]);
    claims(&f, "Chats/Sea.md", "t3", &["Buoys float in the bay", "2026-01-02: api_key = sk_live_abcdefghijklmnopqrstuv"]);
    claims(&f, "Chats/Sea.md", "t5", &["2026-01-03: the HARBOUR pilot is Ana"]);
    f
}

fn hit_facts(f: &Fix) -> Vec<Value> {
    let hits = f.search("harbour pilot", None);
    hits.iter().find(|h| h["path"] == "Chats/Sea.md").and_then(|h| h["facts"].as_array().cloned()).unwrap_or_default()
}

#[test]
fn slow_brain_sb_01() {
    let f = fix();
    let before = std::fs::read(f.vault.path().join("Chats/Sea.md")).unwrap();
    assert_eq!(build(&f), "facts: 2 fact(s) from 3 source(s)");
    let ledger = enigma_mcp::facts::load(&f.rig.state);
    let pilot = ledger.iter().find(|x| x.fact.contains("pilot")).unwrap();
    assert_eq!(pilot.fact, "The harbour pilot is Ana.", "the first statement's words");
    let dates: Vec<(Option<&str>, Option<&str>)> = pilot.sources.iter().map(|s| (s.date.as_deref(), s.stated.as_deref())).collect();
    assert_eq!(dates, [(Some("2026-01-01 10:00:00"), Some("2026-01-01")), (Some("2026-01-03 10:00:00"), Some("2026-01-03"))]);
    let buoys = ledger.iter().find(|x| x.fact.contains("Buoys")).unwrap();
    assert_eq!((buoys.sources[0].date.as_deref(), buoys.sources[0].stated.as_deref()), (Some("2026-01-02 10:00:00"), None));
    assert!(!std::fs::read_to_string(f.rig.state.join(enigma_mcp::facts::FILE)).unwrap().contains("sk_live"), "a secret never becomes a fact");
    assert_eq!(std::fs::read(f.vault.path().join("Chats/Sea.md")).unwrap(), before, "no note changes");
    build(&f);
    assert_eq!(enigma_mcp::facts::load(&f.rig.state), ledger, "a second night changes nothing");
}

#[test]
fn slow_brain_sb_02() {
    let f = fix();
    build(&f);
    set(&f, json!({"search_lane": "on", "facts": "off"}));
    let off = f.search("harbour pilot", None);
    assert!(off.iter().all(|h| h.get("facts").is_none()));
    set(&f, json!({"search_lane": "on", "facts": "on"}));
    let on = f.search("harbour pilot", None);
    let stripped: Vec<Value> = on.iter().map(|h| { let mut h = h.clone(); h.as_object_mut().unwrap().remove("facts"); h }).collect();
    assert_eq!(stripped, off, "facts sit beside what was said");
    assert_eq!(
        hit_facts(&f),
        [
            json!({"fact": "The harbour pilot is Ana.", "date": "2026-01-03", "source": "Chats/Sea.md#t5", "evidence": 2}),
            json!({"fact": "Buoys float in the bay", "date": "2026-01-02", "source": "Chats/Sea.md#t3", "evidence": 1}),
        ]
    );
}

#[test]
fn slow_brain_sb_03() {
    let f = fix();
    build(&f);
    let ledger = enigma_mcp::facts::load(&f.rig.state);
    // the store rebuilt without keys: tonight sees no claim, the ledger keeps every source
    let mut s = Store::open(&f.rig.state).unwrap();
    for a in ["t1", "t3", "t5"] {
        s.put_keys("Chats/Sea.md", a, &[]).unwrap();
    }
    build(&f);
    assert_eq!(enigma_mcp::facts::load(&f.rig.state), ledger);
    // archived: the ledger is unchanged, the reader sees the older source; a tick brings the newer one back
    claims(&f, "Chats/Sea.md", "t5", &["2026-01-03: the HARBOUR pilot is Ana"]);
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Sea#t5]] 2026-11-19\n");
    build(&f);
    assert_eq!(enigma_mcp::facts::load(&f.rig.state), ledger);
    set(&f, json!({"search_lane": "on", "facts": "on"}));
    let pilot = hit_facts(&f).into_iter().find(|x| x["fact"].as_str().unwrap().contains("pilot")).unwrap();
    assert_eq!((pilot["source"].as_str(), pilot["evidence"].as_u64()), (Some("Chats/Sea.md#t1"), Some(1)));
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [x] [[Chats/Sea#t5]] 2026-11-19\n");
    assert_eq!(hit_facts(&f)[0]["source"], "Chats/Sea.md#t5");
}

#[test]
fn slow_brain_sb_04() {
    let f = fix();
    build(&f);
    let mut s = Store::open(&f.rig.state).unwrap();
    s.put_keys("Chats/Sea.md", "t5", &[("context".into(), "the pilot".into(), "hc".into())]).unwrap();
    build(&f);
    let pilot = enigma_mcp::facts::load(&f.rig.state).into_iter().find(|x| x.fact.contains("pilot")).unwrap();
    assert!(pilot.sources.iter().any(|x| x.anchor == "t5" && x.removed), "{pilot:?}");
    set(&f, json!({"search_lane": "on", "facts": "on"}));
    let pilot_source = |f: &Fix| hit_facts(f).into_iter().find(|x| x["fact"].as_str().unwrap().contains("pilot")).map(|x| x["source"].clone());
    assert_eq!(pilot_source(&f), Some(json!("Chats/Sea.md#t1")), "t5's source is removed");
    claims(&f, "Chats/Sea.md", "t5", &["2026-01-03: the HARBOUR pilot is Ana"]);
    build(&f);
    assert_eq!(pilot_source(&f), Some(json!("Chats/Sea.md#t5")), "stated again: back");
}

#[test]
fn slow_brain_sb_05() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat())]);
    f.serve();
    // the store's rows for the chat, with t3's date missing
    let text = std::fs::read_to_string(f.vault.path().join("Chats/Sea.md")).unwrap();
    let rows: Vec<enigma_mcp::store::Row> = enigma_mcp::passages::split("Chats/Sea.md", &text, enigma_mcp::night_embed::MAX_CHARS)
        .into_iter()
        .map(|p| enigma_mcp::store::Row { hash: format!("w-{}", p.anchor), date: if p.anchor == "t3" { None } else { p.date }, anchor: p.anchor, kind: "chat".into() })
        .collect();
    Store::open(&f.rig.state).unwrap().replace("Chats/Sea.md", "hash", &rows).unwrap();
    claims(&f, "Chats/Sea.md", "t1", &["The pilot boat is red"]);
    claims(&f, "Chats/Sea.md", "t3", &["The lighthouse lens turns"]);
    claims(&f, "Chats/Sea.md", "t5", &["The harbour pilot is Ana"]);
    build(&f);
    let per = enigma_mcp::facts::by_note(&f.rig.state, &Default::default());
    let order: Vec<(&str, &Value)> = per["Chats/Sea.md"].iter().map(|x| (x["fact"].as_str().unwrap(), &x["date"])).collect();
    assert_eq!(order, [("The harbour pilot is Ana", &json!("2026-01-03")), ("The pilot boat is red", &json!("2026-01-01")), ("The lighthouse lens turns", &Value::Null)]);
}

#[test]
fn slow_brain_sb_06() {
    let mut s = String::from("# Long chat\n\n");
    for i in 0..24 {
        s.push_str(&format!("### {}. User - 2026-01-01 10:{:02}:00\n\nquestion {i} about freight\n\n### {}. Assistant - 2026-01-01 10:{:02}:05\n\nanswer {i}\n\n", 2 * i + 1, i, 2 * i + 2, i));
    }
    let mut f = Fix::new(&[("Chats/Long.md", &s)]);
    f.serve();
    f.store("Chats/Long.md", &f.model(), &[]);
    let mut st = Store::open(&f.rig.state).unwrap();
    st.put_keys("Chats/Long.md", "t3", &[("value".into(), "1".into(), "v".into()), ("value2".into(), "1".into(), "w".into()), ("claim".into(), "The depot opens at six".into(), "c1".into())]).unwrap();
    st.put_keys("Chats/Long.md", "t7", &[("claim".into(), "the depot opens at six".into(), "c2".into())]).unwrap();
    build(&f);
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    set(&f, json!({"facts": "on"}));
    assert!(enigma_mcp::archive::propose(&v, &f.rig.state, false, "2026-11-19").unwrap().is_empty(), "restated: protected");
    set(&f, json!({"facts": "off"}));
    assert_eq!(enigma_mcp::archive::propose(&v, &f.rig.state, false, "2026-11-19").unwrap(), ["- [ ] [[Chats/Long#t3]] 2026-11-19"]);
}

#[test]
fn slow_brain_sb_07() {
    let f = fix();
    let bin = tempfile::tempdir().unwrap();
    let calls = bin.path().join("calls.log");
    for name in ["claude", "codex"] {
        let p = bin.path().join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho {name} >> '{}'\n", calls.display())).unwrap();
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    // under full, since the night's stages do nothing under lite (20 §4); the stages full turns on are written off
    std::fs::write(f.rig.state.join("switches.json"), json!({"facts": "on", "profile_refresh": "off", "self_test": "off"}).to_string()).unwrap();
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap_or_default());
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .args(["stages", f.vault.path().to_str().unwrap(), "--state-dir", f.rig.state.to_str().unwrap(), "--attended"])
        .env("PATH", path)
        .env_remove("ENIGMA_VAULT_PATH")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("facts: 2 fact(s) from 3 source(s)"), "{out} {}", String::from_utf8_lossy(&o.stderr));
    assert!(!calls.exists(), "no cloud call");
}

// ------------------------------------------------------------- similar notes on write

fn texts(r: &Value) -> String {
    r["content"].as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn slow_brain_sb_08() {
    let d = common::vault_with(&[("Projects/Freight.md", "# Freight rates\n\nfreight rates rose at the harbour this spring\n")]);
    let state = tempfile::tempdir().unwrap();
    let mut m = common::Mcp::vault(d.path(), state.path(), &[]);
    let off = texts(&m.call("capture", json!({"content": "freight rates rose again"})));
    assert!(off.starts_with("Claude/Inbox/") && !off.contains('\n'), "{off}");
    std::fs::write(state.path().join("switches.json"), json!({"similar_on_write": "on"}).to_string()).unwrap();
    for (tool, args) in [
        ("capture", json!({"content": "freight rates rose again"})),
        ("log_session", json!({"title": "Freight check", "content": "freight rates rose again", "project": "harbour"})),
        ("upsert_concept", json!({"name": "Freight", "content": "freight rates rose again"})),
    ] {
        let reply = texts(&m.call(tool, args));
        let (written, similar) = reply.split_once('\n').unwrap_or_else(|| panic!("{tool}: {reply}"));
        assert!(d.path().join(written).is_file(), "{tool}: {written}");
        assert!(similar.starts_with("Similar notes: ") && similar.contains("Projects/Freight.md"), "{tool}: {similar}");
        assert!(!similar.contains(written), "{tool}: never the note just written");
    }
    m.close();
}

#[test]
fn slow_brain_sb_09() {
    let d = common::vault_with(&[("Projects/Freight.md", "# Freight\n\nfreight rates\n")]);
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("switches.json"), "{not json").unwrap();
    let mut m = common::Mcp::vault(d.path(), state.path(), &[]);
    let reply = texts(&m.call("capture", json!({"content": "freight rates"})));
    assert!(reply.starts_with("Claude/Inbox/") && !reply.contains('\n'), "{reply}");
    m.close();
}

// ------------------------------------------------------------- the focus by small checked edits

struct Night(std::sync::Mutex<Vec<Value>>);
impl enigma_mcp::extractor::Complete for Night {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn complete_json(&self, _prompt: &str) -> enigma_mcp::error::Result<Value> {
        let mut q = self.0.lock().unwrap();
        Ok(if q.is_empty() { json!({"edits": []}) } else { q.remove(0) })
    }
}

fn profile_with(focus: &[&str]) -> String {
    let stable: String = (1..=17).map(|i| format!("- Fact {i:02}: a lasting thing about the owner, number {i}.\n")).collect();
    let f: String = focus.iter().map(|l| format!("- {l}\n")).collect();
    format!("# Profile\n\n## Who he is\n{stable}\n## Current focus\n{f}\n## Rules\n- Never send without a yes.\n")
}

fn edit_setup(focus: &[&str]) -> (tempfile::TempDir, tempfile::TempDir) {
    let d = common::mini_vault();
    common::write_file(d.path(), "Claude/Sessions/2026-11-18 Harbour.md", "Started the harbour project.");
    common::write_file(d.path(), "Claude/Inbox/2026-11-18.md", "- 10:00 a passing thought");
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"seal": "on", "profile_refresh": "on", "focus_edits": "on"}).to_string()).unwrap();
    enigma_mcp::profile::publish(st.path(), &profile_with(focus)).unwrap();
    (d, st)
}

fn night(d: &tempfile::TempDir, st: &tempfile::TempDir, reply: Value, day: i64) -> String {
    let v = enigma_mcp::vault::Vault::open(d.path()).unwrap();
    let now = common::plus_days(&common::now(), day);
    enigma_mcp::focus::refresh(&v, st.path(), &Night(std::sync::Mutex::new(vec![reply])), &now).unwrap()
}

#[test]
fn slow_brain_sb_10() {
    let (d, st) = edit_setup(&["Fact 18: shipping the router.", "Fact 19: drafting the ledger.", "Reading about tides."]);
    let before = enigma_mcp::profile::published(st.path()).unwrap();
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    let reply = json!({"edits": [
        {"op": "add", "new": "Starting the harbour project.", "source": src},
        {"op": "remove", "old": "Reading about tides.", "source": src},
        {"op": "replace", "old": "Not a focus line.", "new": "x", "source": src},
        {"op": "add", "new": "From the inbox.", "source": "Claude/Inbox/2026-11-18.md"},
        {"op": "add", "new": "two\nlines", "source": src},
    ]});
    assert_eq!(night(&d, &st, reply, 0), "focus: 2 checked edit(s) applied; 0 new proposal(s)");
    let after = enigma_mcp::profile::published(st.path()).unwrap();
    let focus = |p: &str| p[p.find("## Current focus").unwrap()..p.find("## Rules").unwrap()].to_string();
    assert_eq!(focus(&after), "## Current focus\n- Fact 18: shipping the router.\n- Fact 19: drafting the ledger.\n- Starting the harbour project.\n\n", "the blank line stays");
    assert_eq!(after.replace(&focus(&after), ""), before.replace(&focus(&before), ""), "every other section is byte-identical");
    let log = std::fs::read_to_string(st.path().join("profile/notices.log")).unwrap();
    assert_eq!(log.lines().count(), 2, "{log}");
    assert_eq!(std::fs::read_dir(st.path().join("profile/history")).unwrap().count(), 1);
    // each refusal on its own: an Inbox source, a line with a line break (a lone carriage return is one), a line over 240 characters
    for bad in [
        json!({"op": "add", "new": "From the inbox.", "source": "Claude/Inbox/2026-11-18.md"}),
        json!({"op": "add", "new": "two\nlines", "source": src}),
        json!({"op": "add", "new": "two\rlines", "source": src}),
        json!({"op": "add", "new": "x".repeat(241), "source": src}),
    ] {
        assert_eq!(night(&d, &st, json!({"edits": [bad]}), 0), "focus: 0 checked edit(s) applied; 0 new proposal(s)");
    }
    // a full focus refuses an add
    let full = json!({"edits": [{"op": "add", "new": "four", "source": src}, {"op": "add", "new": "five", "source": src}, {"op": "add", "new": "six", "source": src}]});
    night(&d, &st, full, 1);
    assert_eq!(focus(&enigma_mcp::profile::published(st.path()).unwrap()).lines().filter(|l| !l.is_empty()).count(), 1 + 5);
}

#[test]
fn slow_brain_sb_11() {
    let long = "a long line about the current week's work that takes up a fair share of the profile's characters";
    let focus: Vec<String> = (18..=20).map(|i| format!("Fact {i}: {long}")).chain([format!("Extra: {long}"), format!("More: {long}")]).collect();
    let refs: Vec<&str> = focus.iter().map(String::as_str).collect();
    let (d, st) = edit_setup(&refs);
    let reference = enigma_mcp::profile::published(st.path()).unwrap();
    let floor = reference.chars().count() as f64 * 0.8;
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    let mut refused = 0;
    for n in 0..30 {
        let current = enigma_mcp::profile::published(st.path()).unwrap();
        let lines: Vec<String> = current[current.find("## Current focus").unwrap()..current.find("## Rules").unwrap()].lines().skip(1).filter(|l| !l.is_empty()).map(|l| l.trim_start_matches("- ").to_string()).collect();
        // the stand-in shrinks: remove the first focus line and shorten the next one, every night
        let mut edits = vec![];
        if let Some(first) = lines.first() {
            edits.push(json!({"op": "remove", "old": first, "source": src}));
        }
        if let Some(second) = lines.get(1) {
            edits.push(json!({"op": "replace", "old": second, "new": "short", "source": src}));
        }
        let line = night(&d, &st, json!({"edits": edits}), n);
        refused += usize::from(line.starts_with("profile refresh refused"));
        let now = enigma_mcp::profile::published(st.path()).unwrap();
        assert!(now.chars().count() as f64 >= floor, "night {n}: shrank past 20% of the reference");
        let stated = (1..=20).filter(|i| now.contains(&format!("Fact {i:02}:")) || now.contains(&format!("Fact {i}:"))).count();
        assert!(stated >= 16, "night {n}: {stated} of 20 facts");
    }
    assert!(refused > 0, "the guard had to refuse at least one night");
    assert_eq!(std::fs::read_to_string(st.path().join("profile/reference.md")).unwrap(), reference, "the first edit night pinned the published profile");
}

#[test]
fn slow_brain_sb_29() {
    // 31 §5: a checked edit touches the Current focus only. With that section empty and the next heading right
    // under it, the lines of the next section are not the focus.
    let d = common::mini_vault();
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    common::write_file(d.path(), src, "Started the harbour project.");
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"seal": "on", "profile_refresh": "on", "focus_edits": "on"}).to_string()).unwrap();
    let profile = "# Profile\n\n## Current focus\n## Who he is\n- He lives in New York.\n";
    enigma_mcp::profile::publish(st.path(), profile).unwrap();
    let reply = json!({"edits": [
        {"op": "replace", "old": "He lives in New York.", "new": "He lives elsewhere.", "source": src},
        {"op": "remove", "old": "## Who he is", "source": src},
    ]});
    let line = night(&d, &st, reply, 0);
    assert_eq!(enigma_mcp::profile::published(st.path()).unwrap(), profile, "a line outside the focus was edited: {line}");
    assert!(line.starts_with("focus: 0 checked edit(s) applied"), "{line}");
    // an add still lands in the focus, above the next heading
    let line = night(&d, &st, json!({"edits": [{"op": "add", "new": "Starting the harbour project.", "source": src}]}), 0);
    assert_eq!(enigma_mcp::profile::published(st.path()).unwrap(), "# Profile\n\n## Current focus\n- Starting the harbour project.\n## Who he is\n- He lives in New York.\n", "{line}");
}

#[test]
fn slow_brain_sb_31() {
    // 31 §5: only growth past a limit is refused, so a focus the owner published over one can still shrink
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    let (d, st) = edit_setup(&["Item 1.", "Item 2.", "Item 3.", "Item 4.", "Item 5.", "Item 6.", "Item 7."]);
    let reply = json!({"edits": [
        {"op": "remove", "old": "Item 1.", "source": src},
        {"op": "replace", "old": "Item 2.", "new": "Item 2, with more said about it.", "source": src},
        {"op": "add", "new": "Item 8.", "source": src},
    ]});
    assert_eq!(night(&d, &st, reply, 0), "focus: 2 checked edit(s) applied; 0 new proposal(s)");
    let after = enigma_mcp::profile::published(st.path()).unwrap();
    assert!(after.contains("## Current focus\n- Item 2, with more said about it.\n- Item 3.\n- Item 4.\n- Item 5.\n- Item 6.\n- Item 7.\n\n## Rules"), "{after}");
    // the same for the characters: far over 1,200, a longer line is refused and a shorter one applies, though the focus stays over
    let long: Vec<String> = (1..=4).map(|i| format!("Long {i}: {}", "x".repeat(420))).collect();
    let (d, st) = edit_setup(&[&long[0], &long[1], &long[2], &long[3], "Short."]);
    let reply = json!({"edits": [
        {"op": "replace", "old": "Short.", "new": "Not as short as it was.", "source": src},
        {"op": "replace", "old": long[0], "new": "Long 1, cut down.", "source": src},
    ]});
    assert_eq!(night(&d, &st, reply, 0), "focus: 1 checked edit(s) applied; 0 new proposal(s)");
    let after = enigma_mcp::profile::published(st.path()).unwrap();
    assert!(after.contains("## Current focus\n- Long 1, cut down.\n") && after.contains("- Short.\n\n## Rules"), "{after}");
}

#[test]
fn slow_brain_sb_12() {
    for on in [true, false] {
        let st = tempfile::tempdir().unwrap();
        std::fs::write(st.path().join("switches.json"), json!({"focus_edits": if on { "on" } else { "off" }}).to_string()).unwrap();
        let draft = st.path().join("draft.md");
        std::fs::write(&draft, "# Profile\n\n## Who he is\n- He builds Enigma.\n").unwrap();
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-mcp"))
            .args(["profile", "publish", draft.to_str().unwrap()])
            .env("ENIGMA_STATE_DIR", st.path())
            .env_remove("ENIGMA_VAULT_PATH")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(b"publish\n").unwrap();
        assert!(child.wait().unwrap().success());
        let reference = st.path().join("profile/reference.md");
        assert_eq!(reference.exists(), on);
        if on {
            assert_eq!(std::fs::read_to_string(reference).unwrap(), enigma_mcp::profile::published(st.path()).unwrap());
        }
    }
}

// ------------------------------------------------------------- the nightly self-test

fn later() -> std::time::SystemTime {
    std::time::SystemTime::now() + std::time::Duration::from_secs(60)
}

fn self_test(f: &Fix) -> String {
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    enigma_mcp::selftest::run(&v, &f.rig.state, f.helper.as_ref().unwrap(), later(), "2026-11-19").unwrap()
}

/// Ten one-exchange chats whose rows match the fake server's every query, and Z with three exchanges that match none.
fn probe_fix() -> Fix {
    let mut f = probe_notes();
    f.serve();
    f
}

/// probe_fix's chats and switch, with no model server started.
fn probe_notes() -> Fix {
    let decoys: Vec<(String, String)> = (0..10).map(|i| (format!("Chats/D{i}.md"), chat(&[&format!("decoy question {i} about tides"), "answer"]))).collect();
    let mut notes: Vec<(&str, &str)> = decoys.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let z = three_chat();
    notes.push(("Chats/Z.md", &z));
    let f = Fix::new(&notes);
    f.rig.behave(json!({"fixed": Q}));
    for (p, _) in &decoys {
        f.store_or(p, &f.model(), &[], &Q);
    }
    f.store("Chats/Z.md", &f.model(), &[]);
    set(&f, json!({"self_test": "on"}));
    f
}

#[test]
fn slow_brain_sb_13() {
    let f = probe_fix();
    let before = std::fs::read(f.vault.path().join("Chats/Z.md")).unwrap();
    assert_eq!(self_test(&f), "self-test: 13 probe(s), 3 missed and queued for new keys, 0 changed chat(s) left");
    assert_eq!(enigma_mcp::selftest::queue(&f.rig.state), ["Chats/Z.md#t1", "Chats/Z.md#t3", "Chats/Z.md#t5"]);
    assert_eq!(self_test(&f), "self-test: 0 probe(s), 0 missed and queued for new keys, 0 changed chat(s) left");
    assert_eq!(enigma_mcp::selftest::queue(&f.rig.state).len(), 3, "queued once each");
    assert_eq!(std::fs::read(f.vault.path().join("Chats/Z.md")).unwrap(), before);
}

#[test]
fn slow_brain_sb_14() {
    let mut big = String::from("# Big\n\n");
    for i in 0..24 {
        big.push_str(&format!("### {}. User - 2026-01-01 10:{i:02}:00\n\nquestion number {i} about the harbour\n\n### {}. Assistant - 2026-01-01 10:{i:02}:05\n\nanswer {i}\n\n", 2 * i + 1, 2 * i + 2));
    }
    let mut f = Fix::new(&[("Chats/Big.md", &big)]);
    f.serve();
    f.store("Chats/Big.md", &f.model(), &[]);
    set(&f, json!({"self_test": "on"}));
    // at most 5 a note a night; the note goes on from where it stopped, and is done after its last exchange
    let lines: Vec<String> = (0..6).map(|_| self_test(&f)).collect();
    assert_eq!(lines[0], "self-test: 5 probe(s), 0 missed and queued for new keys, 1 changed chat(s) left");
    assert_eq!(lines[4], "self-test: 4 probe(s), 0 missed and queued for new keys, 0 changed chat(s) left", "{lines:?}");
    assert_eq!(lines[5], "self-test: 0 probe(s), 0 missed and queued for new keys, 0 changed chat(s) left");
    // a second long chat is not starved by the first
    let mut two = String::from("# Two\n\n");
    for i in 0..12 {
        two.push_str(&format!("### {}. User - 2026-01-02 10:{i:02}:00\n\nsecond chat question {i}\n\n### {}. Assistant - 2026-01-02 10:{i:02}:05\n\nanswer {i}\n\n", 2 * i + 1, 2 * i + 2));
    }
    common::write_file(f.vault.path(), "Chats/Big.md", &(big.clone() + "\n"));
    common::write_file(f.vault.path(), "Chats/Two.md", &two);
    f.store("Chats/Big.md", &f.model(), &[]);
    f.store("Chats/Two.md", &f.model(), &[]);
    assert_eq!(self_test(&f), "self-test: 10 probe(s), 0 missed and queued for new keys, 2 changed chat(s) left");
}

struct Keyer(std::sync::Mutex<Vec<String>>);
impl enigma_mcp::extractor::Complete for Keyer {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn complete_json(&self, prompt: &str) -> enigma_mcp::error::Result<Value> {
        let anchors: Vec<String> = prompt.lines().filter_map(|l| l.strip_prefix("--- exchange ").and_then(|r| r.strip_suffix(" ---")).map(String::from)).collect();
        self.0.lock().unwrap().extend(anchors.iter().cloned());
        Ok(json!({"exchanges": anchors.iter().map(|a| json!({"anchor": a, "context": format!("new context {a}"), "value": 3})).collect::<Vec<_>>()}))
    }
}

#[test]
fn slow_brain_sb_15() {
    let f = probe_fix();
    self_test(&f);
    let mut s = Store::open(&f.rig.state).unwrap();
    s.put_keys("Chats/Z.md", "t3", &[("context".into(), "old context".into(), "old".into())]).unwrap();
    for i in 0..10 {
        s.put_keys(&format!("Chats/D{i}.md"), "t1", &[("context".into(), "keyed".into(), format!("k{i}"))]).unwrap();
    }
    set(&f, json!({"self_test": "on", "seal": "on"}));
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let keyer = Keyer(std::sync::Mutex::new(vec![]));
    enigma_mcp::keys::stage(&v, &f.rig.state, &f.model(), &keyer, later()).unwrap();
    let sent = keyer.0.lock().unwrap().clone();
    assert_eq!(sent.first().map(String::as_str), Some("t1"), "queued first: {sent:?}");
    assert!(sent.contains(&"t3".to_string()), "a queued exchange with keys is keyed again: {sent:?}");
    assert!(enigma_mcp::selftest::queue(&f.rig.state).is_empty(), "keyed ones leave the queue");
}

// ------------------------------------------------------------- the review's findings

fn passage_row(f: &Fix, rel: &str, anchor: &str) {
    let text = std::fs::read_to_string(f.vault.path().join(rel)).unwrap();
    let p = enigma_mcp::passages::split(rel, &text, enigma_mcp::night_embed::MAX_CHARS).into_iter().find(|p| p.anchor == anchor).unwrap();
    let h = enigma_mcp::store::sha256_hex(p.text.as_bytes());
    let mut s = Store::open(&f.rig.state).unwrap();
    let mut rows: Vec<(String, String, String)> = vec![];
    // keep the exchange's claims, add the text hash the keys stage records
    for (path, a, t, _) in s.claims().unwrap() {
        if path == rel && a == anchor {
            rows.push(("claim".into(), t, format!("c-{}", rows.len())));
        }
    }
    rows.push(("passage".into(), h.clone(), format!("passage:{h}")));
    s.put_keys(rel, anchor, &rows).unwrap();
}

#[test]
fn slow_brain_sb_16() {
    // an exchange edited after it was keyed: its claim is not current, and is shown again once keyed again
    let f = fix();
    passage_row(&f, "Chats/Sea.md", "t5");
    build(&f);
    set(&f, json!({"search_lane": "on", "facts": "on"}));
    assert_eq!(hit_facts(&f)[0]["source"], "Chats/Sea.md#t5");
    let edited = three_chat().replace("Tell me about the harbour pilot", "Tell me about the breakwater lights");
    common::write_file(f.vault.path(), "Chats/Sea.md", &edited);
    build(&f);
    let pilot = enigma_mcp::facts::load(&f.rig.state).into_iter().find(|x| x.fact.contains("pilot")).unwrap();
    assert!(pilot.sources.iter().any(|s| s.anchor == "t5" && s.removed), "{pilot:?}");
    // a deleted turn: the exchange left the store, its source is gone (kept, not shown)
    let f = fix();
    build(&f);
    let text = std::fs::read_to_string(f.vault.path().join("Chats/Sea.md")).unwrap();
    let rows: Vec<enigma_mcp::store::Row> = enigma_mcp::passages::split("Chats/Sea.md", &text, enigma_mcp::night_embed::MAX_CHARS)
        .into_iter()
        .filter(|p| p.anchor != "t5")
        .map(|p| enigma_mcp::store::Row { hash: format!("w-{}", p.anchor), anchor: p.anchor, kind: "chat".into(), date: p.date })
        .collect();
    Store::open(&f.rig.state).unwrap().replace("Chats/Sea.md", "h2", &rows).unwrap();
    build(&f);
    let pilot = enigma_mcp::facts::load(&f.rig.state).into_iter().find(|x| x.fact.contains("pilot")).unwrap();
    assert!(pilot.sources.iter().any(|s| s.anchor == "t5" && s.gone && !s.removed), "kept, gone: {pilot:?}");
    let per = enigma_mcp::facts::by_note(&f.rig.state, &Default::default());
    let shown = per["Chats/Sea.md"].iter().find(|x| x["fact"].as_str().unwrap().contains("pilot")).unwrap();
    assert_eq!((shown["source"].as_str(), shown["evidence"].as_u64()), (Some("Chats/Sea.md#t1"), Some(1)));
}

#[test]
fn slow_brain_sb_17() {
    let f = fix();
    let file = f.rig.state.join(enigma_mcp::facts::FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "{not a ledger").unwrap();
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    assert!(enigma_mcp::facts::build(&v, &f.rig.state, "2026-11-19").is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{not a ledger", "left as it is");
}

#[test]
fn slow_brain_sb_18() {
    let text = "# Day\n\n### 1. User - 2026-03-01 10:00:00\n\nwhen is the review\n\n### 2. Assistant - 2026-03-01 10:00:05\n\non tuesday\n\n### 3. User - 2026-03-01 15:00:00\n\nand now\n\n### 4. Assistant - 2026-03-01 15:00:05\n\nmoved to thursday\n\n";
    let mut f = Fix::new(&[("Chats/Day.md", text)]);
    f.serve();
    f.store("Chats/Day.md", &f.model(), &[]);
    claims(&f, "Chats/Day.md", "t1", &["2026-03-01: The review is on Tuesday"]);
    claims(&f, "Chats/Day.md", "t3", &["2026-03-01: The review is on Thursday"]);
    build(&f);
    let per = enigma_mcp::facts::by_note(&f.rig.state, &Default::default());
    assert_eq!(per["Chats/Day.md"][0]["fact"], "The review is on Thursday", "the later exchange of the same day first");
    assert_eq!(per["Chats/Day.md"][0]["date"], "2026-03-01");
}

#[test]
fn slow_brain_sb_19() {
    // keys stage: one anchor per pack; an edited exchange is keyed again with the ledger on
    let f = probe_fix();
    let mut s = Store::open(&f.rig.state).unwrap();
    for i in 0..9 {
        s.put_keys(&format!("Chats/D{i}.md"), "t1", &[("context".into(), "keyed".into(), format!("k{i}")), ("passage".into(), "stale".into(), format!("p{i}"))]).unwrap();
    }
    s.put_keys("Chats/Z.md", "t1", &[("context".into(), "old".into(), "zo".into())]).unwrap();
    std::fs::write(f.rig.state.join("selftest/queue.json").parent().map(|d| { std::fs::create_dir_all(d).unwrap(); f.rig.state.join("selftest/queue.json") }).unwrap(), json!([{"at": "Chats/Z.md#t1", "date": "2026-11-19"}]).to_string()).unwrap();
    set(&f, json!({"self_test": "on", "seal": "on", "facts": "on"}));
    struct Packs(std::sync::Mutex<Vec<Vec<String>>>);
    impl enigma_mcp::extractor::Complete for Packs {
        fn sealed(&self) -> bool {
            true // a stand-in: nothing leaves
        }
        fn complete_json(&self, prompt: &str) -> enigma_mcp::error::Result<Value> {
            let anchors: Vec<String> = prompt.lines().filter_map(|l| l.strip_prefix("--- exchange ").and_then(|r| r.strip_suffix(" ---")).map(String::from)).collect();
            self.0.lock().unwrap().push(anchors.clone());
            Ok(json!({"exchanges": anchors.iter().map(|a| json!({"anchor": a, "context": "c", "value": 3})).collect::<Vec<_>>()}))
        }
    }
    let packs = Packs(std::sync::Mutex::new(vec![]));
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    enigma_mcp::keys::stage(&v, &f.rig.state, &f.model(), &packs, later()).unwrap();
    let sent = packs.0.lock().unwrap().clone();
    for p in &sent {
        let unique: std::collections::HashSet<&String> = p.iter().collect();
        assert_eq!(unique.len(), p.len(), "one anchor per pack: {sent:?}");
    }
    assert!(sent.iter().flatten().filter(|a| *a == "t1").count() >= 10, "the queued Z#t1, the edited D0..D8#t1 and the unkeyed D9#t1: {sent:?}");
    let hashes = Store::open(&f.rig.state).unwrap().passage_hashes().unwrap();
    assert_ne!(hashes[&("Chats/D0.md".to_string(), "t1".to_string())], "stale", "keyed again: its text hash is recorded");
}

#[test]
fn slow_brain_sb_20() {
    // untouched focus lines keep their bytes, whatever their marks; `old` may carry its mark
    let d = common::mini_vault();
    common::write_file(d.path(), "Claude/Sessions/2026-11-18 Harbour.md", "Started the harbour project.");
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"seal": "on", "profile_refresh": "on", "focus_edits": "on"}).to_string()).unwrap();
    let profile = "# Profile\n\n## Current focus\n* Shipping V7\n* Reading tides\n\n## Rules\n- Never send without a yes.\n";
    enigma_mcp::profile::publish(st.path(), profile).unwrap();
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    let line = night(&d, &st, json!({"edits": [{"op": "replace", "old": "- Reading tides", "new": "Reading charts", "source": src}, {"op": "add", "new": "Harbour project", "source": src}]}), 0);
    assert_eq!(line, "focus: 2 checked edit(s) applied; 0 new proposal(s)");
    assert_eq!(enigma_mcp::profile::published(st.path()).unwrap(), "# Profile\n\n## Current focus\n* Shipping V7\n- Reading charts\n- Harbour project\n\n## Rules\n- Never send without a yes.\n");
}

#[test]
fn slow_brain_sb_21() {
    // a stale reference never freezes a night that changes nothing, a publish with edits off drops it,
    // and proposals that would cross the line are held
    let (d, st) = edit_setup(&["Fact 18: one.", "Fact 19: two."]);
    let profile = enigma_mcp::profile::published(st.path()).unwrap();
    std::fs::create_dir_all(st.path().join("profile")).unwrap();
    std::fs::write(st.path().join("profile/reference.md"), profile.repeat(3)).unwrap();
    assert_eq!(night(&d, &st, json!({"edits": []}), 0), "focus: 0 checked edit(s) applied; 0 new proposal(s)");
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    let reply = json!({"edits": [], "proposals": [{"old": "- Never send without a yes.", "new": "- Ask.", "source": src}]});
    night(&d, &st, reply, 0);
    let v = enigma_mcp::vault::Vault::open(d.path()).unwrap();
    let ticked = enigma_mcp::focus::proposals(st.path()).unwrap()[0]["id"].as_str().unwrap().to_string();
    enigma_mcp::focus::mark(st.path(), &ticked, true).unwrap();
    let notes = enigma_mcp::focus::apply(&v, st.path(), &common::plus_days(&common::now(), 1)).unwrap();
    assert!(notes[0].starts_with("proposals held"), "{notes:?}");
    assert_eq!(enigma_mcp::profile::published(st.path()).unwrap(), profile);
    std::fs::write(st.path().join("switches.json"), json!({"mode": "lite", "seal": "on", "focus_edits": "off"}).to_string()).unwrap();
    enigma_mcp::focus::owner_published(st.path(), &profile).unwrap();
    assert!(!st.path().join("profile/reference.md").exists(), "a publish with checked edits off drops the reference");
}

#[test]
fn slow_brain_sb_22() {
    // the model server fails mid-run: what was found is kept, the rest waits for the next night
    let f = probe_fix();
    f.rig.behave(json!({"fixed": Q, "fail_on": "lighthouses"}));
    let line = self_test(&f);
    assert!(line.contains("(stopped: "), "{line}");
    assert!(f.rig.state.join("selftest/seen.json").exists(), "progress was written");
    f.rig.behave(json!({"fixed": Q}));
    let next = self_test(&f);
    assert!(next.starts_with("self-test: 3 probe(s), 3 missed"), "Z's exchanges probed the next night: {next}");
}

#[test]
fn slow_brain_sb_23() {
    // archived exchanges' search keys never score (29 §1, with keys)
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat())]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[]);
    let hash = enigma_mcp::store::window_hash(&f.model(), "key: pilot");
    let s = Store::open(&f.rig.state).unwrap();
    s.put_vector(&hash, &f.model(), &Q).unwrap();
    drop(s);
    Store::open(&f.rig.state).unwrap().put_keys("Chats/Sea.md", "t5", &[("question".into(), "pilot".into(), hash)]).unwrap();
    set(&f, json!({"search_lane": "on", "search_keys": "on"}));
    let anchors = |f: &Fix| f.search("pilot", None).iter().flat_map(|h| h["anchors"].as_array().cloned().unwrap_or_default()).filter_map(|a| a.as_str().map(String::from)).collect::<Vec<_>>();
    assert_eq!(anchors(&f).first().map(String::as_str), Some("t5"), "found by its key");
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Sea#t5]] 2026-11-19\n");
    assert!(!anchors(&f).contains(&"t5".to_string()), "archived: its key never scores");
}

#[test]
fn slow_brain_sb_24() {
    let mut text = String::from("# Long\n\n");
    for i in 0..30 {
        text.push_str(&format!("### {}. User - 2026-02-{:02} 10:00:00\n\ntopic {i}\n\n### {}. Assistant - 2026-02-{:02} 10:00:05\n\nanswer {i}\n\n", 2 * i + 1, i % 28 + 1, 2 * i + 2, i % 28 + 1));
    }
    let mut f = Fix::new(&[("Chats/Long.md", &text)]);
    f.serve();
    f.store("Chats/Long.md", &f.model(), &[("t9", &Q)]);
    for i in 0..30 {
        claims(&f, "Chats/Long.md", &format!("t{}", 2 * i + 1), &[&format!("fact of exchange {i}")]);
    }
    build(&f);
    set(&f, json!({"search_lane": "on", "facts": "on"}));
    let hits = f.search("topic", None);
    let hit = hits.iter().find(|h| h["path"] == "Chats/Long.md").unwrap();
    assert_eq!(hit["anchors"][0], "t9", "{hit}");
    assert_eq!(hit["facts"][0]["fact"], "fact of exchange 4", "the exchange the hit points at comes first: {hit}");
    assert_eq!(hit["facts"].as_array().unwrap().len(), 3);
}

#[test]
fn slow_brain_sb_25() {
    let f = Fix::new(&[("Chats/Sea.md", &three_chat())]);
    f.store("Chats/Sea.md", "m:0", &[]);
    let mut s = Store::open(&f.rig.state).unwrap();
    s.put_keys("Chats/Sea.md", "t1", &[("question".into(), "q".into(), "hq".into()), ("value2".into(), "1".into(), "hv".into()), ("passage".into(), "abc".into(), "hp".into())]).unwrap();
    let missing: Vec<String> = s.keys_missing().unwrap().into_iter().map(|(h, _)| h).collect();
    assert_eq!(missing, ["hq"], "only the question is embedded");
    for h in ["hq", "hv", "hp"] {
        s.put_vector(h, "m:0", &Q).unwrap();
    }
    drop(s);
    let rows = enigma_mcp::lane::snapshot(&f.rig.state).unwrap();
    assert_eq!(rows.iter().filter(|r| r.kind == enigma_mcp::lane::KEY).count(), 1, "only the question scores");
}

#[test]
fn slow_brain_sb_26() {
    // 31 §7: a stage that ran up to the stages' stop still leaves the self-test its model server
    let f = probe_notes();
    // under full, since the night's stages do nothing under lite (20 §4); the stages full turns on are written off
    std::fs::write(f.rig.state.join("switches.json"), json!({"self_test": "on", "profile_refresh": "off", "facts": "off"}).to_string()).unwrap();
    let bin = tempfile::tempdir().unwrap();
    let calls = bin.path().join("calls.log");
    for name in ["claude", "codex"] {
        let p = bin.path().join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho {name} >> '{}'\n", calls.display())).unwrap();
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap_or_default());
    // one minute to the deadline and the default 10-minute EG2 slice: the stages' stop has already passed
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .args(["stages", f.vault.path().to_str().unwrap(), "--state-dir", f.rig.state.to_str().unwrap(), "--attended", "--minutes", "1"])
        .envs(f.rig.env())
        .env("PATH", path)
        .env_remove("ENIGMA_VAULT_PATH")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("self-test: 13 probe(s), 3 missed"), "{out} {}", String::from_utf8_lossy(&o.stderr));
    assert!(!calls.exists(), "no cloud call");
}

#[test]
fn slow_brain_sb_33() {
    // 27 §2: under full no lane is built in, so a stage that calls Claude itself makes no call until one is recorded
    let f = fix();
    let bin = tempfile::tempdir().unwrap();
    let calls = bin.path().join("calls.log");
    let claude = bin.path().join("claude");
    std::fs::write(&claude, format!("#!/bin/sh\necho claude >> '{}'\n", calls.display())).unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::create_dir_all(f.rig.state.join("profile")).unwrap();
    std::fs::write(enigma_mcp::profile::file(&f.rig.state), "# Me\n\n## Current focus\n- bread\n").unwrap();
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap_or_default());
    let stages = |switches: Value| {
        std::fs::write(f.rig.state.join("switches.json"), switches.to_string()).unwrap();
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
            .args(["stages", f.vault.path().to_str().unwrap(), "--state-dir", f.rig.state.to_str().unwrap(), "--attended"])
            .env("PATH", &path)
            .env_remove("ENIGMA_VAULT_PATH")
            .output()
            .unwrap();
        format!("{} {}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    };
    // profile_refresh is on by default under full, and a profile is published
    let off = json!({"self_test": "off", "facts": "off", "claude_bin": claude.to_str().unwrap()});
    let out = stages(off.clone());
    assert!(out.contains("focus: no cloud lane is recorded; no call was made (enigma-mcp switch extractor_lane claude)"), "{out}");
    assert!(!calls.exists(), "no lane: no cloud call");
    let mut on = off;
    on["extractor_lane"] = json!("claude");
    let out = stages(on);
    assert!(calls.exists(), "a recorded lane: the focus call is made: {out}");
}

#[test]
fn slow_brain_sb_27() {
    let f = fix();
    build(&f);
    set(&f, json!({"search_lane": "on", "facts": "on"}));
    assert_eq!(hit_facts(&f).len(), 2);
    common::write_file(f.vault.path(), "Chats/Bay.md", &chat(&["Where is the bay", "North of the harbour."]));
    f.store("Chats/Bay.md", &f.model(), &[]);
    claims(&f, "Chats/Bay.md", "t1", &["2026-02-01: The bay is north of the harbour", "2026-01-01: The harbour pilot is Ana."]);
    build(&f);
    let pilot = hit_facts(&f).into_iter().find(|x| x["fact"].as_str().unwrap().contains("pilot")).unwrap();
    assert_eq!(pilot["evidence"], 3, "the ledger built again is read again: {pilot}");
    let all = enigma_mcp::facts::all_by_note(&f.rig.state, &Default::default());
    assert_eq!(all.len(), 2);
    let named: std::collections::HashSet<String> = ["Chats/Bay.md".to_string(), "Nope.md".to_string()].into();
    let some = enigma_mcp::facts::of_notes(&f.rig.state, &Default::default(), Some(&named));
    assert_eq!(some.keys().collect::<Vec<_>>(), ["Chats/Bay.md"]);
    assert_eq!(some["Chats/Bay.md"], all["Chats/Bay.md"]);
    assert_eq!(some["Chats/Bay.md"].len(), 2);
}

#[test]
fn slow_brain_sb_28() {
    let f = fix();
    build(&f);
    let facts = || enigma_mcp::facts::all_by_note(&f.rig.state, &Default::default());
    // the file is there and is not touched: only this one read of it fails
    enigma_mcp::faults::arm("ledger_read", enigma_mcp::faults::Fault::Os(5), 1);
    assert!(facts().is_empty(), "a ledger that cannot be read shows no facts");
    assert_eq!(facts().len(), 1, "the next search reads it again");
    assert_eq!(enigma_mcp::faults::calls("ledger_read"), 2);
}

#[test]
fn slow_brain_sb_34() {
    // 31 §5: a line that comes with its own list mark gets no second one
    let (d, st) = edit_setup(&["Reading about tides."]);
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    let reply = json!({"edits": [{"op": "add", "new": "- Starting the harbour project.", "source": src}, {"op": "replace", "old": "Reading about tides.", "new": "- Reading.", "source": src}]});
    night(&d, &st, reply, 0);
    let after = enigma_mcp::profile::published(st.path()).unwrap();
    assert!(after.contains("\n- Reading.\n- Starting the harbour project.\n") && !after.contains("- - "), "{after}");
}

#[test]
fn slow_brain_sb_35() {
    // 31 §5: a reference that cannot be read is no missing one: nothing takes its place and no call is made
    let (d, st) = edit_setup(&["Reading about tides."]);
    let src = "Claude/Sessions/2026-11-18 Harbour.md";
    night(&d, &st, json!({"edits": [], "proposals": [{"old": "- Never send without a yes.", "new": "- Ask.", "source": src}]}), 0);
    let ledger = st.path().join("profile/proposals.json");
    let id = serde_json::from_slice::<Value>(&std::fs::read(&ledger).unwrap()).unwrap()[0]["id"].as_str().unwrap().to_string();
    enigma_mcp::focus::mark(st.path(), &id, true).unwrap();
    let reference = st.path().join("profile/reference.md");
    std::fs::write(&reference, [0xff]).unwrap();
    let before = (enigma_mcp::profile::published(st.path()).unwrap(), std::fs::read(&ledger).unwrap());
    let v = enigma_mcp::vault::Vault::open(d.path()).unwrap();
    let model = Night(std::sync::Mutex::new(vec![json!({"edits": []})]));
    let refreshed = enigma_mcp::focus::refresh(&v, st.path(), &model, &common::now()).map_err(|e| e.msg);
    let applied = enigma_mcp::focus::apply(&v, st.path(), &common::now()).map_err(|e| e.msg);
    assert!(refreshed.as_ref().is_err_and(|e| e.contains("reference.md")), "{refreshed:?}");
    assert!(applied.as_ref().is_err_and(|e| e.contains("reference.md")), "{applied:?}");
    assert_eq!(model.0.lock().unwrap().len(), 1, "no call was made");
    assert_eq!(std::fs::read(&reference).unwrap(), [0xff]);
    assert_eq!((enigma_mcp::profile::published(st.path()).unwrap(), std::fs::read(&ledger).unwrap()), before);
}
