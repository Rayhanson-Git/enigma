//! The passage lane of search (22 §2): notes ranked by their best EmbeddingGemma 2 passage.
use crate::helper;
use crate::store;
use crate::switches::Switches;
use rusqlite::{Connection, OpenFlags};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const DEPTH: usize = 50;
pub const ANCHORS: usize = 3;
/// A first query slower than this answers without the lane (22 §3).
pub const BUDGET: Duration = Duration::from_secs(4);
pub const LOG: &str = "search_lane.jsonl";
const MEDIA: [&str; 3] = ["image", "audio", "video"];
/// The kind of a search-key row in a snapshot (27 §5).
pub const KEY: &str = "key";
/// Why the lane is not used when rows of the query's model exist and none may score (22 §2 step 2).
const NONE_MAY: &str = "no row of the passage store may score in this search (its date window, scope or archived exchanges)";
/// The name in an embed, dropped from a media hit's excerpt as a link's target is (22 §5 step 3).
static EMBED: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"!\[\[[^\]\n]*").expect("valid pattern"));

/// One row of the store with its vector.
pub struct Vec32 {
    pub path: String,
    pub anchor: String,
    pub kind: String,
    pub date: Option<String>,
    pub note_hash: String,
    pub model: String,
    pub vector: Vec<f32>,
}

struct Cached {
    file: PathBuf,
    id: (u64, u64),
    db: Connection,
    version: i64,
    rows: Arc<Vec<Vec32>>,
}

// one held connection: PRAGMA data_version tells it when another connection (the night) committed
static SNAPSHOT: LazyLock<Mutex<Option<Cached>>> = LazyLock::new(Default::default);

fn version(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("PRAGMA data_version", [], |r| r.get(0))
}

fn read_rows(db: &Connection) -> rusqlite::Result<Vec<Vec32>> {
    let mut st = db.prepare(
        "SELECT p.path, p.anchor, p.kind, p.date, p.note_hash, v.model, v.vector FROM passages p JOIN vectors v ON v.hash = p.hash ORDER BY p.path, p.seq",
    )?;
    let rows = st.query_map([], |r| {
        let blob: Vec<u8> = r.get(6)?;
        let vector = blob.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        Ok(Vec32 { path: r.get(0)?, anchor: r.get(1)?, kind: r.get(2)?, date: r.get(3)?, note_hash: r.get(4)?, model: r.get(5)?, vector })
    })?;
    let mut out: Vec<Vec32> = rows.collect::<rusqlite::Result<_>>()?;
    // 27 §5: key rows score for their passage; a store older than the keys table has none
    if let Ok(mut st) = db.prepare("SELECT k.path, k.anchor, p.note_hash, v.model, v.vector FROM keys k JOIN vectors v ON v.hash = k.hash JOIN passages p ON p.path = k.path AND p.anchor = k.anchor WHERE k.field NOT IN ('value', 'value2', 'passage')") {
        let keys = st.query_map([], |r| {
            let blob: Vec<u8> = r.get(4)?;
            let vector = blob.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
            Ok(Vec32 { path: r.get(0)?, anchor: r.get(1)?, kind: KEY.into(), date: None, note_hash: r.get(2)?, model: r.get(3)?, vector })
        })?;
        out.extend(keys.collect::<rusqlite::Result<Vec<_>>>()?);
    }
    Ok(out)
}

/// Every row of the store with its vector, read again only when the store changed.
pub fn snapshot(state: &Path) -> Result<Arc<Vec<Vec32>>, String> {
    let file = state.join(store::FILE);
    crate::config::refuse_live(&file).map_err(|e| e.msg)?;
    if !file.is_file() {
        return Err("there is no passage store yet".into());
    }
    let id = identity(&file);
    let mut cache = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    // a store deleted and rebuilt at the same path is another file: its device and inode differ
    if let Some(c) = cache.as_ref().filter(|c| c.file == file && c.id == id)
        && version(&c.db).ok() == Some(c.version)
    {
        return Ok(c.rows.clone());
    }
    let bad = |e: rusqlite::Error| format!("the passage store cannot be read: {e}");
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(&file, flags).map_err(bad)?;
    db.busy_timeout(Duration::from_secs(2)).map_err(bad)?;
    let v = version(&db).map_err(bad)?;
    let rows = Arc::new(read_rows(&db).map_err(bad)?);
    *cache = Some(Cached { file, id, db, version: v, rows: rows.clone() });
    Ok(rows)
}

/// The device and inode of a file, where the system has them.
fn identity(file: &Path) -> (u64, u64) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(file).map(|m| (m.dev(), m.ino())).unwrap_or_default()
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        (0, 0)
    }
}

