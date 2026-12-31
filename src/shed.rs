//! The shed (24 §4): every file in one drawer, and the attended retraction of notes that are no longer read.
use crate::error::{Error, Kind as ErrKind, Result};
use crate::indexer::Manifest;
use crate::passages::{Kind, kind};
use crate::vault::Vault;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const UNDO: &str = "shed-undo";
const GRAPH: &str = "Claude/Graph";

fn scanned(k: Kind) -> bool {
    matches!(k, Kind::Note | Kind::Session | Kind::Chat)
}

/// shed (24 §4 rule 4).
pub fn drawers(v: &Vault, state: &Path) -> Result<Value> {
    let mut counts: Map<String, Value> = ["chat", "entity", "session", "instruction", "derived", "media", "note"].iter().map(|k| ((*k).into(), json!(0))).collect();
    let mut files = 0u64;
    let mut walked = crate::search::walk(v, None)?;
    walked.extend(crate::search::walk_files(v, None, false)?);
    for (abs, rel) in &walked {
        let text = if crate::vault::is_md(rel) { std::fs::read(abs).ok().map(|b| String::from_utf8_lossy(&b).into_owned()) } else { None };
        let name = kind(rel, text.as_deref()).name();
        // a kind this list does not name (a transcript, 36) gets its key when the vault holds one
        let before = counts.get(name).and_then(Value::as_u64).unwrap_or(0);
        counts.insert(name.into(), json!(before + 1));
        files += 1;
    }
    Ok(json!({"drawers": counts, "files": files, "reclassified": reclassified(state)?}))
}

/// The notes the manifest tracks whose kind is no longer scanned (24 §4 rule 4), sorted.
pub fn reclassified(state: &Path) -> Result<Vec<String>> {
    let m = Manifest::load(state)?;
    let tracked: BTreeSet<&String> = m.hashes.keys().chain(m.failures.keys()).collect();
    Ok(tracked.into_iter().filter(|p| !scanned(kind(p, None))).cloned().collect())
}

fn expected(file: &Path) -> Result<BTreeSet<String>> {
    let text = std::fs::read_to_string(file).map_err(|e| Error::io(&e, file))?;
    Ok(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    for e in walkdir::WalkDir::new(from).into_iter() {
        let e = e.map_err(|e| Error::new(ErrKind::IoError, e.to_string()))?;
        let dest = to.join(e.path().strip_prefix(from).unwrap_or(e.path()));
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&dest).map_err(|er| Error::io(&er, &dest))?;
        } else {
            std::fs::copy(e.path(), &dest).map_err(|er| Error::io(&er, &dest))?;
        }
    }
    Ok(())
}

/// The attended retraction (24 §4 rule 5) → its report; Err InvalidArgument when the list is not the expected one.
pub fn retract(v: &Vault, state: &Path, expect: &Path, apply: bool) -> Result<Value> {
    let want = expected(expect)?;
    // with --apply the list is read under the lock, so no other caretaker changes it between the check and the work
    let _lock = if apply { Some(crate::lock::acquire(state)?) } else { None };
    let list: BTreeSet<String> = reclassified(state)?.into_iter().collect();
    let equal = list == want;
    if !apply {
        return Ok(json!({"list": list, "equal": equal}));
    }
    if !equal {
        return Err(Error::invalid(format!("the list of {} note(s) is not the expected list of {}; nothing was changed", list.len(), want.len())));
    }
    let stamp = crate::text::now().strftime("%Y%m%d-%H%M%S").to_string();
    // made under a name `newest` skips, and given its stamp only once whole: a failed copy is never undone to
    let partial = state.join(UNDO).join(format!(".partial-{stamp}"));
    let undo = state.join(UNDO).join(&stamp);
    std::fs::create_dir_all(&partial).map_err(|e| Error::io(&e, &partial))?;
    for f in ["manifest.json", "graph.db"] {
        if state.join(f).is_file() {
            std::fs::copy(state.join(f), partial.join(f)).map_err(|e| Error::io(&e, &partial.join(f)))?;
        }
    }
    let graph = v.root.join(GRAPH);
    if graph.is_dir() {
        copy_tree(&graph, &partial.join(GRAPH))?;
    }
    crate::vault::retry("state_replace", || std::fs::rename(&partial, &undo)).map_err(|e| Error::io(&e, &undo))?;
    let notes: Vec<String> = list.iter().cloned().collect();
    let removed = crate::cleanup::retract_notes(v, state, &notes)?;
    crate::graph::rebuild(v, &state.join("graph.db"))?;
    Ok(json!({"retracted_notes": notes.len(), "removed_mentions": removed, "undo": undo}))
}

fn newest(state: &Path) -> Result<PathBuf> {
    let dir = state.join(UNDO);
    let mut runs: Vec<PathBuf> = std::fs::read_dir(&dir).map_err(|e| Error::io(&e, &dir))?.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    runs.sort();
    runs.pop().ok_or_else(|| Error::vault("there is no shed undo copy"))
}

/// Undo (24 §4 rule 6) → the files that differ, put back when `apply`.
pub fn undo(v: &Vault, state: &Path, apply: bool) -> Result<Value> {
    // with --apply the copy is chosen and compared under the lock, so no caretaker changes a file after its comparison
    let _lock = if apply { Some(crate::lock::acquire(state)?) } else { None };
    let copy = newest(state)?;
    let mut pairs: Vec<(PathBuf, PathBuf, String)> = ["manifest.json", "graph.db"].iter().map(|f| (copy.join(f), state.join(f), format!("state/{f}"))).filter(|(c, _, _)| c.is_file()).collect();
    let graph = copy.join(GRAPH);
    if graph.is_dir() {
        for e in walkdir::WalkDir::new(&graph).into_iter().flatten().filter(|e| e.file_type().is_file()) {
            let rel = e.path().strip_prefix(&copy).unwrap_or(e.path()).to_string_lossy().replace('\\', "/");
            pairs.push((e.path().to_path_buf(), v.root.join(&rel), rel));
        }
    }
    let differ: Vec<&(PathBuf, PathBuf, String)> = pairs.iter().filter(|(c, live, _)| std::fs::read(c).ok() != std::fs::read(live).ok()).collect();
    let names: Vec<&String> = differ.iter().map(|(_, _, n)| n).collect();
    if !apply {
        return Ok(json!({"copy": copy, "differ": names}));
    }
    // a second undo of one copy must not write over what the first set aside
    let mut replaced = copy.join("replaced");
    for n in 2.. {
        if !replaced.exists() {
            break;
        }
        replaced = copy.join(format!("replaced-{n}"));
    }
    for (c, live, name) in &differ {
        if live.is_file() {
            let keep = replaced.join(name);
            std::fs::create_dir_all(keep.parent().unwrap_or(&replaced)).map_err(|e| Error::io(&e, &keep))?;
            std::fs::copy(live, &keep).map_err(|e| Error::io(&e, &keep))?;
        }
        if let Some(parent) = live.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(&e, parent))?;
        }
        std::fs::copy(c, live).map_err(|e| Error::io(&e, live))?;
    }
    Ok(json!({"copy": copy, "restored": names}))
}
