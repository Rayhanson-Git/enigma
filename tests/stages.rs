//! acceptance/stages.yaml
mod common;
use common::{vault_with, write_file};
use enigma_mcp::error::Result;
use enigma_mcp::extractor::Extract;
use enigma_mcp::graph::{Entity, Extraction};
use enigma_mcp::vault::Vault;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

struct Inventor {
    calls: AtomicUsize,
    per_pack: usize,
}

impl Extract for Inventor {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn extract(&self, _path: &str, _content: &str) -> Result<Extraction> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        let entities = (0..self.per_pack).map(|i| Entity { name: format!("Thing {n} {i}"), ty: "topic".into(), aliases: vec![], summary: String::new() }).collect();
        Ok(Extraction { entities, relations: vec![] })
    }
}

fn later() -> SystemTime {
    SystemTime::now() + Duration::from_secs(60)
}

fn setup(snapshot: bool) -> (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir) {
    let d = vault_with(&[("A.md", "# A\n\nalpha\n"), ("B.md", "# B\n\nbeta\n")]);
    let st = tempfile::tempdir().unwrap();
    let snap = tempfile::tempdir().unwrap();
    let mut sw = json!({"reread": "on", "seal": "on", "extractor_lane": "claude"});
    if snapshot {
        sw["reread_snapshot"] = json!(snap.path());
    }
    std::fs::write(st.path().join("switches.json"), sw.to_string()).unwrap();
    (d, st, snap)
}

