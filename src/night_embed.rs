//! The night embedding pass (20): fills the passage store through the embedding helper.
use crate::documents;
use crate::error::{Error, Kind, Result};
use crate::helper::{self, Fault, Helper, Load, Settings};
use crate::media::{self, Tools, Type};
use crate::passages::{self, embedded, kind, split};
use crate::picture_text;
use crate::store::{Row, Store, file_sha256, sha256_hex, window_hash};
use crate::vault::Vault;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::TryLockError;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// The window size that found the exact exchange best in the bake-off.
pub const MAX_CHARS: usize = 1800;
pub const STATE_FILE: &str = "embed_night.json";
const LOCK: &str = "embed.lock";
const LOCK_TRIES: usize = 5;
const TEXT_TIMEOUT: Duration = Duration::from_secs(120);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(600);
const PRESSURE_EVERY: usize = 25;
const FAILURES_IN_A_ROW: usize = 3;
const STALLED_RUNS: u32 = 3;
const SAME: f32 = 0.999;
const MIXED: &str = "mixed";
const DOCUMENTS_STAMP: &str = "documents_stamp";
const PICTURES_STAMP: &str = "picture_text_stamp";
const CHECK_TEXTS: [(&str, &str); 2] = [
    ("text:1", "Enigma self-check: the lighthouse keeper logs the tide at dawn."),
    ("text:2", "Enigma self-check: invoices are filed by month in the blue folder."),
];
/// A 64 by 64 red and blue checkerboard.
const CHECK_PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x40\x00\x00\x00\x40\x08\x02\x00\x00\x00\x25\x0b\xe6\x89\x00\x00\x00\x66\x49\x44\x41\x54\x78\xda\xed\xd9\xc1\x09\x00\x20\x0c\x03\xc0\x8e\xe2\x08\x1d\xc9\x51\x1d\xc1\x91\x9c\xa1\x05\x41\xf0\x20\xef\xd0\x7b\x86\xc6\xce\x2c\x65\xcc\x55\xca\xed\xfe\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x68\x03\x5e\x3b\xa8\xda\x0f\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xd0\x07\x58\x64\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xfe\x03\x16\x19\x00\x00\x00\x00\x00\x00\x00\x00\x00\xc0\x77\x80\x03\xc2\x65\x81\x1e\x09\x28\x0a\x7f\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Pin,
    Start,
    SelfCheck,
    Server,
    Stalled,
}

impl Health {
    /// The exit code (20 §4).
    pub fn code(self) -> i32 {
        10 + self as i32
    }

    pub fn name(self) -> &'static str {
        ["pin", "start", "selfcheck", "server", "stalled"][self as usize]
    }
}

/// Files done, files in the vault, windows in the store.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cover {
    pub done: usize,
    pub total: usize,
    pub windows: usize,
}

/// The documents of one run (32 §5).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Docs {
    pub cover: Cover,
    /// converted this run and without text
    pub empty: usize,
    pub failed: usize,
    /// in the store, cut at the cap
    pub cut: usize,
    /// queued and not reached
    pub waiting: usize,
    /// converters that could not be started: (program, the system's message)
    pub missing: Vec<(String, String)>,
}

/// The pictures' text of one run (33 §4).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Pictures {
    /// read with every unit embedded, pictures in the vault, units in the store
    pub cover: Cover,
    /// read this run, with text or without
    pub read: usize,
    /// spent in the reader this run
    pub seconds: f64,
    /// in the store, without text
    pub without: usize,
    pub failed: usize,
    pub unreadable: usize,
    /// queued and not reached
    pub waiting: usize,
    /// with text and no parent exchange in any chat: search never returns them
    pub orphans: usize,
    /// the reader when it could not be started: (program, the system's message)
    pub missing: Option<(String, String)>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub text_done: usize,
    pub text_total: usize,
    pub notes: usize,
    /// image, audio, video
    pub media: [Cover; 3],
    pub media_off: bool,
    /// media to do and no media file set: the media wait, and are not work left (20 §2 step 3)
    pub media_wait: bool,
    /// none while documents are switched off
    pub documents: Option<Docs>,
    /// none while picture text is switched off
    pub pictures: Option<Pictures>,
    pub other: usize,
    pub unreadable: usize,
    /// a walk met an entry it could not read, so nothing was forgotten (20 §2 step 7)
    pub blind: bool,
    pub failed: usize,
    pub embedded: usize,
    pub left: usize,
    pub tokens: u64,
    pub seconds: f64,
    pub peak_kb: u64,
    pub stopped: Option<String>,
    pub health: Option<(Health, String)>,
}

/// `{p}` of 20 §3: one decimal, rounded down, so 100.0 means all.
fn percent(done: usize, total: usize) -> String {
    let tenths = (done * 1000).checked_div(total).unwrap_or(1000);
    format!("{}.{}", tenths / 10, tenths % 10)
}

