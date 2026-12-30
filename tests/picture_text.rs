//! acceptance/picture_text.yaml
#![cfg(unix)]
mod common;
use common::fake_server::{Rig, alive};
use common::lane_rig::{AWAY, Fix, NEAR, Q, chat};
use common::{stub_program, write_file};
use enigma_mcp::documents::{Failure, Text};
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::night_embed::{self, Cover, Health, Options, Pictures, Report, conclude};
use enigma_mcp::picture_text::{self, CAP, Reader};
use enigma_mcp::search::{Hints, Pictured, with_pictures};
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use enigma_mcp::switches::Switches;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tempfile::TempDir;

const LIMIT: Duration = Duration::from_secs(20);
/// The fewest bytes the reader is started for (33 §1): a signature and 12 bytes in all.
const PICTURE: &[u8] = b"GIF89a\x01\0\x01\0\0\0";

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
    let shot = file(&dir, "shot.png", PICTURE);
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
    let shot = file(&dir, "shot.png", PICTURE);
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
    let got = picture_text::read(&file(&dir, "shot.png", PICTURE), &reader(&endless), LIMIT).unwrap();
    assert!(got.chars().count() == CAP && got.starts_with("ab ab ab"), "{} characters", got.chars().count());
    assert!(clock.elapsed() < LIMIT, "stopped at the cap, not at the limit");
}

#[test]
fn picture_text_pt_05() {
    let (_d, dir) = folder();
    let shot = file(&dir, "shot.png", PICTURE);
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
    // a picture's bytes begin with a signature, or the reader is never started for it (33 §1)
    for (rel, bytes) in [(SHOT, "GIF89a the shot"), (LONE, "GIF89a the lone"), (PHOTO, "GIF89a photo")] {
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
    write_file(vault.path(), SHOT, "GIF89a shot two");
    std::fs::remove_file(vault.path().join(PHOTO)).unwrap();
    let program = reader_program(rig.dir.path(), "echo 'Platform 9 departs at noon'");
    let rep = night(&rig, &vault, Some(reader(&program)));
    let s = store(&rig);
    assert_eq!(runs(rig.dir.path()).len(), 4, "only the changed picture is read");
    assert_eq!(s.document_texts(SHOT).unwrap(), pairs(&[("x1", "Platform 9 departs at noon")]));
    assert_eq!((s.picture_read(PHOTO).unwrap(), counts(&rep)), (None, (2, 2, 2, 1, 0, 0)));
    write_file(vault.path(), SHOT, "GIF89a shot three");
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
    let o = cmd.stdin(std::process::Stdio::null()).output().unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned();
    // the report is printed also by a run that ends in a health failure (20 §3)
    assert!(o.status.success(), "{}: {said}{}", o.status, String::from_utf8_lossy(&o.stderr));
    said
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
        write_file(vault.path(), name, &format!("GIF89a {name}"));
    }
    enigma_mcp::helper::start(&rig.state, &rig.settings, enigma_mcp::helper::Load::Text, later(30)).unwrap();
    let cut_short = night_with(&rig, &vault, Some(reader(&slow)), true, later(6));
    assert_eq!(rig.starts().len(), 2, "the run used the server that was up");
    let p = pictures(&cut_short);
    // on a slow machine the deadline may pass before the first is started; a started one is stopped by the deadline
    assert_eq!((p.failed + p.waiting, p.cover.done, p.read, cut_short.stopped.as_deref()), (2, 0, 0, Some("the deadline has passed")), "{p:?}");
    assert!(p.waiting >= 1 && cut_short.left == p.waiting, "{p:?}, {} left", cut_short.left);
    let fast = reader_program(rig.dir.path(), &format!("echo '{SHOT_SAID}'"));
    let next = night_with(&rig, &vault, Some(reader(&fast)), true, later(60));
    assert_eq!((counts(&next), next.left), ((2, 2, 2, 2, 0, 0), 0));
    // pictures without text ask the model nothing: memory pressure is still looked at, every 25 pictures
    for i in 0..30 {
        write_file(vault.path(), &format!("Photos/p{i:02}.jpg"), &format!("GIF89a photo {i}"));
    }
    let silent = reader_program(rig.dir.path(), "exit 0");
    let asked = std::cell::Cell::new(0);
    let critical = || {
        asked.set(asked.get() + 1);
        asked.get() > 1 // not when the run begins: at the first look during the reading
    };
    let media = enigma_mcp::media::Tools { ffmpeg: "/no/such/ffmpeg".into(), ffprobe: "/no/such/ffprobe".into(), scratch: rig.state.clone() };
    let o = Options { deadline: later(60), text_only: true, critical: &critical, tools: media, documents: None, pictures: Some(reader(&silent)) };
    let pressed = night_embed::run(&Vault::open(vault.path()).unwrap(), &rig.state, &rig.settings, &o).unwrap();
    assert_eq!((pressed.stopped.as_deref(), pictures(&pressed).read, pressed.left), (Some("memory pressure is critical"), 25, 5));
    let rest = night_with(&rig, &vault, Some(reader(&silent)), true, later(60));
    assert_eq!((pictures(&rest).read, rest.left, counts(&rest).0), (5, 0, 32));
}

#[test]
fn picture_text_pt_15() {
    let (rig, vault) = (Rig::new(), tempfile::tempdir().unwrap());
    write_file(vault.path(), "Note.md", "# Note\n\nShip it.\n");
    write_file(vault.path(), "Pics/long.png", "GIF89a the long");
    let para = |c: &str| format!("{c} ").repeat(495);
    let program = reader_program(rig.dir.path(), &format!("printf '%s\\n\\nzebra %s\\n\\n%s\\n' '{}' '{}' '{}'", para("a"), para("b"), para("c")));
    rig.behave(json!({"fail_on": "zebra"}));
    let first = night_with(&rig, &vault, Some(reader(&program)), true, SystemTime::now() + Duration::from_secs(60));
    assert_eq!((unit_anchors(&rig, "Pics/long.png").len(), store(&rig).document_texts("Pics/long.png").unwrap().len()), (3, 3));
    assert_eq!((counts(&first), first.left), ((0, 1, 3, 1, 0, 0), 1));
    rig.behave(json!({}));
    faults::arm("dataless", Fault::Os(0), 2); // the note, scanned first, and the picture are not downloaded by now: the stored text needs no file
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
    std::fs::write(f.rig.state.join("switches.json"), common::lite_with(v).to_string()).unwrap();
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

const CARD: &str = "Pics/card.png";
const NEW: &str = "Chats/new.md";
/// A word that only a picture's text holds.
const PICMARK: &str = "ZEPHYRMARK";
/// Nearer the query than a note's NEAR, farther than Q.
const NEARER: [f32; 4] = [0.95, 0.05, 0.0, 0.0];

/// PT-18: the album with the chat's own rows away from the query, and a chat the night has not embedded.
fn gallery() -> Fix {
    let f = album();
    f.store_or(TRIP, &f.model(), &[], &AWAY);
    write_file(f.vault.path(), NEW, &chat(&["Look at this card [card](../Pics/card.png)", "Nice card."]));
    write_file(f.vault.path(), CARD, "png card");
    store_picture(&f, PASS, &[(&format!("{PICMARK} gate 4 boarding at nine tonight"), &Q)]);
    store_picture(&f, CARD, &[(&format!("{PICMARK} happy birthday from all of us"), &NEARER)]);
    f
}

/// The switches that open picture text in a plain search, with this lowest score.
fn opened(f: &Fix, min: &str) -> Value {
    json!({"search_lane": "on", "picture_text": "on", "picture_text_min": min, "picture_text_model": f.model()})
}

fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().map(|h| h["path"].as_str().unwrap()).collect()
}

fn has_media(hit: &Value) -> bool {
    hit.get("media").is_some()
}

/// A hit without its `media`.
fn bare(hit: &Value) -> Value {
    let mut hit = hit.clone();
    hit.as_object_mut().unwrap().remove("media");
    hit
}

