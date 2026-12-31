//! Search (04): note walk, candidates, BM25L, vectors, Smart Connections,
//! hybrid fusion, plus the scan tools query_notes, get_backlinks, list_recent.
use crate::embed::Embedder;
use crate::error::{Error, Result};
use crate::text::{casefold, display, minute_stamp, split_lines, strip};
use crate::vault::{Vault, body, get, map_safe, parse, read_lenient, str_list};
use crate::yaml::Y;
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

const SKIPPED: [&str; 3] = [".obsidian", ".trash", ".git"];
const LANE_DEPTH: usize = 50;
const MODEL_KEY: &str = "TaylorAI/bge-micro-v2";

/// walk(folder) (04 §2): (absolute, rel) pairs in path order.
pub fn walk(v: &Vault, folder: Option<&str>) -> Result<Vec<(PathBuf, String)>> {
    walk_files(v, folder, true)
}

/// The same walk over the notes only, or over every file that is not a note (20 §2).
pub fn walk_files(v: &Vault, folder: Option<&str>, notes: bool) -> Result<Vec<(PathBuf, String)>> {
    walk_checked(v, folder, notes).map(|(out, _)| out)
}

/// The folder a tool's caller typed, in the letters it has on the disk: every list and rule knows a note by those (04 §2).
/// Not for the walks of a folder Enigma names itself: what they yield is written to, under the name Enigma gives it.
pub fn on_disk(v: &Vault, folder: &str) -> Result<String> {
    let real = v.resolve(folder)?.canonicalize().map(crate::config::plain).ok().filter(|p| p.starts_with(&v.root));
    Ok(real.map(|p| v.rel_of(&p)).filter(|rel| !rel.is_empty()).unwrap_or_else(|| folder.into()))
}

/// walk_files, and whether every entry of this same walk could be read (20 §2 step 7): a folder that could not be
/// listed would make its files look gone.
pub fn walk_checked(v: &Vault, folder: Option<&str>, notes: bool) -> Result<(Vec<(PathBuf, String)>, bool)> {
    let base = match folder {
        Some(f) if !f.is_empty() => v.resolve(f)?,
        _ => v.root.clone(),
    };
    if !base.is_dir() {
        return Ok((vec![], false)); // nothing could be listed: not a walk that read every folder
    }
    let (mut out, mut complete) = (Vec::new(), true);
    let walker = WalkDir::new(&base).min_depth(1);
    #[cfg(not(windows))]
    let walker = walker.sort_by_file_name();
    #[cfg(windows)] // path order lowercases each component first (00 §3.3)
    let walker = walker.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    let entries = walker
        .into_iter()
        .filter_entry(|e| !(e.file_type().is_dir() && e.file_name().to_str().is_some_and(|n| SKIPPED.contains(&n))));
    for e in entries {
        let Ok(e) = e else {
            complete = false;
            continue;
        };
        if crate::vault::is_md(&e.file_name().to_string_lossy()) != notes || (!notes && e.file_type().is_dir()) {
            continue;
        }
        let rel = v.rel_of(e.path());
        if rel.split('/').any(|c| SKIPPED.contains(&c)) {
            continue;
        }
        // 00 §7: a symlink whose real path leaves the vault is never walked
        if e.path_is_symlink() && !crate::vault::within(&crate::vault::resolve_path(e.path()), &v.root) {
            continue;
        }
        out.push((e.into_path(), rel));
    }
    Ok((out, complete))
}

/// The casefolded tag subset test of 04 §3.
fn tags_match(meta: &[(Y, Y)], tags: &[String]) -> bool {
    let have: HashSet<String> = str_list(get(meta, "tags")).iter().map(|t| casefold(t)).collect();
    tags.iter().all(|t| have.contains(&casefold(t)))
}

/// candidates(tags, folder) (04 §3): (rel, text) in walk order.
pub fn candidates(v: &Vault, tags: Option<&[String]>, folder: Option<&str>) -> Result<Vec<(String, String)>> {
    candidates_by(v, tags, folder, |abs, _| crate::guards::read(abs))
}

/// The same with each note read through the note cache (04 §9); a walk of the whole vault drops the notes that left it.
fn candidates_kept(v: &Vault, tags: Option<&[String]>, folder: Option<&str>) -> Result<Vec<(String, String)>> {
    let walked = std::cell::RefCell::new(Vec::new());
    let out = candidates_by(v, tags, folder, |abs, rel| {
        walked.borrow_mut().push(rel.to_string());
        crate::note_cache::read(&v.root, abs, rel, crate::guards::read)
    })?;
    if folder.is_none_or(|f| f.is_empty()) {
        crate::note_cache::keep(&v.root, &walked.into_inner());
    }
    Ok(out)
}

fn candidates_by(v: &Vault, tags: Option<&[String]>, folder: Option<&str>, read: impl Fn(&Path, &str) -> Result<Option<String>>) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for (abs, rel) in walk(v, folder)? {
        let Some(text) = read(&abs, &rel)? else { continue };
        if let Some(t) = tags.filter(|t| !t.is_empty())
            && !tags_match(&parse(&text)?, t)
        {
            continue;
        }
        out.push((rel, text));
    }
    Ok(out)
}

// ------------------------------------------------------------------ BM25L

pub fn tokenize(text: &str) -> Vec<String> {
    tokens(&text.to_lowercase()).map(String::from).collect()
}

/// The tokens of an already lowercased text.
pub(crate) fn tokens(lower: &str) -> impl Iterator<Item = &str> {
    lower.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit())).filter(|t| !t.is_empty())
}

const K1: f64 = 1.5;
const B: f64 = 0.75;
const DELTA: f64 = 0.5;
/// A note's title words count this many extra times: the title says what the note is about.
pub(crate) const TITLE_WEIGHT: usize = 3;

/// A query with more different tokens than this finds a document token among them by name, not one by one.
const LOOKED_THROUGH: usize = 16;

/// The query's different tokens in order, each query token's place among them, and a token's place by name.
struct Asked<'a> {
    distinct: Vec<&'a str>,
    slots: Vec<usize>,
    place: HashMap<&'a str, usize>,
}

impl<'a> Asked<'a> {
    fn of(q: &'a [String]) -> Self {
        let (mut distinct, mut place) = (Vec::new(), HashMap::new());
        let mut slot = |token: &'a str| {
            *place.entry(token).or_insert_with(|| {
                distinct.push(token);
                distinct.len() - 1
            })
        };
        let slots = q.iter().map(|token| slot(token)).collect();
        Asked { distinct, slots, place }
    }

    /// The place of a document's token among the query's different tokens: the work of rank must not grow with
    /// the corpus times the query, so only a few are looked through.
    fn slot(&self, token: &str) -> Option<usize> {
        if self.distinct.len() > LOOKED_THROUGH { self.place.get(token).copied() } else { self.distinct.iter().position(|d| *d == token) }
    }
}

/// Per document its token count and, of the query's different tokens, only those it has: (slot, count) runs laid
/// end to end, each closed in `ends`. So what rank holds never grows with the corpus times the query (04 §4).
#[derive(Default)]
struct Counts {
    lens: Vec<f64>,
    ends: Vec<usize>,
    held: Vec<(usize, usize)>,
}

impl Counts {
    fn push(&mut self, len: usize, row: impl Iterator<Item = (usize, usize)>) {
        self.lens.push(len as f64);
        self.held.extend(row.filter(|(_, tf)| *tf > 0));
        self.ends.push(self.held.len());
    }

    /// Each document's counts: from its kept note where `root` names a vault whose cache holds this very text
    /// (04 §9), else counted from the text.
    fn of(root: Option<&Path>, corpus: &[(String, String)], asked: &Asked) -> Self {
        let (held, ids) = match root {
            Some(root) => crate::note_cache::counted(root, corpus, &asked.distinct),
            None => (vec![], vec![]),
        };
        // the query's listed words as (word number, slot) by number, for the kept notes
        let mut listed: Vec<(u32, usize)> = ids.iter().enumerate().filter_map(|(slot, id)| Some(((*id)?, slot))).collect();
        listed.sort_unstable();
        let (mut out, mut row, mut set) = (Counts::default(), vec![0; asked.distinct.len()], Vec::new());
        for (i, (rel, text)) in corpus.iter().enumerate() {
            match held.get(i).and_then(Option::as_ref) {
                Some(note) => out.push(note.tokens(), note.counts_of(&listed).into_iter()),
                None => {
                    // only the slots this document set are read and cleared: never the whole row
                    let len = count_tokens(rel, text, asked, &mut row, &mut set);
                    out.push(len, set.iter().map(|slot| (*slot, std::mem::take(&mut row[*slot]))));
                }
            }
        }
        out
    }
}