pub fn is_media(kind: &str) -> bool {
    MEDIA.contains(&kind)
}

/// A note of the lane: its best score and its anchors, best first.
#[derive(Debug, Clone)]
pub struct NoteHit {
    pub path: String,
    pub score: f32,
    pub anchors: Vec<String>,
    pub note_hash: String,
}

fn unit(v: &[f32]) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n == 0.0 { v.to_vec() } else { v.iter().map(|x| x / n).collect() }
}

/// Per note: its rows' (score, anchor) pairs and its note hash.
type Scored<'a> = HashMap<&'a str, (Vec<(f32, &'a str)>, &'a str)>;
/// A picture whose text counts in a search (33 §5): how many candidate notes score above it, its path, its score.
#[derive(Debug, Clone, PartialEq)]
pub struct PictureHit {
    pub before: usize,
    pub path: String,
    pub score: f32,
}

/// The lane's notes, the anchors of its fresh ones, which of them are documents, the candidate notes in the order
/// of the passage ranking, the pictures whose text counts, and the keys lane.
type Ranked = (Vec<String>, HashMap<String, Vec<String>>, HashSet<String>, Vec<String>, Vec<PictureHit>, Vec<String>);

/// rank(rows, model, query, keep) (22 §2 steps 2-3); `keep` picks the rows that may score.
pub fn rank(rows: &[Vec32], model: &str, q: &[f32], keep: impl Fn(&Vec32) -> bool) -> Result<Vec<NoteHit>, String> {
    Ok(notes(scored(rows, model, q, keep)?.into_iter()))
}

/// The rows that may score, each with its score (22 §2 steps 2-3), or why none does.
fn scored<'r>(rows: &'r [Vec32], model: &str, q: &[f32], keep: impl Fn(&Vec32) -> bool) -> Result<Vec<(f32, &'r Vec32)>, String> {
    let q = unit(q);
    let mut out = Vec::new();
    let mut usable = false;
    for r in rows {
        if r.model != model || r.vector.len() != q.len() {
            continue; // refused: another model or another length never scores
        }
        usable = true;
        if keep(r) {
            out.push((r.vector.iter().zip(&q).map(|(a, b)| a * b).sum(), r));
        }
    }
    if out.is_empty() && usable {
        return Err(NONE_MAY.into());
    }
    if out.is_empty() {
        return Err(format!("the passage store holds no vectors of model {model} with {} values", q.len()));
    }
    Ok(out)
}

/// Scored rows as notes (22 §2 step 3): a note scores its best row; best first, then by path.
fn notes<'r>(scored: impl Iterator<Item = (f32, &'r Vec32)>) -> Vec<NoteHit> {
    let mut by_note: Scored = HashMap::new();
    for (score, r) in scored {
        by_note.entry(&r.path).or_insert_with(|| (Vec::new(), &r.note_hash)).0.push((score, &r.anchor));
    }
    let mut out: Vec<NoteHit> = by_note
        .into_iter()
        .map(|(path, (mut scored, note_hash))| {
            scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
            // a passage, its other windows and its key rows name one unit: a note's anchors are its best distinct units (22 §2 step 3, §4)
            let mut anchors: Vec<String> = Vec::with_capacity(ANCHORS);
            for (_, a) in &scored {
                if anchors.len() < ANCHORS && !anchors.iter().any(|x| x.split('.').next() == a.split('.').next()) {
                    anchors.push(a.to_string());
                }
            }
            NoteHit { path: path.into(), score: scored[0].0, anchors, note_hash: note_hash.into() }
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    out
}

/// merge(passage, small, fresh) (22 §2 step 4): fresh notes by their passage place, the others by their small-model place.
pub fn merge(passage: &[String], small: &[String], fresh: impl Fn(&str) -> bool) -> Vec<String> {
    merge_with(passage, small, fresh, &[])
}

/// merge with the live documents put in (32 §6 step 3): (the candidate notes that score above it, its path) each,
/// best first. A document stands before the note of its place and takes none of the 50; the lane ends with its 50th note.
pub fn merge_with(passage: &[String], small: &[String], fresh: impl Fn(&str) -> bool, documents: &[(usize, String)]) -> Vec<String> {
    let mut placed: Vec<(usize, u8, &String)> = documents.iter().map(|(i, p)| (*i, 0, p)).collect();
    placed.extend(passage.iter().enumerate().filter(|(_, p)| fresh(p)).map(|(i, p)| (i, 1, p)));
    placed.extend(small.iter().enumerate().filter(|(_, p)| !fresh(p)).map(|(i, p)| (i, 2, p)));
    placed.sort_by_key(|(i, tie, _)| (*i, *tie));
    let (mut seen, mut out, mut notes) = (HashSet::new(), Vec::new(), 0);
    for (_, tie, p) in placed {
        if notes < DEPTH && seen.insert(p.as_str()) {
            out.push(p.clone());
            notes += usize::from(tie > 0);
        }
    }
    out
}

/// How a note's stored passage vectors give its score in the note lane (35 §1): search uses the mean; the toolshed
/// check also measures the best and the first passage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// the best of its passages
    Best,
    /// its first passage
    First,
    /// the mean of its passages
    Mean,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Best, Shape::First, Shape::Mean];

    pub fn words(self) -> &'static str {
        match self {
            Shape::Best => "best passage",
            Shape::First => "first passage",
            Shape::Mean => "mean of passages",
        }
    }
}

