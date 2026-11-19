//! acceptance/slow_brain.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use enigma_mcp::store::Store;
use serde_json::{Value, json};

fn set(f: &Fix, sw: Value) {
    std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
}

fn claims(f: &Fix, rel: &str, anchor: &str, texts: &[&str]) {
    let rows: Vec<(String, String, String)> = texts.iter().enumerate().map(|(i, t)| ("claim".to_string(), t.to_string(), format!("h-{rel}-{anchor}-{i}"))).collect();
    Store::open(&f.rig.state).unwrap().put_keys(rel, anchor, &rows).unwrap();
}

fn build(f: &Fix) -> String {
    enigma_mcp::facts::build(&f.rig.state, "2026-11-19").unwrap()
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
    assert_eq!(dates, [(Some("2026-01-01"), Some("2026-01-01")), (Some("2026-01-03"), Some("2026-01-03"))]);
    let buoys = ledger.iter().find(|x| x.fact.contains("Buoys")).unwrap();
    assert_eq!((buoys.sources[0].date.as_deref(), buoys.sources[0].stated.as_deref()), (Some("2026-01-02"), None));
    assert!(!std::fs::read_to_string(f.rig.state.join(enigma_mcp::facts::FILE)).unwrap().contains("sk_live"), "a secret never becomes a fact");
    assert_eq!(std::fs::read(f.vault.path().join("Chats/Sea.md")).unwrap(), before, "no note changes");
    build(&f);
    assert_eq!(enigma_mcp::facts::load(&f.rig.state), ledger, "a second night changes nothing");
}

#[test]
fn slow_brain_sb_02() {
    let f = fix();
    build(&f);
    set(&f, json!({"search_lane": "on"}));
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
    assert_eq!(hit_facts(&f)[0]["source"], "Chats/Sea.md#t3", "the buoys fact is now newest");
    claims(&f, "Chats/Sea.md", "t5", &["2026-01-03: the HARBOUR pilot is Ana"]);
    build(&f);
    assert_eq!(hit_facts(&f)[0]["source"], "Chats/Sea.md#t5", "stated again: back");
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
    set(&f, json!({}));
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
    set(&f, json!({"facts": "on"}));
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
