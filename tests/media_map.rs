//! acceptance/media.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use common::{FnEmb, keyword_vec};
use enigma_mcp::faults;
use enigma_mcp::search::{self, Hints};
use enigma_mcp::store::sha256_hex;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;

/// `gate/released.tsv` naming the bytes these files hold now (27 §7.3).
fn release(f: &Fix, files: &[&str]) {
    let hashes: String = files.iter().map(|rel| format!("{}\n", sha256_hex(&std::fs::read(f.vault.path().join(rel)).unwrap()))).collect();
    std::fs::create_dir_all(f.rig.state.join("gate")).unwrap();
    std::fs::write(f.rig.state.join("gate/released.tsv"), format!("{}\n{hashes}", enigma_mcp::gate::rules())).unwrap();
}

/// The media search's switches, with the two that make the released list count.
fn gate_switches(f: &Fix, captions: &str, ocr: &str) {
    let v = json!({"search_lane": "on", "media_files": "on", "captions": captions, "ocr": ocr});
    std::fs::write(f.rig.state.join("switches.json"), v.to_string()).unwrap();
}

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
    const PIC: &str = "files/file_abcdefgh123-x.png";
    let pic = hits.iter().find(|h| h["media"] == "image").expect("the picture is found");
    assert_eq!((pic["path"].as_str(), pic["anchors"][0].as_str()), (Some("Chats/C.md"), Some("t3")));
    let file = || f.search_with("anything", &media()).unwrap().into_iter().find(|h| h["media"] == "image").expect("the picture is found").get("file").cloned();
    assert_eq!(file(), None);
    // the old list, which named a path, releases nothing
    std::fs::create_dir_all(f.rig.state.join("gate")).unwrap();
    std::fs::write(f.rig.state.join("gate/cleared.txt"), format!("{PIC}\n")).unwrap();
    gate_switches(&f, "on", "on");
    assert_eq!(file(), None);
    release(&f, &[PIC]);
    assert_eq!(file(), Some(json!(PIC)), "released by its bytes");
    gate_switches(&f, "off", "on");
    assert_eq!(file(), None, "captions off");
    gate_switches(&f, "on", "off");
    assert_eq!(file(), None, "ocr off");
    gate_switches(&f, "on", "on");
    assert_eq!(file(), Some(json!(PIC)));
    std::fs::write(f.vault.path().join(PIC), "png, edited since").unwrap();
    assert_eq!(file(), None, "other bytes under the same path");
}

