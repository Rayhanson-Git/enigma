//! acceptance/toolshed.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use serde_json::{Value, json};

fn set(f: &Fix, sw: Value) {
    std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
}

fn strip_why(hits: &[Value]) -> Vec<Value> {
    hits.iter().map(|h| h.as_object().unwrap().iter().filter(|(k, _)| *k != "why").map(|(k, v)| (k.clone(), v.clone())).collect()).collect()
}

fn whys(hits: &[Value]) -> Vec<Vec<String>> {
    hits.iter().map(|h| h["why"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()).collect()
}

/// A chat the night read and a note it never read, both about freight.
fn fix() -> Fix {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates for the harbour pilot\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f
}

#[test]
fn toolshed_ts_01_and_02() {
    let f = fix();
    set(&f, json!({"search_lane": "on"}));
    let off = f.search("harbour pilot freight", None);
    assert!(off.iter().all(|h| h.get("why").is_none()), "{off:?}");
    set(&f, json!({"search_lane": "on", "router": "off"}));
    assert_eq!(f.search("harbour pilot freight", None), off);
    set(&f, json!({"search_lane": "on", "router": "shadow"}));
    let shadow = f.search("harbour pilot freight", None);
    assert_eq!(strip_why(&shadow), off, "shadow changes nothing but why");
    let why = whys(&shadow);
    assert!(why.iter().all(|w| !w.is_empty()), "{why:?}");
    assert!(why.iter().any(|w| w.contains(&"passages".to_string())), "{why:?}");
}

#[test]
fn toolshed_ts_03() {
    let f = fix();
    set(&f, json!({"search_lane": "on", "router": "on"}));
    let hits = f.search("harbour pilot freight", None);
    assert!(whys(&hits).iter().all(|w| !w.contains(&"meaning".to_string())), "{hits:?}");
    assert!(hits.iter().any(|h| h["path"] == "Freight.md"), "a note the night never read is still found: {hits:?}");
    // without the passage lane the router keeps the small model
    set(&f, json!({"router": "on"}));
    let hits = f.search("freight", None);
    assert!(whys(&hits).iter().any(|w| w.contains(&"meaning".to_string())), "{hits:?}");
}

#[test]
fn toolshed_ts_04() {
    let f = fix();
    set(&f, json!({"search_lane": "on", "router": "all"}));
    let hits = f.search("harbour pilot", None);
    let why = whys(&hits);
    assert!(why.iter().any(|w| w.contains(&"words".to_string())), "{why:?}");
    assert!(why.iter().any(|w| w.contains(&"phrase".to_string())), "{why:?}");
    set(&f, json!({"search_lane": "on", "router": "on"}));
    assert!(whys(&f.search("harbour pilot", None)).iter().all(|w| !w.contains(&"phrase".to_string())));
}

#[test]
fn toolshed_ts_05() {
    let f = fix();
    // t5 (the harbour pilot exchange) archived: listed, unticked
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Sea#t5]] 2026-11-18\n");
    for mode in ["off", "shadow", "on", "all"] {
        set(&f, json!({"search_lane": "on", "router": mode}));
        for h in f.search("harbour pilot breakwater", None) {
            let anchors: Vec<&str> = h["anchors"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            assert!(!anchors.contains(&"t5"), "{mode}: {h}");
            assert!(!h["excerpt"].as_str().unwrap_or("").contains("breakwater"), "{mode}: {h}");
        }
    }
}

#[test]
fn toolshed_ts_06() {
    let d = common::mini_vault();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("switches.json"), json!({"router": "on", "search_lane": "on"}).to_string()).unwrap();
    let mut m = common::Mcp::vault(d.path(), state.path(), &[]);
    assert_eq!(
        m.tool_names(),
        [
            "search_brain", "context_bundle", "organize_vault", "librarian_status", "recall_bundle", "sheet_upsert",
            "sheet_query", "sheet_schema", "undo_move", "read_note", "log_session", "capture", "upsert_concept",
            "write_note", "add_task", "list_tasks", "query_notes", "get_backlinks", "list_recent", "onboard",
            "index_brain", "find_entity", "related_notes", "graph_stats", "consolidate_graph"
        ]
    );
    m.close();
}

