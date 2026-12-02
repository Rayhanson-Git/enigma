//! The passage store (19 §1): which windows a file has, and one vector per window hash. Derived data.
use crate::error::{Error, Kind, Result};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const FILE: &str = "passages.db";

/// One passage of a note or one window of a media file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub anchor: String,
    pub kind: String,
    pub date: Option<String>,
    pub hash: String,
}

pub struct Store {
    db: Connection,
    file: PathBuf,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a file read in pieces: model files and media are too large to hold whole.
pub fn file_sha256(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let (mut file, mut hash, mut buf) = (std::fs::File::open(path)?, Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => hash.update(&buf[..n]),
        }
    }
}

/// window_hash(model, text) (19 §1).
pub fn window_hash(model: &str, text: &str) -> String {
    sha256_hex(format!("{model}\n{text}").as_bytes())
}

/// The hash of a search key (27 §5): the window hash of `key: {text}`.
pub fn key_hash(model: &str, text: &str) -> String {
    window_hash(model, &format!("key: {text}"))
}

/// A claim row with its exchange's date: (path, anchor, text, date).
pub type Claim = (String, String, String, Option<String>);

/// Makes the file with mode 600 when it is not there; one that exists keeps its mode and its bytes.
fn owner_file(file: &Path) -> std::io::Result<()> {
    let mut open = std::fs::OpenOptions::new();
    open.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(file).map(drop)
}

// every statement names its columns: a newer build may have added some (19 §1)
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS passages (path TEXT NOT NULL, anchor TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL,
  date TEXT, note_hash TEXT NOT NULL, hash TEXT NOT NULL, PRIMARY KEY (path, anchor));
