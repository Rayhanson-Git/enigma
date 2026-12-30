//! Repository briefs (29 §3): a short facts note per listed repository, shown the first time a session touches it.
use crate::switches::Switches;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const CAP: usize = 1200;

fn dir(state: &Path) -> PathBuf {
    state.join("briefs")
}

fn name(repo: &Path) -> String {
    repo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The brief's file stem: the name plus a short hash of the listed path, so same-named repositories never share one.
fn key(repo: &Path) -> String {
    format!("{}-{}", name(repo), &crate::store::sha256_hex(repo.to_string_lossy().as_bytes())[..8])
}

/// The listed repository a path lies in, if any (whole path components).
pub fn repo_of(sw: &Switches, path: &Path) -> Option<PathBuf> {
    sw.list("repos").into_iter().map(PathBuf::from).find(|r| path.starts_with(r))
}

fn git(repo: &Path, args: &[&str]) -> String {
    std::process::Command::new("git").arg("-C").arg(repo).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// build(state) (29 §3): one facts note per listed repository, written locally with no model call → how many,
/// and for each brief that could not be written its file and the reason.
pub fn build(state: &Path) -> (usize, Vec<String>) {
    let sw = Switches::load(state);
    // a folder that cannot be made shows as the failed write of each brief
    let _ = std::fs::create_dir_all(dir(state));
    let (mut n, mut failed) = (0, Vec::new());
    for repo in sw.list("repos").into_iter().map(PathBuf::from).filter(|r| r.is_dir()) {
        let readme = ["README.md", "readme.md", "README"].iter().find_map(|f| std::fs::read_to_string(repo.join(f)).ok()).unwrap_or_default();
        let intro: String = readme.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("![") && !l.starts_with("<")).take(6).collect::<Vec<_>>().join(" ");
        let mut top: Vec<String> = std::fs::read_dir(&repo).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|f| !f.starts_with('.')).collect();
        top.sort();
        let text = format!(
            "Repository {} ({}). Branch {}; last commit: {}.\n{}\nTop level: {}.",
            name(&repo),
            repo.display(),
            git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]),
            git(&repo, &["log", "-1", "--format=%s"]),
            intro,
            top.join(", ")
        );
        let cut: String = text.chars().take(CAP).collect();
        let file = dir(state).join(format!("{}.md", key(&repo)));
        match std::fs::write(&file, cut) {
            Ok(()) => n += 1,
            Err(e) => failed.push(format!("{}: {e}", file.display())),
        }
    }
    (n, failed)
}

/// The brief of a listed repository, when built.
pub fn brief(state: &Path, repo: &Path) -> Option<String> {
    std::fs::read_to_string(dir(state).join(format!("{}.md", key(repo)))).ok()
}

/// hook first-touch (29 §3): the brief once per session for the first file touched in a listed repository.
pub fn first_touch(state: &Path, payload: &Value) -> Option<String> {
    let sw = Switches::load(state);
    if !sw.on("repo_briefs") {
        return None;
    }
    let file = payload.get("tool_input").and_then(|t| t.get("file_path").or_else(|| t.get("path"))).and_then(Value::as_str)?;
    let repo = repo_of(&sw, Path::new(file))?; // any other path: out at once, before anything is read
    let session = payload.get("session_id").and_then(Value::as_str).filter(|s| !s.is_empty() && !s.contains(['/', '\\', ':']))?;
    let seen = dir(state).join("seen").join(format!("{session}-{}", key(&repo)));
    if seen.exists() {
        return None;
    }
    let text = brief(state, &repo)?;
    // claimed before it is shown: two touches at once, or a marker that cannot be made, show it at most once
    std::fs::create_dir_all(seen.parent()?).ok()?;
    std::fs::OpenOptions::new().write(true).create_new(true).open(&seen).ok()?;
    Some(json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": format!("Enigma brief: {text}")}}).to_string())
}
