//! acceptance/gate.yaml, GT-11 to GT-17: the gate's reading and its record (27 §7.2); GT-21 and GT-22: what is
//! released (27 §7.3); GT-28 to GT-30: the owner's look in the stage and in its command (27 §7.4); GT-33: held for
//! good (27 §7.2); GT-37: the words of a clear picture (27 §7.5). Made-up pictures, and a stand-in reader that
//! prints what a test wrote beside each picture. Nothing is sent.
#![cfg(unix)]
mod common;
use common::stub_program;
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::picture_text::{self, Reader};
use enigma_mcp::picture_words::{self, Kept};
use enigma_mcp::stages::gate_lists;
use enigma_mcp::store::sha256_hex;
use enigma_mcp::switches::Switches;
use enigma_mcp::vault::Vault;
use enigma_mcp::look::{self, Looks};
use enigma_mcp::{gate, redact};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const A: &str = "Pics/a.png";
const B: &str = "Pics/b.png";
const C: &str = "Pics/c.png";
const PLAIN: &str = "Notes from the front desk on a quiet day";
const FIELD: &str = "Sign in to the desk\nPassword\nRemember me on this device";
const FEW: &str = "Gate 4";
const VERSION: &str = "reader 9.9";
const TAIL: &str = "nothing is sent before the owner has seen the lists";
const NOT_STARTED: &str = "the text reader could not be started";

/// A vault, a state folder with `ocr` on, and a folder for READER and its log.
struct Rig {
    _d: TempDir,
    vault: PathBuf,
    state: PathBuf,
    dir: PathBuf,
}

fn new_rig() -> Rig {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let rig = Rig { vault: root.join("vault"), state: root.join("state"), dir: root.join("reader"), _d: d };
    for folder in [&rig.vault, &rig.state, &rig.dir] {
        std::fs::create_dir_all(folder).unwrap();
    }
    ocr(&rig, "on");
    rig
}

fn ocr(rig: &Rig, value: &str) {
    std::fs::write(rig.state.join("switches.json"), json!({"ocr": value}).to_string()).unwrap();
}

/// Both switches the released list needs before it counts (27 §7.3).
fn switches(rig: &Rig, captions: &str, ocr: &str) {
    std::fs::write(rig.state.join("switches.json"), json!({"captions": captions, "ocr": ocr}).to_string()).unwrap();
}

/// `gate/released.tsv` as another program might write it: the rules line and these hashes.
fn release(rig: &Rig, hashes: &[String]) {
    std::fs::create_dir_all(rig.state.join("gate")).unwrap();
    std::fs::write(rig.state.join("gate/released.tsv"), format!("{}\n{}", gate::rules(), hashes.iter().map(|h| format!("{h}\n")).collect::<String>())).unwrap();
}

/// The released set as every consumer reads it.
fn set(rig: &Rig) -> gate::Released {
    gate::released(&rig.state, &Switches::load(&rig.state))
}

/// A picture by its first bytes, no two alike, and beside it what READER prints for it (None: READER fails on it).
fn picture(rig: &Rig, rel: &str, says: Option<&str>) -> Vec<u8> {
    let bytes = [b"GIF89a\x01\0\x01\0\0\0".as_slice(), rel.as_bytes()].concat();
    put(rig, rel, &bytes, says);
    bytes
}

fn put(rig: &Rig, rel: &str, bytes: &[u8], says: Option<&str>) {
    let abs = rig.vault.join(rel);
    std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
    std::fs::write(&abs, bytes).unwrap();
    let beside = PathBuf::from(format!("{}.says", abs.display()));
    match says {
        Some(text) => std::fs::write(beside, text).unwrap(),
        None => drop(std::fs::remove_file(beside)),
    }
}

/// The three pictures of GT-11: a plain sentence, a password field, two words.
fn three(rig: &Rig) -> [Vec<u8>; 3] {
    [picture(rig, A, Some(PLAIN)), picture(rig, B, Some(FIELD)), picture(rig, C, Some(FEW))]
}

/// READER: logs its arguments, one `[…]` each, then runs `does` (`$1` is `--version` or the picture).
fn program(rig: &Rig, name: &str, does: &str) -> Reader {
    let script = format!("#!/bin/sh\nfor a; do printf '[%s]' \"$a\"; done >> \"{log}\"\necho >> \"{log}\"\n{does}\n", log = rig.dir.join("reader.log").display());
    Reader { program: stub_program(&rig.dir, name, &script, ""), langs: "eng".into() }
}

fn reader(rig: &Rig) -> Reader {
    program(rig, "reader", &format!("case \"$1\" in --version) echo '{VERSION}';; *) cat \"$1.says\";; esac"))
}

/// What READER was started for: (times asked its version, the pictures it was given).
fn runs(rig: &Rig) -> (usize, Vec<String>) {
    let log = std::fs::read_to_string(rig.dir.join("reader.log")).unwrap_or_default();
    let version = log.lines().filter(|line| line.starts_with("[--version]")).count();
    (version, log.lines().filter(|line| !line.starts_with("[--version]")).map(String::from).collect())
}

fn later() -> SystemTime {
    SystemTime::now() + Duration::from_secs(60)
}

fn run(rig: &Rig, pictures: &[&str], reader: &Reader, deadline: SystemTime) -> String {
    let pictures: Vec<String> = pictures.iter().map(|rel| rel.to_string()).collect();
    gate_lists(&Vault::open(&rig.vault).unwrap(), &rig.state, &pictures, reader, deadline).unwrap()
}

fn gate_file(rig: &Rig, name: &str) -> String {
    std::fs::read_to_string(rig.state.join("gate").join(name)).unwrap()
}

/// (send.txt, skip.txt, verdicts.tsv)
fn files(rig: &Rig) -> (String, String, String) {
    (gate_file(rig, "send.txt"), gate_file(rig, "skip.txt"), gate_file(rig, "verdicts.tsv"))
}

fn stamp(langs: &str) -> String {
    format!("{}|{}|{}|{}|{langs}|{VERSION}", gate::RULES, redact::RULES, picture_text::RULES, picture_text::CAP)
}

/// The stage's line: `looks` is (pictures released, hashes released since the last run, hashes that wait, kept back).
fn looked(clear: usize, held: usize, none: usize, read: usize, why: &str, looks: (usize, usize, usize, usize), more: &str) -> String {
    let (released, new, wait, kept) = looks;
    let verdicts = format!("verdicts by rules {}: {clear} clear, {held} held, {none} with no verdict ({read} read{why})", gate::RULES);
    format!("captions: {released} pictures released; {verdicts}; {new} released since the last run, {wait} wait for the owner's look, {kept} kept back{more}; {TAIL}")
}

/// The line of a run with no answer of the owner's: every clear picture waits.
fn report(clear: usize, held: usize, none: usize, read: usize, why: &str) -> String {
    looked(clear, held, none, read, why, (0, 0, clear, 0), "")
}

/// The line of a run whose reader said no version: nothing is judged, and the line says nothing of the look.
fn unjudged(none: usize, why: &str) -> String {
    format!("captions: 0 pictures released; verdicts by rules {}: 0 clear, 0 held, {none} with no verdict (0 read{why}); {TAIL}", gate::RULES)
}

fn skipped(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(rel, why)| format!("{rel}\t{why}\n")).collect()
}

#[test]
fn gate_gt_11() {
    let rig = new_rig();
    let [a, b, c] = three(&rig);
    let line = run(&rig, &[C, A, B, A], &reader(&rig), later());
    assert_eq!(line, report(1, 2, 0, 3, ""));
    let (send, skip, record) = files(&rig);
    assert_eq!(send, format!("{A}\n"));
    assert_eq!(skip, skipped(&[(B, "a password field"), (C, "too few words")]));
    let mut want = [format!("{}\tclear", sha256_hex(&a)), format!("{}\ta password field", sha256_hex(&b)), format!("{}\ttoo few words", sha256_hex(&c))];
    want.sort();
    assert_eq!(record, format!("{}\n{}\n", stamp("eng"), want.join("\n")));
    assert_eq!(runs(&rig).1.len(), 3, "each picture is read once, though one was named twice");
    // a clear verdict releases nothing
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n", gate::rules()));
    switches(&rig, "on", "on");
    let v = Vault::open(&rig.vault).unwrap();
    assert!([A, B, C].iter().all(|rel| !gate::leaves(&set(&rig), &v, rel)));
}

