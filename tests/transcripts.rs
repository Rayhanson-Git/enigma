//! acceptance/transcripts.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use common::write_file;
use enigma_mcp::passages::{Kind, embedded, kind, split};
use enigma_mcp::search::Hints;
use enigma_mcp::transcripts::{chat_of, is_note, path_of};
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;

/// The switches of a call are one for the process (22 §1): a test that sets them and one that compares two searches take turns.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const SEA: &str = "Chats/Sea.md";
const T: &str = "Claude/Transcripts/Chats/Sea (transcript).md";

/// SEA's transcript: a clip in turn 3, and a clip in turn 6, whose exchange opens at turn 5.
fn transcript() -> String {
    "---\ntype: transcript\n---\n\n### 3. User ([clip](../../../Media/a.wav), 4 s) - 2026-01-02 10:00:00\n\nzebra quantum crossing\n\n### 5. User - 2026-01-03 10:00:00\n\n### 6. Assistant ([clip](../../../Media/b.wav), 9 s) - 2026-01-03 10:00:00\n\nheron estuary marsh\n".into()
}

fn fix() -> Fix {
    Fix::new(&[(SEA, &three_chat()), (T, &transcript()), ("Other.md", "# Other\n\nnothing here\n")])
}

/// SEA's row t1 near the query, T's row t3 at it, both as the night read them.
fn stored() -> Fix {
    let mut f = fix();
    f.serve();
    let model = f.model();
    f.store(SEA, &model, &[("t1", &NEAR)]);
    f.store(T, &model, &[("t3", &Q)]);
    f.switch("on");
    f
}

fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().filter_map(|h| h["path"].as_str()).collect()
}

fn scoped(scope: Option<&str>, after: Option<&str>, before: Option<&str>) -> Hints {
    Hints { scope: scope.map(String::from), after: after.map(String::from), before: before.map(String::from) }
}

#[test]
fn transcripts_tr_01() {
    assert_eq!(path_of(SEA), T);
    assert_eq!(chat_of(T).as_deref(), Some(SEA));
    for p in [SEA, "Claude/Transcripts/x.md", "Other/Chats/Sea (transcript).md"] {
        assert_eq!(chat_of(p), None, "{p}");
    }
    for p in [T, SEA, "Claude/Transcripts/x.md", "Other/Chats/Sea (transcript).md", "Claude/Transcripts/ (transcript).md"] {
        assert_eq!(is_note(p), chat_of(p).is_some(), "{p}");
    }
    assert_eq!(kind(T, None), Kind::Transcript);
    assert_eq!(kind(T, Some(&transcript())), Kind::Transcript);
    assert_eq!(kind("Claude/Transcripts/x/skills/a (transcript).md", Some("text")), Kind::Transcript);
    assert_eq!(kind("Claude/Transcripts/x.md", Some("text")), Kind::Derived);
    assert!(embedded(Kind::Transcript));
    assert_eq!(Kind::Transcript.name(), "transcript");
}

#[test]
fn transcripts_tr_02() {
    let got: Vec<(String, Option<String>, String)> = split(T, &transcript(), 1800).into_iter().map(|p| (p.anchor, p.date, p.text)).collect();
    let chat: Vec<(String, Option<String>)> = split(SEA, &three_chat(), 1800).into_iter().map(|p| (p.anchor, p.date)).collect();
    assert_eq!(
        got,
        [
            ("t3".to_string(), Some("2026-01-02 10:00:00".to_string()), "User: zebra quantum crossing".to_string()),
            ("t5".to_string(), Some("2026-01-03 10:00:00".to_string()), "Assistant: heron estuary marsh".to_string()),
        ]
    );
    for (anchor, date, _) in &got {
        assert!(chat.contains(&(anchor.clone(), date.clone())), "{anchor} is not an exchange of the chat");
    }
    // one turn heading is no chat by 18 §1 rule 5: the path alone makes it a transcript, split by its turn
    let one = split(T, "### 3. User ([clip](../../../Media/a.wav), 4 s) - 2026-01-02 10:00:00\n\nzebra quantum crossing\n", 1800);
    assert_eq!(one.iter().map(|p| (p.anchor.as_str(), p.text.as_str())).collect::<Vec<_>>(), [("t3", "User: zebra quantum crossing")]);
}