/// No hit names a picture, has a file, or holds a word that only a picture's text holds.
fn nothing_of_a_picture(hits: &[Value]) {
    assert!(hits.iter().all(|h| h.get("file").is_none() && !h["path"].as_str().unwrap().starts_with("Pics/")), "{hits:?}");
    assert!(!serde_json::to_string(hits).unwrap().contains(PICMARK), "{hits:?}");
}

#[test]
fn picture_text_pt_18() {
    let f = gallery();
    switches(&f, json!({"search_lane": "on"}));
    let off = plain(&f, "windlass");
    assert!(paths(&off).iter().position(|p| *p == TRIP).unwrap() > 0 && !paths(&off).contains(&NEW) && !off.iter().any(has_media), "{off:?}");
    switches(&f, opened(&f, "0.5"));
    let on = plain(&f, "windlass");
    assert_eq!((bare(&on[0]), &on[0]["media"]), (off.iter().find(|h| h["path"] == TRIP).unwrap().clone(), &json!("image")), "{on:?}");
    assert_eq!(on[1], json!({"path": NEW, "excerpt": "User: Look at this card [card]\n\nAssistant: Nice card.", "anchors": ["t1"], "media": "image"}));
    assert_eq!(on[2..], off.iter().filter(|h| h["path"] != TRIP).cloned().collect::<Vec<_>>()[..], "the other hits are not moved");
    nothing_of_a_picture(&on);
    // both pictures released by their bytes (27 §7.3), and the switches that make the list count
    let hashes: String = [PASS, CARD].iter().map(|rel| format!("{}\n", enigma_mcp::store::sha256_hex(&std::fs::read(f.vault.path().join(rel)).unwrap()))).collect();
    std::fs::create_dir_all(f.rig.state.join("gate")).unwrap();
    std::fs::write(f.rig.state.join("gate/released.tsv"), format!("{}\n{hashes}", enigma_mcp::gate::rules())).unwrap();
    let mut released = opened(&f, "0.5");
    released["captions"] = json!("on");
    released["ocr"] = json!("on");
    switches(&f, released);
    let v = Vault::open(f.vault.path()).unwrap();
    let set = enigma_mcp::gate::released(&f.rig.state, &enigma_mcp::switches::Switches::load(&f.rig.state));
    assert!(enigma_mcp::gate::leaves(&set, &v, PASS) && enigma_mcp::gate::leaves(&set, &v, CARD), "the gate has released both");
    assert_eq!(plain(&f, "windlass"), on, "a released picture's path is not returned by a plain search either");
    let mut routed = opened(&f, "0.5");
    routed["router"] = json!("on");
    switches(&f, json!({"search_lane": "on", "router": "on"}));
    let why = plain(&f, "windlass").into_iter().find(|h| h["path"] == TRIP).unwrap()["why"].clone();
    switches(&f, routed);
    let on = plain(&f, "windlass");
    assert_eq!((&on[0]["why"], &on[1]["why"], &on[1]["media"]), (&why, &json!(["passages"]), &json!("image")), "{on:?}");
    // the test's picture is a few bytes of text, so reading it gives those; a unit of its text is never what is read
    let before = enigma_mcp::reader::read(&v, PASS, Some("x1"), None).map_err(|e| e.msg);
    let now = enigma_mcp::reader::read_in(&v, Some(&f.rig.state), PASS, Some("x1"), None).map_err(|e| e.msg);
    assert!(now == before && !format!("{now:?}").contains(PICMARK), "a picture's text is not read by anchor: {now:?}");
}

#[test]
fn picture_text_pt_36() {
    let f = gallery();
    write_file(f.vault.path(), "Chats/other.md", &chat(&["Tides today", "High at noon."]));
    f.store_or("Chats/other.md", &f.model(), &[], &AWAY);
    let key = window_hash(&f.model(), "key: when is the tide high");
    let mut s = Store::open(&f.rig.state).unwrap();
    s.put_keys("Chats/other.md", "t1", &[("question".into(), "when is the tide high".into(), key.clone())]).unwrap();
    s.put_vector(&key, &f.model(), &[2.0, 0.0, 0.0, 0.0]).unwrap();
    drop(s);
    let first_two = |keys: &str| {
        let mut sw = opened(&f, "0.5");
        sw["search_keys"] = json!(keys);
        switches(&f, sw);
        plain(&f, "windlass")[..2].to_vec()
    };
    let (on, off) = (first_two("on"), first_two("off"));
    assert_eq!((paths(&on), on.iter().all(has_media)), (vec![TRIP, NEW], true), "a key above the pictures moves neither: {on:?}");
    assert_eq!(on, off);
}

#[test]
fn picture_text_pt_19() {
    let f = gallery();
    let chats = Hints { scope: Some("chats".into()), ..Default::default() };
    let later = Hints { after: Some("2026-01-01".into()), ..Default::default() };
    let asked = |f: &Fix, sw: Value| {
        switches(f, sw);
        (plain(f, "windlass"), plain(f, "boarding at nine"), brain(f, "windlass", &chats), brain(f, "windlass", &later), f.search("windlass", None))
    };
    let off = asked(&f, json!({"search_lane": "on"}));
    assert!(asked(&f, opened(&f, "0.5")).0.iter().any(has_media), "the fixture does find the picture when it is opened");
    let full = opened(&f, "0.5");
    let without = |key: &str| {
        let mut sw = full.clone();
        sw.as_object_mut().unwrap().remove(key);
        sw
    };
    let with = |key: &str, value: &str| {
        let mut sw = full.clone();
        sw[key] = json!(value);
        sw
    };
    for (case, sw) in [
        ("no lowest score", without("picture_text_min")),
        ("a lowest score that is not a number", with("picture_text_min", "high")),
        ("no model", without("picture_text_model")),
        ("another model", with("picture_text_model", "other:0123456789abcdef")),
        ("a lowest score above every score", with("picture_text_min", "1.01")),
        ("the switch off, its settings left", with("picture_text", "off")),
    ] {
        assert_eq!(asked(&f, sw), off, "{case}");
    }
    // only the plain search of search_brain: a scope, a date and hybrid() are what they were
    let on = asked(&f, full.clone());
    assert_eq!((&on.2, &on.3, &on.4), (&off.2, &off.3, &off.4));
    let shadow = asked(&f, json!({"search_lane": "shadow"}));
    assert_eq!(asked(&f, with("search_lane", "shadow")), shadow, "shadow");
    // no model server: the lane is not used, with picture text or without
    let mut f = Fix::new(&[("Notes/boat.md", "# Boat\n\nThe windlass is on the foredeck.\n"), (TRIP, &chat(&["My pass [pass](../Pics/pass.png)", "Fine."])), (PASS, "png pass")]);
    f.store("Notes/boat.md", &f.model(), &[("s1", &NEAR)]);
    store_picture(&f, PASS, &[("gate 4 boarding at nine", &Q)]);
    let off = asked(&f, json!({"search_lane": "on"}));
    assert_eq!(asked(&f, opened(&f, "0.5")), off);
    assert!(off.0[0]["notice"].as_str().unwrap().contains("meaning search over passages was not used"), "{:?}", off.0);
    f.serve();
    assert!(asked(&f, opened(&f, "0.5")).0.iter().any(has_media), "with the server it is found");
}

/// acceptance/rerank.yaml
#[test]
fn rerank_rr_14() {
    let f = gallery();
    // two that disagree half and half stay as they were: a third one is needed to see a move
    write_file(f.vault.path(), "Notes/third.md", "# Third\n\nA windlass once more.\n");
    f.store("Notes/third.md", &f.model(), &[("s1", &[0.5, 0.5, 0.0, 0.0])]);
    switches(&f, opened(&f, "0.5"));
    let today: Vec<String> = paths(&plain(&f, "windlass")).into_iter().map(String::from).collect();
    let place = |hits: &[Value]| hits.iter().enumerate().filter(|(_, h)| has_media(h)).map(|(i, h)| (i, h["path"].clone())).collect::<Vec<_>>();
    let pictures = place(&plain(&f, "windlass"));
    assert!(!pictures.is_empty() && today.len() - pictures.len() >= 3, "{today:?}");
    switches(&f, f.rig.rerank_on(opened(&f, "0.5")));
    f.rig.serve_reranker();
    let last = today.iter().take(8).rfind(|p| !pictures.iter().any(|(_, x)| x == *p)).unwrap();
    f.rig.behave(json!({"fixed": Q, "prefer": format!("{}\n", last.rsplit('/').next().unwrap().trim_end_matches(".md"))}));
    let hits = plain(&f, "windlass");
    assert_ne!(paths(&hits), today, "the others move");
    assert_eq!(place(&hits), pictures, "a conversation found by its picture stays");
    let asked = f.rig.reranked().unwrap().to_string();
    assert!(pictures.iter().all(|(_, p)| !asked.contains(&format!("\"{}\\n", p.as_str().unwrap().rsplit('/').next().unwrap().trim_end_matches(".md")))), "and is not read: {asked}");
    enigma_mcp::helper::stop_leftover(&f.rig.state);
}

