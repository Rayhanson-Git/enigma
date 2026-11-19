//! The nightly self-test (31 §7): probes from changed chats searched through the passage rows; a probe that misses
//! its own note queues its exchange for new search keys. It only queues; nothing is written into the vault.
use crate::error::{Error, Result};
use crate::helper::Helper;
use crate::lane::{KEY, is_media, rank, snapshot};
use crate::store::Store;
use crate::vault::Vault;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

pub const QUEUE: &str = "selftest/queue.json";
const SEEN: &str = "selftest/seen.json";
/// Probes a night, at most.
pub const PROBES: usize = 20;
const TOP: usize = 10;

fn read<T: serde::de::DeserializeOwned + Default>(state: &Path, rel: &str) -> T {
    std::fs::read(state.join(rel)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write(state: &Path, rel: &str, v: &impl serde::Serialize) -> Result<()> {
    let f = state.join(rel);
    let dir = f.parent().unwrap_or(state);
    std::fs::create_dir_all(dir).map_err(|e| Error::io(&e, dir))?;
    std::fs::write(&f, serde_json::to_vec(v).unwrap_or_default()).and_then(|_| crate::config::owner_only(&f, 0o600)).map_err(|e| Error::io(&e, &f))
}

/// The queued exchanges, `path#anchor`, oldest first.
pub fn queue(state: &Path) -> Vec<String> {
    read::<Vec<Value>>(state, QUEUE).iter().filter_map(|q| q["at"].as_str().map(String::from)).collect()
}

/// Takes exchanges out of the queue once the keys stage has keyed them.
pub fn dequeue(state: &Path, done: &[String]) -> Result<()> {
    let left: Vec<Value> = read::<Vec<Value>>(state, QUEUE).into_iter().filter(|q| !done.iter().any(|d| q["at"] == json!(d))).collect();
    write(state, QUEUE, &left)
}

/// The first 12 words the user said in an exchange's passage.
fn said(text: &str) -> String {
    let line = text.lines().find(|l| l.starts_with("User: ")).unwrap_or(text).trim_start_matches("User: ");
    line.split_whitespace().take(12).collect::<Vec<_>>().join(" ")
}

/// run(vault, state, helper, deadline, today) (31 §7) → its line.
pub fn run(v: &Vault, state: &Path, helper: &Helper, deadline: SystemTime, today: &str) -> Result<String> {
    let rows = snapshot(state).map_err(Error::vault)?;
    let keys = crate::switches::Switches::load(state).on("search_keys");
    let questions = Store::open(state)?.first_questions()?;
    let mut seen: BTreeMap<String, String> = read(state, SEEN);
    let mut changed: BTreeMap<&str, &str> = BTreeMap::new(); // chat → note hash
    for r in rows.iter().filter(|r| r.kind == "chat") {
        if seen.get(&r.path).map(String::as_str) != Some(r.note_hash.as_str()) {
            changed.insert(&r.path, &r.note_hash);
        }
    }
    let mut queued: Vec<Value> = read(state, QUEUE);
    let (mut probes, mut failed) = (0usize, 0usize);
    let mut left = changed.len();
    'notes: for (path, hash) in changed {
        let Ok(text) = crate::vault::read_lenient(&v.root.join(path)) else { continue };
        let exchanges: Vec<(String, String)> = crate::passages::split(path, &text, crate::night_embed::MAX_CHARS)
            .into_iter()
            .filter(|p| p.anchor.starts_with('t') && !p.anchor.contains('.'))
            .map(|p| {
                let probe = questions.get(&(path.to_string(), p.anchor.clone())).cloned().unwrap_or_else(|| said(&p.text));
                (p.anchor, probe)
            })
            .collect();
        for (anchor, probe) in exchanges.iter().filter(|(_, p)| !p.is_empty()) {
            if probes >= PROBES || SystemTime::now() >= deadline {
                break 'notes; // this note is probed again from its start next night
            }
            probes += 1;
            let q = helper.embed(&[json!(crate::helper::query(probe))], deadline).map_err(|f| Error::vault(f.to_string()))?.0.into_iter().next().unwrap_or_default();
            let hits = rank(&rows, &helper.model, &q, |r| !is_media(&r.kind) && (r.kind != KEY || keys)).map_err(Error::vault)?;
            if !hits.iter().take(TOP).any(|h| h.path == path) {
                failed += 1;
                let at = format!("{path}#{anchor}");
                if !queued.iter().any(|x| x["at"] == json!(at)) {
                    queued.push(json!({"at": at, "date": today}));
                }
            }
        }
        seen.insert(path.to_string(), hash.to_string());
        left -= 1;
    }
    write(state, QUEUE, &queued)?;
    write(state, SEEN, &seen)?;
    Ok(format!("self-test: {probes} probe(s), {failed} missed and queued for new keys, {left} changed chat(s) left"))
}
