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
    entry.split(std::path::is_separator).any(|part| {
        let name = part.to_lowercase();
        ["auth.json", ".credentials.json", "credentials.json", ".env", ".netrc", "id_rsa", "id_ed25519"].contains(&name.as_str())
            || [".pem", ".key", ".p12", ".keychain", ".keychain-db"].iter().any(|end| name.ends_with(end))
            || ["token", "secret", "oauth", "password"].iter().any(|word| name.contains(word))
    })
}

/// Does this settings file, its link followed, lie where a credential file does (17 §3.1 step 3)? The home folder's own
/// path counts for nothing.
fn leads_to_credential(file: &Path, home: &Path) -> bool {
    let real = fs::canonicalize(home).map_or_else(|_| home.to_path_buf(), crate::config::plain);
    let below = file.strip_prefix(home).or_else(|_| file.strip_prefix(&real)).unwrap_or(file);
    below.components().any(|part| is_credential(&part.as_os_str().to_string_lossy()))
}

/// The plain parts of a path under a folder; nothing for one that is empty, full, or climbs out with a `..` part, on
/// any system's way of writing it.
fn parts_of(rel: &str) -> Option<Vec<String>> {
    use std::path::Component;
    let parts: Option<Vec<String>> = Path::new(rel)
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| if let Component::Normal(part) = c { Some(part.to_string_lossy().into_owned()) } else { None })
        .collect();
    parts.filter(|parts| !parts.is_empty())
}

/// The refusal of a `--keep` of 0, or of the first `--file` entry that is no path under HOME (37 §2 point 2). Joined to
/// a folder, a full path is itself: the copy would be written over the file it is made of.
pub fn refusal(keep: usize, files: &[String]) -> Option<String> {
    if keep == 0 {
        return Some("--keep must be a whole number above 0".into());
    }
    files.iter().find(|entry| parts_of(entry).is_none()).map(|entry| format!("--file must be a path under the home folder, such as .claude/settings.json: {entry}"))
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

/// Makes a folder with the permissions of another, and its owner may always write in it (37 §2 point 4).
fn folder_like(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mode = fs::metadata(from)?.permissions().mode() & 0o7777 | 0o700;
        // made with it, so that it is never open for a moment; then set, because the umask is taken off the first
        fs::DirBuilder::new().mode(mode).create(to)?;
        // a disk that keeps no modes is no reason to have no snapshot, and what stands is never more open
        let _ = fs::set_permissions(to, fs::Permissions::from_mode(mode));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = from;
        fs::create_dir(to)
    }
}

/// Makes the folder `to` and those on the way to an entry in it, where they are not there, each like its own in `from`.
fn folders_like(from: &Path, to: &Path, way: &[String]) -> std::io::Result<()> {
    if !to.is_dir() {
        to.parent().map_or(Ok(()), fs::create_dir_all)?;
        folder_like(from, to)?;
    }
    let (mut from, mut to) = (from.to_path_buf(), to.to_path_buf());
    for part in way {
        from.push(part);
        to.push(part);
        if !to.is_dir() {
            folder_like(&from, &to)?;
        }
    }
    Ok(())
}

/// Is a folder on the way to this entry a link (37 §2.1)? The entry itself may be one.
fn behind_link(base: &Path, parts: &[String]) -> bool {
    let mut at = base.to_path_buf();
    parts.split_last().is_some_and(|(_, way)| way.iter().any(|part| {
        at.push(part);
        at.is_symlink()
    }))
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
        folder_like(from, to)?;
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
fn remove(entry: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(entry) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(entry),
        Ok(_) => fs::remove_file(entry),
        Err(_) => Ok(()),
    }
}

/// Leftover partial folders of before yesterday go, and the snapshots older than the newest `keep` dates, unless pinned
/// (17 §3.1 step 4).
fn prune(root: &Path, keep: usize) {
    // one of today or yesterday may be another snapshot's that is still being filled; asked now, the take may have begun before midnight
    let today = crate::text::now().date();
    let fresh = [today, today.yesterday().unwrap_or(today)].map(|day| day.strftime("%Y-%m-%d").to_string());
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".partial") && !fresh.iter().any(|day| name.starts_with(day.as_str())) {
            let _ = remove(&entry.path());
        }
    }
    let names = list(root);
    let dates: BTreeSet<&str> = names.iter().map(|n| &n[..10]).collect();
    let kept: BTreeSet<&str> = dates.into_iter().rev().take(keep).collect();
    for name in &names {
        // a pinned snapshot is the net under something that cannot be redone, so no age removes it
        if !kept.contains(&name[..10]) && !root.join(name).join("PINNED").exists() {
            let _ = remove(&root.join(name));
        }
    }
}