#[test]
fn transcripts_tr_03() {
    let f = stored();
    let hits = f.search("unfindable words", None);
    assert!(!paths(&hits).contains(&T), "{hits:?}");
    let sea: Vec<&Value> = hits.iter().filter(|h| h["path"] == SEA).collect();
    assert_eq!(sea.len(), 1, "{hits:?}");
    assert_eq!(sea[0]["anchors"], json!(["t3", "t5", "t1"]), "{hits:?}");
    assert!(sea[0]["excerpt"].as_str().unwrap().starts_with("User: What about buoys"), "{hits:?}");
}

#[test]
fn transcripts_tr_04_and_05() {
    let f = fix();
    write_file(f.vault.path(), "Claude/Transcripts/Gone/Talk (transcript).md", "---\ntype: transcript\n---\n\n### 1. User ([clip](../../../Media/c.wav), 2 s) - 2026-02-01 09:00:00\n\nplatypus obelisk\n\n### 2. Assistant ([clip](../../../Media/d.wav), 2 s) - 2026-02-01 09:00:05\n\nplatypus reply\n");
    for mode in ["off", "on"] {
        f.switch(mode);
        let hits = f.search("zebra quantum crossing", None);
        assert_eq!(paths(&hits).iter().filter(|p| **p == SEA).count(), 1, "{mode}: {hits:?}");
        assert!(paths(&hits).iter().all(|p| chat_of(p).is_none()), "{mode}: {hits:?}");
        // TR-05: the folder holds the transcript and not its chat; the orphan's chat does not exist
        let inside = f.search("zebra quantum crossing", Some("Claude"));
        assert!(paths(&inside).iter().all(|p| *p != SEA && chat_of(p).is_none()), "{mode}: {inside:?}");
        let orphan = f.search("platypus obelisk", None);
        assert!(paths(&orphan).iter().all(|p| chat_of(p).is_none() && !p.contains("Talk")), "{mode}: {orphan:?}");
    }
}

/// TR-55: no passage lane, so the words lane, the small model's stand-in (it knows the word 'freight') and the phrase lane.
fn lanes(f: &Fix, cache: &str) {
    std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "off", "mode": "lite", "search_cache": cache, "router": "on"}).to_string()).unwrap();
}

