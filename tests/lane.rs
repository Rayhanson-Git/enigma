//! acceptance/lane.yaml
mod common;
use common::lane_rig::*;
use common::write_file;
use enigma_mcp::{helper, lane};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;


fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().map(|h| h["path"].as_str().unwrap()).collect()
}


#[test]
fn lane_pl_01() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    common::lite(&f.rig.state);
    let off = f.search("freight", None);
    assert!(off.iter().all(|h| h.get("anchors").is_none() && h.get("notice").is_none()));
    f.switch("off");
    assert_eq!(f.search("freight", None), off);
    assert!(!f.rig.state.join("search_lane.jsonl").exists());
}

#[test]
fn lane_pl_02() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Other.md", "# Other\n\nnothing here\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.switch("on");
    let hits = f.search("zebra quantum", None);
    assert_eq!(paths(&hits)[0], "Chats/Sea.md", "{hits:?}");
    assert_eq!(hits[0]["anchors"][0], "t5");
    let ex = hits[0]["excerpt"].as_str().unwrap();
    assert!(ex.starts_with("User: Tell me about the harbour pilot"), "{ex}");
    assert!(hits[0].get("notice").is_none());
}

#[test]
fn lane_pl_03() {
    let turns: Vec<String> = (0..10).map(|i| format!("turn {i}")).collect();
    let refs: Vec<&str> = turns.iter().map(String::as_str).collect();
    let mut f = Fix::new(&[("Long.md", &chat(&refs))]);
    f.serve();
    let v = [[1.0, 0.0, 0.0, 0.0], [0.99, 0.1, 0.0, 0.0], [0.9, 0.3, 0.0, 0.0], [0.8, 0.5, 0.0, 0.0], [0.7, 0.7, 0.0, 0.0]];
    f.store("Long.md", &f.model(), &[("t3", &v[1]), ("t1", &v[2]), ("t9", &v[0]), ("t5", &v[3]), ("t7", &v[4])]);
    f.switch("on");
    let hits = f.search("zebra", None);
    assert_eq!(hits[0]["anchors"], json!(["t9", "t3", "t1"]));
}

#[test]
fn lane_pl_04_and_05() {
    for (model, vector) in [("other:0000000000000000", &Q[..]), ("", &[1.0f32, 0.0][..])] {
        let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates\n")]);
        f.serve();
        let model = if model.is_empty() { f.model() } else { model.to_string() };
        f.store_or("Chats/Sea.md", &model, &[], vector);
        f.switch("off");
        let today = f.search("freight", None);
        f.switch("on");
        let mut hits = f.search("freight", None);
        let notice = hits[0].as_object_mut().unwrap().remove("notice").expect("a notice");
        assert!(notice.as_str().unwrap().starts_with("meaning search over passages was not used: "), "{notice}");
        assert_eq!(hits, today);
        assert_eq!(f.log().last().unwrap()["used"], false);
    }
}

#[test]
fn lane_pl_06() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Gone.md", &chat(&["a", "b"])), ("Other.md", "# Other\n\nx\n")]);
    f.serve();
    f.store("Gone.md", &f.model(), &[("t1", &Q)]);
    f.store("Chats/Sea.md", &f.model(), &[("t5", &NEAR)]);
    std::fs::remove_file(f.vault.path().join("Gone.md")).unwrap();
    f.switch("on");
    let hits = f.search("zebra", None);
    assert!(!paths(&hits).contains(&"Gone.md"));
    assert_eq!(paths(&hits)[0], "Chats/Sea.md");
}

#[test]
fn lane_pl_07() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let fresh: HashSet<&str> = ["A", "C"].into();
    assert_eq!(lane::merge(&s(&["A", "B", "C"]), &s(&["N", "B", "A"]), |p| fresh.contains(p)), s(&["A", "N", "B", "C"]));
}