/// search_brain's search with a tag or a folder filter.
fn filtered(f: &Fix, query: &str, tags: Option<&[String]>, folder: Option<&str>) -> Vec<Value> {
    let v = Vault::open(f.vault.path()).unwrap();
    enigma_mcp::search::hybrid_with(&v, &f.rig.state, &common::FnEmb(common::keyword_vec), query, tags, folder, 20, &Hints::default()).unwrap()
}

#[test]
fn picture_text_pt_20() {
    let f = gallery();
    write_file(f.vault.path(), "Notes/tagged.md", "---\ntags: [boat]\n---\n# Tagged\n\nThe windlass again.\n");
    switches(&f, opened(&f, "0.5"));
    let found = |f: &Fix| plain(f, "windlass").iter().any(|h| h["path"] == TRIP && has_media(h));
    assert!(found(&f));
    faults::arm("dataless", Fault::Os(0), 10_000);
    let waiting = found(&f);
    faults::reset();
    assert!(!waiting, "not downloaded: not found by its text");
    assert!(found(&f));
    write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/trip#t1]] 2026-11-19\n");
    assert!(!found(&f), "its parent exchange is archived");
    std::fs::remove_file(f.vault.path().join("Claude/Archive.md")).unwrap();
    assert!(found(&f));
    let media = |hits: Vec<Value>| hits.iter().filter(|h| has_media(h)).map(|h| h["path"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(media(filtered(&f, "windlass", Some(&["boat".to_string()]), None)).is_empty(), "the conversation is no candidate of a tag search");
    assert!(media(filtered(&f, "windlass", None, Some("Notes"))).is_empty());
    // there the listed chat keeps the first place it has, and the new one is put before the first other note
    assert_eq!(media(filtered(&f, "windlass", None, Some("Chats"))), [NEW, TRIP]);
    // a picture no chat links
    let before = plain(&f, "windlass");
    write_file(f.vault.path(), "Pics/orphan.png", "png orphan");
    store_picture(&f, "Pics/orphan.png", &[("nobody linked this one at all", &Q)]);
    assert_eq!(plain(&f, "windlass"), before);
    write_file(f.vault.path(), PASS, "png pass, edited since the night");
    assert!(!found(&f), "changed since the night: its stored text may be wrong");
    std::fs::remove_file(f.vault.path().join(PASS)).unwrap();
    assert!(!found(&f), "deleted");
}

#[test]
fn picture_text_pt_21() {
    let f = gallery();
    store_picture(&f, PASS, &[("gate 4 boarding at nine tonight", &[0.9, 0.2, 0.0, 0.0])]); // scores 0.976
    let found = |f: &Fix, min: &str| {
        switches(f, opened(f, min));
        plain(f, "windlass").iter().any(|h| h["path"] == TRIP && has_media(h))
    };
    assert!(found(&f, "0.97") && !found(&f, "0.98"));
    // only a picture that scores above the 50th candidate note counts
    for (notes, counts) in [(49, true), (50, false)] {
        let mut f = Fix::new(&[(TRIP, &chat(&["My pass [pass](../Pics/pass.png)", "Fine."])), (PASS, "png pass")]);
        for i in 0..notes {
            write_file(f.vault.path(), &format!("Notes/n{i:02}.md"), &format!("# Note {i}\n\nA note.\n"));
        }
        f.serve();
        for i in 0..notes {
            f.store_or(&format!("Notes/n{i:02}.md"), &f.model(), &[], &Q);
        }
        store_picture(&f, PASS, &[("gate 4 boarding at nine tonight", &NEARER)]);
        switches(&f, opened(&f, "0.5"));
        let v = Vault::open(f.vault.path()).unwrap();
        let hits = enigma_mcp::search::hybrid_with(&v, &f.rig.state, &common::FnEmb(common::keyword_vec), "anything", None, None, 500, &Hints::default()).unwrap();
        assert_eq!(hits.iter().any(has_media), counts, "{notes} notes above it");
    }
}

#[test]
fn picture_text_pt_22() {
    let state = tempfile::tempdir().unwrap();
    let lanes = |mut v: Value| {
        // documents is on by default (22 §1); these lines are read without it unless named
        v.as_object_mut().unwrap().entry("documents").or_insert(json!("off"));
        std::fs::write(state.path().join("switches.json"), common::lite_with(v).to_string()).unwrap();
        enigma_mcp::guards::status(state.path()).unwrap()["lanes"].clone()
    };
    let full = json!({"search_lane": "on", "router": "on", "picture_text": "on", "picture_text_min": "0.6", "picture_text_model": "m:abc"});
    assert_eq!(lanes(full.clone()), "words, meaning, passages with picture text; router on; scopes chats, media, archive");
    let mut all = full.clone();
    (all["search_keys"], all["documents"]) = (json!("on"), json!("on"));
    assert_eq!(lanes(all), "words, meaning, passages with documents and picture text, keys; router on; scopes chats, media, archive");
    assert_eq!(lanes(json!({"search_lane": "on", "router": "on", "picture_text": "on"})), "words, meaning, passages; router on; scopes chats, media, archive", "no threshold: not opened, not named");
    let mut lane_off = full;
    lane_off["search_lane"] = json!("off");
    assert_eq!(lanes(lane_off), "words, meaning; router on; scopes chats, media, archive");
}

// ------------------------------------------------------------------ a picture moves no other hit (PT-23)

const WORDS: [&str; 10] = ["harbour", "ledger", "copper", "orchard", "signal", "ferry", "granite", "lantern", "tariff", "meadow"];
const WHOLE: i64 = 500;

/// The small model's stand-in: which of WORDS a text holds, and one part every text has, so every note has a place in its lane.
fn word_vec(t: &str) -> Vec<f64> {
    WORDS.iter().map(|w| f64::from(u8::from(t.contains(w)))).chain([0.2 + (t.len() % 7) as f64 / 10.0]).collect()
}

/// A small model that cannot be used (24 §3): the search says so in a notice.
struct NoEmb;

impl enigma_mcp::embed::Embedder for NoEmb {
    fn embed(&self, _: &[&str]) -> enigma_mcp::error::Result<Vec<Vec<f64>>> {
        Err(enigma_mcp::error::Error::vault("no small model"))
    }
}

/// A number in [0, 1) from a seed: the fixture is generated, and the same in every run.
fn noise(seed: u64) -> f32 {
    ((seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) % 10_000) as f32 / 10_000.0
}

/// A document's row, unit text and vector as the night would have written them.
fn store_doc(f: &Fix, rel: &str, text: &str, vector: &[f32]) {
    let (model, bytes) = (f.model(), std::fs::read(f.vault.path().join(rel)).unwrap());
    let rows = [row("d1", "document", &window_hash(&model, &format!("{rel}#{text}")))];
    let mut s = Store::open(&f.rig.state).unwrap();
    s.replace_document(rel, &sha256_hex(&bytes), &rows, &strings(&[text]), false).unwrap();
    s.put_vector(&rows[0].hash, &model, vector).unwrap();
}

/// The vault of PT-23 with its store, FAKE giving each query a vector of its own, and a fact for every third note.
fn shelves() -> Fix {
    let mut f = Fix::new(&[]);
    f.serve();
    f.rig.behave(json!({}));
    let (model, mut facts) = (f.model(), vec![]);
    let word = |n: u64, k: u64| WORDS[((n * (k + 2) + k * k) % 10) as usize];
    let scattered = |n: u64| -> Vec<f32> { (0..4).map(|k| noise(n * 4 + k) * 1.3 - 0.3).collect() };
    // FAKE's vectors have only positive parts, so a vector whose parts are alike lies near every query
    let alike = |n: u64| -> Vec<f32> { (0..4).map(|k| 0.5 + 0.3 * noise(1000 + n * 4 + k)).collect() };
    for n in 0..56u64 {
        let rel = format!("Notes/n{n:02}.md");
        write_file(f.vault.path(), &rel, &format!("# Note {n}\n\nAbout the {} and the {}.\n\n## More\n\nAlso the {}.\n", word(n, 0), word(n, 1), word(n, 2)));
        if n >= 48 {
            continue; // the night never read these
        }
        f.store_or(&rel, &model, &[], &scattered(n));
        if n < 8 {
            write_file(f.vault.path(), &rel, &format!("# Note {n}\n\nRewritten about the {}.\n", word(n, 1)));
        }
        if n % 3 == 0 {
            facts.push(json!({"id": format!("f{n}"), "fact": format!("Note {n} was checked"), "sources": [{"path": rel, "anchor": "s1", "first_seen": "2026-01-01"}]}));
        }
    }
    for n in 0..16u64 {
        let rel = format!("Chats/c{n:02}.md");
        // every chat links a picture in its first exchange; the last two link a second one in their second
        let second = if n >= 14 { format!(" [more](../Pics/q{n:02}.png)") } else { String::new() };
        let text = chat(&[&format!("My picture [pic](../Pics/p{n:02}.png) of the {}", word(n + 60, 0)), &format!("It shows the {}.", word(n + 60, 1)), &format!("And the {}?{second}", word(n + 60, 2)), "Yes."]);
        write_file(f.vault.path(), &rel, &text);
        if n % 4 != 3 {
            f.store_or(&rel, &model, &[], &scattered(n + 60)); // every fourth chat was never embedded
        }
        if n % 5 == 0 {
            facts.push(json!({"id": format!("c{n}"), "fact": format!("Chat {n} was checked"), "sources": [{"path": rel, "anchor": "t1", "first_seen": "2026-01-01"}]}));
        }
    }
    let picture = |f: &Fix, rel: &str, n: u64| {
        write_file(f.vault.path(), rel, &format!("picture {n}"));
        // two in three lie near every query; the third lies anywhere, often below the lowest score that counts
        let vector = if n % 3 == 2 { scattered(n + 200) } else { alike(n) };
        store_picture(f, rel, &[(&format!("{PICMARK} words of picture {n} about the {}", word(n, 3)), &vector)]);
    };
    for n in 0..16u64 {
        picture(&f, &format!("Pics/p{n:02}.png"), n);
    }
    for n in [14u64, 15, 30, 31] {
        picture(&f, &format!("Pics/q{n:02}.png"), n + 40); // q30 and q31 have no parent
    }
    for k in 0..4u64 {
        let rel = format!("Notes/d{k}.txt");
        write_file(f.vault.path(), &rel, &format!("document {k}"));
        store_doc(&f, &rel, &format!("A unit about the {}.", WORDS[k as usize]), &alike(k + 90));
    }
    write_file(&f.rig.state, enigma_mcp::facts::FILE, &Value::Array(facts).to_string());
    f
}

fn asked(f: &Fix, emb: &dyn enigma_mcp::embed::Embedder, query: &str, folder: Option<&str>, limit: i64) -> Vec<Value> {
    let v = Vault::open(f.vault.path()).unwrap();
    enigma_mcp::search::hybrid_with(&v, &f.rig.state, emb, query, None, folder, limit, &Hints::default()).unwrap()
}

fn is_document(hit: &Value) -> bool {
    hit["kind"] == "document"
}

/// The same switches with one more.
fn and(sw: &Value, key: &str, value: &str) -> Value {
    let mut sw = sw.clone();
    sw[key] = json!(value);
    sw
}

/// How many other notes stand before this path: no document, no hit of `found`.
fn others_before(hits: &[Value], path: &str, found: &HashSet<String>) -> usize {
    let at = hits.iter().position(|h| h["path"] == path).unwrap();
    hits[..at].iter().filter(|h| !is_document(h) && !found.contains(h["path"].as_str().unwrap())).count()
}

#[test]
fn picture_text_pt_23() {
    let f = shelves();
    let queries = [
        "harbour", "ledger", "copper", "signal", "ferry", "meadow", "orchard granite", "lantern tariff", "harbour ferry signal", "About the", "Also the copper",
        "Rewritten", "zzz", "quarterly plan", "My picture", "what did we decide", "xylophone", "It shows", "checked", "tide tables",
    ];
    let lane = json!({"search_lane": "on"});
    let (small, none) = (common::FnEmb(word_vec), NoEmb);
    let mut settings: Vec<(Value, &dyn enigma_mcp::embed::Embedder)> = vec![];
    for router in ["off", "shadow", "on", "all"] {
        for cache in ["off", "on"] {
            settings.push((and(&and(&lane, "router", router), "search_cache", cache), &small));
        }
    }
    settings.push((and(&lane, "facts", "on"), &small));
    settings.push((and(&and(&lane, "facts", "on"), "router", "on"), &small));
    settings.push((and(&lane, "documents", "on"), &small));
    settings.push((and(&and(&lane, "documents", "on"), "router", "on"), &small));
    settings.push((lane.clone(), &none));
    settings.push((and(&lane, "router", "on"), &none));
    let limits = [1, 3, 10, 20, -3];
    let (mut turn, mut moved, mut new, mut stayed, mut pushed, mut led, mut beside) = (0, 0, 0, 0, 0, 0, 0);
    for (sw, emb) in &settings {
        let open = and(&and(&and(sw, "picture_text", "on"), "picture_text_min", "0.9"), "picture_text_model", &f.model());
        let routed = sw.get("router").is_some_and(|r| r != "off");
        // (picture text off, picture text on) of one search, and the lane's log line of each
        let both = |query: &str, folder: Option<&str>, limit: i64| {
            let _ = std::fs::remove_file(f.rig.state.join(enigma_mcp::lane::LOG));
            switches(&f, sw.clone());
            let off = asked(&f, *emb, query, folder, limit);
            switches(&f, open.clone());
            (off, asked(&f, *emb, query, folder, limit), f.log())
        };
        for query in queries {
            for folder in [None, Some("Notes"), Some("Chats")] {
                let case = format!("{sw} {query:?} in {folder:?}");
                let (off, on, lines) = both(query, folder, WHOLE);
                assert!(!off.iter().any(has_media), "{case}");
                nothing_of_a_picture(&on);
                let found: HashSet<String> = on.iter().filter(|h| has_media(h)).map(|h| h["path"].as_str().unwrap().to_string()).collect();
                let rest = |hits: &[Value]| hits.iter().filter(|h| !found.contains(h["path"].as_str().unwrap())).cloned().collect::<Vec<_>>();
                assert_eq!(rest(&on), rest(&off), "{case}: with the hits that have media taken out, the result is the one without picture text");
                let line = |line: &Value| json!([line["mode"], line["used"], line["reason"], line["hits"]]);
                assert_eq!((line(&lines[0]), lines[0]["used"] == true), (line(&lines[1]), true), "{case}: the lane is used both ways and its log counts the same notes");
                for hit in on.iter().filter(|h| has_media(h)) {
                    let path = hit["path"].as_str().unwrap();
                    assert!(path.starts_with("Chats/") && hit["media"] == "image", "{case}: {hit}");
                    match off.iter().find(|h| h["path"] == path) {
                        Some(listed) => {
                            assert_eq!(&bare(hit), listed, "{case}: a listed conversation gains media and nothing else");
                            let (before, now) = (others_before(&off, path, &found), others_before(&on, path, &found));
                            assert!(now <= before, "{case}: {path} had {before} other notes before it and has {now}");
                            moved += usize::from(now < before);
                            stayed += usize::from(now == before);
                        }
                        None => {
                            let keys: Vec<&String> = hit.as_object().unwrap().keys().filter(|k| *k != "facts").collect();
                            let wanted = if routed { vec!["path", "excerpt", "anchors", "media", "why"] } else { vec!["path", "excerpt", "anchors", "media"] };
                            assert_eq!(keys, wanted, "{case}: {hit}");
                            assert!(hit["anchors"].as_array().is_some_and(|a| !a.is_empty() && a.len() <= 3) && (!routed || hit["why"] == json!(["passages"])), "{case}: {hit}");
                            new += 1;
                        }
                    }
                }
                assert!(folder != Some("Notes") || found.is_empty(), "{case}: no conversation is a candidate there");
                beside += usize::from(!found.is_empty() && on.iter().any(is_document));
                turn += 1;
                let limit = limits[turn % limits.len()];
                let (cut_off, cut_on, _) = both(query, folder, limit);
                assert_eq!(paths(&cut_on), enigma_mcp::search::slice(paths(&on), limit), "{case} limit {limit}: the cut comes after the conversations are placed");
                // the notice aside (33 §5 step 7), the other hits of one cut are the first of the other's
                let plain = |hits: &[Value]| {
                    let mut hits = rest(hits);
                    hits.iter_mut().for_each(|h| drop(h.as_object_mut().unwrap().remove("notice")));
                    hits
                };
                let (a, b) = (plain(&cut_on), plain(&cut_off));
                let shared = a.len().min(b.len());
                assert_eq!(a[..shared], b[..shared], "{case} limit {limit}");
                if let Some(noticed) = cut_off.iter().find(|h| h.get("notice").is_some())
                    && let Some(same) = cut_on.iter().find(|h| h["path"] == noticed["path"])
                {
                    assert_eq!(same.get("notice"), noticed.get("notice"), "{case} limit {limit}: the notice stays on its note");
                }
                assert!(cut_on.iter().filter(|h| h.get("notice").is_some()).count() <= 1, "{case} limit {limit}");
                pushed += usize::from(limit > 0 && a.len() < b.len());
                led += usize::from(cut_on.len() > 1 && has_media(&cut_on[0]) && cut_on[0].get("notice").is_none() && cut_on.iter().any(|h| h.get("notice").is_some()));
            }
        }
    }
    assert!(moved > 0 && new > 0 && stayed > 0, "{moved} listed conversations moved up, {new} were new to their list, {stayed} kept their place");
    assert!(pushed > 0 && led > 0 && beside > 0, "in {pushed} a placed conversation left a note out, in {led} it stood before the noticed note, {beside} held a document too");
}

#[test]
fn picture_text_pt_24() {
    let list = |items: &[&str]| strings(items);
    let found = |items: &[(&str, usize, f32)]| items.iter().map(|(chat, place, score)| Pictured { chat: chat.to_string(), place: *place, score: *score, anchors: vec!["t1".into()] }).collect::<Vec<_>>();
    let docs: HashSet<String> = strings(&["d1", "d2"]).into_iter().collect();
    let put = |items: &[&str], found: &[Pictured]| {
        let (out, placed) = with_pictures(list(items), &docs, found);
        let mut placed: Vec<String> = placed.into_iter().collect();
        placed.sort();
        (out, placed)
    };
    assert_eq!(put(&["n1", "n2", "C", "n3"], &found(&[("C", 0, 0.9)])), (list(&["C", "n1", "n2", "n3"]), list(&["C"])));
    for place in [2, 5] {
        assert_eq!(put(&["n1", "n2", "C", "n3"], &found(&[("C", place, 0.9)])), (list(&["n1", "n2", "C", "n3"]), vec![]), "its own place is as good: it keeps it");
    }
    assert_eq!(put(&["n1", "n2", "n3"], &found(&[("C", 1, 0.9)])).0, list(&["n1", "C", "n2", "n3"]));
    assert_eq!(put(&["n1", "n2", "n3"], &found(&[("C", 9, 0.9)])).0, list(&["n1", "n2", "n3", "C"]), "fewer other notes than its place: the end");
    assert_eq!(put(&["d1", "n1", "d2", "n2"], &found(&[("C", 1, 0.9)])).0, list(&["d1", "n1", "C", "d2", "n2"]), "directly after the note of its place, before a document there");
    assert_eq!(put(&["d1", "n1", "d2", "n2"], &found(&[("C", 0, 0.9)])).0, list(&["C", "d1", "n1", "d2", "n2"]));
    assert_eq!(put(&["A", "n1", "B"], &found(&[("A", 0, 0.5), ("B", 0, 0.9)])), (list(&["B", "A", "n1"]), list(&["B"])), "a found conversation is no other note");
    assert_eq!(put(&["n1"], &found(&[("X", 1, 0.5), ("Z", 1, 0.9), ("Y", 1, 0.9)])).0, list(&["n1", "Y", "Z", "X"]), "the same place: by score, then by path");
    assert_eq!(put(&["n1", "d1", "C", "d2", "n2"], &found(&[("C", 1, 0.9)])), (list(&["n1", "d1", "C", "d2", "n2"]), vec![]));
    assert_eq!(put(&["n1", "n2"], &[]), (list(&["n1", "n2"]), vec![]));
    // the reason for the rule: twelve notes that two lanes found, and a conversation in no lane with a perfect match
    let mut f = Fix::new(&[("Chats/quiet.md", &chat(&["See [pass](../Pics/pass.png)", "Fine."])), (PASS, "png pass")]);
    for i in 0..12 {
        write_file(f.vault.path(), &format!("Notes/n{i:02}.md"), &format!("# Note {i}\n\nThe windlass, part {i}.\n"));
    }
    f.serve();
    for i in 0..12 {
        f.store_or(&format!("Notes/n{i:02}.md"), &f.model(), &[], &NEAR);
    }
    store_picture(&f, PASS, &[("the windlass winds the anchor chain", &Q)]);
    switches(&f, json!({"search_lane": "on", "router": "on"}));
    let off = plain(&f, "windlass");
    assert!(off.len() == 12 && off.iter().all(|h| h["why"] == json!(["words", "passages"])), "{off:?}");
    let mut open = opened(&f, "0.5");
    open["router"] = json!("on");
    switches(&f, open);
    let on = plain(&f, "windlass");
    assert_eq!((on[0]["path"].as_str(), &on[0]["media"], &on[1..]), (Some("Chats/quiet.md"), &json!("image"), &off[..]), "{on:?}");
}

// ------------------------------------------------------------------ nothing leaves this machine

const NOTEMARK: &str = "NOTEMARK-7731";
const BYTEMARK: &str = "BYTEMARK-5521";
const CLAUDE_REPLY: &str = r#"{"type":"result","is_error":false,"result":"{\"entities\": [], \"relations\": [], \"exchanges\": [], \"focus\": []}","modelUsage":{"m":{}}}"#;

/// A command with no ENIGMA_ variable of this process.
fn clean(program: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
        cmd.env_remove(name);
    }
    cmd.stdin(std::process::Stdio::null());
    cmd
}

/// What a cloud run was given and said.
struct Cloud {
    /// every prompt and argument the stand-in claude was given, the folders' names replaced
    given: String,
    /// what the stages printed
    said: String,
    fix: Fix,
    _stand: TempDir,
}

/// The vault of PT-25, a night run, then the cloud stages and the index with a claude that records what it is given.
fn cloud(picture_text: bool, captions: bool, ocr: bool) -> Cloud {
    cloud_with(picture_text, captions, ocr, false)
}

/// The same; with `picture_notes` the words of cleared pictures go into the notes (36 §8), and the stages run twice,
/// so that the second run's cloud stages find the note the first one wrote.
fn cloud_with(picture_text: bool, captions: bool, ocr: bool, picture_notes: bool) -> Cloud {
    let f = Fix::new(&[
        ("Chats/sea.md", &chat(&[&format!("{NOTEMARK} here is my boarding pass [pass](../Pics/pass.png)"), "Have a good flight."])),
        ("Claude/Sessions/2026-11-18 log.md", &format!("# Log\n\n{NOTEMARK} we fixed the windlass.\n")),
        ("Notes/plan.md", &format!("# Plan\n\n{NOTEMARK} ship it.\n")),
        (PASS, &format!("GIF89a {BYTEMARK} the bytes of the picture")),
    ]);
    let stand = tempfile::tempdir().unwrap();
    let dir = stand.path().canonicalize().unwrap();
    let program = reader_program(&dir, &format!("echo '{PICMARK} gate four boards at nine tonight'"));
    let rep = night(&f.rig, &f.vault, picture_text.then(|| reader(&program)));
    assert_eq!(rep.left, 0);
    let stored = Store::open(&f.rig.state).unwrap().document_texts(PASS).unwrap();
    assert_eq!(stored.iter().any(|(_, text)| text.contains(PICMARK)), picture_text, "the night stores the picture's text only with the switch on");
    // a claude that records every argument and prompt it is given
    let log = dir.join("prompts.log");
    let script = format!("#!/bin/bash\n{{ printf '%s\\n' \"$@\"; cat; echo; }} >> \"{}\"\nprintf '%s' '{CLAUDE_REPLY}'\n", log.display());
    let claude = stub_program(&dir, "claude", &script, "");
    enigma_mcp::profile::publish(&f.rig.state, "# Profile\n\n## Current focus\n- Boats.\n").unwrap();
    let snapshot = dir.join("snapshot");
    std::fs::create_dir(&snapshot).unwrap();
    let mut sw = json!({"seal": "on", "claude_bin": claude, "extractor_lane": "claude", "reread_snapshot": snapshot, "search_lane": "on"});
    for stage in ["reread", "keys_stage", "search_keys", "profile_refresh", "facts", "second_rating", "repo_briefs", "code_memory", "self_test"] {
        sw[stage] = json!("on");
    }
    if picture_text {
        (sw["picture_text"], sw["picture_text_min"], sw["picture_text_model"]) = (json!("on"), json!("0.5"), json!(f.model()));
    }
    if captions {
        sw["captions"] = json!("on");
    }
    if ocr {
        sw["ocr"] = json!("on");
    }
    if picture_notes {
        sw["picture_notes"] = json!("on");
    }
    // the gate's reader (27 §7.2): it says its version, and for a picture what READER says
    let gate_reader = stub_program(&dir, "gate-reader", &format!("#!/bin/sh\ncase \"$1\" in --version) echo 'reader 9.9';; *) echo '{PICMARK} gate four boards at nine tonight';; esac\n"), "");
    // under full, since the night's stages do nothing under lite (20 §4); focus_edits and documents keep lite's values
    (sw["focus_edits"], sw["documents"]) = (json!("off"), json!("off"));
    std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
    let (vault, state) = (f.vault.path().to_str().unwrap(), f.rig.state.to_str().unwrap());
    let run_stages = || clean(env!("CARGO_BIN_EXE_enigma-night")).args(["stages", vault, "--state-dir", state, "--attended", "--minutes", "30"]).envs(f.rig.env()).env("ENIGMA_TESSERACT", &gate_reader).output().unwrap();
    let stages = run_stages();
    // the second run's stages find the note that the first one wrote
    let again = picture_notes.then(run_stages);
    assert!(again.as_ref().is_none_or(|run| run.status.success()));
    let again = again.map(|run| format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr))).unwrap_or_default();
    let said = format!("{}{}{again}", String::from_utf8_lossy(&stages.stdout), String::from_utf8_lossy(&stages.stderr));
    assert!(stages.status.success() && said.contains("self-test: "), "{said}");
    let packs: usize = said.split("re-read: ").nth(1).and_then(|rest| rest.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!(packs >= 1, "the re-read read its packs: {said}");
    let index = clean(common::bin()).args(["index", vault]).env("ENIGMA_VAULT_PATH", vault).env("ENIGMA_STATE_DIR", state).env("ENIGMA_EXTRACTOR", "claude").output().unwrap();
    assert!(index.status.success(), "{}{}", String::from_utf8_lossy(&index.stdout), String::from_utf8_lossy(&index.stderr));
    let indexed: Value = serde_json::from_slice(&index.stdout).unwrap_or_default();
    assert_eq!(indexed["processed"], 3, "the index read the three notes and nothing else: {indexed}");
    let mut given = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(given.contains(NOTEMARK) && given.contains("--- the profile ---") && given.contains("--- exchange t1 ---"), "the stages called the stand-in: {said}\n{given}");
    for (folder, name) in [(dir.as_path(), "STAND"), (f.vault.path(), "VAULT"), (f.rig.dir.path(), "RIG")] {
        for path in [folder.to_path_buf(), folder.canonicalize().unwrap()] {
            given = given.replace(path.to_str().unwrap(), name);
        }
    }
    Cloud { given, said, fix: f, _stand: stand }
}

