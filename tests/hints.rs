//! acceptance/hints.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use enigma_mcp::search::Hints;
use serde_json::Value;

fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().map(|h| h["path"].as_str().unwrap()).collect()
}

fn hints(scope: Option<&str>, after: Option<&str>, before: Option<&str>) -> Hints {
    Hints { scope: scope.map(String::from), after: after.map(String::from), before: before.map(String::from) }
}

fn chat3(extra: &str) -> String {
    chat(&["zebra one", "answer one", "zebra two", "answer two", extra, "answer three"])
}

#[test]
fn hints_hn_01() {
    let f = Fix::new(&[("Chats/C.md", &chat3("zebra three")), ("Plain.md", "# Plain\n\nzebra\n")]);
    assert_eq!(paths(&f.search_with("zebra", &hints(Some("chats"), None, None)).unwrap()), ["Chats/C.md"]);
}

#[test]
fn hints_hn_02() {
    let f = Fix::new(&[("Chats/C.md", &chat3("zebra three")), ("Old.md", "---\ncreated: 2025-05-05\n---\n# Old\n\nzebra\n")]);
    assert_eq!(paths(&f.search_with("zebra", &hints(None, Some("2026-01-02"), None)).unwrap()), ["Chats/C.md"]);
    assert_eq!(paths(&f.search_with("zebra", &hints(None, None, Some("2025-12-31"))).unwrap()), ["Old.md"]);
}

#[test]
fn hints_hn_03() {
    let mut f = Fix::new(&[("Chats/C.md", &chat3("zebra three"))]);
    f.serve();
    f.store_or("Chats/C.md", &f.model(), &[], &Q);
    f.switch("on");
    let hits = f.search_with("zebra", &hints(None, Some("2026-01-03"), None)).unwrap();
    assert_eq!(hits[0]["anchors"], serde_json::json!(["t5"]));
}

fn media_fix() -> Fix {
    let linked = chat(&["hello", "hi", "see the photo ![pic](../files/pic.png)", "nice", "bye", "bye"]);
    let f = Fix::new(&[("Chats/C.md", &linked), ("files/pic.png", "png"), ("files/lone.png", "png"), ("Plain.md", "# Plain\n\nphoto\n")]);
    f.media_row("files/pic.png", "image", &Q);
    f.media_row("files/lone.png", "image", &Q);
    f
}

#[test]
fn hints_hn_04() {
    let mut f = media_fix();
    f.serve();
    f.switch("on");
    let hits = f.search_with("a boat at sea", &hints(Some("media"), None, None)).unwrap();
    assert_eq!(paths(&hits), ["Chats/C.md"]);
    assert_eq!(hits[0]["anchors"], serde_json::json!(["t3"]));
    assert_eq!(hits[0]["media"], "image");
    assert!(!serde_json::to_string(&hits).unwrap().contains(".png"), "{hits:?}");
}

#[test]
fn hints_hn_05() {
    let f = media_fix();
    f.switch("off");
    let hits = f.search_with("photo", &hints(Some("media"), None, None)).unwrap();
    assert_eq!(paths(&hits), ["Chats/C.md"]);
    assert!(hits[0]["notice"].as_str().unwrap().starts_with("media search was not used: "));
    assert!(!serde_json::to_string(&hits).unwrap().contains(".png\""), "{hits:?}");
}

#[test]
fn hints_hn_08() {
    // 22 §2 step 7: a media search that falls back and finds no chat still says so
    let f = media_fix();
    f.switch("off");
    let hits = f.search_with("quagga", &hints(Some("media"), None, None)).unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    let item = hits[0].as_object().unwrap();
    assert!(item.len() == 1 && item["notice"].as_str().unwrap().starts_with("media search was not used: "), "{hits:?}");
}

#[test]
fn hints_hn_06() {
    let f = Fix::new(&[("Plain.md", "# Plain\n\nzebra\n")]);
    let e = f.search_with("zebra", &hints(Some("pictures"), None, None)).unwrap_err();
    assert!(e.msg.contains("scope"), "{}", e.msg);
    let e = f.search_with("zebra", &hints(None, Some("yesterday"), None)).unwrap_err();
    assert!(e.msg.contains("after"), "{}", e.msg);
}

#[test]
fn hints_hn_07() {
    let linked = chat(&["see ![pic](../files/pic.png)", "nice", "zebra", "ok", "again ![pic](../files/pic.png)", "yes"]);
    let mut f = Fix::new(&[("Chats/C.md", &linked), ("files/pic.png", "png")]);
    f.media_row("files/pic.png", "image", &Q);
    f.serve();
    f.switch("on");
    let anchors = |after: Option<&str>, before: Option<&str>| {
        let hits = f.search_with("a boat at sea", &hints(Some("media"), after, before)).unwrap();
        hits.iter().map(|h| h["anchors"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(anchors(Some("2026-01-03"), None), [serde_json::json!(["t5"])]);
    assert_eq!(anchors(None, Some("2026-01-01")), [serde_json::json!(["t1"])]);
    assert!(anchors(Some("2026-01-02"), Some("2026-01-02")).is_empty(), "t3 links nothing");
}
