//! acceptance/guards.yaml
#![cfg(unix)]
mod common;
use common::{mini_vault, open, write_file};
use enigma_mcp::{cleanup, guards, indexer, notes, search};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Tests share the process-wide switch state, so each one sets it inside one lock.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn mode(p: &Path, m: u32) {
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
}

fn switch(state: &Path, on: bool) {
    std::fs::write(state.join("switches.json"), json!({"mode": "lite", "guards": if on { "on" } else { "off" }}).to_string()).unwrap();
    guards::refresh(state);
}

struct Locked(std::path::PathBuf);
impl Drop for Locked {
    fn drop(&mut self) {
        mode(&self.0, if self.0.is_dir() { 0o700 } else { 0o600 });
    }
}

fn lock(root: &Path, rel: &str, text: &str) -> Locked {
    write_file(root, rel, text);
    let p = root.join(rel);
    mode(&p, 0o000);
    Locked(p)
}

fn manifest(state: &Path, notes: &[&str]) {
    let hashes: serde_json::Map<String, serde_json::Value> = notes.iter().map(|n| (n.to_string(), json!("old"))).collect();
    std::fs::write(state.join("manifest.json"), json!({"hashes": hashes, "failures": {}}).to_string()).unwrap();
}

#[test]
fn guards_gd_01() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "zebra secret");
    write_file(d.path(), "Open.md", "# Open\n\nzebra\n");
    switch(st.path(), true);
    let hits = search::hybrid(&open(&d), st.path(), &common::FnEmb(common::keyword_vec), "zebra", None, None, 20).unwrap();
    let hits = guards::with_notice(hits);
    assert_eq!(hits[0]["path"], "Open.md");
    assert!(hits[0]["notice"].as_str().unwrap().starts_with("1 note(s) could not be read"), "{hits:?}");
    switch(st.path(), false);
    assert!(search::hybrid(&open(&d), st.path(), &common::FnEmb(common::keyword_vec), "zebra", None, None, 20).is_err());
}

#[test]
fn guards_gd_11() {
    // 22 §2 step 7: with no hit the notice is an item of its own
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "quagga secret");
    switch(st.path(), true);
    let hits = guards::with_notice(search::hybrid(&open(&d), st.path(), &common::FnEmb(common::keyword_vec), "quagga", None, None, 20).unwrap());
    assert_eq!(hits.len(), 1, "{hits:?}");
    let item = hits[0].as_object().unwrap();
    assert!(item.len() == 1 && item["notice"].as_str().unwrap().starts_with("1 note(s) could not be read"), "{hits:?}");
}

#[test]
fn guards_gd_02() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "- [ ] hidden task\n");
    write_file(d.path(), "Claude/Tasks.md", "- [ ] visible task\n");
    switch(st.path(), true);
    let tasks = guards::with_notice_item(notes::list_tasks(&open(&d), false, None).unwrap());
    assert_eq!(tasks[0]["text"], "visible task");
    assert!(tasks.last().unwrap()["notice"].as_str().unwrap().starts_with("1 note(s) could not be read"));
}

#[test]
fn guards_gd_03() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "x");
    write_file(d.path(), ".Gone.md.icloud", "placeholder");
    manifest(st.path(), &["Locked.md", "Gone.md"]);
    switch(st.path(), true);
    assert!(cleanup::deleted_notes(&open(&d), st.path()).unwrap().0.is_empty());
    switch(st.path(), false);
    assert_eq!(cleanup::deleted_notes(&open(&d), st.path()).unwrap().0, ["Gone.md"]);
}

#[test]
fn guards_gd_04() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "x");
    manifest(st.path(), &["Locked.md"]);
    switch(st.path(), true);
    let scan = indexer::scan_notes(&open(&d)).unwrap();
    assert_eq!(scan["Locked.md"], "-");
    let m = indexer::Manifest::load(st.path()).unwrap();
    assert!(!indexer::pending_notes(&m, &scan).0.contains(&"Locked.md".to_string()));
}

