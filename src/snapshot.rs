//! The night's snapshot (37 §2): the vault, the state folder and named agent settings files copied into a dated
//! folder, with the oldest days removed. What `dev/night/snapshot.sh` does (17 §3.1), with its settings as arguments.
use jiff::civil::DateTime;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The agent settings files copied when none is named.
pub const FILES: [&str; 5] = [".claude/settings.json", ".claude/CLAUDE.md", ".codex/AGENTS.md", ".codex/hooks.json", ".codex/config.toml"];
/// What of the state folder is never copied: a lock, and the fetched models, which can be fetched again.
const LEFT_OUT: [&str; 2] = ["caretaker.lock", "models"];

pub struct Settings {
    pub vault: PathBuf,
    pub state: PathBuf,
    pub root: PathBuf,
    pub keep: usize,
    pub home: PathBuf,
    pub files: Vec<String>,
}

/// What a command of the snapshot gives: its standard output, its lines for standard error, its exit code.
pub struct Done {
    pub out: Option<String>,
    pub err: Vec<String>,
    pub code: u8,
}

fn failed(code: u8, line: String) -> Done {
    Done { out: None, err: vec![line], code }
}

/// Is any part of this path a credential file's name (17 §3.1 step 3)? Restoring an old login logs the owner out.
pub fn is_credential(entry: &str) -> bool {
    entry.split('/').any(|part| {
        let name = part.to_lowercase();
        ["auth.json", ".credentials.json", "credentials.json", ".env", ".netrc", "id_rsa", "id_ed25519"].contains(&name.as_str())
            || [".pem", ".key", ".p12", ".keychain", ".keychain-db"].iter().any(|end| name.ends_with(end))
            || ["token", "secret", "oauth", "password"].iter().any(|word| name.contains(word))
    })
}

/// Is this a snapshot's name, `{YYYY-MM-DD}_{HHMMSS}`?
fn dated(name: &str) -> bool {
    name.len() == 17
        && name.bytes().enumerate().all(|(i, c)| match i {
            4 | 7 => c == b'-',
            10 => c == b'_',
            _ => c.is_ascii_digit(),
        })
}

/// list(root): the whole snapshots, oldest first.
pub fn list(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| dated(n)).collect();
    names.sort();
    names
}

/// A folder and what is in it, or a file. A link is copied as a link and never followed.
fn copy(from: &Path, to: &Path, skip: &[&str]) -> std::io::Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() {
        #[cfg(unix)]
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
        // shortcut: on Windows a link is passed over, copy it as a link when a vault there holds one
        Ok(())
    } else if kind.is_dir() {
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let name = entry?.file_name();
            if !skip.iter().any(|left_out| name.as_os_str() == *left_out) {
                copy(&from.join(&name), &to.join(&name), &[])?;
            }
        }
        Ok(())
    } else if kind.is_file() {
        // the system's own copy: a clone where the file system can make one
        fs::copy(from, to).map(|_| ())
    } else {
        Ok(()) // a socket or a pipe is nothing to back up
    }
}

/// Removes one entry of the snapshot folder: a link as a link, a folder with what is in it. `remove_dir_all` does not
/// follow links either, so nothing outside the snapshot folder is ever reached.
fn remove(entry: &Path) {
    let _ = match fs::symlink_metadata(entry) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(entry),
        Ok(_) => fs::remove_file(entry),
        Err(_) => Ok(()),
    };
}

/// Leftover partial folders go, and the snapshots older than the newest `keep` dates, unless pinned (17 §3.1 step 4).
fn prune(root: &Path, keep: usize) {
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().ends_with(".partial") {
            remove(&entry.path());
        }
    }
    let names = list(root);
    let dates: BTreeSet<&str> = names.iter().map(|n| &n[..10]).collect();
    let kept: BTreeSet<&str> = dates.into_iter().rev().take(keep).collect();
    for name in &names {
        // a pinned snapshot is the net under something that cannot be redone, so no age removes it
        if !kept.contains(&name[..10]) && !root.join(name).join("PINNED").exists() {
            remove(&root.join(name));
        }
    }
}

/// take(settings, now) (37 §2): prints the new snapshot's path.
pub fn take(s: &Settings, now: &DateTime) -> Done {
    if s.keep == 0 {
        return failed(2, "snapshot: --keep must be a whole number above 0".into());
    }
    let place = |p: &Path| crate::vault::resolve_path(p);
    let (root, inside) = (place(&s.root), [place(&s.vault), place(&s.state)]);
    if inside.iter().any(|p| !p.as_os_str().is_empty() && (crate::vault::within(&root, p) || crate::vault::within(p, &root))) {
        return failed(2, "snapshot: the snapshot folder must lie outside the vault and the state folder".into());
    }
    let cannot = |what: &str, part: &Path| {
        remove(part);
        failed(1, format!("snapshot: cannot copy {what}"))
    };
    if !s.root.is_dir() {
        let mut make = fs::DirBuilder::new();
        make.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        if let Err(e) = make.create(&s.root) {
            return failed(1, format!("snapshot: cannot make {}: {e}", s.root.display()));
        }
    }
    let snap = s.root.join(now.strftime("%Y-%m-%d_%H%M%S").to_string());
    let part = PathBuf::from(format!("{}.partial", snap.display()));
    // names have one-second resolution; a second copy into the same folder would nest inside it
    if fs::symlink_metadata(&snap).is_ok() {
        return failed(1, format!("snapshot: {} already exists", snap.display()));
    }
    if let Err(e) = fs::create_dir(&part) {
        return failed(1, format!("snapshot: cannot make {}: {e}", part.display()));
    }
    if copy(&s.vault, &part.join("vault"), &[]).is_err() {
        return cannot("the vault", &part);
    }
    if s.state.is_dir() && copy(&s.state, &part.join("state"), &LEFT_OUT).is_err() {
        return cannot("the state folder", &part);
    }
    let mut err = Vec::new();
    for entry in &s.files {
        let from = s.home.join(entry);
        if fs::symlink_metadata(&from).is_err() {
            continue;
        }
        if from.is_dir() || is_credential(entry) {
            err.push(format!("snapshot: skipped {entry} (credential file or folder)"));
            continue;
        }
        let to = part.join("harness").join(entry);
        if to.parent().map(fs::create_dir_all).transpose().is_err() || copy(&from, &to, &[]).is_err() {
            return cannot(entry, &part);
        }
    }
    if let Err(e) = fs::rename(&part, &snap) {
        return failed(1, format!("snapshot: cannot name {}: {e}", snap.display()));
    }
    prune(&s.root, s.keep);
    Done { out: Some(snap.display().to_string()), err, code: 0 }
}

/// pin(root, name): a snapshot that no age removes; `latest` is the newest.
pub fn pin(root: &Path, name: &str) -> Done {
    let names = list(root);
    let name = if name == "latest" { names.last().cloned().unwrap_or_default() } else { name.to_string() };
    if !names.contains(&name) {
        return failed(2, format!("pin: no snapshot {name}"));
    }
    match fs::write(root.join(&name).join("PINNED"), "") {
        Ok(()) => Done { out: Some(format!("pinned {name}")), err: vec![], code: 0 },
        Err(e) => failed(1, format!("pin: cannot pin {name}: {e}")),
    }
}
