//! The personal profile (23 §2): published by typed confirmation, withdrawn by one command, shown only where it is safe.
use crate::switches::Switches;
use std::path::{Path, PathBuf};

pub const CAP: usize = 8500;
pub const END: &str = "[enigma: end of personal profile]";
const ANCESTORS: usize = 8;

pub fn file(state: &Path) -> PathBuf {
    state.join("profile").join("personal.md")
}

fn stamp() -> String {
    crate::text::now().strftime("%Y%m%d-%H%M%S").to_string()
}

/// Moves the published profile into `profile/{folder}/` (nothing is deleted) → where it went.
fn set_aside(state: &Path, folder: &str) -> std::io::Result<Option<PathBuf>> {
    set_aside_as(state, folder, true)
}

/// The published profile kept in `folder` under a dated name: moved there, or copied when it stays published.
fn set_aside_as(state: &Path, folder: &str, moved: bool) -> std::io::Result<Option<PathBuf>> {
    let current = file(state);
    if !current.exists() {
        return Ok(None);
    }
    let dir = state.join("profile").join(folder);
    std::fs::create_dir_all(&dir)?;
    let mut to = dir.join(format!("personal-{}.md", stamp()));
    for n in 2.. {
        if !to.exists() {
            break;
        }
        to = dir.join(format!("personal-{}-{n}.md", stamp()));
    }
    if moved {
        crate::vault::retry("state_replace", || std::fs::rename(&current, &to))?;
    } else {
        std::fs::copy(&current, &to)?;
        crate::config::owner_only(&to, 0o600)?;
    }
    Ok(Some(to))
}

/// Checks a draft (23 §2): UTF-8 and at most CAP characters → its text.
pub fn check(draft: &Path) -> Result<String, String> {
    let bytes = std::fs::read(draft).map_err(|e| format!("{e}: {}", draft.display()))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8 text", draft.display()))?;
    let n = text.chars().count();
    if n > CAP {
        return Err(format!("{} has {n} characters; the personal profile may have at most {CAP}", draft.display()));
    }
    Ok(text)
}

/// publish(state, text) once the owner typed the confirmation.
pub fn publish(state: &Path, text: &str) -> std::io::Result<PathBuf> {
    let target = file(state);
    std::fs::create_dir_all(target.parent().expect("has a parent"))?;
    crate::config::owner_only(&state.join("profile"), 0o700)?;
    // written first, and the present one copied aside, not moved: a publication that fails leaves it published
    let tmp = target.with_extension("md.tmp");
    crate::vault::write_synced(&tmp, text).and_then(|_| crate::config::owner_only(&tmp, 0o600))?;
    let done = set_aside_as(state, "replaced", false).and_then(|_| crate::vault::retry("state_replace", || std::fs::rename(&tmp, &target)));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map(|_| target)
}

pub fn withdraw(state: &Path) -> std::io::Result<Option<PathBuf>> {
    if !file(state).exists() {
        return Ok(None);
    }
    // in turn with the night, which would else publish what it read before the withdrawal (28 §2)
    let _turn = crate::focus::turn(state).map_err(|e| std::io::Error::other(e.msg))?;
    set_aside(state, "withdrawn")
}

/// The published text when it may be used: present, UTF-8 and within the cap.
pub fn published(state: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file(state)).ok()?;
    (text.chars().count() <= CAP).then_some(text)
}

/// Is a command line that of a `claude` program run headless (23 §2.1 rule 6)?
pub fn headless_claude(args: &str) -> bool {
    let words: Vec<&str> = args.split_whitespace().collect();
    words.iter().any(|w| *w == "claude" || w.ends_with("/claude")) && words.iter().any(|w| *w == "-p" || *w == "--print")
}

/// The command lines of this process's ancestors, nearest first, at most 8; None where they cannot be read.
#[cfg(not(unix))]
pub fn ancestors() -> Option<Vec<String>> {
    None
}

/// The command lines of this process's ancestors, nearest first, at most 8; None where they cannot be read.
#[cfg(unix)]
pub fn ancestors() -> Option<Vec<String>> {
    ancestors_from(std::os::unix::process::parent_id(), &|pid| {
        let o = std::process::Command::new("/bin/ps").args(["-o", "ppid=,args=", "-p", &pid.to_string()]).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    })
}

/// The walk of ancestors() from the parent `pid`; `ps(pid)` is a process's `ppid args` line, None when it cannot be read.
/// Only a complete walk, to pid 1 or 8 levels, is an answer (23 §2.1 rule 6).
pub fn ancestors_from(mut pid: u32, ps: &dyn Fn(u32) -> Option<String>) -> Option<Vec<String>> {
    if pid <= 1 {
        return None; // the parent has gone: the hook was handed to the first process
    }
    let mut out = vec![];
    while out.len() < ANCESTORS && pid > 1 {
        let line = ps(pid)?;
        let (ppid, args) = line.trim().split_once(' ')?;
        out.push(args.trim().to_string());
        pid = ppid.trim().parse().ok()?;
    }
    Some(out)
}

/// May this session get the personal profile (23 §2.1)? Err names the first rule that says no.
pub fn allowed(sw: &Switches, source: Option<&str>, var: &dyn Fn(&str) -> Option<String>, names: &[String], ancestors: Option<&[String]>) -> Result<(), &'static str> {
    if !sw.on("personal") {
        return Err("switched off");
    }
    if var("ENIGMA_CHILD").is_some_and(|v| !v.is_empty()) {
        return Err("an Enigma child process");
    }
    if names.iter().any(|n| n.starts_with("OPENCLAW")) {
        return Err("launched by OpenClaw");
    }
    if !matches!(source, Some("startup" | "clear" | "compact")) {
        return Err("not a fresh context");
    }
    let entry = var("CLAUDE_CODE_ENTRYPOINT").unwrap_or_default();
    if entry.is_empty() || !sw.list("personal_entrypoints").contains(&entry) {
        return Err("entrypoint not allowed");
    }
    let ancestors = match ancestors {
        None => return Err("cannot tell whether the run is headless"),
        Some(a) if a.iter().any(|a| headless_claude(a)) => return Err("a headless run"),
        Some(a) => a,
    };
    // 23 §2.1 rule 7: the owner's rules from the canary
    let holds = |item: &str| match item.split_once('=') {
        Some((name, value)) => var(name).as_deref() == Some(value),
        None => var(item).is_some(),
    };
    if !sw.list("personal_require").iter().all(|i| holds(i)) {
        return Err("a required variable is missing");
    }
    // set and empty is set: on the side of saying no
    if sw.list("personal_deny").iter().any(|i| holds(i) || names.contains(i)) {
        return Err("a denied variable is set");
    }
    let denied = sw.list("personal_deny_ancestors");
    // two words: the second is the program an interpreter runs; an argument there only withholds the profile
    let named = |line: &str, name: &str| line.split_whitespace().take(2).any(|w| w == name || w.ends_with(&format!("/{name}")));
    if ancestors.iter().any(|a| denied.iter().any(|d| named(a, d))) {
        return Err("a denied parent program");
    }
    Ok(())
}
