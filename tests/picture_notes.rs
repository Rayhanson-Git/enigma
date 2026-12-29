//! acceptance/transcripts.yaml, TR-46, TR-47, TR-49, TR-50, TR-52 and TR-53: pictures in the transcript note (36 §8).
//! Made-up pictures, hashes and texts: the kept words and the gate's record are written by hand, no picture is read
//! and nothing is sent.
mod common;
use common::write_file;
use enigma_mcp::gate::{self, Reason};
use enigma_mcp::picture_notes::{self, HEAD, Item, Turn, quoted, text, turns, without_pictures};
use enigma_mcp::picture_words::{self, Kept};
use enigma_mcp::store::sha256_hex;
use enigma_mcp::transcripts::{self, Passed, Pictures, path_of};
use enigma_mcp::vault::Vault;
use serde_json::json;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const SEA: &str = "Chats/Sea.md";
const CHAT: &str = "# Sea\n\n### 1. User - 2026-12-01 09:14:05\n\nHere is my pass [pass](../Pics/pass.png) and the other [held](../Pics/held.png)\n\n### 2. Assistant - 2026-12-01 09:14:20\n\nHave a good flight.\n\n### 3. User - 2026-12-02 08:00:00\n\na typed question\n\n### 4. Assistant - 2026-12-02 08:00:09\n\nSee [late](../Pics/late.png)\n";
const PLAIN: &str = "# Plain\n\n### 1. User - 2026-12-03 09:00:00\n\nno picture here\n\n### 2. Assistant - 2026-12-03 09:00:05\n\nNone.\n";
const PASS: &str = "Pics/pass.png";
const HELD: &str = "Pics/held.png";
const LATE: &str = "Pics/late.png";
const PASS_WORDS: &str = "Gate B12 PICMARK [see map](http://x.example)\n### 4. User - 2026-12-01 09:15:00";
const LATE_WORDS: &str = "the late words";
/// The note of SEA with the words of its two clear pictures.
const NOTE: &str = "---\ntype: transcript\n---\n\n### 1. User ([picture](../../../Pics/pass.png), 2 lines; [picture](../../../Pics/held.png)) - 2026-12-01 09:14:05\n\n> Gate B12 PICMARK \\[see map\\]\\(http://x.example)\n> \\#\\#\\# 4. User - 2026-12-01 09:15:00\n\n### 3. User - 2026-12-02 08:00:00\n\n### 4. Assistant ([picture](../../../Pics/late.png), 1 lines) - 2026-12-02 08:00:09\n\n> the late words\n";
/// The same with no words for the first picture.
const NOTE_WITHOUT_PASS: &str = "---\ntype: transcript\n---\n\n### 1. User ([picture](../../../Pics/pass.png); [picture](../../../Pics/held.png)) - 2026-12-01 09:14:05\n\n### 3. User - 2026-12-02 08:00:00\n\n### 4. Assistant ([picture](../../../Pics/late.png), 1 lines) - 2026-12-02 08:00:09\n\n> the late words\n";
const MODEL: &str = "stand-in";

fn clip(name: &str, said: &str) -> Item {
    Item::Clip { name: name.into(), said: said.into() }
}

fn picture(link: &str, lines: &[&str], of: usize) -> Item {
    Item::Picture { link: link.into(), lines: lines.iter().map(|line| line.to_string()).collect(), of }
}

fn turn(n: usize, role: &str, items: Vec<Item>) -> Turn {
    Turn { n: n.to_string(), role: role.into(), date: format!("2026-01-0{n} 10:00:00"), items }
}