/// May a plain search score this row by the query's vector (35 §1, 39 §3): the query's model and length, a passage of a
/// candidate note (no key, media, document or picture-text row), not of an archived exchange?
fn usable(r: &Vec32, model: &str, length: usize, archived: &HashSet<(String, String)>, corpus: &HashSet<&str>) -> bool {
    let passage = r.kind != KEY && !is_media(&r.kind) && r.kind != crate::documents::KIND && r.kind != crate::picture_text::KIND;
    let exchange = r.anchor.split('.').next().unwrap_or(&r.anchor);
    r.model == model && r.vector.len() == length && passage && corpus.contains(r.path.as_str()) && (archived.is_empty() || !archived.contains(&(r.path.clone(), exchange.to_string())))
}

/// time_lane(rows, window) (39 §3): what is dated in the window, by meaning, spread over it; each note with the
/// anchor of the exchange that placed it.
pub fn time_lane(root: &Path, rows: &[Vec32], archived: &HashSet<(String, String)>, model: &str, q: &[f32], corpus: &HashSet<&str>, window: &crate::time_phrase::Window) -> Vec<(String, String)> {
    let q = unit(q);
    let mut hashes: HashMap<&str, &str> = HashMap::new();
    // spread asks for the window again; here it spares the notes outside it their hash
    let dated = |r: &Vec32| {
        // a chat's title has the note's date and is no exchange
        if matches!(r.kind.as_str(), "chat" | "transcript") && r.anchor.split('.').next() == Some("head") {
            return None;
        }
        let days = crate::time_search::days(r.date.as_deref()?).filter(|(first, last)| window.first <= *first && *last <= window.last)?;
        // 36 §2.2: a transcript's row is its conversation's
        let path = crate::transcripts::chat_of(&r.path).unwrap_or_else(|| r.path.clone());
        corpus.contains(path.as_str()).then_some((path, days))
    };
    let mut found = vec![];
    for r in rows.iter().filter(|r| usable(r, model, q.len(), archived, corpus)) {
        let Some((path, days)) = dated(r) else { continue };
        let score = r.vector.iter().zip(&q).map(|(a, b)| a * b).sum();
        hashes.insert(&r.path, &r.note_hash);
        // 36 §2.3: a transcript's windows are not its chat's: only the exchange is named
        let anchor = if path == r.path { r.anchor.as_str() } else { r.anchor.split('.').next().unwrap_or(&r.anchor) };
        found.push((r.path.as_str(), crate::time_search::Row { path, anchor: anchor.to_string(), days, score }));
    }
    // only notes as the night read them
    let fresh: HashSet<&str> = hashes.into_iter().filter(|(path, hash)| file_hash(&root.join(path)).as_deref() == Some(*hash)).map(|(path, _)| path).collect();
    let rows = found.into_iter().filter(|(path, _)| fresh.contains(path)).map(|(_, row)| row).collect();
    let mut lane = crate::time_search::spread(rows, window);
    lane.truncate(crate::time_search::DEPTH);
    lane
}

