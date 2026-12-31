//! The fact ledger (31 §2): dated facts with evidence, replayed from the keys stage's claims with no model call.
//! Kept in the state folder; nothing is written into a note.
use crate::error::{Error, Result};
use crate::store::Store;
use crate::vault::Vault;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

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
    /// The exchange is no longer in the passage store: kept, not shown (31 §2).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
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
    let dated = raw.get(..10).filter(|d| crate::text::parse_day(d).is_some()).zip(raw.get(10..).and_then(|r| r.strip_prefix(':')));
    let (stated, text) = match dated {
        Some((d, rest)) => (Some(d.to_string()), rest.trim()),
        None => (None, raw),
    };
    (!normal(text).is_empty() && !crate::redact::sensitive(text)).then(|| (stated, text.to_string()))
}

pub fn load(state: &Path) -> Vec<Fact> {
    read(state).unwrap_or_default()
}

/// The ledger as it reads and parses now; None when it does not (no file, a read error, not a ledger).
fn read(state: &Path) -> Option<Vec<Fact>> {
    crate::faults::os("ledger_read").and_then(|_| std::fs::read(state.join(FILE))).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// The last ledger read for a search: its file, the file's identity then, its facts.
type Kept = Option<(std::path::PathBuf, crate::note_cache::Stamp, Arc<Vec<Fact>>)>;
static KEPT: Mutex<Kept> = Mutex::new(None);

/// load for the searches of a server: the ledger is read and parsed again only when its file changed.
fn kept(state: &Path) -> Arc<Vec<Fact>> {
    let file = state.join(FILE);
    // stamped before the read: a ledger replaced in between is read once more by the next search
    let Some(stamp) = std::fs::metadata(&file).ok().and_then(|m| crate::note_cache::stamp_of(&m)) else { return Arc::new(load(state)) };
    let mut memo = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, facts)) = memo.as_ref().filter(|(f, s, _)| *f == file && *s == stamp) {
        return facts.clone();
    }
    // only a ledger that was read and parsed is remembered: one that was not shows no facts now and is tried again
    let Some(facts) = read(state).map(Arc::new) else { return Arc::default() };
    *memo = Some((file, stamp, facts.clone()));
    facts
}

/// The ledger for the night: none yet is empty; one that cannot be read or parsed stops the stage (31 §2).
fn load_strict(state: &Path) -> Result<Vec<Fact>> {
    let file = state.join(FILE);
    match std::fs::read(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(Error::io(&e, &file)),
        Ok(b) => serde_json::from_slice(&b).map_err(|e| Error::vault(format!("{}: {e}; the ledger was left as it is", file.display()))),
    }
}

/// The turn number of an anchor (`t12`, `t12~2`, `t12.1`), for ordering same-time sources.
fn turn(anchor: &str) -> u64 {
    anchor.trim_start_matches('t').split(['~', '.']).next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// The text hash of each exchange of a note as it is now, or None when the note cannot be read.
fn current_texts(v: &Vault, rel: &str) -> Option<HashMap<String, String>> {
    let text = crate::guards::read(&v.root.join(rel)).ok().flatten()?;
    // the whole exchange, as the keys stage hashed it (31 §2)
    Some(crate::keys::exchanges(rel, &text).into_iter().map(|p| (p.anchor, crate::store::sha256_hex(p.text.as_bytes()))).collect())
}

fn save(state: &Path, facts: &[Fact]) -> Result<()> {
    let file = state.join(FILE);
    let dir = file.parent().unwrap_or(state);
    std::fs::create_dir_all(dir).map_err(|e| Error::io(&e, dir))?;
    let tmp = dir.join(format!("ledger.json.{}.tmp", std::process::id()));
    let res = std::fs::write(&tmp, serde_json::to_vec(facts).unwrap_or_default())
        // opened for writing: Windows refuses to sync a file that was opened for reading
        .and_then(|_| std::fs::OpenOptions::new().write(true).open(&tmp)?.sync_all())
        .and_then(|_| crate::config::owner_only(&tmp, 0o600))
        .and_then(|_| crate::vault::retry("state_replace", || std::fs::rename(&tmp, &file)));
    res.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(&e, &file)
    })
}

