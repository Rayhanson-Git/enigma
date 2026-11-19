//! acceptance/picture_text.yaml
#![cfg(unix)]
mod common;
use common::fake_server::{Rig, alive};
use common::lane_rig::{AWAY, Fix, NEAR, Q, chat};
use common::{stub_program, write_file};
use enigma_mcp::documents::Failure;
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::night_embed::{self, Cover, Health, Options, Pictures, Report, conclude};
use enigma_mcp::picture_text::{self, CAP, Reader};
use enigma_mcp::search::Hints;
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use enigma_mcp::switches::Switches;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tempfile::TempDir;

const LIMIT: Duration = Duration::from_secs(20);

/// READER of the acceptance file: logs its arguments, one `[…]` each, then runs `does`.
fn reader_program(dir: &Path, does: &str) -> PathBuf {
    let script = format!("#!/bin/sh\nfor a; do printf '[%s]' \"$a\"; done >> \"{log}\"\necho >> \"{log}\"\n{does}\n", log = dir.join("reader.log").display());
    stub_program(dir, "reader", &script, "")
}

fn runs(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("reader.log")).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
}

fn reader(program: &Path) -> Reader {
    Reader { program: program.to_path_buf(), langs: "eng".into() }
}

fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A folder of its own, by its real path.
fn folder() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    (d, dir)
}

#[test]
fn picture_text_pt_01() {
    assert_eq!(picture_text::words("The | tide ~ table: 7 — pm"), ["The", "tide", "table:", "7", "pm"]);
    assert!(picture_text::words("| ~ — . ::").is_empty());
    let text = |n: usize| (0..n).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" \n");
    assert_eq!(picture_text::question(&text(7), "00ab"), None);
    assert_eq!(picture_text::question(&text(8), "00ab").as_deref(), Some("w0 w1 w2 w3 w4 w5"));
    assert_eq!(picture_text::question(&text(8), "02ab").as_deref(), Some("w2 w3 w4 w5 w6 w7"));
    assert_eq!(picture_text::question(&text(8), "03ab").as_deref(), Some("w0 w1 w2 w3 w4 w5"));
    assert_eq!(picture_text::question(&text(20), "ff00").as_deref(), Some("w0 w1 w2 w3 w4 w5"));
    assert_eq!(picture_text::question(&text(20), ""), None, "no hash, no question");
}

#[test]
fn picture_text_pt_02() {
    let (_d, root) = folder();
    let dir = root.join("with space");
    std::fs::create_dir(&dir).unwrap();
    // `cat` ends at once only when the input is closed; an open input would run into the limit
    let program = reader_program(&dir, "[ -z \"$(cat)\" ] && printf 'Gate 4\\r\\nBoarding at nine tonight\\f'");
    let shot = file(&dir, "shot.png", b"png");
    let got = picture_text::read(&shot, &Reader { program, langs: "eng+deu".into() }, LIMIT).unwrap();
    assert_eq!(got, "Gate 4\nBoarding at nine tonight");
    assert_eq!(runs(&dir), [format!("[{}][stdout][-l][eng+deu]", shot.display())]);
}

fn pid_in(file: &Path) -> u32 {
    std::fs::read_to_string(file).unwrap().trim().parse().unwrap()
}

#[test]
fn picture_text_pt_03() {
    let (_d, dir) = folder();
    let shot = file(&dir, "shot.png", b"png");
    let missing = picture_text::read(&shot, &reader(Path::new("/no/such/reader")), LIMIT).unwrap_err();
    assert!(matches!(&missing, Failure::NoProgram(program, _) if program == "/no/such/reader"), "{missing:?}");
    let failing = reader_program(&dir, "echo some words were read here\nexit 1");
    assert!(matches!(picture_text::read(&shot, &reader(&failing), LIMIT), Err(Failure::Failed(_))));
    let slow = reader_program(&dir, &format!("echo $$ > \"{0}/pid\"\nsleep 30 &\necho $! > \"{0}/child\"\nwait", dir.display()));
    let clock = Instant::now();
    assert!(matches!(picture_text::read(&shot, &reader(&slow), Duration::from_secs(1)), Err(Failure::Failed(_))));
    assert!(clock.elapsed() < Duration::from_secs(5), "{:?}", clock.elapsed());
    for name in ["pid", "child"] {
        assert!(!alive(pid_in(&dir.join(name))), "{name} is still running");
    }
}

#[test]
fn picture_text_pt_04() {
    let (_d, dir) = folder();
    let endless = reader_program(&dir, "exec yes ab | tr '\\n' ' '");
    let clock = Instant::now();
    let got = picture_text::read(&file(&dir, "shot.png", b"png"), &reader(&endless), LIMIT).unwrap();
    assert!(got.chars().count() == CAP && got.starts_with("ab ab ab"), "{} characters", got.chars().count());
    assert!(clock.elapsed() < LIMIT, "stopped at the cap, not at the limit");
}

