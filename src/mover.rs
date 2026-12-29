//! The link-safe mover, journal and undo (09 §4–§5).
use crate::error::{Error, Kind, Result};
use crate::graph::strip_md;
use crate::indexer::Manifest;
use crate::text::casefold;
use crate::vault::{Vault, retry};
use jiff::civil::DateTime;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const JOURNAL: &str = "organizer_journal.jsonl";
pub const LOG_NOTE: &str = "Claude/Organizer.md";
pub const LOG_SEED: &str = "# Organizer\n\nAutonomous move log and proposals. See constitution \u{2192} Organizer.\n\n## Log\n";

/// Rewrites links to old into links to new (09 §4.1), on raw bytes.
pub fn rewrite(bytes: &[u8], old: &str, new: &str) -> (Vec<u8>, usize) {
    let pat = format!("[[{}", strip_md(old)).into_bytes();
    let rep = format!("[[{}", strip_md(new)).into_bytes();
    let (mut out, mut count, mut i) = (Vec::with_capacity(bytes.len()), 0, 0);
    while i < bytes.len() {
        if bytes[i..].starts_with(&pat) && matches!(bytes.get(i + pat.len()), Some(b']' | b'|' | b'#')) {
            out.extend_from_slice(&rep);
            i += pat.len();
            count += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    (out, count)
}

fn stem_of(p: &str) -> &str {
    let name = p.rsplit('/').next().unwrap_or(p);
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

/// duplicate_stem_exists(path) (09 §4.2).
pub fn duplicate_stem_exists(v: &Vault, path: &str) -> Result<bool> {
    let want = casefold(stem_of(path));
    Ok(crate::search::walk(v, None)?.iter().filter(|(_, rel)| casefold(stem_of(rel)) == want).count() > 1)
}

/// One note whose links would change: (rel, abs).
pub type Plan = (String, PathBuf);

/// Notes whose links to old would change.
pub fn plan(v: &Vault, old: &str, new: &str) -> Result<Vec<Plan>> {
    let mut out = Vec::new();
    for (abs, rel) in crate::search::walk(v, None)? {
        let bytes = fs::read(&abs).map_err(|e| Error::io(&e, &abs))?;
        if rewrite(&bytes, old, new).1 > 0 {
            out.push((rel, abs));
        }
    }
    Ok(out)
}

/// Atomic replace through "{file name}.tmp-move".
/// With `was`, only while the file still holds those bytes.
fn replace(path: &Path, was: Option<&[u8]>, bytes: &[u8]) -> Result<()> {
    crate::faults::os("move_write").and_then(|()| crate::vault::replace_owned(path, ".tmp-move", "move_replace", was, bytes)).map_err(|e| Error::io(&e, path))
}

fn rename(from: &Path, to: &Path) -> Result<()> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::io(&e, dir))?;
    }
    // looked at last: the first look is older than the walk of the vault, and a file may have arrived there since
    // shortcut: one that arrives between this look and the rename is still replaced; use attachments::move_new if that is ever seen
    retry("move_rename", || if fs::symlink_metadata(to).is_ok() { Err(std::io::ErrorKind::AlreadyExists.into()) } else { fs::rename(from, to) }).map_err(|e| Error::io(&e, to))
}

/// move_note(old, new, protect) (09 §4.3).
pub fn move_note(v: &Vault, state_dir: &Path, old: &str, new: &str, protect: Option<&dyn Fn(&str) -> bool>) -> Result<Value> {
    let (old_abs, new_abs) = (v.resolve(old)?, v.resolve(new)?);
    if !old_abs.is_file() {
        return Err(Error::vault(format!("Cannot move: not a file: {old}")));
    }
    if new_abs.exists() {
        return Err(Error::vault(format!("Cannot move: destination exists: {new}")));
    }
    let plans = plan(v, old, new)?;
    if let Some(p) = protect {
        let hit: Vec<&str> = plans.iter().map(|(rel, ..)| rel.as_str()).filter(|r| p(r)).collect();
        if !hit.is_empty() {
            return Err(Error::new(Kind::ProtectedLink, format!("move would edit protected notes: {}", hit.join(", "))));
        }
    }
    // shortcut: a stop between this rename and the journal line (record_move) leaves a move undo_move cannot find; write the line before the move if that is ever seen
    rename(&old_abs, &new_abs)?;
    let mut written: Vec<Written> = Vec::new();
    let done = (|| -> Result<Vec<Value>> {
        let mut rewrites: Vec<Value> = Vec::new();
        for (rel, abs) in &plans {
            let target = if rel == old { new_abs.clone() } else { abs.clone() };
            // read anew: the plan is as old as the walk, and an editor or a sync client may have saved the note since
            let original = fs::read(&target).map_err(|e| Error::io(&e, &target))?;
            let (bytes, n) = rewrite(&original, old, new);
            if n > 0 {
                replace(&target, Some(&original), &bytes)?;
                written.push((target, original, bytes));
                crate::faults::at("move_rewritten");
                rewrites.push(json!({"path": rel, "count": n}));
            }
        }
        Manifest::rename_entry(state_dir, old, new)?;
        Ok(rewrites)
    })();
    match done {
        Ok(rewrites) => Ok(json!({"from": old, "to": new, "rewrites": rewrites})),
        Err(e) => {
            rollback(&written, old, new);
            let _ = rename(&new_abs, &old_abs);
            Err(e)
        }
    }
}