/// note_lane(...) (35 §1): the candidate notes ranked by the night's stored vectors against the query vector, at most
/// the lane's 50, scores above zero only. A usable row is one the passage lane may score in a plain search: the query's model and length, a passage of a note (no key,
/// media, document or picture-text row), not of an archived exchange, its note as the night read it.
pub fn note_lane(
    root: &Path,
    rows: &[Vec32],
    archived: &HashSet<(String, String)>,
    model: &str,
    q: &[f32],
    corpus: &HashSet<&str>,
    shape: Shape,
) -> Vec<String> {
    let q = unit(q);
    // per note its rows' scores in the store's order (path, then place in the note), and its note hash
    let mut by_note: std::collections::BTreeMap<&str, (Vec<f32>, &str)> = Default::default();
    for r in rows.iter().filter(|r| usable(r, model, q.len(), archived, corpus)) {
        let score: f32 = r.vector.iter().zip(&q).map(|(a, b)| a * b).sum();
        by_note.entry(&r.path).or_insert_with(|| (vec![], &r.note_hash)).0.push(score);
    }
    let mut scored: Vec<(f32, &str, &str)> = by_note
        .into_iter()
        .map(|(path, (scores, hash))| {
            let score = match shape {
                Shape::Best => scores.iter().copied().fold(f32::MIN, f32::max),
                Shape::First => scores[0],
                Shape::Mean => scores.iter().sum::<f32>() / scores.len() as f32,
            };
            (score, path, hash)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    // ranked first: a note is read only when it can take a place
    let fresh = |path: &str, hash: &str| file_hash(&root.join(path)).as_deref() == Some(hash);
    scored.into_iter().filter(|(s, path, hash)| *s > 0.0 && fresh(path, hash)).take(DEPTH).map(|(_, p, _)| p.to_string()).collect()
}

/// The candidate notes with no usable row, which note_lane gives no place: counted by the bars of 30 §1 only.
pub fn without_row(root: &Path, rows: &[Vec32], archived: &HashSet<(String, String)>, model: &str, dims: usize, corpus: &HashSet<&str>) -> Vec<String> {
    let kept: HashMap<&str, &str> = rows.iter().filter(|r| usable(r, model, dims, archived, corpus)).map(|r| (r.path.as_str(), r.note_hash.as_str())).collect();
    let mut without: Vec<String> = corpus.iter().filter(|p| kept.get(**p).is_none_or(|h| file_hash(&root.join(p)).as_deref() != Some(*h))).map(|p| p.to_string()).collect();
    without.sort();
    without
}

type Stamp = (u128, u64);
static HASHES: LazyLock<Mutex<HashMap<PathBuf, (Stamp, String)>>> = LazyLock::new(Default::default);

/// The SHA-256 of a file's bytes, remembered while its time and size stay the same.
pub fn file_hash(abs: &Path) -> Option<String> {
    hashed(abs, |file| Some(store::sha256_hex(&std::fs::read(file).ok()?)))
}

/// Is a document as the night read it (32 §6 step 2)? Still a document by its path, in the vault, downloaded,
/// its bytes those of its rows.
pub fn document_live(root: &Path, path: &str, note_hash: &str) -> bool {
    crate::documents::doc_type(path).is_some() && live(root, path, note_hash)
}

/// Is a picture as the night read it (33 §5 step 2)? Still a picture by its path, and its file as below.
pub fn picture_live(root: &Path, path: &str, note_hash: &str) -> bool {
    crate::media::media_type(path) == Some(crate::media::Type::Image) && live(root, path, note_hash)
}

/// In the vault, downloaded, its bytes those of its rows.
fn live(root: &Path, path: &str, note_hash: &str) -> bool {
    let abs = crate::vault::resolve_path(&root.join(path));
    // such a file may be large and is never held whole; hashing one that is not downloaded would fetch it
    crate::vault::within(&abs, root) && abs.is_file() && !crate::guards::dataless(&abs) && hashed(&abs, |file| store::file_sha256(file).ok()).as_deref() == Some(note_hash)
}

/// A document unit's stored text and the hash its file had that night (32 §4). Nothing when there is no store,
/// no such unit, or no table for it (a store written before documents). Never makes or changes the store.
pub fn document_unit(state: &Path, path: &str, anchor: &str) -> Option<(String, String)> {
    let file = state.join(store::FILE);
    if crate::config::refuse_live(&file).is_err() || !file.is_file() {
        return None;
    }
    let read = |db: &Connection| {
        let sql = "SELECT t.text, p.note_hash FROM document_text t JOIN passages p ON p.path = t.path AND p.anchor = t.anchor WHERE t.path = ?1 AND t.anchor = ?2";
        db.query_row(sql, [path, anchor], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    };
    let cache = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(held) = cache.as_ref().filter(|c| c.file == file && c.id == identity(&file)) {
        return read(&held.db);
    }
    drop(cache);
    let db = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    db.busy_timeout(Duration::from_secs(2)).ok()?;
    read(&db)
}

/// read_note of a document's unit (32 §7): its stored text while the switch is on and the file is as the night read it.
pub fn document_read(root: &Path, state: &Path, path: &str, anchor: &str) -> Option<String> {
    crate::documents::doc_type(path)?;
    if !Switches::load(state).on("documents") {
        return None;
    }
    let (text, note_hash) = document_unit(state, path, anchor)?;
    document_live(root, path, &note_hash).then_some(text)
}

fn hashed(abs: &Path, hash: impl Fn(&Path) -> Option<String>) -> Option<String> {
    let m = std::fs::metadata(abs).ok()?;
    let stamp = (m.modified().ok()?.duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0), m.len());
    let mut memo = HASHES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, h)) = memo.get(abs)
        && *s == stamp
    {
        return Some(h.clone());
    }
    let h = hash(abs)?;
    memo.insert(abs.to_path_buf(), (stamp, h.clone()));
    Some(h)
}

