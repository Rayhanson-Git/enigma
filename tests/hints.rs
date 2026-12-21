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
    for bad in ["photos", "chats,", "archive,chats"] {
        let e = f.search_with("zebra", &hints(Some(bad), None, None)).unwrap_err();
        assert!(e.msg.contains("scope"), "{bad}: {}", e.msg);
    }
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

#[test]
fn hints_hn_09() {
    let f = Fix::new(&[
        ("Chats/C.md", &chat3("zebra three")),
        ("Plain.md", "# Plain\n\nzebra\n"),
        ("Claude/Sessions/S.md", "# S\n\nzebra\n"),
        ("Claude/Graph/Topics/Zebra.md", "# Zebra\n\nzebra\n"),
    ]);
    let found = |scope: &str| {
        let mut p: Vec<String> = paths(&f.search_with("zebra", &hints(Some(scope), None, None)).unwrap()).into_iter().map(String::from).collect();
        p.sort();
        p
    };
    assert_eq!(found("notes"), ["Plain.md"]);
    assert_eq!(found("sessions"), ["Claude/Sessions/S.md"]);
    assert_eq!(found("entities"), ["Claude/Graph/Topics/Zebra.md"]);
    assert_eq!(found(" chats , notes "), ["Chats/C.md", "Plain.md"]);
    assert_eq!(found("chats,chats"), ["Chats/C.md"]);
}

#[test]
fn hints_hn_10() {
    let pic = chat(&["hello", "hi", "see the photo ![pic](../files/pic.png)", "nice", "bye", "bye"]);
    let clip = chat(&["hello", "hi", "hm", "ok", "listen ![clip](../files/clip.m4a)", "nice"]);
    let mut f = Fix::new(&[("Chats/P.md", &pic), ("Chats/A.md", &clip), ("files/pic.png", "png"), ("files/clip.m4a", "m4a")]);
    f.media_row("files/pic.png", "image", &Q);
    f.media_row("files/clip.m4a", "audio", &Q);
    f.serve();
    f.switch("on");
    let found = |scope: &str| {
        let hits = f.search_with("a boat at sea", &hints(Some(scope), None, None)).unwrap();
        let mut p: Vec<(String, String)> = hits.iter().map(|h| (h["path"].as_str().unwrap().to_string(), h["media"].as_str().unwrap().to_string())).collect();
        p.sort();
        p
    };
    assert_eq!(found("pictures"), [("Chats/P.md".to_string(), "image".to_string())]);
    assert_eq!(found("clips"), [("Chats/A.md".to_string(), "audio".to_string())]);
    let videos = f.search_with("a boat at sea", &hints(Some("videos"), None, None)).unwrap();
    assert!(videos.iter().all(|h| h.get("media").is_none()), "{videos:?}");
    assert!(videos[0]["notice"].as_str().unwrap().starts_with("media search was not used: "), "no video row may score: {videos:?}");
    assert_eq!(found("media"), [("Chats/A.md".to_string(), "audio".to_string()), ("Chats/P.md".to_string(), "image".to_string())]);
}

fn mixed_fix(plain: &str) -> Fix {
    let linked = chat(&["hello", "hi", "see the photo ![pic](../files/pic.png)", "nice", "bye", "bye"]);
    let f = Fix::new(&[("Chats/C.md", &linked), ("files/pic.png", "png"), ("Plain.md", plain)]);
    f.media_row("files/pic.png", "image", &Q);
    f
}

#[test]
fn hints_hn_11() {
    let mut f = mixed_fix("# Plain\n\na boat at sea\n");
    f.serve();
    f.switch("on");
    assert_eq!(paths(&f.search_with("a boat at sea", &hints(Some("notes,pictures"), None, None)).unwrap()), ["Plain.md", "Chats/C.md"]);
    assert_eq!(paths(&f.search_with("a boat at sea", &hints(Some("pictures,notes"), None, None)).unwrap()), ["Chats/C.md", "Plain.md"]);
}

#[test]
fn hints_hn_12() {
    let f = mixed_fix("# Plain\n\nquagga\n");
    f.switch("off");
    let hits = f.search_with("quagga", &hints(Some("notes,media"), None, None)).unwrap();
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert_eq!(hits[0]["path"], "Plain.md");
    let item = hits[1].as_object().unwrap();
    assert!(item.len() == 1 && item["notice"].as_str().unwrap().starts_with("media search was not used: "), "{hits:?}");
}

#[test]
fn hints_hn_13() {
    use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
    let talk = chat(&["hello", "hi", "watch ![talk](../files/talk.mp4)", "nice", "bye", "bye"]);
    let mut f = Fix::new(&[("Chats/T.md", &talk), ("files/talk.mp4", "mp4")]);
    let rows: Vec<Row> = [("m1", "video"), ("m2", "audio")]
        .iter()
        .map(|(a, k)| Row { anchor: (*a).into(), kind: (*k).into(), date: None, hash: window_hash(&f.model(), &format!("talk {a}")) })
        .collect();
    let mut s = Store::open(&f.rig.state).unwrap();
    s.replace("files/talk.mp4", &sha256_hex(b"files/talk.mp4"), &rows).unwrap();
    s.put_vector(&rows[0].hash, &f.model(), &AWAY).unwrap();
    s.put_vector(&rows[1].hash, &f.model(), &Q).unwrap();
    drop(s);
    f.serve();
    for files in ["on", "off"] {
        std::fs::write(f.rig.state.join("switches.json"), serde_json::json!({"search_lane": "on", "media_files": files}).to_string()).unwrap();
        let media = |scope: &str| f.search_with("a boat at sea", &hints(Some(scope), None, None)).unwrap().iter().map(|h| h["media"].clone()).collect::<Vec<_>>();
        assert_eq!(media("videos"), [serde_json::json!("video")], "media_files {files}: a file is scored by its rows of the named kinds only");
        assert_eq!(media("clips"), [serde_json::json!("audio")], "media_files {files}");
    }
}

#[test]
fn hints_hn_14() {
    // 22 §5 step 9: a hit both families found keeps the media family's notice
    let f = mixed_fix("# Plain\n\nnothing\n");
    f.switch("off");
    let hits = f.search_with("photo", &hints(Some("chats,media"), None, None)).unwrap();
    assert_eq!(paths(&hits), ["Chats/C.md"]);
    assert!(hits[0]["notice"].as_str().unwrap().contains("media search was not used: "), "{hits:?}");
}