#[test]
fn stages_sg_01() {
    let (d, st, _snap) = setup(false);
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let e = enigma_mcp::stages::reread(&Vault::open(d.path()).unwrap(), st.path(), &ex, later(), &common::now()).unwrap_err();
    assert!(e.msg.contains("reread_snapshot"), "{}", e.msg);
    assert_eq!(ex.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn stages_sg_02() {
    let (d, st, _snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let line = enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    assert!(line.starts_with("re-read: 2 packs this run, 0 of 2 left"), "{line}");
    assert_eq!(std::fs::read_dir(st.path().join("reread/replies")).unwrap().count(), 2);
    assert!(d.path().join("Claude/Graph/Topics/Thing 0 0.md").is_file());
    let line = enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    assert!(line.starts_with("re-read: 0 packs this run, 0 of 2 left"), "{line}");
    assert_eq!(ex.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn stages_sg_03() {
    let (d, st, _snap) = setup(true);
    for n in ["One", "Two"] {
        write_file(d.path(), &format!("Claude/Graph/Topics/{n}.md"), &format!("---\nentity: topic\n---\n# {n}\n"));
    }
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 5 };
    let line = enigma_mcp::stages::reread(&Vault::open(d.path()).unwrap(), st.path(), &ex, later(), &common::now()).unwrap();
    assert!(line.contains("re-read held: entities grew past 130%"), "{line}");
    assert_eq!(ex.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn stages_sg_04() {
    let (d, st) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let reader = enigma_mcp::picture_text::Reader { program: "no reader is started with ocr off".into(), langs: "eng".into() };
    // a released list another program wrote (27 §7.3)
    let released = st.path().join("gate").join("released.tsv");
    std::fs::create_dir_all(st.path().join("gate")).unwrap();
    std::fs::write(&released, format!("{}\n{}\n", enigma_mcp::gate::rules(), enigma_mcp::store::sha256_hex(b"a picture"))).unwrap();
    let line = enigma_mcp::stages::gate_lists(&Vault::open(d.path()).unwrap(), st.path(), &["files/a.png".into(), "files/b.jpg".into()], &reader, later()).unwrap();
    assert!(line.starts_with("captions: 0 pictures released, 2 held (no text reader on this Mac)"), "{line}");
    let skip = std::fs::read_to_string(st.path().join("gate/skip.txt")).unwrap();
    assert_eq!(skip, "files/a.png\tno text reader on this Mac\nfiles/b.jpg\tno text reader on this Mac\n");
    assert_eq!(std::fs::read_to_string(&released).unwrap(), format!("{}\n", enigma_mcp::gate::rules()));
}

#[test]
fn stages_sg_05() {
    let d = tempfile::tempdir().unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night")).args(["stages", d.path().to_str().unwrap()]).env_remove("ENIGMA_VAULT_PATH").output().unwrap();
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn stages_sg_15() {
    // 27 §6: a free stages.lock lets the stages run on every system, and only a held one ends the run with code 3.
    // On Windows the lock file was opened for appending only, which cannot be locked there, so every run took the
    // lock for held and did nothing.
    let d = vault_with(&[("A.md", "# A\n\nalpha\n")]);
    let st = tempfile::tempdir().unwrap();
    let run = || {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
        for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
            cmd.env_remove(name);
        }
        let o = cmd.args(["stages", d.path().to_str().unwrap(), "--state-dir", st.path().to_str().unwrap(), "--attended", "--minutes", "1"]).stdin(std::process::Stdio::null()).output().unwrap();
        (o.status.code(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    let (code, out) = run();
    assert_eq!(code, Some(0), "{out}");
    let held = std::fs::OpenOptions::new().read(true).append(true).create(true).open(st.path().join("stages.lock")).unwrap();
    held.lock().unwrap();
    let (code, out) = run();
    assert_eq!(code, Some(3), "{out}");
    assert!(out.contains("stages: another night or manual run is working; nothing done"), "{out}");
}

#[test]
fn stages_sg_06_and_07() {
    let (d, st, snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    std::fs::write(st.path().join("switches.json"), json!({"reread": "on", "reread_snapshot": snap.path()}).to_string()).unwrap();
    let e = enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap_err();
    assert!(e.msg.contains("seal"), "{}", e.msg);
    std::fs::write(st.path().join("switches.json"), json!({"reread": "on", "seal": "on", "extractor_lane": "claude", "reread_snapshot": snap.path()}).to_string()).unwrap();
    let _held = enigma_mcp::lock::acquire(st.path()).unwrap();
    assert!(enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).is_err());
    assert_eq!(ex.calls.load(Ordering::SeqCst), 0);
}

struct Refused;
impl Extract for Refused {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn extract(&self, _path: &str, _content: &str) -> Result<Extraction> {
        Err(enigma_mcp::error::Error::new(enigma_mcp::error::Kind::CapReached, "cap reached: 4 of 4 calls today".to_string()))
    }
}

#[test]
fn stages_sg_08_and_09() {
    let (d, st, snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let mut sw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(st.path().join("switches.json")).unwrap()).unwrap();
    sw["daily_calls"] = json!("4");
    std::fs::write(st.path().join("switches.json"), sw.to_string()).unwrap();
    // two calls already spent today by other stages or runs
    enigma_mcp::lanes::reserve(st.path(), "claude").unwrap();
    enigma_mcp::lanes::reserve(st.path(), "claude").unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let line = enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    assert!(line.contains("re-read paused: half of today's 4 calls are left for the other stages"), "{line}");
    assert_eq!(ex.calls.load(Ordering::SeqCst), 0);
    // a refused call is not counted as made
    let (d, st, _snap2) = setup(true);
    let _ = snap;
    let line = enigma_mcp::stages::reread(&Vault::open(d.path()).unwrap(), st.path(), &Refused, later(), &common::now()).unwrap();
    assert!(line.starts_with("re-read: 0 packs this run"), "{line}");
}

/// Replies of an entity type the graph has no folder for, so applying them fails; the first `good` calls are fine.
struct Unappliable {
    calls: AtomicUsize,
    good: usize,
    state: std::path::PathBuf,
    saved_at_second: AtomicUsize,
}

impl Extract for Unappliable {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn extract(&self, _path: &str, _content: &str) -> Result<Extraction> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        if n == 1 {
            let st: serde_json::Value = std::fs::read(self.state.join("reread/state.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            self.saved_at_second.store(st["done"].as_array().map_or(0, Vec::len), Ordering::SeqCst);
        }
        let ty = if n < self.good { "topic" } else { "planet" };
        Ok(Extraction { entities: vec![Entity { name: format!("Thing {n}"), ty: ty.into(), aliases: vec![], summary: String::new() }], relations: vec![] })
    }
}

#[test]
fn stages_sg_10() {
    let (d, st, _snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let ex = Unappliable { calls: AtomicUsize::new(0), good: 1, state: st.path().to_path_buf(), saved_at_second: AtomicUsize::new(0) };
    let line = enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    assert!(line.starts_with("re-read: 2 packs this run, 1 of 2 left"), "{line}");
    assert!(line.contains("(a reply was not applied, its pack comes back next night: "), "{line}");
    assert_eq!(ex.saved_at_second.load(Ordering::SeqCst), 1, "the first pack was saved as done before the next call");
    let again = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let line = enigma_mcp::stages::reread(&v, st.path(), &again, later(), &common::now()).unwrap();
    assert!(line.starts_with("re-read: 1 packs this run, 0 of 2 left"), "{line}");
    assert_eq!(again.calls.load(Ordering::SeqCst), 1, "only the pack that was not applied is read again");
}

#[test]
fn stages_sg_11() {
    let (d, st, _snap) = setup(true);
    write_file(d.path(), "C.md", "# C\n\ngamma\n");
    let ex = Unappliable { calls: AtomicUsize::new(0), good: 0, state: st.path().to_path_buf(), saved_at_second: AtomicUsize::new(0) };
    let line = enigma_mcp::stages::reread(&Vault::open(d.path()).unwrap(), st.path(), &ex, later(), &common::now()).unwrap();
    assert!(line.contains("(re-read stopped: "), "{line}");
    assert_eq!(ex.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn stages_sg_12() {
    // CR118: an extractor built while the seal was off stays unsealed, whatever the switch file says later.
    // The vault has no pack, so no call could be made either way.
    let d = vault_with(&[]);
    let st = tempfile::tempdir().unwrap();
    let snap = tempfile::tempdir().unwrap();
    let write = |seal: &str| {
        let sw = json!({"reread": "on", "seal": seal, "extractor_lane": "claude", "reread_snapshot": snap.path()});
        std::fs::write(st.path().join("switches.json"), sw.to_string()).unwrap();
    };
    write("off");
    let ex = enigma_mcp::lanes::extractor(None, st.path()).unwrap();
    let cli = enigma_mcp::extractor::Cli::for_lane("claude", st.path()).unwrap();
    assert!(!ex.sealed());
    write("on");
    let v = Vault::open(d.path()).unwrap();
    let e = enigma_mcp::stages::reread(&v, st.path(), ex.as_ref(), later(), &common::now()).unwrap_err();
    assert!(e.msg.contains("the re-read needs the seal on"), "{}", e.msg);
    let e = enigma_mcp::keys::stage(&v, st.path(), "m", &cli, later()).unwrap_err();
    assert_eq!(e.msg, "the keys stage needs the seal on");
    let e = enigma_mcp::focus::refresh(&v, st.path(), &cli, &common::now()).unwrap_err();
    assert_eq!(e.msg, "the profile refresh needs the seal on");
    assert!(enigma_mcp::lanes::extractor(None, st.path()).unwrap().sealed(), "built anew under the seal: sealed");
}

#[test]
fn stages_sg_13() {
    // CR036: progress that cannot be read is not a new run: nothing is billed again and the file stays
    let (d, st, _snap) = setup(true);
    let file = st.path().join("reread/state.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "{\"entities_at_start\": 10, \"done\": [").unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let e = enigma_mcp::stages::reread(&Vault::open(d.path()).unwrap(), st.path(), &ex, later(), &common::now()).unwrap_err();
    assert!(e.msg.contains("state.json"), "{}", e.msg);
    assert_eq!(ex.calls.load(Ordering::SeqCst), 0);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"entities_at_start\": 10, \"done\": [");
}

struct Garbled;
impl Extract for Garbled {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn extract(&self, _path: &str, _content: &str) -> Result<Extraction> {
        Err(enigma_mcp::error::Error::new(enigma_mcp::error::Kind::ExtractorError, "invalid JSON after retry"))
    }
}

#[test]
fn stages_sg_14() {
    // CR117: calls that finish no pack give no pace
    let (d, st, _snap) = setup(true);
    let line = enigma_mcp::stages::reread(&Vault::open(d.path()).unwrap(), st.path(), &Garbled, later(), &common::now()).unwrap();
    assert!(line.starts_with("re-read: 2 packs this run, 2 of 2 left"), "{line}");
    assert!(line.ends_with("nights needed at this pace: unknown"), "{line}");
}

/// acceptance/gate.yaml GT-38: the words of clear pictures in the stage (27 §7.5), with no picture read, so that it
/// runs on every system.
#[test]
fn gate_gt_38() {
    use enigma_mcp::gate;
    use enigma_mcp::picture_words::{self, Kept};
    use enigma_mcp::store::sha256_hex;
    let (d, st, tools) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let state = st.path();
    let pictures = [("a.png", "bytes of a"), ("b.png", "bytes of b"), ("c.png", "bytes of c")];
    for (name, bytes) in pictures {
        std::fs::write(d.path().join(name), bytes).unwrap();
    }
    let [a, b, c] = pictures.map(|(_, bytes)| sha256_hex(bytes.as_bytes()));
    let gone = sha256_hex(b"bytes of no file");
    // READER says its version and reads no picture: what it is given is no picture by its first bytes
    let program = common::stub_program(tools.path(), "reader", "#!/bin/sh\necho 'reader 9.9'\n", "Write-Output 'reader 9.9'");
    let reader = enigma_mcp::picture_text::Reader { program, langs: "eng".into() };
    let stamp = gate::stamp(&reader, &reader.version(Duration::from_secs(60)).unwrap());
    let file = |name: &str| state.join("gate").join(name);
    let switches = |captions: &str, picture_notes: &str| std::fs::write(state.join("switches.json"), json!({"captions": captions, "ocr": "on", "picture_notes": picture_notes}).to_string()).unwrap();
    let kept = || Kept::read(&std::fs::read_to_string(state.join(picture_words::FILE)).unwrap()).unwrap();
    let words = |stamp: &str, of: &[&String]| Kept { stamp: stamp.into(), words: of.iter().map(|hash| ((*hash).clone(), format!("words of {}", &hash[..8]))).collect() };
    std::fs::create_dir_all(state.join("gate")).unwrap();
    switches("on", "on");
    // a record with three clear hashes, one of no file, and a held one; kept words for all four
    let record = format!("{stamp}\n{a}\tclear\n{b}\ta password field\n{c}\tclear\n{gone}\tclear\n");
    std::fs::write(file("verdicts.tsv"), &record).unwrap();
    picture_words::keep(state, &words(&stamp, &[&a, &b, &c, &gone])).unwrap();
    let v = Vault::open(d.path()).unwrap();
    let names = ["a.png".to_string(), "b.png".to_string(), "c.png".to_string()];
    let run = |names: &[String], reader: &enigma_mcp::picture_text::Reader| enigma_mcp::stages::gate_lists(&v, state, names, reader, later()).unwrap();
    const TAIL: &str = "; nothing is sent before the owner has seen the lists";
    // the held one's words and those of the file that is gone leave the file
    let line = run(&names, &reader);
    assert!(line.contains(": 2 clear, 1 held, 0 with no verdict (0 read); ") && line.ends_with(&format!("; words of 2 pictures kept, 0 not read yet{TAIL}")), "{line}");
    assert_eq!(kept(), words(&stamp, &[&a, &c]));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(state.join(picture_words::FILE)).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // the owner's no: its words leave the file, and it is not counted as still to read
    std::fs::write(file("looks.tsv"), format!("looks 1\n{c}\tno\n")).unwrap();
    assert!(run(&names, &reader).ends_with(&format!(", 1 kept back; words of 1 pictures kept, 0 not read yet{TAIL}")));
    assert_eq!(kept(), words(&stamp, &[&a]));
    std::fs::remove_file(file("looks.tsv")).unwrap();
    // a clear picture with no words that cannot be read again keeps its verdict and is counted
    let line = run(&names, &reader);
    assert!(line.contains(": 2 clear, 1 held, 0 with no verdict (0 read); ") && line.ends_with(&format!("; words of 1 pictures kept, 1 not read yet{TAIL}")), "{line}");
    assert_eq!(kept(), words(&stamp, &[&a]));
    // a run that is given no picture drops nothing
    assert!(run(&[], &reader).ends_with(&format!("; words of 1 pictures kept, 0 not read yet{TAIL}")));
    assert_eq!(kept(), words(&stamp, &[&a]));
    // the kept file cannot be written: the gate's own work goes on, the line says so, and the file is left
    std::fs::create_dir(state.join("picture_words.tmp")).unwrap();
    std::fs::remove_file(file("verdicts.tsv")).unwrap();
    let line = run(&names, &reader);
    assert!(line.ends_with(&format!(" kept back; the kept words could not be written{TAIL}")), "{line}");
    assert_eq!(kept(), words(&stamp, &[&a]));
    assert_eq!(std::fs::read_to_string(file("verdicts.tsv")).unwrap(), format!("{stamp}\n{b}\ta password field\n"), "the record of the run is written");
    // the same at a run's first write under another stamp: the file of the first stamp is left, and no word of it stands
    let german = enigma_mcp::picture_text::Reader { langs: "eng+deu".into(), ..reader.clone() };
    let other = gate::stamp(&german, "reader 9.9");
    let line = run(&names, &german);
    assert!(line.ends_with(&format!(" kept back; the kept words could not be written{TAIL}")), "{line}");
    assert_eq!(kept(), words(&stamp, &[&a]));
    assert!(picture_words::current(state, &enigma_mcp::switches::Switches::load(state)).is_empty());
    std::fs::remove_dir(state.join("picture_words.tmp")).unwrap();
    // under another stamp no word of the stamp before is kept
    std::fs::write(file("verdicts.tsv"), &record).unwrap();
    assert!(run(&names, &german).ends_with(&format!("; words of 0 pictures kept, 0 not read yet{TAIL}")));
    assert_eq!(kept(), words(&other, &[]));
    // answers that cannot be read: a picture the owner kept back could not be told, so no word is kept by this run
    std::fs::write(file("verdicts.tsv"), &record).unwrap();
    picture_words::keep(state, &words(&stamp, &[&a])).unwrap();
    std::fs::write(file("looks.tsv"), "no answers\n").unwrap();
    let line = run(&names, &reader);
    assert!(line.contains("gate/looks.tsv cannot be read") && !line.contains("words of") && !line.contains("kept words"), "{line}");
    assert_eq!(kept(), words(&stamp, &[&a]));
    std::fs::remove_file(file("looks.tsv")).unwrap();
    // with the switch off, or captions off, the stage leaves the file as it is
    std::fs::write(file("verdicts.tsv"), &record).unwrap();
    picture_words::keep(state, &words(&stamp, &[&a, &b, &c, &gone])).unwrap();
    for (captions, picture_notes) in [("on", "off"), ("off", "on")] {
        switches(captions, picture_notes);
        assert!(run(&names, &reader).ends_with(&format!(" kept back{TAIL}")));
        assert_eq!(kept(), words(&stamp, &[&a, &b, &c, &gone]));
    }
}

/// acceptance/gate.yaml GT-34: the held list in the stage, with no picture read, so that it runs on every system.
#[test]
fn gate_gt_34() {
    use enigma_mcp::gate;
    use enigma_mcp::store::sha256_hex;
    let (d, st, tools) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let state = st.path();
    let pictures = [("a.png", "bytes of a"), ("b.png", "bytes of b"), ("c.png", "bytes of c")];
    for (name, bytes) in pictures {
        std::fs::write(d.path().join(name), bytes).unwrap();
    }
    let [a, b, c] = pictures.map(|(_, bytes)| sha256_hex(bytes.as_bytes()));
    // READER says its version and is asked for nothing else: every picture has its verdict in the record
    let program = common::stub_program(tools.path(), "reader", "#!/bin/sh\necho 'reader 9.9'\n", "Write-Output 'reader 9.9'");
    let reader = enigma_mcp::picture_text::Reader { program, langs: "eng".into() };
    let stamp = gate::stamp(&reader, &reader.version(Duration::from_secs(60)).unwrap());
    let file = |name: &str| state.join("gate").join(name);
    let read = |name: &str| std::fs::read_to_string(file(name)).unwrap();
    std::fs::create_dir_all(state.join("gate")).unwrap();
    std::fs::write(state.join("switches.json"), json!({"captions": "on", "ocr": "on"}).to_string()).unwrap();
    // an earlier version's state: a record, no held list; the owner's yes for the first two; a list another program wrote
    std::fs::write(file("verdicts.tsv"), format!("{stamp}\n{a}\tclear\n{b}\ta password field\n{c}\tclear\n")).unwrap();
    std::fs::write(file("looks.tsv"), format!("looks 1\n{a}\tyes\n{b}\tyes\n")).unwrap();
    std::fs::write(file("released.tsv"), format!("{}\n{b}\n", gate::rules())).unwrap();
    let v = Vault::open(d.path()).unwrap();
    let names = ["a.png".to_string(), "b.png".to_string(), "c.png".to_string()];
    let line = enigma_mcp::stages::gate_lists(&v, state, &names, &reader, later()).unwrap();
    assert!(line.starts_with("captions: 1 pictures released; ") && line.contains(": 2 clear, 1 held, 0 with no verdict (0 read); 1 released since the last run, 1 wait for the owner's look, 0 kept back;"), "{line}");
    assert_eq!(read("held.tsv"), format!("held 1\n{b}\ta password field\n"));
    assert_eq!(read("released.tsv"), format!("{}\n{a}\n", gate::rules()));
    // a record that says clear and a yes do not release what the held list names
    std::fs::write(file("verdicts.tsv"), format!("{stamp}\n{a}\tclear\n{b}\tclear\n{c}\tclear\n")).unwrap();
    std::fs::write(file("released.tsv"), format!("{}\n{a}\n{b}\n", gate::rules())).unwrap();
    let line = enigma_mcp::stages::gate_lists(&v, state, &names, &reader, later()).unwrap();
    assert!(line.contains(": 2 clear, 1 held, "), "{line}");
    assert_eq!(read("released.tsv"), format!("{}\n{a}\n", gate::rules()));
    assert!(!read("wait.tsv").contains(&b) && read("skip.txt") == "b.png\ta password field\n");
    // a held list that cannot be read: nothing is judged and nothing is released, and the file is left
    std::fs::write(file("held.tsv"), "held 1\nnot a line\n").unwrap();
    let line = enigma_mcp::stages::gate_lists(&v, state, &names, &reader, later()).unwrap();
    assert!(line.contains("3 with no verdict (0 read; 3 the held list could not be read); gate/held.tsv cannot be read: nothing is released; "), "{line}");
    assert_eq!((read("released.tsv"), read("held.tsv")), (format!("{}\n", gate::rules()), "held 1\nnot a line\n".to_string()));
}

#[test]
fn stages_sg_16() {
    // 27 §6: what the re-read wrote is in the graph cache when it ends
    let (d, st, _snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let db = st.path().join("graph.db");
    enigma_mcp::graph::rebuild(&v, &db).unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    let found = enigma_mcp::graph::Graph::load(&db).unwrap().find("Thing 0 0", None);
    assert_eq!(found.len(), 1, "the cache does not know the new entity: {found:?}");
}

#[test]
fn stages_sg_17() {
    // 27 §6: the re-read reads what the indexer reads: not the ignored folder, not a note that is not on this Mac
    let (d, _st, _snap) = setup(false);
    write_file(d.path(), "copilot/chat.md", "# C\n\nkept home\n");
    let v = Vault::open(d.path()).unwrap();
    let notes = || enigma_mcp::stages::packs(&v).unwrap().into_iter().map(|(_, note, _)| note).collect::<Vec<_>>();
    assert_eq!(notes(), ["A.md", "B.md"]);
    enigma_mcp::faults::arm("dataless", enigma_mcp::faults::Fault::Os(1), 1);
    let left = notes();
    enigma_mcp::faults::reset();
    assert_eq!(left, ["B.md"], "a note that is not on this Mac was read");
}

#[test]
fn stages_sg_18() {
    // 27 §6: a run that is held after it applied a pack leaves a cache that knows that pack too
    let (d, st, _snap) = setup(true);
    for n in ["One", "Two"] {
        write_file(d.path(), &format!("Claude/Graph/Topics/{n}.md"), &format!("---\nentity: topic\n---\n# {n}\n"));
    }
    let v = Vault::open(d.path()).unwrap();
    let db = st.path().join("graph.db");
    enigma_mcp::graph::rebuild(&v, &db).unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 5 };
    let line = enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    assert!(line.contains("re-read held"), "{line}");
    assert_eq!(enigma_mcp::graph::Graph::load(&db).unwrap().find("Thing 0 0", None).len(), 1);
}

#[test]
fn stages_sg_19() {
    // 27 §6: a run killed after its last pack, before the cache was rebuilt: the next one has no pack left and rebuilds it
    let (d, st, _snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let db = st.path().join("graph.db");
    enigma_mcp::graph::rebuild(&v, &db).unwrap();
    let old = std::fs::read(&db).unwrap();
    let run = || enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    run();
    let state = st.path().join("reread/state.json");
    let mut kept: serde_json::Value = serde_json::from_slice(&std::fs::read(&state).unwrap()).unwrap();
    kept["cache_behind"] = json!(true);
    std::fs::write(&state, kept.to_string()).unwrap();
    std::fs::write(&db, old).unwrap();
    run();
    assert_eq!(ex.calls.load(Ordering::SeqCst), 2, "no pack is read twice");
    assert_eq!(enigma_mcp::graph::Graph::load(&db).unwrap().find("Thing 0 0", None).len(), 1);
}

#[cfg(unix)]
#[test]
fn stages_sg_20() {
    // 27 §6: a cache that could be neither rebuilt nor removed stays marked, so the next run makes it good
    use std::os::unix::fs::PermissionsExt;
    let (d, st, _snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let db = st.path().join("graph.db");
    enigma_mcp::graph::rebuild(&v, &db).unwrap();
    let old = std::fs::read(&db).unwrap();
    let run = || enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    run();
    let state = st.path().join("reread/state.json");
    let read = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&state).unwrap()).unwrap();
    let mut kept = read();
    kept["cache_behind"] = json!(true);
    std::fs::write(&state, kept.to_string()).unwrap();
    std::fs::write(&db, old).unwrap();
    let mode = |m| std::fs::set_permissions(st.path(), std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o500);
    run();
    mode(0o700);
    assert_eq!(read()["cache_behind"], true);
    run();
    assert!(read().get("cache_behind").is_none());
    assert_eq!(enigma_mcp::graph::Graph::load(&db).unwrap().find("Thing 0 0", None).len(), 1);
}

#[cfg(unix)]
#[test]
fn stages_sg_21() {
    // 24 §2 rule 1: the night's own program reads with the guards on, so one note it cannot read costs no graph cache
    use std::os::unix::fs::PermissionsExt;
    let (d, st, _snap) = setup(true);
    let v = Vault::open(d.path()).unwrap();
    let ex = Inventor { calls: AtomicUsize::new(0), per_pack: 1 };
    let db = st.path().join("graph.db");
    enigma_mcp::graph::rebuild(&v, &db).unwrap();
    enigma_mcp::stages::reread(&v, st.path(), &ex, later(), &common::now()).unwrap();
    let state = st.path().join("reread/state.json");
    let mut kept: serde_json::Value = serde_json::from_slice(&std::fs::read(&state).unwrap()).unwrap();
    kept["cache_behind"] = json!(true);
    std::fs::write(&state, kept.to_string()).unwrap();
    let switches = st.path().join("switches.json");
    let mut sw: serde_json::Value = serde_json::from_slice(&std::fs::read(&switches).unwrap()).unwrap();
    let claude = common::stub_program(st.path(), "claude", "exit 1", "exit 1");
    sw["claude_bin"] = json!(claude);
    std::fs::write(&switches, sw.to_string()).unwrap();
    write_file(d.path(), "Claude/Graph/Topics/Locked.md", "---\nentity: topic\n---\n# Locked\n");
    let locked = d.path().join("Claude/Graph/Topics/Locked.md");
    let mode = |m| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
        cmd.env_remove(name);
    }
    let o = cmd.args(["stages", d.path().to_str().unwrap(), "--state-dir", st.path().to_str().unwrap(), "--attended"]).stdin(std::process::Stdio::null()).output().unwrap();
    mode(0o600);
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(db.exists(), "the cache was removed: {out}");
    assert_eq!(enigma_mcp::graph::Graph::load(&db).unwrap().find("Thing 0 0", None).len(), 1, "{out}");
    let after: serde_json::Value = serde_json::from_slice(&std::fs::read(&state).unwrap()).unwrap();
    assert!(after.get("cache_behind").is_none(), "{out}");
}