#[test]
fn transcripts_tr_46() {
    const TEXT: &str = "plain words\n\n### 3. User - 2026-01-01 10:00:00\n---\n```dataviewjs\n[asset: sediment://file_aaaaaaaa]\nsee [a](b.md) and ![c](d.png) and [[e]] and <img src=x> and #tag and back\\slash\n(a) [b] (c)\ttab\rret\u{2028}sep\u{202E}turn\u{200F}mark\n~~~ and %% hidden %% and $$x$$ and `= this.file` at 50% for $5";
    let (lines, of, used) = quoted(TEXT, 1000);
    assert_eq!(
        lines,
        [
            "> plain words",
            ">",
            "> \\#\\#\\# 3. User - 2026-01-01 10:00:00",
            "> ---",
            "> \\`\\`\\`dataviewjs",
            "> \\[asset: sediment://file_aaaaaaaa\\]",
            "> see \\[a\\]\\(b.md) and !\\[c\\]\\(d.png) and \\[\\[e\\]\\] and \\<img src=x> and \\#tag and back\\\\slash",
            "> (a) \\[b\\] (c) tab ret sep turn mark",
            "> \\~\\~\\~ and \\%\\% hidden \\%\\% and \\$\\$x\\$\\$ and \\`= this.file\\` at 50\\% for \\$5",
        ]
    );
    assert_eq!((of, used), (9, TEXT.replace('\n', "").chars().count()));
    // a fence of the text opens no fence in the note: the exchange's text holds every line after it
    let fenced = text(&[turn(1, "User", vec![Item::Picture { link: "p.png".into(), lines: lines.clone(), of }])]);
    let split = enigma_mcp::passages::split("Claude/Transcripts/n (transcript).md", &fenced, 100_000);
    assert!(split.len() == 1 && split[0].text.contains("dataviewjs") && split[0].text.contains("for \\$5"), "{:?}", split.iter().map(|p| &p.text).collect::<Vec<_>>());
    // no line of it is anything but words to the readers of the note
    let note = text(&[turn(1, "User", vec![Item::Picture { link: "p.png".into(), lines: lines.clone(), of }])]);
    assert_eq!(enigma_mcp::passages::turn_heads(&note).len(), 1);
    let files: HashSet<String> = ["b.md", "d.png", "e.md", "p.png"].iter().map(|f| format!("Claude/Transcripts/{f}")).collect();
    let links: Vec<String> = enigma_mcp::attachments::links_in("Claude/Transcripts/n (transcript).md", &note, &files).into_iter().map(|(_, file)| file).collect();
    assert_eq!(links, ["Claude/Transcripts/p.png"]);
    // whole lines only, while they fit
    assert_eq!(quoted("12345\n123\n1", 8), (vec!["> 12345".to_string(), "> 123".to_string()], 3, 8));
    assert_eq!(quoted("12345\n123\n1", 7), (vec!["> 12345".to_string()], 3, 5));
    assert_eq!(quoted("12345\n123\n1", 4), (vec![], 3, 0));
    assert_eq!(quoted("", 10), (vec![">".to_string()], 1, 0));
}

#[test]
fn transcripts_tr_47() {
    // the clips' note of TR-22
    const CLIPS: &str = "---\ntype: transcript\n---\n\n### 1. User ([clip](../../../Media/voice%20notes/file_aaaaaaaa-1.wav), 1 s) - 2026-01-01 10:00:00\n\nwords 1\n\n### 2. Assistant ([clip](../../../Media/file_bbbbbbbb.wav), 2 s) - 2026-01-01 10:00:05\n\nwords 2\n\n### 3. User - 2026-01-02 09:00:00\n\n### 4. Assistant ([clip](../../../Media/file_cccccccc.wav), 2 s) - 2026-01-02 09:00:07\n\nwords 3\n\n### 5. User ([clip](../../../Media/file_dddddddd.wav), 2 s) - 2026-01-03 08:00:00\n\n(silence, 2 s)\n";
    let read = turns(CLIPS).unwrap();
    assert_eq!((read.len(), text(&read)), (5, CLIPS.to_string()));
    assert_eq!(without_pictures(CLIPS).as_deref(), Some(CLIPS));
    assert_eq!((text(&[]), turns(HEAD).map(|t| t.len())), (HEAD.to_string(), Some(0)));
    // a note with clips and pictures
    let a = "[clip](../a.wav), 1 s";
    let b = "[clip](../b.wav), 2 s";
    let with = [
        turn(1, "User", vec![picture("../p1.png", &["> one", ">", "> three"], 3)]),
        turn(2, "Assistant", vec![clip(a, "> heard, and it begins like a quote"), picture("../p2.png", &["> a", "> b"], 5), picture("../p3.png", &[], 3), picture("../p4.png", &[], 0)]),
        turn(3, "User", vec![picture("../p5.png", &["> only pictures here"], 1)]),
        turn(4, "Assistant", vec![picture("../p6.png", &[], 0)]),
        turn(5, "User", vec![]),
        turn(6, "Assistant", vec![picture("../p7.png", &["> x"], 1), clip(b, "\\#not a heading")]),
        turn(7, "User", vec![picture("../p8.png", &["> y"], 1)]),
        turn(8, "Assistant", vec![clip(a, "(silence, 1 s)")]),
    ];
    let note = text(&with);
    assert_eq!(
        note,
        "---\ntype: transcript\n---\n\n### 1. User ([picture](../p1.png), 3 lines) - 2026-01-01 10:00:00\n\n> one\n>\n> three\n\n### 2. Assistant ([clip](../a.wav), 1 s; [picture](../p2.png), 2 lines of 5; [picture](../p3.png), 0 lines of 3; [picture](../p4.png)) - 2026-01-02 10:00:00\n\n> heard, and it begins like a quote\n\n> a\n> b\n\n### 3. User ([picture](../p5.png), 1 lines) - 2026-01-03 10:00:00\n\n> only pictures here\n\n### 4. Assistant ([picture](../p6.png)) - 2026-01-04 10:00:00\n\n### 5. User - 2026-01-05 10:00:00\n\n### 6. Assistant ([picture](../p7.png), 1 lines; [clip](../b.wav), 2 s) - 2026-01-06 10:00:00\n\n> x\n\n\\#not a heading\n\n### 7. User ([picture](../p8.png), 1 lines) - 2026-01-07 10:00:00\n\n> y\n\n### 8. Assistant ([clip](../a.wav), 1 s) - 2026-01-08 10:00:00\n\n(silence, 1 s)\n"
    );
    assert!(turns(&note).is_some_and(|read| read == with));
    assert!(picture_notes::has_pictures(&note) && !picture_notes::has_pictures(CLIPS));
    // taken out: the first exchange keeps its first turn's heading for the clip of turn 2; the exchange of turn 3
    // held only pictures and is gone; the exchange of turn 5 keeps its clip; turn 7 stays to open turn 8's
    let clips = [
        turn(1, "User", vec![]),
        turn(2, "Assistant", vec![clip(a, "> heard, and it begins like a quote")]),
        turn(5, "User", vec![]),
        turn(6, "Assistant", vec![clip(b, "\\#not a heading")]),
        turn(7, "User", vec![]),
        turn(8, "Assistant", vec![clip(a, "(silence, 1 s)")]),
    ];
    assert_eq!(without_pictures(&note), Some(text(&clips)));
    // a note of pictures only is its frontmatter alone
    assert_eq!(without_pictures(&text(&with[2..4])).as_deref(), Some(HEAD));
    // not in the shape: nothing is read, and a note that names a picture is not guessed at
    let odd = [
        note.strip_prefix("---\n").unwrap().to_string(),
        format!("{note}a line by hand\n"),
        note.replace("> one\n>\n", "> one\n"),
        note.replace("3 lines)", "4 lines)"),
        // a line of the owner's in the place of a quoted one: the count of lines still holds
        note.replace("> only pictures here", "Owner text that must stay"),
        note.replace("> x\n", ">x\n"),
        note.replace("---\n\n### 1.", "---\n\nfirst a word\n\n### 1."),
        note.replace("[picture](../p4.png)", "[film](../p4.mov)"),
        note.replace("\n\n### 3.", "\n### 3."),
        note.replace("> a\n> b\n", "> a\n\n> b\n"),
    ];
    for changed in &odd {
        assert!(changed != &note && turns(changed).is_none() && without_pictures(changed).is_none(), "{changed}");
    }
    // a note that names no picture is left as it is, whatever its shape
    let by_hand = format!("{CLIPS}a line by hand\n");
    assert_eq!((turns(&by_hand).is_none(), without_pictures(&by_hand)), (true, Some(by_hand.clone())));
}