/// rank(corpus, query, limit) (04 §4).
pub fn rank(corpus: &[(String, String)], query: &str, limit: usize) -> Vec<(String, f64)> {
    ranked(None, corpus, query, limit)
}

/// rank over a corpus of walked notes with the note cache (04 §9): the scores of rank, bit for bit.
pub fn rank_kept(root: &Path, corpus: &[(String, String)], query: &str, limit: usize) -> Vec<(String, f64)> {
    ranked(Some(root), corpus, query, limit)
}

fn ranked(root: Option<&Path>, corpus: &[(String, String)], query: &str, limit: usize) -> Vec<(String, f64)> {
    if corpus.is_empty() {
        return vec![];
    }
    let q = tokenize(query);
    let asked = Asked::of(&q);
    best(corpus, &Counts::of(root, corpus, &asked), &asked, limit)
}

/// The counts rank holds for a corpus and a query, as rank (no root) or rank_kept makes them: how many, and the
/// room taken for them.
pub fn rank_counts(root: Option<&Path>, corpus: &[(String, String)], query: &str) -> (usize, usize) {
    let q = tokenize(query);
    let held = Counts::of(root, corpus, &Asked::of(&q)).held;
    (held.len(), held.capacity())
}

/// One document's token count (04 §4 step 2: its text, and its title three more times) and, into `counts`, how
/// often each of the query's different tokens is among them. df is only asked for query tokens, so no other token is kept.
/// `counts` must be all zero; `set` gets the slots it sets.
fn count_tokens(rel: &str, text: &str, asked: &Asked, counts: &mut [usize], set: &mut Vec<usize>) -> usize {
    set.clear();
    let mut len = 0;
    for (part, weight) in [(text, 1), (stem_of(rel), TITLE_WEIGHT)] {
        for token in tokens(&part.to_lowercase()) {
            len += weight;
            if let Some(slot) = asked.slot(token) {
                if counts[slot] == 0 {
                    set.push(slot);
                }
                counts[slot] += weight;
            }
        }
    }
    len
}

/// Steps 3 to 7 of 04 §4 over each document's length and its counts of the query's different tokens; the sum
/// runs over the query tokens in order, each naming its count by its slot.
fn best(corpus: &[(String, String)], counts: &Counts, asked: &Asked, limit: usize) -> Vec<(String, f64)> {
    let n = corpus.len() as f64;
    let avgdl = counts.lens.iter().sum::<f64>() / n;
    let mut df = vec![0usize; asked.distinct.len()];
    counts.held.iter().for_each(|(slot, _)| df[*slot] += 1);
    let idf: Vec<f64> = df.iter().map(|d| (n + 1.0).ln() - (*d as f64 + 0.5).ln()).collect();
    // each slot's places in the query: a document sums only the places of the slots it has, in query order, so
    // its work grows with what it holds, not with the query, and the sum is the same bit for bit
    let mut places: Vec<Vec<usize>> = vec![vec![]; df.len()];
    asked.slots.iter().enumerate().for_each(|(at, slot)| places[*slot].push(at));
    let (mut start, mut order) = (0, Vec::new());
    let mut scored: Vec<(String, f64)> = Vec::with_capacity(corpus.len());
    for (((rel, _), dl), end) in corpus.iter().zip(&counts.lens).zip(&counts.ends) {
        let has = &counts.held[start..*end];
        start = *end;
        order.clear();
        has.iter().for_each(|(slot, tf)| order.extend(places[*slot].iter().map(|at| (*at, *slot, *tf))));
        order.sort_unstable();
        let mut score = 0.0;
        for (_, slot, tf) in &order {
            let c = *tf as f64 / (1.0 - B + B * dl / avgdl);
            score += idf[*slot] * (K1 + 1.0) * (c + DELTA) / (K1 + c + DELTA);
        }
        scored.push((rel.clone(), score));
    }
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().filter(|(_, s)| *s > 0.0).take(limit).collect()
}

// ---------------------------------------------------------------- vectors

pub fn cosine(a: &[f64], b: &[f64]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f64>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f64>().sqrt();
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na * nb) }
}

pub fn content_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub hash: String,
    pub vec: Vec<f64>,
}

pub type Cache = IndexMap<String, Entry>;

type Stamp = (u128, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = fs::metadata(path).ok()?;
    let ns = m.modified().ok()?.duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    Some((ns, m.len()))
}

static CACHE_MEMO: Memo<Cache> = LazyLock::new(Default::default);

/// load(path) of a vector cache file (04 §5), memoised by (mtime ns, size).
pub fn load_cache(path: &Path) -> Cache {
    let Some(st) = stamp(path) else { return Cache::new() };
    let mut memo = CACHE_MEMO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, m)) = memo.get(path)
        && *s == st
    {
        return m.clone();
    }
    match fs::read(path).ok().and_then(|b| serde_json::from_slice::<Cache>(&b).ok()) {
        Some(m) => {
            memo.insert(path.to_path_buf(), (st, m.clone()));
            m
        }
        None => Cache::new(),
    }
}

/// save(path, map): temp file in the same folder, then atomic rename.
pub fn save_cache(path: &Path, map: &Cache) -> Result<()> {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let rand: String = (0..8).map(|_| CHARS[fastrand::usize(..CHARS.len())] as char).collect();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.{rand}.tmp"));
    let res = fs::write(&tmp, crate::json::compact(map))
        .and_then(|_| crate::config::owner_only(&tmp, 0o600))
        .and_then(|_| crate::faults::os("cache_rename"))
        .and_then(|_| fs::rename(&tmp, path));
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(Error::io(&e, path));
    }
    if let Some(st) = stamp(path) {
        CACHE_MEMO.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), (st, map.clone()));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScVec {
    pub vec: Vec<f64>,
    pub fresh: bool,
}

type Memo<T> = LazyLock<Mutex<HashMap<PathBuf, (Stamp, T)>>>;

/// One usable smart_sources entry: (rel path, vector, last_embed.at).
type ScEntry = (String, Vec<f64>, f64);

static SC_MEMO: Memo<Arc<Vec<ScEntry>>> = LazyLock::new(Default::default);

fn truthy_json(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// The usable smart_sources entries of one .ajson file, in key order; memoised
/// by (mtime, size), failures included, and shared rather than copied.
fn parse_ajson(path: &Path) -> Arc<Vec<ScEntry>> {
    let Some(st) = stamp(path) else { return Arc::default() };
    let mut memo = SC_MEMO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, m)) = memo.get(path)
        && *s == st
    {
        return m.clone();
    }
    let text = read_lenient(path).unwrap_or_default();
    let lines: Vec<&str> =
        split_lines(&text).into_iter().map(strip).filter(|l| !l.is_empty()).map(|l| l.trim_end_matches(',')).collect();
    let obj = serde_json::from_str::<Map<String, Value>>(&format!("{{{}}}", lines.join(","))).unwrap_or_default();
    let mut entries = Vec::new();
    for (key, entry) in obj {
        if !key.starts_with("smart_sources:") {
            continue;
        }
        let Some(rel) = entry.get("path").filter(|p| truthy_json(p)).and_then(Value::as_str) else { continue };
        let Some(model) = entry.get("embeddings").and_then(|e| e.get(MODEL_KEY)).filter(|m| truthy_json(m)) else { continue };
        let Some(vec) = model.get("vec").and_then(Value::as_array) else { continue };
        let Some(vec) = vec.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>() else { continue };
        let at = entry.get("last_embed").and_then(|l| l.get("at")).and_then(Value::as_f64).unwrap_or(0.0);
        entries.push((rel.to_string(), vec, at));
    }
    let shared = Arc::new(entries);
    memo.insert(path.to_path_buf(), (st, shared.clone()));
    shared
}

/// Smart Connections vectors (04 §6).
pub fn smart_vectors(root: &Path) -> IndexMap<String, ScVec> {
    let dir = root.join(".smart-env").join("multi");
    let mut out = IndexMap::new();
    let Ok(rd) = fs::read_dir(&dir) else { return out };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ajson")).collect();
    files.sort();
    for f in files {
        for (rel, vec, at) in parse_ajson(&f).iter() {
            let Ok(meta) = fs::metadata(root.join(rel)) else { continue };
            if !meta.is_file() {
                continue;
            }
            let mtime = meta.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64());
            out.insert(rel.clone(), ScVec { vec: vec.clone(), fresh: *at >= mtime * 1000.0 });
        }
    }
    out
}

