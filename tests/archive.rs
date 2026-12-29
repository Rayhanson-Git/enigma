//! acceptance/archive.yaml
mod common;
use common::{FnEmb, keyword_vec, write_file};
use enigma_mcp::archive;
use enigma_mcp::search::{Hints, hybrid, hybrid_with};
use enigma_mcp::store::Store;
use enigma_mcp::vault::Vault;
use serde_json::json;

fn chat(n: usize) -> String {
    let mut s = String::from("# Long chat\n\n");
    for i in 0..n {
        let said = if i == 1 { "what is the capital of Wakanda zxqv".to_string() } else { format!("topic number {i} about freight") };
        s.push_str(&format!("### {}. User - 2026-01-01 10:{:02}:00\n\n{said}\n\n### {}. Assistant - 2026-01-01 10:{:02}:05\n\nanswer {i}\n\n", 2 * i + 1, i, 2 * i + 2, i));
    }
    s
}

/// A vault with one 24-exchange chat (the first 12 rated); t3 (the lookup) rated 1 by both families, the rest 4.
fn setup() -> (tempfile::TempDir, tempfile::TempDir) {
    let d = common::vault_with(&[("Chats/Long.md", &chat(24))]);
    let st = tempfile::tempdir().unwrap();
    let mut s = Store::open(st.path()).unwrap();
    for i in 0..12 {
        let (a, val) = (format!("t{}", 2 * i + 1), if i == 1 { "1" } else { "4" });
        s.put_keys("Chats/Long.md", &a, &[("value".into(), val.into(), format!("v{i}")), ("value2".into(), val.into(), format!("w{i}"))]).unwrap();
    }
    (d, st)
}

fn search(d: &tempfile::TempDir, st: &tempfile::TempDir, q: &str, scope: Option<&str>) -> Vec<serde_json::Value> {
    let v = Vault::open(d.path()).unwrap();
    hybrid_with(&v, st.path(), &FnEmb(keyword_vec), q, None, None, 10, &Hints { scope: scope.map(String::from), ..Default::default() }).unwrap()
}

#[test]
fn archive_ar_01_to_03() {
    let (d, st) = setup();
    let v = Vault::open(d.path()).unwrap();
    let before = std::fs::read(d.path().join("Chats/Long.md")).unwrap();
    assert!(!search(&d, &st, "wakanda zxqv", None).is_empty(), "found before archiving");
    let lines = archive::propose(&v, st.path(), true, "2026-11-18").unwrap();
    assert_eq!(lines, ["- [ ] [[Chats/Long#t3]] 2026-11-18"]);
    let list = std::fs::read_to_string(d.path().join("Claude/Archive.md")).unwrap();
    assert!(!list.contains("Wakanda"), "no word of the exchange in the list");
    assert_eq!(std::fs::read(d.path().join("Chats/Long.md")).unwrap(), before, "the note is untouched");
    let hits = search(&d, &st, "wakanda zxqv", None);
    assert!(hits.iter().all(|h| !h["excerpt"].as_str().unwrap_or("").to_lowercase().contains("wakanda")), "{hits:?}");
    let found = search(&d, &st, "wakanda", Some("archive"));
    assert_eq!((found[0]["anchors"][0].as_str(), found[0]["archived"].as_bool()), (Some("t3"), Some(true)));
    assert!(!hybrid(&v, st.path(), &FnEmb(keyword_vec), "freight", None, None, 5).unwrap().is_empty());
    write_file(d.path(), "Claude/Archive 2.md", &list.replace("- [ ]", "- [x]"));
    assert!(archive::archived(&v).is_empty(), "a tick in a conflict copy restores");
    assert!(search(&d, &st, "wakanda zxqv", None).iter().any(|h| h["excerpt"].as_str().unwrap_or("").to_lowercase().contains("wakanda")));
    archive::propose(&v, st.path(), true, "2026-11-19").unwrap();
    let kept = std::collections::BTreeMap::from([(("Chats/Long.md".to_string(), "t3".to_string()), true)]);
    assert_eq!(archive::lines(&v), kept, "regenerating keeps the line and its tick");
    // the conflict copy alone satisfies the merged view above, so the list itself is read as well
    assert_eq!(std::fs::read_to_string(d.path().join("Claude/Archive.md")).unwrap(), list, "a run with nothing new leaves the list's own text word for word");
}

