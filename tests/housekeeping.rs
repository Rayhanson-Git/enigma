//! acceptance/housekeeping.yaml
mod common;
use common::bin;
use enigma_mcp::switches::Switches;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

fn switch(state: &Path, args: &[&str]) -> (i32, Value) {
    let o = Command::new(bin()).arg("switch").args(args).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", state).output().unwrap();
    (o.status.code().unwrap_or(-1), serde_json::from_slice(&o.stdout).unwrap_or(Value::Null))
}

const SETTINGS: [&str; 5] = ["organizer_model_min", "organizer_model_id", "merge_model_min", "merge_model_shape", "merge_model_id"];

#[test]
fn housekeeping_hm_01() {
    let d = tempfile::tempdir().unwrap();
    let sw = Switches::load(d.path());
    assert_eq!((sw.mode("organizer_model"), sw.mode("merge_model")), ("off", "off"));
    let printed = switch(d.path(), &[]).1;
    assert_eq!((&printed["organizer_model"], &printed["merge_model"]), (&json!("off"), &json!("off")));
    for key in SETTINGS {
        assert_eq!(printed[key], Value::Null, "{key}");
    }
    assert_eq!(switch(d.path(), &["organizer_model", "propose"]).1["organizer_model"], "propose");
    assert_eq!(switch(d.path(), &["merge_model", "on"]).1["merge_model"], "on");
    let before = std::fs::read(d.path().join("switches.json")).unwrap();
    assert_eq!(switch(d.path(), &["organizer_model", "maybe"]).0, 2);
    assert_eq!(std::fs::read(d.path().join("switches.json")).unwrap(), before);
    assert_eq!(switch(d.path(), &["merge_model_min", "0.9"]).1["merge_model_min"], "0.9");
    assert_eq!(switch(d.path(), &["merge_model_min", "unset"]).1["merge_model_min"], Value::Null);
}