#[test]
fn transcripts_tr_55() {
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    const KYOTO: &str = "Chats/Kyoto itinerary.md";
    // BARE is a note of no text at all: it is no transcript note, so it stays a candidate, found by its name
    const BARE: &str = "Z/Itinerary.md";
    // AAA and BBB: 'transcript walrus' puts AAA first only while no transcript note counts among the documents
    // that hold the word 'transcript' (its name holds it three times): that order shows the words lane's N and df
    let base = [
        ("A/Beta.md", "# Beta\n\nkyoto itinerary\n".to_string()),
        (KYOTO, three_chat()),
        (BARE, String::new()),
        ("M/Aaa.md", "transcript".to_string()),
        ("M/Bbb.md", "walrus pad pad pad pad pad pad pad".to_string()),
    ];
    let made = |note: Option<&str>| {
        let mut notes: Vec<(String, String)> = base.iter().map(|(p, t)| (p.to_string(), t.clone())).collect();
        notes.extend(note.map(|n| (path_of(KYOTO), n.to_string())));
        let refs: Vec<(&str, &str)> = notes.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        Fix::new(&refs)
    };
    // every note holds 'freight' outside what its turns hold, so that one left a candidate is found by the small model
    let head = "---\ntype: transcript\nsource: freight\n---\n\n";
    let headings = format!("{head}### 1. User ([picture](../../../Media/freight.png)) - 2026-01-01 10:00:00\n\n### 3. User ([picture](../../../Media/b.png)) - 2026-01-02 10:00:00\n");
    // white space by 00 §3.3, a file separator among it
    let opening = format!("{head}### 1. User - 2026-01-01 10:00:00\n \n\t{}\n", '\u{1c}');
    let silent = format!("{head}### 1. User ([clip](../../../Media/freight.wav), 4 s) - 2026-01-01 10:00:00\n\n(silence, 4 s)\n\n### 3. User ([clip](../../../Media/b.wav), 12 s) - 2026-01-02 10:00:00\n\n(silence, 12 s)\n");
    // an opening turn, and a clip's turn whose exchange is archived below
    let heard = format!("{head}### 1. User - 2026-01-01 10:00:00\n\n### 3. User ([clip](../../../Media/freight.wav), 4 s) - 2026-01-02 10:00:00\n\nkyoto itinerary kyoto itinerary\n");
    for cache in ["off", "on"] {
        let plain = made(None);
        lanes(&plain, cache);
        let want = plain.search("itinerary kyoto", None);
        assert_eq!(paths(&want), ["A/Beta.md", KYOTO, BARE], "{cache}: {want:?}");
        let counted = plain.search("transcript walrus", None);
        assert_eq!(paths(&counted), ["M/Aaa.md", "M/Bbb.md"], "{cache}: {counted:?}");
        for (name, note, archived) in
            [("headings", headings.as_str(), false), ("frontmatter", head, false), ("opening", opening.as_str(), false), ("silent", silent.as_str(), false), ("archived", heard.as_str(), true)]
        {
            let f = made(Some(note));
            lanes(&f, cache);
            let (wanted, counted) = if archived {
                // the same exchange is archived in the vault without a note, so that only the note differs
                write_file(plain.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Kyoto itinerary#t3]] 2026-01-05\n");
                write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Kyoto itinerary#t3]] 2026-01-05\n");
                (plain.search("itinerary kyoto", None), plain.search("transcript walrus", None))
            } else {
                (want.clone(), counted.clone())
            };
            // the archive's own list is a note that holds the words too
            assert!(paths(&wanted).first() == Some(&"A/Beta.md") && paths(&wanted).contains(&KYOTO) && paths(&wanted).contains(&BARE), "{cache} {name}: {wanted:?}");
            assert_eq!(paths(&counted)[..2], ["M/Aaa.md", "M/Bbb.md"], "{cache} {name}: {counted:?}");
            assert_eq!(f.search("itinerary kyoto", None), wanted, "{cache} {name}");
            assert_eq!(f.search("transcript walrus", None), counted, "{cache} {name}");
            let freight = f.search("freight", None);
            assert!(freight.is_empty(), "{cache} {name}: {freight:?}");
        }
        // a note that holds something is a candidate as before, read with its frontmatter, its headings and its
        // name: found by a word of what it holds, by a word of its frontmatter, by a word of a heading's link and
        // by the word 'transcript', which only its name holds, each in the words lane and in the phrase lane. The
        // silence line's characters inside a heard line are words; a heard line beside a clip that said nothing
        // is enough; so is a line read in a picture; and a line is the silence line only with digits 0 to 9.
        for (name, body, word) in [
            ("inside", "walnut (silence, 4 s) walnut", "walnut"),
            ("beside", "(silence, 4 s)\n\nwalnut", "walnut"),
            ("read", "> walnut", "walnut"),
            ("letters", "(silence, four s)", "four"),
            ("other digits", "(silence, \u{ff14} s)", "silence"),
        ] {
            let f = made(Some(&format!("---\nsource: freight\n---\n\n### 1. User ([clip](../../../Media/q.wav), 4 s; [clip](../../../Media/r.wav), 2 s) - 2026-01-01 10:00:00\n\n{body}\n")));
            lanes(&f, cache);
            for q in [word, "freight", "wav", "transcript"] {
                let hits = f.search(q, None);
                let found: Vec<&Value> = hits.iter().filter(|h| h["path"] == KYOTO).collect();
                assert_eq!(found.len(), 1, "{cache} {name} {q}: {hits:?}");
                let why = found[0]["why"].as_array().unwrap();
                assert!(why.contains(&json!("words")) && why.contains(&json!("phrase")), "{cache} {name} {q}: {hits:?}");
            }
        }
    }
}

/// TR-55b: with the passage lane on, the stored row of a note whose turns hold nothing takes no place.
#[test]
fn transcripts_tr_55b() {
    let silent = "---\ntype: transcript\n---\n\n### 3. User ([clip](../../../Media/a.wav), 4 s) - 2026-01-02 10:00:00\n\n(silence, 4 s)\n";
    let hits = |note: bool| {
        let chat = three_chat();
        let mut notes = vec![(SEA, chat.as_str()), ("Other.md", "# Other\n\nnothing here\n")];
        if note {
            notes.push((T, silent));
        }
        let mut f = Fix::new(&notes);
        f.serve();
        let model = f.model();
        f.store(SEA, &model, &[("t1", &NEAR)]);
        if note {
            f.store(T, &model, &[("t3", &Q)]);
        }
        f.switch("on");
        f.search("unfindable words", None)
    };
    let without = hits(false);
    assert_eq!(without.iter().find(|h| h["path"] == SEA).unwrap()["anchors"][0], json!("t1"), "{without:?}");
    assert_eq!(hits(true), without);
}

#[test]
fn transcripts_tr_06() {
    let f = stored();
    write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Sea#t3]] 2026-01-05\n");
    let hits = f.search("unfindable words", None);
    let sea = hits.iter().find(|h| h["path"] == SEA).unwrap();
    // T's row t3 no longer scores, so SEA's own row places it; T's t5 is no new anchor
    assert_eq!(sea["anchors"], json!(["t1", "head", "t5"]), "{hits:?}");
    f.switch("off");
    let words = f.search("zebra quantum crossing", None);
    assert!(paths(&words).iter().all(|p| *p != SEA && chat_of(p).is_none()), "{words:?}");
    let archive = f.search_with("buoys", &scoped(Some("archive"), None, None)).unwrap();
    assert_eq!(paths(&archive), [SEA], "{archive:?}");
    assert_eq!(archive[0]["anchors"], json!(["t3"]));
}

#[test]
fn transcripts_tr_07() {
    let f = fix();
    f.switch("off");
    let found = |h: Hints| paths(&f.search_with("zebra quantum crossing", &h).unwrap()).iter().map(|p| p.to_string()).collect::<Vec<_>>();
    assert_eq!(found(scoped(Some("chats"), None, None)), [SEA]);
    assert!(found(scoped(Some("notes"), None, None)).iter().all(|p| p != SEA && chat_of(p).is_none()));
    assert_eq!(found(scoped(None, Some("2026-01-02"), Some("2026-01-02"))), [SEA]);
    assert!(found(scoped(None, Some("2026-03-01"), Some("2026-03-02"))).is_empty());
}

#[test]
fn transcripts_tr_08() {
    let talk = "# Talk\n\n### 1. User - 2026-01-01 10:00:00\n\nhello\n\n### 2. Assistant - 2026-01-01 10:00:05\n\n[spoken](../Media/a.wav)\n\n### 3. User - 2026-01-02 10:00:00\n\nbye\n\n### 4. Assistant - 2026-01-02 10:00:05\n\nbye\n";
    let note = "---\ntype: transcript\n---\n\n### 1. User - 2026-01-01 10:00:00\n\n### 2. Assistant ([clip](../../../Media/a.wav), 3 s) - 2026-01-01 10:00:05\n\nhello there\n\n### 3. User ([clip](../../../Media/a.wav), 3 s) - 2026-01-02 10:00:00\n\nagain\n";
    let notes = [(path_of("Zeta/Talk.md"), note.to_string()), ("Zeta/Talk.md".to_string(), talk.to_string())];
    let files: HashSet<String> = ["Media/a.wav".to_string()].into();
    let parents = enigma_mcp::media_map::parents(&notes, &files);
    assert_eq!(parents.get("Media/a.wav"), Some(&("Zeta/Talk.md".to_string(), "t1".to_string())));
}

#[test]
fn transcripts_tr_09() {
    let f = fix();
    let scan = enigma_mcp::indexer::scan_notes(&Vault::open(f.vault.path()).unwrap()).unwrap();
    assert!(scan.contains_key(SEA) && !scan.contains_key(T), "{:?}", scan.keys());
}

#[test]
fn transcripts_tr_10() {
    let f = stored();
    write_file(f.vault.path(), T, &format!("{}\n### 7. User ([clip](../../../Media/e.wav), 1 s) - 2026-01-04 10:00:00\n\nlate words\n", transcript()));
    let hits = f.search("unfindable words", None);
    let sea = hits.iter().find(|h| h["path"] == SEA).unwrap();
    assert_eq!(sea["anchors"], json!(["t1", "head", "t3"]), "{hits:?}");
    assert!(!paths(&hits).contains(&T), "{hits:?}");
}

#[test]
fn transcripts_tr_28() {
    // the speech model needs the memory the model server holds: the step does not start beside it
    let mut f = fix();
    f.serve();
    std::fs::write(f.rig.state.join("switches.json"), json!({"transcripts": "on"}).to_string()).unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .args(["transcribe", f.vault.path().to_str().unwrap(), "--state-dir", f.rig.state.to_str().unwrap(), "--attended", "--minutes", "5"])
        .output()
        .unwrap();
    assert_eq!((o.status.code(), String::from_utf8_lossy(&o.stdout).as_ref()), (Some(0), "transcripts: not started: the model server is running\n"));
}

#[test]
fn rerank_rr_18() {
    let f = fix();
    f.rig.serve_reranker();
    std::fs::write(f.rig.state.join("switches.json"), json!({"transcripts": "on"}).to_string()).unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .args(["transcribe", f.vault.path().to_str().unwrap(), "--state-dir", f.rig.state.to_str().unwrap(), "--attended", "--minutes", "5"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout), "transcripts: not started: the model server is running\n");
}

#[test]
fn rerank_rr_17() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let f = stored();
    f.rig.serve_reranker();
    std::fs::write(f.rig.state.join("switches.json"), f.rig.rerank_on(json!({"mode": "lite", "search_lane": "on"})).to_string()).unwrap();
    let read = |query: &str| {
        f.search_with(query, &Hints::default()).unwrap();
        let asked = f.rig.reranked().unwrap();
        asked["documents"].as_array().unwrap().iter().map(|d| d.as_str().unwrap().to_string()).find(|d| d.starts_with("Sea\n")).unwrap()
    };
    assert!(read("nothing").contains("zebra quantum crossing"), "by its anchor");
}

