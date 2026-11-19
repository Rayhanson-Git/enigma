//! The fact ledger (31 §2): dated facts with evidence, replayed from the keys stage's claims with no model call.
//! Kept in the state folder; nothing is written into a note.
use crate::error::{Error, Result};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const FILE: &str = "facts/ledger.json";
/// A hit carries at most this many facts.
pub const SHOWN: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub path: String,
    pub anchor: String,
    /// The exchange's date (the passage row's), when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// The date the claim states for itself, when it parses as one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stated: Option<String>,
    pub first_seen: String,
    /// The claim was edited out of its exchange (31 §2).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub id: String,
    pub fact: String,
    pub sources: Vec<Source>,
}

/// Casefolded, punctuation dropped, spaces collapsed: two claims equal here are the same fact.
fn normal(text: &str) -> String {
    let folded: String = crate::text::casefold(text).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A claim row `YYYY-MM-DD: {claim}` → (stated date, claim); None when empty or when it holds a secret.
pub fn parse(raw: &str) -> Option<(Option<String>, String)> {
    let raw = raw.trim();
    let dated = raw.get(..10).filter(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()).zip(raw.get(10..).and_then(|r| r.strip_prefix(':')));
    let (stated, text) = match dated {
        Some((d, rest)) => (Some(d.to_string()), rest.trim()),
        None => (None, raw),
    };
    (!normal(text).is_empty() && !crate::redact::sensitive(text)).then(|| (stated, text.to_string()))
}

pub fn load(state: &Path) -> Vec<Fact> {
    std::fs::read(state.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(state: &Path, facts: &[Fact]) -> Result<()> {
    let file = state.join(FILE);
    let dir = file.parent().unwrap_or(state);
    std::fs::create_dir_all(dir).map_err(|e| Error::io(&e, dir))?;
    let tmp = dir.join(format!("ledger.json.{}.tmp", std::process::id()));
    let res = std::fs::write(&tmp, serde_json::to_vec(facts).unwrap_or_default())
        .and_then(|_| crate::config::owner_only(&tmp, 0o600))
        .and_then(|_| std::fs::rename(&tmp, &file));
    res.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(&e, &file)
    })
}

/// build(state, today) (31 §2): the night's replay of the claims into the ledger → its line.
pub fn build(state: &Path, today: &str) -> Result<String> {
    let store = Store::open(state)?;
    let (claims, keyed, present) = (store.claims()?, store.keyed()?, store.exchanges()?);
    let mut facts = load(state);
    let mut at: HashMap<String, usize> = facts.iter().enumerate().map(|(i, f)| (f.id.clone(), i)).collect();
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    for (path, anchor, raw, date) in claims {
        let Some((stated, text)) = parse(&raw) else { continue };
        let id = crate::store::sha256_hex(normal(&text).as_bytes())[..16].to_string();
        let i = *at.entry(id.clone()).or_insert_with(|| {
            facts.push(Fact { id: id.clone(), fact: text.clone(), sources: vec![] });
            facts.len() - 1
        });
        let date = date.and_then(|d| d.get(..10).map(String::from));
        match facts[i].sources.iter_mut().find(|s| s.path == path && s.anchor == anchor) {
            Some(s) => {
                s.removed = false; // stated again
                s.date = date.or(s.date.take());
                s.stated = stated.or(s.stated.take());
            }
            None => facts[i].sources.push(Source { path: path.clone(), anchor: anchor.clone(), date, stated, first_seen: today.into(), removed: false }),
        }
        seen.insert((id, path, anchor));
    }
    // a source tonight cannot see stays; it is removed only when its exchange was keyed again without it
    for f in &mut facts {
        for s in &mut f.sources {
            let key = (s.path.clone(), s.anchor.clone());
            if !seen.contains(&(f.id.clone(), s.path.clone(), s.anchor.clone())) && present.contains(&key) && keyed.contains(&key) {
                s.removed = true;
            }
        }
    }
    save(state, &facts)?;
    let sources: usize = facts.iter().map(|f| f.sources.iter().filter(|s| !s.removed).count()).sum();
    Ok(format!("facts: {} fact(s) from {sources} source(s)", facts.len()))
}

fn base(anchor: &str) -> &str {
    anchor.split('.').next().unwrap_or(anchor)
}

/// The sources a reader may see: not removed, not in an archived exchange (29 §1).
fn visible<'a>(f: &'a Fact, archived: &HashSet<(String, String)>) -> Vec<&'a Source> {
    f.sources.iter().filter(|s| !s.removed && !archived.contains(&(s.path.clone(), base(&s.anchor).to_string()))).collect()
}

/// The exchanges that state a fact stated again elsewhere (31 §4): the archive never lists them.
pub fn restated(state: &Path) -> HashSet<(String, String)> {
    let none = HashSet::new();
    load(state)
        .iter()
        .flat_map(|f| {
            let shown = visible(f, &none);
            if shown.len() >= 2 { shown.into_iter().map(|s| (s.path.clone(), s.anchor.clone())).collect() } else { vec![] }
        })
        .collect()
}

/// The facts of each note as hits show them (31 §2 read time), newest first, at most SHOWN.
pub fn by_note(state: &Path, archived: &HashSet<(String, String)>) -> HashMap<String, Vec<Value>> {
    let mut per: HashMap<String, Vec<(Option<String>, Value)>> = HashMap::new();
    for f in load(state) {
        let shown = visible(&f, archived);
        // the newest dated source speaks for the fact; an undated fact sorts last
        let Some(newest) = shown.iter().max_by(|a, b| a.date.cmp(&b.date).then_with(|| b.anchor.cmp(&a.anchor))) else { continue };
        let v = json!({"fact": f.fact, "date": newest.date, "source": format!("{}#{}", newest.path, newest.anchor), "evidence": shown.len()});
        let notes: HashSet<&str> = shown.iter().map(|s| s.path.as_str()).collect();
        for n in notes {
            per.entry(n.to_string()).or_default().push((newest.date.clone(), v.clone()));
        }
    }
    per.into_iter()
        .map(|(note, mut list)| {
            list.sort_by(|a, b| b.0.cmp(&a.0));
            (note, list.into_iter().take(SHOWN).map(|(_, v)| v).collect())
        })
        .collect()
}
