//! Housekeeping on the Google model (34): the passage store read for note and entity vectors. Reads only.
use crate::consolidate::Ent;
use crate::night_embed::MAX_CHARS;
use crate::store;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

/// The share of counted files that must have a vector before a job may use the new space (34 §3).
pub const COVERAGE_FLOOR: f64 = 0.90;

/// Each note's row vectors, in `seq` order, by vault-relative path.
pub type Rows = HashMap<String, Vec<Vec<f32>>>;

/// Which stored vector stands for a file (34 §2, §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    First,
    Mean,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::First => "first",
            Shape::Mean => "mean",
        }
    }
}

/// The files asked for, with their vectors and how the others fell short (34 §3).
#[derive(Debug, Default)]
pub struct Vectors {
    pub vectors: HashMap<String, Vec<f64>>,
    pub stale: usize,
    pub incomplete: usize,
    pub without_rows: usize,
    pub outside: usize,
    /// the one length of the read (34 §2), once a vector of the model was met
    pub dim: Option<usize>,
}

impl Vectors {
    /// (covered, counted): the files with a vector, of the files asked for that the night would embed.
    pub fn coverage(&self) -> (usize, usize) {
        let covered = self.vectors.len();
        (covered, covered + self.stale + self.incomplete + self.without_rows)
    }

    /// At least `COVERAGE_FLOOR` of a count above 0.
    pub fn covered_enough(&self) -> bool {
        let (covered, counted) = self.coverage();
        counted > 0 && covered as f64 >= COVERAGE_FLOOR * counted as f64
    }
}

/// The length and modification time of `passages.db`.
type Stat = (u64, Option<std::time::SystemTime>);

fn stat(file: &Path) -> Result<Stat, String> {
    let m = std::fs::metadata(file).map_err(|e| format!("the passage store cannot be read: {e}"))?;
    Ok((m.len(), m.modified().ok()))
}

/// After the last row of an immutable read, which takes no lock: a writer came when the file's length or time
/// differ, and the read is void (34 §2).
// shortcut: a change of the same length within one tick of the file's clock goes unseen, upgrade to a lock shared with the night's writers if that ever matters
fn unchanged(state: &Path, before: Option<Stat>) -> Result<(), String> {
    match before {
        Some(b) if stat(&state.join(store::FILE))? != b => Err("the passage store cannot be read: it changed during the read".into()),
        _ => Ok(()),
    }
}

/// The store opened read-only; None when there is none. Never makes or changes a file. An immutable open comes
/// with what the file was before it, for `unchanged`.
fn open(state: &Path) -> Result<Option<(Connection, Option<Stat>)>, String> {
    let file = state.join(store::FILE);
    crate::config::refuse_live(&file).map_err(|e| e.msg)?;
    if !file.is_file() {
        return Ok(None);
    }
    let bad = |e: rusqlite::Error| format!("the passage store cannot be read: {e}");
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    // read before the -wal is looked for: a writer that comes at any time after it is seen
    let before = stat(&file)?;
    let mut wal = file.clone().into_os_string();
    wal.push("-wal");
    let plain = Path::new(&wal).exists();
    let db = if plain {
        Connection::open_with_flags(&file, flags)
    } else {
        // no writer holds it: a plain read-only open would still leave -wal and -shm files in the state folder
        Connection::open_with_flags(format!("file:{}?immutable=1", uri_path(&file)), flags | OpenFlags::SQLITE_OPEN_URI)
    }
    .map_err(bad)?;
    db.busy_timeout(Duration::from_secs(2)).map_err(bad)?;
    Ok(Some((db, (!plain).then_some(before))))
}

/// A path as the path of an SQLite URI: every byte but the plain ones percent-encoded.
fn uri_path(file: &Path) -> String {
    file.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The model id of the store's stamp (34 §2); None with no store or no stamp.
pub fn store_model(state: &Path) -> Result<Option<String>, String> {
    Ok(store_state(state)?.and_then(|(_, model)| model))
}

/// None with no store; else whether it holds any vector, and the model id of its stamp (34 §2, §6).
pub fn store_state(state: &Path) -> Result<Option<(bool, Option<String>)>, String> {
    let Some((db, before)) = open(state)? else { return Ok(None) };
    let bad = |e: rusqlite::Error| format!("the passage store cannot be read: {e}");
    let stamp: Option<String> = db.query_row("SELECT value FROM meta WHERE key = 'stamp'", [], |r| r.get(0)).optional().map_err(bad)?;
    let any: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM vectors)", [], |r| r.get(0)).map_err(bad)?;
    unchanged(state, before)?;
    // {model}|{MAX_CHARS}|{rules}: the model id is what stands before the last two bars
    Ok(Some((any, stamp.and_then(|s| s.rsplitn(3, '|').nth(2).map(String::from)))))
}

/// One file's rows as they stream past.
struct Note {
    path: String,
    note_hash: String,
    sum: Vec<f64>,
    rows: usize,
    whole: bool,
    /// every row's vector, kept only for `note_rows`
    all: Vec<Vec<f32>>,
}

/// note_vectors(root, state, model, paths, shape) (34 §2, §3): vault-relative paths with `.md`.
pub fn note_vectors(root: &Path, state: &Path, model: &str, paths: &[String], shape: Shape) -> Result<Vectors, String> {
    note_vectors_at(root, state, model, paths, shape, None)
}

