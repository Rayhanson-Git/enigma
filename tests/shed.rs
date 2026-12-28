//! acceptance/drawers.yaml (DR-09): the shed's undo copy
#![cfg(unix)]
mod common;
use common::{bin, write_file};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn shed(vault: &Path, state: &Path, args: &[&str]) -> (i32, Value, String) {
    let o = Command::new(bin()).arg("shed").arg(vault).args(args).env("ENIGMA_STATE_DIR", state).env_remove("ENIGMA_VAULT_PATH").output().unwrap();
    (o.status.code().unwrap_or(-1), serde_json::from_slice(&o.stdout).unwrap_or(Value::Null), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn drawers_dr_09() {
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("running as root, which reads past file modes: DR-09 not run");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let st = tempfile::tempdir().unwrap();
    write_file(d.path(), "AGENTS.md", "# Agents\n");
    write_file(d.path(), "Claude/Graph/Topics/T.md", "---\nentity: topic\n---\n# T\n\n## Mentions\n\n- [[AGENTS|AGENTS]] \u{2014} instructions\n");
    std::fs::write(st.path().join("manifest.json"), json!({"hashes": {"AGENTS.md": "h"}, "failures": {}}).to_string()).unwrap();
    enigma_mcp::graph::rebuild(&enigma_mcp::vault::Vault::open(d.path()).unwrap(), &st.path().join("graph.db")).unwrap();
    let first = st.path().join("first.txt");
    std::fs::write(&first, "AGENTS.md\n").unwrap();
    let (code, out, err) = shed(d.path(), st.path(), &["--retract", "--expect", first.to_str().unwrap(), "--apply"]);
    assert_eq!(code, 0, "{out} {err}");
    let copy = out["undo"].as_str().unwrap().to_string();
    let kept = std::fs::read(Path::new(&copy).join("manifest.json")).unwrap();
    // the second run's list is empty; its copy of graph.db fails
    let empty = st.path().join("empty.txt");
    std::fs::write(&empty, "").unwrap();
    let db = st.path().join("graph.db");
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o000)).unwrap();
    let (code, out, err) = shed(d.path(), st.path(), &["--retract", "--expect", empty.to_str().unwrap(), "--apply"]);
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_ne!(code, 0, "{out} {err}");
    let (code, out, err) = shed(d.path(), st.path(), &["--undo"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out["copy"].as_str(), Some(copy.as_str()), "{out}");
    assert_eq!(std::fs::read(Path::new(&copy).join("manifest.json")).unwrap(), kept, "the first copy is whole");
}

#[test]
fn drawers_dr_11() {
    // 24 §4 rule 6: a second undo of the same copy keeps what the first one set aside
    let d = tempfile::tempdir().unwrap();
    let st = tempfile::tempdir().unwrap();
    let note = "Claude/Graph/Topics/T.md";
    write_file(d.path(), "AGENTS.md", "# Agents\n");
    write_file(d.path(), note, "---\nentity: topic\n---\n# T\n\n## Mentions\n\n- [[AGENTS|AGENTS]] \u{2014} instructions\n");
    std::fs::write(st.path().join("manifest.json"), json!({"hashes": {"AGENTS.md": "h"}, "failures": {}}).to_string()).unwrap();
    enigma_mcp::graph::rebuild(&enigma_mcp::vault::Vault::open(d.path()).unwrap(), &st.path().join("graph.db")).unwrap();
    let list = st.path().join("list.txt");
    std::fs::write(&list, "AGENTS.md\n").unwrap();
    let (code, out, err) = shed(d.path(), st.path(), &["--retract", "--expect", list.to_str().unwrap(), "--apply"]);
    assert_eq!(code, 0, "{out} {err}");
    let copy = Path::new(out["undo"].as_str().unwrap()).to_path_buf();
    for text in ["first text\n", "second text\n"] {
        write_file(d.path(), note, text);
        let (code, _, err) = shed(d.path(), st.path(), &["--undo", "--apply"]);
        assert_eq!(code, 0, "{err}");
    }
    let kept = |folder: &str| std::fs::read_to_string(copy.join(folder).join(note)).unwrap_or_default();
    assert_eq!((kept("replaced").as_str(), kept("replaced-2").as_str()), ("first text\n", "second text\n"));
}
