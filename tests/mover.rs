//! acceptance/mover.yaml
mod common;
use common::*;
use enigma_mcp::error::Kind;
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::indexer::Manifest;
use enigma_mcp::mover::*;
use std::collections::BTreeMap;
use std::path::Path;

const RESEARCH: &str = "See [[Signal]] and [[Signal|the signal note]] and [[Signal#Details]].\n";
const TOPIC: &str = "## Mentions\n\n- [[Signal|Signal]] \u{2014} evidence\n";

fn fixture() -> tempfile::TempDir {
    vault_with(&[
        ("Signal.md", "# Signal\n\nBody [[Signal#Top]].\n"),
        ("02 - Orbit/Research.md", RESEARCH),
        ("Signal 2.md", "# Signal 2\n"),
        ("02 - Orbit/Mentions2.md", "See [[Signal 2]] too.\n"),
        ("Claude/Graph/Topics/Signal Topic.md", TOPIC),
    ])
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| (e.path().display().to_string(), std::fs::read(e.path()).unwrap()))
        .collect()
}

fn mv(d: &tempfile::TempDir, st: &Path) -> serde_json::Value {
    move_note(&open(d), st, "Signal.md", "02 - Orbit/Signal.md", None).unwrap()
}

/// A plain I/O error: EIO on POSIX, ERROR_IO_DEVICE on Windows (where 5 would be a lock error).
const EIO: i32 = if cfg!(windows) { 1117 } else { 5 };

#[test]
fn mover_mv_01() {
    let d = fixture();
    let st = tempfile::tempdir().unwrap();
    let r = mv(&d, st.path());
    assert_eq!((r["from"].as_str(), r["to"].as_str()), (Some("Signal.md"), Some("02 - Orbit/Signal.md")));
    assert!(!d.path().join("Signal.md").exists() && d.path().join("02 - Orbit/Signal.md").is_file());
    let research = read(&d, "02 - Orbit/Research.md");
    for frag in ["[[02 - Orbit/Signal]]", "[[02 - Orbit/Signal|the signal note]]", "[[02 - Orbit/Signal#Details]]"] {
        assert!(research.contains(frag), "{frag}");
    }
    assert!(read(&d, "Claude/Graph/Topics/Signal Topic.md").contains("[[02 - Orbit/Signal|Signal]]"));
    let paths: Vec<&str> = r["rewrites"].as_array().unwrap().iter().map(|w| w["path"].as_str().unwrap()).collect();
    assert!(paths.contains(&"02 - Orbit/Research.md") && paths.contains(&"Claude/Graph/Topics/Signal Topic.md"));
}

#[test]
fn mover_mv_02() {
    let d = fixture();
    mv(&d, tempfile::tempdir().unwrap().path());
    assert_eq!(read(&d, "02 - Orbit/Mentions2.md"), "See [[Signal 2]] too.\n");
}

#[test]
fn mover_mv_03() {
    let d = fixture();
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("manifest.json"), r#"{"hashes": {"Signal.md": "h"}, "failures": {"Signal.md": {"error": "e", "attempts": 2}}}"#).unwrap();
    mv(&d, st.path());
    let m = Manifest::load(st.path()).unwrap();
    assert_eq!(m.hashes.get("02 - Orbit/Signal.md").map(String::as_str), Some("h"));
    assert_eq!(m.failures["02 - Orbit/Signal.md"].attempts, 2);
    assert!(!m.hashes.contains_key("Signal.md") && !m.failures.contains_key("Signal.md"));
}

#[test]
fn mover_mv_04() {
    let d = fixture();
    write_file(d.path(), "Clone.md", "a");
    write_file(d.path(), "02 - Orbit/Clone.md", "b");
    let v = open(&d);
    assert!(duplicate_stem_exists(&v, "Clone.md").unwrap());
    assert!(!duplicate_stem_exists(&v, "Signal.md").unwrap());
}

