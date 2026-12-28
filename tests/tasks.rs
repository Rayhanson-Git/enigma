//! acceptance/tasks.yaml
mod common;
use common::*;
use enigma_mcp::error::Kind;
use enigma_mcp::notes::{SEED, add_decision, add_task, finish_task, list_tasks};
use serde_json::json;

#[test]
fn tasks_tk_01() {
    let d = mini_vault();
    assert_eq!(add_task(&open(&d), "review relay logs", None).unwrap(), "Claude/Tasks.md");
    let t = read(&d, "Claude/Tasks.md");
    assert!(t.starts_with("---\n") && t.contains("# Tasks") && t.contains("\u{60}\u{60}\u{60}tasks\n"));
    assert_eq!(t, format!("{SEED}- [ ] review relay logs\n"));
}

#[test]
fn tasks_tk_02() {
    let d = mini_vault();
    add_task(&open(&d), "deploy VM", Some("2026-07-10")).unwrap();
    assert!(read(&d, "Claude/Tasks.md").contains("\n- [ ] deploy VM \u{1F4C5} 2026-07-10\n"));
}

#[test]
fn tasks_tk_03() {
    let d = mini_vault();
    let e = add_task(&open(&d), "x", Some("tomorrow")).unwrap_err();
    assert_eq!(e.kind, Kind::InvalidArgument);
    assert_eq!(e.msg, "'tomorrow' is not a date in the form YYYY-MM-DD");
    for (due, msg) in [
        ("2026-07-100", "unexpected text after the date: 0"),
        ("2026-02-30", "that day does not exist in that month"),
        ("2026-7-5x", "unexpected text after the date: x"),
    ] {
        assert_eq!(add_task(&open(&d), "x", Some(due)).unwrap_err().msg, msg);
    }
    add_task(&open(&d), "lenient", Some("2026-7-5")).unwrap();
}

#[test]
fn tasks_tk_04() {
    let d = mini_vault();
    let v = open(&d);
    add_task(&v, "first", None).unwrap();
    add_task(&v, "second", None).unwrap();
    let t = read(&d, "Claude/Tasks.md");
    assert!(t.contains("- [ ] first\n- [ ] second\n"));
}

#[test]
fn tasks_tk_05() {
    let d = mini_vault();
    write_file(d.path(), "Claude/Inbox/todo.md", "- [ ] inbox task\n- [x] done task\n");
    let v = open(&d);
    add_task(&v, "open one", None).unwrap();
    let open_tasks = list_tasks(&v, false, None).unwrap();
    let texts: Vec<&str> = open_tasks.iter().map(|t| t["text"].as_str().unwrap()).collect();
    assert!(texts.contains(&"open one") && texts.contains(&"inbox task") && !texts.contains(&"done task"));
    let all = list_tasks(&v, true, None).unwrap();
    assert!(all.contains(&json!({"path": "Claude/Inbox/todo.md", "text": "done task", "done": true})));
}

#[test]
fn tasks_tk_06() {
    let d = mini_vault();
    write_file(d.path(), "Projects/todo.md", "- [ ] outside task\n");
    let v = open(&d);
    add_task(&v, "inside", None).unwrap();
    let tasks = list_tasks(&v, true, Some("Claude")).unwrap();
    assert!(!tasks.is_empty());
    assert!(tasks.iter().all(|t| t["path"].as_str().unwrap().starts_with("Claude/")));
}

#[test]
fn tasks_tk_07() {
    let d = mini_vault();
    add_task(&open(&d), "line one\nline two\t end", None).unwrap();
    assert_eq!(read(&d, "Claude/Tasks.md"), format!("{SEED}- [ ] line one line two end\n"));
}

/// TK-08: two open tasks, a finished one and a line that is no task, after the seed.
const BOARD: &str = "- [ ] deploy VM \u{1F4C5} 2026-07-10\n- [ ] deploy the docs\n- [x] deploy old\nA note between the tasks.\n";

fn board() -> tempfile::TempDir {
    let d = mini_vault();
    write_file(d.path(), "Claude/Tasks.md", &format!("{SEED}{BOARD}"));
    d
}

#[test]
fn tasks_tk_08() {
    let d = board();
    let v = open(&d);
    let before = read(&d, "Claude/Tasks.md");
    assert_eq!(finish_task(&v, "deploy VM", &now()).unwrap(), "- [x] deploy VM \u{1F4C5} 2026-07-10 \u{2705} 2026-07-05");
    let after = read(&d, "Claude/Tasks.md");
    assert_eq!(after, before.replace("- [ ] deploy VM \u{1F4C5} 2026-07-10\n", "- [x] deploy VM \u{1F4C5} 2026-07-10 \u{2705} 2026-07-05\n"));
    let (old, new): (Vec<&str>, Vec<&str>) = (before.split_inclusive('\n').collect(), after.split_inclusive('\n').collect());
    assert_eq!(old.len(), new.len());
    assert_eq!(old.iter().zip(&new).filter(|(a, b)| a != b).count(), 1, "one line changed, none removed");
    let open_now: Vec<String> = list_tasks(&v, false, None).unwrap().into_iter().map(|t| t["text"].as_str().unwrap().to_string()).collect();
    assert!(!open_now.iter().any(|t| t.starts_with("deploy VM")) && open_now.iter().any(|t| t == "deploy the docs"), "{open_now:?}");
}