#[test]
fn picture_text_pt_25() {
    let (off, on) = (cloud(false, false, false), cloud(true, false, false));
    for run in [&off, &on] {
        assert!(!run.given.contains(PICMARK) && !run.given.contains(BYTEMARK), "no picture and no picture's text in any prompt or argument");
        assert!(!run.said.contains(PICMARK) && !run.said.contains("captions"), "{}", run.said);
        assert!(!run.fix.rig.state.join("gate").exists(), "with captions off the gate is not even asked");
    }
    assert_eq!(on.given, off.given, "the stand-in is given exactly what it is given with picture_text off");
    // the reader's presence clears nothing: with captions on, the stage still only writes its lists
    let both = cloud(true, true, false);
    assert!(both.said.contains("captions: 0 pictures released, 1 held (no text reader on this Mac)"), "{}", both.said);
    let gate = both.fix.rig.state.join("gate");
    assert!(std::fs::read_to_string(gate.join("skip.txt")).unwrap().starts_with(&format!("{PASS}\t")));
    assert_eq!(std::fs::read_to_string(gate.join("released.tsv")).unwrap(), format!("{}\n", enigma_mcp::gate::rules()), "no hash is released");
    assert_eq!(both.given, on.given, "and the stand-in is given nothing more");
}

/// acceptance/transcripts.yaml TR-53, its last sentence: the words of a cleared picture stand in its conversation's
/// note, and no cloud stage is given one of them.
#[test]
fn transcripts_tr_53_no_prompt_holds_a_picture_word() {
    let run = cloud_with(true, true, true, true);
    let note = std::fs::read_to_string(run.fix.vault.path().join(enigma_mcp::transcripts::path_of("Chats/sea.md"))).unwrap();
    assert!(note.contains(&format!("> {PICMARK} gate four boards at nine tonight")) && note.contains("[picture]("), "{note}");
    // in each of the two runs the pass comes after the gate: the first run's note has the words that run read
    assert_eq!(run.said.matches("picture notes: 1 picture(s) linked, 1 with words, 0 cut short").count(), 2, "{}", run.said);
    assert!(!run.said.contains(PICMARK), "{}", run.said);
    assert!(run.given.contains(NOTEMARK), "the stages called the stand-in");
    assert!(!run.given.contains(PICMARK) && !run.given.contains(BYTEMARK), "no picture's word in any prompt or argument, in either run");
    assert!(!run.given.contains("(transcript)"), "and the note is named to no agent");
}