CREATE INDEX IF NOT EXISTS passages_hash ON passages (hash);
CREATE TABLE IF NOT EXISTS vectors (hash TEXT PRIMARY KEY, model TEXT NOT NULL, dim INTEGER NOT NULL, vector BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS keys (path TEXT NOT NULL, anchor TEXT NOT NULL, field TEXT NOT NULL, seq INTEGER NOT NULL, text TEXT NOT NULL,
  hash TEXT NOT NULL, PRIMARY KEY (path, anchor, field, seq));
CREATE TABLE IF NOT EXISTS document_text (path TEXT NOT NULL, anchor TEXT NOT NULL, text TEXT NOT NULL, cut INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (path, anchor));
CREATE TABLE IF NOT EXISTS picture_read (path TEXT PRIMARY KEY, note_hash TEXT NOT NULL, units INTEGER NOT NULL);";

/// A picture's text rows are a set of their own under its path (33 §3): what speaks of a file's rows leaves them out.
const OWN: &str = "kind <> 'picture_text'";
const TEXT: &str = "kind = 'picture_text'";

impl Store {
    pub fn open(state_dir: &Path) -> Result<Store> {
        let file = state_dir.join(FILE);
        crate::config::refuse_live(&file)?;
        // made owner-only before SQLite writes: its -wal and -shm files take the mode this file has when they are made
        owner_file(&file).map_err(|e| Error::io(&e, &file))?;
        // one made with the default mode by an earlier build is made owner-only too, before any text is written (32 §3)
        crate::config::owner_only(&file, 0o600).map_err(|e| Error::io(&e, &file))?;
        let store = Store { db: Connection::open(&file).map_err(|e| Error::new(Kind::IoError, format!("{e}: {}", file.display())))?, file };
        // WAL: a day server may read while the night writes. secure_delete: a removed document's text is overwritten (19 §1)
        store.run(|db| db.execute_batch(&format!("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA secure_delete=ON; {SCHEMA}")))?;
        for beside in ["-wal", "-shm"] {
            // one left by a build that made the store with the default mode, still held by a running server
            let mut name = store.file.clone().into_os_string();
            name.push(beside);
            match crate::config::owner_only(Path::new(&name), 0o600) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::io(&e, Path::new(&name))),
                _ => {}
            }
        }
        Ok(store)
    }

    fn run<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        f(&self.db).map_err(|e| self.fault(&e))
    }

    fn fault(&self, e: &rusqlite::Error) -> Error {
        Error::new(Kind::InvalidData, format!("passage store {}: {e} (it is derived data: delete the file to rebuild it)", self.file.display()))
    }

    /// The file's rows in order.
    pub fn rows(&self, path: &str) -> Result<Vec<Row>> {
        self.select(&format!("SELECT anchor, kind, date, hash FROM passages WHERE path = ?1 AND {OWN} ORDER BY seq"), path)
    }

    /// The file's rows whose window has no vector yet, in order.
    pub fn missing(&self, path: &str) -> Result<Vec<Row>> {
        self.select(&format!("SELECT anchor, kind, date, hash FROM passages WHERE path = ?1 AND {OWN} AND hash NOT IN (SELECT hash FROM vectors) ORDER BY seq"), path)
    }

    fn select(&self, sql: &str, path: &str) -> Result<Vec<Row>> {
        self.run(|db| {
            let mut q = db.prepare_cached(sql)?;
            q.query_map([path], |r| Ok(Row { anchor: r.get(0)?, kind: r.get(1)?, date: r.get(2)?, hash: r.get(3)? }))?.collect()
        })
    }

    pub fn note_hash(&self, path: &str) -> Result<Option<String>> {
        self.run(|db| db.query_row(&format!("SELECT note_hash FROM passages WHERE path = ?1 AND {OWN} LIMIT 1"), [path], |r| r.get(0)).optional())
    }

    /// The path of some other file whose rows were written from the same bytes (a moved media file).
    pub fn twin(&self, path: &str, note_hash: &str) -> Result<Option<String>> {
        self.run(|db| {
            db.query_row(&format!("SELECT path FROM passages WHERE note_hash = ?1 AND path <> ?2 AND {OWN} LIMIT 1"), [note_hash, path], |r| r.get(0)).optional()
        })
    }

    /// replace(path, note_hash, rows) (19 §1): the file's rows as a set, in one transaction.
    pub fn replace(&mut self, path: &str, note_hash: &str, rows: &[Row]) -> Result<()> {
        self.replace_document(path, note_hash, rows, &[], false)
    }

    /// replace_document(path, note_hash, rows, texts, cut) (19 §1): a document's rows and unit texts as one set.
    pub fn replace_document(&mut self, path: &str, note_hash: &str, rows: &[Row], texts: &[String], cut: bool) -> Result<()> {
        let done = (|| {
            let tx = self.db.transaction()?;
            tx.execute(&format!("DELETE FROM passages WHERE path = ?1 AND {OWN}"), [path])?;
            tx.execute(&format!("DELETE FROM document_text WHERE path = ?1 AND anchor NOT IN (SELECT anchor FROM passages WHERE path = ?1 AND {TEXT})"), [path])?;
            for (seq, r) in rows.iter().enumerate() {
                tx.execute(
                    "INSERT INTO passages (path, anchor, seq, kind, date, note_hash, hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![path, r.anchor, seq as i64, r.kind, r.date, note_hash, r.hash],
                )?;
            }
            for (r, text) in rows.iter().zip(texts) {
                tx.execute("INSERT INTO document_text (path, anchor, text, cut) VALUES (?1, ?2, ?3, ?4)", params![path, r.anchor, text, cut])?;
            }
            tx.commit()
        })();
        done.map_err(|e| self.fault(&e))
    }

    /// A document's stored unit texts in order: (anchor, text) (32 §4).
    pub fn document_texts(&self, path: &str) -> Result<Vec<(String, String)>> {
        self.run(|db| {
            let mut q = db.prepare_cached("SELECT t.anchor, t.text FROM document_text t JOIN passages p ON p.path = t.path AND p.anchor = t.anchor WHERE t.path = ?1 ORDER BY p.seq")?;
            q.query_map([path], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
        })
    }

    /// How many documents were cut at the cap (32 §2).
    pub fn documents_cut(&self) -> Result<usize> {
        self.run(|db| db.query_row("SELECT COUNT(DISTINCT path) FROM document_text WHERE cut <> 0", [], |r| r.get::<_, i64>(0))).map(|n| n as usize)
    }

    /// remove_documents() (19 §1): the rows and texts of every document; vectors stay.
    pub fn remove_documents(&mut self) -> Result<()> {
        let done = (|| {
            let tx = self.db.transaction()?;
            tx.execute("DELETE FROM passages WHERE kind = ?1", [crate::documents::KIND])?;
            // every text but a picture's (33 §3)
            tx.execute(&format!("DELETE FROM document_text WHERE NOT EXISTS (SELECT 1 FROM passages p WHERE p.path = document_text.path AND p.anchor = document_text.anchor AND p.{TEXT})"), [])?;
            tx.commit()
        })();
        done.map_err(|e| self.fault(&e))
    }

    /// The SHA-256 a picture's bytes had when its text was read (33 §3), whether it gave any or not.
    pub fn picture_read(&self, path: &str) -> Result<Option<String>> {
        self.run(|db| db.query_row("SELECT note_hash FROM picture_read WHERE path = ?1", [path], |r| r.get(0)).optional())
    }

    /// A picture's text rows whose window has no vector yet, in order (33 §4).
    pub fn picture_missing(&self, path: &str) -> Result<Vec<Row>> {
        self.select(&format!("SELECT anchor, kind, date, hash FROM passages WHERE path = ?1 AND {TEXT} AND hash NOT IN (SELECT hash FROM vectors) ORDER BY seq"), path)
    }

    /// Every picture that was read: (path, its units, its units without a vector), ordered by path (33 §4).
    pub fn pictures_read(&self) -> Result<Vec<(String, usize, usize)>> {
        self.run(|db| {
            let open = format!("SELECT COUNT(*) FROM passages p WHERE p.path = r.path AND p.{TEXT} AND p.hash NOT IN (SELECT hash FROM vectors)");
            let mut q = db.prepare(&format!("SELECT r.path, r.units, ({open}) FROM picture_read r ORDER BY r.path"))?;
            q.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize, r.get::<_, i64>(2)? as usize)))?.collect()
        })
    }

    /// What is stored of pictures' text, for one path or for all: text rows, their texts, what was read.
    fn clear_picture_text(tx: &rusqlite::Transaction, path: Option<&str>) -> rusqlite::Result<()> {
        let (one, of) = (path.map_or(String::new(), |_| " AND path = ?1".into()), path.map_or(vec![], |p| vec![p]));
        let of = rusqlite::params_from_iter(of);
        tx.execute(&format!("DELETE FROM document_text WHERE EXISTS (SELECT 1 FROM passages p WHERE p.path = document_text.path AND p.anchor = document_text.anchor AND p.{TEXT}){one}"), of.clone())?;
        tx.execute(&format!("DELETE FROM passages WHERE {TEXT}{one}"), of.clone())?;
        tx.execute(&format!("DELETE FROM picture_read WHERE 1{one}"), of).map(drop)
    }

    /// put_picture_text(path, note_hash, rows, texts) (33 §3): a picture's units, their texts and what was read, as one set.
    pub fn put_picture_text(&mut self, path: &str, note_hash: &str, rows: &[Row], texts: &[String]) -> Result<()> {
        let done = (|| {
            let tx = self.db.transaction()?;
            Self::clear_picture_text(&tx, Some(path))?;
            for (seq, (r, text)) in rows.iter().zip(texts).enumerate() {
                tx.execute(
                    "INSERT INTO passages (path, anchor, seq, kind, date, note_hash, hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![path, r.anchor, seq as i64, r.kind, r.date, note_hash, r.hash],
                )?;
                tx.execute("INSERT INTO document_text (path, anchor, text, cut) VALUES (?1, ?2, ?3, 0)", params![path, r.anchor, text])?;
            }
            tx.execute("INSERT INTO picture_read (path, note_hash, units) VALUES (?1, ?2, ?3)", params![path, note_hash, rows.len() as i64])?;
            tx.commit()
        })();
        done.map_err(|e| self.fault(&e))
    }

    /// forget_picture_text(path) (33 §3): a picture whose bytes changed keeps no text and no memory of the reading.
    pub fn forget_picture_text(&mut self, path: &str) -> Result<()> {
        self.clear_pictures(Some(path))
    }

    /// remove_picture_text() (33 §3): every picture's text rows, texts and read memory; media rows and vectors stay.
    pub fn remove_picture_text(&mut self) -> Result<()> {
        self.clear_pictures(None)
    }

    fn clear_pictures(&mut self, path: Option<&str>) -> Result<()> {
        let done = (|| {
            let tx = self.db.transaction()?;
            Self::clear_picture_text(&tx, path)?;
            tx.commit()
        })();
        done.map_err(|e| self.fault(&e))
    }

    pub fn has_vector(&self, hash: &str) -> Result<bool> {
        self.run(|db| db.query_row("SELECT 1 FROM vectors WHERE hash = ?1", [hash], |_| Ok(())).optional()).map(|found| found.is_some())
    }

    pub fn vector(&self, hash: &str) -> Result<Option<Vec<f32>>> {
        let blob: Option<Vec<u8>> = self.run(|db| db.query_row("SELECT vector FROM vectors WHERE hash = ?1", [hash], |r| r.get(0)).optional())?;
        Ok(blob.map(|b| b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()))
    }

    /// put_vector(hash, model, vector) (19 §1): stored at unit length, so a dot product is the cosine.
    pub fn put_vector(&self, hash: &str, model: &str, vector: &[f32]) -> Result<()> {
        let norm = vector.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
        if vector.is_empty() || !norm.is_finite() || norm == 0.0 {
            return Err(Error::new(Kind::InvalidData, format!("refusing an unusable vector for window {hash} (empty, zero or not finite)")));
        }
        let blob: Vec<u8> = vector.iter().flat_map(|x| ((f64::from(*x) / norm) as f32).to_le_bytes()).collect();
        self.run(|db| {
            db.execute(
                "INSERT OR REPLACE INTO vectors (hash, model, dim, vector) VALUES (?1, ?2, ?3, ?4)",
                params![hash, model, vector.len() as i64, blob],
            )
        })?;
        Ok(())
    }

    /// remove_missing(present) (19 §1) → the number of paths removed. Call only after a complete walk.
    pub fn remove_missing(&mut self, present: &HashSet<String>) -> Result<usize> {
        // a picture without text and without a vector of its own has no row, only what was read of it (33 §3);
        // a chat keyed before its first embed has keys and no row yet (27 §5)
        let known: Vec<String> =
            self.run(|db| db.prepare("SELECT path FROM passages UNION SELECT path FROM picture_read UNION SELECT path FROM keys")?.query_map([], |r| r.get(0))?.collect())?;
        let gone: Vec<&String> = known.iter().filter(|p| !present.contains(*p)).collect();
        let done = (|| {
            let tx = self.db.transaction()?;
            for p in &gone {
                tx.execute("DELETE FROM passages WHERE path = ?1", [p])?;
                tx.execute("DELETE FROM keys WHERE path = ?1", [p])?; // 27 §5: keys leave with their path
                tx.execute("DELETE FROM document_text WHERE path = ?1", [p])?; // 32 §4: so does a document's text
                tx.execute("DELETE FROM picture_read WHERE path = ?1", [p])?; // 33 §3: and what was read of a picture
            }
            tx.commit()
        })();
        done.map_err(|e| self.fault(&e))?;
        Ok(gone.len())
    }

    /// put_keys(path, anchor, keys) (27 §5): the exchange's keys as a set, `(field, text, hash)` each.
    pub fn put_keys(&mut self, path: &str, anchor: &str, keys: &[(String, String, String)]) -> Result<()> {
        let done = (|| {
            let tx = self.db.transaction()?;
            tx.execute("DELETE FROM keys WHERE path = ?1 AND anchor = ?2", [path, anchor])?;
            for (seq, (field, text, hash)) in keys.iter().enumerate() {
                tx.execute("INSERT INTO keys (path, anchor, field, seq, text, hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![path, anchor, field, seq as i64, text, hash])?;
            }
            tx.commit()
        })();
        done.map_err(|e| self.fault(&e))
    }

    /// rehash_keys(model) (27 §5): keys hashed under another model id get this one's hash → how many.
    pub fn rehash_keys(&mut self, model: &str) -> Result<usize> {
        let done = (|| {
            let tx = self.db.transaction()?;
            let rows: Vec<(String, String, String, i64, String, String)> = {
                let mut st = tx.prepare("SELECT path, anchor, field, seq, text, hash FROM keys WHERE field NOT IN ('value', 'value2', 'passage')")?;
                st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<rusqlite::Result<_>>()?
            };
            let mut n = 0;
            for (path, anchor, field, seq, text, hash) in rows {
                let now = key_hash(model, &text);
                if now != hash {
                    tx.execute("UPDATE keys SET hash = ?1 WHERE path = ?2 AND anchor = ?3 AND field = ?4 AND seq = ?5", params![now, path, anchor, field, seq])?;
                    n += 1;
                }
            }
            tx.commit().map(|_| n)
        })();
        done.map_err(|e| self.fault(&e))
    }

    /// The first family's value ratings (27 §5): (path, anchor, value).
    pub fn values(&self) -> Result<Vec<(String, String, u64)>> {
        self.run(|db| {
            db.prepare("SELECT path, anchor, text FROM keys WHERE field = 'value'")?
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?.parse().unwrap_or(0))))?
                .collect()
        })
    }

    /// The second family's value ratings (28 §3): (path, anchor, value).
    pub fn values2(&self) -> Result<Vec<(String, String, u64)>> {
        self.run(|db| {
            db.prepare("SELECT path, anchor, text FROM keys WHERE field = 'value2'")?
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?.parse().unwrap_or(0))))?
                .collect()
        })
    }

    /// The claims of the keys stage with their exchange's date (31 §2).
    pub fn claims(&self) -> Result<Vec<Claim>> {
        self.run(|db| {
            db.prepare("SELECT k.path, k.anchor, k.text, p.date FROM keys k LEFT JOIN passages p ON p.path = k.path AND p.anchor = k.anchor WHERE k.field = 'claim' ORDER BY k.path, k.anchor, k.seq")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect()
        })
    }

    /// The text hash each exchange had when it was keyed (31 §2, key row `passage`).
    pub fn passage_hashes(&self) -> Result<std::collections::HashMap<(String, String), String>> {
        self.run(|db| db.prepare("SELECT path, anchor, text FROM keys WHERE field = 'passage'")?.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?.collect())
    }

    /// Each exchange's first key question (31 §7).
    pub fn first_questions(&self) -> Result<std::collections::HashMap<(String, String), String>> {
        let rows: Vec<(String, String, String)> =
            self.run(|db| db.prepare("SELECT path, anchor, text FROM keys WHERE field = 'question' ORDER BY path, anchor, seq")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())?;
        let mut out = std::collections::HashMap::new();
        for (p, a, t) in rows {
            out.entry((p, a)).or_insert(t);
        }
        Ok(out)
    }

    /// The (path, anchor) pairs of the passage rows.
    pub fn exchanges(&self) -> Result<HashSet<(String, String)>> {
        self.run(|db| db.prepare("SELECT path, anchor FROM passages")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
    }

    /// The (path, anchor) pairs that have keys.
    pub fn keyed(&self) -> Result<HashSet<(String, String)>> {
        self.run(|db| db.prepare("SELECT DISTINCT path, anchor FROM keys")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
    }

    /// Keys whose hash has no vector yet: (hash, text); value ratings are never embedded.
    pub fn keys_missing(&self) -> Result<Vec<(String, String)>> {
        self.run(|db| {
            db.prepare("SELECT DISTINCT k.hash, k.text FROM keys k LEFT JOIN vectors v ON v.hash = k.hash WHERE v.hash IS NULL AND k.field NOT IN ('value', 'value2', 'passage')")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
    }

    /// files() (19 §1): (path, rows, rows without a vector), ordered by path.
    pub fn files(&self) -> Result<Vec<(String, usize, usize)>> {
        self.run(|db| {
            let mut q = db.prepare(
                &format!("SELECT path, COUNT(*), COALESCE(SUM(hash NOT IN (SELECT hash FROM vectors)), 0) FROM passages WHERE {OWN} GROUP BY path ORDER BY path"),
            )?;
            q.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize, r.get::<_, i64>(2)? as usize)))?.collect()
        })
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        self.run(|db| db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional())
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.run(|db| db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", [key, value])).map(drop)
    }
}
