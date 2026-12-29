//! Read guards (24 §2): an unreadable or not-downloaded note is skipped and counted, never failed on or deleted.
use crate::error::{Error, Result};
use crate::vault::{Vault, read_lenient};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

// shortcut: one list per process, so two tool calls at the same moment may share a notice; per-call counts if that confuses an agent
static SKIPPED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
/// The scan hash of a skipped note: never pending, never deleted (24 §2 rule 2).
pub const SKIPPED_HASH: &str = "-";
const PLACEHOLDER: &str = ".icloud";
const STATUS_MAX: usize = 2048;
const SKIPPED_DIRS: [&str; 3] = [".obsidian", ".trash", ".git"];

/// Reads the switches for this call (22 §1) and starts a fresh count.
pub fn refresh(state: &Path) {
    crate::switches::refresh_call(state);
    lock().clear();
}

pub fn active() -> bool {
    crate::switches::call_on("guards")
}

fn lock() -> std::sync::MutexGuard<'static, BTreeSet<PathBuf>> {
    SKIPPED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Counts a note that could not be read, once however often a call comes to it.
pub fn skip(abs: &Path) {
    lock().insert(abs.to_path_buf());
}

pub fn skipped() -> usize {
    lock().len()
}

/// Is the file a dataless iCloud file (its bytes are not on this Mac)?
pub fn dataless(abs: &Path) -> bool {
    std::fs::symlink_metadata(abs).is_ok_and(|m| dataless_file(&m))
}

/// The same from a file's metadata already at hand.
pub fn dataless_file(m: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "macos")]
    let flagged = {
        use std::os::macos::fs::MetadataExt;
        const SF_DATALESS: u32 = 0x4000_0000;
        m.st_flags() & SF_DATALESS != 0
    };
    #[cfg(not(target_os = "macos"))]
    let flagged = {
        let _ = m;
        false
    };
    // no test can set the flag, so the suite's fault hook can say it for a file; it is nothing in any other build
    flagged || crate::faults::hit("dataless").is_some()
}

/// A walked note's text; None when the guards skipped it (counted). Without the guards, today's error.
pub fn read(abs: &Path) -> Result<Option<String>> {
    if !active() {
        return read_lenient(abs).map(Some);
    }
    if !dataless(abs)
        && let Ok(text) = read_lenient(abs)
    {
        return Ok(Some(text));
    }
    skip(abs);
    Ok(None)
}

/// read for a walked note of a tool that only reads: its kept text while the note cache has it (04 §9 rule 7).
pub fn read_walked(root: &Path, abs: &Path, rel: &str) -> Result<Option<String>> {
    match crate::note_cache::reuse(root, abs, rel) {
        Some(text) => Ok(Some(text)),
        None => read(abs),
    }
}

/// Does the guarded read of this file fail? (Counts nothing.)
pub fn unreadable(abs: &Path) -> bool {
    dataless(abs) || std::fs::File::open(abs).and_then(|mut f| std::io::Read::read(&mut f, &mut [0u8; 1])).is_err()
}

pub fn notice() -> Option<String> {
    let n = skipped();
    (active() && n > 0).then(|| format!("{n} note(s) could not be read and were skipped; nothing was counted as deleted"))
}

/// search_brain's hits with the guards' notice on the first (24 §2 rule 1): the first note (32 §6 step 3).
pub fn with_notice(hits: Vec<Value>) -> Vec<Value> {
    with_notice_placed(hits, &Default::default())
}

/// with_notice for a result in which a picture `placed` conversations (33 §5 step 7): the notice goes on none of them.
pub fn with_notice_placed(mut hits: Vec<Value>, placed: &std::collections::HashSet<String>) -> Vec<Value> {
    if let Some(n) = notice() {
        let first = crate::search::notice_item(&mut hits, placed);
        let joined = match first.get("notice").and_then(Value::as_str) {
            Some(old) => format!("{old}; {n}"),
            None => n,
        };
        first["notice"] = json!(joined);
    }
    hits
}

/// list_tasks' items with the guards' notice as a last item.
pub fn with_notice_item(mut items: Vec<Value>) -> Vec<Value> {
    items.extend(notice().map(|n| json!({"notice": n})));
    items
}

/// The note an iCloud placeholder file stands for: `dir/.Note.md.icloud` → `dir/Note.md`.
pub fn waiting_note(rel: &str) -> Option<String> {
    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    let note = name.strip_prefix('.').and_then(|n| n.strip_suffix(PLACEHOLDER)).filter(|n| crate::vault::is_md(n))?;
    Some(if dir.is_empty() { note.to_string() } else { format!("{dir}/{note}") })
}

/// What a full walk could not see (24 §2 rule 3): (folders it could not read, notes waiting in iCloud).
pub fn blind_spots(v: &Vault) -> (Vec<String>, Vec<String>) {
    let (mut errors, mut waiting) = (vec![], vec![]);
    let walker = walkdir::WalkDir::new(&v.root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| !(e.file_type().is_dir() && e.file_name().to_str().is_some_and(|n| SKIPPED_DIRS.contains(&n))));
    for entry in walker {
        match entry {
            Err(e) => errors.push(e.path().map(|p| v.rel_of(p)).unwrap_or_else(|| e.to_string())),
            Ok(e) => {
                waiting.extend(waiting_note(&v.rel_of(e.path())));
            }
        }
    }
    (errors, waiting)
}

/// The refusal of 24 §2 rule 3 when a walk was blind somewhere.
pub fn refuse_blind(errors: &[String]) -> Result<()> {
    match errors.first() {
        None => Ok(()),
        Some(first) => Err(Error::vault(format!(
            "a folder could not be read ({first}{}); nothing is counted as deleted tonight",
            if errors.len() > 1 { format!(" and {} more", errors.len() - 1) } else { String::new() }
        ))),
    }
}

/// librarian_status (24 §2 rule 5): at most 2,048 bytes with the guards on; the whole state without.
pub fn status(state: &Path) -> Result<Value> {
    let mut full = crate::librarian::status(state)?;
    if let Value::Object(m) = &mut full
        && crate::switches::Switches::load(state).mode("router") != "off"
    {
        m.insert("lanes".into(), json!(crate::search::lanes_line(state))); // 30 §6
    }
    if let (Value::Object(m), Some(line)) = (&mut full, crate::agents::status_line(state)) {
        m.insert("agents".into(), json!(line)); // 27 §9 step 9
    }
    if !active() {
        return Ok(full);
    }
    let mut out = Map::new();
    for key in ["status", "last_sweep", "steps", "lanes", "agents"] {
        if let Some(v) = full.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    if let Some(Value::Object(h)) = full.get("health") {
        let small: Map<String, Value> = h.iter().filter(|(_, v)| v.is_number() || v.is_boolean() || v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect();
        out.insert("health".into(), Value::Object(small));
    }
    if let Some(Value::Object(e)) = full.get("errors") {
        out.insert("errors_in".into(), json!(e.keys().collect::<Vec<_>>()));
    }
    out.insert("detail".into(), json!(crate::librarian::state_path(state)));
    for key in ["errors_in", "health", "steps", "detail"] {
        if Value::Object(out.clone()).to_string().len() <= STATUS_MAX {
            break;
        }
        out.remove(key);
    }
    Ok(Value::Object(out))
}