#[test]
fn guards_gd_05() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    write_file(d.path(), "Projects/Inside.md", "x");
    manifest(st.path(), &["Projects/Inside.md", "Projects/Lighthouse Grid.md"]);
    let _l = Locked(d.path().join("Projects"));
    mode(&d.path().join("Projects"), 0o000);
    switch(st.path(), true);
    let e = cleanup::deleted_notes(&open(&d), st.path()).unwrap_err();
    assert!(e.msg.contains("Projects"), "{}", e.msg);
    assert!(cleanup::retract_deleted(&open(&d), st.path(), 10, false).is_err());
    switch(st.path(), false);
    assert!(cleanup::deleted_notes(&open(&d), st.path()).unwrap().0.contains(&"Projects/Inside.md".to_string()));
}

#[test]
fn guards_gd_06() {
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let night = tempfile::tempdir().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    std::fs::write(night.path().join("night-finished.stamp"), json!({"finished": now - 3600, "exit": 0}).to_string()).unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"guards": "on", "pulse": "on", "night_home": night.path()}).to_string()).unwrap();
    let _l = lock(d.path(), "Claude/Sessions/2026-07-01 Locked.md", "---\nproject: Lighthouse\n---\nx");
    let mut c = std::process::Command::new(common::bin());
    c.args(["hook", "session-start"]).env("ENIGMA_VAULT_PATH", d.path()).env("ENIGMA_STATE_DIR", st.path());
    c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), br#"{"cwd": "/w/Lighthouse", "source": "startup"}"#).unwrap();
    let out = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    assert!(out.starts_with("Enigma health: 1 note(s) could not be read"), "{out}");
}

#[test]
fn guards_gd_07() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let st = tempfile::tempdir().unwrap();
    let big: serde_json::Map<String, serde_json::Value> = (0..3000).map(|i| (format!("note {i}"), json!("a reason that takes some room"))).collect();
    // the keys a sweep stores (08 §2): the bulk sits in health and consolidation, and steps is the whole summary of 08 §6
    let not_ready = |switch: &str| json!({"mode": "propose", "ready": false, "reason": format!("{switch} is missing or unreadable"), "covered": 123_456, "counted": 123_456});
    let steps = json!({
        "index": {"processed": 1000, "failed": 1000, "remaining": 123_456},
        "organize": {"moved": 20, "proposals": 1234, "skipped": 12_345, "would_move": 1234, "vectors": not_ready("organizer_model_neighbours")},
        "cache": {"rebuilt": true, "by": "librarian"},
        "cleanup": {
            "retracted_notes": 1234, "fixed_relations": 1234, "removed_relations": 1234, "flattened_stubs": 1234, "retired_stubs": 1234, "pruned_cache_keys": 12_345,
            "pending_retirements": 1234, "auto_repair": false,
            "pending_repairs": {"deleted_notes": 1234, "dangling_relations": 1234, "stub_chains": 1234, "suspect_mass_deletion": false},
        },
        "consolidate": {"ran": false, "reason": "merge_model_mutual is missing or unreadable", "proposed": 123, "skipped_batches": 12, "would_merge": 123, "vectors": not_ready("merge_model_mutual")},
    });
    let store = |steps: &serde_json::Value| {
        let state = json!({"last_sweep": "2026-07-05 05:00:00", "steps": steps, "health": {"pending_proposals": 2, "orphaned_entities": big}, "errors": {"index": "x"}, "consolidation": {"checked_hash": big}});
        std::fs::write(enigma_mcp::librarian::state_path(st.path()), state.to_string()).unwrap();
    };
    store(&steps);
    switch(st.path(), true);
    let s = guards::status(st.path()).unwrap();
    let text = s.to_string();
    assert!(text.len() <= 2048, "{}", text.len());
    assert_eq!(s["last_sweep"], "2026-07-05 05:00:00");
    assert_eq!(s["steps"], steps, "the step summary as it was stored: {s}");
    assert_eq!(s["health"], json!({"pending_proposals": 2}));
    // steps that are over the limit by themselves are left out, never returned past it
    store(&json!({"cleanup": big}));
    let s = guards::status(st.path()).unwrap();
    assert!(s.to_string().len() <= 2048 && s.get("steps").is_none(), "{}", s.to_string().len());
    switch(st.path(), false);
    assert!(guards::status(st.path()).unwrap().to_string().len() > 100_000);
}

#[test]
fn guards_gd_08() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    write_file(d.path(), "Claude/Graph/Topics/Fine.md", "---\nentity: topic\n---\n# Fine\n");
    let _l = lock(d.path(), "Claude/Graph/Topics/Locked.md", "---\nentity: topic\n---\n# Locked\n");
    switch(st.path(), true);
    enigma_mcp::graph::rebuild(&open(&d), &st.path().join("graph.db")).unwrap();
}

