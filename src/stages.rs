//! The stage runner and the re-read (27 §6), and the caption gate's lists (27 §7).
use crate::documents::{Failure, LIMIT};
use crate::error::{Error, Kind, Result};
use crate::extractor::Extract;
use crate::gate::{self, Verdict};
use crate::passages::Kind as NoteKind;
use crate::picture_text::{self, Reader};
use crate::switches::Switches;
use crate::vault::Vault;
use jiff::civil::DateTime;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::{Instant, SystemTime};

const DIR: &str = "reread";
const GROWTH: f64 = 1.30;
const DUPLICATES: f64 = 0.05;

/// The packs of the re-read: (id, note, text), notes of kind chat, note or session, exchanges joined up to PACK.
pub fn packs(v: &Vault) -> Result<Vec<(String, String, String)>> {
    let mut out = vec![];
    for (abs, rel) in crate::search::walk(v, None)? {
        let Ok(text) = crate::vault::read_lenient(&abs) else { continue };
        if !matches!(crate::passages::kind(&rel, Some(&text)), NoteKind::Chat | NoteKind::Note | NoteKind::Session) {
            continue;
        }
        let units = crate::passages::raw_units(&rel, &text, crate::night_embed::MAX_CHARS);
        let (mut first, mut body) = (String::new(), String::new());
        for (anchor, a, b) in units {
            let unit = text[a..b].trim_end();
            if !body.is_empty() && body.len() + unit.len() > crate::keys::PACK {
                out.push((format!("{rel}#{first}"), rel.clone(), std::mem::take(&mut body)));
            }
            if body.is_empty() {
                first = anchor;
            }
            body.push_str(unit);
            body.push_str("\n\n");
        }
        if !body.is_empty() {
            out.push((format!("{rel}#{first}"), rel, body));
        }
    }
    Ok(out)
}

/// (entity notes, duplicate share) of the graph folder: duplicates have the same casefolded name.
fn graph_shape(v: &Vault) -> (usize, f64) {
    let dir = v.root.join("Claude/Graph");
    let names: Vec<String> = walkdir::WalkDir::new(&dir)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file() && e.file_name().to_string_lossy().ends_with(".md"))
        .map(|e| crate::text::casefold(e.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default().as_str()))
        .collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for n in &names {
        *seen.entry(n.as_str()).or_default() += 1;
    }
    let dups: usize = seen.values().filter(|c| **c > 1).map(|c| c - 1).sum();
    (names.len(), if names.is_empty() { 0.0 } else { dups as f64 / names.len() as f64 })
}