/// note_vectors with the length already fixed by an earlier read of the same comparison (34 §7.1).
pub fn note_vectors_at(root: &Path, state: &Path, model: &str, paths: &[String], shape: Shape, dim: Option<usize>) -> Result<Vectors, String> {
    read(root, state, model, paths, shape, false, dim).map(|(out, _)| out)
}

/// Each note's rows (34 §2's rules for a note's vector), kept apart for the harness's experiments; `vectors` is the mean.
pub fn note_rows(root: &Path, state: &Path, model: &str, paths: &[String]) -> Result<(Vectors, Rows), String> {
    read(root, state, model, paths, Shape::Mean, true, None)
}

fn read(root: &Path, state: &Path, model: &str, paths: &[String], shape: Shape, keep: bool, mut dim: Option<usize>) -> Result<(Vectors, Rows), String> {
    let mut kept = HashMap::new();
    let want: HashSet<&str> = paths.iter().map(String::as_str).collect();
    let mut out = Vectors::default();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some((db, before)) = open(state)? {
        let bad = |e: rusqlite::Error| format!("the passage store cannot be read: {e}");
        let mut st = db
            .prepare("SELECT p.path, p.note_hash, v.model, v.vector FROM passages p LEFT JOIN vectors v ON v.hash = p.hash WHERE p.kind <> 'picture_text' ORDER BY p.path, p.seq")
            .map_err(bad)?;
        let mut rows = st.query([]).map_err(bad)?;
        let mut cur: Option<Note> = None;
        while let Some(r) = rows.next().map_err(bad)? {
            let path: &str = r.get_ref(0).and_then(|v| v.as_str().map_err(Into::into)).map_err(bad)?;
            if !want.contains(path) {
                continue;
            }
            if cur.as_ref().is_none_or(|n| n.path != path) {
                finish(root, cur.take(), shape, &mut out, &mut kept);
                seen.insert(path.to_string());
                cur = Some(Note { path: path.to_string(), note_hash: r.get(1).map_err(bad)?, sum: vec![], rows: 0, whole: true, all: vec![] });
            }
            let note = cur.as_mut().expect("set above");
            let vector: Option<Vec<f64>> = match (r.get::<_, Option<String>>(2).map_err(bad)?, r.get::<_, Option<Vec<u8>>>(3).map_err(bad)?) {
                (Some(m), Some(blob)) if m == model => Some(blob.as_chunks::<4>().0.iter().map(|c| f64::from(f32::from_le_bytes(*c))).collect()),
                _ => None,
            };
            // one length for every vector of a comparison: cosine would zip two lengths without a word
            let vector = vector.filter(|v| !v.is_empty() && *dim.get_or_insert(v.len()) == v.len());
            match vector {
                Some(v) if note.whole => {
                    if keep {
                        note.all.push(v.iter().map(|x| *x as f32).collect());
                    }
                    if note.rows == 0 {
                        note.sum = v;
                    } else if shape == Shape::Mean {
                        note.sum.iter_mut().zip(&v).for_each(|(s, x)| *s += x);
                    }
                    note.rows += 1;
                }
                _ => note.whole = false,
            }
        }
        unchanged(state, before)?;
        finish(root, cur, shape, &mut out, &mut kept);
    }
    out.dim = dim;
    for path in paths.iter().filter(|p| !seen.contains(p.as_str())) {
        match std::fs::read(root.join(path)) {
            Ok(bytes) => {
                let text = crate::text::normalize_newlines(&crate::text::decode_lenient(&bytes));
                // the night gives no row to a kind it does not embed or to a note with no passage
                if crate::passages::split(path, &text, MAX_CHARS).is_empty() { out.outside += 1 } else { out.without_rows += 1 }
            }
            Err(_) => out.without_rows += 1,
        }
    }
    Ok((out, kept))
}

/// A file's last row went past: its vector, or why it has none.
fn finish(root: &Path, note: Option<Note>, shape: Shape, out: &mut Vectors, kept: &mut Rows) {
    let Some(mut n) = note else { return };
    if !n.whole {
        out.incomplete += 1;
    } else if crate::lane::file_hash(&root.join(&n.path)).as_deref() != Some(n.note_hash.as_str()) {
        out.stale += 1;
    } else {
        if shape == Shape::Mean {
            n.sum.iter_mut().for_each(|s| *s /= n.rows as f64);
        }
        if !n.all.is_empty() {
            kept.insert(n.path.clone(), n.all);
        }
        out.vectors.insert(n.path, n.sum);
    }
}

/// entity_vectors(root, state, model, ents, shape) (34 §4): keyed by entity path, without `.md`.
pub fn entity_vectors(root: &Path, state: &Path, model: &str, ents: &[Ent], shape: Shape) -> Result<Vectors, String> {
    let paths: Vec<String> = ents.iter().map(|e| format!("{}.md", e.path)).collect();
    let mut out = note_vectors(root, state, model, &paths, shape)?;
    out.vectors = out.vectors.into_iter().map(|(p, v)| (p.strip_suffix(".md").unwrap_or(&p).to_string(), v)).collect();
    Ok(out)
}