#[test]
fn archive_ar_04() {
    let (d, st) = setup();
    let mut s = Store::open(st.path()).unwrap();
    for i in 0..3 {
        s.put_keys("Chats/Long.md", &format!("t{}", 2 * i + 13), &[("value".into(), "1".into(), format!("x{i}")), ("value2".into(), "1".into(), format!("y{i}"))]).unwrap();
    }
    let e = archive::propose(&Vault::open(d.path()).unwrap(), st.path(), true, "2026-11-18").unwrap_err();
    assert!(e.msg.contains("more than 10%"), "{}", e.msg);
    assert!(!d.path().join("Claude/Archive.md").exists());
}

#[test]
fn archive_ar_05() {
    let (d, st) = setup();
    write_file(d.path(), "Claude/Concepts/Harvey Profile.md", &chat(2));
    let mut s = Store::open(st.path()).unwrap();
    s.put_keys("Claude/Concepts/Harvey Profile.md", "t1", &[("value".into(), "1".into(), "p1".into()), ("value2".into(), "1".into(), "p2".into())]).unwrap();
    std::fs::write(st.path().join("archive-approved.txt"), "Chats/Long.md#t5\n").unwrap();
    let lines = archive::propose(&Vault::open(d.path()).unwrap(), st.path(), false, "2026-11-18").unwrap();
    assert_eq!(lines, ["- [ ] [[Chats/Long#t3]] 2026-11-18", "- [ ] [[Chats/Long#t5]] 2026-11-18"]);
}

#[test]
fn archive_ar_06() {
    let d = common::mini_vault();
    let st = tempfile::tempdir().unwrap();
    enigma_mcp::profile::publish(st.path(), "Owner facts.").unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"onboard_personal": "on", "onboard_agents": ["claude"]}).to_string()).unwrap();
    let onboard = |env: &[(&str, &str)]| {
        let mut m = common::Mcp::vault(d.path(), st.path(), env);
        let o: serde_json::Value = serde_json::from_str(&common::texts(&m.call("onboard", json!({}))).join("")).unwrap();
        m.close();
        o
    };
    assert_eq!(onboard(&[("ENIGMA_AGENT_NAME", "claude")])["personal_profile"], "Owner facts.");
    assert!(onboard(&[("ENIGMA_AGENT_NAME", "claude"), ("ENIGMA_CHILD", "1")]).get("personal_profile").is_none());
    assert!(onboard(&[("ENIGMA_AGENT_NAME", "hermes")]).get("personal_profile").is_none());
}

#[test]
fn archive_ar_07() {
    let (d, st) = setup();
    let old = "# Archive\n\nOwner's note: keep these.\n\n- [ ] [[Chats/Long#t3]] 2026-10-01\n- [x] [[Chats/Long#t7]] 2026-10-02";
    write_file(d.path(), "Claude/Archive.md", old);
    std::fs::write(st.path().join("archive-approved.txt"), "Chats/Long.md#t5\n").unwrap();
    let lines = archive::propose(&Vault::open(d.path()).unwrap(), st.path(), true, "2026-11-19").unwrap();
    assert_eq!(lines, ["- [ ] [[Chats/Long#t5]] 2026-11-19"]);
    let list = std::fs::read_to_string(d.path().join("Claude/Archive.md")).unwrap();
    assert_eq!(list, format!("{old}\n- [ ] [[Chats/Long#t5]] 2026-11-19\n"));
}

#[test]
fn archive_ar_08() {
    let (d, st) = setup();
    let bad = [&[0xff, 0xfe][..], b"- [x] [[Chats/Long#t3]] 2026-10-01\n"].concat();
    std::fs::create_dir_all(d.path().join("Claude")).unwrap();
    std::fs::write(d.path().join("Claude/Archive.md"), &bad).unwrap();
    std::fs::write(st.path().join("archive-approved.txt"), "Chats/Long.md#t5\n").unwrap();
    let e = archive::propose(&Vault::open(d.path()).unwrap(), st.path(), true, "2026-11-19").unwrap_err();
    assert!(e.msg.contains("cannot be read"), "{}", e.msg);
    assert_eq!(std::fs::read(d.path().join("Claude/Archive.md")).unwrap(), bad);
}