impl Report {
    /// The report lines (20 §3).
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "embed: coverage text {} of {} windows ({}%) in {} notes",
            self.text_done,
            self.text_total,
            percent(self.text_done, self.text_total),
            self.notes
        )];
        let off = match (self.media_off, self.media_wait) {
            (true, _) => " (media switched off)",
            (false, true) => " (waiting for a media file: eg2_mmproj)",
            _ => "",
        };
        for (kind, c) in [Type::Image, Type::Audio, Type::Video].into_iter().zip(self.media) {
            let windows = if kind == Type::Image { String::new() } else { format!(", {} windows", c.windows) };
            out.push(format!("embed: coverage {} {} of {} files ({}%){windows}{off}", kind.name(), c.done, c.total, percent(c.done, c.total)));
        }
        if let Some(d) = &self.documents {
            let c = d.cover;
            out.push(format!(
                "embed: coverage documents {} of {} files ({}%), {} windows; {} without text, {} failed, {} cut",
                c.done,
                c.total,
                percent(c.done, c.total),
                c.windows,
                d.empty,
                d.failed,
                d.cut
            ));
            out.extend(d.missing.iter().map(|(program, why)| format!("embed: documents: cannot run {program}: {why}")));
        }
        if let Some(p) = &self.pictures {
            let c = p.cover;
            out.push(format!(
                "embed: coverage picture text {} of {} pictures ({}%), {} windows; {} read in {:.0} s, {} without text, {} failed, {} unreadable, {} with no conversation",
                c.done,
                c.total,
                percent(c.done, c.total),
                c.windows,
                p.read,
                p.seconds,
                p.without,
                p.failed,
                p.unreadable,
                p.orphans
            ));
            out.extend(p.missing.iter().map(|(program, why)| format!("embed: picture text: cannot run {program}: {why}")));
        }
        out.push(format!("embed: not embedded: {} other files, {} unreadable, {} failed", self.other, self.unreadable, self.failed));
        if self.blind {
            out.push("embed: the walk met an entry it could not read (a folder that could not be listed); nothing was forgotten this run".into());
        }
        let rate = if self.seconds > 0.0 { self.tokens as f64 / self.seconds } else { 0.0 };
        let stopped = self.stopped.as_ref().map(|why| format!("; stopped: {why}")).unwrap_or_default();
        out.push(format!(
            "embed: run: {} windows embedded in {:.0} s ({} tokens, {rate:.0} a second), {} left; model server peak {} MB{stopped}",
            self.embedded,
            self.seconds,
            self.tokens,
            self.left,
            self.peak_kb / 1024
        ));
        if self.left > 0 && self.embedded > 0 {
            out.push(format!("embed: about {} more runs like this one to finish", self.left.div_ceil(self.embedded)));
        }
        if let Some((health, msg)) = &self.health {
            out.push(format!("embed: health {}: {msg}", health.name()));
        }
        out
    }
}

pub struct Options<'a> {
    pub deadline: SystemTime,
    pub text_only: bool,
    /// Is memory pressure critical right now?
    pub critical: &'a dyn Fn() -> bool,
    pub tools: Tools,
    /// The converters when `documents` is switched on (32); none: no document is converted.
    pub documents: Option<documents::Tools>,
    /// The reader when `picture_text` is switched on (33); none: no picture is read.
    pub pictures: Option<picture_text::Reader>,
}

/// The note date (20 §2): never a file time.
pub fn note_date(path: &str, text: &str) -> Option<String> {
    let meta = crate::vault::parse(text).ok();
    let field = |key: &str| {
        let value = crate::vault::get(meta.as_ref()?, key).map(crate::text::display)?;
        Some(crate::text::strip(&value).to_string()).filter(|s| !s.is_empty() && s != "null")
    };
    field("created").or_else(|| field("date")).or_else(|| {
        let day = path.rsplit('/').next()?.get(..10)?;
        let shaped = day.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
        shaped.then(|| day.to_string())
    })
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// Highest memory use of the model server while it is watched, in kB.
struct Peak {
    high: Arc<AtomicU64>,
    done: Arc<AtomicBool>,
}

impl Peak {
    fn watch(pid: u32) -> Peak {
        let peak = Peak { high: Arc::default(), done: Arc::default() };
        let (high, done) = (peak.high.clone(), peak.done.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &pid.to_string()]).output();
                let now = out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0);
                high.fetch_max(now, Ordering::Relaxed);
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        peak
    }

    fn stop(self) -> u64 {
        self.done.store(true, Ordering::Relaxed);
        self.high.load(Ordering::Relaxed)
    }
}

fn cosine(stored: &[f32], fresh: &[f32]) -> f32 {
    let norm = fresh.iter().map(|x| x * x).sum::<f32>().sqrt();
    if stored.len() != fresh.len() || norm == 0.0 {
        return 0.0;
    }
    stored.iter().zip(fresh).map(|(a, b)| a * b).sum::<f32>() / norm
}

/// One second of a 440 Hz tone.
fn check_tone() -> Vec<u8> {
    let samples: Vec<i16> = (0..16_000).map(|i| ((f64::from(i) * 440.0 * std::f64::consts::TAU / 16_000.0).sin() * 12_000.0) as i16).collect();
    media::wav(&samples)
}

