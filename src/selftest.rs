//! The nightly self-test (31 §7): probes from changed chats searched through the passage rows; a probe that misses
//! its own note queues its exchange for new search keys. It only queues; nothing is written into the vault.
use crate::error::{Error, Kind, Result};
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
/// Probes a night, at most, and per note.
pub const PROBES: usize = 20;
pub const PER_NOTE: usize = 5;
const TOP: usize = 10;

fn read<T: serde::de::DeserializeOwned + Default>(state: &Path, rel: &str) -> T {
    std::fs::read(state.join(rel)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The queue before it is rewritten: only a missing file is empty; one that cannot be read would drop every exchange in it.
fn load_queue(state: &Path) -> Result<Vec<Value>> {
    let f = state.join(QUEUE);
    match std::fs::read(&f) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| Error::new(Kind::InvalidData, format!("{} cannot be read ({e}); the self-test stops and leaves it as it is", f.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(Error::io(&e, &f)),
    }
}

fn write(state: &Path, rel: &str, v: &impl serde::Serialize) -> Result<()> {
    let f = state.join(rel);
    let dir = f.parent().unwrap_or(state);
    std::fs::create_dir_all(dir).map_err(|e| Error::io(&e, dir))?;
    // whole or not at all: a full disk or a kill never leaves half a queue (temporary file, rename)
    crate::vault::replace_file(&f, &serde_json::to_vec(v).unwrap_or_default()).and_then(|_| crate::config::owner_only(&f, 0o600)).map_err(|e| Error::io(&e, &f))
}

/// The queued exchanges, `path#anchor`, oldest first.
pub fn queue(state: &Path) -> Vec<String> {
    read::<Vec<Value>>(state, QUEUE).iter().filter_map(|q| q["at"].as_str().map(String::from)).collect()
}

/// Takes exchanges out of the queue once the keys stage has keyed them.
pub fn dequeue(state: &Path, done: &[String]) -> Result<()> {
    let left: Vec<Value> = load_queue(state)?.into_iter().filter(|q| !done.iter().any(|d| q["at"] == json!(d))).collect();
    write(state, QUEUE, &left)
}

/// The first 12 words the user said in an exchange's passage: the user's turn with its further lines, never the
/// assistant's; none when the user said nothing there.
fn said(text: &str) -> String {
    let mut lines = text.lines().skip_while(|l| !l.starts_with("User: "));
    let first = lines.next().map(|l| &l["User: ".len()..]);
    let more = lines.take_while(|l| !l.starts_with("Assistant: ") && !l.starts_with("User: "));
    first.into_iter().chain(more).flat_map(str::split_whitespace).take(12).collect::<Vec<_>>().join(" ")
}

/// How far the self-test got in one note: the note hash it probed and how many exchanges are done.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, PartialEq)]
struct Progress {
    hash: String,
    done: usize,
}

/// run(vault, state, helper, deadline, today) (31 §7) → its line.
pub fn run(v: &Vault, state: &Path, helper: &Helper, deadline: SystemTime, today: &str) -> Result<String> {
    let rows = snapshot(state).map_err(Error::vault)?;
    let keys = crate::switches::Switches::load(state).on("search_keys");
    let questions = Store::open(state)?.first_questions()?;
    let mut seen: BTreeMap<String, Progress> = read(state, SEEN);
    let mut changed: BTreeMap<&str, &str> = BTreeMap::new(); // chat → note hash
    for r in rows.iter().filter(|r| r.kind == "chat") {
        // a note is left only once its last exchange was probed at this hash
        if seen.get(&r.path).is_none_or(|p| p.hash != r.note_hash || p.done != usize::MAX) {
            changed.insert(&r.path, &r.note_hash);
        }
    }
    let mut queued: Vec<Value> = load_queue(state)?;
    let (mut probes, mut failed, mut stop) = (0usize, 0usize, None::<String>);
    let mut left = 0usize;
    for (path, hash) in changed {
        if probes >= PROBES || stop.is_some() || SystemTime::now() >= deadline {
            left += 1;
            continue;
        }
        let Ok(text) = crate::vault::read_lenient(&v.root.join(path)) else { continue };
        let exchanges: Vec<(String, String)> = crate::passages::split(path, &text, crate::night_embed::MAX_CHARS)
            .into_iter()
            .filter(|p| p.anchor.starts_with('t') && !p.anchor.contains('.'))
            .map(|p| {
                let probe = questions.get(&(path.to_string(), p.anchor.clone())).cloned().unwrap_or_else(|| said(&p.text));
                (p.anchor, probe)
            })
            .collect();
        let mut at = seen.get(path).filter(|p| p.hash == hash).map_or(0, |p| p.done);
        let mut this_note = 0;
        while at < exchanges.len() && this_note < PER_NOTE && probes < PROBES && SystemTime::now() < deadline {
            let (anchor, probe) = &exchanges[at];
            at += 1;
            if probe.is_empty() {
                continue;
            }
            probes += 1;
            this_note += 1;
            let hit = helper
                .embed(&[json!(crate::helper::query(probe))], deadline)
                .map_err(|f| f.to_string())
                // 32 §8: a document row is never ranked here, so a document can never make the keys stage ask the cloud again
                .and_then(|(vs, _)| rank(&rows, &helper.model, &vs.into_iter().next().unwrap_or_default(), |r| !is_media(&r.kind) && r.kind != crate::documents::KIND && r.kind != crate::picture_text::KIND && (r.kind != KEY || keys)));
            let hits = match hit {
                Ok(h) => h,
                Err(e) => {
                    // the server failed: stop tonight, keep what was found, probe this exchange again next night
                    probes -= 1;
                    at -= 1;
                    stop = Some(e);
                    break;
                }
            };
            // 36 §2: a transcript's row counts as its chat's, here as in a search (36 §3 for the one difference)
            let mut top: Vec<String> = Vec::with_capacity(TOP);
            for h in &hits {
                let note = crate::transcripts::chat_of(&h.path).unwrap_or_else(|| h.path.clone());
                if top.len() < TOP && !top.contains(&note) {
                    top.push(note);
                }
            }
            if !top.iter().any(|note| note == path) {
                failed += 1;
                let at_ref = format!("{path}#{anchor}");
                if !queued.iter().any(|x| x["at"] == json!(at_ref)) {
                    queued.push(json!({"at": at_ref, "date": today}));
                }
            }
        }
        let finished = at >= exchanges.len();
        seen.insert(path.to_string(), Progress { hash: hash.to_string(), done: if finished { usize::MAX } else { at } });
        left += usize::from(!finished);
    }
    write(state, QUEUE, &queued)?;
    write(state, SEEN, &seen)?;
    Ok(format!(
        "self-test: {probes} probe(s), {failed} missed and queued for new keys, {left} changed chat(s) left{}",
        stop.map_or(String::new(), |e| format!(" (stopped: {e})"))
    ))
}

#[cfg(test)]
mod tests {
    use super::said;

    #[test]
    fn said_reads_the_whole_user_turn() {
        let text = "User: Hi\nhow do I rotate the key for the backup job please\nnow\nAssistant: Use the rotate command.";
        assert_eq!(said(text), "Hi how do I rotate the key for the backup job please");
        assert_eq!(said("User: Short one\nAssistant: Long answer with many words in it"), "Short one");
        assert_eq!(said("Assistant: x"), "");
    }
}
