//! The archive (29 §1): exchanges left out of normal search at read time; nothing deleted, a tick restores.
use crate::error::{Error, Result};
use crate::vault::Vault;
use regex::Regex;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

pub const NOTE: &str = "Claude/Archive.md";
const APPROVED: &str = "archive-approved.txt";
const LOW: u64 = 2;
const CAP: f64 = 0.10;
const CONNECTED: usize = 10;
static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^- \[([ xX])\] \[\[([^\]#]+)#([^\]]+)\]\]").expect("static regex"));

/// The list and every conflict copy beside it, each with its text or why it could not be read.
fn copies(v: &Vault) -> Vec<(std::path::PathBuf, std::io::Result<String>)> {
    let dir = v.root.join("Claude");
    std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("Archive") && n.ends_with(".md")
        })
        .map(|e| (e.path(), std::fs::read_to_string(e.path())))
        .collect()
}

fn merge<'a>(texts: impl Iterator<Item = &'a str>) -> BTreeMap<(String, String), bool> {
    let mut out: BTreeMap<(String, String), bool> = BTreeMap::new();
    for l in texts.flat_map(str::lines) {
        if let Some(c) = LINE.captures(l.trim()) {
            let ticked = &c[1] != " ";
            let e = out.entry((format!("{}.md", &c[2]), c[3].to_string())).or_insert(false);
            *e |= ticked;
        }
    }
    out
}

/// (path, anchor) → ticked, from the list and every conflict copy (a tick anywhere restores); an unreadable copy is skipped.
pub fn lines(v: &Vault) -> BTreeMap<(String, String), bool> {
    merge(copies(v).iter().filter_map(|(_, t)| t.as_deref().ok()))
}

/// The archived exchanges now: listed and not ticked anywhere, each also under its chat's transcript note (36 §2.4).
/// A list that cannot be read is counted as a note that could not be, so the caller hears that its exchanges may show again.
pub fn archived(v: &Vault) -> HashSet<(String, String)> {
    let copies = copies(v);
    copies.iter().filter(|(_, t)| t.is_err()).for_each(|(path, _)| crate::guards::skip(path));
    merge(copies.iter().filter_map(|(_, t)| t.as_deref().ok())).into_iter().filter(|(_, t)| !t).flat_map(|((path, anchor), _)| [(crate::transcripts::path_of(&path), anchor.clone()), (path, anchor)]).collect()
}

/// A note's text without its archived exchanges (29 §1: the keyword lane and excerpts read this).
pub fn view(rel: &str, text: &str, archived: &HashSet<(String, String)>) -> String {
    let units = crate::passages::raw_units(rel, text, crate::night_embed::MAX_CHARS);
    let gone: Vec<(usize, usize)> = units.iter().filter(|u| archived.contains(&(rel.to_string(), u.0.clone()))).map(|u| (u.1, u.2)).collect();
    if gone.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (a, b) in gone {
        out.push_str(&text[at..a]);
        at = b;
    }
    out.push_str(&text[at..]);
    out
}

/// The archived exchanges as (id `path#anchor`, unit text), for scope=archive.
pub fn units(v: &Vault, archived: &HashSet<(String, String)>) -> Vec<(String, String)> {
    let mut out = vec![];
    let paths: HashSet<&String> = archived.iter().map(|(p, _)| p).filter(|p| crate::transcripts::chat_of(p).is_none()).collect();
    for p in paths {
        // a line whose note is gone names nothing; a note that is there and cannot be read is counted (24 §2)
        let Ok(abs) = v.resolve(p) else { continue };
        if !abs.is_file() {
            if crate::graph::away(&abs) || std::fs::metadata(&abs).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
                crate::guards::skip(&abs);
            }
            continue;
        }
        let Ok(Some(text)) = crate::guards::read(&abs) else { continue };
        for (anchor, a, b) in crate::passages::raw_units(p, &text, crate::night_embed::MAX_CHARS) {
            if archived.contains(&(p.clone(), anchor.clone())) {
                out.push((format!("{p}#{anchor}"), text[a..b].to_string()));
            }
        }
    }
    out.sort();
    out
}

fn protected(rel: &str, unit: &str, names: &[String]) -> bool {
    use crate::passages::Kind;
    rel.starts_with("Claude/Concepts/Harvey")
        || rel == "Claude/Decisions.md"
        || crate::passages::kind(rel, None) == Kind::Instruction
        || names.iter().any(|n| crate::text::casefold(unit).contains(n.as_str()))
}