/// acceptance/gate.yaml GT-18: the gate's reading in the night's own stages.
#[test]
fn gate_gt_18() {
    let (off, on) = (cloud(true, true, false), cloud(true, true, true));
    let line = format!("captions: 0 pictures released; verdicts by rules {}: 1 clear, 0 held, 0 with no verdict (1 read); 0 released since the last run, 1 wait for the owner's look, 0 kept back; nothing is sent", enigma_mcp::gate::RULES);
    assert!(on.said.contains(&line), "{}", on.said);
    let gate = on.fix.rig.state.join("gate");
    assert_eq!(std::fs::read_to_string(gate.join("send.txt")).unwrap(), format!("{PASS}\n"));
    assert_eq!(std::fs::read_to_string(gate.join("released.tsv")).unwrap(), format!("{}\n", enigma_mcp::gate::rules()), "a clear verdict releases nothing");
    for entry in std::fs::read_dir(&gate).unwrap() {
        let file = entry.unwrap().path();
        assert!(!String::from_utf8_lossy(&std::fs::read(&file).unwrap()).contains(PICMARK), "{}", file.display());
    }
    assert!(!on.said.contains(PICMARK), "{}", on.said);
    assert_eq!(on.given, off.given, "the stand-in is given exactly what it is given with ocr off");
}