/// build(vault, state, today) (31 §2): the night's replay of the claims into the ledger → its line.
pub fn build(v: &Vault, state: &Path, today: &str) -> Result<String> {
    let store = Store::open(state)?;
    let (claims, keyed, present, keyed_text) = (store.claims()?, store.keyed()?, store.exchanges()?, store.passage_hashes()?);
    let mut facts = load_strict(state)?;
    let mut now: HashMap<String, Option<HashMap<String, String>>> = HashMap::new();
    let mut at: HashMap<String, usize> = facts.iter().enumerate().map(|(i, f)| (f.id.clone(), i)).collect();
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    for (path, anchor, raw, date) in claims {
        let Some((stated, text)) = parse(&raw) else { continue };
        // a claim whose exchange changed since it was keyed is not current: its text may be edited out
        if let Some(then) = keyed_text.get(&(path.clone(), anchor.clone())) {
            let texts = now.entry(path.clone()).or_insert_with(|| current_texts(v, &path));
            if texts.as_ref().is_some_and(|t| t.get(&anchor) != Some(then)) {
                continue;
            }
        }
        let id = crate::store::sha256_hex(normal(&text).as_bytes())[..16].to_string();
        let i = *at.entry(id.clone()).or_insert_with(|| {
            facts.push(Fact { id: id.clone(), fact: text.clone(), sources: vec![] });
            facts.len() - 1
        });
        match facts[i].sources.iter_mut().find(|s| s.path == path && s.anchor == anchor) {
            Some(s) => {
                s.removed = false; // stated again
                s.date = date.or(s.date.take());
                s.stated = stated.or(s.stated.take());
            }
            None => facts[i].sources.push(Source { path: path.clone(), anchor: anchor.clone(), date, stated, first_seen: today.into(), removed: false, gone: false }),
        }
        seen.insert((id, path, anchor));
    }
    // a source tonight cannot see stays; it is removed only when its exchange was keyed again without it,
    // and gone (not shown, kept) while its exchange is not in the store
    for f in &mut facts {
        for s in &mut f.sources {
            let key = (s.path.clone(), s.anchor.clone());
            s.gone = !present.contains(&key);
            if !seen.contains(&(f.id.clone(), s.path.clone(), s.anchor.clone())) && !s.gone && keyed.contains(&key) {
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

/// The sources a reader may see: not removed, not gone, not in an archived exchange (29 §1).
fn visible<'a>(f: &'a Fact, archived: &HashSet<(String, String)>) -> Vec<&'a Source> {
    f.sources.iter().filter(|s| !s.removed && !s.gone && !archived.contains(&(s.path.clone(), base(&s.anchor).to_string()))).collect()
}

/// A source's place in time: its full exchange date, then its turn number (31 §2).
type When = (Option<String>, u64);

fn when(s: &Source) -> When {
    (s.date.clone(), turn(&s.anchor))
}

/// The exchanges that state a fact stated again elsewhere (31 §4): the archive never lists them.
/// A ledger that is there and cannot be read is an error: without it nothing says what to protect.
pub fn restated(state: &Path) -> Result<HashSet<(String, String)>> {
    let none = HashSet::new();
    let facts = match read(state) {
        None if state.join(FILE).exists() => return Err(Error::invalid(format!("refused: {FILE} cannot be read; nothing changed"))),
        facts => facts.unwrap_or_default(),
    };
    Ok(facts
        .iter()
        .flat_map(|f| {
            let shown = visible(f, &none);
            if shown.len() >= 2 { shown.into_iter().map(|s| (s.path.clone(), s.anchor.clone())).collect() } else { vec![] }
        })
        .collect())
}

/// A note's facts newest first, each with the exchanges of that note that state it.
pub type NoteFacts = HashMap<String, Vec<(Value, Vec<String>)>>;

/// The facts of each note as hits show them (31 §2 read time), newest first, at most SHOWN.
pub fn by_note(state: &Path, archived: &HashSet<(String, String)>) -> HashMap<String, Vec<Value>> {
    all_by_note(state, archived).into_iter().map(|(n, list)| (n, list.into_iter().take(SHOWN).map(|(v, _)| v).collect())).collect()
}

/// The facts a hit shows (31 §2): those its anchors point at first, in their order, then the newest; at most SHOWN.
pub fn for_hit(list: &[(Value, Vec<String>)], anchors: &[&str]) -> Vec<Value> {
    let mut picked: Vec<usize> = vec![];
    for a in anchors.iter().map(|a| base(a)) {
        for (i, (_, at)) in list.iter().enumerate() {
            if at.iter().any(|x| x == a) && !picked.contains(&i) {
                picked.push(i);
            }
        }
    }
    let rest: Vec<usize> = (0..list.len()).filter(|i| !picked.contains(i)).collect();
    picked.extend(rest);
    picked.into_iter().take(SHOWN).map(|i| list[i].0.clone()).collect()
}

/// Every note's facts with their stating exchanges, newest first.
pub fn all_by_note(state: &Path, archived: &HashSet<(String, String)>) -> NoteFacts {
    of_notes(state, archived, None)
}

/// all_by_note for the notes named (a search's hits); None names every note. A fact no named note states is passed over.
pub fn of_notes(state: &Path, archived: &HashSet<(String, String)>, notes: Option<&HashSet<String>>) -> NoteFacts {
    let mut per: HashMap<String, Vec<(When, Value, Vec<String>)>> = HashMap::new();
    for f in kept(state).iter() {
        if notes.is_some_and(|wanted| !f.sources.iter().any(|s| wanted.contains(&s.path))) {
            continue;
        }
        let shown = visible(f, archived);
        // the newest dated source speaks for the fact; an undated fact sorts last
        let Some(newest) = shown.iter().max_by_key(|s| when(s)) else { continue };
        let day = newest.date.as_deref().and_then(|d| d.get(..10));
        let v = json!({"fact": f.fact, "date": day, "source": format!("{}#{}", newest.path, newest.anchor), "evidence": shown.len()});
        let stating: HashSet<&str> = shown.iter().map(|s| s.path.as_str()).filter(|p| notes.is_none_or(|wanted| wanted.contains(*p))).collect();
        for n in stating {
            let at: Vec<String> = shown.iter().filter(|s| s.path == n).map(|s| base(&s.anchor).to_string()).collect();
            per.entry(n.to_string()).or_default().push((when(newest), v.clone(), at));
        }
    }
    per.into_iter()
        .map(|(note, mut list)| {
            list.sort_by(|a, b| b.0.cmp(&a.0));
            (note, list.into_iter().map(|(_, v, at)| (v, at)).collect())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sb_32_the_ledger_is_saved_and_read_back_on_every_system() {
        // runs on Windows too: the other ledger tests (tests/slow_brain.rs) need a POSIX shell
        let state = tempfile::tempdir().unwrap();
        let facts = vec![Fact { id: "f1".into(), fact: "the bread proves overnight".into(), sources: vec![] }];
        save(state.path(), &facts).unwrap();
        assert_eq!(load_strict(state.path()).unwrap(), facts);
        // the next night replaces the file that is there
        save(state.path(), &[]).unwrap();
        assert!(load_strict(state.path()).unwrap().is_empty());
        assert_eq!(std::fs::read_dir(state.path().join("facts")).unwrap().count(), 1, "a temporary file was left");
    }
}