#[test]
fn media_md_10() {
    const PICS: [&str; 3] = ["files/file_aaaaaaaa111-a.png", "files/file_bbbbbbbb222-b.png", "files/file_cccccccc333-c.png"];
    let head = "Attachments: [a](../files/file_aaaaaaaa111-a.png) [b](../files/file_bbbbbbbb222-b.png) [c](../files/file_cccccccc333-c.png)\n\n";
    let turns = chat(&["one [asset: sediment://file_aaaaaaaa111]", "ok", "two [asset: sediment://file_bbbbbbbb222]", "ok", "three [asset: sediment://file_cccccccc333]", "ok"]);
    let conv = turns.replacen("# A chat\n\n", &format!("# A chat\n\n{head}"), 1);
    let mut f = Fix::new(&[("Chats/C.md", &conv), (PICS[0], "png a"), (PICS[1], "png b"), (PICS[2], "png c")]);
    f.serve();
    f.store("Chats/C.md", &f.model(), &[]);
    for pic in PICS {
        f.media_row(pic, "image", &NEAR);
    }
    gate_switches(&f, "on", "on");
    let v = Vault::open(f.vault.path()).unwrap();
    // (the hits, how often the download check ran)
    let ask_in = |scope: &str, limit: i64| {
        let before = faults::calls("dataless");
        let hits = search::hybrid_with(&v, &f.rig.state, &FnEmb(keyword_vec), "anything", None, None, limit, &Hints { scope: Some(scope.into()), ..Default::default() }).unwrap();
        (hits, faults::calls("dataless") - before)
    };
    let ask = |limit: i64| ask_in("media", limit);
    release(&f, &PICS);
    let with = [1, 3, -1].map(ask);
    std::fs::remove_file(f.rig.state.join("gate/released.tsv")).unwrap();
    let without = [1, 3, -1].map(ask);
    for (((hits, asked), (bare, unasked)), returned) in with.iter().zip(&without).zip([1, 3, 2]) {
        assert_eq!(hits.len(), returned, "{hits:?}");
        assert!(hits.iter().all(|h| h["media"] == "image" && h.get("file").is_some() && h.get("open").is_some()), "{hits:?}");
        assert_eq!(*asked, unasked + returned, "a picture is asked only when its hit is returned");
        let less: Vec<Value> = hits
            .iter()
            .cloned()
            .map(|mut h| {
                let o = h.as_object_mut().unwrap();
                assert!(o.remove("file").is_some() && o.remove("open").is_some());
                h
            })
            .collect();
        assert_eq!(&less, bare, "the same hits less their file and open");
    }
    assert!(without.iter().all(|(_, checks)| *checks == without[0].1), "with no released list no picture is asked, whatever the limit");
    let log = f.log();
    assert_eq!(log.len(), 6);
    assert!(log.iter().all(|line| line["hits"] == 3), "{log:?}");
    // one released picture among others: its hit alone has file
    release(&f, &PICS[1..2]);
    let hits = ask(3).0;
    assert_eq!(hits.iter().filter_map(|h| h.get("file").and_then(Value::as_str)).collect::<Vec<_>>(), [PICS[1]]);
    // a scope of both families: the media kinds' own cut, before the merge
    std::fs::remove_file(f.rig.state.join("gate/released.tsv")).unwrap();
    let bare = [ask_in("chats,pictures", 2).1, ask_in("chats,pictures", -1).1];
    release(&f, &PICS);
    assert_eq!([ask_in("chats,pictures", 2).1, ask_in("chats,pictures", -1).1], [bare[0] + 2, bare[1] + 3]);
    assert!(ask_in("pictures,chats", 2).0.iter().any(|h| h.get("file").is_some() && h.get("open").is_some()), "a mixed scope gives them too");
}

#[test]
fn media_md_11() {
    const PIC: &str = "files/file_abcdefgh123-x.png";
    let f = fix(true);
    // a video in the last exchange, near the query
    let with = format!("{}\n[film](../files/film.mp4)\n", conv());
    common::write_file(f.vault.path(), "Chats/C.md", &with);
    common::write_file(f.vault.path(), "files/film.mp4", "mp4");
    f.store("Chats/C.md", &f.model(), &[("t5", &Q)]);
    f.media_row("files/film.mp4", "video", &NEAR);
    gate_switches(&f, "on", "on");
    let ask = |kind: &str| f.search_with("anything", &media()).unwrap().into_iter().find(|h| h["media"] == kind).unwrap_or_else(|| panic!("no {kind}"));
    let keys = |kind: &str| (ask(kind).get("file").is_some(), ask(kind).get("open").is_some());
    assert_eq!((keys("image"), keys("audio"), keys("video")), ((false, false), (true, true), (true, false)), "not released");
    release(&f, &[PIC]);
    assert_eq!((keys("image"), keys("audio"), keys("video")), ((true, true), (true, true), (true, false)));
    let clip = std::path::PathBuf::from(ask("audio")["open"].as_str().unwrap());
    assert_eq!(clip, Vault::open(f.vault.path()).unwrap().root.join("files/file_zzzzzzzz999-y.wav"));
    assert_eq!(std::fs::read(&clip).unwrap(), b"wav");
    let open = std::path::PathBuf::from(ask("image")["open"].as_str().unwrap());
    assert!(open.is_absolute() && open.ends_with(PIC), "{open:?}");
    assert_eq!(open, Vault::open(f.vault.path()).unwrap().root.join(PIC));
    assert_eq!(std::fs::read(&open).unwrap(), b"png");
    std::fs::write(f.vault.path().join(PIC), "png, edited since").unwrap();
    assert_eq!((keys("image"), keys("audio")), ((false, false), (true, true)), "other bytes");
}

