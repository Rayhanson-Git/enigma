//! The incremental indexer (06 §2–§4).
use crate::embed::Embedder;
use crate::error::{Error, Kind, Result};
use crate::extractor::Extract;
use crate::graph::{self, Graph};
use crate::vault::Vault;
use jiff::civil::DateTime;
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const DEFAULT_BATCH: usize = 25;
const MAX_ATTEMPTS: i64 = 3;
pub const CARETAKER_NOTES: [&str; 3] = ["Claude/Organizer.md", "Claude/Librarian.md", "Claude/Archive.md"];
const DEFAULT_IGNORE: [&str; 1] = ["copilot"];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Failure {
    pub error: String,
    pub attempts: i64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Manifest {
    pub hashes: IndexMap<String, String>,
    pub failures: IndexMap<String, Failure>,
}

impl Manifest {
    pub fn path(state_dir: &Path) -> std::path::PathBuf {
        state_dir.join("manifest.json")
    }

    /// Load (06 §2).
    pub fn load(state_dir: &Path) -> Result<Manifest> {
        let p = Self::path(state_dir);
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Manifest::default()),
            Err(e) => return Err(Error::io(&e, &p)),
        };
        let v: Value = serde_json::from_slice(&bytes)
            .map_err(|e| Error::new(Kind::InvalidData, format!("unreadable manifest {}: {e}", p.display())))?;
        // valid JSON of another shape is no manifest: taken for empty, every note would be read again
        if !v.is_object() || ["hashes", "failures"].iter().any(|k| !v[*k].is_null() && !v[*k].is_object()) {
            return Err(Error::new(Kind::InvalidData, format!("unreadable manifest {}: it does not have a manifest's shape", p.display())));
        }
        let mut m = Manifest::default();
        if let Some(h) = v.get("hashes").and_then(Value::as_object) {
            for (k, val) in h {
                m.hashes.insert(k.clone(), val.as_str().map_or_else(|| val.to_string(), String::from));
            }
        }
        if let Some(f) = v.get("failures").and_then(Value::as_object) {
            for (k, val) in f {
                let fail = match val {
                    Value::String(s) => Failure { error: s.clone(), attempts: 1 },
                    other => Failure {
                        error: other.get("error").and_then(Value::as_str).unwrap_or_default().to_string(),
                        attempts: other.get("attempts").and_then(Value::as_i64).unwrap_or(1),
                    },
                };
                m.failures.insert(k.clone(), fail);
            }
        }
        for c in CARETAKER_NOTES {
            m.hashes.shift_remove(c);
            m.failures.shift_remove(c);
        }
        Ok(m)
    }

    /// Save: temp file then rename, indented File JSON without a trailing newline.
    pub fn save(&self, state_dir: &Path) -> Result<()> {
        let p = Self::path(state_dir);
        crate::vault::replace_file(&p, crate::json::indented(self).as_bytes()).map_err(|e| Error::io(&e, &p))
    }

    /// rename_manifest_entry(old, new) (06 §2).
    pub fn rename_entry(state_dir: &Path, old: &str, new: &str) -> Result<()> {
        let mut m = Self::load(state_dir)?;
        let mut moved = false;
        if let Some(h) = m.hashes.shift_remove(old) {
            m.hashes.insert(new.into(), h);
            moved = true;
        }
        if let Some(f) = m.failures.shift_remove(old) {
            m.failures.insert(new.into(), f);
            moved = true;
        }
        if moved { m.save(state_dir) } else { Ok(()) }
    }
}

/// In a folder that no model reads (06 §3).
pub fn ignored(rel: &str) -> bool {
    DEFAULT_IGNORE.contains(&rel.split('/').next().unwrap_or(""))
}