// ------------------------------------------------------------------ the program and the tool

fn wait_for(what: impl Fn() -> bool, within: Duration) -> bool {
    let until = Instant::now() + within;
    while Instant::now() < until && !what() {
        std::thread::sleep(Duration::from_millis(100));
    }
    what()
}

#[test]
fn picture_text_pt_26() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::Stdio;
    let (rig, vault) = (Rig::new(), picture_vault());
    let dir = rig.dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(&rig.state).unwrap();
    std::fs::write(rig.state.join("switches.json"), r#"{"picture_text": "on"}"#).unwrap();
    let hangs = reader_program(&dir, &format!("sleep 300 > /dev/null &\necho $! > \"{0}/child\"\necho $$ > \"{0}/pid\"\nwait", dir.display()));
    let mut cmd = clean(env!("CARGO_BIN_EXE_enigma-night"));
    cmd.args(["embed", vault.path().to_str().unwrap(), "--attended", "--state-dir"]).arg(&rig.state);
    let mut night = cmd.envs(rig.env()).env("ENIGMA_TESSERACT", &hangs).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    // a file is there before the shell has written its number into it
    let pid = |name: &str| std::fs::read_to_string(dir.join(name)).ok().and_then(|t| t.trim().parse::<u32>().ok());
    assert!(wait_for(|| pid("pid").is_some() && pid("child").is_some(), Duration::from_secs(30)), "the reader was never run");
    let (program, child) = (pid("pid").unwrap(), pid("child").unwrap());
    assert!(alive(program) && alive(child));
    assert!(std::process::Command::new("kill").args(["-TERM", &night.id().to_string()]).status().unwrap().success());
    let signal = night.wait().unwrap().signal();
    enigma_mcp::helper::stop_leftover(&rig.state); // as the night script does after a step that was killed
    assert!(wait_for(|| !alive(program) && !alive(child), Duration::from_secs(10)), "reader {} its program {}", alive(program), alive(child));
    assert_eq!(signal, Some(15), "the night died of the signal it was sent");
}