pub fn fallback_path(state_dir: &Path) -> PathBuf {
    state_dir.join("fallback_embeddings.json")
}

fn whole_vault(v: &Vault, kept: bool) -> Result<Vec<(String, String)>> {
    // 04 §9: with the note cache the same read and the same error, asked only for a note it does not hold
    // 24 §2: a note the guards skip has no vector; it does not cost the others theirs
    let read = |abs: &Path, rel: &str| if kept { crate::note_cache::read(&v.root, abs, rel, crate::guards::read) } else { crate::guards::read(abs) };
    let out: Vec<(String, String)> = walk(v, None)?.into_iter().filter_map(|(abs, rel)| read(&abs, &rel).map(|text| Some((rel, text?))).transpose()).collect::<Result<_>>()?;
    if kept {
        crate::note_cache::keep(&v.root, &out.iter().map(|(rel, _)| rel.clone()).collect::<Vec<_>>());
    }
    Ok(out)
}

type Vectors = Vec<(String, Vec<f64>)>;

/// partition(): the known vectors in order plus the stale (rel, text) list.
fn partition(v: &Vault, state_dir: &Path, texts: &[(String, String)], kept: bool) -> (Vectors, Vec<(String, String)>, Cache) {
    let sc = smart_vectors(&v.root);
    let cache = load_cache(&fallback_path(state_dir));
    // 04 §9: a kept note's hash is worked out once, not on every search
    let held = if kept { crate::note_cache::held(&v.root, texts) } else { vec![] };
    let (mut known, mut stale) = (Vec::new(), Vec::new());
    for (i, (rel, text)) in texts.iter().enumerate() {
        let same = |e: &&Entry| match held.get(i).and_then(Option::as_ref) {
            Some(note) => e.hash == note.hash(),
            None => e.hash == content_hash(text),
        };
        if let Some(s) = sc.get(rel).filter(|s| s.fresh) {
            known.push((rel.clone(), s.vec.clone()));
        } else if let Some(e) = cache.get(rel).filter(same) {
            known.push((rel.clone(), e.vec.clone()));
        } else {
            stale.push((rel.clone(), text.clone()));
        }
    }
    (known, stale, cache)
}

/// note_vectors(note_texts, persist) (04 §5); None means the whole vault.
pub fn note_vectors(
    v: &Vault,
    state_dir: &Path,
    emb: &dyn Embedder,
    texts: Option<&[(String, String)]>,
    persist: bool,
) -> Result<Vectors> {
    // 04 §9 rule 7: only beside a search's kept notes; a process that never searched (the night) keeps none
    let kept = crate::switches::call_on("search_cache") && crate::note_cache::warm(&v.root);
    note_vectors_by(v, state_dir, emb, texts, persist, kept)
}

/// note_vectors, with the note cache of 04 §9 when `kept`.
fn note_vectors_by(v: &Vault, state_dir: &Path, emb: &dyn Embedder, texts: Option<&[(String, String)]>, persist: bool, kept: bool) -> Result<Vectors> {
    let owned;
    let texts = match texts {
        Some(t) => t,
        None => {
            owned = whole_vault(v, kept)?;
            &owned
        }
    };
    // one embedder at a time per process, so concurrent searches neither embed
    // the same notes twice nor overwrite each other's new cache entries
    static VECTORS: Mutex<()> = Mutex::new(());
    let _guard = VECTORS.lock().unwrap_or_else(|e| e.into_inner());
    let (mut known, stale, mut cache) = partition(v, state_dir, texts, kept);
    if !stale.is_empty() {
        let refs: Vec<&str> = stale.iter().map(|(_, t)| t.as_str()).collect();
        let vecs = emb.embed(&refs)?;
        for ((rel, text), vec) in stale.into_iter().zip(vecs) {
            cache.insert(rel.clone(), Entry { hash: content_hash(&text), vec: vec.clone() });
            known.push((rel, vec));
        }
        if persist {
            save_cache(&fallback_path(state_dir), &cache)?;
        }
    }
    Ok(known)
}

/// stale_notes(): read-only, never embeds or writes.
pub fn stale_notes(v: &Vault, state_dir: &Path) -> Result<Vec<String>> {
    let texts = whole_vault(v, false)?;
    Ok(partition(v, state_dir, &texts, false).1.into_iter().map(|(rel, _)| rel).collect())
}

// ----------------------------------------------------------------- hybrid

pub fn rrf(lanes: &[Vec<String>]) -> Vec<String> {
    rrf_weighted(lanes, |_| 1.0)
}

/// Entity notes are generated from other notes, so a hit on one counts half:
/// the note someone wrote should come before the entity that was extracted from it.
const DERIVED_WEIGHT: f64 = 0.5;
/// The keys lane in the fusion (27 §5), measured: from 0.1 to 0.25 the 2.1 mark holds however the questions are
/// counted; from 0.3 up top-3 places are lost.
const KEYS_WEIGHT: f64 = 0.15;

fn hit_weight(rel: &str) -> f64 {
    if crate::switches::call_on("drawers") {
        // 24 §4 rule 3
        use crate::passages::Kind;
        return if matches!(crate::passages::kind(rel, None), Kind::Entity | Kind::Derived | Kind::Instruction) { DERIVED_WEIGHT } else { 1.0 };
    }
    if rel.starts_with("Claude/Graph/") { DERIVED_WEIGHT } else { 1.0 }
}

/// RRF with each item's fused score multiplied by weight(item) before sorting.
pub fn rrf_weighted(lanes: &[Vec<String>], weight: impl Fn(&str) -> f64) -> Vec<String> {
    rrf_lanes(&lanes.iter().map(|l| (1.0, l)).collect::<Vec<_>>(), weight)
}

/// RRF over lanes that each have a weight of their own (27 §5: the keys lane counts KEYS_WEIGHT).
pub fn rrf_lanes(lanes: &[(f64, &Vec<String>)], weight: impl Fn(&str) -> f64) -> Vec<String> {
    rrf_scored(lanes, weight).into_iter().map(|(item, _)| item).collect()
}

fn rrf_scored(lanes: &[(f64, &Vec<String>)], weight: impl Fn(&str) -> f64) -> Vec<(String, f64)> {
    let mut scores: IndexMap<&str, f64> = IndexMap::new();
    for (lane_weight, lane) in lanes {
        for (i, item) in lane.iter().enumerate() {
            *scores.entry(item.as_str()).or_insert(0.0) += lane_weight / (60.0 + (i + 1) as f64);
        }
    }
    let mut items: Vec<(&str, f64)> = scores.into_iter().map(|(k, s)| (k, s * weight(k))).collect();
    items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    items.into_iter().map(|(s, score)| (s.to_string(), score)).collect()
}

/// The documents put between the fused notes (32 §6 step 3). `placed` gives each document and how many of the
/// passage lane's notes stand before it: it scores as a note at that place of one lane, and stands before a note of
/// the same score. The notes are never sorted again, so their order is that of a search without documents.
fn with_documents(notes: Vec<(String, f64)>, placed: &[(usize, String)], weight: impl Fn(&str) -> f64) -> Vec<String> {
    let mut documents: Vec<(&String, f64)> = placed.iter().map(|(before, path)| (path, weight(path) / (60.0 + (before + 1) as f64))).collect();
    documents.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (mut out, mut documents) = (Vec::with_capacity(notes.len() + documents.len()), documents.into_iter().peekable());
    for (note, score) in notes {
        out.extend(std::iter::from_fn(|| documents.next_if(|(_, own)| *own >= score)).map(|(path, _)| path.clone()));
        out.push(note);
    }
    out.extend(documents.map(|(path, _)| path.clone()));
    out
}

/// The item a notice goes on: the first note, so a document above it changes no note's fields (32 §6 step 3), nor
/// does a conversation a picture `placed` above it (33 §5 step 7); the first hit of a list that holds nothing else;
/// and in a result with no hit an item of its own, or the notice would be lost (22 §2 step 7).
pub fn notice_item<'h>(hits: &'h mut Vec<Value>, placed: &HashSet<String>) -> &'h mut Value {
    if hits.is_empty() {
        hits.push(json!({}));
    }
    let at = hits.iter().position(|h| h["kind"] != crate::documents::KIND && !h["path"].as_str().is_some_and(|path| placed.contains(path))).unwrap_or(0);
    &mut hits[at]
}

/// A conversation found through a picture (33 §5 step 3): its picture place, its best picture's score, and the
/// exchanges that hold its best pictures.
#[derive(Debug, Clone, PartialEq)]
pub struct Pictured {
    pub chat: String,
    pub place: usize,
    pub score: f32,
    pub anchors: Vec<String>,
}