/// scan_notes(vault) (06 §3): path → SHA-256 of the raw bytes.
pub fn scan_notes(v: &Vault) -> Result<IndexMap<String, String>> {
    let mut out = IndexMap::new();
    for (abs, rel) in crate::search::walk(v, None)? {
        let skip = if crate::switches::call_on("drawers") {
            // 24 §4 rule 1: the kind decides; generated notes, instructions and entities never feed extraction
            use crate::passages::Kind;
            !matches!(crate::passages::kind(&rel, None), Kind::Note | Kind::Session | Kind::Chat)
        } else {
            // 36 §3: a transcript's conversation is read already
            rel.starts_with("Claude/Graph/") || CARETAKER_NOTES.contains(&rel.as_str()) || rel.starts_with(crate::transcripts::FOLDER)
        };
        if skip || ignored(&rel) {
            continue;
        }
        if crate::guards::active() && crate::guards::dataless(&abs) {
            out.insert(rel, crate::guards::SKIPPED_HASH.into());
            continue;
        }
        // unreadable: the empty hash keeps it pending, so run records the read error per note (24 §2: '-' with the guards)
        let hash = match std::fs::read(&abs) {
            // 36 §1.6: a transcript note that its path does not show
            Ok(bytes) if crate::picture_notes::written(&String::from_utf8_lossy(&bytes)) => continue,
            Ok(bytes) => Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect(),
            Err(_) if crate::guards::active() => crate::guards::SKIPPED_HASH.into(),
            Err(_) => String::new(),
        };
        out.insert(rel, hash);
    }
    if crate::guards::active() {
        for note in crate::guards::blind_spots(v).1 {
            out.entry(note).or_insert_with(|| crate::guards::SKIPPED_HASH.into());
        }
    }
    Ok(out)
}