#[test]
fn transcripts_tr_11() {
    // the drawers count a transcript under its own kind, and a vault without one lists no such key
    let f = fix();
    let v = Vault::open(f.vault.path()).unwrap();
    let drawers = enigma_mcp::shed::drawers(&v, &f.rig.state).unwrap();
    assert_eq!((&drawers["drawers"]["transcript"], &drawers["drawers"]["chat"]), (&json!(1), &json!(1)), "{drawers}");
    let plain = Fix::new(&[(SEA, &three_chat())]);
    let drawers = enigma_mcp::shed::drawers(&Vault::open(plain.vault.path()).unwrap(), &plain.rig.state).unwrap();
    assert!(drawers["drawers"].get("transcript").is_none(), "{drawers}");
}

#[test]
fn transcripts_tr_12() {
    // a long exchange of a transcript is several windows; the hit names the chat's exchange, never a window of the transcript
    let long = format!("### 3. User ([clip](../../../Media/a.wav), 90 s) - 2026-01-02 10:00:00\n\n{}\n", vec!["zebra quantum crossing over the long estuary bridge at dawn"; 60].join("\n"));
    let mut f = Fix::new(&[(SEA, &three_chat()), (T, &long), ("Other.md", "# Other\n\nnothing here\n")]);
    f.serve();
    let model = f.model();
    assert!(split(T, &long, 1800).iter().any(|p| p.anchor == "t3.2"));
    f.store(SEA, &model, &[("t1", &NEAR)]);
    f.store(T, &model, &[("t3.2", &Q)]);
    f.switch("on");
    let hits = f.search("unfindable words", None);
    let sea = hits.iter().find(|h| h["path"] == SEA).unwrap();
    assert_eq!(sea["anchors"], json!(["t3", "t1", "head"]), "{hits:?}");
}