#[test]
fn archive_ar_09() {
    // CR073: a chat whose name ends .md.md keeps one .md in its link, so the line names it and is not proposed again
    let d = common::vault_with(&[("Chats/notes.md.md", &chat(24))]);
    let st = tempfile::tempdir().unwrap();
    let mut s = Store::open(st.path()).unwrap();
    s.put_keys("Chats/notes.md.md", "t3", &[("value".into(), "1".into(), "v".into()), ("value2".into(), "1".into(), "w".into())]).unwrap();
    let v = Vault::open(d.path()).unwrap();
    assert_eq!(archive::propose(&v, st.path(), true, "2026-11-19").unwrap(), ["- [ ] [[Chats/notes.md#t3]] 2026-11-19"]);
    assert!(archive::archived(&v).contains(&("Chats/notes.md.md".to_string(), "t3".to_string())));
    assert!(archive::propose(&v, st.path(), true, "2026-11-20").unwrap().is_empty());
}

#[test]
fn archive_ar_10() {
    // CR074: a line for a note that no longer exists archives nothing and does not count against the 10%
    let (d, st) = setup();
    write_file(d.path(), "Claude/Archive.md", "# Archive\n\n- [ ] [[Chats/Long#t5]] 2026-10-01\n- [ ] [[Chats/Gone#t1]] 2026-10-01\n");
    let lines = archive::propose(&Vault::open(d.path()).unwrap(), st.path(), true, "2026-11-19").unwrap();
    assert_eq!(lines, ["- [ ] [[Chats/Long#t3]] 2026-11-19"]);
}

#[test]
fn archive_ar_12() {
    // 31 §4: a ledger that cannot be read says nothing about what to protect
    let (d, st) = setup();
    let v = Vault::open(d.path()).unwrap();
    std::fs::write(st.path().join("switches.json"), r#"{"facts": "on"}"#).unwrap();
    assert_eq!(archive::propose(&v, st.path(), false, "2026-11-18").unwrap().len(), 1, "no ledger yet: the list as before");
    std::fs::create_dir_all(st.path().join("facts")).unwrap();
    std::fs::write(st.path().join("facts/ledger.json"), "{ cut short").unwrap();
    let e = archive::propose(&v, st.path(), true, "2026-11-18").unwrap_err();
    assert!(e.msg.contains("facts/ledger.json cannot be read"), "{}", e.msg);
    assert!(!d.path().join("Claude/Archive.md").exists());
}

#[test]
fn archive_ar_13() {
    // 29 §1: a line ticked while the vault is read stays: the run stops instead of writing the older list back
    let (d, st) = setup();
    let old = "# Archive\n\n- [ ] [[Chats/Long#t7]] 2026-10-02\n";
    write_file(d.path(), "Claude/Archive.md", old);
    let (file, ticked) = (d.path().join("Claude/Archive.md"), old.replace("[ ]", "[x]"));
    let (to, text) = (file.clone(), ticked.clone());
    enigma_mcp::faults::act("archive_look", move || std::fs::write(to, text).unwrap());
    let e = archive::propose(&Vault::open(d.path()).unwrap(), st.path(), true, "2026-11-19");
    enigma_mcp::faults::reset();
    assert!(e.is_err_and(|e| e.msg.contains("changed while the vault was read")));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), ticked);
    assert_eq!(archive::propose(&Vault::open(d.path()).unwrap(), st.path(), true, "2026-11-19").unwrap().len(), 1, "run again, it finishes");
}

#[test]
fn archive_ar_14() {
    // 29 §1: scope=archive keeps to the folder, the tags and the days it is asked for
    let (d, st) = setup();
    let v = Vault::open(d.path()).unwrap();
    archive::propose(&v, st.path(), true, "2026-11-18").unwrap();
    let ask = |folder: Option<&str>, tags: Option<&[String]>, after: Option<&str>| {
        let hints = Hints { scope: Some("archive".into()), after: after.map(String::from), ..Default::default() };
        hybrid_with(&v, st.path(), &FnEmb(keyword_vec), "wakanda", tags, folder, 10, &hints).unwrap().len()
    };
    assert_eq!((ask(None, None, None), ask(Some("Chats"), None, None), ask(None, None, Some("2026-01-01"))), (1, 1, 1));
    assert_eq!(ask(Some("Claude"), None, None), 0, "another folder");
    assert_eq!(ask(None, Some(&["work".to_string()]), None), 0, "a tag it does not have");
    assert_eq!(ask(None, None, Some("2026-02-01")), 0, "a later day");
}