/// 33 §5 step 3: each picture that counts replaced by its parent exchange among the candidate chats, best first.
/// `texts` are the candidates as this search reads them; `raw` the same notes whole (29 §1).
fn pictured(o: &crate::lane::Outcome, texts: &HashMap<&str, &str>, raw: &[(String, String)], archived: &HashSet<(String, String)>) -> Vec<Pictured> {
    if o.pictures.is_empty() {
        return vec![]; // no chat is read again for a search in which no picture counts
    }
    let files: HashSet<String> = o.pictures.iter().map(|p| p.path.clone()).collect();
    let chats = raw.iter().filter(|(rel, text)| crate::passages::kind(rel, Some(text)) == crate::passages::Kind::Chat);
    let parents = crate::media_map::parents(chats, &files);
    let mut out: Vec<Pictured> = vec![];
    for hit in &o.pictures {
        // no parent, a parent this search left out, an archived exchange: the picture is not found
        let Some((chat, anchor)) = parents.get(&hit.path).filter(|p| texts.contains_key(p.0.as_str()) && !archived.contains(*p)) else { continue };
        match out.iter_mut().find(|found| found.chat == *chat) {
            Some(found) if found.anchors.len() < crate::lane::ANCHORS && !found.anchors.contains(anchor) => found.anchors.push(anchor.clone()),
            Some(_) => {}
            None => out.push(Pictured { chat: chat.clone(), place: hit.before, score: hit.score, anchors: vec![anchor.clone()] }),
        }
    }
    // the picture place counts the other notes: not the conversation itself, not another found through a picture
    let found: HashSet<String> = out.iter().map(|f| f.chat.clone()).collect();
    for f in &mut out {
        f.place = o.passage.iter().take(f.place).filter(|note| !found.contains(*note)).count();
    }
    out
}

/// The conversations found through a picture put into the result (33 §5 step 4) → the list, and those that were
/// placed. One whose own place is at least as good keeps it. A placed one stands directly after the `place`-th of
/// the other notes; `documents` are not notes. No other hit is moved.
pub fn with_pictures(list: Vec<String>, documents: &HashSet<String>, found: &[Pictured]) -> (Vec<String>, HashSet<String>) {
    if found.is_empty() {
        return (list, HashSet::new());
    }
    let chats: HashSet<&str> = found.iter().map(|f| f.chat.as_str()).collect();
    let other = |hit: &str| !chats.contains(hit) && !documents.contains(hit);
    let (mut own, mut notes): (HashMap<&str, usize>, usize) = (HashMap::new(), 0);
    for hit in &list {
        if chats.contains(hit.as_str()) {
            own.insert(hit, notes);
        }
        notes += usize::from(other(hit));
    }
    let mut placed: Vec<&Pictured> = found.iter().filter(|f| own.get(f.chat.as_str()).is_none_or(|own| f.place < *own)).collect();
    placed.sort_by(|a, b| a.place.cmp(&b.place).then_with(|| b.score.total_cmp(&a.score)).then_with(|| a.chat.cmp(&b.chat)));
    let moved: HashSet<String> = placed.iter().map(|f| f.chat.clone()).collect();
    let (mut out, mut notes, mut placed) = (Vec::with_capacity(list.len() + placed.len()), 0, placed.into_iter().peekable());
    out.extend(std::iter::from_fn(|| placed.next_if(|f| f.place == 0)).map(|f| f.chat.clone()));
    for hit in list.iter().filter(|hit| !moved.contains(*hit)) {
        out.push(hit.clone());
        if other(hit) {
            notes += 1;
            out.extend(std::iter::from_fn(|| placed.next_if(|f| f.place <= notes)).map(|f| f.chat.clone()));
        }
    }
    out.extend(placed.map(|f| f.chat.clone())); // fewer other notes than its place: the end of the list
    (out, moved)
}

/// A transcript note whose turns hold nothing (36 §2 rule 7): no candidate of a search.
fn unsaid(rel: &str, text: &str) -> bool {
    crate::transcripts::is_note(rel) && crate::passages::holds_nothing(text)
}

pub(crate) fn stem_of(rel: &str) -> &str {
    let last = rel.rsplit('/').next().unwrap_or(rel);
    let cut = last.char_indices().rev().nth(2).map_or(0, |(i, _)| i);
    &last[..cut]
}

/// How many of `len` hits a slice-style limit keeps (edge case Q7).
pub fn kept(len: usize, limit: i64) -> usize {
    if limit >= 0 { (limit as usize).min(len) } else { len.saturating_sub(limit.unsigned_abs() as usize) }
}

/// Slice-style limit (edge case Q7).
pub fn slice<T>(mut v: Vec<T>, limit: i64) -> Vec<T> {
    v.truncate(kept(v.len(), limit));
    v
}

pub fn excerpt(text: &str, rel: &str, query: &str) -> String {
    let ql = query.to_lowercase();
    if stem_of(rel).to_lowercase().contains(&ql) {
        return "(title match)".into();
    }
    let lines = split_lines(body(text));
    if let Some(l) = lines.iter().find(|l| l.to_lowercase().contains(&ql)) {
        return strip(l).to_string();
    }
    match lines.iter().map(|l| strip(l)).find(|l| !l.is_empty()) {
        Some(l) => l.chars().take(120).collect(),
        None => String::new(),
    }
}

/// The phrase lane holds at most this many notes to count as selective (30 bar 2b).
const SELECTIVE: usize = 5;

fn substring_lane(corpus: &[(String, String)], query: &str, depth: usize) -> Vec<String> {
    let ql = query.to_lowercase();
    let mut sorted: Vec<&(String, String)> = corpus.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    sorted
        .into_iter()
        .filter(|(rel, text)| stem_of(rel).to_lowercase().contains(&ql) || split_lines(text).iter().any(|l| l.to_lowercase().contains(&ql)))
        .take(depth)
        .map(|(rel, _)| rel.clone())
        .collect()
}

/// substring_lane with the note cache (04 §9 rule 5): a kept note whose words rule the phrase out is not read line by line.
fn substring_lane_kept(root: &Path, corpus: &[(String, String)], query: &str, depth: usize) -> Vec<String> {
    let ql = query.to_lowercase();
    let may = crate::note_cache::may_hold(root, corpus, &ql);
    let mut sorted: Vec<(&(String, String), bool)> = corpus.iter().zip(may).collect();
    sorted.sort_by(|a, b| a.0.0.cmp(&b.0.0));
    sorted
        .into_iter()
        .filter(|((rel, text), may)| stem_of(rel).to_lowercase().contains(&ql) || (*may && split_lines(text).iter().any(|l| l.to_lowercase().contains(&ql))))
        .take(depth)
        .map(|((rel, _), _)| rel.clone())
        .collect()
}

/// The kinds a scope may name (22 §5 step 5): the note kinds and documents, then the media kinds and `media`.
const KINDS: [&str; 9] = ["chats", "notes", "sessions", "entities", "documents", "pictures", "clips", "videos", "media"];
const NOTE_KINDS: [(&str, crate::passages::Kind); 4] = [
    ("chats", crate::passages::Kind::Chat),
    ("notes", crate::passages::Kind::Note),
    ("sessions", crate::passages::Kind::Session),
    ("entities", crate::passages::Kind::Entity),
];
const MEDIA_KINDS: [(&str, &str); 3] = [("pictures", "image"), ("clips", "audio"), ("videos", "video")];

/// The note family's and the media family's values of a kind list, in the order given (22 §5 step 9).
fn families<'a>(kinds: &[&'a str]) -> (Vec<&'a str>, Vec<&'a str>) {
    let media = |k: &str| k == "media" || MEDIA_KINDS.iter().any(|(m, _)| *m == k);
    (kinds.iter().filter(|k| !media(k)).copied().collect(), kinds.iter().filter(|k| media(k)).copied().collect())
}

