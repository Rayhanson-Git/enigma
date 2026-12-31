//! acceptance/time.yaml, TL-03 to TL-06: a search whose question names a time. One test in its own process, since the
//! day it is asked on stands in the environment.
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use common::write_file;
use enigma_mcp::search::Hints;
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use serde_json::{Value, json};

const OLD: &str = "2024-03-01";
const YESTERDAY: &str = "2026-12-15";
const ASKED: &str = "unfindable words yesterday";

fn turns(first: &str, second: &str) -> String {
    format!("# A chat\n\n### 1. User - {first} 10:00:00\n\nfirst thing\n\n### 2. Assistant - {first} 10:00:00\n\nok\n\n### 3. User - {second} 10:00:00\n\nsecond thing\n\n### 4. Assistant - {second} 10:00:00\n\nok\n")
}

/// Puts a note and its rows (anchor, date, vector) as the night would.
fn put(f: &Fix, rel: &str, text: &str, kind: &str, rows: &[(&str, &str, [f32; 4])]) {
    write_file(f.vault.path(), rel, text);
    let model = f.model();
    let mut s = Store::open(&f.rig.state).unwrap();
    let row = |anchor: &str, date: &str| Row { hash: window_hash(&model, &format!("{rel}#{anchor}")), anchor: anchor.into(), kind: kind.into(), date: Some(date.into()) };
    s.replace(rel, &sha256_hex(text.as_bytes()), &rows.iter().map(|(a, d, _)| row(a, d)).collect::<Vec<_>>()).unwrap();
    for (anchor, date, vector) in rows {
        s.put_vector(&row(anchor, date).hash, &model, vector).unwrap();
    }
}

fn ask(f: &Fix, time: &str, query: &str, hints: &Hints, lane: &str) -> Vec<Value> {
    std::fs::write(f.rig.state.join("switches.json"), json!({"mode": "lite", "search_lane": lane, "router": "on", "documents": "on", "time_search": time}).to_string()).unwrap();
    f.search_with(query, hints).unwrap()
}

fn why(hits: &[Value], path: &str) -> Vec<String> {
    let hit = hits.iter().find(|h| h["path"] == path).unwrap_or_else(|| panic!("{path} is no hit: {hits:?}"));
    hit["why"].as_array().unwrap().iter().map(|w| w.as_str().unwrap().to_string()).collect()
}