#[test]
fn picture_text_pt_27() {
    let f = gallery();
    switches(&f, opened(&f, "0.5"));
    let mut server = common::Mcp::vault(f.vault.path(), &f.rig.state, &[]);
    let hits = common::objects(&server.call("search_brain", json!({"query": "windlass"})));
    server.close();
    assert_eq!((hits[0]["path"].as_str(), &hits[0]["media"]), (Some(TRIP), &json!("image")), "{hits:?}");
    nothing_of_a_picture(&hits);
}

#[test]
fn picture_text_pt_28() {
    assert_eq!(picture_text::bar((4, 5), 80, 3, true), Some(true));
    assert_eq!(picture_text::bar((3, 5), 80, 3, true), Some(false));
    assert_eq!(picture_text::bar((4, 5), 80, 3, false), Some(false));
    for percent in [44, 80] {
        assert_eq!(picture_text::bar((0, 0), percent, 3, true), None, "no positive: not measured");
    }
    assert_eq!(picture_text::bar((4, 5), 80, 0, true), None, "no negative: not measured");
}

#[test]
fn picture_text_pt_29() {
    let (_d, dir) = folder();
    let program = reader_program(&dir, "echo some words were read here");
    let list = format!("{}\n{}\n", dir.join("passport.jpg").display(), dir.join("evicted.png").display());
    for bytes in [list.as_bytes(), b"png", b"RIFF\0\0\0\0WAVEfmt "] {
        let got = picture_text::read(&file(&dir, "list.png", bytes), &reader(&program), LIMIT);
        assert!(matches!(got, Err(Failure::Failed(_))), "{got:?}");
    }
    assert!(runs(&dir).is_empty(), "the reader was started for a file that is no picture: {:?}", runs(&dir));
    let signatures: [&[u8]; 5] = [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01", b"GIF87a\x01\0\x01\0\0\0", PICTURE, b"RIFF\x10\0\0\0WEBPVP8 "];
    for bytes in signatures {
        assert_eq!(picture_text::read(&file(&dir, "real.png", bytes), &reader(&program), LIMIT).unwrap(), "some words were read here");
    }
    assert_eq!(runs(&dir).len(), 5);
    // in a night: counted failed, nothing stored, the reader never given it
    let (rig, vault) = (Rig::new(), picture_vault());
    write_file(vault.path(), "Pics/list.png", &list);
    let program = by_name(rig.dir.path());
    let rep = night(&rig, &vault, Some(reader(&program)));
    assert_eq!((pictures(&rep).failed, pictures(&rep).read), (1, 3));
    assert!(unit_anchors(&rig, "Pics/list.png").is_empty() && store(&rig).document_texts("Pics/list.png").unwrap().is_empty());
    assert_eq!(store(&rig).picture_read("Pics/list.png").unwrap(), None);
    assert!(!runs(rig.dir.path()).iter().any(|run| run.contains("list.png")), "{:?}", runs(rig.dir.path()));
}

#[test]
fn picture_text_pt_30() {
    let asked = |f: &Fix| {
        switches(f, opened(f, "0.5"));
        let v = Vault::open(f.vault.path()).unwrap();
        enigma_mcp::search::hybrid_with(&v, &f.rig.state, &common::FnEmb(common::keyword_vec), "anything", None, None, 500, &Hints::default()).unwrap()
    };
    // 51 pictures that count: the 50 best are found, the 51st is not
    let mut f = Fix::new(&[("Notes/boat.md", "# Boat\n\nA note.\n")]);
    for i in 0..51 {
        write_file(f.vault.path(), &format!("Chats/c{i:02}.md"), &chat(&[&format!("Picture [p](../Pics/p{i:02}.png)"), "Fine."]));
        write_file(f.vault.path(), &format!("Pics/p{i:02}.png"), &format!("png {i}"));
    }
    f.serve();
    f.store_or("Notes/boat.md", &f.model(), &[], &AWAY);
    for i in 0..51 {
        store_picture(&f, &format!("Pics/p{i:02}.png"), &[("words in a picture", &[1.0, i as f32 * 0.01, 0.0, 0.0])]);
    }
    let hits = asked(&f);
    let found: Vec<&str> = hits.iter().filter(|h| has_media(h)).map(|h| h["path"].as_str().unwrap()).collect();
    assert_eq!((found.len(), found.contains(&"Chats/c50.md"), found.contains(&"Chats/c49.md")), (50, false, true), "{found:?}");
    // a new conversation's anchors: those of its best pictures, at most 3, best first; picture n is in message 2n - 1
    let turns: Vec<String> = (1..=5).flat_map(|n| [format!("Picture [p](../Pics/t{n}.png)"), "Fine.".to_string()]).collect();
    let mut f = Fix::new(&[("Notes/boat.md", "# Boat\n\nA note.\n"), ("Chats/many.md", &chat(&turns.iter().map(String::as_str).collect::<Vec<_>>()))]);
    f.serve();
    f.store_or("Notes/boat.md", &f.model(), &[], &AWAY);
    // vectors are made unit length: the larger the second value, the lower the score
    for (n, away) in [(1, 0.3), (2, 0.1), (3, 0.4), (4, 0.0), (5, 0.2)] {
        let rel = format!("Pics/t{n}.png");
        write_file(f.vault.path(), &rel, &format!("png {n}"));
        store_picture(&f, &rel, &[("words in a picture", &[1.0, away, 0.0, 0.0])]);
    }
    let hits = asked(&f);
    let many = hits.iter().find(|h| h["path"] == "Chats/many.md").expect("the chat is found through its pictures");
    assert_eq!((&many["anchors"], &many["media"]), (&json!(["t7", "t3", "t9"]), &json!("image")), "{hits:?}");
}

#[test]
fn picture_text_pt_31() {
    let (_d, dir) = folder();
    let program = reader_program(&dir, "echo some words were read here");
    // under 12 bytes the reader does not know the type and reads the file as a list, whatever it begins with
    let short: [&[u8]; 5] = [b"GIF89a.png", b"GIF87a", b"\xff\xd8\xff/a.png", b"\x89PNG\r\n\x1a\n", b"GIF89a shot"];
    for bytes in short {
        let got = picture_text::read(&file(&dir, "short.gif", bytes), &reader(&program), LIMIT);
        assert!(matches!(got, Err(Failure::Failed(_))), "{} bytes: {got:?}", bytes.len());
    }
    assert!(runs(&dir).is_empty(), "the reader was started for a file under 12 bytes: {:?}", runs(&dir));
    let twelve = picture_text::read(&file(&dir, "real.gif", PICTURE), &reader(&program), LIMIT);
    assert_eq!(twelve.unwrap(), "some words were read here");
}

/// PT-32. The staged part runs as a child from a stage copy of this binary, whose marker lists the folder the store is linked into.
#[test]
fn picture_text_pt_32() {
    use std::os::unix::fs::PermissionsExt;
    const READ: &str = "store: 2 units embedded in 2 pictures";
    const UNREADABLE: &str = "store: the passage store cannot be read";
    if let Ok(state) = std::env::var("PT_32_STATE") {
        assert_eq!(picture_text::store_line(Path::new(&state)), UNREADABLE);
        return;
    }
    let (rig, ..) = first_run();
    assert_eq!(picture_text::store_line(&rig.state), READ);
    // STATE itself is not refused; its store is a link into a folder that is
    let ((_s, state), (_g, stage)) = (folder(), folder());
    let live = rig.state.canonicalize().unwrap();
    std::os::unix::fs::symlink(live.join("passages.db"), state.join("passages.db")).unwrap();
    assert_eq!(picture_text::store_line(&state), READ, "through the link, where nothing is refused");
    let exe = file(&stage, ".enigma-staged", format!("{}\n", live.display()).as_bytes()).with_file_name("picture_text");
    // copied by a child process: a fork of another test thread holding the copy open would make the start "Text file busy"
    common::install_program(&std::env::current_exe().unwrap(), &exe);
    let out = std::process::Command::new(&exe).args(["picture_text_pt_32", "--exact", "--nocapture"]).env("PT_32_STATE", &state).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
    let (_d, dir) = folder();
    assert_eq!(picture_text::store_line(&dir), "store: there is no passage store yet");
    // a store that cannot be opened: the error's own words hold its path
    std::fs::set_permissions(file(&dir, "passages.db", b""), std::fs::Permissions::from_mode(0o000)).unwrap();
    // root opens it all the same
    if unsafe { libc::geteuid() } != 0 {
        assert_eq!(picture_text::store_line(&dir), UNREADABLE);
    }
}

#[test]
fn picture_text_pt_33() {
    let (_d, dir) = folder();
    let file = dir.join("switches.json");
    let arm = r#"{"search_lane":"on","picture_text":"on"}"#;
    // the copy had no switch file and the run failed before its first arm wrote one
    picture_text::put_back(&file, None).expect("an absent switch file is as it was found");
    assert!(!file.exists());
    std::fs::write(&file, arm).unwrap();
    picture_text::put_back(&file, None).unwrap();
    assert!(!file.exists(), "a copy that had none has none afterwards");
    let was: &[u8] = br#"{"router":"on"}"#;
    std::fs::write(&file, arm).unwrap();
    picture_text::put_back(&file, Some(was)).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), was);
}