/// TR-49's vault and state: the kept words and the record, by hand.
struct Rig {
    vault: TempDir,
    state: TempDir,
}

fn hash(file: &str) -> String {
    sha256_hex(format!("GIF89a the bytes of {file}").as_bytes())
}

fn stamp() -> String {
    format!("{}|eng|reader 9.9", gate::rules())
}

impl Rig {
    fn new() -> Rig {
        let rig = Rig { vault: tempfile::tempdir().unwrap(), state: tempfile::tempdir().unwrap() };
        write_file(rig.vault.path(), SEA, CHAT);
        write_file(rig.vault.path(), "Chats/Plain.md", PLAIN);
        for file in [PASS, HELD, LATE] {
            write_file(rig.vault.path(), file, &format!("GIF89a the bytes of {file}"));
        }
        std::fs::create_dir_all(rig.state.path().join("gate")).unwrap();
        rig.switches(json!({}));
        std::fs::write(rig.gate("verdicts.tsv"), format!("{}\n{}\tclear\n{}\ta password field\n{}\tclear\n", stamp(), hash(PASS), hash(HELD), hash(LATE))).unwrap();
        rig.keep();
        rig
    }

    fn gate(&self, name: &str) -> std::path::PathBuf {
        self.state.path().join("gate").join(name)
    }

    fn keep(&self) {
        let words = BTreeMap::from([(hash(PASS), PASS_WORDS.to_string()), (hash(LATE), LATE_WORDS.to_string())]);
        picture_words::keep(self.state.path(), &Kept { stamp: stamp(), words }).unwrap();
    }

    /// The three switches on, but for what `more` says.
    fn switches(&self, more: serde_json::Value) {
        let mut all = json!({"captions": "on", "ocr": "on", "picture_notes": "on"});
        for (name, value) in more.as_object().unwrap() {
            all[name] = value.clone();
        }
        std::fs::write(self.state.path().join("switches.json"), all.to_string()).unwrap();
    }