#[test]
fn time_tl_03_to_06() {
    // SAFETY: the only test of this process, set before anything reads it
    unsafe { std::env::set_var("ENIGMA_TODAY", "2026-12-16") };
    let mut f = Fix::new(&[]);
    f.serve();
    put(&f, "Chats/Old.md", &turns(OLD, OLD), "chat", &[("t1", OLD, Q), ("t3", OLD, AWAY)]);
    put(&f, "Chats/New.md", &turns(OLD, YESTERDAY), "chat", &[("head", YESTERDAY, AWAY), ("t1", OLD, [0.95, 0.05, 0.0, 0.0]), ("t3", YESTERDAY, NEAR)]);
    let none = Hints::default();

    // TL-03
    let on = ask(&f, "on", ASKED, &none, "on");
    assert_eq!((&on[0]["path"], &on[0]["window"]), (&json!("Chats/New.md"), &json!("yesterday: 2026-12-15 to 2026-12-15")), "{on:?}");
    assert_eq!((why(&on, "Chats/New.md"), &on[0]["anchors"][0]), (vec!["passages".to_string(), "time".into()], &json!("t3")));
    assert_eq!(ask(&f, "off", ASKED, &none, "on")[1]["anchors"][0], "t1", "without the time the nearer exchange is first");
    assert_eq!(on[0]["anchors"].as_array().unwrap().iter().filter(|a| **a == "t3").count(), 1, "{on:?}");
    assert!(on[0]["excerpt"].as_str().unwrap().contains("second thing"), "{on:?}");
    assert!(on[1..].iter().all(|h| h.get("window").is_none()) && !why(&on, "Chats/Old.md").contains(&"time".into()), "{on:?}");
    let off = ask(&f, "off", ASKED, &none, "on");
    assert_eq!((&off[0]["path"], off.iter().any(|h| h.get("window").is_some())), (&json!("Chats/Old.md"), false), "{off:?}");
    assert_eq!(ask(&f, "on", "unfindable words", &none, "on"), ask(&f, "off", "unfindable words", &none, "on"));

    // rerank.yaml RR-15: the exchange inside the window is the one that is read
    f.rig.serve_reranker();
    std::fs::write(f.rig.state.join("switches.json"), f.rig.rerank_on(json!({"mode": "lite", "search_lane": "on", "router": "on", "time_search": "on"})).to_string()).unwrap();
    f.search_with(ASKED, &none).unwrap();
    let asked = f.rig.reranked().unwrap();
    let read = asked["documents"].as_array().unwrap().iter().map(|d| d.as_str().unwrap()).find(|d| d.starts_with("New\n")).unwrap();
    assert!(read.starts_with("New\n[2026-12-15] ") && read.contains("second thing"), "{read}");

    // TL-04
    let scope = |s: &str| Hints { scope: Some(s.into()), ..Default::default() };
    let dated = |after: Option<&str>, before: Option<&str>| Hints { after: after.map(Into::into), before: before.map(Into::into), ..Default::default() };
    let same = [dated(Some("2000-01-01"), None), dated(None, Some(YESTERDAY)), scope("archive"), scope("documents"), scope("pictures"), scope("pictures,chats")];
    for (hints, lane) in same.iter().map(|h| (h, "on")).chain([(&none, "off"), (&none, "shadow")]) {
        for q in [ASKED, "thing yesterday"] {
            assert_eq!(ask(&f, "on", q, hints, lane), ask(&f, "off", q, hints, lane), "{q} {hints:?} {lane}");
        }
    }
    let quiet = |time: &str| {
        ask(&f, time, "unfindable words", &none, "on"); // writes the switches
        f.search(ASKED, None)
    };
    assert_eq!(quiet("on"), quiet("off"), "only search_brain's own search reads the time");
    let mut empty = ask(&f, "on", "unfindable words 99 days ago", &none, "on");
    assert_eq!(empty[0].as_object_mut().unwrap().remove("window"), Some(json!("99 days ago: 2026-09-08 to 2026-09-08")));
    assert_eq!(empty, ask(&f, "off", "unfindable words 99 days ago", &none, "on"));
    let chats = ask(&f, "on", ASKED, &scope("chats"), "on");
    assert_eq!((&chats[0]["path"], chats[0].get("window").is_some()), (&json!("Chats/New.md"), true), "{chats:?}");

    // TL-05
    let far = [0.8, 0.6, 0.0, 0.0];
    let title = format!("---\ncreated: {YESTERDAY}\n---\n{}", turns(OLD, OLD));
    put(&f, "Chats/Title.md", &title, "chat", &[("head", YESTERDAY, far), ("t1", OLD, AWAY)]);
    put(&f, "Changed.md", &format!("---\ncreated: {YESTERDAY}\n---\n# Changed\n\nas the night read it\n"), "note", &[("s1", YESTERDAY, far)]);
    write_file(f.vault.path(), "Changed.md", &format!("---\ncreated: {YESTERDAY}\n---\n# Changed\n\nfreight, since then\n"));
    put(&f, "Chats/Kept.md", &turns(OLD, YESTERDAY), "chat", &[("t1", OLD, [0.7, 0.71, 0.0, 0.0]), ("t3", YESTERDAY, far)]);
    write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Kept#t3]] 2026-12-16\n");
    put(&f, "Chats/Clip.md", &turns(OLD, YESTERDAY), "chat", &[("t1", OLD, [0.85, 0.527, 0.0, 0.0])]);
    let heard = format!("---\ntype: transcript\n---\n\n### 3. User ([clip](../../../Media/a.wav), 4 s) - {YESTERDAY} 10:00:00\n\nzebra\n");
    put(&f, "Claude/Transcripts/Chats/Clip (transcript).md", &heard, "transcript", &[("t3.2", YESTERDAY, far)]);
    let on = ask(&f, "on", ASKED, &none, "on");
    let timed: Vec<&str> = on.iter().filter(|h| h["why"].as_array().unwrap().contains(&json!("time"))).map(|h| h["path"].as_str().unwrap()).collect();
    assert_eq!(timed.len(), 2, "{on:?}");
    assert!(timed.contains(&"Chats/New.md") && timed.contains(&"Chats/Clip.md"), "{timed:?}");
    assert_eq!(on.iter().find(|h| h["path"] == "Chats/Clip.md").unwrap()["anchors"][0], "t3", "{on:?}");

    // TL-06: six undated notes hold the word more often; most stand before the changed one, until the boosts
    for i in 1..=6 {
        write_file(f.vault.path(), &format!("Plain {i}.md"), "freight freight freight\n");
    }
    let before = |time: &str| {
        let hits = ask(&f, time, "freight yesterday", &none, "on");
        let at = hits.iter().position(|h| h["path"] == "Changed.md").unwrap_or_else(|| panic!("{hits:?}"));
        hits[..at].iter().filter(|h| h["path"].as_str().unwrap().starts_with("Plain")).count()
    };
    let (on, boosts) = (before("on"), before("boosts"));
    assert!(boosts < on, "undated notes before it: on {on}, boosts {boosts}");
    // chats of 2024 all lose the same: the title's date and an archived exchange's lift none of them over another
    // (in a list long enough for a boost to pass a place)
    for i in 1..=12 {
        put(&f, &format!("Filler {i}.md"), "nothing\n", "note", &[("s1", OLD, [0.2, 0.98, 0.0, 0.0])]);
    }
    let old = |time: &str| -> Vec<String> {
        let hits = ask(&f, time, ASKED, &none, "on");
        hits.iter().filter_map(|h| h["path"].as_str()).filter(|p| ["Chats/Old.md", "Chats/Title.md", "Chats/Kept.md"].contains(p)).map(String::from).collect()
    };
    assert_eq!((old("boosts"), old("on").len()), (old("on"), 3));

    // TL-04 again, with a document: a search over documents alone reads no time
    put(&f, "files/D.pdf", "a contract", "document", &[("p1", OLD, Q)]);
    let documents = ask(&f, "on", ASKED, &scope("documents"), "on");
    assert_eq!((documents.len(), &documents), (1, &ask(&f, "off", ASKED, &scope("documents"), "on")));
}
