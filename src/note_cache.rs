//! The per-note search cache (04 §9): a note's text, word counts and content hash, kept while its file is the same.
use crate::error::Result;
use indexmap::IndexSet;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The note text one process keeps; a note that does not fit is read each time, as without the cache.
pub const MAX_TEXT: usize = 64 << 20;
/// The vaults one process keeps notes of: a server has one, a test run has many.
const MAX_ROOTS: usize = 4;
/// The word list is counted each time it has doubled, never below this many words.
const MIN_WORDS: usize = 50_000;
/// A run of the phrase that more listed words than this could complete narrows nothing.
const MAX_FITS: usize = 32;
/// Without a use for this long, everything kept is dropped: an idle server gives the memory back.
pub const IDLE: Duration = Duration::from_secs(15 * 60);
/// A note is kept only when its file was left alone for this long before it was read (04 §9 rule 3).
pub const SETTLED: Duration = Duration::from_secs(2);

/// A file's identity: modified time (ns), size, and on unix change time (ns), device and inode. Elsewhere those
/// are 0: enough for the fact ledger's memo (31 §2), not for a note (see `stamp`).
pub(crate) type Stamp = (u128, u64, i128, u64, u64);

pub(crate) fn stamp_of(m: &std::fs::Metadata) -> Option<Stamp> {
    let ns = m.modified().ok()?.duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // the change time moves with a permission change, which the modified time does not see
        Some((ns, m.len(), i128::from(m.ctime()) * 1_000_000_000 + i128::from(m.ctime_nsec()), m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    Some((ns, m.len(), 0, 0, 0))
}

/// The identity of a note the cache may answer for; None when it must be read as before (gone, or not downloaded: 24 §2).
fn stamp(abs: &Path) -> Option<Stamp> {
    // not unix: a note rewritten to the same size with its modified time put back would look the same, so none is kept
    if !cfg!(unix) {
        return None;
    }
    let link = std::fs::symlink_metadata(abs).ok()?;
    let target = if link.file_type().is_symlink() { std::fs::metadata(abs).ok()? } else { link.clone() };
    (!crate::guards::dataless_file(&link) && !crate::guards::dataless_file(&target)).then(|| stamp_of(&target)).flatten()
}

/// Was the file left alone for SETTLED before `now`? A file clock may tick only once a second or two, and a change
/// in the tick of the last one leaves every part of the stamp the same; a time ahead of the clock proves no age.
// shortcut: `now` is this machine's clock and the times are the volume's, so a share whose clock runs behind by
// more than SETTLED is trusted too early; and a volume with no real change time still hides a same-size rewrite
// with its modified time put back. Upgrade to a comparison of the text if either is met in use.
fn settled(st: &Stamp, now: SystemTime) -> bool {
    let now = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i128);
    now - (st.0 as i128).max(st.2) >= SETTLED.as_nanos() as i128
}

/// A note's token counts of 04 §4 step 2 (text and weighted title): (word number, count) by word number, and their sum.
struct Words {
    tf: Box<[(u32, u32)]>,
    len: usize,
}

/// One kept note. Never changed once made; its word counts are filled in under the cache lock only.
pub struct Note {
    stamp: Stamp,
    text: String,
    words: OnceLock<Words>,
    hash: OnceLock<String>,
}

impl Note {
    /// content_hash of the text (04 §5), worked out once.
    pub fn hash(&self) -> &str {
        self.hash.get_or_init(|| crate::search::content_hash(&self.text))
    }

    /// dl of 04 §4: the note's token count; 0 before its words are counted.
    pub fn tokens(&self) -> usize {
        self.words.get().map_or(0, |w| w.len)
    }

    /// tf of 04 §4 for a listed word.
    pub fn count(&self, word: u32) -> usize {
        let Some(w) = self.words.get() else { return 0 };
        w.tf.binary_search_by_key(&word, |(id, _)| *id).map_or(0, |i| w.tf[i].1 as usize)
    }

    /// (slot, tf) of each of `listed` (word number, slot; by number) the note has: the shorter list is walked and the
    /// other searched, so the work never grows with the corpus times the query (04 §4).
    pub fn counts_of(&self, listed: &[(u32, usize)]) -> Vec<(usize, usize)> {
        let Some(w) = self.words.get() else { return vec![] };
        if w.tf.len() < listed.len() {
            w.tf.iter().filter_map(|(id, n)| listed.binary_search_by_key(id, |(word, _)| *word).ok().map(|i| (listed[i].1, *n as usize))).collect()
        } else {
            listed.iter().filter_map(|(id, slot)| w.tf.binary_search_by_key(id, |(word, _)| *word).ok().map(|i| (*slot, w.tf[i].1 as usize))).collect()
        }
    }
}

#[derive(Default)]
struct Cache {
    roots: HashMap<PathBuf, HashMap<String, Arc<Note>>>,
    /// Every word of a kept note; a word's number is its place here.
    words: IndexSet<Box<str>>,
    bytes: usize,
    /// The word list's size when its words in use were last counted.
    counted: usize,
    /// The last use of the cache (a note kept, taken or counted), and whether a thread is waiting to drop it when idle.
    used: Option<Instant>,
    watched: bool,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);

fn lock() -> MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The token counts of one note, its new words added to the list.
fn count_words(rel: &str, text: &str, list: &mut IndexSet<Box<str>>) -> Words {
    let mut counts: HashMap<u32, u32> = HashMap::new();
    for (part, weight) in [(text, 1), (crate::search::stem_of(rel), crate::search::TITLE_WEIGHT as u32)] {
        for token in crate::search::tokens(&part.to_lowercase()) {
            let id = list.get_index_of(token).unwrap_or_else(|| list.insert_full(token.into()).0);
            *counts.entry(id as u32).or_insert(0) += weight;
        }
    }
    let mut tf: Vec<(u32, u32)> = counts.into_iter().collect();
    tf.sort_unstable();
    Words { len: tf.iter().map(|(_, n)| *n as usize).sum(), tf: tf.into() }
}

impl Cache {
    /// Drops everything kept; the idle watch goes on.
    fn clear(&mut self) {
        *self = Cache { used: self.used, watched: self.watched, ..Cache::default() };
    }

    /// Notes that the cache was used now; the first use starts the thread that drops it when idle.
    fn touch(&mut self) {
        self.touch_within(IDLE / 15, IDLE);
    }

    /// touch with the watch's times: how often it looks, and how long without a use is idle.
    fn touch_within(&mut self, period: Duration, idle: Duration) {
        self.used = Some(Instant::now());
        if std::mem::replace(&mut self.watched, true) {
            return;
        }
        self.watched = std::thread::Builder::new().name("note-cache-idle".into()).spawn(move || watch(period, idle)).is_ok();
    }

    /// Drops everything kept when the cache was not used for `idle` (04 §9 rule 6), and says whether it did.
    fn drop_idle(&mut self, idle: Duration) -> bool {
        let idle = self.used.is_none_or(|t| t.elapsed() >= idle);
        if idle {
            self.clear();
        }
        idle
    }

    fn put(&mut self, root: &Path, rel: &str, stamp: Stamp, text: &str) {
        self.touch();
        if !self.roots.contains_key(root) && self.roots.len() >= MAX_ROOTS {
            self.clear();
        }
        let notes = self.roots.entry(root.to_path_buf()).or_default();
        if let Some(old) = notes.remove(rel) {
            self.bytes -= old.text.len();
        }
        if self.bytes + text.len() <= MAX_TEXT {
            self.bytes += text.len();
            notes.insert(rel.to_string(), Arc::new(Note { stamp, text: text.to_string(), words: OnceLock::new(), hash: OnceLock::new() }));
        }
    }

    /// The kept note of a file with this identity; taking it is a use of the cache (rule 6).
    fn take(&mut self, root: &Path, rel: &str, stamp: &Stamp) -> Option<Arc<Note>> {
        let note = self.roots.get(root)?.get(rel).filter(|n| n.stamp == *stamp).cloned()?;
        self.touch();
        Some(note)
    }

    /// The kept note of each (rel, text), where the cache holds this very text.
    fn held(&self, root: &Path, corpus: &[(String, String)]) -> Vec<Option<Arc<Note>>> {
        let Some(notes) = self.roots.get(root) else { return vec![None; corpus.len()] };
        corpus.iter().map(|(rel, text)| notes.get(rel).filter(|n| n.text == *text).cloned()).collect()
    }

    /// Bounds the word list (04 §9): counted each time it has doubled; with under half its words in use, all is dropped.
    fn trim(&mut self, min: usize) {
        if self.words.len() < min.max(2 * self.counted) {
            return;
        }
        let mut used = vec![false; self.words.len()];
        for w in self.roots.values().flat_map(|notes| notes.values()).filter_map(|n| n.words.get()) {
            w.tf.iter().for_each(|(id, _)| used[*id as usize] = true);
        }
        if 2 * used.iter().filter(|u| **u).count() < self.words.len() {
            self.clear();
        } else {
            self.counted = self.words.len();
        }
    }

    /// Per run of `a-z0-9` in a lowercased phrase: the listed words a line holding the phrase must have one of.
    fn fits(&self, phrase: &str) -> Vec<Vec<u32>> {
        let bytes = phrase.as_bytes();
        let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        let (mut out, mut i) = (vec![], 0);
        while i < bytes.len() {
            let start = i;
            while i < bytes.len() && word(bytes[i]) {
                i += 1;
            }
            if i == start {
                i += 1;
                continue;
            }
            // a run inside the phrase is a whole token of the line; at an edge it may be part of a longer one
            let (run, open, close) = (&phrase[start..i], start == 0, i == bytes.len());
            let ids: Vec<u32> = match (open, close) {
                (false, false) => self.words.get_index_of(run).map(|id| id as u32).into_iter().collect(),
                _ => {
                    let fit = |w: &str| match (open, close) {
                        (true, true) => w.contains(run),
                        (true, false) => w.ends_with(run),
                        _ => w.starts_with(run),
                    };
                    self.words.iter().enumerate().filter(|(_, w)| fit(w)).map(|(id, _)| id as u32).take(MAX_FITS + 1).collect()
                }
            };
            if ids.len() <= MAX_FITS {
                out.push(ids);
            }
        }
        out
    }
}

/// A walked note's text: the kept one while its file is the same, else `read` (the read of today: its error, its skip), then kept.
pub fn read(root: &Path, abs: &Path, rel: &str, read: impl FnOnce(&Path) -> Result<Option<String>>) -> Result<Option<String>> {
    read_at(SystemTime::now(), root, abs, rel, read)
}

/// read at a moment taken before the file is looked at. A note whose file changed is read as without the cache;
/// what was kept for it stays, never given out, until a read finds the file settled and replaces it (rule 3).
fn read_at(now: SystemTime, root: &Path, abs: &Path, rel: &str, read: impl FnOnce(&Path) -> Result<Option<String>>) -> Result<Option<String>> {
    let Some(st) = stamp(abs) else { return read(abs) };
    let kept = lock().take(root, rel, &st);
    if let Some(n) = kept {
        return Ok(Some(n.text.clone()));
    }
    // stamped before the read: a write in between only costs one more read later
    let text = read(abs)?;
    if let Some(t) = text.as_ref().filter(|_| settled(&st, now)) {
        lock().put(root, rel, st, t);
    }
    Ok(text)
}

/// A walked note's kept text for a tool that only reads (04 §9 rule 7): None when this call does not use the
/// cache, or the note is not kept, or its file changed. Keeps nothing.
pub fn reuse(root: &Path, abs: &Path, rel: &str) -> Option<String> {
    if !crate::switches::call_on("search_cache") {
        return None;
    }
    let st = stamp(abs)?; // looked at before the lock is taken: no file is asked about while searches wait
    let kept = lock().take(root, rel, &st)?;
    Some(kept.text.clone())
}

/// Drops everything kept when the cache was not used for `idle` (04 §9 rule 6).
pub fn drop_idle(idle: Duration) {
    lock().drop_idle(idle);
}

/// The idle watch of the process's cache: looks every `period` and ends once it has dropped what was idle; the
/// next use starts another.
fn watch(period: Duration, idle: Duration) {
    loop {
        std::thread::sleep(period);
        let mut c = lock();
        if c.drop_idle(idle) {
            c.watched = false;
            return;
        }
    }
}

/// After a walk of the whole vault: the notes that were not walked are dropped (04 §9).
pub fn keep(root: &Path, walked: &[String]) {
    let mut guard = lock();
    let c = &mut *guard;
    let Some(notes) = c.roots.get_mut(root) else { return };
    let seen: HashSet<&str> = walked.iter().map(String::as_str).collect();
    let before = notes.len();
    notes.retain(|rel, _| seen.contains(rel.as_str()));
    if notes.len() != before {
        c.bytes = c.roots.values().flat_map(|notes| notes.values()).map(|n| n.text.len()).sum();
    }
    c.trim(MIN_WORDS);
}

/// The kept note of each (rel, text), where the cache holds this very text (compared byte for byte).
pub fn held(root: &Path, corpus: &[(String, String)]) -> Vec<Option<Arc<Note>>> {
    lock().held(root, corpus)
}

/// For rank (04 §4): each document's kept note with its words counted, and the word number of each of the query's tokens.
pub fn counted(root: &Path, corpus: &[(String, String)], query: &[&str]) -> (Vec<Option<Arc<Note>>>, Vec<Option<u32>>) {
    let mut guard = lock();
    let c = &mut *guard;
    c.touch();
    let held = c.held(root, corpus);
    for ((rel, _), note) in corpus.iter().zip(&held) {
        if let Some(n) = note {
            n.words.get_or_init(|| count_words(rel, &n.text, &mut c.words));
        }
    }
    // numbers and notes come from one hold of the lock: a list that starts over later cannot mix with them
    let ids = query.iter().map(|t| c.words.get_index_of(*t).map(|id| id as u32)).collect();
    (held, ids)
}

/// For the phrase lane: false only where no line of a document can hold the lowercased phrase, going by its words.
pub fn may_hold(root: &Path, corpus: &[(String, String)], phrase: &str) -> Vec<bool> {
    // decided in one hold of the lock: words another search counts and lists meanwhile are not among `fits`
    let c = lock();
    let fits = c.fits(phrase);
    let has = |w: &Words, ids: &[u32]| ids.iter().any(|id| w.tf.binary_search_by_key(id, |(word, _)| *word).is_ok());
    c.held(root, corpus).iter().map(|n| n.as_ref().and_then(|n| n.words.get()).is_none_or(|w| fits.iter().all(|ids| has(w, ids)))).collect()
}

/// What is kept now: (notes, bytes of text, listed words, word counts).
pub fn size() -> (usize, usize, usize, usize) {
    let c = lock();
    let notes = || c.roots.values().flat_map(|notes| notes.values());
    (notes().count(), c.bytes, c.words.len(), notes().filter_map(|n| n.words.get()).map(|w| w.tf.len()).sum())
}

/// Has a search of this process kept notes of this vault?
pub fn warm(root: &Path) -> bool {
    lock().roots.get(root).is_some_and(|notes| !notes.is_empty())
}

/// Is this note of this vault kept?
pub fn holds(root: &Path, rel: &str) -> bool {
    lock().roots.get(root).is_some_and(|notes| notes.contains_key(rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(c: &mut Cache, rel: &str, text: &str) {
        c.put(Path::new("/v"), rel, (0, 0, 0, 0, 0), text);
        let n = c.roots[Path::new("/v")][rel].clone();
        n.words.get_or_init(|| count_words(rel, text, &mut c.words));
    }

    #[test]
    fn counts_text_and_weighted_title() {
        let mut c = Cache::default();
        note(&mut c, "Dir/Grid Plan.md", "The grid, the GRID!");
        let n = &c.roots[Path::new("/v")]["Dir/Grid Plan.md"];
        let id = |w: &str| c.words.get_index_of(w).unwrap() as u32;
        assert_eq!((n.count(id("grid")), n.count(id("the")), n.count(id("plan")), n.tokens()), (5, 2, 3, 10));
    }

    #[test]
    fn word_list_starts_over_when_half_is_unused() {
        let mut c = Cache::default();
        note(&mut c, "a.md", "one two three four five six");
        note(&mut c, "b.md", "seven");
        c.trim(0);
        assert_eq!((c.counted, c.words.len()), (9, 9));
        c.put(Path::new("/v"), "a.md", (1, 0, 0, 0, 0), "one");
        c.trim(0); // not doubled since the last count: left alone
        assert_eq!(c.words.len(), 9);
        c.counted = 4;
        c.trim(0); // 9 listed, 2 in use
        assert!(c.words.is_empty() && c.roots.is_empty() && c.bytes == 0);
    }

    #[test]
    fn a_fifth_vault_drops_the_others_and_the_text_cap_holds() {
        let mut c = Cache::default();
        for root in ["/1", "/2", "/3", "/4", "/5"] {
            c.put(Path::new(root), "n.md", (0, 0, 0, 0, 0), "text");
        }
        assert_eq!((c.roots.len(), c.bytes), (1, 4));
        c.bytes = MAX_TEXT;
        c.put(Path::new("/5"), "big.md", (0, 0, 0, 0, 0), "x");
        assert!(!c.roots[Path::new("/5")].contains_key("big.md"));
    }

    #[test]
    fn a_file_is_settled_when_both_its_times_are_old_enough() {
        let at = |secs: u64| UNIX_EPOCH + Duration::from_secs(secs);
        let ns = |secs: u64| u128::from(secs) * 1_000_000_000;
        let stamp = |modified: u64, changed: u64| (ns(modified), 9, ns(changed) as i128, 1, 1);
        assert!(settled(&stamp(100, 100), at(102)) && settled(&stamp(5, 100), at(200)));
        assert!(!settled(&stamp(100, 100), at(101)), "changed a second ago");
        assert!(!settled(&stamp(5, 100), at(101)), "an old modified time put back a second ago");
        assert!(!settled(&stamp(500, 100), at(200)), "a modified time ahead of the clock");
        assert!(!settled(&(ns(102) - 1, 9, 0, 0, 0), at(103)) && settled(&(ns(100), 9, 0, 0, 0), at(102)), "no change time: the modified time alone");
    }

    #[test]
    fn clearing_keeps_the_idle_watch() {
        let mut c = Cache { watched: true, used: Some(Instant::now()), ..Cache::default() };
        note(&mut c, "a.md", "one");
        c.clear();
        assert!(c.watched && c.used.is_some() && c.roots.is_empty() && c.words.is_empty());
    }

    /// The tests on the process's own cache take turns.
    static ONE: Mutex<()> = Mutex::new(());

    /// Looks at the process's cache every few milliseconds until `done`, for 10 seconds at most.
    fn until(done: impl Fn(&Cache) -> bool) -> bool {
        let clock = Instant::now();
        while !done(&lock()) {
            if clock.elapsed() > Duration::from_secs(10) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }

    #[test]
    fn the_idle_watch_drops_what_is_kept_ends_and_starts_again() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        *lock() = Cache::default();
        let mut c = Cache { used: Some(Instant::now()), ..Cache::default() };
        assert!(!c.drop_idle(Duration::from_secs(3600)) && c.drop_idle(Duration::ZERO), "idle is no use for that long");
        let (period, idle) = (Duration::from_millis(2), Duration::from_millis(40));
        let keep = || lock().roots.entry("/idle".into()).or_default().insert("a.md".into(), Arc::new(Note { stamp: (0, 0, 0, 0, 0), text: "one".into(), words: OnceLock::new(), hash: OnceLock::new() }));
        for round in ["the first use", "the next use"] {
            keep();
            lock().touch_within(period, idle);
            assert!(until(|c| c.roots.is_empty() && !c.watched), "{round}: its watch drops what is kept and ends");
            // ended, not only flagged: with no use since, a watch still running would drop this note
            keep();
            std::thread::sleep(3 * idle);
            assert!(holds(Path::new("/idle"), "a.md"), "{round}: no watch is left running");
        }
        *lock() = Cache::default();
    }

    #[cfg(unix)]
    #[test]
    fn a_kept_note_that_is_taken_counts_as_use() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        *lock() = Cache { watched: true, ..Cache::default() }; // no watch is started here
        let (d, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (root, abs) = (d.path(), d.path().join("a.md"));
        std::fs::write(&abs, "one").unwrap();
        lock().put(root, "a.md", stamp(&abs).unwrap(), "one");
        std::fs::write(state.path().join("switches.json"), r#"{"search_cache": "on"}"#).unwrap();
        crate::switches::refresh_call(state.path());
        let walked = || read(root, &abs, "a.md", |_| Ok(None)).unwrap();
        for (tool, take) in [("a search", &walked as &dyn Fn() -> Option<String>), ("a tool that only reads", &|| reuse(root, &abs, "a.md"))] {
            lock().used = None;
            assert_eq!(take().as_deref(), Some("one"), "{tool} takes the kept note");
            assert!(lock().used.is_some(), "{tool} that took a kept note used the cache");
        }
        // a note the cache does not answer for is no use of it
        lock().used = None;
        std::fs::write(&abs, "three").unwrap();
        assert!(walked().is_none() && reuse(root, &abs, "a.md").is_none() && lock().used.is_none());
        crate::switches::refresh_call(root); // no switch file there: off again
        *lock() = Cache::default();
    }

    #[cfg(unix)]
    #[test]
    fn a_changed_note_stays_kept_as_it_was_until_its_file_is_settled() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        *lock() = Cache { watched: true, ..Cache::default() }; // no watch is started here
        let d = tempfile::tempdir().unwrap();
        let (root, abs) = (d.path(), d.path().join("a.md"));
        // the moment of each read is given, counted from the file's own times: no wait, and no clock is asked
        let after = |secs: u64| {
            let st = stamp(&abs).unwrap();
            UNIX_EPOCH + Duration::from_nanos((st.0 as i128).max(st.2) as u64) + Duration::from_secs(secs)
        };
        let walked = |now| read_at(now, root, &abs, "a.md", |file| Ok(std::fs::read_to_string(file).ok())).unwrap().unwrap();
        let given = |now| read_at(now, root, &abs, "a.md", |_| Ok(None)).unwrap();
        let kept = || lock().roots.get(root).and_then(|notes| notes.get("a.md")).map(|n| n.text.clone());
        std::fs::write(&abs, "one").unwrap();
        assert_eq!((walked(after(1)), kept()), ("one".into(), None), "read a second after its change: not kept");
        assert_eq!((walked(after(2)), kept()), ("one".into(), Some("one".into())), "left alone for 2 seconds: kept");
        assert_eq!(given(after(0)).as_deref(), Some("one"), "and given out while its file is the same");
        std::fs::write(&abs, "three").unwrap();
        assert_eq!((walked(after(1)), kept()), ("three".into(), Some("one".into())), "changed a second ago: read as without the cache, the old text stays kept");
        assert_eq!((given(after(1)), given(after(9))), (None, None), "and is never given out");
        assert_eq!((walked(after(2)), kept(), lock().bytes), ("three".into(), Some("three".into()), 5), "settled: what is kept is replaced");
        assert_eq!(given(after(0)).as_deref(), Some("three"));
        *lock() = Cache::default();
    }

    #[test]
    fn phrase_runs_name_the_words_a_line_must_have() {
        let mut c = Cache::default();
        note(&mut c, "a.md", "postgres postgresql replica");
        let id = |w: &str| c.words.get_index_of(w).unwrap() as u32;
        let none: Vec<u32> = vec![];
        assert_eq!(c.fits("gres"), [vec![id("postgres"), id("postgresql")]]);
        assert_eq!(c.fits("the postgres replica"), [none.clone(), vec![id("postgres")], vec![id("replica")]]);
        assert_eq!(c.fits("café!"), [none]);
        assert!(c.fits("日本").is_empty());
    }
}