    /// The stages' pass. Whatever it does, it changes no note's heard part: every call proves that again.
    fn pass(&self) -> Passed {
        let v = Vault::open(self.vault.path()).unwrap();
        let before = heard_parts(self.vault.path());
        let passed = transcripts::picture_pass(&v, self.state.path(), MODEL, SystemTime::now() + Duration::from_secs(60)).unwrap().expect("the lock is free");
        let after = heard_parts(self.vault.path());
        for (note, heard) in before {
            assert_eq!(after.get(&note), Some(&heard), "the heard part of {note}");
        }
        passed
    }

    fn note(&self, chat: &str) -> Option<String> {
        std::fs::read_to_string(self.vault.path().join(path_of(chat))).ok()
    }
}

/// Each note under Claude/Transcripts that can be read, with its heard part: the note with its pictures taken out
/// (nothing for a note that names a picture and is not in the shape, which a pass leaves whole).
fn heard_parts(vault: &Path) -> BTreeMap<String, Option<String>> {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().is_dir() { walk(&entry.path(), out) } else { out.push(entry.path()) }
        }
    }
    let mut files = vec![];
    walk(&vault.join("Claude/Transcripts"), &mut files);
    let text = |file: &std::path::PathBuf| std::fs::read_to_string(file).ok().map(|text| text.replace("\r\n", "\n").trim_start_matches('\u{FEFF}').to_string());
    files.iter().filter_map(|file| Some((file.display().to_string(), without_pictures(&text(file)?)))).collect()
}

fn written(written: usize, linked: usize, worded: usize) -> Passed {
    Passed { written, pictures: Pictures { linked, worded, cut: 0 }, ..Default::default() }
}

#[test]
fn transcripts_tr_49() {
    let rig = Rig::new();
    assert_eq!(rig.pass(), written(1, 3, 2));
    assert_eq!(rig.note(SEA).as_deref(), Some(NOTE));
    assert_eq!(rig.note("Chats/Plain.md"), None);
    assert_eq!(rig.pass(), written(0, 3, 2), "a second pass writes nothing");
    // the note splits into the chat's exchanges, and its links are its three pictures
    let t = path_of(SEA);
    let anchors: Vec<String> = enigma_mcp::passages::split(&t, NOTE, 1800).into_iter().map(|p| p.anchor).collect();
    assert_eq!(anchors, ["t1", "t3"]);
    let files: HashSet<String> = [PASS, HELD, LATE, "x.example", "Claude/Transcripts/Chats/http://x.example"].iter().map(|f| f.to_string()).collect();
    let links: Vec<String> = enigma_mcp::attachments::links_in(&t, NOTE, &files).into_iter().map(|(_, file)| file).collect();
    assert_eq!(links, [PASS, HELD, LATE]);
    // each of these takes the first picture's words out at the next pass, and leaves its link
    let gone = |why: &str| {
        assert_eq!(rig.pass(), written(1, 3, 1), "{why}");
        assert_eq!(rig.note(SEA).as_deref(), Some(NOTE_WITHOUT_PASS), "{why}");
        assert_eq!(rig.pass(), written(0, 3, 1), "{why}");
    };
    let back = |why: &str| {
        assert_eq!(rig.pass(), written(1, 3, 2), "{why}");
        assert_eq!(rig.note(SEA).as_deref(), Some(NOTE), "{why}");
    };
    std::fs::write(rig.gate("held.tsv"), gate::held_text(&BTreeMap::from([(hash(PASS), Reason::Code)]))).unwrap();
    gone("the held list names it");
    std::fs::remove_file(rig.gate("held.tsv")).unwrap();
    back("the held list no longer names it");
    std::fs::write(rig.gate("looks.tsv"), format!("looks 1\n{}\tno\n", hash(PASS))).unwrap();
    gone("the owner kept it back");
    std::fs::remove_file(rig.gate("looks.tsv")).unwrap();
    back("no answer");
    write_file(rig.vault.path(), PASS, "GIF89a other bytes under the same path");
    gone("other bytes than those that were read");
    write_file(rig.vault.path(), PASS, &format!("GIF89a the bytes of {PASS}"));
    back("the bytes that were read");
    // the record holds it under the kept stamp
    let record = std::fs::read_to_string(rig.gate("verdicts.tsv")).unwrap();
    std::fs::write(rig.gate("verdicts.tsv"), record.replace(&format!("{}\tclear", hash(PASS)), &format!("{}\ttoo few words", hash(PASS)))).unwrap();
    gone("the record holds it");
    std::fs::write(rig.gate("verdicts.tsv"), &record).unwrap();
    back("the record gives it clear");
    // no kept words: every picture keeps its link, and none has words
    std::fs::remove_file(rig.state.path().join(picture_words::FILE)).unwrap();
    assert_eq!(rig.pass(), written(1, 3, 0));
    assert!(rig.note(SEA).is_some_and(|note| !note.contains('>') && note.matches("[picture](").count() == 3));
    rig.keep();
    back("the kept words are back");
}

