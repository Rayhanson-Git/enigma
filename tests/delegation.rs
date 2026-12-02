//! acceptance/delegation.yaml
#![cfg(unix)]
mod common;
use common::*;
use serde_json::json;

fn stub(dir: &std::path::Path, fail: bool) -> std::path::PathBuf {
    let p = dir.join("night-stub");
    let body = if fail { "echo boom >&2; exit 1" } else { "echo '{\"delegated\": true}'" };
    write_program(&p, &format!("#!/bin/bash\nprintf '%s\\n' \"$@\" >> \"{d}/args\"\nenv > \"{d}/env\"\n{body}\n", d = dir.display()));
    p
}

fn served(on: bool, fail: bool) -> (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir, Mcp) {
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let rig = tempfile::tempdir().unwrap();
    let program = stub(rig.path(), fail);
    std::fs::write(st.path().join("switches.json"), json!({"delegation": if on { "on" } else { "off" }, "night_bin": program}).to_string()).unwrap();
    let m = Mcp::vault(d.path(), st.path(), &[("ENIGMA_EXTRACTOR", "claude"), ("PATH", "/usr/bin:/bin")]);
    (d, st, rig, m)
}

fn read(dir: &tempfile::TempDir, f: &str) -> String {
    std::fs::read_to_string(dir.path().join(f)).unwrap_or_default()
}

#[test]
fn delegation_dl_01() {
    let (d, st, rig, mut m) = served(true, false);
    let r = m.call("index_brain", json!({}));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&texts(&r).join("")).unwrap(), json!({"delegated": true}), "{r}");
    let vault = d.path().canonicalize().unwrap();
    assert_eq!(read(&rig, "args"), format!("index\n{}\n--changed-today\n", vault.display()));
    let env = read(&rig, "env");
    assert!(env.lines().any(|l| l == "ENIGMA_CHILD=1"));
    // only Enigma's own variables in the message: the inherited environment may hold keys and tokens
    let ours: Vec<&str> = env.lines().filter(|l| l.starts_with("ENIGMA_")).collect();
    assert!(ours.contains(&format!("ENIGMA_STATE_DIR={}", st.path().display()).as_str()), "{ours:?}");
    m.close();
}

#[test]
fn delegation_dl_02() {
    let (d, _st, rig, mut m) = served(true, false);
    m.call("consolidate_graph", json!({"apply": true}));
    m.call("index_brain", json!({"force": true}));
    let vault = d.path().canonicalize().unwrap();
    assert_eq!(read(&rig, "args"), format!("consolidate\n{v}\n--apply\nindex\n{v}\n--force\n", v = vault.display()));
    m.close();
}

#[test]
fn delegation_dl_03() {
    let (_d, _st, rig, mut m) = served(false, false);
    m.call("index_brain", json!({}));
    assert_eq!(read(&rig, "args"), "");
    m.close();
}

#[test]
fn delegation_dl_04() {
    let (_d, _st, _rig, mut m) = served(true, true);
    let r = m.call("index_brain", json!({}));
    assert!(texts(&r).join("").contains("delegated index failed: boom"), "{r}");
    m.close();
}
