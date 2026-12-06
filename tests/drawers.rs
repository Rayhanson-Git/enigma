//! acceptance/drawers.yaml
mod common;
use common::{bin, write_file};
use enigma_mcp::vault::Vault;
use enigma_mcp::{cleanup, guards, indexer, search};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const T: &str = "---\nentity: topic\n---\n# T\n\n## Mentions\n\n- [[AGENTS|AGENTS]] \u{2014} instructions\n- [[Plain|Plain]] \u{2014} body\n";

fn chat() -> &'static str {
    "# C\n\n### 1. User - 2026-01-01 10:00:00\n\nhi\n\n### 2. Assistant - 2026-01-01 10:00:05\n\nhello\n"
}

fn fixture() -> (tempfile::TempDir, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    for (rel, text) in [
        ("Plain.md", "# Plain\n\nbody\n"),
        ("Chats/C.md", chat()),
        ("Claude/Sessions/S.md", "# S\n\nlog\n"),
        ("Claude/Evals.md", "# Evals\n"),
        ("team/skills/x.md", "# x\n"),
        ("AGENTS.md", "# Agents\n"),
        ("Claude/README.md", "# Readme\n"),
        ("copilot/q.md", "# q\n"),
        ("Claude/Graph/Topics/T.md", T),
        ("pic.png", "png"),
    ] {
        write_file(d.path(), rel, text);
    }
    (d, tempfile::tempdir().unwrap())
}

fn drawers(state: &Path, on: bool) {
    std::fs::write(state.join("switches.json"), json!({"drawers": if on { "on" } else { "off" }}).to_string()).unwrap();
    guards::refresh(state);
}

fn track(state: &Path, notes: &[&str]) {
    let hashes: serde_json::Map<String, Value> = notes.iter().map(|n| (n.to_string(), json!("h"))).collect();
    std::fs::write(state.join("manifest.json"), json!({"hashes": hashes, "failures": {}}).to_string()).unwrap();
}

fn shed(vault: &Path, state: &Path, args: &[&str]) -> (i32, Value) {
    let o = Command::new(bin()).arg("shed").arg(vault).args(args).env("ENIGMA_STATE_DIR", state).env_remove("ENIGMA_VAULT_PATH").output().unwrap();
    (o.status.code().unwrap_or(-1), serde_json::from_slice(&o.stdout).unwrap_or(Value::Null))
}

#[test]
fn drawers_dr_01_and_02() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (d, st) = fixture();
    let v = Vault::open(d.path()).unwrap();
    drawers(st.path(), false);
    let scan = indexer::scan_notes(&v).unwrap();
    assert!(["Claude/Evals.md", "team/skills/x.md", "AGENTS.md"].iter().all(|p| scan.contains_key(*p)));
    drawers(st.path(), true);
    let mut keys: Vec<String> = indexer::scan_notes(&v).unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["Chats/C.md", "Claude/Sessions/S.md", "Plain.md"]);
}

#[test]
fn drawers_dr_03() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (d, st) = fixture();
    track(st.path(), &["AGENTS.md", "Plain.md"]);
    drawers(st.path(), true);
    assert!(cleanup::deleted_notes(&Vault::open(d.path()).unwrap(), st.path()).unwrap().0.is_empty());
}

#[test]
fn drawers_dr_04() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = common::vault_with(&[("AGENTS.md", "zebra stripes\n"), ("Note.md", "zebra stripes\n")]);
    let st = tempfile::tempdir().unwrap();
    let v = Vault::open(d.path()).unwrap();
    let first = |on| {
        drawers(st.path(), on);
        search::hybrid(&v, st.path(), &common::FnEmb(common::keyword_vec), "zebra", None, None, 5).unwrap()[0]["path"].clone()
    };
    assert_eq!(first(true), "Note.md");
    assert_eq!(first(false), "AGENTS.md");
}