/// A note as move_note left it: (path, the bytes before, the bytes written).
pub type Written = (PathBuf, Vec<u8>, Vec<u8>);

/// Turns the rewritten links back (09 §4.3 step 6): the old bytes, or in a note saved since only its links.
fn rollback(written: &[Written], old: &str, new: &str) {
    for (path, before, after) in written.iter().rev() {
        let Ok(now) = fs::read(path) else { continue };
        let _ = if now == *after { replace(path, Some(&now), before) } else { replace(path, Some(&now), &rewrite(&now, new, old).0) };
    }
}

/// The ProtectedLink error's path list (09 §3 row 8).
pub fn protected_paths(e: &Error) -> Vec<String> {
    e.msg.strip_prefix("move would edit protected notes: ").map(|s| s.split(", ").map(String::from).collect()).unwrap_or_default()
}

/// reverse_rewrites(old, new, paths) (09 §4.4). Each note it wrote is added to `written`.
pub fn reverse_rewrites(v: &Vault, old: &str, new: &str, paths: &[String], written: &mut Vec<Written>) -> Result<()> {
    for p in paths {
        let abs = v.resolve(p)?;
        if !abs.is_file() {
            continue;
        }
        let bytes = fs::read(&abs).map_err(|e| Error::io(&e, &abs))?;
        let (b, n) = rewrite(&bytes, new, old);
        if n > 0 {
            replace(&abs, Some(&bytes), &b)?;
            written.push((abs, bytes, b));
        }
    }
    Ok(())
}

pub fn second_stamp(now: &DateTime) -> String {
    now.strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// Makes sure the move log note exists (create-only seed when unreadable).
pub fn ensure_log(v: &Vault) -> Result<()> {
    if v.read(LOG_NOTE).is_ok() {
        return Ok(());
    }
    match v.write(LOG_NOTE, LOG_SEED, false, false) {
        Err(e) if e.kind != Kind::NoteExists => Err(e),
        _ => Ok(()),
    }
}

fn journal_path(state_dir: &Path) -> PathBuf {
    state_dir.join(JOURNAL)
}

/// Fails unless the journal can be appended to; called before a move so no move goes unrecorded (09 §5).
pub fn journal_ready(state_dir: &Path) -> Result<()> {
    let jp = journal_path(state_dir);
    fs::OpenOptions::new().append(true).create(true).open(&jp).map(drop).map_err(|e| Error::io(&e, &jp))
}

/// record_move(record, share, neighbours) (09 §5).
pub fn record_move(v: &Vault, state_dir: &Path, rec: &Value, share: f64, neighbours: &[String], now: &DateTime) -> Result<()> {
    let ts = second_stamp(now);
    let line = json!({
        "ts": ts, "from": rec["from"], "to": rec["to"], "share": share,
        "neighbors": neighbours.iter().take(3).collect::<Vec<_>>(), "rewrites": rec["rewrites"], "undone": false,
    });
    let jp = journal_path(state_dir);
    // one write, on a line of its own also after a line that was cut short
    let own = fs::read(&jp).is_ok_and(|b| b.last().is_some_and(|c| *c != b'\n'));
    let line = format!("{}{}\n", if own { "\n" } else { "" }, crate::json::compact(&line));
    fs::OpenOptions::new().append(true).create(true).open(&jp).and_then(|mut f| f.write_all(line.as_bytes())).map_err(|e| Error::io(&e, &jp))?;
    ensure_log(v)?;
    let to = rec["to"].as_str().unwrap_or_default();
    let from = rec["from"].as_str().unwrap_or_default();
    crate::notes::append_line(v, LOG_NOTE, &format!("- {ts} \u{2014} moved [[{}|{}]] from \u{60}{from}\u{60} (share {share:.2})", strip_md(to), stem_of(to)))
}

/// The journal's lines: a line that is no record (cut short by a full disk) is carried as its own text.
fn read_journal(state_dir: &Path) -> Result<Vec<Value>> {
    let jp = journal_path(state_dir);
    let text = match fs::read_to_string(&jp) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(Error::io(&e, &jp)),
    };
    let record = |l: &str| serde_json::from_str(l).ok().filter(Value::is_object).unwrap_or_else(|| Value::String(l.into()));
    Ok(text.lines().filter(|l| !l.trim().is_empty()).map(record).collect())
}