/// Two families' hits merged by place, the first family first; a note keeps its first place and any notice of its
/// later copy; notices alone go last (22 §5 step 9).
fn merged(first: Vec<Value>, second: Vec<Value>, limit: i64) -> Vec<Value> {
    let (mut out, mut notices, mut seen) = (vec![], vec![], HashSet::new());
    let (mut a, mut b) = (first.into_iter(), second.into_iter());
    loop {
        let (x, y) = (a.next(), b.next());
        if x.is_none() && y.is_none() {
            break;
        }
        for item in x.into_iter().chain(y) {
            let Some(p) = item["path"].as_str() else {
                notices.push(item);
                continue;
            };
            if seen.insert(p.to_string()) {
                out.push(item);
            } else if let Some(n) = item["notice"].as_str() {
                // the hit both families found keeps the other family's notice, each part said once
                let kept: &mut Value = out.iter_mut().find(|h| h["path"] == p).expect("seen");
                let mut parts: Vec<&str> = kept["notice"].as_str().map(|k| k.split("; ").collect()).unwrap_or_default();
                parts.extend(n.split("; ").filter(|part| !parts.contains(part)).collect::<Vec<_>>());
                kept["notice"] = json!(parts.join("; "));
            }
        }
    }
    // a notice whose hit the limit cuts is still given, as an item of its own
    let kept = slice((0..out.len()).collect::<Vec<_>>(), limit).len();
    notices.extend(out.drain(kept..).filter_map(|h| h.get("notice").cloned()).map(|n| json!({"notice": n})));
    out.extend(notices);
    out
}

/// The optional hints of search_brain (22 §5).
#[derive(Debug, Clone, Default)]
pub struct Hints {
    pub scope: Option<String>,
    pub after: Option<String>,
    pub before: Option<String>,
}

impl Hints {
    fn window(&self) -> Option<(&str, &str)> {
        (self.after.is_some() || self.before.is_some()).then(|| (self.after.as_deref().unwrap_or("0000-00-00"), self.before.as_deref().unwrap_or("9999-99-99")))
    }

    /// The values of a kind list (22 §5 step 5), trimmed, each once, in the order given; `archive` and `code` are not kinds.
    fn kinds(&self) -> Option<Vec<&str>> {
        let s = self.scope.as_deref().filter(|s| !matches!(*s, "archive" | "code"))?;
        let mut out: Vec<&str> = vec![];
        for k in s.split(',').map(str::trim) {
            if !out.contains(&k) {
                out.push(k);
            }
        }
        Some(out)
    }

    /// `code` is a scope only while code memory is on (30 §5); otherwise it is refused like any unknown scope.
    fn check(&self, code: bool) -> Result<()> {
        let alone = |s: &str| s == "archive" || (code && s == "code");
        let bad = self.scope.as_deref().filter(|s| !alone(s)).is_some() && self.kinds().is_none_or(|k| k.iter().any(|k| !KINDS.contains(k)));
        if let Some(s) = self.scope.as_deref().filter(|_| bad) {
            let views = if code { "'archive' or 'code'" } else { "'archive'" };
            let kinds = KINDS.map(|k| format!("'{k}'")).join(", ");
            return Err(Error::vault(format!("scope must be one or more of {kinds} joined by commas, or {views} alone, got {}", crate::text::quote_str(s))));
        }
        for (name, d) in [("after", &self.after), ("before", &self.before)] {
            let shaped = |d: &str| d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
            if let Some(d) = d.as_deref().filter(|d| !shaped(d)) {
                return Err(Error::vault(format!("{name} must be a date YYYY-MM-DD, got {}", crate::text::quote_str(d))));
            }
        }
        Ok(())
    }
}

/// Is a date (its first 10 characters) inside a window?
pub fn in_window(date: Option<&str>, window: Option<(&str, &str)>) -> bool {
    match (window, date.and_then(|d| d.get(..10))) {
        (None, _) => true,
        (Some((after, before)), Some(d)) => after <= d && d <= before,
        (Some(_), None) => false,
    }
}

/// A note's dates as days (39 §4 rule 2): a chat's turns, or the note's own.
fn dates(rel: &str, text: &str) -> Vec<(jiff::civil::Date, jiff::civil::Date)> {
    if crate::passages::kind(rel, Some(text)) == crate::passages::Kind::Chat {
        return crate::passages::turn_dates(text).into_iter().filter_map(crate::time_search::days).collect();
    }
    crate::night_embed::note_date(rel, text).as_deref().and_then(crate::time_search::days).into_iter().collect()
}

/// A note's dates for the window (22 §5 step 2).
fn dated(rel: &str, text: &str, window: (&str, &str)) -> bool {
    if matches!(crate::passages::kind(rel, Some(text)), crate::passages::Kind::Chat | crate::passages::Kind::Transcript) {
        return crate::passages::turn_dates(text).into_iter().any(|d| in_window(Some(d), Some(window)));
    }
    in_window(crate::night_embed::note_date(rel, text).as_deref(), Some(window))
}

/// hybrid(query, tags, folder, limit) (04 §7): [{path, excerpt}].
pub fn hybrid(
    v: &Vault,
    state_dir: &Path,
    emb: &dyn Embedder,
    query: &str,
    tags: Option<&[String]>,
    folder: Option<&str>,
    limit: i64,
) -> Result<Vec<Value>> {
    hybrid_meaning(v, state_dir, emb, query, tags, folder, limit, None)
}

/// A note lane put where search asks the small model, for measuring only (the toolshed check): it is handed the
/// query's model and vector from the passage lane, when that lane got them, and the candidate notes.
pub type Meaning<'a> = &'a dyn Fn(Option<(&str, &[f32])>, &HashSet<&str>) -> Vec<String>;

/// hybrid, with `meaning` in place of the small model; with None it is hybrid.
#[allow(clippy::too_many_arguments)]
pub fn hybrid_meaning(
    v: &Vault,
    state_dir: &Path,
    emb: &dyn Embedder,
    query: &str,
    tags: Option<&[String]>,
    folder: Option<&str>,
    limit: i64,
    meaning: Option<Meaning>,
) -> Result<Vec<Value>> {
    searched(v, state_dir, emb, query, tags, folder, limit, &Hints::default(), false, true, meaning).map(|(hits, _)| hits)
}

/// hybrid with the hints of 22 §5: `search_brain`, the one search that may return documents (32 §6).
#[allow(clippy::too_many_arguments)]
pub fn hybrid_with(
    v: &Vault,
    state_dir: &Path,
    emb: &dyn Embedder,
    query: &str,
    tags: Option<&[String]>,
    folder: Option<&str>,
    limit: i64,
    hints: &Hints,
) -> Result<Vec<Value>> {
    hybrid_placed(v, state_dir, emb, query, tags, folder, limit, hints).map(|(hits, _)| hits)
}

/// hybrid_with, and the conversations a picture placed in the result (33 §5 step 7): a later notice goes on none of them.
#[allow(clippy::too_many_arguments)]
pub fn hybrid_placed(
    v: &Vault,
    state_dir: &Path,
    emb: &dyn Embedder,
    query: &str,
    tags: Option<&[String]>,
    folder: Option<&str>,
    limit: i64,
    hints: &Hints,
) -> Result<(Vec<Value>, HashSet<String>)> {
    searched(v, state_dir, emb, query, tags, folder, limit, hints, true, true, None)
}

