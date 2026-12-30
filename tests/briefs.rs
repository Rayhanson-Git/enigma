//! acceptance/briefs.yaml
mod common;
use enigma_mcp::briefs;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn setup() -> (tempfile::TempDir, tempfile::TempDir, std::path::PathBuf) {
    let st = tempfile::tempdir().unwrap();
    let repos = tempfile::tempdir().unwrap();
    let repo = repos.path().canonicalize().unwrap().join("Gizmo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("README.md"), format!("# Gizmo\n\nGizmo turns {} into widgets.\n", "sprockets ".repeat(300))).unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"repo_briefs": "on", "repos": [repo]}).to_string()).unwrap();
    assert_eq!(briefs::build(st.path()), (1, vec![]));
    (st, repos, repo)
}

fn touch(st: &tempfile::TempDir, session: &str, file: &str) -> Option<String> {
    briefs::first_touch(st.path(), &json!({"session_id": session, "tool_name": "Read", "tool_input": {"file_path": file}}))
}

#[test]
fn briefs_bf_01_and_03() {
    let (st, _repos, repo) = setup();
    let note = briefs::brief(st.path(), &repo).unwrap();
    assert!(note.starts_with("Repository Gizmo") && note.chars().count() <= 1200, "{}", note.chars().count());
    let inside = repo.join("src/main.rs").to_string_lossy().into_owned();
    let first: Value = serde_json::from_str(&touch(&st, "s1", &inside).expect("a brief")).unwrap();
    assert!(first["hookSpecificOutput"]["additionalContext"].as_str().unwrap().starts_with("Enigma brief: Repository Gizmo"));
    assert!(touch(&st, "s1", &inside).is_none());
    assert!(touch(&st, "s2", &inside).is_some());
    assert!(touch(&st, "s3", "/tmp/elsewhere/file.rs").is_none());
}

#[test]
fn briefs_bf_02() {
    let (st, _repos, repo) = setup();
    enigma_mcp::profile::publish(st.path(), &"é".repeat(8495)).unwrap();
    let mut sw: Value = serde_json::from_str(&std::fs::read_to_string(st.path().join("switches.json")).unwrap()).unwrap();
    sw["personal"] = json!("on");
    sw["personal_entrypoints"] = json!(["cli"]);
    std::fs::write(st.path().join("switches.json"), sw.to_string()).unwrap();
    let vault = common::mini_vault();
    let mut c = Command::new(common::bin());
    c.args(["hook", "session-start"]).env("ENIGMA_VAULT_PATH", vault.path()).env("ENIGMA_STATE_DIR", st.path()).env("CLAUDE_CODE_ENTRYPOINT", "cli").env_remove("ENIGMA_CHILD");
    for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("OPENCLAW") || (k.starts_with("CLAUDE_CODE_") && k != "CLAUDE_CODE_ENTRYPOINT")) {
        c.env_remove(k);
    }
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(json!({"cwd": repo, "source": "startup"}).to_string().as_bytes()).unwrap();
    let out = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    assert!(out.contains("Repository Gizmo"), "{}", &out[out.len().saturating_sub(300)..]);
    assert!(out.chars().count() <= 9500, "{}", out.chars().count());
}

#[test]
fn briefs_bf_04() {
    let st = tempfile::tempdir().unwrap();
    let repos = tempfile::tempdir().unwrap();
    let (a, b) = (repos.path().canonicalize().unwrap().join("work/app"), repos.path().canonicalize().unwrap().join("side/app"));
    for r in [&a, &b] {
        std::fs::create_dir_all(r).unwrap();
    }
    std::fs::write(st.path().join("switches.json"), json!({"repo_briefs": "on", "repos": [a, b]}).to_string()).unwrap();
    assert_eq!(briefs::build(st.path()), (2, vec![]));
    for r in [&a, &b] {
        let out: Value = serde_json::from_str(&touch(&st, "s1", &r.join("main.rs").to_string_lossy()).expect("its own brief")).unwrap();
        assert!(out["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains(&format!("({})", r.display())), "{out}");
    }
}

#[test]
fn briefs_bf_06() {
    let st = tempfile::tempdir().unwrap();
    let repos = tempfile::tempdir().unwrap();
    let (a, b) = (repos.path().canonicalize().unwrap().join("alpha"), repos.path().canonicalize().unwrap().join("beta"));
    for r in [&a, &b] {
        std::fs::create_dir_all(r).unwrap();
    }
    std::fs::write(st.path().join("switches.json"), json!({"repo_briefs": "on", "repos": [a, b]}).to_string()).unwrap();
    assert_eq!(briefs::build(st.path()), (2, vec![]));
    // a folder where alpha's brief belongs: that one cannot be written, beta's still is
    let dir = st.path().join("briefs");
    let alpha = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("alpha-")).unwrap();
    std::fs::remove_file(&alpha).unwrap();
    std::fs::create_dir(&alpha).unwrap();
    let (written, failed) = briefs::build(st.path());
    assert_eq!((written, failed.len()), (1, 1), "{failed:?}");
    assert!(failed[0].starts_with(&format!("{}: ", alpha.display())) && failed[0].len() > alpha.display().to_string().len() + 2, "{failed:?}");
}

#[test]
fn briefs_bf_05() {
    // 29 §3: once per session, so a marker that cannot be made never repeats the brief on every touch
    let (st, _repos, repo) = setup();
    std::fs::write(st.path().join("briefs/seen"), "").unwrap();
    let inside = repo.join("src/main.rs").to_string_lossy().into_owned();
    assert!(touch(&st, "s1", &inside).is_none());
    assert!(touch(&st, "s1", &inside).is_none());
}

#[test]
fn briefs_bf_07() {
    // 29 §3: the marker is named after the session, so an id that would name a file elsewhere gets no brief
    let (st, _repos, repo) = setup();
    let inside = repo.join("src/main.rs").to_string_lossy().into_owned();
    for id in ["a/b", "a\\b", "C:b"] {
        assert!(touch(&st, id, &inside).is_none(), "{id}");
    }
    assert!(!st.path().join("briefs/seen").exists());
}