/// take(settings, now) (37 §2): prints the new snapshot's path.
pub fn take(s: &Settings, now: &DateTime) -> Done {
    if let Some(line) = refusal(s.keep, &s.files) {
        return failed(2, format!("snapshot: {line}"));
    }
    // the folders themselves: a link in their place would be copied as the link it is, with nothing in it
    let real = |p: &Path| fs::canonicalize(p).map_or_else(|_| p.to_path_buf(), crate::config::plain);
    let (vault, state) = (real(&s.vault), real(&s.state));
    // as the disk spells it, also the folder that is not there yet: a name typed in other letters is the same folder
    let place = |p: &Path| {
        let full = crate::vault::resolve_path(&std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
        let there = full.ancestors().find(|a| a.exists()).unwrap_or(&full);
        full.strip_prefix(there).map_or_else(|_| full.clone(), |rest| real(there).join(rest))
    };
    let (root, inside) = (place(&s.root), [place(&vault), place(&state)]);
    if inside.iter().any(|p| !p.as_os_str().is_empty() && (crate::vault::within(&root, p) || crate::vault::within(p, &root))) {
        return failed(2, "snapshot: the snapshot folder must lie outside the vault and the state folder".into());
    }
    let cannot = |what: &str, part: &Path| {
        let _ = remove(part);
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
    if copy(&vault, &part.join("vault"), &[]).is_err() {
        return cannot("the vault", &part);
    }
    if state.is_dir() && copy(&state, &part.join("state"), &LEFT_OUT).is_err() {
        return cannot("the state folder", &part);
    }
    let mut err = Vec::new();
    for entry in &s.files {
        let from = s.home.join(entry);
        match fs::metadata(&from) {
            Ok(_) => {}
            // not there, or a link that leads nowhere
            Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => continue,
            // one settings file is no reason for a night without a snapshot
            Err(e) => {
                err.push(format!("snapshot: skipped {entry} ({e})"));
                continue;
            }
        }
        // an agent's settings file may be a link into a dotfiles folder: what is backed up is the file it names
        let linked = from.is_symlink();
        let from = real(&from);
        if from.is_dir() || is_credential(entry) || (linked && leads_to_credential(&from, &s.home)) {
            err.push(format!("snapshot: skipped {entry} (credential file or folder)"));
            continue;
        }
        let to = part.join("harness").join(entry);
        let mut way = parts_of(entry).unwrap_or_default();
        way.pop();
        if folders_like(&s.home, &part.join("harness"), &way).is_err() || copy(&from, &to, &[]).is_err() {
            return cannot(entry, &part);
        }
    }
    // on Windows a scanner may hold a file of the fresh copy for a moment
    if let Err(e) = crate::vault::retry("snapshot_name", || fs::rename(&part, &snap)) {
        let _ = remove(&part);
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

/// What `restore` is asked for (37 §2.1).
pub struct Restore<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub rel: &'a str,
    pub apply: bool,
}

/// Do the two files hold the same bytes? Read in pieces: an attachment can be larger than memory should hold twice.
fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (std::io::BufReader::new(fs::File::open(a)?), std::io::BufReader::new(fs::File::open(b)?));
    let (mut one, mut other) = ([0u8; 65536], [0u8; 65536]);
    loop {
        let n = a.read(&mut one)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut other[..n])?;
        if one[..n] != other[..n] {
            return Ok(false);
        }
    }
}

/// Are the two entries the same file, or the same link? Two folders are compared by `differences`.
fn same_entry(a: &Path, b: &Path) -> bool {
    let kind = |p: &Path| fs::symlink_metadata(p).map(|m| m.file_type());
    match (kind(a), kind(b)) {
        (Ok(x), Ok(y)) if x.is_symlink() || y.is_symlink() => x.is_symlink() && y.is_symlink() && fs::read_link(a).ok() == fs::read_link(b).ok(),
        (Ok(x), Ok(y)) if x.is_file() && y.is_file() => same_bytes(a, b).unwrap_or(false),
        _ => false,
    }
}

/// What `diff -rq` prints for two folders: one line for each entry that is in one only, or in both with other bytes.
fn differences(theirs: &Path, ours: &Path, lines: &mut Vec<String>) {
    let names = |dir: &Path| -> BTreeSet<std::ffi::OsString> { fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name()).collect() };
    let (in_theirs, in_ours) = (names(theirs), names(ours));
    let is_dir = |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
    for name in in_theirs.union(&in_ours) {
        let (a, b) = (theirs.join(name), ours.join(name));
        match (in_theirs.contains(name), in_ours.contains(name)) {
            (true, false) => lines.push(format!("Only in {}: {}", theirs.display(), name.to_string_lossy())),
            (false, true) => lines.push(format!("Only in {}: {}", ours.display(), name.to_string_lossy())),
            _ if is_dir(&a) && is_dir(&b) => differences(&a, &b, lines),
            _ if same_entry(&a, &b) => {}
            _ => lines.push(format!("Files {} and {} differ", a.display(), b.display())),
        }
    }
}