/// undo_move(path) (09 §5).
pub fn undo_move(v: &Vault, state_dir: &Path, path: &str, now: &DateTime) -> Result<Value> {
    let mut entries = read_journal(state_dir)?;
    let Some(i) = entries.iter().rposition(|e| e["to"].as_str() == Some(path) && e["undone"] != json!(true)) else {
        return Err(Error::vault(format!("No undoable move found for: {path}")));
    };
    let from = entries[i]["from"].as_str().unwrap_or_default().to_string();
    let to = entries[i]["to"].as_str().unwrap_or_default().to_string();
    let (from_abs, to_abs) = (v.resolve(&from)?, v.resolve(&to)?);
    // an undo that was stopped half way (power, a killed server) goes on where it stood: the note is back already
    let resumed = entries[i]["undoing"] == json!(true) && !to_abs.exists() && from_abs.is_file();
    if !to_abs.is_file() && !resumed {
        return Err(Error::vault(format!("Cannot undo: file no longer at {to}")));
    }
    if from_abs.exists() && !resumed {
        return Err(Error::vault(format!("Cannot undo: original location occupied: {from}")));
    }
    // a note moved on since then is found where the later moves took it
    let now_at = |path: &str| {
        // the moved note's own link: that note is back at `from`, whatever stood there since
        if path == from {
            return from.clone();
        }
        // a later move whose own undo was stopped after its note went back is as good as undone
        let back = |e: &Value| e["undoing"] == json!(true) && e["to"].as_str().and_then(|to| v.resolve(to).ok()).is_some_and(|to| !to.exists());
        let later = entries[i + 1..].iter().filter(|e| e["undone"] != json!(true) && !back(e));
        later.fold(path.to_string(), |at, e| if e["from"] == json!(at) { e["to"].as_str().unwrap_or_default().to_string() } else { at })
    };
    let paths: Vec<String> = entries[i]["rewrites"].as_array().into_iter().flatten().filter_map(|r| r["path"].as_str().map(now_at)).collect();
    let journal = |entries: &[Value]| entries.iter().map(|e| e.as_str().map_or_else(|| crate::json::compact(e), String::from) + "\n").collect::<String>();
    let before = journal(&entries);
    if !resumed {
        entries[i]["undoing"] = json!(true);
        replace(&journal_path(state_dir), None, journal(&entries).as_bytes())?;
        if let Err(e) = rename(&to_abs, &from_abs) {
            let _ = replace(&journal_path(state_dir), None, before.as_bytes());
            return Err(e);
        }
    }
    if let Some(entry) = entries[i].as_object_mut() {
        entry.shift_remove("undoing");
    }
    entries[i]["undone"] = json!(true);
    let text = journal(&entries);
    let mut written = Vec::new();
    let done = reverse_rewrites(v, &from, &to, &paths, &mut written)
        .and_then(|()| Manifest::rename_entry(state_dir, &to, &from))
        .and_then(|()| replace(&journal_path(state_dir), None, text.as_bytes())); // temp file, then rename
    if let Err(e) = done {
        // the note goes back to where the move had put it, so that the undo can be asked for again
        rollback(&written, &to, &from);
        let _ = rename(&from_abs, &to_abs);
        let _ = Manifest::rename_entry(state_dir, &from, &to);
        let _ = replace(&journal_path(state_dir), None, before.as_bytes());
        return Err(e);
    }
    crate::graph::refresh(v, state_dir); // as after the move itself (09 §4)
    ensure_log(v)?;
    crate::notes::append_line(v, LOG_NOTE, &format!("- {} \u{2014} UNDID move of \u{60}{to}\u{60} back to \u{60}{from}\u{60}", second_stamp(now)))?;
    Ok(json!({"restored": from, "was": to}))
}
