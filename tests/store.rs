//! acceptance/store.yaml
use enigma_mcp::error::Kind;
use enigma_mcp::store::{Row, Store, window_hash};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use tempfile::TempDir;

fn row(anchor: &str, kind: &str, hash: &str) -> Row {
    Row { anchor: anchor.into(), kind: kind.into(), date: None, hash: hash.into() }
}

fn rows(anchors: &[&str]) -> Vec<Row> {
    anchors.iter().map(|a| row(a, "chat", &window_hash("m", a))).collect()
}

fn anchors(s: &Store, path: &str) -> Vec<String> {
    s.rows(path).unwrap().into_iter().map(|r| r.anchor).collect()
}

fn fresh() -> (TempDir, Store) {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    (d, s)
}

#[test]
fn store_st_01() {
    let d = tempfile::tempdir().unwrap();
    {
        let mut s = Store::open(d.path()).unwrap();
        s.replace("C.md", "h1", &rows(&["head"])).unwrap();
        s.put_vector(&window_hash("m", "head"), "m", &[1.0, 0.0]).unwrap();
    }
    let file = d.path().join("passages.db");
    assert!(file.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let s = Store::open(d.path()).unwrap();
    assert_eq!(anchors(&s, "C.md"), ["head"]);
    assert_eq!(s.vector(&window_hash("m", "head")).unwrap(), Some(vec![1.0, 0.0]));
}

#[test]
fn store_st_02() {
    let want: String = Sha256::digest(b"m\nabc").iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(window_hash("m", "abc"), want);
    assert_ne!(window_hash("m2", "abc"), want);
}

#[test]
fn store_st_03() {
    let (_d, mut s) = fresh();
    s.replace("C.md", "h1", &rows(&["head", "t2", "t12"])).unwrap();
    s.replace("C.md", "h2", &rows(&["head", "t12"])).unwrap();
    assert_eq!(anchors(&s, "C.md"), ["head", "t12"]);
    assert_eq!(s.note_hash("C.md").unwrap().as_deref(), Some("h2"));
    assert!(s.rows("Other.md").unwrap().is_empty());
    assert_eq!(s.note_hash("Other.md").unwrap(), None);
}

#[test]
fn store_st_04() {
    let (_d, mut s) = fresh();
    let first = rows(&["head", "t2", "t12"]);
    s.replace("C.md", "h1", &first).unwrap();
    for r in &first {
        s.put_vector(&r.hash, "m", &[1.0, 2.0]).unwrap();
    }
    assert!(s.missing("C.md").unwrap().is_empty());
    let edited = vec![first[0].clone(), row("t2", "chat", &window_hash("m", "t2 edited")), first[2].clone()];
    s.replace("C.md", "h2", &edited).unwrap();
    let missing: Vec<String> = s.missing("C.md").unwrap().into_iter().map(|r| r.anchor).collect();
    assert_eq!(missing, ["t2"]);
}

#[test]
fn store_st_05() {
    let (_d, mut s) = fresh();
    let x = window_hash("m", "media\nimage\nabc\n1\n0");
    s.replace("a/pic.png", "abc", &[row("m1", "image", &x)]).unwrap();
    s.put_vector(&x, "m", &[0.0, 1.0]).unwrap();
    s.replace("b/pic.png", "abc", &[row("m1", "image", &x)]).unwrap();
    assert!(s.missing("b/pic.png").unwrap().is_empty());
}

#[test]
fn store_st_06() {
    let (_d, s) = fresh();
    s.put_vector("h", "m", &[3.0, 4.0]).unwrap();
    let v = s.vector("h").unwrap().unwrap();
    assert!((v[0] - 0.6).abs() < 1e-6 && (v[1] - 0.8).abs() < 1e-6, "{v:?}");
    for bad in [vec![], vec![0.0, 0.0], vec![f32::NAN, 1.0]] {
        assert!(s.put_vector("bad", "m", &bad).unwrap_err().is(Kind::InvalidData), "{bad:?}");
    }
    assert_eq!(s.vector("bad").unwrap(), None);
}

#[test]
fn store_st_07() {
    let (_d, mut s) = fresh();
    for p in ["A.md", "B.md"] {
        s.replace(p, "h", &[row("s1", "note", &window_hash("m", p))]).unwrap();
        s.put_vector(&window_hash("m", p), "m", &[1.0]).unwrap();
    }
    assert_eq!(s.remove_missing(&HashSet::from(["A.md".to_string()])).unwrap(), 1);
    assert!(s.rows("B.md").unwrap().is_empty());
    assert_eq!(anchors(&s, "A.md"), ["s1"]);
    assert!(s.vector(&window_hash("m", "B.md")).unwrap().is_some());
}

#[test]
fn store_st_08() {
    let (_d, mut s) = fresh();
    s.replace("C.md", "h", &rows(&["head", "t2"])).unwrap();
    s.put_vector(&window_hash("m", "head"), "m", &[1.0]).unwrap();
    s.replace("p.png", "h", &[row("m1", "image", "x")]).unwrap();
    s.put_vector("x", "m", &[1.0]).unwrap();
    assert_eq!(s.files().unwrap(), [("C.md".to_string(), 2, 1), ("p.png".to_string(), 1, 0)]);
}

#[test]
fn store_st_09() {
    let d = tempfile::tempdir().unwrap();
    drop(Store::open(d.path()).unwrap());
    let db = rusqlite::Connection::open(d.path().join("passages.db")).unwrap();
    db.execute_batch("ALTER TABLE passages ADD COLUMN later TEXT; ALTER TABLE vectors ADD COLUMN later TEXT;").unwrap();
    drop(db);
    let mut s = Store::open(d.path()).unwrap();
    s.replace("C.md", "h", &rows(&["head"])).unwrap();
    s.put_vector(&window_hash("m", "head"), "m", &[1.0]).unwrap();
    assert_eq!(s.files().unwrap(), [("C.md".to_string(), 1, 0)]);
}

#[test]
fn store_st_10() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("passages.db");
    std::fs::write(&file, "not a database").unwrap();
    let e = Store::open(d.path()).err().expect("must not open");
    assert!(e.is(Kind::InvalidData) && e.msg.contains("passages.db"), "{e}");
    assert_eq!(std::fs::read(&file).unwrap(), b"not a database");
}