/// The self-check (20 §2 step 4): known inputs must still give the stored vectors.
fn self_check(store: &Store, helper: &Helper, full: bool, deadline: SystemTime) -> Result<std::result::Result<(), String>> {
    let mut checks: Vec<(String, Value)> = CHECK_TEXTS.iter().map(|(name, text)| (name.to_string(), json!(helper::document("self-check", text)))).collect();
    if full {
        checks.push(("image:1".into(), helper::image(CHECK_PNG, "check.png")));
        checks.push(("audio:1".into(), helper::audio(&check_tone())));
    }
    for (name, input) in checks {
        let fresh = match helper.embed(std::slice::from_ref(&input), deadline) {
            Ok((mut vectors, _)) => vectors.remove(0),
            Err(f) => return Ok(Err(format!("check {name} could not be embedded: {}", f.msg))),
        };
        let hash = window_hash(&helper.model, &format!("selfcheck\n{name}"));
        match store.vector(&hash)? {
            None => store.put_vector(&hash, &helper.model, &fresh)?,
            Some(stored) if cosine(&stored, &fresh) >= SAME => {}
            Some(_) => return Ok(Err(format!("check {name} no longer gives its stored vector: the model or the server changed"))),
        }
    }
    Ok(Ok(()))
}

struct MediaFile {
    known: bool,
    rel: String,
    abs: PathBuf,
    kind: Type,
    hash: String,
}

struct DocFile {
    known: bool,
    rel: String,
    abs: PathBuf,
    kind: documents::Type,
    hash: String,
}

struct PicFile {
    known: bool,
    rel: String,
    abs: PathBuf,
    hash: String,
}

/// Files of the walk that are not notes: (absolute, rel).
type Files = [(PathBuf, String)];
/// Text windows waiting for a vector: (window hash, what the model is given).
type Windows = Vec<(String, String)>;

struct Pass<'a> {
    helper: &'a Helper,
    store: &'a mut Store,
    o: &'a Options<'a>,
    rep: &'a mut Report,
    requests: usize,
    failures_in_a_row: usize,
    /// the media part of the model is loaded
    full: bool,
}