#[test]
fn transcripts_tr_13() {
    // the night's self-test (31 §7) counts a transcript's row as its chat's: a chat found through what its clips
    // said has not failed its probe, and is not queued for new keys
    let decoys: Vec<(String, String)> = (0..10).map(|i| (format!("Chats/D{i}.md"), chat(&[&format!("decoy question {i} about tides"), "answer"]))).collect();
    let (z, note) = (three_chat(), "### 1. User ([clip](../../../Media/a.wav), 1 s) - 2026-01-01 10:00:00\n\none\n\n### 3. User ([clip](../../../Media/b.wav), 1 s) - 2026-01-02 10:00:00\n\ntwo\n\n### 5. User ([clip](../../../Media/c.wav), 1 s) - 2026-01-03 10:00:00\n\nthree\n");
    let own = path_of("Chats/Z.md");
    let mut notes: Vec<(&str, &str)> = decoys.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    notes.extend([("Chats/Z.md", z.as_str()), (own.as_str(), note)]);
    let mut f = Fix::new(&notes);
    f.serve();
    let model = f.model();
    for (p, _) in &decoys {
        f.store_or(p, &model, &[], &NEAR);
    }
    f.store("Chats/Z.md", &model, &[]);
    f.store(&own, &model, &[("t1", &Q), ("t3", &Q), ("t5", &Q)]);
    std::fs::create_dir_all(f.rig.state.join("selftest")).unwrap();
    let v = Vault::open(f.vault.path()).unwrap();
    enigma_mcp::selftest::run(&v, &f.rig.state, f.helper.as_ref().unwrap(), std::time::SystemTime::now() + std::time::Duration::from_secs(60), "2026-11-19").unwrap();
    assert!(!enigma_mcp::selftest::queue(&f.rig.state).iter().any(|at| at.starts_with("Chats/Z.md")), "{:?}", enigma_mcp::selftest::queue(&f.rig.state));
}