#[test]
fn store_st_11() {
    let (_d, s) = fresh();
    assert_eq!(s.meta("k").unwrap(), None);
    s.set_meta("k", "v").unwrap();
    s.set_meta("k", "w").unwrap();
    assert_eq!(s.meta("k").unwrap().as_deref(), Some("w"));
}

#[cfg(unix)]
#[test]
fn store_st_12() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |file: &std::path::Path| std::fs::metadata(file).unwrap_or_else(|e| panic!("{e}: {}", file.display())).permissions().mode() & 0o777;
    let (d, mut s) = fresh();
    let doc = [row("d1", "document", &window_hash("m", "d1"))];
    s.replace_document("Docs/a.pdf", "h1", &doc, &["The account number.".to_string()], false).unwrap();
    for name in ["passages.db", "passages.db-wal", "passages.db-shm"] {
        assert_eq!(mode(&d.path().join(name)), 0o600, "{name}");
    }
    // a file left beside the store with another mode, held open by another connection
    let wal = d.path().join("passages.db-wal");
    std::fs::set_permissions(&wal, std::fs::Permissions::from_mode(0o644)).unwrap();
    let _again = Store::open(d.path()).unwrap();
    assert_eq!(mode(&wal), 0o600);
    // the store itself, left by a build that made it with the default mode
    let other = tempfile::tempdir().unwrap();
    drop(Store::open(other.path()).unwrap());
    let db = other.path().join("passages.db");
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
    drop(Store::open(other.path()).unwrap());
    assert_eq!(mode(&db), 0o600, "an existing store keeps a mode another account can read");
}

#[test]
fn store_st_13() {
    const WORD: &[u8] = b"quillon-4417";
    let holds = |d: &TempDir| std::fs::read(d.path().join("passages.db")).unwrap().windows(WORD.len()).any(|w| w == WORD);
    let (d, mut s) = fresh();
    let doc = [row("d1", "document", &window_hash("m", "d1"))];
    s.replace_document("Docs/a.pdf", "h1", &doc, &[format!("The account is {}.", String::from_utf8_lossy(WORD))], false).unwrap();
    drop(s);
    assert!(holds(&d), "the text is in the file");
    let mut s = Store::open(d.path()).unwrap();
    s.remove_documents().unwrap();
    drop(s);
    assert!(!holds(&d), "removed, its bytes are overwritten");
}