/// PT-34. Every start here fails before the server is run: at the lock, at helper.log, at the pin (19 §3.2).
#[test]
fn picture_text_pt_34() {
    use enigma_mcp::helper::{self, Load};
    const START: &str = "the model server cannot be started: start fault";
    let rig = Rig::new();
    std::fs::create_dir_all(&rig.state).unwrap();
    let state = rig.state.to_str().unwrap();
    let start = |settings: &helper::Settings, wait: u64| helper::start(&rig.state, settings, Load::Text, SystemTime::now() + Duration::from_secs(wait));
    // another start holds the copy's start lock past the deadline, as in QS-09
    let held = std::fs::File::create(rig.state.join(helper::START_LOCK)).unwrap();
    held.lock().unwrap();
    let fault = start(&rig.settings, 0).err().expect("the lock is held");
    assert!(fault.to_string().contains(state), "the fault's own words hold the state path: {fault}");
    assert_eq!(picture_text::start_failure(&fault), START);
    held.unlock().unwrap();
    // helper.log is a folder: it cannot be made, for root too
    std::fs::create_dir(rig.state.join(helper::LOG)).unwrap();
    let fault = start(&rig.settings, 5).err().expect("no log, no server");
    assert!(fault.to_string().ends_with(&format!("{state}/{}", helper::LOG)), "{fault}");
    assert_eq!(picture_text::start_failure(&fault), START);
    // a model file that does not match its pin: the words hold the file's path
    let wrong = helper::Settings { model_sha256: "0".repeat(64), ..rig.settings.clone() };
    let fault = start(&wrong, 5).err().expect("the pin is wrong");
    assert!(fault.to_string().contains(wrong.model.to_str().unwrap()), "{fault}");
    assert_eq!(picture_text::start_failure(&fault), "the model server cannot be started: pin fault");
    assert!(rig.starts().is_empty(), "no server was run");
}

#[test]
fn picture_text_pt_35() {
    let (rig, vault) = (Rig::new(), picture_vault());
    let shot = vault.path().join(SHOT);
    // READER that finds the picture replaced while it reads it
    let program = reader_program(rig.dir.path(), &format!("case \"$1\" in *shot*) printf 'GIF89a another shot' > \"$1\"; echo '{SHOT_SAID}';; esac"));
    let rep = night(&rig, &vault, Some(reader(&program)));
    let s = store(&rig);
    assert_eq!(s.picture_read(SHOT).unwrap(), None, "never the text of other bytes under the first bytes' hash");
    assert!(unit_anchors(&rig, SHOT).is_empty() && s.document_texts(SHOT).unwrap().is_empty());
    assert_eq!(pictures(&rep).failed, 1);
    let rep = night(&rig, &vault, Some(reader(&by_name(rig.dir.path()))));
    assert_eq!(store(&rig).picture_read(SHOT).unwrap(), Some(sha256_hex(&std::fs::read(&shot).unwrap())), "read again the next night");
    assert_eq!(pictures(&rep).failed, 0);
}

#[test]
fn picture_text_pt_37() {
    let (_d, dir) = folder();
    let shot = file(&dir, "shot.png", PICTURE);
    // three words: no text for the search, the whole text for the gate
    let short = reader(&reader_program(&dir, "printf 'Gate 4\\r\\ntonight\\f'"));
    assert_eq!(picture_text::read(&shot, &short, LIMIT).unwrap(), "");
    assert_eq!(picture_text::read_all(&shot, &short, LIMIT).unwrap(), Text { text: "Gate 4\ntonight".into(), cut: false });
    // more than the cap: the first 20,000 characters, and the cut is said
    let long = reader(&reader_program(&dir, "yes 'tide table' | head -c 20001"));
    let whole = picture_text::read_all(&shot, &long, LIMIT).unwrap();
    assert_eq!((whole.text.len(), whole.cut), (picture_text::CAP, true));
    assert_eq!(picture_text::read(&shot, &long, LIMIT).unwrap(), whole.text);
    // no picture: the same failure from both, and the reader is not started for it
    let before = runs(&dir).len();
    let list = file(&dir, "list.png", b"/etc/hosts\n/etc/passwd\n");
    assert_eq!(picture_text::read_all(&list, &short, LIMIT), picture_text::read(&list, &short, LIMIT).map(|text| Text { text, cut: false }));
    assert!(picture_text::read_all(&list, &short, LIMIT).is_err());
    assert_eq!(runs(&dir).len(), before);
}