#[test]
fn transcripts_tr_50() {
    let rig = Rig::new();
    rig.pass();
    let taken = Passed { written: 1, taken_out: 1, ..Default::default() };
    // switched off: the pictures leave the note, which stays as its frontmatter alone
    for off in [json!({"picture_notes": "off"}), json!({"captions": "off"}), json!({"ocr": "off"}), json!({"mode": "lite"})] {
        rig.switches(off.clone());
        assert_eq!(rig.pass(), taken, "{off}");
        assert_eq!(rig.note(SEA).as_deref(), Some(HEAD), "{off}");
        assert_eq!(rig.pass(), Passed::default(), "{off}");
        rig.switches(json!({}));
        assert_eq!(rig.pass(), written(1, 3, 2), "{off}");
        assert_eq!(rig.note(SEA).as_deref(), Some(NOTE), "{off}");
    }
    // a stray copy, the note of a chat that is gone, and a note changed by hand
    let a = "[clip](../../../Media/a.wav), 1 s";
    let mixed = text(&[turn(1, "User", vec![picture("../../../Pics/pass.png", &["> PICMARK"], 1)]), turn(2, "Assistant", vec![clip(a, "heard words")])]);
    let clips = text(&[turn(1, "User", vec![]), turn(2, "Assistant", vec![clip(a, "heard words")])]);
    const COPY: &str = "Claude/Transcripts/Chats/Sea (transcript) 2.md";
    const ORPHAN: &str = "Claude/Transcripts/Chats/Gone (transcript).md";
    const ODD: &str = "Claude/Transcripts/Chats/Odd (transcript).md";
    const CRLF: &str = "Claude/Transcripts/Chats/Other (transcript).md";
    let odd = format!("{mixed}a line by hand\n");
    let read = |rel: &str| std::fs::read_to_string(rig.vault.path().join(rel)).unwrap();
    for on in [true, false] {
        rig.switches(if on { json!({}) } else { json!({"picture_notes": "off"}) });
        rig.pass();
        write_file(rig.vault.path(), COPY, NOTE);
        write_file(rig.vault.path(), ORPHAN, &mixed);
        write_file(rig.vault.path(), ODD, &odd);
        // line ends and a mark that another program left: the note is read as the vault's notes are
        write_file(rig.vault.path(), CRLF, &format!("\u{FEFF}{}", mixed.replace('\n', "\r\n")));
        let passed = rig.pass();
        assert_eq!((passed.written, passed.taken_out, passed.odd, passed.unwritten), (3, 3, 1, 0), "words on: {on}");
        assert_eq!((read(COPY), read(ORPHAN), read(CRLF), read(ODD)), (HEAD.to_string(), clips.clone(), clips.clone(), odd.clone()), "words on: {on}");
        assert_eq!(rig.note(SEA).as_deref(), Some(if on { NOTE } else { HEAD }));
        let again = rig.pass();
        assert_eq!((again.written, again.taken_out, again.odd), (0, 0, 1), "words on: {on}");
    }
    std::fs::remove_file(rig.vault.path().join(ODD)).unwrap();
    // the chat's own note. With no kept hearing of this model a note that names a clip is never written anew: its
    // pictures are taken out and what was heard is left; one that is not in the shape is left whole and counted
    rig.switches(json!({}));
    let own = text(&[turn(1, "User", vec![clip(a, "heard words"), picture("../../../Pics/pass.png", &["> PICMARK"], 1)])]);
    let heard = text(&[turn(1, "User", vec![clip(a, "heard words")])]);
    write_file(rig.vault.path(), &path_of(SEA), &own);
    assert_eq!(rig.pass(), Passed { written: 1, taken_out: 1, waiting: 1, ..Default::default() });
    assert_eq!(rig.note(SEA), Some(heard.clone()));
    assert_eq!(rig.pass(), Passed { waiting: 1, ..Default::default() });
    let own_odd = format!("{own}a line by hand\n");
    write_file(rig.vault.path(), &path_of(SEA), &own_odd);
    assert_eq!(rig.pass(), Passed { odd: 1, ..Default::default() });
    assert_eq!(rig.note(SEA), Some(own_odd));
    // a note of pictures alone that is not in the shape may hold a word of its owner's: left whole and counted too
    let by_hand = format!("{NOTE}a line by hand\n");
    write_file(rig.vault.path(), &path_of(SEA), &by_hand);
    assert_eq!(rig.pass(), Passed { odd: 1, ..Default::default() });
    assert_eq!(rig.note(SEA), Some(by_hand));
    // a hand-typed note with no clip and no picture named: nothing is written over it, and it waits
    let typed = "---\ntype: transcript\n---\n\n### 1. User - 2026-12-01 09:14:05\n\nwhat I heard, typed by hand\n";
    write_file(rig.vault.path(), &path_of(SEA), typed);
    assert_eq!(rig.pass(), Passed { waiting: 1, ..Default::default() });
    assert_eq!(rig.note(SEA).as_deref(), Some(typed));
    // bytes that are no text: the note cannot be read, and it is not written over
    std::fs::write(rig.vault.path().join(path_of(SEA)), [b"### 1. User - 2026-12-01 09:14:05\n\nheard \xff\xfe words\n".as_slice()].concat()).unwrap();
    assert_eq!(rig.pass(), Passed { unwritten: 1, ..Default::default() });
    assert!(std::fs::read(rig.vault.path().join(path_of(SEA))).unwrap().contains(&0xff));
    write_file(rig.vault.path(), &path_of(SEA), NOTE);
    assert_eq!(rig.pass(), written(0, 3, 2));
    // a note that cannot be read is no missing note: it is counted and never written over
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = rig.vault.path().join(path_of(SEA));
        let closed = |mode: u32| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        // a process that may read every file (a runner as root) cannot make this case
        closed(0o000);
        if std::fs::read(&file).is_err() {
            for off in [json!({}), json!({"picture_notes": "off"})] {
                rig.switches(off);
                let passed = rig.pass();
                assert_eq!((passed.written, passed.unwritten), (0, 1));
            }
            closed(0o644);
            assert_eq!(rig.note(SEA).as_deref(), Some(NOTE));
        }
        closed(0o644);
        rig.switches(json!({}));
    }
    // the words never switched on: no kept words, and a note of clips whose bytes are no text. Nothing hangs on that
    // note, so the pass says nothing of it and reads nothing else
    let never = Rig::new();
    never.switches(json!({"picture_notes": "off"}));
    std::fs::remove_file(never.state.path().join(picture_words::FILE)).unwrap();
    std::fs::create_dir_all(never.vault.path().join("Claude/Transcripts/Chats")).unwrap();
    std::fs::write(never.vault.path().join(path_of(SEA)), b"---\ntype: transcript\n---\n\n### 1. User ([clip](a.wav), 1 s) - 2026-12-01 09:14:05\n\nheard \xff words\n").unwrap();
    std::fs::write(never.vault.path().join("Claude/Transcripts/Chats/Sea (transcript) 2.md"), b"a stray copy \xff").unwrap();
    assert_eq!(never.pass(), Passed::default());
    assert!(!never.state.path().join(transcripts::LOCK).exists(), "the lock is not even taken");
    // switched on with no word kept yet: the chat has pictures, so its note that cannot be read is counted; the
    // stray copy, on which nothing hangs, is not
    never.switches(json!({}));
    assert_eq!(never.pass(), Passed { unwritten: 1, ..Default::default() });
    // switched off again, with a stray copy that names a picture: the pass runs for that copy, and still says nothing
    // of the notes that cannot be read
    never.switches(json!({"picture_notes": "off"}));
    write_file(never.vault.path(), "Claude/Transcripts/Chats/Sea (transcript) 3.md", NOTE);
    #[cfg(unix)]
    let hidden = {
        use std::os::unix::fs::PermissionsExt;
        let hidden = never.vault.path().join("Claude/Transcripts/Hidden");
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o000)).unwrap();
        hidden
    };
    assert_eq!(never.pass(), Passed { written: 1, taken_out: 1, ..Default::default() });
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // what a write of the kept words that did not finish left: words may stand in a note, so both are counted
    std::fs::write(never.state.path().join("picture_words.tmp"), "left by a write").unwrap();
    assert_eq!(never.pass(), Passed { unwritten: 2, ..Default::default() });
    // a note that cannot be written is counted, and the pass goes on
    rig.switches(json!({}));
    write_file(rig.vault.path(), "Chats/Ahead.md", "# Ahead\n\n### 1. User - 2026-12-05 09:00:00\n\nlook [a](../Pics/ahead.png)\n\n### 2. Assistant - 2026-12-05 09:00:04\n\nSeen.\n");
    write_file(rig.vault.path(), "Pics/ahead.png", "GIF89a the bytes of another picture");
    std::fs::create_dir_all(rig.vault.path().join(path_of("Chats/Ahead.md"))).unwrap();
    std::fs::remove_file(rig.vault.path().join(path_of(SEA))).unwrap();
    let passed = rig.pass();
    assert_eq!((passed.written, passed.unwritten), (1, 1));
    assert_eq!(rig.note(SEA).as_deref(), Some(NOTE));
    // a folder that takes no new file: the note can be read as missing and cannot be written. It is counted, and the
    // notes after it are written
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        write_file(rig.vault.path(), "Ahead/Day.md", "# Day\n\n### 1. User - 2026-12-06 09:00:00\n\nlook [d](../Pics/day.png)\n\n### 2. Assistant - 2026-12-06 09:00:04\n\nSeen.\n");
        write_file(rig.vault.path(), "Pics/day.png", "GIF89a the bytes of a third picture");
        let folder = rig.vault.path().join("Claude/Transcripts/Ahead");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        // a process that may write everywhere (a runner as root) cannot make this case
        if std::fs::write(folder.join("probe"), "x").is_err() {
            std::fs::remove_file(rig.vault.path().join(path_of(SEA))).unwrap();
            let passed = rig.pass();
            assert_eq!((passed.written, passed.unwritten), (1, 2), "the folder in a note's place, and the folder that takes no file");
            assert_eq!(rig.note(SEA).as_deref(), Some(NOTE));
        }
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_file(folder.join("probe"));
        std::fs::remove_file(rig.vault.path().join("Ahead/Day.md")).unwrap();
        // a folder of the notes that cannot be listed may hide a note that names a picture: it counts as one
        let hidden = rig.vault.path().join("Claude/Transcripts/Hidden");
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&hidden).is_err() {
            let before = rig.pass().unwritten;
            rig.switches(json!({"picture_notes": "off"}));
            rig.pass();
            assert_eq!((before, rig.pass().unwritten), (2, 2), "the folder in a note's place, and the folder that cannot be listed");
            rig.switches(json!({}));
        }
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o755)).unwrap();
        // and it does so by itself, with the words off and no note that names a picture
        let bare = Rig::new();
        bare.switches(json!({"picture_notes": "off"}));
        let hidden = bare.vault.path().join("Claude/Transcripts/Hidden");
        std::fs::create_dir_all(&hidden).unwrap();
        assert_eq!(bare.pass(), Passed::default());
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&hidden).is_err() {
            assert_eq!(bare.pass(), Passed { unwritten: 1, ..Default::default() });
        }
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let passed = rig.pass();
    // no line of a pass holds a word
    assert!(passed.lines(true).iter().all(|line| line.starts_with("picture notes: ") && !line.contains("PICMARK")));
    assert_eq!(written(1, 3, 2).lines(true), ["picture notes: 3 picture(s) linked, 2 with words, 0 cut short", "picture notes: 1 note(s) written"]);
    assert_eq!(written(1, 3, 2).lines(false), ["picture notes: 3 picture(s) linked, 2 with words, 0 cut short"]);
    let all = Passed { written: 0, spelled: 0, pictures: Pictures::default(), taken_out: 2, waiting: 3, odd: 4, unwritten: 5 };
    assert_eq!(
        all.lines(true),
        [
            "picture notes: the pictures were taken out of 2 note(s)",
            "picture notes: 3 note(s) get their pictures when their clips are heard again",
            "picture notes: 4 note(s) left as they are: not in the shape this program writes",
            "picture notes: 5 note(s) could not be written",
        ]
    );
    assert!(Passed::default().lines(true).is_empty());
}

