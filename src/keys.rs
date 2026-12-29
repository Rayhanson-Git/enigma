//! Search keys (27 §5): per exchange, a situating sentence, the questions it answers, aliases, a value and claims.
use crate::error::{Error, Kind, Result};
use crate::extractor::Complete;
use crate::store::{Store, key_hash};
use crate::vault::Vault;
use serde_json::Value;
use std::path::Path;
use std::time::SystemTime;

/// Characters of exchange text in one call (27 §6).
pub const PACK: usize = 6000;

pub const PROMPT: &str = "For each exchange below, write search keys from what the user and the assistant said, and nothing else.
Reply with ONLY a JSON object: {\"exchanges\": [{\"anchor\": \"<the anchor>\", \"context\": \"<one sentence that situates the exchange>\",
\"questions\": [\"<2 or 3 questions it answers>\"], \"aliases\": [\"<other names for the people, projects and things in it>\"],
\"value\": <1 to 5: how likely it matters later>, \"claims\": [\"<YYYY-MM-DD: a dated claim it makes>\"]}]}.
";

/// What one keys run did.
#[derive(Debug, Default, PartialEq)]
pub struct Progress {
    pub calls: usize,
    pub keyed: usize,
    pub left: usize,
    pub stopped: Option<String>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// The keys of one reply item as (field, text, hash) rows.
fn rows(item: &Value, model: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    if let Some(c) = item["context"].as_str().map(str::trim).filter(|c| !c.is_empty()) {
        out.push(("context".into(), c.into()));
    }
    out.extend(strings(&item["questions"]).into_iter().take(3).map(|q| ("question".to_string(), q)));
    out.extend(strings(&item["aliases"]).into_iter().map(|a| ("alias".to_string(), a)));
    out.extend(strings(&item["claims"]).into_iter().map(|c| ("claim".to_string(), c)));
    if let Some(v) = item["value"].as_u64().filter(|v| (1..=5).contains(v)) {
        out.push(("value".into(), v.to_string()));
    }
    out.into_iter().map(|(f, t)| (f, t.clone(), key_hash(model, &t))).collect()
}

/// The exchanges of a chat, each whole (27 §5): uncut, so one that fits a window keeps that window's text.
pub fn exchanges(rel: &str, text: &str) -> Vec<crate::passages::Passage> {
    crate::passages::split(rel, text, usize::MAX).into_iter().filter(|p| p.anchor.starts_with('t')).collect()
}

/// stage(v, state, model, complete, deadline) (27 §6): keys for the chat exchanges that have none, pack by pack.
pub fn stage(v: &Vault, state: &Path, model: &str, complete: &dyn Complete, deadline: SystemTime) -> Result<Progress> {
    let sw = crate::switches::Switches::load(state);
    // the backend's own seal, fixed when it was built: the switch may have changed since (24 §1)
    if !sw.on("seal") || !complete.sealed() {
        return Err(Error::vault("the keys stage needs the seal on"));
    }
    let mut store = Store::open(state)?;
    let keyed = store.keyed()?;
    // 31 §7: exchanges the self-test queued come first and get new keys even when they have some
    let queued: Vec<String> = if sw.on("self_test") { crate::selftest::queue(state) } else { vec![] };
    // 31 §2: with the ledger on, an exchange whose text changed since it was keyed is keyed again
    let keyed_text = if sw.on("facts") { store.passage_hashes()? } else { Default::default() };
    let mut first: Vec<(String, String, String)> = vec![];
    let mut todo: Vec<(String, String, String)> = vec![]; // (path, anchor, text)
    for (abs, rel) in crate::search::walk(v, None)? {
        // as the re-read (27 §6): neither an ignored folder nor a note that is not on this Mac
        if crate::indexer::ignored(&rel) || crate::guards::dataless(&abs) {
            continue;
        }
        let Ok(text) = crate::vault::read_lenient(&abs) else { continue };
        if crate::passages::kind(&rel, Some(&text)) != crate::passages::Kind::Chat || crate::picture_notes::written(&text) {
            continue;
        }
        for p in exchanges(&rel, &text) {
            if queued.contains(&format!("{rel}#{}", p.anchor)) {
                first.push((rel.clone(), p.anchor, p.text));
            } else {
                let key = (rel.clone(), p.anchor.clone());
                let edited = keyed_text.get(&key).is_some_and(|h| *h != crate::store::sha256_hex(p.text.as_bytes()));
                if !keyed.contains(&key) || edited {
                    todo.push((rel.clone(), p.anchor, p.text));
                }
            }
        }
    }
    first.append(&mut todo);
    // 27 §9 step 7: an exchange that is sensitive is not sent to an agent whose text is redacted; it waits
    let lane = complete.lane();
    let redacted = crate::agents::get(lane).is_some_and(|a| a.redacted);
    let all = first.len();
    let todo: Vec<_> = first.into_iter().filter(|(_, _, text)| !(redacted && crate::redact::sensitive(text))).collect();
    let waiting = all - todo.len();
    let mut rekeyed: Vec<String> = vec![];
    let mut prog = Progress { left: todo.len() + waiting, ..Default::default() };
    let mut i = 0;
    while i < todo.len() {
        if SystemTime::now() >= deadline {
            prog.stopped = Some("deadline".into());
            break;
        }
        let (mut pack, mut size): (Vec<&(String, String, String)>, usize) = (vec![], 0);
        // a pack never holds one anchor twice: a reply item names exactly one exchange (31 §7)
        while i < todo.len() && (pack.is_empty() || (size + todo[i].2.len() <= PACK && !pack.iter().any(|e| e.1 == todo[i].1))) {
            size += todo[i].2.len();
            pack.push(&todo[i]);
            i += 1;
        }
        if let Err(e) = crate::lanes::reserve(state, lane) {
            prog.stopped = Some(e.msg);
            break;
        }
        let body: String = pack.iter().map(|(_, a, t)| format!("\n--- exchange {a} ---\n{t}\n")).collect();
        prog.calls += 1;
        let reply = match complete.complete_json(&format!("{PROMPT}{body}")) {
            Ok(r) => r,
            Err(e) if matches!(e.kind, Kind::UsageLimit | Kind::RunFailure | Kind::CapReached) => {
                crate::lanes::halt_on_limit(state, lane, &e);
                prog.stopped = Some(e.msg);
                break;
            }
            Err(_) => continue, // a bad reply: these exchanges stay without keys and come back next night
        };
        // a reply that names an exchange twice keys it once: it is one exchange done, not two
        let mut handled = std::collections::HashSet::new();
        for item in reply["exchanges"].as_array().into_iter().flatten() {
            let Some(anchor) = item["anchor"].as_str() else { continue };
            let Some((path, _, text)) = pack.iter().find(|(_, a, _)| a == anchor) else { continue };
            if !handled.insert(anchor) {
                continue;
            }
            let mut keys = rows(item, model);
            let seen = crate::store::sha256_hex(text.as_bytes());
            keys.push(("passage".into(), seen.clone(), format!("passage:{seen}"))); // never embedded or scored
            store.put_keys(path, anchor, &keys)?;
            prog.keyed += 1;
            let at = format!("{path}#{anchor}");
            if queued.contains(&at) {
                rekeyed.push(at);
            }
        }
    }
    if !rekeyed.is_empty() {
        crate::selftest::dequeue(state, &rekeyed)?;
    }
    prog.left = prog.left.saturating_sub(prog.keyed);
    Ok(prog)
}

/// Embeds the keys that have no vector yet with the night's helper (27 §5) → how many.
pub fn embed_missing(state: &Path, helper: &crate::helper::Helper, deadline: SystemTime) -> Result<usize> {
    let mut store = Store::open(state)?;
    store.rehash_keys(&helper.model)?; // after a model change every key is missing a vector of this model
    let mut done = 0;
    for chunk in store.keys_missing()?.chunks(16) {
        let inputs: Vec<Value> = chunk.iter().map(|(_, t)| Value::String(crate::helper::document("search key", t))).collect();
        let (vectors, _) = helper.embed(&inputs, deadline).map_err(|f| Error::new(Kind::Internal, f.to_string()))?;
        for ((hash, _), v) in chunk.iter().zip(vectors) {
            store.put_vector(hash, &helper.model, &v)?;
            done += 1;
        }
    }
    Ok(done)
}