#[test]
fn lane_pl_08() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Other.md", "# Other\n\nx\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    write_file(f.vault.path(), "Chats/Sea.md", &format!("{}zebra appended today\n", three_chat()));
    f.switch("on");
    let hits = f.search("zebra", None);
    let sea = hits.iter().find(|h| h["path"] == "Chats/Sea.md").expect("still found by keyword");
    assert!(sea.get("anchors").is_none(), "{sea}");
}

#[test]
fn lane_pl_09() {
    let f = Fix::new(&[("Freight.md", "# Freight\n\nfreight rates\n")]);
    f.switch("off");
    let today = f.search("freight", None);
    f.switch("on");
    let mut hits = f.search("freight", None);
    let notice = hits[0].as_object_mut().unwrap().remove("notice").unwrap();
    assert!(notice.as_str().unwrap().contains("no model server"), "{notice}");
    assert_eq!(hits, today);
    f.switch("shadow");
    assert_eq!(f.search("freight", None), today);
    let log = f.log();
    assert_eq!(log.len(), 2);
    assert!(log.iter().all(|l| l["used"] == false));
}

#[test]
fn lane_pl_18() {
    // 22 §2 step 7: a result with no hit still says what was not used
    let f = Fix::new(&[("Freight.md", "# Freight\n\nfreight rates\n")]);
    f.switch("on");
    let hits = f.search("zebra", None);
    assert_eq!(hits.len(), 1, "{hits:?}");
    let item = hits[0].as_object().unwrap();
    assert!(item.len() == 1 && item["notice"].as_str().unwrap().contains("no model server"), "{hits:?}");
    f.switch("off");
    assert!(f.search("zebra", None).is_empty());
}

#[test]
fn lane_pl_10() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.switch("off");
    let today = f.search("freight", None);
    f.switch("shadow");
    assert_eq!(f.search("freight", None), today);
    let line = f.log().pop().unwrap();
    assert_eq!(line["used"], true);
    assert!(line["hits"].as_u64().unwrap() >= 1);
    assert!(!line.to_string().contains("freight"), "{line}");
}

#[test]
fn lane_pl_11() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Projects/Plan.md", "# Plan\n\nzebra\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.switch("on");
    let hits = f.search("zebra", Some("Projects"));
    assert_eq!(paths(&hits), ["Projects/Plan.md"]);
    let _ = Path::new("");
}

#[test]
fn lane_pl_12() {
    let f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Other.md", "# Other\n\nnothing\n")]);
    f.rig.behave(json!({"fixed": Q}));
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    let s = &f.rig.settings;
    let sw = json!({"search_lane": "on", "query_server": "on", "eg2_server": s.server, "eg2_model": s.model, "eg2_model_sha256": s.model_sha256});
    std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
    let _stop = Leftover(&f.rig.state);
    let hits = f.search("zebra", None);
    assert_eq!(hits[0]["anchors"][0], "t5", "{hits:?}");
    assert_eq!(f.rig.starts().len(), 1);
}

/// Stops the model server a search started, even when an assertion fails first.
struct Leftover<'a>(&'a Path);

impl Drop for Leftover<'_> {
    fn drop(&mut self) {
        helper::stop_leftover(self.0);
    }
}

#[test]
fn lane_pl_13() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Other.md", "# Other\n\nnothing\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.switch("on");
    assert_eq!(f.search("zebra", None)[0]["anchors"][0], "t5");
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(f.rig.state.join(format!("passages.db{suffix}")));
    }
    f.store("Chats/Sea.md", &f.model(), &[("t1", &Q)]);
    assert_eq!(f.search("zebra", None)[0]["anchors"][0], "t1");
}

