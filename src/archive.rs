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

/// (path, anchor) → ticked, from the list and every conflict copy (a tick anywhere restores).
pub fn lines(v: &Vault) -> BTreeMap<(String, String), bool> {
    let mut out: BTreeMap<(String, String), bool> = BTreeMap::new();
    let dir = v.root.join("Claude");
    let copies = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        (n.starts_with("Archive") && n.ends_with(".md")).then(|| e.path())
    });
    for file in copies {
        for l in std::fs::read_to_string(file).unwrap_or_default().lines() {
            if let Some(c) = LINE.captures(l.trim()) {
                let ticked = &c[1] != " ";
                let e = out.entry((format!("{}.md", &c[2]), c[3].to_string())).or_insert(false);
                *e |= ticked;
            }
        }
    }
    out
}

/// The archived exchanges now: listed and not ticked anywhere.
pub fn archived(v: &Vault) -> HashSet<(String, String)> {
    lines(v).into_iter().filter(|(_, t)| !t).map(|(k, _)| k).collect()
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
    let paths: HashSet<&String> = archived.iter().map(|(p, _)| p).collect();
    for p in paths {
        let Ok(text) = v.read(p) else { continue };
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

/// propose(v, state, apply, today) (29 §1) → the new lines; with apply, the list rewritten keeping every line and tick.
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
    let existing = lines(v);
    // 31 §4: an exchange whose fact is stated again elsewhere is never listed
    let restated = if crate::switches::Switches::load(state).on("facts") { crate::facts::restated(state) } else { HashSet::new() };
    let (mut new, mut total) = (vec![], 0usize);
    for (abs, rel) in crate::search::walk(v, None)? {
        let Ok(text) = crate::vault::read_lenient(&abs) else { continue };
        if crate::passages::kind(&rel, Some(&text)) != crate::passages::Kind::Chat {
            continue;
        }
        for (anchor, a, b) in crate::passages::raw_units(&rel, &text, crate::night_embed::MAX_CHARS) {
            if !anchor.starts_with('t') {
                continue;
            }
            total += 1;
            let key = (rel.clone(), anchor.clone());
            let low = first.get(&key).is_some_and(|x| *x <= LOW) && second.get(&key).is_some_and(|x| *x <= LOW);
            if (low || approved.contains(&key)) && !existing.contains_key(&key) && !restated.contains(&key) && !protected(&rel, &text[a..b], &names) {
                new.push(key);
            }
        }
    }
    let after = existing.values().filter(|t| !**t).count() + new.len();
    if total > 0 && after as f64 > CAP * total as f64 {
        return Err(Error::invalid(format!("refused: {after} of {total} exchanges would be archived, more than 10%; nothing changed")));
    }
    let line = |(p, a): &(String, String), ticked: bool| format!("- [{}] [[{}#{a}]] {today}", if ticked { "x" } else { " " }, p.trim_end_matches(".md"));
    let shown: Vec<String> = new.iter().map(|k| line(k, false)).collect();
    if apply && !new.is_empty() {
        let mut body = String::from("# Archive\n\nExchanges left out of normal search. Nothing is deleted. Tick a line to bring it back.\n\n");
        for (k, t) in &existing {
            body.push_str(&line(k, *t));
            body.push('\n');
        }
        for l in &shown {
            body.push_str(l);
            body.push('\n');
        }
        let file = v.root.join(NOTE);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(&e, dir))?;
        }
        std::fs::write(&file, body).map_err(|e| Error::io(&e, &file))?;
    }
    Ok(shown)
}