#[test]
fn transcripts_tr_43() {
    // 36 §2.5: under a media scope a transcript's links are not read; the clip is found through its chat
    let talk = chat(&["hello", "hi", "hm", "ok", "listen ![clip](../files/clip.wav)", "nice"]);
    let note = "---\ntype: transcript\n---\n\n### 5. User ([clip](../../../files/clip.wav), 4 s) - 2026-01-03 10:00:00\n\nwords that were said\n";
    let mut f = Fix::new(&[("Chats/A.md", &talk), (&path_of("Chats/A.md"), note), ("files/clip.wav", "wav")]);
    f.media_row("files/clip.wav", "audio", &Q);
    f.serve();
    for files in ["off", "on"] {
        std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "on", "media_files": files}).to_string()).unwrap();
        for scope in ["clips", "media"] {
            let hits = f.search_with("a boat at sea", &scoped(Some(scope), None, None)).unwrap();
            assert_eq!(paths(&hits), ["Chats/A.md"], "media_files {files}, scope {scope}: {hits:?}");
            assert_eq!(hits[0]["media"], json!("audio"));
        }
    }
}

#[test]
fn transcripts_tr_44() {
    // 36 §1.5: a stray copy of a transcript note is read by no step that sends text to an agent
    const COPY: &str = "Claude/Transcripts/Chats/Sea (transcript) 2.md";
    let f = Fix::new(&[(SEA, &three_chat()), (T, &transcript()), (COPY, &transcript())]);
    assert_eq!(chat_of(COPY), None);
    assert_eq!((kind(COPY, Some(&transcript())), kind(COPY, None)), (Kind::Derived, Kind::Derived));
    assert!(!embedded(kind(COPY, Some(&transcript()))));
    let v = Vault::open(f.vault.path()).unwrap();
    let scan = enigma_mcp::indexer::scan_notes(&v).unwrap();
    assert!(scan.contains_key(SEA) && !scan.contains_key(T) && !scan.contains_key(COPY), "{:?}", scan.keys());
    let packs = enigma_mcp::stages::packs(&v).unwrap();
    assert!(packs.iter().any(|(_, note, _)| note == SEA) && packs.iter().all(|(_, note, text)| note != COPY && !text.contains("zebra quantum crossing")), "{:?}", packs.iter().map(|p| &p.1).collect::<Vec<_>>());
}