/// pending_notes(manifest, scan) (06 §3) → (pending, benched).
pub fn pending_notes(m: &Manifest, scan: &IndexMap<String, String>) -> (Vec<String>, i64) {
    let (mut pending, mut benched) = (Vec::new(), 0);
    for (path, hash) in scan {
        if hash == crate::guards::SKIPPED_HASH {
            continue; // 24 §2 rule 2: a skipped note is never pending
        }
        match m.failures.get(path) {
            Some(f) if f.attempts >= MAX_ATTEMPTS => benched += 1,
            Some(_) => pending.push(path.clone()),
            None if m.hashes.get(path) != Some(hash) => pending.push(path.clone()),
            None => {}
        }
    }
    (pending, benched)
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Counts {
    pub processed: i64,
    pub entities_created: i64,
    pub entities_merged: i64,
    pub mentions_added: i64,
    pub relations_added: i64,
    pub mentions_retracted: i64,
    pub failed: i64,
    pub skipped: i64,
    pub remaining: i64,
    /// Notes no lane could read this run; they wait and cost no attempt (27 §2).
    #[serde(skip_serializing_if = "is_zero")]
    pub waiting: i64,
    /// Why the batch ended early: a spent allowance or a resting lane (27 §2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
    /// Agents this run found it may not use, while another read the notes (27 §9 step 5).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alerts: Vec<String>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

pub struct Options {
    pub batch: usize,
    pub force: bool,
    pub retry_failures: bool,
    /// Only notes whose file changed on the local day (27 §3).
    pub changed_today: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { batch: DEFAULT_BATCH, force: false, retry_failures: false, changed_today: false }
    }
}

/// The per-note work of run (06 §4): read, extract, retract stale mentions, apply.
fn index_note(v: &Vault, path: &str, ex: &dyn Extract, cache: Option<&Graph>, now: &DateTime) -> Result<(graph::ApplyCounts, i64)> {
    let text = v.read(path)?;
    let x = ex.extract(path, &text)?;
    let mut retracted = 0;
    for ent in cache.map(|g| g.note_entity_paths(path)).unwrap_or_default() {
        match graph::remove_mention(v, &format!("{ent}.md"), path) {
            Ok(true) => retracted += 1,
            Ok(false) => {}
            Err(e) if e.is(Kind::VaultError) => {}
            Err(e) => return Err(e),
        }
    }
    Ok((graph::apply(v, path, &x, now)?, retracted))
}

/// run (06 §4); emb None skips the embedding precompute.
pub fn run(v: &Vault, state_dir: &Path, ex: &dyn Extract, emb: Option<&dyn Embedder>, o: &Options, now: &DateTime) -> Result<Counts> {
    let mut m = Manifest::load(state_dir)?;
    if o.retry_failures {
        m.failures.clear();
    }
    let scan = scan_notes(v)?;
    // 24 §2 rule 2: a note the guards set aside is never pending, a forced run included
    let forced = || scan.iter().filter(|(_, h)| h.as_str() != crate::guards::SKIPPED_HASH).map(|(p, _)| p.clone()).collect();
    let (mut pending, skipped) = if o.force { (forced(), 0) } else { pending_notes(&m, &scan) };
    if o.changed_today {
        let today = jiff::ZonedDateTime::now().date();
        let changed = |rel: &String| {
            std::fs::metadata(v.root.join(rel)).and_then(|m| m.modified()).is_ok_and(|t| jiff::Timestamp::try_from(t).is_ok_and(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).date() == today))
        };
        pending.retain(changed);
    }
    let mut c = Counts { skipped, ..Default::default() };
    let db = state_dir.join("graph.db");
    let cache = match db.exists() {
        false => None,
        true => match Graph::load(&db) {
            Ok(g) => Some(g),
            // an unusable cache is rebuilt from the markdown, not a reason to stop
            Err(_) => {
                graph::rebuild(v, &db)?;
                Some(Graph::load(&db)?)
            }
        },
    };
    // the first extractor fault, and whether any note failed for a reason of its own (06 §4 step 10)
    let (mut extractor_fault, mut note_fault) = (None, false);
    let mut run_failed: Option<Error> = None;
    // the notes this run counted an attempt for: an outage gives back only these
    let mut counted: Vec<&String> = vec![];
    for path in &pending {
        // a note that waits takes no place in the batch: enough of them would keep every later note out
        if (c.processed + c.failed) as usize >= o.batch {
            break;
        }
        match index_note(v, path, ex, cache.as_ref(), now) {
            // 24 §1 rule 7: a sign-in or CLI failure stops the batch and costs no note an attempt
            Err(e) if e.kind == Kind::RunFailure => {
                run_failed = Some(e);
                break;
            }
            // 27 §2: a spent allowance or a resting lane ends the batch cleanly; no attempt is used
            Err(e) if matches!(e.kind, Kind::CapReached | Kind::UsageLimit) => {
                let left = pending.len().min(o.batch.saturating_add(c.waiting as usize)).saturating_sub((c.processed + c.failed + c.waiting) as usize);
                c.stopped = Some(if e.kind == Kind::CapReached { format!("{}; {left} notes wait", e.msg) } else { e.msg });
                break;
            }
            Err(e) if e.kind == Kind::Deferred => c.waiting += 1,
            Ok((a, retracted)) => {
                c.entities_created += a.entities_created;
                c.entities_merged += a.entities_merged;
                c.mentions_added += a.mentions_added;
                c.relations_added += a.relations_added;
                c.mentions_retracted += retracted;
                m.hashes.insert(path.clone(), scan[path].clone());
                m.failures.shift_remove(path);
                c.processed += 1;
            }
            // errors never stop the run: record them and retry on later runs (06 §4)
            Err(e) => {
                let from_extractor = e.kind == Kind::ExtractorError;
                let msg: String = if from_extractor { e.msg } else { e.to_string() }.chars().take(300).collect();
                if from_extractor {
                    extractor_fault.get_or_insert_with(|| msg.clone());
                } else {
                    note_fault = true;
                }
                let attempts = m.failures.get(path).map_or(0, |f| f.attempts) + 1;
                m.failures.insert(path.clone(), Failure { error: msg, attempts });
                counted.push(path);
                c.failed += 1;
            }
        }
    }
    c.remaining = pending.len().saturating_sub(o.batch.saturating_add(c.waiting as usize)) as i64;
    // every note tried failed on the extractor: a dead login or network, not bad notes, so no attempt is used up
    let outage = extractor_fault.filter(|_| c.processed == 0 && c.failed >= 2 && !note_fault);
    if outage.is_some() {
        for path in counted {
            if let Some(f) = m.failures.get_mut(path) {
                f.attempts -= 1;
            }
        }
    }
    m.save(state_dir)?;
    // the notes done before a run failure are no longer pending: the cache takes their entities first
    let rebuilt = if c.processed > 0 || (run_failed.is_none() && !db.exists()) { graph::rebuild(v, &db) } else { Ok(()) };
    if let Some(e) = run_failed {
        return Err(e); // a rebuild error never hides it
    }
    rebuilt?;
    // 35 §2: with the note lane, search never reads these vectors, so none is worked out for it
    if let Some(emb) = emb.filter(|_| !crate::switches::Switches::load(state_dir).on("note_lane")) {
        // notes that cannot be read are left out; their failures are in the manifest
        let texts: Vec<(String, String)> =
            crate::search::walk(v, None)?.into_iter().filter_map(|(abs, rel)| crate::vault::read_lenient(&abs).ok().map(|t| (rel, t))).collect();
        crate::search::note_vectors(v, state_dir, emb, Some(&texts), true)?;
    }
    if let Some(first) = outage {
        let msg = format!("index outage: all {} notes tried failed ({first}); no attempt was counted", c.failed);
        return Err(Error::new(Kind::ExtractorError, msg));
    }
    // an agent that may not be used while another read the notes; the line that stopped the run stands in `stopped`
    c.alerts = ex.alerts().into_iter().filter(|a| !c.stopped.as_deref().is_some_and(|s| s.starts_with(a.as_str()))).collect();
    Ok(c)
}
