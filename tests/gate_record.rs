//! acceptance/gate.yaml, GT-11 to GT-17: the gate's reading and its record (27 §7.2); GT-21 and GT-22: what is
//! released (27 §7.3). Made-up pictures, and a stand-in reader that prints what a test wrote beside each picture.
//! Nothing is sent.
#![cfg(unix)]
mod common;
use common::stub_program;
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::picture_text::{self, Reader};
use enigma_mcp::stages::gate_lists;
use enigma_mcp::store::sha256_hex;
use enigma_mcp::switches::Switches;
use enigma_mcp::vault::Vault;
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

fn report(clear: usize, held: usize, none: usize, read: usize, why: &str) -> String {
    format!("captions: 0 pictures released; verdicts by rules {}: {clear} clear, {held} held, {none} with no verdict ({read} read{why}); {TAIL}", gate::RULES)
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
    assert_eq!(names, ["released.tsv", "send.txt", "skip.txt", "verdicts.tsv"]);
    assert_eq!(std::fs::metadata(rig.state.join("gate")).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn gate_gt_13() {
    let rig = new_rig();
    three(&rig);
    let reader = reader(&rig);
    run(&rig, &[A, B, C], &reader, later());
    let first = files(&rig);
    assert_eq!(run(&rig, &[A, B, C], &reader, later()), report(1, 2, 0, 0, ""));
    let (version, pictures) = runs(&rig);
    assert_eq!((version, pictures.len()), (2, 3), "asked its version again, and started for no picture");
    assert_eq!(files(&rig), first);
}

#[test]
fn gate_gt_14() {
    let rig = new_rig();
    let [a, _, _] = three(&rig);
    let reader = reader(&rig);
    run(&rig, &[A, B, C], &reader, later());
    // other languages: another stamp, every picture read again
    let german = Reader { langs: "eng+deu".into(), ..reader.clone() };
    assert_eq!(run(&rig, &[A, B, C], &german, later()), report(1, 2, 0, 3, ""));
    assert_eq!(runs(&rig).1.len(), 6);
    assert!(runs(&rig).1[3..].iter().all(|line| line.contains("[eng+deu]")));
    let record = files(&rig).2;
    assert_eq!(record.lines().next(), Some(stamp("eng+deu").as_str()));
    // a line that is no verdict is no verdict: only that picture is read again
    let broken = record.replace(&format!("{}\tclear", sha256_hex(&a)), &format!("{}\tprobably fine", sha256_hex(&a)));
    assert_ne!(broken, record);
    std::fs::write(rig.state.join("gate/verdicts.tsv"), broken).unwrap();
    assert_eq!(run(&rig, &[A, B, C], &german, later()), report(1, 2, 0, 1, ""));
    assert!(runs(&rig).1.len() == 7 && runs(&rig).1[6].contains("a.png"), "{:?}", runs(&rig).1);
    assert_eq!(files(&rig).2, record);
    // a record that is no text holds nothing
    std::fs::write(rig.state.join("gate/verdicts.tsv"), [0xff, 0xfe, b'\n']).unwrap();
    assert_eq!(run(&rig, &[A, B, C], &german, later()), report(1, 2, 0, 3, ""));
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
        assert_eq!(run(&rig, &[A, B, C], &broken, later()), report(0, 0, 3, 0, "; 3 the text reader could not be started"));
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
