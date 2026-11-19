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
    let st = tempfile::tempdir().unwrap();
    let line = enigma_mcp::stages::gate_lists(st.path(), &["files/a.png".into(), "files/b.jpg".into()]).unwrap();
    assert!(line.starts_with("captions: 0 pictures cleared, 2 held (no text reader on this Mac)"), "{line}");
    let skip = std::fs::read_to_string(st.path().join("gate/skip.txt")).unwrap();
    assert_eq!(skip.lines().count(), 2);
}

#[test]
fn stages_sg_05() {
    let d = tempfile::tempdir().unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night")).args(["stages", d.path().to_str().unwrap()]).env_remove("ENIGMA_VAULT_PATH").output().unwrap();
    assert_eq!(o.status.code(), Some(2));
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