#[test]
fn drawers_dr_05() {
    let (d, st) = fixture();
    track(st.path(), &["AGENTS.md", "Plain.md"]);
    let (code, out) = shed(d.path(), st.path(), &[]);
    assert_eq!(code, 0);
    let total: u64 = out["drawers"].as_object().unwrap().values().map(|n| n.as_u64().unwrap()).sum();
    assert_eq!(total, out["files"].as_u64().unwrap());
    assert_eq!(total, 10);
    for k in ["chat", "entity", "session", "instruction", "derived", "media", "note"] {
        assert!(out["drawers"][k].as_u64().unwrap() >= 1, "{k}: {out}");
    }
    assert_eq!(out["reclassified"], json!(["AGENTS.md"]));
}

#[test]
fn drawers_dr_06_to_08() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (d, st) = fixture();
    let v = Vault::open(d.path()).unwrap();
    track(st.path(), &["AGENTS.md", "Plain.md"]);
    enigma_mcp::graph::rebuild(&v, &st.path().join("graph.db")).unwrap();
    let before: Vec<Vec<u8>> = ["manifest.json", "graph.db"].iter().map(|f| std::fs::read(st.path().join(f)).unwrap()).collect();
    let wrong = st.path().join("wrong.txt");
    std::fs::write(&wrong, "Plain.md\n").unwrap();
    let (code, _) = shed(d.path(), st.path(), &["--retract", "--expect", wrong.to_str().unwrap(), "--apply"]);
    assert_eq!(code, 2);
    assert_eq!(std::fs::read_to_string(d.path().join("Claude/Graph/Topics/T.md")).unwrap(), T);
    let right = st.path().join("right.txt");
    std::fs::write(&right, "AGENTS.md\n").unwrap();
    let (code, dry) = shed(d.path(), st.path(), &["--retract", "--expect", right.to_str().unwrap()]);
    assert_eq!((code, &dry["equal"]), (0, &json!(true)), "{dry}");
    assert_eq!(std::fs::read_to_string(d.path().join("Claude/Graph/Topics/T.md")).unwrap(), T, "a dry run changes nothing");
    let (code, out) = shed(d.path(), st.path(), &["--retract", "--expect", right.to_str().unwrap(), "--apply"]);
    assert_eq!(code, 0, "{out}");
    let t = std::fs::read_to_string(d.path().join("Claude/Graph/Topics/T.md")).unwrap();
    assert!(!t.contains("[[AGENTS|") && t.contains("[[Plain|"), "{t}");
    let m: Value = serde_json::from_slice(&std::fs::read(st.path().join("manifest.json")).unwrap()).unwrap();
    assert!(m["hashes"].get("AGENTS.md").is_none());
    let undo = Path::new(out["undo"].as_str().unwrap());
    for f in ["manifest.json", "graph.db", "Claude/Graph/Topics/T.md"] {
        assert!(undo.join(f).is_file(), "{f}");
    }
    drawers(st.path(), true);
    assert!(cleanup::deleted_notes(&v, st.path()).unwrap().0.is_empty());
    let (code, _) = shed(d.path(), st.path(), &["--undo", "--apply"]);
    assert_eq!(code, 0);
    let after: Vec<Vec<u8>> = ["manifest.json", "graph.db"].iter().map(|f| std::fs::read(st.path().join(f)).unwrap()).collect();
    assert_eq!(after, before);
    assert_eq!(std::fs::read_to_string(d.path().join("Claude/Graph/Topics/T.md")).unwrap(), T);
}

#[test]
fn drawers_dr_10() {
    // health and cleanup agree on what is present: a tracked note that exists is not drift, one that is gone is
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (d, st) = fixture();
    let v = Vault::open(d.path()).unwrap();
    track(st.path(), &["AGENTS.md", "Plain.md", "Gone.md"]);
    drawers(st.path(), true);
    let none = serde_json::Map::new();
    let health = enigma_mcp::librarian::health(&v, st.path(), &none, &none, &none);
    assert_eq!(health["manifest_drift"], json!({"deleted_but_tracked": ["Gone.md"], "present_but_untracked": ["Chats/C.md", "Claude/Sessions/S.md"]}));
    assert_eq!(cleanup::deleted_notes(&v, st.path()).unwrap().0, ["Gone.md"]);
}