#[allow(clippy::too_many_arguments)]
fn searched(
    v: &Vault,
    state_dir: &Path,
    emb: &dyn Embedder,
    query: &str,
    tags: Option<&[String]>,
    folder: Option<&str>,
    limit: i64,
    hints: &Hints,
    documents: bool,
    timed: bool,
    meaning: Option<Meaning>,
) -> Result<(Vec<Value>, HashSet<String>)> {
    let sw = crate::switches::Switches::load(state_dir);
    hints.check(sw.on("code_memory"))?;
    let archived = crate::archive::archived(v);
    if hints.scope.as_deref() == Some("archive") {
        // 29 §1: archived exchanges on purpose, by their words
        let mut units = crate::archive::units(v, &archived);
        let window = hints.window();
        if tags.is_some_and(|t| !t.is_empty()) || folder.is_some_and(|f| !f.is_empty()) || window.is_some() {
            // only the notes the list names are read: another note's faulty frontmatter is no concern of this search
            let named: HashSet<String> = units.iter().filter_map(|(id, _)| id.rsplit_once('#')).map(|(path, _)| path.to_string()).collect();
            let mut kept = HashSet::new();
            for (abs, rel) in walk(v, folder)?.into_iter().filter(|(_, rel)| named.contains(rel)) {
                let tagged = |t: &[String]| Ok::<_, Error>(crate::guards::read(&abs)?.map(|text| parse(&text)).transpose()?.is_some_and(|meta| tags_match(&meta, t)));
                if tags.filter(|t| !t.is_empty()).map_or(Ok(true), tagged)? {
                    kept.insert(rel);
                }
            }
            let dates = |text: &str| crate::passages::turn_dates(text).into_iter().any(|d| in_window(Some(d), window));
            units.retain(|(id, text)| id.rsplit_once('#').is_some_and(|(path, _)| kept.contains(path)) && (window.is_none() || dates(text)));
        }
        let texts: HashMap<&str, &str> = units.iter().map(|(id, t)| (id.as_str(), t.as_str())).collect();
        let hits = slice(rank(&units, query, LANE_DEPTH), limit)
            .into_iter()
            .filter_map(|(id, _)| {
                let (path, anchor) = id.rsplit_once('#')?;
                let ex: String = texts.get(id.as_str()).map(|t| excerpt(t, path, query)).unwrap_or_default();
                Some(json!({"path": path, "anchors": [anchor], "excerpt": ex, "archived": true}))
            })
            .collect();
        return Ok((hits, HashSet::new()));
    }
    let kinds = hints.kinds();
    // 22 §5 step 9: a list of both families is two searches, merged by place
    // shortcut: each family walks the vault again; fold the two walks into one if a mixed scope proves slow.
    if let Some((notes, media)) = kinds.as_deref().map(families).filter(|(n, m)| !n.is_empty() && !m.is_empty()) {
        let one = |family: &[&str]| Hints { scope: Some(family.join(",")), ..hints.clone() };
        let first_is_notes = kinds.as_deref().and_then(|k| k.first()).is_some_and(|k| notes.contains(k));
        // a negative limit leaves out the last hits of the merged list, so each family gives all it has
        let each = if limit < 0 { i64::MAX } else { limit };
        let (n, n_placed) = searched(v, state_dir, emb, query, tags, folder, each, &one(&notes), documents, false, meaning)?;
        let (m, m_placed) = searched(v, state_dir, emb, query, tags, folder, each, &one(&media), documents, false, meaning)?;
        let hits = if first_is_notes { merged(n, m, limit) } else { merged(m, n, limit) };
        return Ok((hits, n_placed.into_iter().chain(m_placed).collect()));
    }
    // one family: the note kinds named (chats for the media kinds, whose hits are chats), documents, the media kinds
    let (note_kinds, media_kinds) = kinds.as_deref().map(families).unwrap_or_default();
    let named_documents = note_kinds.contains(&"documents");
    let media_kinds: Vec<&str> = MEDIA_KINDS.iter().filter(|(k, _)| media_kinds.contains(k) || media_kinds.contains(&"media")).map(|(_, m)| *m).collect();
    let keep: Vec<crate::passages::Kind> = if media_kinds.is_empty() {
        NOTE_KINDS.iter().filter(|(k, _)| note_kinds.contains(k)).map(|(_, kind)| *kind).collect()
    } else {
        vec![crate::passages::Kind::Chat]
    };
    let mut corpus = if sw.on("search_cache") { candidates_kept(v, tags, folder)? } else { candidates(v, tags, folder)? };
    let window = hints.window();
    // 30 §5: the notes that mention a listed repository's files
    let code = (hints.scope.as_deref() == Some("code")).then(|| crate::code::by_note(state_dir, &archived));
    if let Some(c) = &code {
        corpus.retain(|(r, _)| c.contains_key(r));
    } else if kinds.is_some() {
        // 36 §2.1: a transcript is kept exactly where chats are
        let as_chat = |k| if k == crate::passages::Kind::Transcript { crate::passages::Kind::Chat } else { k };
        corpus.retain(|(r, t)| keep.contains(&as_chat(crate::passages::kind(r, Some(t)))));
    }
    if let Some(w) = window {
        corpus.retain(|(r, t)| dated(r, t, w));
    }
    corpus.retain(|(r, t)| !unsaid(r, t));
    // 29 §1: the keyword lanes and excerpts read each note without its archived exchanges; `raw` is the notes whole.
    // With nothing archived the two are one corpus, not a copy of every text.
    let raw = corpus;
    let listed: HashSet<&str> = archived.iter().map(|(path, _)| path.as_str()).collect();
    let seen: Option<Vec<(String, String)>> = (!archived.is_empty()).then(|| {
        raw.iter()
            .filter_map(|(r, t)| {
                if !listed.contains(r.as_str()) {
                    return Some((r.clone(), t.clone())); // no exchange of this note is archived: its view is the note
                }
                let seen = crate::archive::view(r, t, &archived);
                let emptied = seen.len() != t.len() && crate::passages::turn_dates(&seen).is_empty() && !crate::passages::turn_dates(t).is_empty();
                (!emptied && !unsaid(r, &seen)).then_some((r.clone(), seen))
            })
            .collect()
    });
    let corpus: &[(String, String)] = seen.as_deref().unwrap_or(&raw);
    if corpus.is_empty() && !named_documents {
        return Ok(Default::default());
    }
    let unfiltered = tags.is_none_or(|t| t.is_empty()) && folder.is_none_or(|f| f.is_empty()) && hints.scope.is_none() && window.is_none();
    if !media_kinds.is_empty() {
        let reason = match crate::lane::media(v, state_dir, &sw, query, corpus, &raw, window, &archived, &media_kinds, limit) {
            Ok(hits) => return Ok((slice(hits, limit), HashSet::new())),
            Err(reason) => reason,
        };
        let (mut hits, placed) = fused(v, state_dir, &sw, emb, query, corpus, &raw, unfiltered, limit, window, false, &archived, None, None, meaning, None, false)?;
        // no document and no picture stands in this result: the item is its first hit, or one of its own
        let first = notice_item(&mut hits, &placed);
        // 35 §1 step 5: the note lane's notice stays beside this one
        let meaning = first.get("notice").and_then(Value::as_str).filter(|_| sw.on("note_lane")).map(|n| format!("; {n}")).unwrap_or_default();
        first["notice"] = json!(format!("media search was not used: {reason}{meaning}"));
        return Ok((hits, placed));
    }
    // 39 §2: the time the question names; an explicit date wins, and only search_brain reads it
    let plain = timed && documents && window.is_none() && code.is_none() && !corpus.is_empty() && sw.mode("time_search") != "off";
    let time = plain.then(|| crate::time_phrase::read(query, crate::time_search::today())).flatten();
    // 32 §6: a document has no date and no tags, and comes under a scope only when `documents` is named; a folder keeps the documents below it
    let below = match folder.filter(|f| !f.is_empty()) {
        Some(f) => Some(v.rel_of(&v.resolve(f)?)).filter(|rel| !rel.is_empty()).map(|rel| format!("{rel}/")),
        None => None,
    };
    let in_folder = |rel: &str| below.as_deref().is_none_or(|prefix| rel.starts_with(prefix));
    let may = documents && sw.on("documents") && (hints.scope.is_none() || named_documents) && window.is_none() && tags.is_none_or(|t| t.is_empty());
    // 22 §5 step 7: documents alone, when they cannot be searched, say why
    if named_documents && note_kinds.len() == 1 {
        let reason = if !sw.on("documents") {
            "the documents setting is off".to_string()
        } else if sw.mode("search_lane") != "on" {
            format!("the passage lane is {}", sw.mode("search_lane"))
        } else if window.is_some() {
            "a document has no date".to_string()
        } else if !tags.is_none_or(|t| t.is_empty()) {
            "a document has no tags".to_string()
        } else {
            String::new()
        };
        if !reason.is_empty() {
            return Ok((vec![json!({"notice": format!("documents were not searched: {reason}")})], HashSet::new()));
        }
    }
    // 33 §5: picture text in search_brain's plain search only, and only with its threshold recorded
    let pictures = if documents && hints.scope.is_none() && window.is_none() { crate::picture_text::threshold(&sw) } else { None };
    let (mut hits, placed) = fused(v, state_dir, &sw, emb, query, corpus, &raw, unfiltered, limit, window, true, &archived, may.then_some(&in_folder), pictures.as_ref(), meaning, time.as_ref(), documents)?;
    if let Some(c) = code {
        for hit in &mut hits {
            if let Some(mentions) = hit["path"].as_str().and_then(|p| c.get(p)) {
                hit["code"] = json!(mentions.iter().take(crate::code::SHOWN).map(crate::code::shown).collect::<Vec<_>>());
            }
        }
    }
    Ok((hits, placed))
}

