//! acceptance/media.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use enigma_mcp::search::Hints;
use serde_json::json;
use std::collections::HashSet;

fn media() -> Hints {
    Hints { scope: Some("media".into()), ..Default::default() }
}

fn conv() -> String {
    let head = "Attachments: [pic](../files/file_abcdefgh123-x.png) [clip](../files/file_zzzzzzzz999-y.wav)\n\n";
    let turns = chat(&["hello", "hi", "here is the photo [asset: sediment://file_abcdefgh123]", "nice", "listen [asset: sediment://file_zzzzzzzz999]", "ok"]);
    turns.replacen("# A chat\n\n", &format!("# A chat\n\n{head}"), 1)
}

fn fix(on: bool) -> Fix {
    let mut f = Fix::new(&[("Chats/C.md", &conv()), ("files/file_abcdefgh123-x.png", "png"), ("files/file_zzzzzzzz999-y.wav", "wav")]);
    f.serve();
    f.store("Chats/C.md", &f.model(), &[("t5", &Q)]);
    f.media_row("files/file_zzzzzzzz999-y.wav", "audio", &AWAY);
    f.media_row("files/file_abcdefgh123-x.png", "image", &NEAR);
    std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "on", "media_files": if on { "on" } else { "off" }}).to_string()).unwrap();
    f
}

#[test]
fn media_md_01() {
    let text = conv();
    let files: HashSet<String> = ["files/file_abcdefgh123-x.png".to_string()].into();
    let p = enigma_mcp::media_map::parents(&[("Chats/C.md".into(), text)], &files);
    assert_eq!(p["files/file_abcdefgh123-x.png"], ("Chats/C.md".to_string(), "t3".to_string()));
}

#[test]
fn media_md_02_and_03() {
    let f = fix(true);
    let hits = f.search_with("anything", &media()).unwrap();
    assert_eq!(hits[0]["file"], "files/file_zzzzzzzz999-y.wav", "{hits:?}");
    assert_eq!((hits[0]["path"].as_str(), hits[0]["anchors"][0].as_str()), (Some("Chats/C.md"), Some("t5")));
    let pic = hits.iter().find(|h| h["media"] == "image").expect("the picture is found");
    assert!(pic.get("file").is_none(), "{pic}");
    std::fs::create_dir_all(f.rig.state.join("gate")).unwrap();
    std::fs::write(f.rig.state.join("gate/cleared.txt"), "files/file_abcdefgh123-x.png\n").unwrap();
    let hits = f.search_with("anything", &media()).unwrap();
    assert!(hits.iter().any(|h| h["file"] == "files/file_abcdefgh123-x.png"));
}

#[test]
fn media_md_04() {
    let f = fix(false);
    let hits = f.search_with("anything", &media()).unwrap();
    assert!(!hits.is_empty() && hits.iter().all(|h| h.get("file").is_none()), "{hits:?}");
}

#[test]
fn media_md_06() {
    // 27 §4 step 2: the exchange's key rows score only with search_keys on
    let mut f = Fix::new(&[("Chats/C.md", &conv()), ("files/file_abcdefgh123-x.png", "png"), ("files/file_zzzzzzzz999-y.wav", "wav")]);
    f.serve();
    f.store("Chats/C.md", &f.model(), &[]);
    f.media_row("files/file_zzzzzzzz999-y.wav", "audio", &NEAR);
    f.media_row("files/file_abcdefgh123-x.png", "image", &AWAY);
    let hash = enigma_mcp::store::window_hash(&f.model(), "key: the photo");
    let mut s = enigma_mcp::store::Store::open(&f.rig.state).unwrap();
    s.put_keys("Chats/C.md", "t3", &[("question".into(), "the photo".into(), hash.clone())]).unwrap();
    s.put_vector(&hash, &f.model(), &Q).unwrap();
    let first = |keys: &str| {
        std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "on", "media_files": "on", "search_keys": keys}).to_string()).unwrap();
        f.search_with("anything", &media()).unwrap()[0]["media"].clone()
    };
    assert_eq!(first("off"), "audio", "a key never scores with search_keys off");
    assert_eq!(first("on"), "image", "on: the picture is found by its exchange's key");
}

#[test]
fn media_md_07() {
    // 29 §1: a file whose parent exchange is archived never scores, though the head links it too
    let f = fix(true);
    let pic = |f: &Fix| f.search_with("anything", &media()).unwrap().iter().any(|h| h["media"] == "image");
    assert!(pic(&f), "found before the archive");
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/C#t3]] 2026-11-19\n");
    assert!(!pic(&f), "its parent t3 is archived");
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [x] [[Chats/C#t3]] 2026-11-19\n");
    assert!(pic(&f), "ticked: found again");
}

#[test]
fn media_md_08() {
    // 22 §5 step 2: a file whose parent lies outside the date window never scores
    let f = fix(true);
    let kinds = |after: Option<&str>, before: Option<&str>| {
        let window = Hints { after: after.map(String::from), before: before.map(String::from), ..media() };
        f.search_with("anything", &window).unwrap().iter().map(|h| h["media"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(kinds(Some("2026-01-03"), None), ["audio"], "the picture's parent t3 is dated 2026-01-02");
    assert_eq!(kinds(None, Some("2026-01-02")), ["image"], "the clip's parent t5 is dated 2026-01-03");
}
