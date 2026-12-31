//! acceptance/bounded_read.yaml
mod common;
use common::{vault_with, open};
use enigma_mcp::reader::read;

const CUT: &str = "[truncated: ";

fn chat() -> String {
    let long = "word ".repeat(4000);
    format!(
        "---\ncreated: 2026-01-01\n---\n# Chat\n\nIntro line.\n\n### 1. User - 2026-01-01 10:00:00\n\nfirst question\n\n### 2. Assistant - 2026-01-01 10:00:05\n\nfirst answer\n\n### 3. User - 2026-01-01 10:01:00\n\nsecond question\n\n### 4. Assistant - 2026-01-01 10:01:05\n\n{long}\n\n### 5. User - 2026-01-01 10:02:00\n\nthird question\n\n### 6. Tool (web.run) - 2026-01-01 10:02:03\n\ntool output here\n\n### 7. Assistant - 2026-01-01 10:02:05\n\nthird answer\n"
    )
}

fn next_offset(reply: &str) -> Option<i64> {
    let line = reply.lines().last()?;
    line.strip_prefix(CUT)?.split("next offset ").nth(1)?.trim_end_matches(']').parse().ok()
}

fn body(reply: &str) -> &str {
    match reply.rfind(&format!("\n{CUT}")) {
        Some(i) => &reply[..i],
        None => reply,
    }
}

#[test]
fn bounded_read_br_01() {
    let text = format!("# Big\n\n{}", "line of text\n".repeat(2400));
    let d = vault_with(&[("Big.md", &text)]);
    assert_eq!(read(&open(&d), "Big.md", None, None).unwrap(), text);
}

#[test]
fn bounded_read_br_02() {
    let d = vault_with(&[("C.md", &chat())]);
    let r = read(&open(&d), "C.md", Some("t5"), None).unwrap();
    let c = chat();
    let start = c.find("### 5. User").unwrap();
    assert_eq!(r, c[start..].trim_end());
    assert!(r.contains("tool output here"));
}

#[test]
fn bounded_read_br_03() {
    let d = vault_with(&[("C.md", &chat())]);
    let v = open(&d);
    let first = read(&v, "C.md", Some("t3"), None).unwrap();
    assert!(first.starts_with("### 3. User"));
    assert!(body(&first).chars().count() <= 8000);
    let mut whole = body(&first).to_string();
    let mut off = next_offset(&first).expect("a next offset line");
    loop {
        let r = read(&v, "C.md", Some("t3"), Some(off)).unwrap();
        whole.push_str(body(&r));
        match next_offset(&r) {
            Some(k) => off = k,
            None => break,
        }
    }
    let c = chat();
    let (a, b) = (c.find("### 3. User").unwrap(), c.find("### 5. User").unwrap());
    assert_eq!(whole, c[a..b].trim_end());
}

#[test]
fn bounded_read_br_04() {
    let d = vault_with(&[("C.md", &chat())]);
    let v = open(&d);
    let r = read(&v, "C.md", Some("t4"), None).unwrap();
    assert!(r.starts_with("[anchor t4 is not in this note; showing t3]\n### 3. User"), "{}", &r[..80]);
    let r = read(&v, "C.md", Some("t9"), None).unwrap();
    assert!(r.starts_with("[anchor t9 is not in this note; showing t5]\n### 5. User"), "{}", &r[..80]);
}

#[test]
fn bounded_read_br_05() {
    let d = vault_with(&[("C.md", &chat())]);
    let v = open(&d);
    assert!(read(&v, "C.md", Some("t3.2"), None).unwrap().starts_with("### 3. User"));
    assert!(read(&v, "C.md#t5", None, None).unwrap().starts_with("### 5. User"));
}

#[test]
fn bounded_read_br_06() {
    let long = "x".repeat(9000);
    let text = format!("# One\n\nalpha\n\n# Two\n\nbeta\n\n# Three\n\ngamma\n\n# Four\n\n{long}\n");
    let d = vault_with(&[("N.md", &text)]);
    let v = open(&d);
    let r = read(&v, "N.md", Some("s1"), None).unwrap();
    assert!(r.starts_with("# One") && r.contains("# Three") && !r.contains("# Four"), "{r}");
    let r = read(&v, "N.md", Some("s4"), None).unwrap();
    assert!(r.starts_with("# Four"));
    assert!(next_offset(&r).is_some());
}

#[test]
fn bounded_read_br_07() {
    let text = format!("# Big\n\n{}", "line of text\n".repeat(2400));
    let d = vault_with(&[("Big.md", &text)]);
    let v = open(&d);
    let r = read(&v, "Big.md", None, Some(0)).unwrap();
    assert!(body(&r).chars().count() <= 8000);
    let mut whole = body(&r).to_string();
    let mut off = next_offset(&r).expect("a next offset line");
    while let Some(k) = {
        let r = read(&v, "Big.md", None, Some(off)).unwrap();
        whole.push_str(body(&r));
        next_offset(&r)
    } {
        off = k;
    }
    assert_eq!(whole, text, "reading on loses or repeats nothing");
    assert_eq!(read(&v, "Big.md", None, Some(10_000_000)).unwrap(), "");
}

#[test]
fn bounded_read_br_08() {
    let text = "é日本🙂 ".repeat(3000);
    let d = vault_with(&[("U.md", &text)]);
    let v = open(&d);
    let r = read(&v, "U.md", None, Some(0)).unwrap();
    let got = body(&r);
    assert_eq!(got.chars().count(), 8000);
    let k = next_offset(&r).unwrap();
    assert_eq!(k, 8000);
    let r2 = read(&v, "U.md", None, Some(k)).unwrap();
    let all: String = text.chars().collect();
    assert_eq!(format!("{got}{}", body(&r2)), all.chars().take(16000).collect::<String>());
}

#[test]
fn bounded_read_br_09() {
    let d = vault_with(&[("C.md", &chat())]);
    let state = tempfile::tempdir().unwrap();
    let mut m = common::Mcp::vault(d.path(), state.path(), &[]);
    let t = common::texts(&m.call("read_note", serde_json::json!({"path": "C.md", "anchor": "t3"}))).join("");
    assert!(t.starts_with("### 3. User") && next_offset(&t).is_some(), "{}", &t[..60]);
    let whole = common::texts(&m.call("read_note", serde_json::json!({"path": "C.md"}))).join("");
    assert_eq!(whole, chat());
    m.close();
}

#[test]
fn bounded_read_br_10() {
    let note = "# D\n\nzebra\n";
    let d = vault_with(&[("dreaming/D.md", note)]);
    let v = open(&d);
    assert_eq!(read(&v, "dreaming/D.md", Some("s1"), None).unwrap(), format!("[anchor s1 is not in this note; showing the whole note]\n{note}"));
    assert_eq!(read(&v, "dreaming/D.md", None, None).unwrap(), note);
}