/// An extractor that counts what it is given.
struct Counting(std::sync::Mutex<Vec<String>>);
impl enigma_mcp::extractor::Extract for Counting {
    fn extract(&self, path: &str, _: &str) -> enigma_mcp::error::Result<enigma_mcp::graph::Extraction> {
        self.0.lock().unwrap().push(path.to_string());
        Ok(Default::default())
    }
}

#[test]
fn guards_gd_09() {
    // 24 §2 rule 2: a skipped note is never read by a model and uses no attempt, on a forced run too
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "x");
    write_file(d.path(), ".Gone.md.icloud", "placeholder");
    switch(st.path(), true);
    let ex = Counting(std::sync::Mutex::new(vec![]));
    let o = indexer::Options { force: true, batch: 100, ..Default::default() };
    indexer::run(&open(&d), st.path(), &ex, None, &o, &common::now()).unwrap();
    let seen = ex.0.lock().unwrap().clone();
    assert!(!seen.iter().any(|p| p == "Locked.md" || p == "Gone.md"), "{seen:?}");
    assert!(!seen.is_empty(), "the readable notes are still read");
    let m = indexer::Manifest::load(st.path()).unwrap();
    assert!(!m.failures.contains_key("Locked.md") && !m.failures.contains_key("Gone.md"), "{:?}", m.failures.keys().collect::<Vec<_>>());
    switch(st.path(), false);
}

#[test]
fn guards_gd_10() {
    // 24 §2 rule 3: health takes present as cleanup does. A folder that cannot be listed made every tracked note
    // in it "deleted but tracked" in the health line, the same night cleanup refused to count any as deleted.
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    write_file(d.path(), "Projects/Inside.md", "x");
    manifest(st.path(), &["Projects/Inside.md"]);
    let _l = Locked(d.path().join("Projects"));
    mode(&d.path().join("Projects"), 0o000);
    let none = serde_json::Map::new();
    switch(st.path(), true);
    let drift = enigma_mcp::librarian::health(&open(&d), st.path(), &none, &none, &none)["manifest_drift"].clone();
    assert!(drift["error"].as_str().is_some_and(|e| e.contains("Projects")) && drift.get("deleted_but_tracked").is_none(), "{drift}");
    switch(st.path(), false);
    let drift = enigma_mcp::librarian::health(&open(&d), st.path(), &none, &none, &none)["manifest_drift"].clone();
    assert_eq!(drift["deleted_but_tracked"], json!(["Projects/Inside.md"]), "without the guards, as before");
}

#[test]
fn guards_gd_12() {
    // 24 §2: the whole-vault read of a filtered search skips the unreadable note too, and the others keep their vectors
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "zebra secret");
    write_file(d.path(), "Claude/Sessions/Open.md", "# Open\n\nzebra\n");
    switch(st.path(), true);
    let vectors = search::note_vectors(&open(&d), st.path(), &common::FnEmb(common::keyword_vec), None, true).unwrap();
    assert!(vectors.iter().any(|(p, _)| p == "Claude/Sessions/Open.md") && !vectors.iter().any(|(p, _)| p == "Locked.md"));
}

#[test]
fn guards_gd_13() {
    // 29 §1: a listed note that is there and cannot be read is counted; one that is gone is not
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let _l = lock(d.path(), "Locked.md", "### 3. User - 2026-01-01 10:00:00\n\nquagga\n");
    write_file(d.path(), "Claude/Archive.md", "- [ ] [[Locked#t3]] 2026-11-19\n- [ ] [[Gone#t1]] 2026-11-19\n- [ ] [[Away#t1]] 2026-11-19\n");
    write_file(d.path(), ".Away.md.icloud", "x"); // iCloud's stand-in: not on this Mac
    switch(st.path(), true);
    let archive = search::Hints { scope: Some("archive".into()), ..Default::default() };
    let hits = guards::with_notice(search::hybrid_with(&open(&d), st.path(), &common::FnEmb(common::keyword_vec), "quagga", None, None, 20, &archive).unwrap());
    assert_eq!(hits.len(), 1, "{hits:?}");
    let item = hits[0].as_object().unwrap();
    assert!(item.len() == 1 && item["notice"].as_str().unwrap().starts_with("2 note(s) could not be read"), "{hits:?}");
}