/// What the lane did for one search.
pub struct Outcome {
    pub mode: String,
    pub lane: Option<Vec<String>>,
    pub anchors: HashMap<String, Vec<String>>,
    /// the lane's hits that are documents (32 §6)
    pub documents: HashSet<String>,
    /// the candidate notes in the order of the passage ranking, at most 50 (33 §5 step 3)
    pub passage: Vec<String>,
    /// the pictures whose text counts in this search, best first (33 §5)
    pub pictures: Vec<PictureHit>,
    /// the keys lane (27 §5): the fresh notes of `passage` by their best key row
    pub keys: Vec<String>,
    pub reason: Option<String>,
    /// the query's model and vector from the model server, when it gave them (the note lane of 35 and the toolshed check)
    pub query: Option<(String, Vec<f32>)>,
}

impl Outcome {
    /// The lane's notes, and each document with how many of those notes stand before it (32 §6 step 3).
    pub fn split(&self) -> (Vec<String>, Vec<(usize, String)>) {
        let (mut notes, mut placed) = (Vec::new(), Vec::new());
        for path in self.lane.iter().flatten() {
            if self.documents.contains(path) {
                placed.push((notes.len(), path.clone()));
            } else {
                notes.push(path.clone());
            }
        }
        (notes, placed)
    }
}

fn log(state: &Path, mode: &str, used: bool, reason: Option<&str>, ms: u128, hits: usize) {
    use std::io::Write;
    let file = state.join(LOG);
    let fresh = !file.exists();
    let at = crate::text::now().strftime("%Y-%m-%d %H:%M:%S").to_string();
    let line = json!({"at": at, "mode": mode, "used": used, "reason": reason, "ms": ms as u64, "hits": hits});
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        if fresh {
            let _ = crate::config::owner_only(&file, 0o600);
        }
        let _ = writeln!(f, "{line}");
    }
}

/// The model server the day path and the night start (22 §3, 20 §4): the switches, else the variables of 19 §3.1.
pub fn day_settings(sw: &Switches) -> helper::Res<helper::Settings> {
    let from_switches = |name: &str| {
        sw.path(&helper::switch_of(name)).map(|p| p.to_string_lossy().into_owned()).or_else(|| crate::config::var(name))
    };
    helper::Settings::from(from_switches)
}