#[test]
fn picture_text_pt_05() {
    let (_d, dir) = folder();
    let shot = file(&dir, "shot.png", b"png");
    let said = |does: &str| picture_text::read(&shot, &reader(&reader_program(&dir, does)), LIMIT).unwrap();
    assert_eq!(said("echo one two three"), "", "fewer than four words: no text");
    assert_eq!(said("echo one two three four"), "one two three four");
    assert_eq!(said("echo '| ~ — . one two three'"), "", "marks are not words");
    assert_eq!(said("exit 0"), "", "a photograph");
}

// ------------------------------------------------------------------ a picture the test draws

const FONT: [(char, [u8; 7]); 12] = [
    ('T', [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
    ('H', [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('E', [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111]),
    ('I', [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111]),
    ('D', [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
    ('A', [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('B', [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110]),
    ('L', [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111]),
    ('S', [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110]),
    ('N', [0b10001, 0b11001, 0b10101, 0b10101, 0b10011, 0b10001, 0b10001]),
    ('U', [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
    (' ', [0; 7]),
];
const DOT: usize = 4;

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for b in bytes {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

fn adler32(bytes: &[u8]) -> u32 {
    let (a, b) = bytes.iter().fold((1u32, 0u32), |(a, b), x| ((a + u32::from(*x)) % 65521, (b + a + u32::from(*x)) % 65521));
    (b << 16) | a
}

/// A grey PNG of these lines in the dot font, black on white; its data is stored, not compressed.
fn png(lines: &[&str]) -> Vec<u8> {
    let (width, height) = ((lines.iter().map(|l| l.len()).max().unwrap_or(0) * 6 + 8) * DOT, (lines.len() * 10 + 8) * DOT);
    let mut rows = vec![vec![255u8; width]; height];
    for (li, line) in lines.iter().enumerate() {
        for (ci, ch) in line.chars().enumerate() {
            let glyph = FONT.iter().find(|(c, _)| *c == ch).unwrap_or_else(|| panic!("no glyph for {ch:?}")).1;
            for (y, bits) in glyph.iter().enumerate() {
                for x in (0..5).filter(|x| bits >> (4 - x) & 1 == 1) {
                    let (top, left) = ((4 + li * 10 + y) * DOT, (4 + ci * 6 + x) * DOT);
                    rows[top..top + DOT].iter_mut().for_each(|row| row[left..left + DOT].fill(0));
                }
            }
        }
    }
    let raw: Vec<u8> = rows.iter().flat_map(|row| std::iter::once(0).chain(row.iter().copied())).collect();
    let mut data = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, block) in blocks.iter().enumerate() {
        let len = block.len() as u16;
        data.push(u8::from(i + 1 == blocks.len()));
        data.extend(len.to_le_bytes().into_iter().chain((!len).to_le_bytes()));
        data.extend(*block);
    }
    data.extend(adler32(&raw).to_be_bytes());
    let chunk = |name: &[u8; 4], body: &[u8]| {
        let named: Vec<u8> = name.iter().chain(body).copied().collect();
        (body.len() as u32).to_be_bytes().into_iter().chain(named.clone()).chain(crc32(&named).to_be_bytes()).collect::<Vec<u8>>()
    };
    let header: Vec<u8> = (width as u32).to_be_bytes().into_iter().chain((height as u32).to_be_bytes()).chain([8, 0, 0, 0, 0]).collect();
    [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &header), chunk(b"IDAT", &data), chunk(b"IEND", &[])].concat()
}

/// A program of that name on PATH or in the usual places, if this machine has it.
fn installed(name: &str) -> Option<PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':').chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"]).map(|dir| Path::new(dir).join(name)).find(|p| p.is_file())
}

#[test]
fn picture_text_pt_06() {
    let Some(program) = installed("tesseract") else { return eprintln!("PT-06: tesseract is not on this machine; skipped") };
    let (_d, dir) = folder();
    let shot = file(&dir, "sign.png", &png(&["THE TIDE TABLE IS", "IN THE BLUE TIN"]));
    let got = picture_text::read(&shot, &reader(&program), Duration::from_secs(60)).unwrap();
    assert!(picture_text::words(&got).len() >= 4 && got.contains("TIDE") && got.contains("BLUE"), "{got:?}");
}

// ------------------------------------------------------------------ the switch

fn switch(state: &Path, args: &[&str]) -> (i32, Value) {
    let out = std::process::Command::new(common::bin()).arg("switch").args(args).env("ENIGMA_STATE_DIR", state).env_remove("ENIGMA_VAULT_PATH").output().unwrap();
    (out.status.code().unwrap(), serde_json::from_slice(&out.stdout).unwrap_or(Value::Null))
}

#[test]
fn picture_text_pt_07() {
    let d = tempfile::tempdir().unwrap();
    assert!(!Switches::load(d.path()).on("picture_text"));
    let printed = switch(d.path(), &[]).1;
    assert_eq!((&printed["picture_text"], &printed["picture_text_min"], &printed["picture_text_model"]), (&json!("off"), &Value::Null, &Value::Null));
    let (code, out) = switch(d.path(), &["picture_text", "on"]);
    assert_eq!((code, &out["picture_text"], &out["ocr"]), (0, &json!("on"), &json!("off")), "the gate's flag is another key");
    assert_eq!(switch(d.path(), &["picture_text", "maybe"]).0, 2);
    assert_eq!(switch(d.path(), &["picture_text_min", "0.62"]).1["picture_text_min"], "0.62");
    assert_eq!(switch(d.path(), &["picture_text_model", "m:abc"]).1["picture_text_model"], "m:abc");
    assert_eq!(switch(d.path(), &["picture_text_min", "unset"]).1["picture_text_min"], Value::Null);
    let sw = Switches::load(d.path());
    assert!(sw.on("picture_text") && sw.path("picture_text_model").is_some() && sw.path("picture_text_min").is_none());
}

// ------------------------------------------------------------------ the store

fn row(anchor: &str, kind: &str, hash: &str) -> Row {
    Row { anchor: anchor.into(), kind: kind.into(), date: None, hash: hash.into() }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

const SHOT: &str = "Pics/shot.png";
const LONE: &str = "Pics/lone.png";
const PHOTO: &str = "Pics/photo.jpg";

#[test]
fn picture_text_pt_08() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    s.replace("Notes/n.md", "nh", &[row("s1", "note", "n1")]).unwrap();
    s.replace_document("Docs/a.pdf", "dh", &[row("d1", "document", "dd1")], &strings(&["Document text."]), false).unwrap();
    s.replace(SHOT, "h1", &[row("m1", "image", "mm1")]).unwrap();
    s.put_vector("mm1", "m", &[1.0, 0.0]).unwrap();
    let units = [row("x1", picture_text::KIND, "xx1"), row("x2", picture_text::KIND, "xx2")];
    s.put_picture_text(SHOT, "h1", &units, &strings(&["T1", "T2"])).unwrap();
    let own = |s: &Store| (s.rows(SHOT).unwrap(), s.missing(SHOT).unwrap(), s.note_hash(SHOT).unwrap());
    assert_eq!(own(&s), (vec![row("m1", "image", "mm1")], vec![], Some("h1".into())), "a file's rows are its media rows");
    assert!(s.files().unwrap().contains(&(SHOT.to_string(), 1, 0)));
    assert_eq!(s.document_texts(SHOT).unwrap(), pairs(&[("x1", "T1"), ("x2", "T2")]));
    assert_eq!((s.picture_read(SHOT).unwrap().as_deref(), s.pictures_read().unwrap()), (Some("h1"), vec![(SHOT.to_string(), 2, 2)]));
    assert_eq!(s.picture_missing(SHOT).unwrap().len(), 2);
    s.put_vector("xx1", "m", &[1.0, 0.0]).unwrap();
    assert_eq!(s.pictures_read().unwrap(), [(SHOT.to_string(), 2, 1)]);
    // writing the picture's own vector row removes no text
    s.replace(SHOT, "h1", &[row("m1", "image", "mm2")]).unwrap();
    assert_eq!((s.rows(SHOT).unwrap(), s.document_texts(SHOT).unwrap().len(), s.pictures_read().unwrap()[0].1), (vec![row("m1", "image", "mm2")], 2, 2));
    // a twin is a file with the same bytes in its own rows: a picture known by its text alone is none
    s.put_picture_text(LONE, "h9", &[row("x1", picture_text::KIND, "xx9")], &strings(&["T9"])).unwrap();
    assert_eq!((s.twin("Pics/other.png", "h9").unwrap(), s.twin("Pics/other.png", "h1").unwrap().as_deref()), (None, Some(SHOT)));
    assert_eq!((s.rows(LONE).unwrap().len(), s.note_hash(LONE).unwrap()), (0, None));
    s.remove_documents().unwrap();
    assert!(s.document_texts("Docs/a.pdf").unwrap().is_empty() && s.rows("Docs/a.pdf").unwrap().is_empty());
    assert_eq!(s.document_texts(SHOT).unwrap().len(), 2, "a picture's text is not a document's");
    // no text: remembered, nothing else
    s.put_picture_text(LONE, "h9", &[], &[]).unwrap();
    assert_eq!((s.document_texts(LONE).unwrap().len(), s.picture_read(LONE).unwrap().as_deref()), (0, Some("h9")));
    assert!(s.pictures_read().unwrap().contains(&(LONE.to_string(), 0, 0)));
    s.forget_picture_text(SHOT).unwrap();
    assert_eq!((s.rows(SHOT).unwrap().len(), s.document_texts(SHOT).unwrap().len(), s.picture_read(SHOT).unwrap()), (1, 0, None));
    // everything of every picture, and nothing else
    s.replace_document("Docs/a.pdf", "dh", &[row("d1", "document", "dd1")], &strings(&["Document text."]), false).unwrap();
    s.put_picture_text(SHOT, "h1", &units, &strings(&["T1", "T2"])).unwrap();
    s.remove_picture_text().unwrap();
    assert!(s.pictures_read().unwrap().is_empty() && s.document_texts(SHOT).unwrap().is_empty() && s.picture_missing(SHOT).unwrap().is_empty());
    assert_eq!((s.rows(SHOT).unwrap().len(), s.rows("Notes/n.md").unwrap().len(), s.document_texts("Docs/a.pdf").unwrap().len()), (1, 1, 1));
    // a picture that left the vault: with rows, and with none at all
    s.put_picture_text(SHOT, "h1", &units, &strings(&["T1", "T2"])).unwrap();
    s.put_picture_text(LONE, "h9", &[], &[]).unwrap();
    let present: HashSet<String> = strings(&["Notes/n.md", "Docs/a.pdf"]).into_iter().collect();
    assert_eq!(s.remove_missing(&present).unwrap(), 2);
    assert!(s.pictures_read().unwrap().is_empty() && s.rows(SHOT).unwrap().is_empty() && s.document_texts(SHOT).unwrap().is_empty());
    assert_eq!(s.document_texts("Docs/a.pdf").unwrap().len(), 1);
}

// ------------------------------------------------------------------ the night

const SHOT_SAID: &str = "Gate 4 boarding at nine tonight";
const LONE_SAID: &str = "The tide table is in the blue tin";

/// PV of the acceptance file.
fn picture_vault() -> TempDir {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), "Chats/c.md", &chat(&["Here is my screenshot [shot](../Pics/shot.png)", "It is a boarding pass.", "And a stack?", "Last in, first out."]));
    write_file(d.path(), "Notes/2026-03-04 Plan.md", "# Plan\n\nShip it.\n");
    for (rel, bytes) in [(SHOT, "png shot"), (LONE, "png lone"), (PHOTO, "jpg photo")] {
        write_file(d.path(), rel, bytes);
    }
    d
}

/// READER that reads words in shot and in lone and none in any other picture.
fn by_name(dir: &Path) -> PathBuf {
    reader_program(dir, &format!("case \"$1\" in *shot*) echo '{SHOT_SAID}';; *lone*) echo '{LONE_SAID}';; esac"))
}

fn night_with(rig: &Rig, vault: &TempDir, pictures: Option<Reader>, text_only: bool, deadline: SystemTime) -> Report {
    std::fs::create_dir_all(&rig.state).unwrap();
    let media = enigma_mcp::media::Tools { ffmpeg: "/no/such/ffmpeg".into(), ffprobe: "/no/such/ffprobe".into(), scratch: rig.state.clone() };
    let o = Options { deadline, text_only, critical: &|| false, tools: media, documents: None, pictures };
    let rep = night_embed::run(&Vault::open(vault.path()).unwrap(), &rig.state, &rig.settings, &o).unwrap();
    assert!(rep.health.is_none(), "{:?}", rep.health);
    rep
}

fn night(rig: &Rig, vault: &TempDir, pictures: Option<Reader>) -> Report {
    night_with(rig, vault, pictures, false, SystemTime::now() + Duration::from_secs(60))
}

fn store(rig: &Rig) -> Store {
    Store::open(&rig.state).unwrap()
}

fn pictures(rep: &Report) -> Pictures {
    rep.pictures.clone().expect("picture text is on")
}

/// (done, total, windows, read, without text, failed)
fn counts(rep: &Report) -> (usize, usize, usize, usize, usize, usize) {
    let p = pictures(rep);
    (p.cover.done, p.cover.total, p.cover.windows, p.read, p.without, p.failed)
}

/// The anchors of a picture's text units.
fn unit_anchors(rig: &Rig, path: &str) -> Vec<String> {
    column(rig, &format!("SELECT anchor FROM passages WHERE path = '{path}' AND kind = 'picture_text' ORDER BY seq"))
}

/// One text column of the store, read beside the store's own code.
fn column(rig: &Rig, sql: &str) -> Vec<String> {
    let db = rusqlite::Connection::open(rig.state.join("passages.db")).unwrap();
    let rows = db.prepare(sql).unwrap().query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>();
    rows.unwrap()
}

/// A rig, PV, READER by name, and the first run with picture text on.
fn first_run() -> (Rig, TempDir, PathBuf, Report) {
    let (rig, vault) = (Rig::new(), picture_vault());
    let program = by_name(rig.dir.path());
    let rep = night(&rig, &vault, Some(reader(&program)));
    (rig, vault, program, rep)
}

#[test]
fn picture_text_pt_09() {
    let (rig, vault, _, rep) = first_run();
    let s = store(&rig);
    assert_eq!((unit_anchors(&rig, SHOT), unit_anchors(&rig, LONE), unit_anchors(&rig, PHOTO)), (strings(&["x1"]), strings(&["x1"]), vec![]));
    for path in [SHOT, LONE, PHOTO] {
        let rows = s.rows(path).unwrap();
        assert_eq!((rows.len(), rows[0].anchor.as_str(), rows[0].kind.as_str()), (1, "m1", "image"), "{path}");
        assert!(s.picture_read(path).unwrap().is_some(), "{path} is remembered as read");
    }
    assert_eq!(s.document_texts(SHOT).unwrap(), pairs(&[("x1", SHOT_SAID)]));
    let p = pictures(&rep);
    assert_eq!((p.cover, p.read, p.without, p.failed, p.unreadable, p.waiting, p.orphans, &p.missing), (Cover { done: 3, total: 3, windows: 2 }, 3, 1, 0, 0, 0, 1, &None));
    assert_eq!((rep.left, rep.failed, rep.unreadable), (0, 0, 0));
    let lines = rep.lines();
    let at = lines.iter().position(|l| l.starts_with("embed: coverage video")).unwrap();
    assert!(lines[at + 1].starts_with("embed: coverage picture text 3 of 3 pictures (100.0%), 2 windows; 3 read in "), "{}", lines[at + 1]);
    assert!(lines[at + 1].ends_with(" s, 1 without text, 0 failed, 0 unreadable, 1 with no conversation"), "{}", lines[at + 1]);
    assert!(lines.contains(&"embed: coverage image 3 of 3 files (100.0%)".to_string()), "{lines:?}");
    let inputs = rig.inputs();
    let place = |part: &str| inputs.iter().position(|i| i.contains(part)).unwrap_or_else(|| panic!("{part} not in {inputs:?}"));
    let (note, unit) = (place("title: 2026-03-04 Plan | text: "), place(&format!("title: text in a picture | text: {SHOT_SAID}")));
    // the self-check's own picture comes first of all; the vault's three come after the pictures' text
    assert!(note < unit && inputs[unit..].iter().filter(|i| i.contains("image_url")).count() == 3, "the notes' text, the pictures' text, then the pictures: {inputs:?}");
    // the reading needs the text load only
    let rig = Rig::new();
    let alone = night_with(&rig, &vault, Some(reader(&by_name(rig.dir.path()))), true, SystemTime::now() + Duration::from_secs(60));
    assert_eq!((counts(&alone), alone.left), ((3, 3, 2, 3, 1, 0), 0));
    assert!(!rig.starts()[0].contains(&"--mmproj".to_string()) && store(&rig).rows(SHOT).unwrap().is_empty(), "no media part, no m1 row");
}

#[test]
fn picture_text_pt_10() {
    let (rig, vault, program, _) = first_run();
    let rep = night(&rig, &vault, Some(reader(&program)));
    assert_eq!((rep.embedded, rep.left, runs(rig.dir.path()).len()), (0, 0, 3), "an unchanged picture is not read twice, with text or without");
    assert_eq!(counts(&rep), (3, 3, 2, 0, 1, 0));
}

#[test]
fn picture_text_pt_11() {
    let (rig, vault, _, _) = first_run();
    write_file(vault.path(), SHOT, "png shot two");
    std::fs::remove_file(vault.path().join(PHOTO)).unwrap();
    let program = reader_program(rig.dir.path(), "echo 'Platform 9 departs at noon'");
    let rep = night(&rig, &vault, Some(reader(&program)));
    let s = store(&rig);
    assert_eq!(runs(rig.dir.path()).len(), 4, "only the changed picture is read");
    assert_eq!(s.document_texts(SHOT).unwrap(), pairs(&[("x1", "Platform 9 departs at noon")]));
    assert_eq!((s.picture_read(PHOTO).unwrap(), counts(&rep)), (None, (2, 2, 2, 1, 0, 0)));
    write_file(vault.path(), SHOT, "png shot three");
    let failing = reader_program(rig.dir.path(), "exit 1");
    let rep = night(&rig, &vault, Some(reader(&failing)));
    let s = store(&rig);
    assert!(unit_anchors(&rig, SHOT).is_empty() && s.document_texts(SHOT).unwrap().is_empty() && s.picture_read(SHOT).unwrap().is_none(), "never a text the picture no longer says");
    assert_eq!((counts(&rep), rep.left), ((1, 2, 1, 0, 0, 1), 0));
}

#[test]
fn picture_text_pt_12() {
    let (rig, vault) = (Rig::new(), picture_vault());
    for run in 0..3 {
        let rep = night(&rig, &vault, Some(reader(Path::new("/no/such/reader"))));
        assert_eq!((counts(&rep), rep.left), ((0, 3, 0, 0, 0, 3), 0), "run {run}");
        let named: Vec<String> = rep.lines().into_iter().filter(|l| l.starts_with("embed: picture text: cannot run /no/such/reader: ")).collect();
        assert_eq!(named.len(), 1, "{:?}", rep.lines());
        assert_eq!(conclude(&rig.state, &rep).0, 0, "run {run}: a missing reader never looks stalled");
    }
}

/// The enigma-night program on this rig, with READER as its reader.
fn night_program(rig: &Rig, vault: &TempDir, program: &Path) -> String {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
        cmd.env_remove(name);
    }
    cmd.envs(rig.env()).env("ENIGMA_TESSERACT", program).env("ENIGMA_TESSERACT_LANGS", "eng+deu").arg("embed").arg(vault.path()).arg("--attended").arg("--state-dir").arg(&rig.state);
    String::from_utf8_lossy(&cmd.stdin(std::process::Stdio::null()).output().unwrap().stdout).into_owned()
}

#[test]
fn picture_text_pt_13() {
    let (rig, vault) = (Rig::new(), picture_vault());
    let program = by_name(rig.dir.path());
    let off = night(&rig, &vault, None);
    assert!(column(&rig, "SELECT path FROM passages WHERE kind = 'picture_text'").is_empty() && off.pictures.is_none());
    let starts: Vec<String> = off.lines().iter().map(|l| l.split(' ').take(3).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(starts, ["embed: coverage text", "embed: coverage image", "embed: coverage audio", "embed: coverage video", "embed: not embedded:", "embed: run: 7"]);
    assert!(runs(rig.dir.path()).is_empty());
    night(&rig, &vault, Some(reader(&program)));
    // switched off: no picture's text is kept, whatever ends the run
    let late = night_with(&rig, &vault, None, false, SystemTime::now() - Duration::from_secs(1));
    assert_eq!(late.stopped.as_deref(), Some("the deadline has passed"));
    let s = store(&rig);
    assert!(column(&rig, "SELECT path FROM passages WHERE kind = 'picture_text'").is_empty() && s.pictures_read().unwrap().is_empty());
    assert!(s.document_texts(SHOT).unwrap().is_empty() && column(&rig, "SELECT path FROM document_text").is_empty());
    assert_eq!((s.rows(SHOT).unwrap().len(), s.rows("Chats/c.md").unwrap().is_empty()), (1, false), "the picture's own row and the notes' rows stay");
    let back = night(&rig, &vault, Some(reader(&program)));
    assert_eq!((counts(&back), back.embedded, runs(rig.dir.path()).len()), ((3, 3, 2, 3, 1, 0), 0, 6), "on again: read once more, nothing embedded");
    // the program reads its switch and its two variables
    let (rig, vault) = (Rig::new(), picture_vault());
    let program = by_name(rig.dir.path());
    std::fs::create_dir_all(&rig.state).unwrap();
    let off = night_program(&rig, &vault, &program);
    assert!(off.contains("embed: coverage image 3 of 3 files") && !off.contains("picture text") && runs(rig.dir.path()).is_empty(), "{off}");
    std::fs::write(rig.state.join("switches.json"), r#"{"picture_text": "on"}"#).unwrap();
    let on = night_program(&rig, &vault, &program);
    assert!(on.contains("embed: coverage picture text 3 of 3 pictures (100.0%), 2 windows; 3 read in "), "{on}");
    let shot = vault.path().canonicalize().unwrap().join(SHOT);
    assert!(runs(rig.dir.path()).contains(&format!("[{}][stdout][-l][eng+deu]", shot.display())), "{:?}", runs(rig.dir.path()));
}

#[test]
fn picture_text_pt_14() {
    // a run that read a picture made progress, whatever it embedded
    let d = tempfile::tempdir().unwrap();
    let rep = |read: usize| Report { left: 2, pictures: Some(Pictures { read, waiting: 2, ..Default::default() }), ..Default::default() };
    for run in 0..3 {
        assert_eq!(conclude(d.path(), &rep(1)), (0, None), "run {run}");
    }
    let codes: Vec<i32> = (0..3).map(|_| conclude(d.path(), &rep(0)).0).collect();
    assert_eq!(codes, [0, 0, Health::Stalled.code()], "with no picture read the same runs are stalled");
    // a reader that outlasts the deadline: the first picture is stopped there, the second waits for the next night
    let (rig, vault) = (Rig::new(), tempfile::tempdir().unwrap());
    write_file(vault.path(), "Note.md", "# Note\n\nShip it.\n");
    let slow = reader_program(rig.dir.path(), "sleep 30");
    let later = |seconds: u64| SystemTime::now() + Duration::from_secs(seconds);
    assert_eq!(night_with(&rig, &vault, Some(reader(&slow)), true, later(60)).left, 0);
    for name in ["Pics/a.png", "Pics/b.png"] {
        write_file(vault.path(), name, name);
    }
    enigma_mcp::helper::start(&rig.state, &rig.settings, enigma_mcp::helper::Load::Text, later(30)).unwrap();
    let cut_short = night_with(&rig, &vault, Some(reader(&slow)), true, later(6));
    assert_eq!(rig.starts().len(), 2, "the run used the server that was up");
    let p = pictures(&cut_short);
    // on a slow machine the deadline may pass before the first is started; a started one is stopped by the deadline
    assert_eq!((p.failed + p.waiting, p.cover.done, p.read, cut_short.stopped.as_deref()), (2, 0, 0, Some("the deadline has passed")));
    assert!(p.waiting >= 1 && cut_short.left == p.waiting, "{p:?}, {} left", cut_short.left);
    let fast = reader_program(rig.dir.path(), &format!("echo '{SHOT_SAID}'"));
    let next = night_with(&rig, &vault, Some(reader(&fast)), true, later(60));
    assert_eq!((counts(&next), next.left), ((2, 2, 2, 2, 0, 0), 0));
}

#[test]
fn picture_text_pt_15() {
    let (rig, vault) = (Rig::new(), tempfile::tempdir().unwrap());
    write_file(vault.path(), "Note.md", "# Note\n\nShip it.\n");
    write_file(vault.path(), "Pics/long.png", "png long");
    let para = |c: &str| format!("{c} ").repeat(495);
    let program = reader_program(rig.dir.path(), &format!("printf '%s\\n\\nzebra %s\\n\\n%s\\n' '{}' '{}' '{}'", para("a"), para("b"), para("c")));
    rig.behave(json!({"fail_on": "zebra"}));
    let first = night_with(&rig, &vault, Some(reader(&program)), true, SystemTime::now() + Duration::from_secs(60));
    assert_eq!((unit_anchors(&rig, "Pics/long.png").len(), store(&rig).document_texts("Pics/long.png").unwrap().len()), (3, 3));
    assert_eq!((counts(&first), first.left), ((0, 1, 3, 1, 0, 0), 1));
    rig.behave(json!({}));
    faults::arm("dataless", Fault::Os(0), 1); // not downloaded by now: the stored text needs no file
    let second = night_with(&rig, &vault, Some(reader(&program)), true, SystemTime::now() + Duration::from_secs(60));
    faults::reset();
    assert_eq!((second.embedded, counts(&second), second.left, runs(rig.dir.path()).len()), (1, (1, 1, 3, 0, 0, 0), 0, 1), "from the stored text: no second reading");
    assert_eq!(pictures(&second).unreadable, 1);
    assert!(rig.inputs().last().unwrap().starts_with("\"title: text in a picture | text: zebra b"));
}

#[test]
fn picture_text_pt_16() {
    let (rig, vault, program, _) = first_run();
    store(&rig).set_meta("picture_text_stamp", "other").unwrap();
    let rep = night(&rig, &vault, Some(reader(&program)));
    assert_eq!((rep.embedded, counts(&rep), runs(rig.dir.path()).len()), (0, (3, 3, 2, 3, 1, 0), 6));
    let model = enigma_mcp::helper::model_id(&rig.settings);
    assert_eq!(store(&rig).meta("picture_text_stamp").unwrap().unwrap(), format!("{model}|1800|{}|{CAP}|eng", picture_text::RULES));
    let other = night(&rig, &vault, Some(Reader { program: program.clone(), langs: "deu".into() }));
    assert_eq!((other.embedded, pictures(&other).read, runs(rig.dir.path()).len()), (0, 3, 9), "other languages: read again");
    assert!(runs(rig.dir.path()).last().unwrap().ends_with("[stdout][-l][deu]"));
    // a moved picture: its own vector row is taken over, its text is read once more, nothing is embedded
    std::fs::rename(vault.path().join(SHOT), vault.path().join("Pics/shot-moved.png")).unwrap();
    let moved = night(&rig, &vault, Some(Reader { program, langs: "deu".into() }));
    assert_eq!((moved.embedded, pictures(&moved).read, counts(&moved).0), (0, 1, 3));
    assert_eq!((store(&rig).rows("Pics/shot-moved.png").unwrap().len(), unit_anchors(&rig, "Pics/shot-moved.png"), store(&rig).picture_read(SHOT).unwrap()), (1, strings(&["x1"]), None));
}

// ------------------------------------------------------------------ search

const PASS: &str = "Pics/pass.png";
const TRIP: &str = "Chats/trip.md";

/// A picture's text units, what was read and their vectors as the night would have written them for the file as it is now.
fn store_picture(f: &Fix, rel: &str, units: &[(&str, &[f32])]) {
    let (model, bytes) = (f.model(), std::fs::read(f.vault.path().join(rel)).unwrap());
    let rows: Vec<Row> = units.iter().enumerate().map(|(i, (text, _))| row(&format!("x{}", i + 1), picture_text::KIND, &window_hash(&model, &format!("{rel}#{text}")))).collect();
    let mut s = Store::open(&f.rig.state).unwrap();
    s.put_picture_text(rel, &sha256_hex(&bytes), &rows, &units.iter().map(|(text, _)| text.to_string()).collect::<Vec<_>>()).unwrap();
    for (row, (_, vector)) in rows.iter().zip(units) {
        s.put_vector(&row.hash, &model, vector).unwrap();
    }
}

fn switches(f: &Fix, v: Value) {
    std::fs::write(f.rig.state.join("switches.json"), v.to_string()).unwrap();
}

/// search_brain's search.
fn brain(f: &Fix, query: &str, hints: &Hints) -> Vec<Value> {
    f.search_with(query, hints).unwrap()
}

fn plain(f: &Fix, query: &str) -> Vec<Value> {
    brain(f, query, &Hints::default())
}

/// The vault of PT-17: notes, a chat whose first exchange links a picture, and the store the night wrote for them.
fn album() -> Fix {
    let mut f = Fix::new(&[
        ("Notes/boat.md", "# Boat\n\nThe windlass is on the foredeck.\n"),
        ("Notes/plan.md", "# Plan\n\nShip it on Friday.\n"),
        (TRIP, &chat(&["Here is my boarding pass [pass](../Pics/pass.png)", "Have a good flight.", "What about the windlass", "It winds the chain."])),
        (PASS, "png pass"),
    ]);
    f.serve();
    for (rel, anchor) in [("Notes/boat.md", "s1"), ("Notes/plan.md", "s1"), (TRIP, "t3")] {
        f.store_or(rel, &f.model(), &[(anchor, &NEAR)], &AWAY);
    }
    f.media_row(PASS, "image", &AWAY);
    store_picture(&f, PASS, &[("Gate 4 boarding at nine tonight", &Q)]);
    f
}

#[test]
fn picture_text_pt_17() {
    let f = album();
    let media = Hints { scope: Some("media".into()), ..Default::default() };
    let asked = |f: &Fix| {
        let mut all = vec![];
        for sw in [json!({"search_lane": "on"}), json!({"search_lane": "on", "router": "on"}), json!({"search_lane": "shadow"})] {
            switches(f, sw);
            all.push(plain(f, "boarding at nine"));
            all.push(plain(f, "windlass"));
        }
        switches(f, json!({"search_lane": "on"}));
        all.push(brain(f, "boarding at nine", &media));
        all
    };
    let with_units = asked(&f);
    assert!(with_units[..6].iter().flatten().all(|hit| hit.get("media").is_none()) && !with_units[0].is_empty(), "{with_units:?}");
    assert_eq!(with_units[6][0]["media"], "image", "scope=media finds the picture by its own vector, as before");
    Store::open(&f.rig.state).unwrap().remove_picture_text().unwrap();
    assert_eq!(asked(&f), with_units, "a picture's text changes no answer while the switch is off");
    // the self-test: twelve pictures' units nearer the probe than the chat itself
    let mut f = Fix::new(&[("Chats/sea.md", &chat(&["How does a windlass work in a storm", "It winds the chain."]))]);
    f.serve();
    f.store("Chats/sea.md", &f.model(), &[("t1", &NEAR)]);
    for i in 0..12 {
        let rel = format!("Pics/p{i}.png");
        write_file(f.vault.path(), &rel, &format!("picture {i}"));
        store_picture(&f, &rel, &[("a unit of words", &Q)]);
    }
    let v = Vault::open(f.vault.path()).unwrap();
    let line = enigma_mcp::selftest::run(&v, &f.rig.state, f.helper.as_ref().unwrap(), SystemTime::now() + Duration::from_secs(60), "2026-11-19").unwrap();
    assert!(line.starts_with("self-test: 1 probe(s), 0 missed"), "{line}");
}