#[test]
fn mover_mv_05() {
    let d = fixture();
    mv(&d, tempfile::tempdir().unwrap().path());
    reverse_rewrites(&open(&d), "Signal.md", "02 - Orbit/Signal.md", &["02 - Orbit/Research.md".into()], &mut vec![]).unwrap();
    assert_eq!(read(&d, "02 - Orbit/Research.md"), RESEARCH);
}

#[test]
fn mover_mv_06() {
    faults::reset();
    let d = fixture();
    let before = snapshot(d.path());
    faults::arm("move_rename", Fault::Os(EIO), 1);
    assert!(move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Signal.md", "02 - Orbit/Signal.md", None).is_err());
    assert_eq!(snapshot(d.path()), before);
}

#[test]
fn mover_mv_07() {
    faults::reset();
    let d = fixture();
    let before = snapshot(d.path());
    faults::arm("move_write", Fault::Short(0), 1); // first rewrite goes through
    faults::arm("move_write", Fault::Os(EIO), 1); // the second one fails
    assert!(move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Signal.md", "02 - Orbit/Signal.md", None).is_err());
    assert_eq!(snapshot(d.path()), before);
}

#[test]
fn mover_mv_08() {
    let d = fixture();
    std::fs::write(d.path().join("02 - Orbit/Raw.md"), b"Line\r\n[[Signal]] \xff\xfe end\r\n").unwrap();
    mv(&d, tempfile::tempdir().unwrap().path());
    assert_eq!(std::fs::read(d.path().join("02 - Orbit/Raw.md")).unwrap(), b"Line\r\n[[02 - Orbit/Signal]] \xff\xfe end\r\n");
}

#[test]
fn mover_mv_09() {
    let d = fixture();
    mv(&d, tempfile::tempdir().unwrap().path());
    assert!(read(&d, "02 - Orbit/Signal.md").contains("[[02 - Orbit/Signal#Top]]"));
}

#[test]
fn mover_mv_10() {
    let d = fixture();
    let before = snapshot(d.path());
    let protect = |p: &str| p.starts_with("Claude/Graph/");
    let e = move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Signal.md", "02 - Orbit/Signal.md", Some(&protect)).unwrap_err();
    assert_eq!(e.kind, Kind::ProtectedLink);
    assert_eq!(protected_paths(&e), ["Claude/Graph/Topics/Signal Topic.md"]);
    assert_eq!(snapshot(d.path()), before);
}

/// One note that is moved and one of the owner's that links to it.
fn linked() -> tempfile::TempDir {
    vault_with(&[("Inbox/Idea.md", "an idea\n"), ("Projects/Plan.md", "see [[Inbox/Idea]]\n")])
}

const SAVED: &str = "A line the owner typed.\n";

#[test]
fn mover_mv_11() {
    // 09 §4.3 step 5: `protect` runs between the plan and the first write, so it stands in for an editor's save
    let d = linked();
    let plan = d.path().join("Projects/Plan.md");
    let save = |_: &str| {
        std::fs::write(&plan, format!("see [[Inbox/Idea]]\n{SAVED}")).unwrap();
        false
    };
    let r = move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Inbox/Idea.md", "Projects/Idea.md", Some(&save)).unwrap();
    assert_eq!(read(&d, "Projects/Plan.md"), format!("see [[Projects/Idea]]\n{SAVED}"));
    assert_eq!(r["rewrites"], serde_json::json!([{"path": "Projects/Plan.md", "count": 1}]));
    // a save that took the link out leaves nothing to rewrite
    let d = linked();
    let plan = d.path().join("Projects/Plan.md");
    let save = |_: &str| std::fs::write(&plan, SAVED).is_err();
    let r = move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Inbox/Idea.md", "Projects/Idea.md", Some(&save)).unwrap();
    assert_eq!((read(&d, "Projects/Plan.md").as_str(), r["rewrites"].clone()), (SAVED, serde_json::json!([])));
}

#[test]
fn mover_mv_17() {
    // 03 §5.4: the last look is right before the rename, after the new bytes were written
    faults::reset();
    let d = linked();
    let plan = d.path().join("Projects/Plan.md");
    let there = plan.clone();
    faults::act("owned_replace", move || std::fs::write(&there, format!("see [[Inbox/Idea]]\n{SAVED}")).unwrap());
    assert!(move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Inbox/Idea.md", "Projects/Idea.md", None).is_err());
    assert_eq!(std::fs::read_to_string(&plan).unwrap(), format!("see [[Inbox/Idea]]\n{SAVED}"));
    assert_eq!(read(&d, "Inbox/Idea.md"), "an idea\n");
}

#[test]
fn mover_mv_12() {
    let d = linked();
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    std::fs::write(st.path().join("manifest.json"), "{ cut short").unwrap();
    let before = snapshot(d.path());
    assert!(move_note(&v, st.path(), "Inbox/Idea.md", "Projects/Idea.md", None).is_err());
    assert_eq!(snapshot(d.path()), before);
}

#[test]
fn mover_mv_13() {
    faults::reset();
    let d = linked();
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    std::fs::write(st.path().join("manifest.json"), "{ cut short").unwrap();
    let plan = d.path().join("Projects/Plan.md");
    faults::act("move_rewritten", move || std::fs::write(&plan, format!("see [[Projects/Idea]]\n{SAVED}")).unwrap());
    assert!(move_note(&v, st.path(), "Inbox/Idea.md", "Projects/Idea.md", None).is_err());
    assert_eq!(read(&d, "Projects/Plan.md"), format!("see [[Inbox/Idea]]\n{SAVED}"));
    assert_eq!(read(&d, "Inbox/Idea.md"), "an idea\n");
}

#[test]
fn mover_mv_14() {
    let d = linked();
    let there = d.path().join("Projects/Idea.md");
    let arrives = |_: &str| std::fs::write(&there, "another idea\n").is_err();
    assert!(move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Inbox/Idea.md", "Projects/Idea.md", Some(&arrives)).is_err());
    assert_eq!((read(&d, "Inbox/Idea.md").as_str(), read(&d, "Projects/Idea.md").as_str()), ("an idea\n", "another idea\n"));
    assert_eq!(read(&d, "Projects/Plan.md"), "see [[Inbox/Idea]]\n");
}

#[test]
fn mover_mv_15() {
    let d = linked();
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    let r = move_note(&v, st.path(), "Inbox/Idea.md", "Projects/Idea.md", None).unwrap();
    record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    let (moved, journal) = (snapshot(d.path()), std::fs::read(st.path().join(JOURNAL)).unwrap());
    std::fs::write(st.path().join("manifest.json"), "{ cut short").unwrap();
    assert!(undo_move(&v, st.path(), "Projects/Idea.md", &now()).is_err());
    assert_eq!((snapshot(d.path()), std::fs::read(st.path().join(JOURNAL)).unwrap()), (moved, journal));
    std::fs::remove_file(st.path().join("manifest.json")).unwrap();
    undo_move(&v, st.path(), "Projects/Idea.md", &now()).unwrap();
    assert_eq!((read(&d, "Inbox/Idea.md").as_str(), read(&d, "Projects/Plan.md").as_str()), ("an idea\n", "see [[Inbox/Idea]]\n"));
}

#[cfg(unix)]
#[test]
fn mover_mv_16() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let d = linked();
    let (plan, link) = (d.path().join("Projects/Plan.md"), d.path().join("Projects/Also.md"));
    std::fs::set_permissions(&plan, std::fs::Permissions::from_mode(0o600)).unwrap();
    symlink("Plan.md", &link).unwrap();
    move_note(&open(&d), tempfile::tempdir().unwrap().path(), "Inbox/Idea.md", "Projects/Idea.md", None).unwrap();
    assert_eq!(std::fs::metadata(&plan).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link was replaced by a file");
    assert_eq!((read(&d, "Projects/Plan.md"), read(&d, "Projects/Also.md")), ("see [[Projects/Idea]]\n".into(), "see [[Projects/Idea]]\n".into()));
}

#[test]
fn mover_mv_18() {
    // 09 §5: a line of the journal that was cut short shuts out no other move
    let d = linked();
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    let r = move_note(&v, st.path(), "Inbox/Idea.md", "Projects/Idea.md", None).unwrap();
    record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    let cut = "{\"ts\": \"2026-01-0";
    let journal = || std::fs::read_to_string(st.path().join(JOURNAL)).unwrap();
    std::fs::write(st.path().join(JOURNAL), format!("{}{cut}", journal())).unwrap();
    // the next move starts a line of its own
    record_move(&v, st.path(), &serde_json::json!({"from": "Inbox/B.md", "to": "Projects/B.md", "rewrites": []}), 0.9, &[], &now()).unwrap();
    let lines: Vec<String> = journal().lines().map(String::from).collect();
    assert!(lines.len() == 3 && lines[1] == cut && lines[2].contains("Projects/B.md"), "{lines:?}");
    undo_move(&v, st.path(), "Projects/Idea.md", &now()).unwrap();
    assert_eq!(read(&d, "Inbox/Idea.md"), "an idea\n");
    let after: Vec<String> = journal().lines().map(String::from).collect();
    assert_eq!((after.len(), after[1].as_str(), after[2].as_str()), (3, cut, lines[2].as_str()), "the cut line is carried as it is");
}

#[test]
fn mover_mv_19() {
    // 09 §5 step 4: an undo that fails leaves a link the owner wrote to the old place since
    let d = linked();
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    let r = move_note(&v, st.path(), "Inbox/Idea.md", "Projects/Idea.md", None).unwrap();
    record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    std::fs::write(d.path().join("Projects/Plan.md"), format!("{}was [[Inbox/Idea]]\n", read(&d, "Projects/Plan.md"))).unwrap();
    let moved = snapshot(d.path());
    std::fs::write(st.path().join("manifest.json"), "{ cut short").unwrap();
    assert!(undo_move(&v, st.path(), "Projects/Idea.md", &now()).is_err());
    assert_eq!(snapshot(d.path()), moved);
}

#[test]
fn mover_mv_20() {
    // 09 §5: after an undo the graph cache names the note where it is again
    use enigma_mcp::graph::{self, Entity, Extraction, Graph};
    let d = vault_with(&[("Signal.md", "# Signal\n")]);
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    let ent = Entity { name: "Harbour".into(), ty: "topic".into(), aliases: vec![], summary: "S.".into() };
    graph::apply(&v, "Signal.md", &Extraction { entities: vec![ent], relations: vec![] }, &now()).unwrap();
    let r = mv(&d, st.path());
    record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    let db = st.path().join("graph.db");
    graph::rebuild(&v, &db).unwrap();
    let named = |note: &str| Graph::load(&db).unwrap().note_entity_paths(note);
    assert_eq!(named("02 - Orbit/Signal.md"), ["Claude/Graph/Topics/Harbour"]);
    undo_move(&v, st.path(), "02 - Orbit/Signal.md", &now()).unwrap();
    assert_eq!((named("Signal.md"), named("02 - Orbit/Signal.md").is_empty()), (vec!["Claude/Graph/Topics/Harbour".to_string()], true));
}

#[test]
fn mover_mv_21() {
    // 09 §5: a note whose link was rewritten, and which was itself moved later, gets its link turned back where it is now
    let d = vault_with(&[("A.md", "a\n"), ("B.md", "[[A]]\n")]);
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    for (from, to) in [("A.md", "Projects/A.md"), ("B.md", "Areas/B.md")] {
        let r = move_note(&v, st.path(), from, to, None).unwrap();
        record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    }
    assert_eq!(read(&d, "Areas/B.md"), "[[Projects/A]]\n");
    undo_move(&v, st.path(), "Projects/A.md", &now()).unwrap();
    assert_eq!(read(&d, "Areas/B.md"), "[[A]]\n");
}

#[test]
fn mover_mv_22() {
    // 09 §5: an undo that was stopped after the note went back is asked for again and finishes
    let d = fixture();
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    let r = mv(&d, st.path());
    record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    let journal = st.path().join(JOURNAL);
    // as the stop leaves it: the undo is written down as begun, the note is back, the links are not
    std::fs::write(&journal, std::fs::read_to_string(&journal).unwrap().replace("\"undone\"", "\"undoing\":true,\"undone\"")).unwrap();
    std::fs::rename(d.path().join("02 - Orbit/Signal.md"), d.path().join("Signal.md")).unwrap();
    undo_move(&v, st.path(), "02 - Orbit/Signal.md", &now()).unwrap();
    assert!(!read(&d, "02 - Orbit/Research.md").contains("02 - Orbit/Signal"), "a link was left behind");
    let entry = std::fs::read_to_string(&journal).unwrap();
    assert!(entry.contains("\"undone\": true") && !entry.contains("undoing"), "{entry}");
    // a note that merely went missing is no stopped undo
    let r = mv(&d, st.path());
    record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    std::fs::rename(d.path().join("02 - Orbit/Signal.md"), d.path().join("Signal.md")).unwrap();
    assert!(undo_move(&v, st.path(), "02 - Orbit/Signal.md", &now()).is_err());
}

#[test]
fn mover_mv_23() {
    // 09 §5: a later move whose own undo was stopped, its note back already, is no place to look for that note
    // (a guard of the way later moves are followed, MV-21: the code before that never followed one)
    let d = vault_with(&[("A.md", "a\n"), ("B.md", "[[A]]\n")]);
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    for (from, to) in [("B.md", "Areas/B.md"), ("A.md", "Projects/A.md"), ("Areas/B.md", "Late/B.md")] {
        let r = move_note(&v, st.path(), from, to, None).unwrap();
        record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    }
    let journal = st.path().join(JOURNAL);
    let text = std::fs::read_to_string(&journal).unwrap();
    let last = text.lines().last().unwrap();
    std::fs::write(&journal, text.replace(last, &last.replace("\"undone\"", "\"undoing\":true,\"undone\""))).unwrap();
    std::fs::rename(d.path().join("Late/B.md"), d.path().join("Areas/B.md")).unwrap();
    undo_move(&v, st.path(), "Projects/A.md", &now()).unwrap();
    assert_eq!(read(&d, "Areas/B.md"), "[[A]]\n");
}

#[test]
fn mover_mv_24() {
    // 09 §5: another note that stood at the old place since, and was moved on, is not the note whose own link was rewritten
    let d = vault_with(&[("Inbox/Signal.md", "me: [[Inbox/Signal]]\n")]);
    let (v, st) = (open(&d), tempfile::tempdir().unwrap());
    let go = |to: &str| {
        let r = move_note(&v, st.path(), "Inbox/Signal.md", to, None).unwrap();
        record_move(&v, st.path(), &r, 0.9, &[], &now()).unwrap();
    };
    go("Projects/Signal.md");
    assert_eq!(read(&d, "Projects/Signal.md"), "me: [[Projects/Signal]]\n");
    write_file(d.path(), "Inbox/Signal.md", "another, see [[Projects/Signal]]\n");
    go("Areas/Signal.md");
    undo_move(&v, st.path(), "Projects/Signal.md", &now()).unwrap();
    assert_eq!(read(&d, "Inbox/Signal.md"), "me: [[Inbox/Signal]]\n");
    assert_eq!(read(&d, "Areas/Signal.md"), "another, see [[Projects/Signal]]\n");
}