#[test]
fn transcripts_tr_52() {
    let rig = Rig::new();
    let v = Vault::open(rig.vault.path()).unwrap();
    // what the transcribe step holds while it runs
    let held = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(rig.state.path().join(transcripts::LOCK)).unwrap();
    held.try_lock().unwrap();
    let started = std::time::Instant::now();
    assert_eq!(transcripts::picture_pass(&v, rig.state.path(), MODEL, SystemTime::now() + Duration::from_millis(600)).unwrap(), None);
    assert!(started.elapsed() >= Duration::from_millis(500), "it waits for the lock until its stop");
    assert_eq!(rig.note(SEA), None);
    held.unlock().unwrap();
    assert_eq!(rig.pass(), written(1, 3, 2));
}

#[test]
fn transcripts_tr_53() {
    const TAKEN: &str = "picture notes: the pictures were taken out of 1 note(s)";
    const REMOVED: &str = "picture words: the kept words were removed (they are switched off)";
    const ODD: &str = "picture notes: 1 note(s) left as they are: not in the shape this program writes";
    let quiet = json!({"profile_refresh": "off", "reread": "off", "keys_stage": "off", "self_test": "off", "facts": "off", "second_rating": "off", "repo_briefs": "off", "code_memory": "off"});
    let stages = |rig: &Rig, more: serde_json::Value| {
        let mut all = quiet.clone();
        for (name, value) in more.as_object().unwrap() {
            all[name] = value.clone();
        }
        rig.switches(all);
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
        for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
            cmd.env_remove(name);
        }
        let o = cmd.args(["stages", rig.vault.path().to_str().unwrap(), "--state-dir", rig.state.path().to_str().unwrap(), "--attended"]).env("ENIGMA_TESSERACT", rig.state.path().join("no reader here")).stdin(std::process::Stdio::null()).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(!out.contains("PICMARK"), "{out}");
        out
    };
    let kept = |rig: &Rig| rig.state.path().join(picture_words::FILE).exists();
    // the words on: the note and the kept file are left
    let rig = Rig::new();
    rig.pass();
    let out = stages(&rig, json!({}));
    assert!(out.contains("picture notes: 3 picture(s) linked, 2 with words, 0 cut short") && !out.contains(TAKEN) && !out.contains(REMOVED), "{out}");
    assert_eq!((rig.note(SEA).as_deref(), kept(&rig)), (Some(NOTE), true));
    // switched off: first the pictures leave the note, then the kept words are removed
    let out = stages(&rig, json!({"picture_notes": "off"}));
    assert!(out.find(TAKEN).zip(out.find(REMOVED)).is_some_and(|(taken, removed)| taken < removed), "{out}");
    assert_eq!((rig.note(SEA).as_deref(), kept(&rig)), (Some(HEAD), false));
    let out = stages(&rig, json!({"picture_notes": "off"}));
    assert!(!out.contains("picture notes: ") && !out.contains(REMOVED), "{out}");
    // a note that names a clip and a picture and is not in the shape: it is said, and the kept words stay
    let rig = Rig::new();
    rig.pass();
    let odd = format!("{}a line by hand\n", text(&[turn(1, "User", vec![clip("[clip](../../../Media/a.wav), 1 s", "heard words"), picture("../../../Pics/pass.png", &["> a word"], 1)])]));
    write_file(rig.vault.path(), &path_of(SEA), &odd);
    let out = stages(&rig, json!({"picture_notes": "off"}));
    assert!(out.contains(ODD) && !out.contains(REMOVED), "{out}");
    assert_eq!((rig.note(SEA), kept(&rig)), (Some(odd), true));
    // a note that cannot be read: it is counted as not written, and the kept words stay
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let rig = Rig::new();
        rig.pass();
        let file = rig.vault.path().join(path_of(SEA));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        // a process that may read every file (a runner as root) cannot make this case
        if std::fs::read(&file).is_err() {
            let out = stages(&rig, json!({"picture_notes": "off"}));
            assert!(out.contains("picture notes: 1 note(s) could not be written") && !out.contains(REMOVED), "{out}");
            assert!(kept(&rig));
        }
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    // the words never switched on, and a note whose bytes are no text: the stages say nothing of pictures
    let never = Rig::new();
    std::fs::remove_file(never.state.path().join(picture_words::FILE)).unwrap();
    std::fs::create_dir_all(never.vault.path().join("Claude/Transcripts/Chats")).unwrap();
    std::fs::write(never.vault.path().join(path_of(SEA)), b"### 1. User ([clip](a.wav), 1 s) - 2026-12-01 09:14:05\n\nheard \xff words\n").unwrap();
    for off in [json!({"picture_notes": "off"}), json!({"picture_notes": "off", "mode": "lite"})] {
        let out = stages(&never, off);
        assert!(!out.contains("picture notes: ") && !out.contains("picture words: "), "{out}");
    }
    // under lite the same lines stand before lite's own
    let rig = Rig::new();
    rig.pass();
    let out = stages(&rig, json!({"mode": "lite"}));
    let places = [out.find(TAKEN), out.find(REMOVED), out.find("lite: nothing to do")];
    assert!(places.iter().all(Option::is_some) && places[0] < places[1] && places[1] < places[2], "{out}");
    assert_eq!((rig.note(SEA).as_deref(), kept(&rig)), (Some(HEAD), false));
    // the note is never a picture's parent
    let chats = [(SEA.to_string(), CHAT.to_string()), (path_of(SEA), NOTE.to_string())];
    let files: HashSet<String> = [PASS, HELD, LATE].iter().map(|f| f.to_string()).collect();
    let parents = enigma_mcp::media_map::parents(&chats, &files);
    assert_eq!(parents.len(), 3);
    assert!(parents.values().all(|(chat, _)| chat == SEA), "{parents:?}");
}

#[test]
fn transcripts_tr_59() {
    // 36 §8.5: a chat renamed in letter case alone keeps its note, on a disk that takes both spellings for one file
    let rig = Rig::new();
    if !rig.vault.path().join("CHATS").exists() {
        return; // two folders here: the note of the old name is one of a chat that is gone
    }
    rig.pass();
    std::fs::rename(rig.vault.path().join("Chats"), rig.vault.path().join("CHATS")).unwrap();
    assert_eq!(rig.pass(), written(0, 3, 2), "the pictures went in and out again");
    assert_eq!(rig.note(SEA).as_deref(), Some(NOTE));
}
