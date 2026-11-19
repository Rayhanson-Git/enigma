//! acceptance/picture_text.yaml
#![cfg(unix)]
mod common;
use common::fake_server::alive;
use common::stub_program;
use enigma_mcp::documents::Failure;
use enigma_mcp::picture_text::{self, CAP, Reader};
use enigma_mcp::switches::Switches;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