#[test]
fn lane_pl_14() {
    let turns = ["zebra one", "answer one", "zebra two", "answer two", "zebra three", "answer three"];
    let today = [&turns[..], &["zebra four", "answer four"]].concat();
    let window = enigma_mcp::search::Hints { after: Some("2026-01-04".into()), ..Default::default() };
    for other in [false, true] {
        let mut f = Fix::new(&[("Chats/C.md", &chat(&turns))]);
        f.serve();
        f.store_or("Chats/C.md", &if other { "other:0000000000000000".into() } else { f.model() }, &[], &Q);
        write_file(f.vault.path(), "Chats/C.md", &chat(&today)); // the turn of 2026-01-04 is not embedded yet
        f.switch("on");
        let hits = f.search_with("zebra", &window).unwrap();
        let notice = hits[0]["notice"].as_str().expect("a notice");
        let reason = f.log().last().unwrap()["reason"].as_str().unwrap().to_string();
        assert!(notice.ends_with(&reason), "{notice} / {reason}");
        assert_eq!(reason.contains("model"), other, "{reason}");
        assert_eq!(reason.contains("date window"), !other, "{reason}");
    }
}

#[test]
fn lane_pl_15() {
    // CR094: a passage and its key rows share an anchor; the note's anchors are distinct units
    let row = |anchor: &str, kind: &str, x: f32| lane::Vec32 {
        path: "Chats/Sea.md".into(),
        anchor: anchor.into(),
        kind: kind.into(),
        date: None,
        note_hash: "h".into(),
        model: "m".into(),
        vector: vec![x, (1.0 - x * x).sqrt(), 0.0, 0.0],
    };
    let rows = [row("t1", "chat", 0.9), row("t1", lane::KEY, 0.85), row("t1", lane::KEY, 0.8), row("t2", "chat", 0.7)];
    let hits = lane::rank(&rows, "m", &Q, |_| true).unwrap();
    assert_eq!(hits[0].anchors, ["t1", "t2"]);
    assert!((hits[0].score - 0.9).abs() < 1e-6);
}

#[test]
fn lane_pl_16() {
    // CR025: with t7 archived, the hit anchored at t7~2 quotes the second exchange numbered 7, not the third
    let mut text = String::from("# Repeats\n\n");
    for (day, word) in [(1, "alpha"), (2, "bravo"), (3, "charlie")] {
        text.push_str(&format!("### 7. User - 2026-01-0{day} 10:00:00\n\n{word} question\n\n### 8. Assistant - 2026-01-0{day} 10:00:05\n\n{word} answer\n\n"));
    }
    let mut f = Fix::new(&[("Chats/Rep.md", &text), ("Other.md", "# Other\n\nnothing here\n")]);
    f.serve();
    f.store("Chats/Rep.md", &f.model(), &[("t7~2", &Q)]);
    write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Rep#t7]] 2026-01-05\n");
    f.switch("on");
    let hits = f.search("zebra quantum", None);
    let hit = hits.iter().find(|h| h["path"] == "Chats/Rep.md").unwrap();
    assert_eq!(hit["anchors"][0], "t7~2", "{hit}");
    assert!(hit["excerpt"].as_str().unwrap().starts_with("User: bravo question"), "{hit}");
}

#[test]
fn lane_pl_17() {
    // the windows of one long exchange name one unit: it takes one anchor, the best row's own, and leaves room for t2
    let row = |anchor: &str, x: f32| lane::Vec32 {
        path: "Chats/Sea.md".into(),
        anchor: anchor.into(),
        kind: "chat".into(),
        date: None,
        note_hash: "h".into(),
        model: "m".into(),
        vector: vec![x, (1.0 - x * x).sqrt(), 0.0, 0.0],
    };
    for (second, anchors, score) in [(0.85, ["t1", "t2"], 0.9), (0.95, ["t1.2", "t2"], 0.95)] {
        let rows = [row("t1", 0.9), row("t1.2", second), row("t1.3", 0.8), row("t2", 0.7)];
        let hits = lane::rank(&rows, "m", &Q, |_| true).unwrap();
        assert_eq!(hits[0].anchors, anchors, "second window at {second}");
        assert!((hits[0].score - score).abs() < 1e-6, "second window at {second}");
    }
}