/// Keeps every prompt a stage would send.
struct Prompts(std::sync::Mutex<String>);
impl enigma_mcp::extractor::Complete for Prompts {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn complete_json(&self, prompt: &str) -> enigma_mcp::error::Result<Value> {
        self.0.lock().unwrap().push_str(prompt);
        Ok(json!({"exchanges": []}))
    }
}

#[test]
fn transcripts_tr_56() {
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // 36 §1.6: what was heard goes to no agent wherever its note is listed: in a folder that the disk had before in
    // other letters, or through a link elsewhere in the vault
    const LOWER: &str = "Claude/transcripts/Chats/Sea (transcript).md";
    const LINK: &str = "Notes/talk.md";
    // two turns that hold clips, so that the note reads as a chat wherever its path does not say what it is
    let note = transcript();
    let marked = format!("\u{FEFF}{}", note.replace('\n', "\r\n"));
    let old_mac = note.replace('\n', "\r");
    for (place, text) in [(LOWER, &note), (LOWER, &marked), (LOWER, &old_mac), (LINK, &note)] {
        let f = Fix::new(&[(SEA, &three_chat()), ("Notes/mine.md", "---\ntype: transcript\n---\n\n# A meeting\n\nminutes the owner keeps\n"), (if place == LINK { T } else { place }, text)]);
        if place == LINK {
            std::os::unix::fs::symlink(f.vault.path().join(T), f.vault.path().join(LINK)).unwrap();
        }
        let v = Vault::open(f.vault.path()).unwrap();
        assert!(enigma_mcp::search::walk(&v, None).unwrap().iter().any(|(_, rel)| rel == place), "the walk lists {place}");
        for drawers in ["off", "on"] {
            std::fs::write(f.rig.state.join("switches.json"), json!({"seal": "on", "drawers": drawers}).to_string()).unwrap();
            enigma_mcp::switches::refresh_call(&f.rig.state);
            let scan = enigma_mcp::indexer::scan_notes(&v).unwrap();
            assert!(scan.contains_key(SEA) && scan.contains_key("Notes/mine.md") && !scan.contains_key(place), "{place}, drawers {drawers}: {:?}", scan.keys());
        }
        let packs = enigma_mcp::stages::packs(&v).unwrap();
        assert!(packs.iter().any(|(_, n, _)| n == SEA) && packs.iter().all(|(_, _, t)| !t.contains("zebra quantum crossing")), "{place}: the re-read");
        let seen = Prompts(std::sync::Mutex::new(String::new()));
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        let _ = enigma_mcp::keys::stage(&v, &f.rig.state, "m", &seen, later);
        let sent = seen.0.lock().unwrap().clone();
        assert!(sent.contains("--- exchange ") && !sent.contains("zebra quantum crossing"), "{place}: the search keys");
    }
}

#[test]
fn transcripts_tr_57() {
    // 36 §2.3: the chat was added to since the night and its transcript was not: found by meaning, the transcript
    // still brings its chat, in the place its own row has in the small lane
    let mut f = fix();
    f.serve();
    let model = f.model();
    f.store(SEA, &model, &[("t1", &Q)]);
    f.store(T, &model, &[("t3", &NEAR)]);
    std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "on"}).to_string()).unwrap();
    let sea = f.vault.path().join(SEA);
    std::fs::write(&sea, format!("{}\nadded since\n", std::fs::read_to_string(&sea).unwrap())).unwrap();
    let hits = f.search("unfindable words", None);
    let found = paths(&hits);
    assert_eq!(found.iter().filter(|p| **p == SEA).count(), 1, "{found:?}");
    assert!(!found.contains(&T), "{found:?}");
}