/// The lanes of 04 §7 and 22 §2 over one corpus, fused → the hits, and the conversations a picture placed (33 §5); `sw` is the search's one read of the switch file.
#[allow(clippy::too_many_arguments)]
fn fused(
    v: &Vault,
    state_dir: &Path,
    sw: &crate::switches::Switches,
    emb: &dyn Embedder,
    query: &str,
    corpus: &[(String, String)],
    raw: &[(String, String)],
    unfiltered: bool,
    limit: i64,
    window: Option<(&str, &str)>,
    with_lane: bool,
    archived: &HashSet<(String, String)>,
    documents: Option<&dyn Fn(&str) -> bool>,
    pictures: Option<&(f32, String)>,
    meaning: Option<Meaning>,
    time: Option<&crate::time_phrase::Window>,
    brain: bool,
) -> Result<(Vec<Value>, HashSet<String>)> {
    let kept = sw.on("search_cache"); // 04 §9
    let ranked = if kept { rank_kept(&v.root, corpus, query, LANE_DEPTH) } else { rank(corpus, query, LANE_DEPTH) };
    let keyword: Vec<String> = ranked.into_iter().map(|(r, _)| r).collect();
    let in_corpus: HashSet<&str> = corpus.iter().map(|(r, _)| r.as_str()).collect();
    // 24 §3: without the small model, search still answers from its other lanes and says so
    let small = || -> Result<Vec<String>> {
        let vectors = note_vectors_by(v, state_dir, emb, unfiltered.then_some(raw), true, kept)?;
        let q = emb.embed(&[query])?.into_iter().next().unwrap_or_default();
        let mut sem: Vec<(String, f64)> =
            vectors.into_iter().filter(|(r, _)| in_corpus.contains(r.as_str())).map(|(r, vec)| (r, cosine(&vec, &q))).collect();
        sem.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        Ok(sem.into_iter().filter(|(_, s)| *s > 0.0).take(LANE_DEPTH).map(|(r, _)| r).collect())
    };
    // 35 §1: the note lane from the passage store, against the query vector of this search's passage lane
    let note_lane = sw.on("note_lane");
    let from_store = |q: std::result::Result<(&str, &[f32]), String>| -> std::result::Result<Vec<String>, String> {
        let (model, q) = q?;
        Ok(crate::lane::note_lane(&v.root, &crate::lane::snapshot(state_dir)?, archived, model, q, &in_corpus, crate::lane::Shape::Mean))
    };
    // 30 §2: worked out once, and only when a lane uses a place of it; never asked, it reports nothing
    let asked: std::cell::OnceCell<std::result::Result<Vec<String>, String>> = Default::default();
    let sem = |q: std::result::Result<(&str, &[f32]), String>| {
        asked
            .get_or_init(|| match meaning {
                Some(lane) => Ok(lane(q.ok(), &in_corpus)),
                None if note_lane => from_store(q).map_err(|reason| format!("meaning search was not used: {reason}")),
                None => small().map_err(|e| format!("meaning search with the small model was not used: {}", e.msg)),
            })
            .as_deref()
            .unwrap_or_default()
    };
    let in_lane = |model: &str, q: &[f32]| sem(Ok((model, q)));
    if brain {
        crate::rerank::warm(state_dir, sw);
    }
    let passage = if with_lane { crate::lane::run(&v.root, state_dir, sw, query, &in_corpus, &in_lane, window, archived, documents, pictures) } else { None };
    // the query vector this search has, or why it has none (35 §1 step 5)
    let vector = match &passage {
        Some(o) => o.query.as_ref().map(|(m, q)| (m.as_str(), q.as_slice())).ok_or_else(|| o.reason.clone().unwrap_or_else(|| "the model server gave no query vector".into())),
        None if with_lane => Err(format!("the passage lane is {}", sw.mode("search_lane"))),
        None => Err("the passage lane is not run in this search".into()),
    };
    let used = passage.as_ref().filter(|o| o.mode == "on" && o.lane.is_some());
    // 30 §2: the router opens a lane only where it applies; `all` opens every lane for the gate's comparison
    let router = sw.mode("router").to_string();
    // 32 §6 step 3: the notes are fused as if no document matched; a document is put between them afterwards
    let (passages, placed) = used.map_or((None, vec![]), |o| {
        let (notes, placed) = o.split();
        (Some(notes), placed)
    });
    let words_empty = keyword.is_empty();
    let mut lanes: Vec<(&str, Vec<String>)> = vec![("words", keyword)];
    if !(router == "on" && passages.is_some()) {
        lanes.push(("meaning", sem(vector).to_vec()));
    }
    if let Some(lane) = passages {
        lanes.push(("passages", lane));
        if let Some(keys) = used.map(|o| &o.keys).filter(|keys| !keys.is_empty()) {
            lanes.push(("keys", keys.clone())); // 27 §5
        }
    }
    // bar 2b: the phrase lane is in path order, so the router opens it only when it is short
    let lane = |depth: usize| if kept { substring_lane_kept(&v.root, corpus, query, depth) } else { substring_lane(corpus, query, depth) };
    let phrase = if words_empty || router == "all" {
        Some(lane(LANE_DEPTH))
    } else if router == "on" {
        Some(lane(SELECTIVE + 1)).filter(|l| l.len() <= SELECTIVE)
    } else {
        None
    };
    if let Some(lane) = phrase {
        lanes.push(("phrase", lane));
    }
    // 39 §3: with a window, and only beside the passage lane
    let time = time.filter(|_| used.is_some());
    let timed = match (time, used.and_then(|o| o.query.as_ref())) {
        (Some(window), Some((model, q))) => crate::lane::snapshot(state_dir).map_or(vec![], |rows| crate::lane::time_lane(&v.root, &rows, archived, model, q, &in_corpus, window)),
        _ => vec![],
    };
    if !timed.is_empty() {
        lanes.push(("time", timed.iter().map(|(path, _)| path.clone()).collect()));
    }
    // 36 §2.2: in every lane a transcript stands as its conversation
    let lanes: Vec<(&str, Vec<String>)> = lanes.into_iter().map(|(name, lane)| (name, crate::transcripts::folded(lane, &in_corpus))).collect();
    let fusion: Vec<(f64, &Vec<String>)> = lanes.iter().map(|(name, l)| (if *name == "keys" { KEYS_WEIGHT } else { 1.0 }, l)).collect();
    let texts: HashMap<&str, &str> = corpus.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    // the anchors were numbered on the notes whole (29 §1)
    let whole: HashMap<&str, &str> = raw.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    let mut notes = rrf_scored(&fusion, hit_weight);
    if let Some(window) = time.filter(|_| sw.mode("time_search") == "boosts") {
        notes = crate::time_search::boosted(notes, |rel| dates(rel, texts.get(rel).copied().unwrap_or_default()), window, crate::time_search::today());
    }
    let listed = with_documents(notes, &placed, hit_weight);
    // 33 §5: the conversations found through a picture; one the list does not hold is new to it
    let found = used.map_or(vec![], |o| pictured(o, &texts, raw, archived));
    let new: HashSet<&str> = found.iter().map(|f| f.chat.as_str()).filter(|chat| !listed.iter().any(|hit| hit == chat)).collect();
    let (listed, put) = with_pictures(listed, used.map_or(&HashSet::new(), |o| &o.documents), &found);
    // 39 §2: the exchange inside the window comes first
    let anchors_of = |rel: &str| -> Option<Vec<String>> {
        let own = used.and_then(|o| o.anchors.get(rel));
        match timed.iter().find(|(path, _)| *path == rel).map(|(_, anchor)| anchor) {
            Some(first) => Some(std::iter::once(first).chain(own.into_iter().flatten().filter(|a| a.split('.').next() != first.split('.').next())).take(crate::lane::ANCHORS).cloned().collect()),
            None => own.cloned(),
        }
    };
    // 40: the first results in the reranker's order, before the limit cuts the list
    let (listed, unranked) = match used.filter(|_| brain && sw.on("rerank")) {
        Some(o) => crate::rerank::reorder(state_dir, sw, query, listed, &|rel| {
            let anchors = anchors_of(rel).unwrap_or_default();
            let anchor = anchors.first().map(String::as_str);
            if found.iter().any(|f| f.chat == rel) {
                None
            } else if o.documents.contains(rel) {
                crate::rerank::document_text(state_dir, rel, anchor)
            } else {
                let heard = whole.get(crate::transcripts::path_of(rel).as_str()).copied();
                crate::rerank::note_text(rel, whole.get(rel)?, heard, anchor, query, archived)
            }
        }),
        None => (listed, None),
    };
    let mut hits: Vec<Value> = slice(listed, limit)
        .into_iter()
        .map(|rel| {
            let text = texts.get(rel.as_str()).copied().unwrap_or("");
            let raw = whole.get(rel.as_str()).copied().unwrap_or(text);
            let picture = found.iter().find(|f| f.chat == rel);
            if let Some(f) = picture.filter(|_| new.contains(rel.as_str())) {
                // 33 §5 step 6: the conversation and the exchange that holds the picture; never its path, never its words
                let excerpt = crate::lane::without_targets(&anchored_excerpt(raw, text, &rel, &f.anchors[0], query));
                let mut hit = json!({"path": rel, "excerpt": excerpt, "anchors": f.anchors, "media": "image"});
                if router != "off" {
                    hit["why"] = json!(["passages"]);
                }
                return hit;
            }
            let document = used.is_some_and(|o| o.documents.contains(&rel));
            let mut hit = match anchors_of(&rel).filter(|a| !a.is_empty()) {
                // 32 §6 step 4: a document's excerpt comes from what the night stored, never from a converter
                Some(anchors) if document => {
                    let unit = crate::lane::document_unit(state_dir, &rel, &anchors[0]).map(|(text, _)| text).unwrap_or_default();
                    json!({"path": rel, "kind": crate::documents::KIND, "excerpt": said_line(&unit, query), "anchors": anchors})
                }
                Some(anchors) => json!({"path": rel, "excerpt": anchored_excerpt(raw, text, &rel, &anchors[0], query), "anchors": anchors}),
                None => json!({"path": rel, "excerpt": excerpt(text, &rel, query)}),
            };
            if router != "off" {
                // a document stands in no fused lane: the passage lane placed it
                hit["why"] = if document { json!(["passages"]) } else { json!(lanes.iter().filter(|(_, l)| l.contains(&rel)).map(|(name, _)| *name).collect::<Vec<_>>()) };
            }
            if picture.is_some() {
                hit["media"] = json!("image"); // it keeps everything else it had
            }
            hit
        })
        .collect();
    if sw.on("facts") {
        // 31 §2: the dated facts a hit's note states, beside what was said, never instead of it
        let shown: HashSet<String> = hits.iter().filter_map(|h| h["path"].as_str().map(String::from)).collect();
        let per = crate::facts::of_notes(state_dir, archived, Some(&shown));
        for hit in &mut hits {
            if let Some(list) = hit["path"].as_str().and_then(|p| per.get(p)) {
                let anchors: Vec<&str> = hit["anchors"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                hit["facts"] = json!(crate::facts::for_hit(list, &anchors));
            }
        }
    }
    if let Some(window) = time.filter(|_| !hits.is_empty()) {
        notice_item(&mut hits, &put)["window"] = json!(format!("{}: {} to {}", window.words, window.first, window.last));
    }
    let small_notice = asked.get().and_then(|lane| lane.as_ref().err().cloned());
    // 35 §1 step 5: with the note lane, one notice says meaning search was not used; the passage lane's has its reason
    let lane_notice = passage.filter(|o| o.mode == "on" && !(note_lane && small_notice.is_some())).and_then(|o| o.reason).map(|r| format!("meaning search over passages was not used: {r}"));
    let notices: Vec<String> = [small_notice, lane_notice, unranked].into_iter().flatten().collect();
    if !notices.is_empty() {
        notice_item(&mut hits, &put)["notice"] = json!(notices.join("; "));
    }
    Ok((hits, put))
}

/// The lanes line of librarian_status (30 §6): the search lanes that are on, the router's mode, the scopes.
pub fn lanes_line(state: &Path) -> String {
    let sw = crate::switches::Switches::load(state);
    let mut on: Vec<String> = vec!["words".into()];
    // 35 §4: the note lane needs the passage lane's query vector
    match (sw.on("note_lane"), sw.mode("search_lane")) {
        (false, _) => on.push("meaning".into()),
        (true, "off") => {}
        (true, _) => on.push("meaning from the store".into()),
    }
    if sw.mode("search_lane") == "on" {
        // 32 §6, 33 §5: documents and picture text are found inside the passage lane
        let inside = [("documents", sw.on("documents")), ("picture text", crate::picture_text::threshold(&sw).is_some())];
        let inside: Vec<&str> = inside.into_iter().filter(|(_, on)| *on).map(|(name, _)| name).collect();
        on.push(match inside.split_last() {
            None => "passages".into(),
            Some((one, [])) => format!("passages with {one}"),
            Some((last, others)) => format!("passages with {} and {last}", others.join(", ")),
        });
        if sw.on("search_keys") {
            on.push("keys".into()); // 27 §5: a lane of their own
        }
        if sw.mode("time_search") != "off" {
            on.push("time".into()); // 39 §3: used when a question names a time
        }
    }
    if sw.mode("router") == "all" {
        on.push("phrase".into());
    }
    let code = if sw.on("code_memory") { ", code" } else { "" };
    format!("{}; router {}; scopes chats, media, archive{code}", on.join(", "), sw.mode("router"))
}

/// The excerpt of a hit with anchors (22 §2 step 6): from its best passage, what was said only.
pub fn passage_excerpt(text: &str, rel: &str, anchor: &str, query: &str) -> String {
    anchored_excerpt(text, text, rel, anchor, query)
}

/// passage_excerpt with the anchor looked up in the note whole (`raw`), where it was numbered: leaving an archived
/// exchange out renumbers repeated turns. With no such passage, the excerpt reads `seen`, the note as searched (29 §1).
pub fn anchored_excerpt(raw: &str, seen: &str, rel: &str, anchor: &str, query: &str) -> String {
    let passages = crate::passages::split(rel, raw, crate::night_embed::MAX_CHARS);
    let Some(p) = passages.iter().find(|p| p.anchor == anchor) else { return excerpt(seen, rel, query) };
    said_line(&p.text, query)
}

/// The first line of a passage that holds the query, ignoring case, else its first 200 characters.
fn said_line(passage: &str, query: &str) -> String {
    let ql = query.to_lowercase();
    match split_lines(passage).into_iter().find(|l| !ql.is_empty() && l.to_lowercase().contains(&ql)) {
        Some(l) => strip(l).to_string(),
        None => passage.chars().take(200).collect(),
    }
}

// ------------------------------------------------------------- scan tools

/// query_notes (02 §5.17).
pub fn query_notes(v: &Vault, project: Option<&str>, tags: Option<&[String]>, folder: Option<&str>, limit: i64) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    let tags = tags.filter(|t| !t.is_empty());
    for (abs, rel) in walk(v, folder)? {
        let meta = parse(&crate::note_cache::reuse(&v.root, &abs, &rel).map_or_else(|| read_lenient(&abs), Ok)?)?;
        if let Some(p) = project {
            let have = get(&meta, "project").map(display).unwrap_or_default();
            if casefold(&have) != casefold(p) {
                continue;
            }
        }
        if let Some(t) = tags
            && !tags_match(&meta, t)
        {
            continue;
        }
        if project.is_none() && tags.is_none() && meta.is_empty() {
            continue;
        }
        out.push(json!({"path": rel, "frontmatter": map_safe(&meta)}));
        if out.len() as i64 >= limit {
            break;
        }
    }
    Ok(out)
}

static WIKILINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]|#]+)").expect("static regex"));

/// get_backlinks (02 §5.18).
pub fn backlinks(v: &Vault, path: &str) -> Result<Vec<String>> {
    let target = v.resolve(path)?;
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name.as_str(),
    };
    let want = casefold(stem);
    let mut out = Vec::new();
    for (abs, rel) in walk(v, None)? {
        if abs == target {
            continue;
        }
        let text = crate::note_cache::reuse(&v.root, &abs, &rel).map_or_else(|| read_lenient(&abs), Ok)?;
        let hit = WIKILINK.captures_iter(&text).any(|c| casefold(strip(&c[1]).rsplit('/').next().unwrap_or("")) == want);
        if hit {
            out.push(rel);
        }
    }
    Ok(out)
}

/// list_recent (02 §5.19).
pub fn list_recent(v: &Vault, n: i64) -> Result<Vec<Value>> {
    let mut items = Vec::new();
    for (abs, rel) in walk(v, None)? {
        let m = fs::metadata(&abs).and_then(|m| m.modified()).map_err(|e| Error::io(&e, &abs))?;
        let secs = match m.duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_secs_f64(),
            Err(e) => -e.duration().as_secs_f64(),
        };
        items.push((secs, rel));
    }
    items.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| b.1.cmp(&a.1)));
    Ok(slice(items, n)
        .into_iter()
        .map(|(secs, rel)| {
            // chrono's default for a time it could not hold was 1970-01-01 00:00, not jiff's year 0
            let t = jiff::Timestamp::from_second(secs.floor() as i64)
                .map_or(jiff::civil::datetime(1970, 1, 1, 0, 0, 0, 0), |d| d.to_zoned_datetime(jiff::tz::TimeZone::system()).datetime());
            json!({"path": rel, "modified": minute_stamp(&t)})
        })
        .collect())
}
