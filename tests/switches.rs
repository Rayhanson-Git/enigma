//! acceptance/switches.yaml
mod common;
use common::bin;
use enigma_mcp::switches::Switches;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;

fn put(state: &Path, v: &str) {
    fs::write(state.join("switches.json"), v).unwrap();
}

fn switch(state: &Path, args: &[&str]) -> (i32, Value, String) {
    let o = Command::new(bin()).arg("switch").args(args).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", state).output().unwrap();
    let out = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
    (o.status.code().unwrap_or(-1), out, String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn switches_sw_01() {
    let d = tempfile::tempdir().unwrap();
    let s = Switches::load(d.path());
    assert_eq!(s.mode("search_lane"), "off");
    assert!(s.list("personal_entrypoints").is_empty());
    assert_eq!(s.path("night_home"), None);
    assert!(s.problems.is_empty());
}

#[test]
fn switches_sw_02() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"search_lane": "shadow", "pulse": "on", "personal_entrypoints": ["cli"], "night_home": "/n"}"#);
    let s = Switches::load(d.path());
    assert_eq!(s.mode("search_lane"), "shadow");
    assert!(s.on("pulse") && !s.on("personal") && !s.on("seal"));
    assert_eq!(s.list("personal_entrypoints"), ["cli"]);
    assert_eq!(s.path("night_home").as_deref(), Some(Path::new("/n")));
}

#[test]
fn switches_sw_03() {
    let d = tempfile::tempdir().unwrap();
    for bad in ["not json", "[1]"] {
        put(d.path(), bad);
        let s = Switches::load(d.path());
        assert_eq!(s.mode("search_lane"), "off");
        assert!(!s.on("pulse"));
        assert_eq!(s.problems.len(), 1, "{bad}");
        assert!(s.problems[0].contains("switches.json"), "{:?}", s.problems);
    }
}

#[test]
fn switches_sw_04() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"search_lane": "maybe", "pulse": "on", "personal_entrypoints": [1], "night_home": ""}"#);
    let s = Switches::load(d.path());
    assert_eq!(s.mode("search_lane"), "off");
    assert!(s.list("personal_entrypoints").is_empty());
    assert_eq!(s.path("night_home"), None);
    assert!(s.on("pulse"));
    assert_eq!(s.problems.len(), 3, "{:?}", s.problems);
}

#[test]
fn switches_sw_05() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"pulse": "on", "future_part": "x"}"#);
    let (code, out, err) = switch(d.path(), &["search_lane", "shadow"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out["search_lane"], "shadow");
    let file: Value = serde_json::from_str(&fs::read_to_string(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(file, json!({"pulse": "on", "future_part": "x", "search_lane": "shadow"}));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(d.path().join("switches.json")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let (code, out, _) = switch(d.path(), &[]);
    assert_eq!(code, 0);
    assert_eq!(out["pulse"], "on");
    assert_eq!(out["problems"], json!([]));
}

#[test]
fn switches_sw_06() {
    let d = tempfile::tempdir().unwrap();
    for args in [["search_lane", "maybe"], ["no_such_part", "on"]] {
        let (code, _, err) = switch(d.path(), &args);
        assert_eq!(code, 2, "{args:?}");
        assert!(!err.is_empty());
        assert!(!d.path().join("switches.json").exists());
    }
}

#[test]
fn switches_sw_07() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"night_home": "/n", "personal_entrypoints": ["a"]}"#);
    assert_eq!(switch(d.path(), &["personal_entrypoints", "cli,claude-vscode"]).0, 0);
    assert_eq!(switch(d.path(), &["night_home", "unset"]).0, 0);
    let file: Value = serde_json::from_str(&fs::read_to_string(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(file, json!({"personal_entrypoints": ["cli", "claude-vscode"]}));
}

#[test]
fn switches_sw_08() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"pulse": "off"}"#);
    assert!(!Switches::load(d.path()).on("pulse"));
    put(d.path(), r#"{"pulse": "on"}"#);
    assert!(Switches::load(d.path()).on("pulse"));
}

#[test]
fn switches_sw_09() {
    let d = tempfile::tempdir().unwrap();
    assert!(!Switches::load(d.path()).on("documents"));
    assert_eq!(switch(d.path(), &[]).1["documents"], "off");
    let (code, out, _) = switch(d.path(), &["documents", "on"]);
    assert_eq!((code, &out["documents"]), (0, &json!("on")));
    assert_eq!(switch(d.path(), &["documents", "maybe"]).0, 2);
    assert!(Switches::load(d.path()).on("documents"));
}