/// The saved progress; only a missing file is a new run: one that cannot be read would bill every applied pack again (27 §6).
fn load(file: &Path) -> Result<Value> {
    let broken = |why: String| Error::new(Kind::InvalidData, format!("the re-read's progress {} cannot be read ({why}); nothing was called, the file is left as it is", file.display()));
    match std::fs::read(file) {
        Ok(b) => serde_json::from_slice::<Value>(&b).map_err(|e| broken(e.to_string())).and_then(|v| if v.is_object() { Ok(v) } else { Err(broken("not an object".into())) }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(broken(e.to_string())),
    }
}

/// The re-read's progress, written whole (temporary file, rename): a kill never leaves half a file (27 §6).
fn save(file: &Path, st: &Value) -> Result<()> {
    let tmp = file.with_extension(format!("json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, crate::json::indented(st)).and_then(|_| std::fs::rename(&tmp, file)).map_err(|e| Error::io(&e, file))
}

/// reread(v, state, extractor, deadline, now) (27 §6) → its progress line.
pub fn reread(v: &Vault, state: &Path, ex: &dyn Extract, deadline: SystemTime, now: &DateTime) -> Result<String> {
    let sw = Switches::load(state);
    // the extractor's own seal, fixed when it was built: the switch may have changed since (24 §1)
    if !sw.on("seal") || !ex.sealed() || sw.lane().is_none() {
        return Err(Error::vault("the re-read needs the seal on and extractor_lane set: no unsealed or default-lane call reads every note"));
    }
    if sw.path("reread_snapshot").is_none_or(|p| !p.is_dir()) {
        return Err(Error::vault("the re-read needs reread_snapshot to name the pinned snapshot folder"));
    }
    let _lock = crate::lock::acquire(state)?; // entity notes are written: one caretaker at a time
    let dir = state.join(DIR);
    std::fs::create_dir_all(dir.join("replies")).map_err(|e| Error::io(&e, &dir))?;
    let file = dir.join("state.json");
    let mut st = load(&file)?;
    if st.get("entities_at_start").is_none() {
        st["entities_at_start"] = json!(graph_shape(v).0);
        save(&file, &st)?;
    }
    let start = st["entities_at_start"].as_u64().unwrap_or(0) as f64;
    let mut done: BTreeSet<String> = st["done"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    let all = packs(v)?;
    let done_before = done.len();
    let (mut calls, mut stop, mut unapplied) = (0usize, None::<String>, None::<String>);
    let todo: Vec<&(String, String, String)> = all.iter().filter(|(id, _, _)| !done.contains(id)).collect();
    for (id, note, text) in todo {
        if SystemTime::now() >= deadline {
            stop = Some("deadline".into());
            break;
        }
        let (count, dup) = graph_shape(v);
        if start > 0.0 && count as f64 > start * GROWTH {
            stop = Some(format!("re-read held: entities grew past {}% of the start", (GROWTH * 100.0) as u32));
            break;
        }
        if dup >= DUPLICATES {
            stop = Some(format!("re-read held: duplicates reached {:.0}%", dup * 100.0));
            break;
        }
        // 27 §6: the re-read uses at most half of a day's allowance, so the keys stage and the focus are never starved
        if let (used, Some(cap)) = crate::lanes::used_today(state)?
            && used * 2 >= cap
        {
            stop = Some(format!("re-read paused: half of today's {cap} calls are left for the other stages"));
            break;
        }
        calls += 1;
        match ex.extract(note, text) {
            Ok(x) => {
                let reply = json!({"pack": id, "entities": x.entities.iter().map(|e| json!({"name": e.name, "type": e.ty, "aliases": e.aliases, "summary": e.summary})).collect::<Vec<_>>(),
                    "relations": x.relations.iter().map(|r| json!({"from": r.from, "rel": r.rel, "to": r.to})).collect::<Vec<_>>()});
                let name = crate::store::sha256_hex(id.as_bytes());
                std::fs::write(dir.join("replies").join(format!("{name}.json")), crate::json::indented(&reply)).map_err(|e| Error::io(&e, &dir))?;
                match crate::graph::apply(v, note, &x, now) {
                    Ok(_) => {
                        done.insert(id.clone());
                        st["done"] = json!(done);
                        save(&file, &st)?;
                    }
                    // the pack comes back next night; a second failure means the vault cannot be written: stop
                    Err(e) if unapplied.is_some() => {
                        stop = Some(format!("re-read stopped: {e}"));
                        break;
                    }
                    Err(e) => unapplied = Some(format!("a reply was not applied, its pack comes back next night: {e}")),
                }
            }
            Err(e) if matches!(e.kind, Kind::CapReached | Kind::UsageLimit | Kind::RunFailure) => {
                if e.kind == Kind::CapReached {
                    calls -= 1; // the allowance refused it: no call was made
                }
                stop = Some(e.msg);
                break;
            }
            Err(e) if e.kind == Kind::Deferred => calls -= 1, // no lane read it: not a call
            Err(_) => {} // a bad reply: the pack comes back next night
        }
    }
    let left = all.len() - all.iter().filter(|(id, _, _)| done.contains(id)).count();
    // the pace is the packs this run finished, not its calls: a bad or unapplied reply finishes none (27 §6)
    let finished = done.len() - done_before;
    let pace = if finished == 0 { String::from("unknown") } else { left.div_ceil(finished).to_string() };
    // 27 §9 step 5: an agent that was not used while another read the packs is named; one that stopped the run stands in the stop
    let barred: String = ex.alerts().into_iter().filter(|a| stop.as_deref() != Some(a.as_str())).map(|a| format!("; {a}")).collect();
    Ok(format!("re-read: {calls} packs this run, {left} of {} left, nights needed at this pace: {pace}{}{barred}", all.len(), stop.or(unapplied).map_or(String::new(), |s| format!(" ({s})"))))
}

/// What holds a picture that got no verdict (27 §7.2): fixed sentences, never a word of a file.
const NO_READER: &str = "no text reader on this Mac";
const NOT_STARTED: &str = "the text reader could not be started";
const NOT_DOWNLOADED: &str = "not downloaded to this Mac";
const UNREADABLE: &str = "the file could not be read";
const WAITING: &str = "not checked yet";
const FAILED: &str = "the reader failed on it";
const CHANGED: &str = "changed while it was read";
/// A path the lists cannot hold: it would make one line read as two, or as another picture's.
const BAD_PATH: &str = "a line end or a tab in its path";

/// The caption gate's lists and its record (27 §7.2). A clear verdict releases nothing: `gate::cleared` alone does.
pub fn gate_lists(v: &Vault, state: &Path, pictures: &[String], reader: &Reader, deadline: SystemTime) -> Result<String> {
    const TAIL: &str = "nothing is sent before the owner has seen the lists";
    let dir = state.join(gate::DIR);
    std::fs::create_dir_all(&dir).and_then(|_| crate::config::owner_only(&dir, 0o700)).map_err(|e| Error::io(&e, &dir))?;
    let write = |name: &str, text: &str| {
        let file = dir.join(name);
        gate::write_whole(&file, text.as_bytes()).map_err(|e| Error::io(&e, &file))
    };
    let listed = |rel: &str| !rel.contains(['\n', '\r', '\t']);
    let pictures: BTreeSet<&String> = pictures.iter().collect();
    let held: Vec<&&String> = pictures.iter().filter(|p| !gate::cleared(state, p)).collect();
    let cleared = pictures.len() - held.len();
    if !Switches::load(state).on("ocr") {
        write("skip.txt", &held.iter().filter(|p| listed(p)).map(|p| format!("{p}\t{NO_READER}\n")).collect::<String>())?;
        write("send.txt", "")?;
        return Ok(format!("captions: {cleared} pictures cleared, {} held ({NO_READER}); {TAIL}", held.len()));
    }
    // a reader that cannot say its version judges nothing tonight, and the record stays as it is
    let stamp = reader.version(LIMIT).ok().map(|version| gate::stamp(reader, &version));
    let mut record = stamp.as_deref().map(|stamp| gate::verdicts(state, stamp)).unwrap_or_default();
    let (mut read, mut clear, mut by_rule) = (0, 0, 0);
    let (mut send, mut skip) = (String::new(), String::new());
    let mut unjudged: BTreeMap<&str, usize> = BTreeMap::new();
    for rel in &pictures {
        let outcome = match v.resolve(rel) {
            _ if !listed(rel) => Err(BAD_PATH),
            _ if stamp.is_none() => Err(NOT_STARTED),
            Ok(abs) => judge(&abs, reader, &mut record, deadline, &mut read),
            Err(_) => Err(UNREADABLE),
        };
        match outcome {
            Ok(Verdict::Clear) => {
                clear += 1;
                send.push_str(&format!("{rel}\n"));
            }
            Ok(verdict) => {
                by_rule += 1;
                skip.push_str(&format!("{rel}\t{}\n", verdict.word()));
            }
            Err(why) => {
                *unjudged.entry(why).or_default() += 1;
                if why != BAD_PATH {
                    skip.push_str(&format!("{rel}\t{why}\n"));
                }
            }
        }
    }
    // the lists first: a record that cannot be written costs only tomorrow's reading
    write("skip.txt", &skip)?;
    write("send.txt", &send)?;
    if let Some(stamp) = &stamp {
        gate::keep_verdicts(state, stamp, &record).map_err(|e| Error::io(&e, &dir))?;
    }
    let why: String = unjudged.iter().map(|(why, n)| format!("; {n} {why}")).collect();
    let none: usize = unjudged.values().sum();
    Ok(format!("captions: {cleared} pictures cleared; verdicts by rules {}: {clear} clear, {by_rule} held, {none} with no verdict ({read} read{why}); {TAIL}", gate::RULES))
}

/// One picture's verdict (27 §7.2, steps 1 to 7), or the fixed sentence that holds it tonight. Only a verdict is recorded.
fn judge(abs: &Path, reader: &Reader, record: &mut HashMap<String, Verdict>, deadline: SystemTime, read: &mut usize) -> std::result::Result<Verdict, &'static str> {
    // hashing a file that is not downloaded would fetch it (24 §2)
    if crate::guards::dataless(abs) {
        return Err(NOT_DOWNLOADED);
    }
    // a pipe or a device named like a picture would be read for ever
    if !std::fs::metadata(abs).is_ok_and(|m| m.is_file()) {
        return Err(UNREADABLE);
    }
    let hash = crate::store::file_sha256(abs).map_err(|_| UNREADABLE)?;
    if let Some(known) = record.get(&hash) {
        return Ok(*known);
    }
    let left = deadline.duration_since(SystemTime::now()).unwrap_or_default();
    if left.is_zero() {
        return Err(WAITING);
    }
    let clock = Instant::now();
    // shortcut: a picture the reader fails on is read again every night, for up to LIMIT each; record the failure by its hash once such pictures are seen
    let text = match picture_text::read_all(abs, reader, LIMIT.min(left)) {
        Ok(text) => text,
        Err(Failure::NoProgram(..)) => return Err(NOT_STARTED),
        // a read that used all the time left was ended by the deadline, not by the picture
        Err(Failure::Failed(_)) if left < LIMIT && clock.elapsed() >= left => return Err(WAITING),
        Err(Failure::Failed(_)) => return Err(FAILED),
    };
    *read += 1;
    // a verdict belongs to the bytes its hash names: a picture changed meanwhile waits for the next night
    if crate::store::file_sha256(abs).ok().as_deref() != Some(hash.as_str()) {
        return Err(CHANGED);
    }
    let verdict = gate::verdict(&text.text, text.cut);
    record.insert(hash, verdict);
    Ok(verdict)
}