/// run(...) (22 §2): None when the lane is off; otherwise the lane, or the reason it was not used.
/// `small` gives the small-model lane and is asked only when a candidate takes a place of it (30 §2); it is handed
/// the query's model and vector, which search itself ignores.
/// `documents` is given when this search may return documents (32 §6); it says whether a path passes the folder filter.
/// `pictures` is given when it may use picture text (33 §5): the lowest score that counts, and the model it was measured on.
#[allow(clippy::too_many_arguments)]
pub fn run<'s>(
    root: &Path,
    state: &Path,
    sw: &Switches,
    query: &str,
    corpus: &HashSet<&str>,
    small: &dyn Fn(&str, &[f32]) -> &'s [String],
    window: Option<(&str, &str)>,
    archived: &HashSet<(String, String)>,
    documents: Option<&dyn Fn(&str) -> bool>,
    pictures: Option<&(f32, String)>,
) -> Option<Outcome> {
    let mode = sw.mode("search_lane").to_string();
    if mode == "off" {
        return None;
    }
    let documents = documents.filter(|_| mode == "on" && window.is_none());
    let pictures = pictures.filter(|_| mode == "on" && window.is_none());
    let settings = if sw.on("query_server") { day_settings(sw).ok() } else { None };
    let clock = Instant::now();
    let waited = std::cell::Cell::new(Duration::ZERO); // the small model's time is not the lane's own (22 §2 step 8)
    let asked: std::cell::RefCell<Option<(String, Vec<f32>)>> = Default::default();
    let result = (|| -> Result<Ranked, String> {
        let (model, q) = helper::query_or_start(state, settings.as_ref(), query, BUDGET)?;
        *asked.borrow_mut() = Some((model.clone(), q.clone()));
        let rows = snapshot(state)?;
        let keys = sw.on("search_keys") && window.is_none();
        // 33 §6: a threshold holds for the model it was measured on, and for no other
        let min = pictures.filter(|(_, measured)| *measured == model).map(|(min, _)| *min);
        let scored = scored(&rows, &model, &q, |r| {
            if r.kind == crate::documents::KIND {
                return documents.is_some(); // 32 §6: a document row scores only where a document may be returned
            }
            if r.kind == crate::picture_text::KIND {
                return min.is_some(); // 33 §5: a picture's text scores only where its threshold is in effect
            }
            // 29 §1: an archived exchange never scores, its passage rows and keys alike (no key is built when nothing is archived)
            if !archived.is_empty() && archived.contains(&(r.path.clone(), r.anchor.split('.').next().unwrap_or(&r.anchor).to_string())) {
                return false;
            }
            if r.kind == KEY {
                return keys;
            }
            !is_media(&r.kind) && crate::search::in_window(r.date.as_deref(), window)
        })?;
        // 27 §5: the key rows are a lane of their own, so this lane is that of a search without them
        let hits = notes(scored.iter().copied().filter(|(_, r)| r.kind != KEY));
        // 27 §5 step 3: with keys on, a note's anchors are those of its passage rows and key rows together
        let pointed: HashMap<String, Vec<String>> = if keys { notes(scored.iter().copied()).into_iter().map(|h| (h.path, h.anchors)).collect() } else { HashMap::new() };
        let stored: HashSet<&str> = if documents.is_some() { rows.iter().filter(|r| r.kind == crate::documents::KIND).map(|r| r.path.as_str()).collect() } else { HashSet::new() };
        let pictured: HashSet<&str> = if min.is_some() { rows.iter().filter(|r| r.kind == crate::picture_text::KIND).map(|r| r.path.as_str()).collect() } else { HashSet::new() };
        // 32 §6 step 3, 33 §5 step 1: the notes' rows alone decide whether the lane is used, as in a search without documents or pictures
        if hits.iter().all(|h| stored.contains(h.path.as_str()) || pictured.contains(h.path.as_str())) {
            return Err(NONE_MAY.into());
        }
        let mut fresh: HashSet<String> = HashSet::new();
        let mut anchors = HashMap::new();
        let mut passage = Vec::new();
        let mut found: Vec<(usize, String)> = Vec::new();
        let mut seen: Vec<PictureHit> = Vec::new();
        for h in hits {
            if passage.len() >= DEPTH {
                break;
            }
            if pictured.contains(h.path.as_str()) {
                // 33 §5 steps 1 and 2: it counts at its threshold and as the night read it; like a document it is no
                // candidate, is never fresh and takes no place
                if seen.len() < DEPTH && min.is_some_and(|min| h.score >= min) && picture_live(root, &h.path, &h.note_hash) {
                    seen.push(PictureHit { before: passage.len(), path: h.path, score: h.score });
                }
                continue;
            }
            if stored.contains(h.path.as_str()) {
                // 32 §6 steps 2 and 3: kept only as the night read it, beside the notes: it is no candidate, is never
                // fresh and takes no place, so the notes of this lane are those of a search without documents
                if found.len() < DEPTH && documents.is_some_and(|below| below(&h.path)) && document_live(root, &h.path, &h.note_hash) {
                    anchors.insert(h.path.clone(), h.anchors);
                    found.push((passage.len(), h.path));
                }
                continue;
            }
            if !corpus.contains(h.path.as_str()) {
                continue;
            }
            let own_fresh = file_hash(&root.join(&h.path)).as_deref() == Some(h.note_hash.as_str());
            // 36 §2.3: a transcript's hit is its conversation's; one changed since the night takes no place
            let path = match crate::transcripts::chat_of(&h.path) {
                Some(chat) if own_fresh && corpus.contains(chat.as_str()) => chat,
                Some(_) => continue,
                None => h.path.clone(),
            };
            let chat = path.clone();
            let mut own = pointed.get(&h.path).cloned().unwrap_or(h.anchors);
            if path != h.path {
                // its windows are not the chat's: only the exchange is named
                own = own.iter().map(|anchor| anchor.split('.').next().unwrap_or(anchor).to_string()).collect();
            }
            if !passage.contains(&path) {
                if own_fresh {
                    fresh.insert(path.clone());
                    anchors.insert(path.clone(), own);
                }
                passage.push(path);
            } else if let Some(held) = anchors.get_mut(&path).filter(|_| own_fresh) {
                // the second note of a conversation adds its anchors that are new, up to the lane's three
                for anchor in own {
                    if held.len() < ANCHORS && !held.iter().any(|x| x.split('.').next() == anchor.split('.').next()) {
                        held.push(anchor);
                    }
                }
            }
            // a transcript whose chat holds a fresh place takes none of the small lane's; one whose chat changed since does
            if own_fresh && fresh.contains(&chat) {
                fresh.insert(h.path);
            }
        }
        // 27 §5 step 2: the fresh notes of the passage ranking by their best key row; a key brings no note in
        let key_lane: Vec<String> = notes(scored.iter().copied().filter(|(_, r)| r.kind == KEY)).into_iter().map(|h| h.path).filter(|path| fresh.contains(path)).collect();
        // 30 §2: with every candidate fresh no place of the small-model lane is taken, so it is not asked for
        let small = if corpus.iter().all(|c| fresh.contains(*c)) {
            &[][..]
        } else {
            let asked = Instant::now();
            let lane = small(&model, &q);
            waited.set(asked.elapsed());
            lane
        };
        Ok((merge_with(&passage, small, |p| fresh.contains(p), &found), anchors, found.into_iter().map(|(_, path)| path).collect(), passage, seen, key_lane))
    })();
    let ms = clock.elapsed().saturating_sub(waited.get()).as_millis();
    Some(match result {
        Ok((lane, anchors, documents, passage, pictures, keys)) => {
            log(state, &mode, true, None, ms, lane.iter().filter(|p| !documents.contains(*p)).count()); // 22 §2 step 8: the notes
            Outcome { mode, lane: Some(lane), anchors, documents, passage, pictures, keys, reason: None, query: asked.into_inner() }
        }
        Err(reason) => {
            log(state, &mode, false, Some(&reason), ms, 0);
            Outcome { mode, lane: None, anchors: HashMap::new(), documents: HashSet::new(), passage: vec![], pictures: vec![], keys: vec![], reason: Some(reason), query: asked.into_inner() }
        }
    })
}