#[test]
fn tasks_tk_09() {
    let d = board();
    let v = open(&d);
    assert_eq!(finish_task(&v, "deploy  the", &now()).unwrap(), "- [x] deploy the docs \u{2705} 2026-07-05", "the one open task that holds it");
    let before = read(&d, "Claude/Tasks.md");
    write_file(d.path(), "Claude/Tasks.md", &format!("{before}- [ ] deploy the site\n"));
    let before = read(&d, "Claude/Tasks.md");
    for (content, kind, msg) in [
        ("deploy", Kind::InvalidArgument, "2 open tasks match 'deploy': give more of the task's text"),
        ("deploy old", Kind::NotFound, "no open task in Claude/Tasks.md matches 'deploy old'"),
        ("nothing like this", Kind::NotFound, "no open task in Claude/Tasks.md matches 'nothing like this'"),
        (" \n", Kind::InvalidArgument, "a task's text is needed to finish it"),
    ] {
        let e = finish_task(&v, content, &now()).unwrap_err();
        assert_eq!((e.kind, e.msg.as_str()), (kind, msg));
        assert_eq!(read(&d, "Claude/Tasks.md"), before, "an error changes nothing: {content:?}");
    }
    let empty = mini_vault();
    assert_eq!(finish_task(&open(&empty), "anything", &now()).unwrap_err().kind, Kind::NotFound);
    assert!(!empty.path().join("Claude/Tasks.md").exists(), "no file is made for a task that is not there");
}

#[test]
fn tasks_tk_10() {
    let d = mini_vault();
    write_file(d.path(), "Claude/Tasks.md", "# Tasks\r\n- [ ] first\r\n  * [ ] last one");
    assert_eq!(finish_task(&open(&d), "last one", &now()).unwrap(), "  * [x] last one \u{2705} 2026-07-05");
    assert_eq!(read(&d, "Claude/Tasks.md"), "# Tasks\r\n- [ ] first\r\n  * [x] last one \u{2705} 2026-07-05");
    assert_eq!(finish_task(&open(&d), "first", &now()).unwrap(), "- [x] first \u{2705} 2026-07-05");
    assert_eq!(read(&d, "Claude/Tasks.md"), "# Tasks\r\n- [x] first \u{2705} 2026-07-05\r\n  * [x] last one \u{2705} 2026-07-05");
}

#[test]
fn tasks_tk_11() {
    let d = mini_vault();
    std::fs::remove_file(d.path().join("Claude/Decisions.md")).ok();
    assert_eq!(add_decision(&open(&d), "use  jiff\nfor dates", &now()).unwrap(), "- 2026-07-05 \u{2014} use jiff for dates");
    assert_eq!(read(&d, "Claude/Decisions.md"), format!("{}- 2026-07-05 \u{2014} use jiff for dates\n", enigma_mcp::conventions::DECISIONS_SEED));
}

#[test]
fn tasks_tk_12() {
    let d = mini_vault();
    write_file(d.path(), "Claude/Decisions.md", "# Decisions\n\n- 2026-01-02 \u{2014} an old line");
    let v = open(&d);
    let first = read(&d, "Claude/Decisions.md");
    add_decision(&v, "one", &now()).unwrap();
    let second = read(&d, "Claude/Decisions.md");
    add_decision(&v, "two", &now()).unwrap();
    let third = read(&d, "Claude/Decisions.md");
    assert!(second.starts_with(&first) && third.starts_with(&second), "the old file is the unchanged start of the new file");
    assert_eq!(third, format!("{first}\n- 2026-07-05 \u{2014} one\n- 2026-07-05 \u{2014} two\n"));
    let e = add_decision(&v, " \t", &now()).unwrap_err();
    assert_eq!((e.kind, e.msg.as_str()), (Kind::InvalidArgument, "a decision's text is needed to record it"));
    assert_eq!(read(&d, "Claude/Decisions.md"), third);
}


#[test]
fn tasks_tk_13() {
    // 03 §8 step 4: an editor adds no line break after the last line, and the new task must not join the owner's
    let d = mini_vault();
    write_file(d.path(), "Claude/Tasks.md", "# Tasks\n\n- [ ] buy milk");
    enigma_mcp::notes::add_task(&open(&d), "call bob", None).unwrap();
    assert_eq!(read(&d, "Claude/Tasks.md"), "# Tasks\n\n- [ ] buy milk\n- [ ] call bob\n");
}

#[test]
fn tasks_tk_14() {
    // 00 §3.2: a line also ends at a lone CR and at U+2028; the task that is named gets the tick, no other
    for end in ["\r", "\u{2028}"] {
        let d = mini_vault();
        write_file(d.path(), "Claude/Tasks.md", &format!("- [ ] first{end}- [ ] second{end}"));
        assert_eq!(finish_task(&open(&d), "second", &now()).unwrap(), "- [x] second \u{2705} 2026-07-05");
        assert_eq!(std::fs::read_to_string(d.path().join("Claude/Tasks.md")).unwrap(), format!("- [ ] first{end}- [x] second \u{2705} 2026-07-05{end}"));
    }
}