/// A chat that links one file, which has the given rows: (kind, vector).
fn one_file(file: &str, rows: &[(&str, [f32; 4])]) -> Fix {
    use enigma_mcp::store::{Row, Store, window_hash};
    let talk = chat(&["hello", "hi", &format!("here ![x](../{file})"), "nice", "bye", "bye"]);
    let mut f = Fix::new(&[("Chats/T.md", &talk), (file, "bytes")]);
    let stored: Vec<Row> = rows
        .iter()
        .enumerate()
        .map(|(i, (kind, _))| Row { anchor: format!("m{i}"), kind: (*kind).into(), date: None, hash: window_hash(&f.model(), &format!("{file} {i}")) })
        .collect();
    let mut s = Store::open(&f.rig.state).unwrap();
    s.replace(file, &sha256_hex(file.as_bytes()), &stored).unwrap();
    for (row, (_, vector)) in stored.iter().zip(rows) {
        s.put_vector(&row.hash, &f.model(), vector).unwrap();
    }
    drop(s);
    f.serve();
    gate_switches(&f, "off", "off");
    f
}

fn only_hit(f: &Fix, scope: &str) -> Value {
    let mut hits = f.search_with("anything", &Hints { scope: Some(scope.into()), ..Default::default() }).unwrap();
    assert_eq!((hits.len(), &hits[0]["path"]), (1, &json!("Chats/T.md")), "{scope}: {hits:?}");
    hits.remove(0)
}

#[test]
fn media_md_14() {
    // a film found by its sound track is still a film: the file's own type decides
    for film in ["files/talk.mp4", "files/talk.mov"] {
        let f = one_file(film, &[("video", AWAY), ("audio", Q)]);
        for (scope, kind) in [("clips", "audio"), ("videos", "video")] {
            let hit = only_hit(&f, scope);
            assert_eq!((&hit["media"], &hit["file"], hit.get("open")), (&json!(kind), &json!(film), None));
        }
    }
    for clip in ["files/c.m4a", "files/c.mp3", "files/c.ogg", "files/c.OPUS"] {
        let hit = only_hit(&one_file(clip, &[("audio", Q)]), "clips");
        assert!(hit["file"] == clip && hit.get("open").is_some(), "{hit}");
    }
}

#[test]
fn media_md_16() {
    const LINK: &str = "files/voice.wav";
    let f = one_file(LINK, &[("audio", Q)]);
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("other.wav"), "wav").unwrap();
    for name in ["real.wav", "film.mp4", "private.png"] {
        common::write_file(f.vault.path(), &format!("files/{name}"), "bytes");
    }
    let files = f.vault.path().join("files");
    for (target, opens) in [
        (files.join("real.wav"), true),
        (files.join("film.mp4"), false),
        (files.join("private.png"), false),
        (outside.path().join("other.wav"), false),
        (files.join("gone.wav"), false),
    ] {
        std::fs::remove_file(f.vault.path().join(LINK)).unwrap();
        std::os::unix::fs::symlink(&target, f.vault.path().join(LINK)).unwrap();
        assert_eq!(only_hit(&f, "clips").get("open").is_some(), opens, "{target:?}");
    }
}

#[test]
fn media_md_15() {
    let f = fix(false);
    for (scope, kinds) in [("media", vec!["audio", "image"]), ("clips", vec!["audio"])] {
        let hits = f.search_with("anything", &Hints { scope: Some(scope.into()), ..Default::default() }).unwrap();
        assert!(hits.iter().all(|h| h["path"] == "Chats/C.md" && kinds.iter().any(|k| h["media"] == *k)), "{scope}: {hits:?}");
        assert!(!hits.is_empty() && hits.iter().all(|h| h.get("file").is_none() && h.get("open").is_none()), "{scope}: {hits:?}");
    }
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