/// An excerpt with every link target left out (22 §5 step 3): a media file's path is never returned.
pub fn without_targets(excerpt: &str) -> String {
    let (mut out, mut at) = (String::with_capacity(excerpt.len()), 0);
    while let Some(found) = excerpt[at..].find("](") {
        let start = at + found + 2;
        out.push_str(&excerpt[at..start - 1]);
        // a target the excerpt's length cut off has no end: the rest of its line is the target
        at = crate::attachments::target_end(excerpt, start).map_or_else(|| excerpt[start..].find('\n').map_or(excerpt.len(), |n| start + n), |end| end + 1);
    }
    out.push_str(&excerpt[at..]);
    EMBED.replace_all(&out, "![[").into_owned()
}

/// Does a chat's unit lie in the window (22 §5 step 2)? Its date is that of its first turn heading; the head has none.
fn unit_in_window(text: &str, unit: &(String, usize, usize), window: Option<(&str, &str)>) -> bool {
    crate::search::in_window(crate::passages::turn_dates(&text[unit.1..unit.2]).first().copied(), window)
}

/// media(...) (22 §5 step 3): the chats that link the media files nearest the query, never a file itself.
/// `chats` are read without their archived exchanges; `raw` are the same chats whole (29 §1). Only files of `kinds` are candidates (22 §5 step 8).
/// `limit` is the cut this search is given (22 §5): only a hit it keeps has its picture asked of the upload gate (27 §7.3).
#[allow(clippy::too_many_arguments)]
pub fn media(
    v: &crate::vault::Vault,
    state: &Path,
    sw: &Switches,
    query: &str,
    chats: &[(String, String)],
    raw: &[(String, String)],
    window: Option<(&str, &str)>,
    archived: &HashSet<(String, String)>,
    kinds: &[&str],
    limit: i64,
) -> Result<Vec<serde_json::Value>, String> {
    let wanted_kind = |kind: &str| is_media(kind) && kinds.contains(&kind);
    if sw.mode("search_lane") != "on" {
        return Err(format!("the passage lane is {}", sw.mode("search_lane")));
    }
    let settings = if sw.on("query_server") { day_settings(sw).ok() } else { None };
    let clock = Instant::now();
    let result = (|| -> Result<Vec<serde_json::Value>, String> {
        let (model, q) = helper::query_or_start(state, settings.as_ref(), query, BUDGET)?;
        let rows = snapshot(state)?;
        if sw.on("media_files") {
            // 27 §4: each file by its own vector or its exchange; the file itself unless it is flagged
            let files: HashSet<String> = rows.iter().filter(|r| wanted_kind(&r.kind)).map(|r| r.path.clone()).collect();
            let texts: HashMap<&str, &str> = chats.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
            // 22 §5 step 2: with a window, the units inside it
            let inside: Option<HashSet<(String, String)>> = window.map(|_| {
                raw.iter()
                    .flat_map(|(r, t)| {
                        let units = crate::passages::raw_units(r, t, crate::night_embed::MAX_CHARS);
                        units.into_iter().filter(move |u| unit_in_window(t, u, window)).map(move |u| (r.clone(), u.0))
                    })
                    .collect()
            });
            // 29 §1: parents from the whole chat; a file whose parent is archived, outside the window, or whose chat search left out, never scores
            let parents: HashMap<String, crate::media_map::Parent> = crate::media_map::parents(raw, &files)
                .into_iter()
                .filter(|(_, p)| texts.contains_key(p.0.as_str()) && !archived.contains(p) && inside.as_ref().is_none_or(|i| i.contains(p)))
                .collect();
            let keys = sw.on("search_keys");
            // 22 §5 step 8: a file of two kinds scores only by its rows of the kinds named
            let mut ranked = crate::media_map::rank(&rows, &model, &q, &parents, |r| (r.kind != KEY || keys) && (!is_media(&r.kind) || wanted_kind(&r.kind)));
            ranked.truncate(DEPTH);
            let released = crate::gate::released(state, sw);
            // 27 §7.3: a picture's bytes are hashed only for a hit the caller's cut keeps
            let returned = crate::search::kept(ranked.len(), limit);
            return Ok(ranked
                .iter()
                .enumerate()
                .map(|(place, h)| {
                    // the parent was numbered on the chat whole (29 §1)
                    let seen = texts.get(h.parent.0.as_str()).copied().unwrap_or("");
                    let whole = raw.iter().find(|(r, _)| *r == h.parent.0).map_or(seen, |(_, t)| t.as_str());
                    let ex = crate::search::anchored_excerpt(whole, seen, &h.parent.0, &h.parent.1, query);
                    crate::media_map::render(v, (place < returned).then_some(&released), h, without_targets(&ex))
                })
                .collect());
        }
        let kinds: HashMap<&str, &str> = rows.iter().filter(|r| wanted_kind(&r.kind)).map(|r| (r.path.as_str(), r.kind.as_str())).collect();
        let files: Vec<NoteHit> = rank(&rows, &model, &q, |r| wanted_kind(&r.kind))?.into_iter().take(DEPTH).collect();
        let score: HashMap<&str, f32> = files.iter().map(|f| (f.path.as_str(), f.score)).collect();
        let wanted: HashSet<String> = files.iter().map(|f| f.path.clone()).collect();
        let mut found: Vec<(f32, String, String, &str)> = vec![]; // (score, chat, anchor, kind)
        // 29 §1: units are numbered on the chat whole; a link in an archived exchange gives no anchor
        let whole: HashMap<&str, &str> = raw.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
        // 36 §2.5: a transcript links its clips and is no hit; the file is found through its chat
        for (rel, seen_text) in chats.iter().filter(|(rel, _)| crate::transcripts::chat_of(rel).is_none()) {
            let text = whole.get(rel.as_str()).copied().unwrap_or(seen_text);
            let links = crate::attachments::links_in(rel, text, &wanted);
            if links.is_empty() {
                continue;
            }
            let units = crate::passages::raw_units(rel, text, crate::night_embed::MAX_CHARS);
            let mut seen = HashSet::new();
            for (at, file) in links {
                // a link outside the window never gives an anchor; a later one inside it may (22 §5 step 3)
                let Some(unit) = units.iter().rev().find(|u| u.1 <= at).filter(|u| unit_in_window(text, u, window) && !archived.contains(&(rel.clone(), u.0.clone()))) else { continue };
                if seen.insert(file.clone()) {
                    let kind = kinds.get(file.as_str()).copied().unwrap_or("image");
                    found.push((score.get(file.as_str()).copied().unwrap_or(0.0), rel.clone(), unit.0.clone(), kind));
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
        let mut order: Vec<String> = vec![];
        let mut per: HashMap<String, (Vec<String>, &str)> = HashMap::new();
        for (_, chat, anchor, kind) in found {
            let entry = per.entry(chat.clone()).or_insert_with(|| {
                order.push(chat.clone());
                (vec![], kind)
            });
            if entry.0.len() < ANCHORS && !entry.0.contains(&anchor) {
                entry.0.push(anchor);
            }
        }
        let texts: HashMap<&str, &str> = chats.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
        Ok(order
            .into_iter()
            .map(|chat| {
                let (anchors, kind) = &per[&chat];
                let seen = texts[chat.as_str()];
                let excerpt = without_targets(&crate::search::anchored_excerpt(whole.get(chat.as_str()).copied().unwrap_or(seen), seen, &chat, &anchors[0], query));
                json!({"path": chat, "excerpt": excerpt, "anchors": anchors, "media": kind})
            })
            .collect())
    })();
    let ms = clock.elapsed().as_millis();
    match &result {
        Ok(hits) => log(state, "on", true, None, ms, hits.len()),
        Err(reason) => log(state, "on", false, Some(reason), ms, 0),
    }
    result
}