/// How a move failed.
enum Unmoved {
    /// Nothing was moved.
    Whole,
    /// The copy is whole, and what it was made of could not be removed, or not all of it.
    Partly,
}

/// Moves an entry to a place where nothing is; across volumes, where a rename cannot, it is copied and then removed.
/// Any other failed rename moves nothing: a folder that cannot be renamed is one whose files must not go either.
fn move_entry(from: &Path, to: &Path) -> Result<(), Unmoved> {
    match crate::faults::os("restore_move").and_then(|()| fs::rename(from, to)) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices && fs::symlink_metadata(to).is_err() => {}
        Err(_) => return Err(Unmoved::Whole),
    }
    if copy(from, to, &[]).is_err() {
        let _ = remove(to);
        return Err(Unmoved::Whole);
    }
    remove(from).map_err(|_| Unmoved::Partly)
}

/// restore(settings, what, now) (37 §2.1): one file or folder of a snapshot, shown beside the present one or put back.
pub fn restore(s: &Settings, r: &Restore, now: &DateTime) -> Done {
    let Some(parts) = parts_of(r.rel) else {
        return failed(2, "restore: bad path".into());
    };
    let base = match r.kind {
        "vault" => &s.vault,
        "state" => &s.state,
        "harness" => &s.home,
        _ => return failed(2, "restore: KIND is vault, state or harness".into()),
    };
    // with no folder to put it under, the target would be a path in whatever folder the command was started from
    if base.as_os_str().is_empty() {
        return failed(2, format!("restore: the {} folder is not known; name it with --state-dir", r.kind));
    }
    let rel = r.rel;
    if r.kind == "harness" && is_credential(&parts.join("/")) {
        return failed(2, format!("restore: refusing credential file {rel}"));
    }
    let names = list(&s.root);
    let name = if r.name == "latest" { names.last().cloned().unwrap_or_default() } else { r.name.to_string() };
    if !names.contains(&name) {
        return failed(2, format!("restore: no snapshot {name}"));
    }
    let inside: PathBuf = parts.iter().collect();
    let (src, dst) = (s.root.join(&name).join(r.kind).join(&inside), base.join(&inside));
    let held = s.root.join(&name).join(r.kind);
    // a linked folder is kept as a link, so what lies behind it is the live file and was never copied
    let Some(kind) = fs::symlink_metadata(&src).ok().filter(|_| !behind_link(&held, &parts)).map(|m| m.file_type()) else {
        return failed(2, format!("restore: {rel} is not in {name}/{}", r.kind));
    };
    // a settings folder in the home folder may be a link: there it is ordinary
    if r.kind != "harness" && behind_link(base, &parts) {
        return failed(2, format!("restore: {rel} lies behind a link in the {} folder; nothing was changed", r.kind));
    }
    // a snapshot holds only the listed files; putting a folder back would swap a whole settings folder for those few
    if r.kind == "harness" && kind.is_dir() {
        return failed(2, "restore: harness files are restored one at a time".into());
    }
    if r.kind == "harness" && kind.is_symlink() {
        return failed(2, format!("restore: {rel} is only a link in {name}; there is no copy to put back"));
    }
    // a linked settings file is put back where the link leads, so the link stays (37 §2.1)
    let dst = if r.kind == "harness" && dst.is_symlink() { fs::canonicalize(&dst).map_or(dst, crate::config::plain) } else { dst };
    if r.kind == "harness" && leads_to_credential(&dst, base) {
        return failed(2, format!("restore: refusing credential file {rel}"));
    }
    if r.kind == "harness" && dst.is_dir() {
        return failed(2, format!("restore: {rel} is a folder now; nothing was changed"));
    }
    let present = fs::symlink_metadata(&dst).is_ok();
    // 27 §7.4: the answers cannot be made again, and with an older copy a later no is gone
    let looks = Path::new(crate::gate::DIR).join(crate::look::LOOKS);
    // in small letters: a disk may take GATE for gate
    let answers = r.kind == "state" && looks.starts_with(inside.to_string_lossy().to_lowercase()) && base.join(&looks).exists() && !same_entry(&held.join(&looks), &base.join(&looks));
    let err: Vec<String> = answers
        .then(|| format!("restore: {rel} holds your answers about pictures: with the ones of {name}, a no given since no longer holds; what is replaced is kept in {}", s.root.join("replaced").display()))
        .into_iter()
        .collect();
    if !r.apply {
        let mut lines = Vec::new();
        if !present {
            lines.extend([format!("absent: {}", dst.display()), format!("snapshot copy: {}", src.display())]);
        } else if kind.is_dir() && dst.is_dir() && !dst.is_symlink() {
            differences(&src, &dst, &mut lines);
        } else if !same_entry(&src, &dst) {
            // shortcut: the lines that differ are not shown (no text comparison is built in); show them when one is
            lines.extend([format!("differs: {}", dst.display()), format!("snapshot copy: {}", src.display())]);
        }
        return Done { out: Some(if lines.is_empty() { "same".into() } else { lines.join("\n") }), err, code: 0 };
    }
    if let Err(e) = crate::config::refuse_live(&dst) {
        return failed(1, format!("restore: {e}"));
    }
    // the copy is made beside the target first, under a hidden name: when it fails, the target is still what it was
    let folder = dst.parent().unwrap_or(base).to_path_buf();
    let new = folder.join(format!(".{}.enigma-restore.{}", dst.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    if folders_like(&held, base, &parts[..parts.len() - 1]).and_then(|()| copy(&src, &new, &[])).is_err() {
        let _ = remove(&new);
        return failed(1, format!("restore: cannot copy {rel} from {name}; nothing was changed"));
    }
    let kept = present.then(|| s.root.join("replaced").join(format!("{}-{}", now.strftime("%Y-%m-%d_%H%M%S"), std::process::id())).join(r.kind).join(&inside));
    // a present entry that is not whole any more is named with the place where the whole of it is
    let missing = |kept: &Path| format!("part or all of the present {rel} is missing there; the whole of it is {}", kept.display());
    if let Some(kept) = &kept {
        let moved = kept.parent().map(fs::create_dir_all).transpose().map_err(|_| Unmoved::Whole).and_then(|_| move_entry(&dst, kept));
        if let Err(how) = moved {
            let _ = remove(&new);
            let rest = if matches!(how, Unmoved::Whole) { "nothing was changed".to_string() } else { missing(kept) };
            return failed(1, format!("restore: cannot keep the present {rel}; {rest}"));
        }
    }
    if crate::faults::os("restore_place").and_then(|()| fs::rename(&new, &dst)).is_err() {
        let back = kept.as_ref().filter(|kept| matches!(move_entry(kept, &dst), Err(Unmoved::Whole)));
        let _ = remove(&new);
        let rest = back.map_or("nothing was changed".to_string(), |kept| missing(kept));
        return failed(1, format!("restore: cannot put {rel} in place; {rest}"));
    }
    Done { out: Some(format!("restored {}", dst.display())), err, code: 0 }
}