impl Pass<'_> {
    /// Steps 5 and 7 for notes: rows written, the windows that need a vector returned (known files first), and
    /// the stamp to store when every note was read.
    fn scan_notes(&mut self, notes: Vec<(PathBuf, String)>, present: &mut HashSet<String>) -> Result<(Windows, Option<String>)> {
        let model = self.helper.model.clone();
        let stamp = format!("{model}|{MAX_CHARS}|{}", passages::RULES);
        // the stamp names the rules of the last pass that read every note; `mixed` says a later pass began under
        // other rules and has not been finished by one, so rows of both may stand side by side and none is skipped unread.
        // (The stamp itself stays: housekeeping reads the store's model from it, 34 §2.)
        let mixed = self.store.meta(MIXED)?.is_some_and(|m| !m.is_empty());
        let same_rules = !mixed && self.store.meta("stamp")?.as_deref() == Some(stamp.as_str());
        if !same_rules && !mixed {
            self.store.set_meta(MIXED, "1")?;
        }
        let (mut queue, mut queued): (Vec<(bool, String, String)>, HashSet<String>) = (vec![], HashSet::new());
        for (abs, rel) in notes {
            // reading a note that is not downloaded would fetch it (24 §2); its rows stay
            let bytes = if crate::guards::dataless(&abs) { None } else { std::fs::read(&abs).ok() };
            let Some(bytes) = bytes else {
                self.rep.unreadable += 1;
                present.insert(rel);
                continue;
            };
            let text = crate::text::normalize_newlines(&crate::text::decode_lenient(&bytes));
            let note_kind = kind(&rel, Some(&text));
            if !embedded(note_kind) {
                continue;
            }
            present.insert(rel.clone());
            let note_hash = sha256_hex(&bytes);
            let known = self.store.note_hash(&rel)?;
            if same_rules && known.as_deref() == Some(note_hash.as_str()) && self.store.missing(&rel)?.is_empty() {
                continue;
            }
            let date = note_date(&rel, &text);
            let (mut rows, mut docs) = (vec![], vec![]);
            for p in split(&rel, &text, MAX_CHARS) {
                let doc = helper::document(stem(&rel), &p.text);
                rows.push(Row { anchor: p.anchor, kind: note_kind.name().into(), date: p.date.or_else(|| date.clone()), hash: window_hash(&model, &doc) });
                docs.push(doc);
            }
            if known.as_deref() != Some(note_hash.as_str()) || self.store.rows(&rel)? != rows {
                self.store.replace(&rel, &note_hash, &rows)?;
            }
            for (row, doc) in rows.into_iter().zip(docs) {
                if !self.store.has_vector(&row.hash)? && queued.insert(row.hash.clone()) {
                    queue.push((known.is_some(), row.hash, doc));
                }
            }
        }
        // an unreadable note still has rows made under the old rules: it must be split again once it can be read
        let stamp = (self.rep.unreadable == 0).then_some(stamp);
        queue.sort_by_key(|(known, ..)| !known); // today's changes before the backfill; stable, so walk order stays
        Ok((queue.into_iter().map(|(_, hash, doc)| (hash, doc)).collect(), stamp))
    }

    /// Step 6: the media files that still need work (known files first).
    fn scan_media(&mut self, files: &Files, present: &mut HashSet<String>) -> Result<Vec<MediaFile>> {
        let mut queue = vec![];
        for (abs, rel) in files.iter().cloned() {
            let Some(kind) = media::media_type(&rel) else { continue };
            present.insert(rel.clone());
            if self.o.text_only {
                continue;
            }
            // hashing a file that is not downloaded would fetch it (24 §2); its rows stay
            if crate::guards::dataless(&abs) {
                self.rep.unreadable += 1;
                continue;
            }
            let Ok(hash) = file_sha256(&abs) else {
                self.rep.unreadable += 1;
                continue;
            };
            let known = self.store.note_hash(&rel)?;
            if known.as_deref() != Some(hash.as_str())
                && let Some(twin) = self.store.twin(&rel, &hash)?
                && media::media_type(&twin) == Some(kind)
            {
                let rows = self.store.rows(&twin)?;
                self.store.replace(&rel, &hash, &rows)?; // a moved file: same bytes, same windows
            }
            let rows = self.store.rows(&rel)?;
            let complete = !rows.is_empty()
                && self.store.note_hash(&rel)?.as_deref() == Some(hash.as_str())
                && of_model(&rows, &self.helper.model, &hash)
                && self.store.missing(&rel)?.is_empty();
            // a moved file took its rows over above; decoding needs the media part of the model
            if !complete && self.full {
                queue.push(MediaFile { known: known.is_some(), rel, abs, kind, hash });
            }
        }
        queue.sort_by_key(|f| !f.known);
        Ok(queue)
    }

    /// 32 §5 steps 1 and 2: the windows of converted documents that still lack a vector, and the documents to
    /// convert (known files first). With documents switched off a document is one of the other files.
    fn scan_documents(&mut self, files: &Files, present: &mut HashSet<String>) -> Result<(Windows, Vec<DocFile>)> {
        if self.o.documents.is_none() {
            return Ok(Default::default());
        }
        let stamp = format!("{}|{MAX_CHARS}|{}|{}", self.helper.model, documents::RULES, documents::CAP);
        if self.store.meta(DOCUMENTS_STAMP)?.as_deref() != Some(stamp.as_str()) {
            // units made under other rules or hashed for another model: every document is converted again in its turn
            self.store.remove_documents()?;
            self.store.set_meta(DOCUMENTS_STAMP, &stamp)?;
        }
        let (mut windows, mut queue, mut queued) = (vec![], vec![], HashSet::new());
        for (abs, rel) in files {
            let Some(kind) = documents::doc_type(rel) else { continue };
            present.insert(rel.clone());
            let known = self.store.note_hash(rel)?;
            // hashing a file that is not downloaded would fetch it (24 §2)
            let hash = if crate::guards::dataless(abs) { None } else { file_sha256(abs).ok() };
            let hash = match hash {
                Some(hash) if known.as_deref() != Some(hash.as_str()) => hash,
                same_or_unread => {
                    self.rep.unreadable += usize::from(same_or_unread.is_none());
                    // its rows stay: only what the model still owes them, from the stored text
                    let texts: HashMap<String, String> = self.store.document_texts(rel)?.into_iter().collect();
                    for row in self.store.missing(rel)? {
                        if let Some(text) = texts.get(&row.anchor).filter(|_| queued.insert(row.hash.clone())) {
                            windows.push((row.hash, helper::document(documents::title(rel), text)));
                        }
                    }
                    continue;
                }
            };
            if known.is_some() {
                // changed: its stored text is no longer what the file says, whatever its conversion gives tonight
                self.store.replace_document(rel, &hash, &[], &[], false)?;
            }
            queue.push(DocFile { known: known.is_some(), rel: rel.clone(), abs: abs.clone(), kind, hash });
        }
        queue.sort_by_key(|f| !f.known);
        if let Some(docs) = &mut self.rep.documents {
            docs.waiting = queue.len();
        }
        Ok((windows, queue))
    }

    /// A document when its turn comes (32 §5 step 4): converted, rows and texts written, windows embedded.
    /// False when the pass has to stop.
    fn document(&mut self, f: &DocFile, tools: &documents::Tools) -> Result<bool> {
        let left = self.o.deadline.duration_since(SystemTime::now()).unwrap_or_default();
        if left.is_zero() {
            self.rep.stopped = Some("the deadline has passed".into());
            return Ok(false);
        }
        let docs = self.rep.documents.get_or_insert_default();
        docs.waiting = docs.waiting.saturating_sub(1);
        let taken = match documents::text(&f.abs, f.kind, tools, documents::LIMIT.min(left)) {
            Ok(taken) if taken.text.is_empty() => {
                docs.empty += 1;
                return Ok(true);
            }
            Ok(taken) => taken,
            Err(failure) => {
                docs.failed += 1;
                if let documents::Failure::NoProgram(program, why) = failure
                    && !docs.missing.iter().any(|(known, _)| *known == program)
                {
                    docs.missing.push((program, why));
                }
                return Ok(true);
            }
        };
        let (mut rows, mut texts, mut inputs) = (vec![], vec![], vec![]);
        for (anchor, unit) in documents::units(&taken.text, MAX_CHARS) {
            let input = helper::document(documents::title(&f.rel), &unit);
            rows.push(Row { anchor, kind: documents::KIND.into(), date: None, hash: window_hash(&self.helper.model, &input) });
            texts.push(unit);
            inputs.push(input);
        }
        self.store.replace_document(&f.rel, &f.hash, &rows, &texts, taken.cut)?;
        for (row, input) in rows.iter().zip(inputs) {
            if !self.store.has_vector(&row.hash)? && !self.window(&row.hash, &json!(input), TEXT_TIMEOUT)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 33 §4 steps 1 and 2: the units of pictures already read that still lack a vector, and the pictures to
    /// read (those the store had read before first). With picture text switched off nothing is scanned.
    fn scan_pictures(&mut self, files: &Files) -> Result<(Windows, Vec<PicFile>)> {
        let Some(reader) = &self.o.pictures else { return Ok(Default::default()) };
        let stamp = format!("{}|{MAX_CHARS}|{}|{}|{}", self.helper.model, picture_text::RULES, picture_text::CAP, reader.langs);
        if self.store.meta(PICTURES_STAMP)?.as_deref() != Some(stamp.as_str()) {
            // units made under other rules, read in other languages or hashed for another model: every picture is read again in its turn
            self.store.remove_picture_text()?;
            self.store.set_meta(PICTURES_STAMP, &stamp)?;
        }
        let (mut windows, mut queue, mut queued, mut unreadable) = (vec![], vec![], HashSet::new(), 0);
        for (abs, rel) in files.iter().filter(|(_, rel)| media::media_type(rel) == Some(Type::Image)) {
            let known = self.store.picture_read(rel)?;
            // hashing a file that is not downloaded would fetch it (24 §2)
            let hash = if crate::guards::dataless(abs) { None } else { file_sha256(abs).ok() };
            match hash {
                Some(hash) if known.as_deref() != Some(hash.as_str()) => {
                    if known.is_some() {
                        // changed: its stored text is no longer what the picture says, whatever the reader gives tonight
                        self.store.forget_picture_text(rel)?;
                    }
                    queue.push(PicFile { known: known.is_some(), rel: rel.clone(), abs: abs.clone(), hash });
                }
                same_or_unread => {
                    unreadable += usize::from(same_or_unread.is_none());
                    // what is stored stays: only what the model still owes its units, from the stored text
                    let texts: HashMap<String, String> = self.store.document_texts(rel)?.into_iter().collect();
                    for row in self.store.picture_missing(rel)? {
                        if let Some(text) = texts.get(&row.anchor).filter(|_| queued.insert(row.hash.clone())) {
                            windows.push((row.hash, helper::document(picture_text::TITLE, text)));
                        }
                    }
                }
            }
        }
        queue.sort_by_key(|f| !f.known);
        let pictures = self.rep.pictures.get_or_insert_default();
        (pictures.waiting, pictures.unreadable) = (queue.len(), unreadable);
        Ok((windows, queue))
    }

    /// A picture when its turn comes (33 §4 step 3): read, its units and what was read written, the units embedded.
    /// False when the pass has to stop.
    fn picture(&mut self, f: &PicFile, reader: &picture_text::Reader) -> Result<bool> {
        let left = self.o.deadline.duration_since(SystemTime::now()).unwrap_or_default();
        if left.is_zero() {
            self.rep.stopped = Some("the deadline has passed".into());
            return Ok(false);
        }
        let pictures = self.rep.pictures.get_or_insert_default();
        pictures.waiting = pictures.waiting.saturating_sub(1);
        let clock = Instant::now();
        let read = picture_text::read(&f.abs, reader, documents::LIMIT.min(left));
        pictures.seconds += clock.elapsed().as_secs_f64();
        let text = match read {
            Ok(text) => text,
            // a read that used all the time left was cut by the night's deadline: it waits for the next night (33 §4)
            Err(_) if left < documents::LIMIT && clock.elapsed() >= left => {
                pictures.waiting += 1;
                self.rep.stopped = Some("the deadline has passed".into());
                return Ok(false);
            }
            Err(failure) => {
                pictures.failed += 1;
                if let documents::Failure::NoProgram(program, why) = failure {
                    pictures.missing.get_or_insert((program, why));
                }
                return Ok(true);
            }
        };
        // 33 §3: what is kept was read from the bytes its hash names; a picture changed meanwhile waits for the next night
        if file_sha256(&f.abs).ok().as_deref() != Some(f.hash.as_str()) {
            pictures.failed += 1;
            return Ok(true);
        }
        pictures.read += 1;
        let (mut rows, mut texts, mut inputs) = (vec![], vec![], vec![]);
        for (anchor, unit) in picture_text::units(&text, MAX_CHARS) {
            let input = helper::document(picture_text::TITLE, &unit);
            rows.push(Row { anchor, kind: picture_text::KIND.into(), date: None, hash: window_hash(&self.helper.model, &input) });
            texts.push(unit);
            inputs.push(input);
        }
        // also for a picture without text: it is remembered, and not read again until its bytes change
        self.store.put_picture_text(&f.rel, &f.hash, &rows, &texts)?;
        for (row, input) in rows.iter().zip(inputs) {
            if !self.store.has_vector(&row.hash)? && !self.window(&row.hash, &json!(input), TEXT_TIMEOUT)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// One window (step 8). False when the pass has to stop.
    fn window(&mut self, hash: &str, input: &Value, timeout: Duration) -> Result<bool> {
        let now = SystemTime::now();
        let stop = if now >= self.o.deadline {
            Some("the deadline has passed")
        } else if self.requests > 0 && self.requests.is_multiple_of(PRESSURE_EVERY) && (self.o.critical)() {
            Some("memory pressure is critical")
        } else {
            None
        };
        if let Some(why) = stop {
            self.rep.stopped = Some(why.into());
            return Ok(false);
        }
        self.requests += 1;
        match self.helper.embed(std::slice::from_ref(input), self.o.deadline.min(now + timeout)) {
            Ok((mut vectors, tokens)) => {
                self.store.put_vector(hash, &self.helper.model, &vectors.remove(0))?;
                self.rep.embedded += 1;
                self.rep.tokens += tokens;
                self.failures_in_a_row = 0;
            }
            Err(f) if f.fault == Fault::Deadline && SystemTime::now() >= self.o.deadline => {
                self.rep.stopped = Some("the deadline has passed".into());
                return Ok(false);
            }
            Err(f) => {
                self.failures_in_a_row += 1;
                if self.failures_in_a_row >= FAILURES_IN_A_ROW {
                    self.rep.health = Some((Health::Server, format!("{FAILURES_IN_A_ROW} requests failed in a row; the last: {}", f.msg)));
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// A media file when its turn comes: decoded, rows written, windows embedded. False when the pass has to stop.
    fn media_file(&mut self, f: &MediaFile) -> Result<bool> {
        let windows = match media::windows(&f.abs, f.kind, &self.o.tools) {
            Ok(w) => w,
            Err(_) => {
                self.rep.failed += 1;
                return Ok(true);
            }
        };
        let rows: Vec<Row> = windows
            .iter()
            .enumerate()
            .map(|(i, w)| Row { anchor: format!("m{}", i + 1), kind: w.kind.name().into(), date: None, hash: media_hash(&self.helper.model, w.kind, &f.hash, i + 1) })
            .collect();
        self.store.replace(&f.rel, &f.hash, &rows)?;
        for (row, w) in rows.iter().zip(&windows) {
            if !self.store.has_vector(&row.hash)? && !self.window(&row.hash, &w.input, MEDIA_TIMEOUT)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn work(&mut self, v: &Vault) -> Result<()> {
        if let Err(msg) = self_check(self.store, self.helper, self.full, self.o.deadline)? {
            self.rep.health = Some((Health::SelfCheck, msg));
            return Ok(());
        }
        let mut present = HashSet::new();
        // completeness comes from the very walks that fill `present`: a later walk cannot vouch for them
        let (notes, notes_complete) = crate::search::walk_checked(v, None, true)?;
        let walked: HashSet<String> = notes.iter().map(|(_, rel)| rel.clone()).collect();
        let (texts, stamp) = self.scan_notes(notes, &mut present)?;
        let (files, files_complete) = crate::search::walk_checked(v, None, false)?;
        // a note an older macOS holds as a placeholder file is in neither walk's notes: it is there, not downloaded
        // (24 §2), so its rows stay and, made under the earlier rules, they hold the stamp back as an unread note's do
        // (one left beside a note that is on the Mac stands for nothing: that note was walked and read, whatever its kind)
        let waiting: Vec<String> = files.iter().filter_map(|(_, rel)| crate::guards::waiting_note(rel)).filter(|note| !walked.contains(note)).collect();
        let stamp = stamp.filter(|_| waiting.is_empty());
        self.rep.unreadable += waiting.len();
        present.extend(waiting);
        let media = self.scan_media(&files, &mut present)?;
        // with documents switched off none is counted: a vault left with only documents is a vault that went away, as before
        let (unit_texts, docs) = self.scan_documents(&files, &mut present)?;
        let (picture_units, pictures) = self.scan_pictures(&files)?;
        self.rep.blind = !(notes_complete && files_complete);
        if !present.is_empty() && !self.rep.blind {
            // only here, after the complete walk; a walk that found nothing at all is a vault that went away
            self.store.remove_missing(&present)?;
            // and only here: a note the walk could not list keeps rows of the old rules, as an unreadable one does
            if let Some(stamp) = stamp {
                self.store.set_meta("stamp", &stamp)?;
                self.store.set_meta(MIXED, "")?;
            }
        }
        for (hash, doc) in texts.into_iter().chain(unit_texts) {
            if !self.window(&hash, &json!(doc), TEXT_TIMEOUT)? {
                return Ok(());
            }
        }
        if let Some(tools) = &self.o.documents {
            for file in &docs {
                if !self.document(file, tools)? {
                    return Ok(());
                }
            }
        }
        // 33 §4 step 3: after the documents, before the media, on the text load
        if let Some(reader) = &self.o.pictures {
            for (hash, unit) in picture_units {
                if !self.window(&hash, &json!(unit), TEXT_TIMEOUT)? {
                    return Ok(());
                }
            }
            for (at, file) in pictures.iter().enumerate() {
                // reading asks the model nothing, so the memory rule of step 8 is kept here: every 25 pictures
                if at > 0 && at.is_multiple_of(PRESSURE_EVERY) && (self.o.critical)() {
                    self.rep.stopped = Some("memory pressure is critical".into());
                    return Ok(());
                }
                if !self.picture(file, reader)? {
                    return Ok(());
                }
            }
        }
        for file in &media {
            if !self.media_file(file)? {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// The window hash of window n of a media file (20 §1).
fn media_hash(model: &str, kind: Type, file_hash: &str, n: usize) -> String {
    window_hash(model, &format!("media\n{}\n{file_hash}\n{n}\n{}", kind.name(), kind.seconds()))
}

/// Are these a media file's windows for this model? After a model change the old model's still have vectors.
fn of_model(rows: &[Row], model: &str, file_hash: &str) -> bool {
    rows.iter().all(|r| {
        let kind = [Type::Image, Type::Audio, Type::Video].into_iter().find(|t| t.name() == r.kind);
        let n = r.anchor.strip_prefix('m').and_then(|n| n.parse().ok());
        kind.zip(n).is_some_and(|(kind, n)| media_hash(model, kind, file_hash, n) == r.hash)
    })
}

/// Is there a media file whose windows the store does not hold complete for this model, here or under another path of its type?
/// Read-only (20 §2 step 3): the media part of the model is loaded only when there is media to do.
fn media_to_do(v: &Vault, store: &Store, model: &str) -> Result<bool> {
    for (abs, rel) in crate::search::walk_files(v, None, false)? {
        let Some(kind) = media::media_type(&rel) else { continue };
        if crate::guards::dataless(&abs) {
            continue; // not downloaded: hashing it would fetch it (24 §2)
        }
        let Ok(hash) = file_sha256(&abs) else { continue }; // unreadable: nothing could be embedded from it
        let holder = match store.note_hash(&rel)? {
            Some(known) if known == hash => Some(rel),
            _ => store.twin(&rel, &hash)?.filter(|twin| media::media_type(twin) == Some(kind)),
        };
        let complete = match holder {
            Some(path) => {
                let rows = store.rows(&path)?;
                !rows.is_empty() && of_model(&rows, model, &hash) && store.missing(&path)?.is_empty()
            }
            None => false,
        };
        if !complete {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Coverage from the store and the vault walk (20 §3).
fn cover(v: &Vault, store: &Store, rep: &mut Report) -> Result<()> {
    let files = store.files()?;
    let by_path: HashMap<&str, (usize, usize)> = files.iter().map(|(path, rows, open)| (path.as_str(), (*rows, *open))).collect();
    for (path, rows, open) in &files {
        if crate::vault::is_md(path) {
            rep.notes += 1;
            rep.text_total += rows;
            rep.text_done += rows - open;
        }
    }
    let mut owed = 0; // document windows without a vector
    let read: HashMap<String, (usize, usize)> = if rep.pictures.is_some() { store.pictures_read()?.into_iter().map(|(path, units, open)| (path, (units, open))).collect() } else { HashMap::new() };
    let (mut with_text, mut owed_units) = (HashSet::new(), 0); // pictures with text, and their units without a vector
    for (_, rel) in crate::search::walk_files(v, None, false)? {
        if let (Some(Type::Image), Some(pictures)) = (media::media_type(&rel), &mut rep.pictures) {
            pictures.cover.total += 1;
            if let Some((units, open)) = read.get(rel.as_str()) {
                pictures.cover.windows += units;
                pictures.cover.done += usize::from(*open == 0);
                pictures.without += usize::from(*units == 0);
                owed_units += open;
                if *units > 0 {
                    with_text.insert(rel.clone());
                }
            }
        }
        let cover = match (media::media_type(&rel), &mut rep.documents) {
            (Some(kind), _) => &mut rep.media[kind as usize],
            (None, Some(docs)) if documents::doc_type(&rel).is_some() => &mut docs.cover,
            _ => {
                rep.other += 1;
                continue;
            }
        };
        cover.total += 1;
        if let Some((rows, open)) = by_path.get(rel.as_str()) {
            cover.windows += rows;
            cover.done += usize::from(*open == 0);
            owed += if documents::doc_type(&rel).is_some() { *open } else { 0 };
        }
    }
    let media_open: usize = rep.media.iter().map(|c| c.total - c.done).sum();
    rep.media_wait &= media_open > 0; // nothing waits when every media file is embedded
    let media_left = if rep.media_off || rep.media_wait { 0 } else { media_open };
    rep.left = rep.text_total - rep.text_done + media_left;
    if let Some(docs) = &mut rep.documents {
        // 32 §5: an empty, failed or unreadable document is not work left, so it can never make a night look stalled
        rep.left += owed + docs.waiting;
        docs.cut = store.documents_cut()?;
    }
    if let Some(pictures) = &mut rep.pictures {
        // 33 §4: a failed, an unreadable or a textless picture is not work left
        rep.left += pictures.waiting + owed_units;
        pictures.orphans = without_parent(v, &with_text)?;
    }
    Ok(())
}

/// How many of these pictures no chat is the parent of (27 §4 step 1): search can never return them (33 §5).
fn without_parent(v: &Vault, pictures: &HashSet<String>) -> Result<usize> {
    if pictures.is_empty() {
        return Ok(0);
    }
    let read = |abs: PathBuf| {
        // a chat that is not downloaded is no parent tonight: reading it for this count would fetch it (24 §2)
        let bytes = if crate::guards::dataless(&abs) { None } else { std::fs::read(abs).ok() };
        bytes.map(|bytes| crate::text::normalize_newlines(&crate::text::decode_lenient(&bytes)))
    };
    let chats: Vec<(String, String)> =
        crate::search::walk(v, None)?.into_iter().filter_map(|(abs, rel)| Some((rel, read(abs)?))).filter(|(rel, text)| kind(rel, Some(text)) == passages::Kind::Chat).collect();
    Ok(pictures.len() - crate::media_map::parents(&chats, pictures).len())
}

fn hold_lock(state: &Path) -> Result<std::fs::File> {
    let path = state.join(LOCK);
    let file = std::fs::OpenOptions::new().read(true).append(true).create(true).open(&path).map_err(|e| Error::io(&e, &path))?;
    for attempt in 1.. {
        match file.try_lock() {
            Ok(()) => break,
            // a process that is just being started holds a copy of every open file for a moment
            Err(TryLockError::WouldBlock) if attempt < LOCK_TRIES => std::thread::sleep(Duration::from_millis(100)),
            Err(TryLockError::WouldBlock) => return Err(Error::new(Kind::LockBusy, format!("another embedding run is active ({})", path.display()))),
            Err(TryLockError::Error(e)) => return Err(Error::io(&e, &path)),
        }
    }
    Ok(file)
}

/// Stops the model server when it goes out of scope.
struct StopServer<'a>(&'a Path);

impl Drop for StopServer<'_> {
    fn drop(&mut self) {
        helper::stop_leftover(self.0);
    }
}

/// embed(vault, state, settings, deadline) (20 §2).
pub fn run(v: &Vault, state: &Path, s: &Settings, o: &Options) -> Result<Report> {
    let _lock = hold_lock(state)?;
    let mut store = Store::open(state)?;
    if o.documents.is_none() {
        // 32 §5: switched off, no document's text is kept, whatever ends this run; vectors stay
        store.remove_documents()?;
    }
    if o.pictures.is_none() {
        // 33 §4: the same for the text read inside pictures
        store.remove_picture_text()?;
    }
    let mut rep = Report {
        media_off: o.text_only,
        documents: o.documents.as_ref().map(|_| Docs::default()),
        pictures: o.pictures.as_ref().map(|_| Pictures::default()),
        ..Default::default()
    };
    let clock = Instant::now();
    // a run that stops at once takes no look (it hashes every media file): cover() settles it from the coverage (20 §2 step 3)
    rep.media_wait = !o.text_only && s.mmproj.is_none();
    if SystemTime::now() >= o.deadline {
        rep.stopped = Some("the deadline has passed".into());
    } else if (o.critical)() {
        rep.stopped = Some("memory pressure is critical".into());
    } else {
        let media = !o.text_only && media_to_do(v, &store, &helper::model_id(s))?;
        // without a media file the text is still embedded; a media file without its pin stays a pin fault
        let full = media && s.mmproj.is_some();
        rep.media_wait = media && !full;
        match helper::start(state, s, if full { Load::Full } else { Load::Text }, o.deadline) {
            Err(f) => rep.health = Some((if f.fault == Fault::Pin { Health::Pin } else { Health::Start }, f.msg)),
            Ok(helper) => {
                let _stop = StopServer(state); // also when the pass fails or panics: no server is left behind
                let peak = Peak::watch(helper.pid);
                let done = Pass { helper: &helper, store: &mut store, o, rep: &mut rep, requests: 0, failures_in_a_row: 0, full }.work(v);
                rep.peak_kb = peak.stop();
                done?;
            }
        }
    }
    cover(v, &store, &mut rep)?;
    rep.seconds = clock.elapsed().as_secs_f64();
    Ok(rep)
}

#[derive(Default, Serialize, Deserialize)]
struct Memo {
    alerted: Option<String>,
    stalled: u32,
}

/// The exit code and an extra report line (20 §4): a failure is reported once.
pub fn conclude(state: &Path, rep: &Report) -> (i32, Option<String>) {
    let file = state.join(STATE_FILE);
    let mut memo: Memo = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    // nothing left is progress, also for a run that stopped at once (20 §4: stalled runs left windows)
    let finished = rep.left == 0;
    let cause = match &rep.health {
        Some((health, _)) => Some(*health),
        // 33 §4: a picture that was read is progress, with text or without
        None if rep.embedded > 0 || rep.pictures.as_ref().is_some_and(|p| p.read > 0) || finished => {
            memo.stalled = 0;
            None
        }
        None => {
            memo.stalled += 1;
            (memo.stalled >= STALLED_RUNS).then_some(Health::Stalled)
        }
    };
    let (code, line) = match cause {
        None => (0, None),
        Some(h) if memo.alerted.as_deref() == Some(h.name()) => (0, Some(format!("embed: health {} again (already reported)", h.name()))),
        Some(Health::Stalled) => (Health::Stalled.code(), Some(format!("embed: health stalled: {} runs in a row left windows and embedded none", memo.stalled))),
        Some(h) => (h.code(), None),
    };
    memo.alerted = cause.map(|h| h.name().to_string());
    if let Err(e) = crate::vault::replace_file(&file, &serde_json::to_vec(&memo).unwrap_or_default()) {
        return (2, Some(format!("embed: cannot write {}: {e}", file.display())));
    }
    (code, line)
}