/// propose(v, state, apply, today) (29 §1) → the new lines; with apply, they are appended to the list's text kept word for word.
pub fn propose(v: &Vault, state: &Path, apply: bool, today: &str) -> Result<Vec<String>> {
    let store = crate::store::Store::open(state)?;
    let first: BTreeMap<(String, String), u64> = store.values()?.into_iter().map(|(p, a, x)| ((p, a), x)).collect();
    let second: BTreeMap<(String, String), u64> = store.values2()?.into_iter().map(|(p, a, x)| ((p, a), x)).collect();
    let approved: HashSet<(String, String)> = std::fs::read_to_string(state.join(APPROVED))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().rsplit_once('#').map(|(p, a)| (p.to_string(), a.to_string())))
        .collect();
    let names: Vec<String> = match crate::graph::Graph::load(&state.join("graph.db")) {
        Ok(g) => {
            let mut count: BTreeMap<&str, usize> = BTreeMap::new();
            for m in &g.mentions {
                *count.entry(m.0.as_str()).or_default() += 1;
            }
            count.into_iter().filter(|(_, c)| *c >= CONNECTED).map(|(e, _)| crate::text::casefold(e.rsplit('/').next().unwrap_or(e))).collect()
        }
        Err(_) => vec![],
    };
    // 29 §1: a list that cannot be read would lose its lines and ticks on regeneration
    let copies = copies(v);
    if let Some((file, Err(e))) = copies.iter().find(|(_, t)| t.is_err()) {
        return Err(Error::invalid(format!("refused: {} cannot be read ({e}); nothing changed", v.rel_of(file))));
    }
    let existing = merge(copies.iter().filter_map(|(_, t)| t.as_deref().ok()));
    // 31 §4: an exchange whose fact is stated again elsewhere is never listed
    let restated = if crate::switches::Switches::load(state).on("facts") { crate::facts::restated(state)? } else { HashSet::new() };
    let (mut new, mut live) = (vec![], HashSet::new());
    for (abs, rel) in crate::search::walk(v, None)? {
        let Ok(text) = crate::vault::read_lenient(&abs) else { continue };
        if crate::passages::kind(&rel, Some(&text)) != crate::passages::Kind::Chat {
            continue;
        }
        for (anchor, a, b) in crate::passages::raw_units(&rel, &text, crate::night_embed::MAX_CHARS) {
            if !anchor.starts_with('t') {
                continue;
            }
            let key = (rel.clone(), anchor.clone());
            live.insert(key.clone());
            let low = first.get(&key).is_some_and(|x| *x <= LOW) && second.get(&key).is_some_and(|x| *x <= LOW);
            if (low || approved.contains(&key)) && !existing.contains_key(&key) && !restated.contains(&key) && !protected(&rel, &text[a..b], &names) {
                new.push(key);
            }
        }
    }
    // a line whose note or exchange is gone archives nothing, so it does not count against the cap (29 §1)
    let total = live.len();
    let after = existing.iter().filter(|(k, t)| !**t && live.contains(*k)).count() + new.len();
    if total > 0 && after as f64 > CAP * total as f64 {
        return Err(Error::invalid(format!("refused: {after} of {total} exchanges would be archived, more than 10%; nothing changed")));
    }
    let shown: Vec<String> = new.iter().map(|(p, a)| format!("- [ ] [[{}#{a}]] {today}", p.strip_suffix(".md").unwrap_or(p))).collect();
    if apply && !new.is_empty() {
        let file = v.root.join(NOTE);
        let mut body = match copies.iter().find(|(p, _)| *p == file) {
            Some((_, Ok(kept))) if !kept.is_empty() && !kept.ends_with('\n') => format!("{kept}\n"),
            Some((_, Ok(kept))) => kept.clone(),
            _ if file.exists() => return Err(Error::invalid(format!("refused: {NOTE} cannot be read; nothing changed"))),
            _ => String::from("# Archive\n\nExchanges left out of normal search. Nothing is deleted. Tick a line to bring it back.\n\n"),
        };
        for l in &shown {
            body.push_str(l);
            body.push('\n');
        }
        crate::faults::at("archive_look");
        // the owner may have ticked a line while the whole vault was read
        let was = copies.iter().find(|(p, _)| *p == file).and_then(|(_, t)| t.as_deref().ok());
        if std::fs::read_to_string(&file).ok().as_deref() != was {
            return Err(Error::invalid(format!("refused: {NOTE} changed while the vault was read; nothing changed, run it again")));
        }
        // shortcut: a tick saved between this look and the rename is lost; swap the two files in one step if that is ever seen
        v.write(NOTE, &body, true, false)?;
    }
    Ok(shown)
}