#[test]
fn gate_gt_12() {
    const MARKWORD: &str = "zanzibarmark";
    let rig = new_rig();
    three(&rig);
    picture(&rig, A, Some(&format!("{PLAIN} {MARKWORD}")));
    let line = run(&rig, &[A, B, C], &reader(&rig), later());
    assert_eq!(line, report(1, 2, 0, 3, ""));
    let mut names = vec![];
    for entry in std::fs::read_dir(rig.state.join("gate")).unwrap() {
        let entry = entry.unwrap();
        assert!(!String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap()).contains(MARKWORD), "{:?}", entry.file_name());
        assert_eq!(entry.metadata().unwrap().permissions().mode() & 0o777, 0o600, "{:?}", entry.file_name());
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    assert_eq!(names, ["held.tsv", "look.html", "released.tsv", "send.txt", "skip.txt", "verdicts.tsv", "wait.tsv"]);
    assert_eq!(std::fs::metadata(rig.state.join("gate")).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn gate_gt_13() {
    let rig = new_rig();
    three(&rig);
    let reader = reader(&rig);
    run(&rig, &[A, B, C], &reader, later());
    let (first, held) = (files(&rig), gate_file(&rig, "held.tsv"));
    assert_eq!(run(&rig, &[A, B, C], &reader, later()), report(1, 2, 0, 0, ""));
    let (version, pictures) = runs(&rig);
    assert_eq!((version, pictures.len()), (2, 3), "asked its version again, and started for no picture");
    assert_eq!((files(&rig), gate_file(&rig, "held.tsv")), (first, held));
}

#[test]
fn gate_gt_14() {
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    let reader = reader(&rig);
    run(&rig, &[A, B, C], &reader, later());
    // other languages: another stamp, every picture read again but the one the held list names
    let german = Reader { langs: "eng+deu".into(), ..reader.clone() };
    assert_eq!(run(&rig, &[A, B, C], &german, later()), report(1, 2, 0, 2, ""));
    assert_eq!(runs(&rig).1.len(), 5);
    assert!(runs(&rig).1[3..].iter().all(|line| line.contains("[eng+deu]") && !line.contains("b.png")));
    let record = files(&rig).2;
    assert_eq!(record.lines().next(), Some(stamp("eng+deu").as_str()));
    // a line that is no verdict is no verdict: only that picture is read again
    let broken = record.replace(&format!("{}\tclear", sha256_hex(&a)), &format!("{}\tprobably fine", sha256_hex(&a)));
    assert_ne!(broken, record);
    std::fs::write(rig.state.join("gate/verdicts.tsv"), broken).unwrap();
    assert_eq!(run(&rig, &[A, B, C], &german, later()), report(1, 2, 0, 1, ""));
    assert!(runs(&rig).1.len() == 6 && runs(&rig).1[5].contains("a.png"), "{:?}", runs(&rig).1);
    assert_eq!(files(&rig).2, record);
    // a record that is no text holds nothing: the two that are not in the held list are read again
    std::fs::write(rig.state.join("gate/verdicts.tsv"), [0xff, 0xfe, b'\n']).unwrap();
    assert_eq!(run(&rig, &[A, B, C], &german, later()), report(1, 2, 0, 2, ""));
    assert_eq!(files(&rig).2, record);
}

#[test]
fn gate_gt_15() {
    const D: &str = "Other/copy of c.png";
    let rig = new_rig();
    let [_, _, c] = three(&rig);
    let reader = reader(&rig);
    run(&rig, &[A, B, C], &reader, later());
    // the first picture's bytes change, and what stands in it now is a password field
    put(&rig, A, b"GIF89a\x01\0\x01\0\0\0 the same path, other bytes", Some(FIELD));
    // the third picture's bytes under a second path, with nothing for READER to print
    put(&rig, D, &c, None);
    assert_eq!(run(&rig, &[A, B, C, D], &reader, later()), report(0, 4, 0, 1, ""));
    assert!(runs(&rig).1.len() == 4 && runs(&rig).1[3].contains("a.png"), "{:?}", runs(&rig).1);
    let (send, skip, _) = files(&rig);
    assert_eq!(send, "");
    assert_eq!(skip, skipped(&[(D, "too few words"), (A, "a password field"), (B, "a password field"), (C, "too few words")]));
}

#[test]
fn gate_gt_16() {
    // a reader that does not exist, and one that prints no version: everything is held and the record stays
    for silent in [false, true] {
        let rig = new_rig();
        three(&rig);
        run(&rig, &[A], &reader(&rig), later());
        let record = files(&rig).2;
        let broken = if silent {
            program(&rig, "silent", "case \"$1\" in --version) ;; *) cat \"$1.says\";; esac")
        } else {
            Reader { program: rig.dir.join("no such reader"), langs: "eng".into() }
        };
        assert_eq!(run(&rig, &[A, B, C], &broken, later()), unjudged(3, "; 3 the text reader could not be started"));
        let (send, skip, after) = files(&rig);
        assert_eq!((send.as_str(), skip), ("", skipped(&[(A, NOT_STARTED), (B, NOT_STARTED), (C, NOT_STARTED)])));
        assert_eq!(after, record);
        assert_eq!(runs(&rig).1.len(), 1, "started for no picture");
        assert_eq!(run(&rig, &[A, B, C], &reader(&rig), later()), report(1, 2, 0, 2, ""), "judged on the next run");
    }
    // READER fails on one picture; another file is no picture by its first bytes; a path has no file
    const TEXT: &str = "Pics/list.png";
    const GONE: &str = "Pics/gone.png";
    let rig = new_rig();
    three(&rig);
    picture(&rig, B, None);
    put(&rig, TEXT, b"Pics/a.png\nPics/b.png\n", Some(PLAIN));
    let working = reader(&rig);
    assert_eq!(run(&rig, &[A, B, C, TEXT, GONE], &working, later()), report(1, 1, 3, 2, "; 1 the file could not be read; 2 the reader failed on it"));
    let (send, skip, record) = files(&rig);
    assert_eq!(send, format!("{A}\n"));
    assert_eq!(skip, skipped(&[(B, "the reader failed on it"), (C, "too few words"), (GONE, "the file could not be read"), (TEXT, "the reader failed on it")]));
    assert_eq!(record.lines().count(), 3, "the stamp and the two that were judged");
    assert!(runs(&rig).1.iter().all(|line| !line.contains("list.png")), "the reader is not started for a file that is no picture");
    picture(&rig, B, Some(FIELD));
    picture(&rig, TEXT, Some(PLAIN));
    picture(&rig, GONE, Some(PLAIN));
    assert_eq!(run(&rig, &[A, B, C, TEXT, GONE], &working, later()), report(3, 2, 0, 3, ""), "each is judged on the next run");
    // READER replaces the picture while it reads it
    let rig = new_rig();
    three(&rig);
    let swaps = program(&rig, "swaps", &format!("case \"$1\" in --version) echo '{VERSION}';; *a.png) printf 'GIF89a another shot' > \"$1\"; echo '{PLAIN}';; *) cat \"$1.says\";; esac"));
    assert_eq!(run(&rig, &[A, B, C], &swaps, later()), report(0, 2, 1, 3, "; 1 changed while it was read"));
    let (_, skip, record) = files(&rig);
    assert_eq!(skip, skipped(&[(A, "changed while it was read"), (B, "a password field"), (C, "too few words")]));
    assert_eq!(record.lines().count(), 3, "never a verdict for other bytes under the first bytes' hash");
    assert_eq!(run(&rig, &[A, B, C], &reader(&rig), later()), report(1, 2, 0, 1, ""));
    // a picture that is not downloaded is neither hashed nor read
    let rig = new_rig();
    three(&rig);
    run(&rig, &[A], &reader(&rig), later());
    faults::arm("dataless", Fault::Os(0), 1);
    assert_eq!(run(&rig, &[A, B, C], &reader(&rig), later()), report(0, 2, 1, 2, "; 1 not downloaded to this Mac"));
    let (send, skip, _) = files(&rig);
    assert_eq!(send, "", "not hashed: the record knows these bytes, and it is held all the same");
    assert_eq!(skip, skipped(&[(A, "not downloaded to this Mac"), (B, "a password field"), (C, "too few words")]));
    assert_eq!(runs(&rig).1.len(), 3, "the first picture was read once, before");
    assert_eq!(run(&rig, &[A, B, C], &reader(&rig), later()), report(1, 2, 0, 0, ""));
    // a deadline already passed: what the record knows keeps its verdict, the others wait
    let rig = new_rig();
    three(&rig);
    run(&rig, &[A], &reader(&rig), later());
    assert_eq!(run(&rig, &[A, B, C], &reader(&rig), SystemTime::now() - Duration::from_secs(1)), report(1, 0, 2, 0, "; 2 not checked yet"));
    let (send, skip, record) = files(&rig);
    assert_eq!((send, skip), (format!("{A}\n"), skipped(&[(B, "not checked yet"), (C, "not checked yet")])));
    assert_eq!(record.lines().count(), 2);
    assert_eq!(runs(&rig).1.len(), 1);
    // a read the deadline ended is not a picture the reader failed on
    let rig = new_rig();
    three(&rig);
    let slow = program(&rig, "slow", &format!("case \"$1\" in --version) echo '{VERSION}';; *) sleep 5;; esac"));
    assert_eq!(run(&rig, &[A, B, C], &slow, SystemTime::now() + Duration::from_secs(1)), report(0, 0, 3, 0, "; 3 not checked yet"));
    assert_eq!(files(&rig).1, skipped(&[(A, "not checked yet"), (B, "not checked yet"), (C, "not checked yet")]));
    // a reader that is gone once it has said its version: what the record knows stays, the others are held
    let rig = new_rig();
    three(&rig);
    run(&rig, &[A], &reader(&rig), later());
    let leaves = program(&rig, "leaves", &format!("case \"$1\" in --version) echo '{VERSION}'; rm \"$0\";; *) cat \"$1.says\";; esac"));
    assert_eq!(run(&rig, &[A, B, C], &leaves, later()), report(1, 0, 2, 0, "; 2 the text reader could not be started"));
    let (send, skip, record) = files(&rig);
    assert_eq!((send, skip), (format!("{A}\n"), skipped(&[(B, NOT_STARTED), (C, NOT_STARTED)])));
    assert_eq!(record.lines().count(), 2);
    // more text than the cap is said as such; a path that leaves the vault is not opened
    const LONG: &str = "Pics/long.png";
    const OUT: &str = "../outside.png";
    let rig = new_rig();
    picture(&rig, LONG, Some(&"tide table ".repeat(2000)));
    put(&rig, OUT, b"GIF89a\x01\0\x01\0\0\0 outside the vault", Some(PLAIN));
    // a folder whose name holds a line end: its picture's path would read as two lines of a list
    const ODD: &str = "Pics/a.png\nPics/b.png";
    picture(&rig, ODD, Some(PLAIN));
    // a pipe named like a picture is never opened: reading it would not end
    const PIPE: &str = "Pics/pipe.png";
    assert!(std::process::Command::new("mkfifo").arg(rig.vault.join(PIPE)).status().unwrap().success());
    let line = run(&rig, &[LONG, OUT, ODD, PIPE], &reader(&rig), later());
    assert_eq!(line, report(0, 1, 3, 1, "; 1 a line end or a tab in its path; 2 the file could not be read"));
    let (send, skip, _) = files(&rig);
    assert_eq!(send, "");
    assert_eq!(skip, skipped(&[(OUT, "the file could not be read"), (LONG, "more text than was read"), (PIPE, "the file could not be read")]));
    assert_eq!(runs(&rig).1.len(), 1, "the reader is started for the long text alone");
}

#[test]
fn gate_gt_17() {
    let rig = new_rig();
    three(&rig);
    let reader = reader(&rig);
    run(&rig, &[A, B, C], &reader, later());
    let (record, before) = (files(&rig).2, runs(&rig));
    ocr(&rig, "off");
    // a path with a line end in it is held like the others, and stands in no list
    let line = run(&rig, &[A, B, C, "Pics/a.png\nPics/b.png"], &reader, later());
    assert_eq!(line, format!("captions: 0 pictures released, 4 held (no text reader on this Mac); {TAIL}"));
    let why = "no text reader on this Mac";
    assert_eq!(files(&rig), (String::new(), skipped(&[(A, why), (B, why), (C, why)]), record));
    assert_eq!(runs(&rig), before, "the reader is not started, not even for its version");
}

#[test]
fn gate_gt_21() {
    const COPY: &str = "Pics/copy.png";
    const OUT: &str = "../outside.png";
    const PIPE: &str = "Pics/pipe.png";
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    put(&rig, COPY, &a, None);
    put(&rig, OUT, &a, None);
    assert!(std::process::Command::new("mkfifo").arg(rig.vault.join(PIPE)).status().unwrap().success());
    release(&rig, &[sha256_hex(&a)]);
    switches(&rig, "on", "on");
    let v = Vault::open(&rig.vault).unwrap();
    let named = set(&rig);
    assert!(gate::leaves(&named, &v, A) && gate::leaves(&named, &v, COPY), "by its bytes, under either path");
    assert!(!gate::leaves(&named, &v, B), "other bytes");
    assert!(!gate::leaves(&named, &v, "Pics/gone.png") && !gate::leaves(&named, &v, "Pics"), "no file, and a folder");
    let before = faults::calls("dataless");
    assert!(!gate::leaves(&named, &v, OUT), "a path that leaves the vault is not asked, whatever bytes it holds");
    assert_eq!(faults::calls("dataless"), before, "the download check is not reached");
    // a file that cannot be read (one that the user running the tests can read all the same proves nothing)
    const SHUT: &str = "Pics/shut.png";
    put(&rig, SHUT, &a, None);
    std::fs::set_permissions(rig.vault.join(SHUT), std::fs::Permissions::from_mode(0o000)).unwrap();
    assert!(std::fs::read(rig.vault.join(SHUT)).is_ok() || !gate::leaves(&named, &v, SHUT));
    // not downloaded: no, though the list names these bytes, so the file was not hashed
    let before = faults::calls("dataless");
    faults::arm("dataless", Fault::Os(0), 1);
    assert!(!gate::leaves(&named, &v, A));
    assert_eq!(faults::calls("dataless"), before + 1);
    assert!(gate::leaves(&named, &v, A), "downloaded again");
    // a pipe named like a picture is not opened: reading it would not end
    assert!(!gate::leaves(&named, &v, PIPE));
    put(&rig, A, b"GIF89a\x01\0\x01\0\0\0 another shot", None);
    assert!(!gate::leaves(&named, &v, A) && gate::leaves(&named, &v, COPY), "its bytes changed: released no longer, at once");
    // a set that holds nothing touches no file
    let none = gate::Released::default();
    let before = faults::calls("dataless");
    assert!(!gate::leaves(&none, &v, COPY) && !gate::leaves(&none, &v, PIPE));
    assert_eq!(faults::calls("dataless"), before, "the download check is not reached");
}

#[test]
fn gate_gt_22() {
    const OLD: &str = "; gate/cleared.txt is no longer read and releases nothing";
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    let v = Vault::open(&rig.vault).unwrap();
    std::fs::create_dir_all(rig.state.join("gate")).unwrap();
    std::fs::write(rig.state.join("gate/cleared.txt"), format!("{A}\n")).unwrap();
    let silent = program(&rig, "silent", "case \"$1\" in --version) ;; *) cat \"$1.says\";; esac");
    for (ocr, reader) in [("on", reader(&rig)), ("on", silent), ("off", reader(&rig))] {
        // a list another program wrote, which releases the first picture until the stage runs
        release(&rig, &[sha256_hex(&a)]);
        switches(&rig, "on", "on");
        assert!(gate::leaves(&set(&rig), &v, A));
        switches(&rig, "on", ocr);
        let line = run(&rig, &[A, B, C], &reader, later());
        assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n", gate::rules()), "{line}");
        assert_eq!(std::fs::metadata(rig.state.join("gate/released.tsv")).unwrap().permissions().mode() & 0o777, 0o600);
        switches(&rig, "on", "on");
        assert!(!gate::leaves(&set(&rig), &v, A), "{line}");
        assert!(line.starts_with("captions: 0 pictures released") && line.ends_with(&format!("{OLD}; {TAIL}")), "{line}");
        assert_eq!(gate_file(&rig, "cleared.txt"), format!("{A}\n"), "the old list is left where it is");
    }
    std::fs::remove_file(rig.state.join("gate/cleared.txt")).unwrap();
    assert_eq!(run(&rig, &[A, B, C], &reader(&rig), later()), report(1, 2, 0, 0, ""));
    // a released list that cannot be written ends the run before any list is written
    let pictures = [A.to_string(), B.to_string(), C.to_string()];
    for value in ["on", "off"] {
        let rig = new_rig();
        three(&rig);
        ocr(&rig, value);
        std::fs::create_dir_all(rig.state.join("gate/released.tsv")).unwrap();
        assert!(gate_lists(&Vault::open(&rig.vault).unwrap(), &rig.state, &pictures, &reader(&rig), later()).is_err());
        assert!(!rig.state.join("gate/send.txt").exists() && !rig.state.join("gate/skip.txt").exists() && !rig.state.join("gate/verdicts.tsv").exists());
    }
    // the file beside it cannot be written: the list another program wrote does not stand
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    release(&rig, &[sha256_hex(&a)]);
    std::fs::create_dir_all(rig.state.join("gate/released.tmp")).unwrap();
    assert!(gate_lists(&Vault::open(&rig.vault).unwrap(), &rig.state, &pictures, &reader(&rig), later()).is_err());
    assert!(!rig.state.join("gate/released.tsv").exists() && !rig.state.join("gate/skip.txt").exists());
    // a list cannot be written: by then the released list is already the rules line alone
    for (value, list) in [("on", "skip.txt"), ("off", "skip.txt")] {
        let rig = new_rig();
        let [a, _, _] = three(&rig);
        ocr(&rig, value);
        release(&rig, &[sha256_hex(&a)]);
        std::fs::create_dir_all(rig.state.join("gate").join(list)).unwrap();
        assert!(gate_lists(&Vault::open(&rig.vault).unwrap(), &rig.state, &pictures, &reader(&rig), later()).is_err());
        assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n", gate::rules()));
    }
}

const D: &str = "Pics/d.png";
const E: &str = "Pics/e.png";

/// `gate/looks.tsv` with these answers, by the pictures' bytes.
fn answer(rig: &Rig, answers: &[(&[u8], &str)]) {
    let lines: String = answers.iter().map(|(bytes, word)| format!("{}\t{word}\n", sha256_hex(bytes))).collect();
    std::fs::write(rig.state.join("gate/looks.tsv"), format!("looks 1\n{lines}")).unwrap();
}

/// GT-11's pictures and two more with plain sentences: three clear, two held.
fn five(rig: &Rig) -> [Vec<u8>; 5] {
    let [a, b, c] = three(rig);
    [a, b, c, picture(rig, D, Some("Tide table for the harbour this week")), picture(rig, E, Some("Opening hours of the library in winter"))]
}

#[test]
fn gate_gt_28() {
    const ALL: [&str; 5] = [A, B, C, D, E];
    let rig = new_rig();
    let [a, b, _, d, e] = five(&rig);
    switches(&rig, "on", "on");
    let v = Vault::open(&rig.vault).unwrap();
    let alone = format!("{}\n", gate::rules());
    let line = run(&rig, &ALL, &reader(&rig), later());
    assert_eq!(line, looked(3, 2, 0, 5, "", (0, 0, 3, 0), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    assert_eq!(gate_file(&rig, "wait.tsv"), format!("{}\n{}\t{A}\n{}\t{D}\n{}\t{E}\n", stamp("eng"), sha256_hex(&a), sha256_hex(&d), sha256_hex(&e)));
    let wait = look::wait_lines(&gate_file(&rig, "wait.tsv"));
    let page = gate_file(&rig, "look.html");
    assert!(page.contains(&look::code(&look::shown(&wait.clone().unwrap(), &Looks::default()))) && page.contains("shows 3 of 3") && page.matches("<img ").count() == 3, "{page}");
    assert!(page.contains("<summary>a password field: 1</summary>") && page.contains("<summary>too few words: 1</summary>"), "{page}");
    assert!(page.contains(&format!("<p><img alt=\"picture 1\" src=\"file://{}/Pics/a.png\"></p>", rig.vault.display())), "{page}");
    let command = format!("enigma-night look {} {} --state-dir {}", rig.vault.display(), look::code(&look::shown(&wait.clone().unwrap(), &Looks::default())), rig.state.display());
    assert!(page.contains(&format!("<code>{command}</code>")), "{page}");
    assert_eq!(std::fs::metadata(rig.state.join("gate/look.html")).unwrap().permissions().mode() & 0o777, 0o600);
    // a yes for the first, a no for the fourth, and a yes for the second, which the rules hold
    answer(&rig, &[(&a, "yes"), (&d, "no"), (&b, "yes")]);
    let line = run(&rig, &ALL, &reader(&rig), later());
    assert_eq!(line, looked(3, 2, 0, 0, "", (1, 1, 1, 1), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{alone}{}\n", sha256_hex(&a)));
    assert!(gate::leaves(&set(&rig), &v, A) && !gate::leaves(&set(&rig), &v, B) && !gate::leaves(&set(&rig), &v, D) && !gate::leaves(&set(&rig), &v, E));
    assert_eq!(run(&rig, &ALL, &reader(&rig), later()), looked(3, 2, 0, 0, "", (1, 0, 1, 1), ""), "nothing new since the last run");
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{alone}{}\n", sha256_hex(&a)));
    // other bytes under the first path: released no longer, at once; after the run it waits again
    let again = b"GIF89a\x01\0\x01\0\0\0 another shot";
    put(&rig, A, again, Some(PLAIN));
    assert!(!gate::leaves(&set(&rig), &v, A));
    assert_eq!(run(&rig, &ALL, &reader(&rig), later()), looked(3, 2, 0, 1, "", (0, 0, 2, 1), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    // its new bytes get a yes and are released; then another stamp and no time to read: the yes stands and releases nothing
    answer(&rig, &[(again, "yes"), (&d, "no")]);
    run(&rig, &ALL, &reader(&rig), later());
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{alone}{}\n", sha256_hex(again)));
    let other = Reader { langs: "eng+deu".into(), ..reader(&rig) };
    // (the picture with the password field is held for good: the held list is asked before the deadline)
    assert_eq!(run(&rig, &ALL, &other, SystemTime::now() - Duration::from_secs(1)), looked(0, 1, 4, 0, "; 4 not checked yet", (0, 0, 0, 0), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    // answers that cannot be read release nothing, and the file is left as it is
    run(&rig, &ALL, &reader(&rig), later());
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{alone}{}\n", sha256_hex(again)));
    std::fs::write(rig.state.join("gate/looks.tsv"), "looks 1\nnot an answer\n").unwrap();
    let line = run(&rig, &ALL, &reader(&rig), later());
    assert_eq!(line, looked(3, 2, 0, 0, "", (0, 0, 3, 0), "; gate/looks.tsv cannot be read: nothing is released"));
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    assert_eq!(gate_file(&rig, "looks.tsv"), "looks 1\nnot an answer\n");
    // a yes that was given before the stage ever read the picture releases it in the run that judges it clear
    const F: &str = "Pics/f.png";
    let f = picture(&rig, F, Some("Minutes of the allotment society in spring"));
    answer(&rig, &[(&f, "yes"), (&b, "yes")]);
    let line = run(&rig, &[A, B, C, D, E, F], &reader(&rig), later());
    assert_eq!(line, looked(4, 2, 0, 1, "", (1, 1, 3, 0), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{alone}{}\n", sha256_hex(&f)));
    // the first write of a run: a hash that is clear in the record and has no yes does not stand when the run ends early
    // (the second is held and has a yes; the fourth is clear and has none; the sixth is clear and has a yes)
    release(&rig, &[sha256_hex(&b), sha256_hex(&d), sha256_hex(&f)]);
    std::fs::remove_file(rig.state.join("gate/send.txt")).unwrap();
    std::fs::create_dir_all(rig.state.join("gate/send.txt")).unwrap();
    let pictures = [A, B, C, D, E, F].map(String::from);
    assert!(gate_lists(&v, &rig.state, &pictures, &reader(&rig), later()).is_err());
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{alone}{}\n", sha256_hex(&f)), "clear in the record and a yes: it stays; the others are out");
    // a hash with a yes that the list did not hold comes in only when a run ends, where the line counts it
    std::fs::write(rig.state.join("gate/released.tsv"), &alone).unwrap();
    assert!(gate_lists(&v, &rig.state, &pictures, &reader(&rig), later()).is_err());
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    // under another stamp the record knows no verdict: the first write is the rules line alone
    release(&rig, &[sha256_hex(&f)]);
    assert!(gate_lists(&v, &rig.state, &pictures, &other, later()).is_err());
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    // the same bytes under two paths: one line of the waiting list, with the first path; a yes releases both pictures
    const TWIN: &str = "Pics/a twin.png";
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    put(&rig, TWIN, &a, Some(PLAIN));
    assert_eq!(run(&rig, &[A, B, C, TWIN], &reader(&rig), later()), looked(2, 2, 0, 3, "", (0, 0, 1, 0), ""));
    assert_eq!(gate_file(&rig, "wait.tsv"), format!("{}\n{}\t{TWIN}\n", stamp("eng"), sha256_hex(&a)));
    assert!(gate_file(&rig, "look.html").contains(&format!("src=\"file://{}/Pics/a%20twin.png\"", rig.vault.display())));
    answer(&rig, &[(&a, "yes")]);
    assert_eq!(run(&rig, &[A, B, C, TWIN], &reader(&rig), later()), looked(2, 2, 0, 0, "", (2, 1, 0, 0), ""));
    // held because too little was read, under another stamp: the picture with a yes is released no longer; clear
    // again under the first stamp, it is released with no new answer (27 §7.4). The second picture is in the held
    // list and is read by neither run
    let other = Reader { langs: "eng+deu".into(), ..reader(&rig) };
    let says = |text| [A, TWIN].iter().for_each(|rel| put(&rig, rel, &a, Some(text)));
    says(FEW);
    assert_eq!(run(&rig, &[A, B, C, TWIN], &other, later()), looked(0, 4, 0, 2, "", (0, 0, 0, 0), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n", gate::rules()));
    says(PLAIN);
    assert_eq!(run(&rig, &[A, B, C, TWIN], &reader(&rig), later()), looked(2, 2, 0, 2, "", (2, 1, 0, 0), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n{}\n", gate::rules(), sha256_hex(&a)));
    // held because the rules found something, under another stamp: held for good, whatever the first stamp's reader reads
    says(FIELD);
    assert_eq!(run(&rig, &[A, B, C, TWIN], &other, later()), looked(0, 4, 0, 2, "", (0, 0, 0, 0), ""));
    says(PLAIN);
    assert_eq!(run(&rig, &[A, B, C, TWIN], &reader(&rig), later()), looked(0, 4, 0, 1, "", (0, 0, 0, 0), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n", gate::rules()));
    assert_eq!(files(&rig).1, skipped(&[(TWIN, "a password field"), (A, "a password field"), (B, "a password field"), (C, "too few words")]));
    assert!(gate_file(&rig, "held.tsv").contains(&format!("{}\ta password field\n", sha256_hex(&a))));
}

#[test]
fn gate_gt_29() {
    let rig = new_rig();
    let [_, _, _, d, e] = five(&rig);
    let more: Vec<String> = (0..26).map(|i| format!("Pics/x{i:02}.png")).collect();
    more.iter().for_each(|rel| drop(picture(&rig, rel, Some(PLAIN))));
    let all: Vec<&str> = [A, B, C, D, E].into_iter().chain(more.iter().map(String::as_str)).collect();
    let v = Vault::open(&rig.vault).unwrap();
    // no page yet
    assert_eq!(look::record(&v, &rig.state, "0123456789abcdef", "").err(), Some((look::NO_PAGE, 2)));
    run(&rig, &all, &reader(&rig), later());
    let (wait, looks) = look::page_now(&rig.state).unwrap();
    assert_eq!((look::waits(&wait, &looks), look::shown(&wait, &looks).len()), (29, 24));
    let code = look::code(&look::shown(&wait, &looks));
    // refusals: nothing is written
    assert_eq!(look::record(&v, &rig.state, "0123456789abcdef", "").err(), Some((look::OTHER_PAGE, 2)));
    assert_eq!(look::record(&v, &rig.state, &code, "2,3").err(), Some((look::BAD_NUMBERS, 2)));
    {
        // given up by an unlock, as the program gives its own up: a reader another test starts may hold a copy of the handle
        let lock = enigma_mcp::lock::Held(std::fs::OpenOptions::new().read(true).append(true).create(true).open(rig.state.join("stages.lock")).unwrap());
        lock.0.lock().unwrap();
        assert_eq!(look::record(&v, &rig.state, &code, "").err(), Some((look::BUSY, 3)));
    }
    assert!(!rig.state.join("gate/looks.tsv").exists());
    // the look: the second shown picture (the fourth of the vault) is kept back; another program had released it and the third
    release(&rig, &[sha256_hex(&d), sha256_hex(&e)]);
    let done = look::record(&v, &rig.state, &code, "2").unwrap_or_else(|(why, _)| panic!("{why}"));
    assert_eq!((done.yes, done.no, done.changed, done.waits), (23, 1, 0, 5));
    let lines: String = look::shown(&wait, &looks).iter().enumerate().map(|(place, (hash, _))| format!("{hash}\t{}\n", if place == 1 { "no" } else { "yes" })).collect();
    assert_eq!(gate_file(&rig, "looks.tsv"), format!("looks 1\n{lines}"));
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n{}\n", gate::rules(), sha256_hex(&e)), "the no left the list at once, the other stays, and no yes came into it");
    assert_eq!(std::fs::metadata(rig.state.join("gate/looks.tsv")).unwrap().permissions().mode() & 0o777, 0o600);
    // a list that cannot be written: nothing is recorded, and the list does not stand
    let (answers, page) = (gate_file(&rig, "looks.tsv"), gate_file(&rig, "look.html"));
    let (wait, looks) = look::page_now(&rig.state).unwrap();
    let next = look::code(&look::shown(&wait, &looks));
    release(&rig, &[look::shown(&wait, &looks)[0].0.clone()]);
    std::fs::create_dir_all(rig.state.join("gate/released.tmp")).unwrap();
    assert_eq!(look::record(&v, &rig.state, &next, "1").err(), Some((look::NOT_WRITTEN, 1)));
    assert!(!rig.state.join("gate/released.tsv").exists() && gate_file(&rig, "looks.tsv") == answers && gate_file(&rig, "look.html") == page);
    std::fs::remove_dir(rig.state.join("gate/released.tmp")).unwrap();
    let page = gate_file(&rig, "look.html");
    assert!(next != code && page.contains(&next) && !page.contains(&code) && page.contains("shows 5 of 5") && page.matches("<img ").count() == 5, "{page}");
    // the old code is another page's now
    let before = gate_file(&rig, "looks.tsv");
    assert_eq!(look::record(&v, &rig.state, &code, "").err(), Some((look::OTHER_PAGE, 2)));
    assert_eq!(gate_file(&rig, "looks.tsv"), before);
    // of the five, one changed since the run and one is gone: neither gets an answer
    put(&rig, &more[21], b"GIF89a\x01\0\x01\0\0\0 changed since", None);
    std::fs::remove_file(rig.vault.join(&more[22])).unwrap();
    let done = look::record(&v, &rig.state, &next, "").unwrap_or_else(|(why, _)| panic!("{why}"));
    assert_eq!((done.yes, done.no, done.changed, done.waits), (3, 0, 2, 2));
    assert_eq!(gate_file(&rig, "looks.tsv").lines().count(), 1 + 24 + 3);
    // answers that cannot be read: refused, and left as they are
    std::fs::write(rig.state.join("gate/looks.tsv"), "looks 1\nnot an answer\n").unwrap();
    assert_eq!(look::record(&v, &rig.state, &next, "").err(), Some((look::UNREADABLE, 2)));
    assert_eq!(gate_file(&rig, "looks.tsv"), "looks 1\nnot an answer\n");
    std::fs::write(rig.state.join("gate/looks.tsv"), [0xff, 0xfe, b'\n']).unwrap();
    assert_eq!(look::record(&v, &rig.state, &next, "").err(), Some((look::UNREADABLE, 2)), "answers that are no text");
    // no picture waits
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    run(&rig, &[A, B, C], &reader(&rig), later());
    answer(&rig, &[(&a, "no")]);
    assert_eq!(look::record(&Vault::open(&rig.vault).unwrap(), &rig.state, "0123456789abcdef", "").err(), Some((look::NONE_WAIT, 2)));
}

#[test]
fn gate_gt_30() {
    let night = |rig: &Rig, more: &[&str]| {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
        cmd.arg("look").arg(&rig.vault).args(more).arg("--state-dir").arg(&rig.state).stdin(std::process::Stdio::null());
        let out = cmd.output().unwrap();
        (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code())
    };
    let rig = new_rig();
    assert_eq!(night(&rig, &[]), (format!("{}\n", look::NO_PAGE), Some(2)));
    five(&rig);
    run(&rig, &[A, B, C, D, E], &reader(&rig), later());
    let (said, code) = night(&rig, &[]);
    assert_eq!((said.as_str(), code), (format!("the page: {}\n3 pictures wait for your look\n", rig.state.join("gate/look.html").display()).as_str(), Some(0)));
    let files = |rig: &Rig| ["held.tsv", "look.html", "released.tsv", "send.txt", "skip.txt", "verdicts.tsv", "wait.tsv"].map(|name| gate_file(rig, name));
    let before = files(&rig);
    let (wait, looks) = look::page_now(&rig.state).unwrap();
    let (said, code) = night(&rig, &[&look::code(&look::shown(&wait, &looks))]);
    assert_eq!((said.as_str(), code), (format!("{}\n", look::NO_TERMINAL).as_str(), Some(2)));
    assert!(files(&rig) == before && !rig.state.join("gate/looks.tsv").exists());
    // a no written by hand holds once the look is asked where its page is; answers that cannot be read refuse
    let [first, second] = [0, 1].map(|line| wait[line].0.clone());
    release(&rig, &[first.clone(), second.clone()]);
    std::fs::write(rig.state.join("gate/looks.tsv"), format!("looks 1\n{first}\tyes\n{second}\tyes\n{second}\tno\n")).unwrap();
    let (said, code) = night(&rig, &[]);
    assert!(said.ends_with("1 pictures wait for your look\n") && code == Some(0), "{said}");
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n{first}\n", gate::rules()));
    std::fs::write(rig.state.join("gate/looks.tsv"), "").unwrap();
    assert_eq!(night(&rig, &[]), (format!("{}\n", look::UNREADABLE), Some(2)));
    // every picture answered: the page is still named, and nothing waits
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    run(&rig, &[A, B, C], &reader(&rig), later());
    answer(&rig, &[(&a, "no")]);
    let (said, code) = night(&rig, &[]);
    assert!(said.ends_with("0 pictures wait for your look\n") && code == Some(0), "{said}");
}

#[test]
fn gate_gt_33() {
    const ALL: [&str; 3] = [A, B, C];
    let rig = new_rig();
    let [a, b, _] = three(&rig);
    switches(&rig, "on", "on");
    let v = Vault::open(&rig.vault).unwrap();
    let alone = format!("{}\n", gate::rules());
    let listed = format!("held 1\n{}\ta password field\n", sha256_hex(&b));
    let pictures = ALL.map(String::from);
    // a run that ends early: the list of clear pictures cannot be written
    let ended_early = |reader: &Reader| {
        std::fs::remove_file(rig.state.join("gate/send.txt")).unwrap();
        std::fs::create_dir_all(rig.state.join("gate/send.txt")).unwrap();
        assert!(gate_lists(&v, &rig.state, &pictures, reader, later()).is_err());
        std::fs::remove_dir(rig.state.join("gate/send.txt")).unwrap();
        std::fs::write(rig.state.join("gate/send.txt"), "").unwrap();
    };
    run(&rig, &ALL, &reader(&rig), later());
    assert_eq!(gate_file(&rig, "held.tsv"), listed, "the password field is for good; too few words is not");
    assert_eq!(std::fs::metadata(rig.state.join("gate/held.tsv")).unwrap().permissions().mode() & 0o777, 0o600);
    // an earlier version's state: a record with a held line and no list. The next run writes the list and reads nothing
    std::fs::remove_file(rig.state.join("gate/held.tsv")).unwrap();
    assert_eq!(run(&rig, &ALL, &reader(&rig), later()), report(1, 2, 0, 0, ""));
    assert_eq!(gate_file(&rig, "held.tsv"), listed);
    // the same for a picture that is not among this run's pictures: the record still names what was found in it
    std::fs::remove_file(rig.state.join("gate/held.tsv")).unwrap();
    assert_eq!(run(&rig, &[A, C], &reader(&rig), later()), report(1, 1, 0, 0, ""));
    assert_eq!(gate_file(&rig, "held.tsv"), listed);
    // other languages, and a reader that now prints plain sentences for both held pictures. The earlier version's
    // state again: the record is of another stamp than this run's, and it still says what was found
    let other = Reader { langs: "eng+deu".into(), ..reader(&rig) };
    picture(&rig, B, Some(PLAIN));
    picture(&rig, C, Some(PLAIN));
    std::fs::remove_file(rig.state.join("gate/held.tsv")).unwrap();
    let before = runs(&rig).1.len();
    assert_eq!(run(&rig, &ALL, &other, later()), report(2, 1, 0, 2, ""));
    assert!(runs(&rig).1.len() == before + 2 && runs(&rig).1[before..].iter().all(|line| !line.contains("b.png")), "the held picture is not read");
    assert_eq!(files(&rig).1, skipped(&[(B, "a password field")]));
    assert_eq!(gate_file(&rig, "held.tsv"), listed);
    assert!(gate_file(&rig, "verdicts.tsv").contains(&format!("{}\ta password field\n", sha256_hex(&b))), "the record of this stamp names it too");
    // a yes, a record line that says clear, and a released list that names it: none of them releases it
    answer(&rig, &[(&b, "yes")]);
    let record = gate_file(&rig, "verdicts.tsv");
    let forge = || {
        std::fs::write(rig.state.join("gate/verdicts.tsv"), format!("{record}{}\tclear\n", sha256_hex(&b))).unwrap();
        release(&rig, &[sha256_hex(&b)]);
        assert!(gate::leaves(&set(&rig), &v, B));
    };
    forge();
    ended_early(&other);
    assert_eq!(gate_file(&rig, "released.tsv"), alone, "the first write of a run");
    forge();
    assert_eq!(run(&rig, &ALL, &other, later()), looked(2, 1, 0, 0, "", (0, 0, 2, 0), ""));
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    assert!(!gate_file(&rig, "wait.tsv").contains(&sha256_hex(&b)) && !gate::leaves(&set(&rig), &v, B));
    // by hand: a line taken out of the list alone is back after the next run, while the record holds that verdict
    let rig = new_rig();
    let [a2, b2, _] = three(&rig);
    assert_eq!((&a2, &b2), (&a, &b));
    switches(&rig, "on", "on");
    run(&rig, &ALL, &reader(&rig), later());
    std::fs::write(rig.state.join("gate/held.tsv"), "held 1\n").unwrap();
    assert_eq!(run(&rig, &ALL, &reader(&rig), later()), report(1, 2, 0, 0, ""));
    assert_eq!(gate_file(&rig, "held.tsv"), listed);
    // taken out of the list and of the record, the picture is read again
    let record = gate_file(&rig, "verdicts.tsv");
    let without: String = record.lines().filter(|line| !line.starts_with(&sha256_hex(&b))).map(|line| format!("{line}\n")).collect();
    assert_ne!(without, record);
    std::fs::write(rig.state.join("gate/verdicts.tsv"), without).unwrap();
    std::fs::write(rig.state.join("gate/held.tsv"), "held 1\n").unwrap();
    picture(&rig, B, Some(PLAIN));
    assert_eq!(run(&rig, &ALL, &reader(&rig), later()), report(2, 1, 0, 1, ""));
    assert_eq!(gate_file(&rig, "held.tsv"), "held 1\n");
    // a line is never taken out and its reason never changed: the list gives another reason than the record, and
    // names a hash that is no picture of this run
    let kept = {
        let mut lines = [format!("{}\tcode\n", sha256_hex(&b)), format!("{}\ta secret\n", sha256_hex(b"a picture that is gone"))];
        lines.sort();
        format!("held 1\n{}", lines.concat())
    };
    let rig = new_rig();
    three(&rig);
    switches(&rig, "on", "on");
    run(&rig, &ALL, &reader(&rig), later());
    std::fs::write(rig.state.join("gate/held.tsv"), &kept).unwrap();
    run(&rig, &ALL, &reader(&rig), later());
    assert_eq!(gate_file(&rig, "held.tsv"), kept);
    assert_eq!(files(&rig).1, skipped(&[(B, "code"), (C, "too few words")]));
    // a list that cannot be read: no picture is judged and none is shown, though a clear picture has a yes; the
    // record, the waiting list, the page and the file itself are left as they are
    answer(&rig, &[(&a, "yes")]);
    assert_eq!(run(&rig, &ALL, &reader(&rig), later()), looked(1, 2, 0, 0, "", (1, 1, 0, 0), ""));
    let left = ["verdicts.tsv", "wait.tsv", "look.html"].map(|name| gate_file(&rig, name));
    std::fs::write(rig.state.join("gate/held.tsv"), "held 1\nnot a line\n").unwrap();
    let no_list = "the held list could not be read";
    let said = format!("captions: 0 pictures released; verdicts by rules {}: 0 clear, 0 held, 3 with no verdict (0 read; 3 {no_list}); gate/held.tsv cannot be read: nothing is released; {TAIL}", gate::RULES);
    let before = runs(&rig).1.len();
    assert_eq!(run(&rig, &ALL, &other, later()), said, "also under another stamp, where the list alone would hold a picture");
    assert_eq!(runs(&rig).1.len(), before, "no picture is read");
    assert_eq!(gate_file(&rig, "released.tsv"), alone);
    assert_eq!(gate_file(&rig, "held.tsv"), "held 1\nnot a line\n");
    assert_eq!(files(&rig), (String::new(), skipped(&[(A, no_list), (B, no_list), (C, no_list)]), left[0].clone()));
    assert_eq!(["wait.tsv", "look.html"].map(|name| gate_file(&rig, name)), [left[1].clone(), left[2].clone()]);
    assert_eq!(look::page_now(&rig.state).err(), Some(look::NO_HELD_LIST));
    // a reader that says no version, and ocr off: the line says that the list cannot be read
    let silent = program(&rig, "silent", "case \"$1\" in --version) ;; *) cat \"$1.says\";; esac");
    assert!(run(&rig, &ALL, &silent, later()).ends_with(&format!("; gate/held.tsv cannot be read: nothing is released; {TAIL}")));
    ocr(&rig, "off");
    assert!(run(&rig, &ALL, &reader(&rig), later()).ends_with(&format!("; gate/held.tsv cannot be read: nothing is released; {TAIL}")));
    // and both leave a list as it is: one a rewrite would change (no line end at its end)
    std::fs::write(rig.state.join("gate/held.tsv"), listed.trim_end()).unwrap();
    run(&rig, &ALL, &reader(&rig), later());
    ocr(&rig, "on");
    run(&rig, &ALL, &silent, later());
    assert_eq!(gate_file(&rig, "held.tsv"), listed.trim_end());
    // the held list is written before anything else of a run's end: a run that cannot write its lists or its record has written it
    for stuck in ["skip.txt", "verdicts.tsv"] {
        let rig = new_rig();
        three(&rig);
        std::fs::create_dir_all(rig.state.join("gate").join(stuck)).unwrap();
        assert!(gate_lists(&Vault::open(&rig.vault).unwrap(), &rig.state, &pictures, &reader(&rig), later()).is_err());
        assert_eq!(gate_file(&rig, "held.tsv"), listed, "{stuck}");
    }
}

const WORDS: &str = "MARKWORD notes from the front desk\non a quiet day";
const OTHER: &str = "Sign in to the desk OTHERMARK\nPassword\nRemember me on this device";

/// The three switches that keep a clear picture's words (27 §7.5), or the first two alone.
fn notes(rig: &Rig, picture_notes: bool) {
    let mut all = json!({"captions": "on", "ocr": "on"});
    if picture_notes {
        all["picture_notes"] = json!("on");
    }
    std::fs::write(rig.state.join("switches.json"), all.to_string()).unwrap();
}

/// GT-37's pictures: a clear one whose text holds MARKWORD, a password field whose text holds OTHERMARK, two words.
fn marked(rig: &Rig) -> [Vec<u8>; 3] {
    [picture(rig, A, Some(WORDS)), picture(rig, B, Some(OTHER)), picture(rig, C, Some(FEW))]
}

fn words_file(rig: &Rig) -> PathBuf {
    rig.state.join(picture_words::FILE)
}

/// The kept words as the file holds them.
fn kept(rig: &Rig) -> Kept {
    Kept::read(&std::fs::read_to_string(words_file(rig)).unwrap()).unwrap()
}

fn one(stamp: &str, bytes: &[u8], text: &str) -> Kept {
    Kept { stamp: stamp.into(), words: [(sha256_hex(bytes), text.to_string())].into() }
}

fn none(stamp: &str) -> Kept {
    Kept { stamp: stamp.into(), words: Default::default() }
}

/// Every file under a folder, with its bytes.
fn all_files(dir: &std::path::Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = vec![];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { out.extend(all_files(&path)) } else { out.push((path.clone(), std::fs::read(&path).unwrap())) }
    }
    out
}

/// The line of a run with no answer of the owner's that wrote the kept words of `n` pictures.
/// `left` clear pictures have none yet.
fn with_words(clear: usize, held: usize, none: usize, read: usize, why: &str, n: usize, left: usize) -> String {
    looked(clear, held, none, read, why, (0, 0, clear, 0), &kept_words(n, left))
}

fn kept_words(n: usize, left: usize) -> String {
    format!("; words of {n} pictures kept, {left} not read yet")
}

#[test]
fn gate_gt_37() {
    const ALL: [&str; 3] = [A, B, C];
    let rig = new_rig();
    let [a, _, _] = marked(&rig);
    let reader = reader(&rig);
    notes(&rig, true);
    let line = run(&rig, &ALL, &reader, later());
    assert_eq!(line, with_words(1, 2, 0, 3, "", 1, 0));
    assert_eq!(kept(&rig), one(&stamp("eng"), &a, WORDS));
    assert_eq!(std::fs::metadata(words_file(&rig)).unwrap().permissions().mode() & 0o777, 0o600);
    // no word of the held picture in any file; the clear one's in the kept file alone; none in the line
    for (path, bytes) in all_files(&rig.state) {
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("OTHERMARK"), "{}", path.display());
        assert_eq!(text.contains("MARKWORD"), path == words_file(&rig), "{}", path.display());
    }
    assert!(!line.contains("MARK"));
    let first = std::fs::read(words_file(&rig)).unwrap();
    let lists = files(&rig);
    // a second run reads nothing and leaves the file byte for byte
    assert_eq!(run(&rig, &ALL, &reader, later()), with_words(1, 2, 0, 0, "", 1, 0));
    assert_eq!((std::fs::read(words_file(&rig)).unwrap(), runs(&rig).1.len()), (first.clone(), 3));
    // the file gone: the clear picture is read again, the held ones are not
    std::fs::remove_file(words_file(&rig)).unwrap();
    assert_eq!(run(&rig, &ALL, &reader, later()), with_words(1, 2, 0, 1, "", 1, 0));
    assert!(runs(&rig).1.len() == 4 && runs(&rig).1[3].contains("a.png"), "{:?}", runs(&rig).1);
    assert_eq!(std::fs::read(words_file(&rig)).unwrap(), first);
    // the file gone and no time to read: the verdicts stand, and no word is kept
    std::fs::remove_file(words_file(&rig)).unwrap();
    assert_eq!(run(&rig, &ALL, &reader, SystemTime::UNIX_EPOCH), with_words(1, 2, 0, 0, "", 0, 1));
    assert_eq!((kept(&rig), files(&rig), runs(&rig).1.len()), (none(&stamp("eng")), lists.clone(), 4));
    // a reader that fails on it: the same
    std::fs::remove_file(rig.vault.join(format!("{A}.says"))).unwrap();
    assert_eq!(run(&rig, &ALL, &reader, later()), with_words(1, 2, 0, 0, "", 0, 1));
    assert_eq!((kept(&rig), files(&rig), runs(&rig).1.len()), (none(&stamp("eng")), lists.clone(), 5));
    std::fs::write(rig.vault.join(format!("{A}.says")), WORDS).unwrap();
    assert_eq!(run(&rig, &ALL, &reader, later()), with_words(1, 2, 0, 1, "", 1, 0));
    assert_eq!(std::fs::read(words_file(&rig)).unwrap(), first);
    // the record gone, and a reading that now holds the picture: the words that were kept for it leave the file,
    // also in a run that could not judge every picture
    std::fs::remove_file(rig.state.join("gate/verdicts.tsv")).unwrap();
    std::fs::write(rig.vault.join(format!("{A}.says")), FEW).unwrap();
    assert_eq!(run(&rig, &[A, B, C, "Pics/gone.png"], &reader, later()), with_words(0, 3, 1, 2, &format!("; 1 {}", gate::UNREADABLE), 0, 0));
    assert_eq!(kept(&rig), none(&stamp("eng")));
    std::fs::remove_file(rig.state.join("gate/verdicts.tsv")).unwrap();
    std::fs::write(rig.vault.join(format!("{A}.says")), WORDS).unwrap();
    assert_eq!(run(&rig, &ALL, &reader, later()), with_words(1, 2, 0, 2, "", 1, 0));
    assert_eq!(std::fs::read(words_file(&rig)).unwrap(), first);

    // another stamp, a run that ends with an error after its first writes: that stamp and no word
    let german = Reader { langs: "eng+deu".into(), ..reader.clone() };
    let pictures: Vec<String> = ALL.iter().map(|rel| rel.to_string()).collect();
    let v = Vault::open(&rig.vault).unwrap();
    std::fs::create_dir(rig.state.join("gate/held.tmp")).unwrap();
    gate_lists(&v, &rig.state, &pictures, &german, later()).unwrap_err();
    assert_eq!(kept(&rig), none(&stamp("eng+deu")));
    assert_eq!(files(&rig).2.lines().next(), Some(stamp("eng").as_str()), "the record is still the first stamp's");
    std::fs::remove_dir(rig.state.join("gate/held.tmp")).unwrap();
    // a finished one holds the text again
    assert_eq!(run(&rig, &ALL, &german, later()), with_words(1, 2, 0, 2, "", 1, 0));
    assert_eq!(kept(&rig), one(&stamp("eng+deu"), &a, WORDS));
    let second = std::fs::read(words_file(&rig)).unwrap();
    // a reader that says no version judges nothing and leaves the file as it was
    let mute = program(&rig, "mute", "exit 1");
    assert_eq!(run(&rig, &ALL, &mute, later()), unjudged(3, &format!("; 3 {NOT_STARTED}")));
    assert_eq!(std::fs::read(words_file(&rig)).unwrap(), second);
    // a held list that cannot be read: the same, under the file's stamp and under another
    std::fs::write(rig.state.join("gate/held.tsv"), "no list\n").unwrap();
    for reader in [&german, &reader] {
        run(&rig, &ALL, reader, later());
        assert_eq!(std::fs::read(words_file(&rig)).unwrap(), second);
    }
    std::fs::write(rig.state.join("gate/held.tsv"), gate::held_text(&[(sha256_hex(&std::fs::read(rig.vault.join(B)).unwrap()), gate::Reason::PasswordField)].into())).unwrap();

    // the switch off: an existing file is left as it is, no picture the record names is read, and none is made
    notes(&rig, false);
    let read_so_far = runs(&rig).1.len();
    assert_eq!(run(&rig, &ALL, &german, later()), report(1, 2, 0, 0, ""));
    assert_eq!((std::fs::read(words_file(&rig)).unwrap(), runs(&rig).1.len()), (second.clone(), read_so_far));
    // captions off, the other two on: the same
    std::fs::write(rig.state.join("switches.json"), json!({"captions": "off", "ocr": "on", "picture_notes": "on"}).to_string()).unwrap();
    assert_eq!(run(&rig, &ALL, &german, later()), report(1, 2, 0, 0, ""));
    assert_eq!((std::fs::read(words_file(&rig)).unwrap(), runs(&rig).1.len()), (second.clone(), read_so_far));
    std::fs::remove_file(words_file(&rig)).unwrap();
    for picture_notes in [false, true] {
        std::fs::write(rig.state.join("switches.json"), json!({"captions": if picture_notes { "off" } else { "on" }, "ocr": "on", "picture_notes": if picture_notes { "on" } else { "off" }}).to_string()).unwrap();
        assert_eq!(run(&rig, &ALL, &german, later()), report(1, 2, 0, 0, ""));
        assert!(!words_file(&rig).exists() && runs(&rig).1.len() == read_so_far);
    }

    // on again. The first picture gone from the vault but still named to the run: its words stay
    notes(&rig, true);
    run(&rig, &ALL, &german, later());
    assert_eq!(kept(&rig), one(&stamp("eng+deu"), &a, WORDS));
    std::fs::remove_file(rig.vault.join(A)).unwrap();
    assert_eq!(run(&rig, &ALL, &german, later()), with_words(0, 2, 1, 0, &format!("; 1 {}", gate::UNREADABLE), 1, 0));
    assert_eq!(kept(&rig), one(&stamp("eng+deu"), &a, WORDS));
    // and the held list names it by hand, while it cannot be hashed: its words leave the file all the same
    let held = [(sha256_hex(&a), gate::Reason::Code), (sha256_hex(&std::fs::read(rig.vault.join(B)).unwrap()), gate::Reason::PasswordField)];
    std::fs::write(rig.state.join("gate/held.tsv"), gate::held_text(&held.into())).unwrap();
    assert_eq!(run(&rig, &ALL, &german, later()), with_words(0, 2, 1, 0, &format!("; 1 {}", gate::UNREADABLE), 0, 0));
    assert_eq!(kept(&rig), none(&stamp("eng+deu")));

    // two clear pictures. The held list names one by hand: it has no words
    const D: &str = "Pics/d.png";
    const MORE: &str = "MARKWORD more notes from the front desk\non a busy day";
    let rig = new_rig();
    let [a, _, _] = marked(&rig);
    let d = picture(&rig, D, Some(MORE));
    let reader = self::reader(&rig);
    notes(&rig, true);
    assert_eq!(run(&rig, &[A, B, C, D], &reader, later()), with_words(2, 2, 0, 4, "", 2, 0));
    let both = Kept { stamp: stamp("eng"), words: [(sha256_hex(&a), WORDS.to_string()), (sha256_hex(&d), MORE.to_string())].into() };
    assert_eq!(kept(&rig), both);
    // a picture that is not downloaded tonight cannot be hashed: every kept word stays, whichever picture's it is
    faults::arm("dataless", Fault::Os(0), 1);
    assert_eq!(run(&rig, &[A, B, C, D], &reader, later()), with_words(1, 2, 1, 0, "; 1 not downloaded to this Mac", 2, 0));
    assert_eq!(kept(&rig), both);
    std::fs::write(rig.state.join("gate/held.tsv"), gate::held_text(&[(sha256_hex(&d), gate::Reason::Code)].into())).unwrap();
    assert_eq!(run(&rig, &[A, B, C, D], &reader, later()), with_words(1, 3, 0, 0, "", 1, 0));
    assert_eq!(kept(&rig), one(&stamp("eng"), &a, WORDS));
    // the other gone from the vault and no longer named: every picture whose path the lists can hold came to a
    // verdict, and its words leave the file
    std::fs::remove_file(rig.vault.join(A)).unwrap();
    let line = run(&rig, &[B, C, D, "Pics/x\ty.png"], &reader, later());
    assert_eq!(line, with_words(0, 3, 1, 0, "; 1 a line end or a tab in its path", 0, 0));
    assert_eq!(kept(&rig), none(&stamp("eng")));

    // a released picture whose second reading holds it leaves the released list before any write that can end the
    // run; the kept words are written before the lists and the record
    let rig = new_rig();
    let [a, _, _] = marked(&rig);
    let reader = self::reader(&rig);
    let v = Vault::open(&rig.vault).unwrap();
    notes(&rig, true);
    run(&rig, &ALL, &reader, later());
    answer(&rig, &[(&a, "yes")]);
    assert_eq!(run(&rig, &ALL, &reader, later()), looked(1, 2, 0, 0, "", (1, 1, 0, 0), &kept_words(1, 0)));
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n{}\n", gate::rules(), sha256_hex(&a)));
    let record = files(&rig).2;
    std::fs::remove_file(words_file(&rig)).unwrap();
    std::fs::write(rig.vault.join(format!("{A}.says")), FIELD).unwrap();
    std::fs::create_dir(rig.state.join("gate/skip.tmp")).unwrap();
    gate_lists(&v, &rig.state, &pictures, &reader, later()).unwrap_err();
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n", gate::rules()));
    assert!(gate_file(&rig, "held.tsv").contains(&format!("{}\ta password field\n", sha256_hex(&a))));
    assert_eq!(kept(&rig), none(&stamp("eng")), "written before the lists");
    assert_eq!(files(&rig).2, record, "and before the record, which this run did not come to write");
    std::fs::remove_dir(rig.state.join("gate/skip.tmp")).unwrap();
    assert_eq!(run(&rig, &ALL, &reader, later()), looked(0, 3, 0, 0, "", (0, 0, 0, 0), &kept_words(0, 0)));
    assert_eq!(files(&rig).1, skipped(&[(A, "a password field"), (B, "a password field"), (C, "too few words")]));

    // bytes that change while a clear picture is read again: that path has no verdict tonight, and no words are
    // kept under either hash
    let swapping = |rig: &Rig| program(rig, "swaps", &format!("case \"$1\" in --version) echo '{VERSION}';; *a.png) printf 'GIF89a another shot' > \"$1\"; echo '{WORDS}';; *) cat \"$1.says\";; esac"));
    let rig = new_rig();
    marked(&rig);
    notes(&rig, true);
    run(&rig, &ALL, &self::reader(&rig), later());
    std::fs::remove_file(words_file(&rig)).unwrap();
    assert_eq!(run(&rig, &ALL, &swapping(&rig), later()), with_words(0, 2, 1, 1, "; 1 changed while it was read", 0, 0));
    assert_eq!((kept(&rig), files(&rig).2.lines().count()), (none(&stamp("eng")), 4));
    // and while it is read for the first time
    let rig = new_rig();
    marked(&rig);
    notes(&rig, true);
    assert_eq!(run(&rig, &ALL, &swapping(&rig), later()), with_words(0, 2, 1, 3, "; 1 changed while it was read", 0, 0));
    assert_eq!((kept(&rig), files(&rig).2.lines().count()), (none(&stamp("eng")), 3));

    // a second reading that the stop ends, and a reader that is gone once it has said its version: the verdicts
    // stand, the lists and the record are what they were, and no word is kept
    let rig = new_rig();
    let [a, _, _] = marked(&rig);
    let reader = self::reader(&rig);
    notes(&rig, true);
    run(&rig, &ALL, &reader, later());
    let lists = files(&rig);
    std::fs::remove_file(words_file(&rig)).unwrap();
    let slow = program(&rig, "slow", &format!("case \"$1\" in --version) echo '{VERSION}';; *) sleep 5;; esac"));
    assert_eq!(run(&rig, &ALL, &slow, SystemTime::now() + Duration::from_secs(1)), with_words(1, 2, 0, 0, "", 0, 1));
    assert_eq!((kept(&rig), files(&rig)), (none(&stamp("eng")), lists.clone()));
    let leaves = program(&rig, "leaves", &format!("case \"$1\" in --version) echo '{VERSION}'; unlink \"$0\";; *) cat \"$1.says\";; esac"));
    assert_eq!(run(&rig, &ALL, &leaves, later()), with_words(1, 2, 0, 0, "", 0, 1));
    assert_eq!((kept(&rig), files(&rig)), (none(&stamp("eng")), lists.clone()));
    // a picture the owner kept back is not read again and has no words kept, though the run could read it
    answer(&rig, &[(&a, "no")]);
    let started = runs(&rig).1.len();
    assert_eq!(run(&rig, &ALL, &reader, later()), looked(1, 2, 0, 0, "", (0, 0, 0, 1), &kept_words(0, 0)));
    assert_eq!((kept(&rig), runs(&rig).1.len()), (none(&stamp("eng")), started));
    // and words that were kept for it before his no leave the file
    std::fs::remove_file(rig.state.join("gate/looks.tsv")).unwrap();
    assert_eq!(run(&rig, &ALL, &reader, later()), with_words(1, 2, 0, 1, "", 1, 0));
    answer(&rig, &[(&a, "no")]);
    assert_eq!(run(&rig, &ALL, &reader, later()), looked(1, 2, 0, 0, "", (0, 0, 0, 1), &kept_words(0, 0)));
    assert_eq!(kept(&rig), none(&stamp("eng")));
}

#[test]
fn gate_gt_41() {
    // 27 §7.4: a no written by hand while the pictures are read holds in this run already
    let rig = new_rig();
    let a = picture(&rig, A, Some(PLAIN));
    switches(&rig, "on", "on");
    run(&rig, &[A], &reader(&rig), later());
    answer(&rig, &[(&a, "yes")]);
    picture(&rig, D, Some("Tide table for the harbour this week"));
    let does = format!("case \"$1\" in --version) echo '{VERSION}';; *) printf '{}\\tno\\n' >> '{}'; cat \"$1.says\";; esac", sha256_hex(&a), rig.state.join("gate/looks.tsv").display());
    run(&rig, &[A, D], &program(&rig, "late", &does), later());
    assert!(gate_file(&rig, "looks.tsv").ends_with("\tno\n"), "the no was not written while the reader worked");
    assert_eq!(gate_file(&rig, "released.tsv"), format!("{}\n", gate::rules()));
}
