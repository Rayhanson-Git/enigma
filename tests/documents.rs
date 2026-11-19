//! acceptance/documents.yaml
#![cfg(unix)]
mod common;
use common::fake_server::alive;
use common::stub_program;
use enigma_mcp::documents::{self, CAP, Failure, Tools, Type, doc_type};
use enigma_mcp::store::{Row, Store, window_hash};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(20);

/// CONV of the acceptance file: logs its arguments, one `[…]` each, then runs `does`.
fn conv(dir: &Path, does: &str) -> PathBuf {
    let script = format!("#!/bin/sh\nfor a; do printf '[%s]' \"$a\"; done >> \"{log}\"\necho >> \"{log}\"\n{does}\n", log = dir.join("conv.log").display());
    stub_program(dir, "conv", &script, "")
}

fn runs(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("conv.log")).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
}

fn tools(program: &Path) -> Tools {
    Tools { pdftotext: program.to_path_buf(), textutil: program.to_path_buf() }
}

fn no_tools() -> Tools {
    tools(Path::new("/no/such/converter"))
}

fn file(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn documents_dc_01() {
    for name in ["a.pdf", "x/b.PDF"] {
        assert_eq!(doc_type(name), Some(Type::Pdf), "{name}");
    }
    for name in ["a.txt", "b.CSV", "c.tsv", "d.json", "e.yaml", "f.yml", "g.toml", "h.xml", "i.canvas", "j.base", "k.log", "l.js", "m.ts", "n.py", "o.rs", "p.sh", "q.css"] {
        assert_eq!(doc_type(name), Some(Type::Text), "{name}");
    }
    for name in ["a.doc", "b.docx", "c.RTF", "d.odt", "e.htm", "f.html", "g.webarchive"] {
        assert_eq!(doc_type(name), cfg!(target_os = "macos").then_some(Type::Rich), "{name}");
    }
    for name in ["x.zip", "x.md", "x.png", "x.mp4", "noext", ".hidden.json", ".smart-env/x.json", "a/.cache/x.txt"] {
        assert_eq!(doc_type(name), None, "{name}");
    }
}

#[test]
fn documents_dc_02() {
    let d = tempfile::tempdir().unwrap();
    let plain = file(d.path(), "a.txt", b"  one\r\ntwo \xff\xfethree\x0cfour\n\n");
    let got = documents::text(&plain, Type::Text, &no_tools(), LIMIT).unwrap();
    assert_eq!((got.text.as_str(), got.cut), ("one\ntwo three\n\nfour", false));
    let binary = file(d.path(), "clip.ts", b"G\x40\x00\x10 not text");
    assert!(matches!(documents::text(&binary, Type::Text, &no_tools(), LIMIT), Err(Failure::Failed(_))));
    assert!(matches!(documents::text(&d.path().join("gone.txt"), Type::Text, &no_tools(), LIMIT), Err(Failure::Failed(_))));
    let blank = file(d.path(), "blank.txt", b" \n \n");
    assert_eq!(documents::text(&blank, Type::Text, &no_tools(), LIMIT).unwrap().text, "");
}

#[test]
fn documents_dc_03() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap().join("with space");
    std::fs::create_dir(&dir).unwrap();
    // `cat` ends at once only when the input is closed; an open input would run into the limit
    let program = conv(&dir, "[ -z \"$(cat)\" ] && printf 'Page one.\\fPage two.\\n'");
    let pdf = file(&dir, "report.pdf", b"%PDF");
    let got = documents::text(&pdf, Type::Pdf, &tools(&program), LIMIT).unwrap();
    assert_eq!((got.text.as_str(), got.cut), ("Page one.\n\nPage two.", false));
    assert_eq!(runs(&dir), [format!("[-enc][UTF-8][-q][{}][-]", pdf.display())]);
    let rtf = file(&dir, "x.rtf", b"{}");
    documents::text(&rtf, Type::Rich, &tools(&program), LIMIT).unwrap();
    assert_eq!(runs(&dir)[1], format!("[-convert][txt][-stdout][-noload][-nostore][{}]", rtf.display()));
}

#[test]
fn documents_dc_04() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let pdf = file(&dir, "a.pdf", b"%PDF");
    let missing = documents::text(&pdf, Type::Pdf, &no_tools(), LIMIT).unwrap_err();
    assert!(matches!(&missing, Failure::NoProgram(program, _) if program == "/no/such/converter"), "{missing:?}");
    let failing = conv(&dir, "echo some text\nexit 1");
    assert!(matches!(documents::text(&pdf, Type::Pdf, &tools(&failing), LIMIT), Err(Failure::Failed(_))));
    let silent = conv(&dir, "exit 0");
    assert_eq!(documents::text(&pdf, Type::Pdf, &tools(&silent), LIMIT).unwrap().text, "", "a scanned PDF: empty, not failed");
    let slow = conv(&dir, &format!("echo $$ > \"{0}/pid\"\nsleep 30 &\necho $! > \"{0}/child\"\nwait", dir.display()));
    let clock = Instant::now();
    assert!(matches!(documents::text(&pdf, Type::Pdf, &tools(&slow), Duration::from_secs(1)), Err(Failure::Failed(_))));
    assert!(clock.elapsed() < Duration::from_secs(5), "{:?}", clock.elapsed());
    for name in ["pid", "child"] {
        let pid: u32 = std::fs::read_to_string(dir.join(name)).unwrap().trim().parse().unwrap();
        assert!(!alive(pid), "{name} is still running");
    }
}

#[test]
fn documents_dc_05() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let endless = conv(&dir, "exec tr '\\0' a < /dev/zero");
    let clock = Instant::now();
    let got = documents::text(&file(&dir, "a.pdf", b"%PDF"), Type::Pdf, &tools(&endless), LIMIT).unwrap();
    assert!(got.cut && got.text.len() == CAP && got.text.bytes().all(|b| b == b'a'), "{} characters, cut {}", got.text.len(), got.cut);
    assert!(clock.elapsed() < LIMIT, "stopped at the cap, not at the limit");
    let over = documents::text(&file(&dir, "over.txt", "é".repeat(CAP + 1).as_bytes()), Type::Text, &no_tools(), LIMIT).unwrap();
    assert_eq!((over.text.chars().count(), over.cut), (CAP, true));
    let exact = documents::text(&file(&dir, "exact.txt", "é".repeat(CAP).as_bytes()), Type::Text, &no_tools(), LIMIT).unwrap();
    assert_eq!((exact.text.chars().count(), exact.cut), (CAP, false));
}

#[test]
fn documents_dc_06() {
    let para = |c: char, n: usize| c.to_string().repeat(n);
    let three = [para('a', 1000), para('b', 1000), para('c', 1000)].join("\n\n");
    let units = documents::units(&three, 1800);
    assert_eq!(units.iter().map(|(a, t)| (a.as_str(), t.len())).collect::<Vec<_>>(), [("d1", 1000), ("d2", 1000), ("d3", 1000)]);
    let two = [para('a', 800), para('b', 800)].join("\n\n");
    assert_eq!(documents::units(&two, 1800), [("d1".to_string(), two.clone())]);
    assert!(documents::units(&para('x', 5000), 1800).iter().all(|(_, t)| t.len() <= 1800));
    assert!(documents::units(" \n ", 1800).is_empty());
    assert_eq!(documents::title("Docs/Annual report.v2.pdf"), "Annual report.v2");
    assert_eq!(documents::title("noext"), "noext");
}

/// A program of that name on PATH or in the usual places, if this machine has it.
fn installed(name: &str) -> Option<PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':').chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"]).map(|dir| Path::new(dir).join(name)).find(|p| p.is_file())
}

/// A one-page PDF that says `sentence`.
fn tiny_pdf(sentence: &str) -> Vec<u8> {
    let stream = format!("BT /F1 12 Tf 72 720 Td ({sentence}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let (mut out, mut offsets) = (b"%PDF-1.4\n".to_vec(), vec![]);
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    offsets.iter().for_each(|at| out.extend(format!("{at:010} 00000 n \n").bytes()));
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

#[test]
fn documents_dc_07() {
    let d = tempfile::tempdir().unwrap();
    match installed("pdftotext") {
        None => eprintln!("DC-07: pdftotext is not on this machine; that part is skipped"),
        Some(program) => {
            let pdf = file(d.path(), "page.pdf", &tiny_pdf("The windlass lifts the anchor."));
            let got = documents::text(&pdf, Type::Pdf, &Tools { pdftotext: program, textutil: "/no/such".into() }, LIMIT).unwrap();
            assert_eq!((got.text.as_str(), got.cut), ("The windlass lifts the anchor.", false));
        }
    }
    let textutil = Path::new("/usr/bin/textutil");
    if !cfg!(target_os = "macos") || !textutil.is_file() {
        return eprintln!("DC-07: textutil is not on this machine; that part is skipped");
    }
    let real = Tools { pdftotext: "/no/such".into(), textutil: textutil.into() };
    let rtf = file(d.path(), "pilot.rtf", b"{\\rtf1\\ansi The harbour pilot boards at dawn.}");
    assert_eq!(documents::text(&rtf, Type::Rich, &real, LIMIT).unwrap().text, "The harbour pilot boards at dawn.");
    let html = file(d.path(), "buoys.html", b"<html><body><p>Buoys mark the channel.</p></body></html>");
    assert_eq!(documents::text(&html, Type::Rich, &real, LIMIT).unwrap().text, "Buoys mark the channel.");
}

fn doc_rows(anchors: &[&str]) -> Vec<Row> {
    anchors.iter().map(|a| Row { anchor: a.to_string(), kind: documents::KIND.into(), date: None, hash: window_hash("m", a) }).collect()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items.iter().map(|(a, t)| (a.to_string(), t.to_string())).collect()
}

#[test]
fn documents_dc_08() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    s.replace("N.md", "hn", &[Row { anchor: "s1".into(), kind: "note".into(), date: None, hash: "x".into() }]).unwrap();
    s.replace_document("Docs/a.pdf", "h1", &doc_rows(&["d1", "d2"]), &strings(&["T1", "T2"]), true).unwrap();
    assert_eq!(s.rows("Docs/a.pdf").unwrap(), doc_rows(&["d1", "d2"]));
    assert_eq!(s.document_texts("Docs/a.pdf").unwrap(), pairs(&[("d1", "T1"), ("d2", "T2")]));
    assert_eq!(s.documents_cut().unwrap(), 1);
    s.replace_document("Docs/a.pdf", "h2", &doc_rows(&["d1"]), &strings(&["T3"]), false).unwrap();
    assert_eq!((s.rows("Docs/a.pdf").unwrap().len(), s.document_texts("Docs/a.pdf").unwrap(), s.documents_cut().unwrap()), (1, pairs(&[("d1", "T3")]), 0));
    s.replace_document("Docs/a.pdf", "h3", &[], &[], false).unwrap();
    assert!(s.rows("Docs/a.pdf").unwrap().is_empty() && s.document_texts("Docs/a.pdf").unwrap().is_empty());
    for path in ["Docs/a.pdf", "Docs/b.pdf"] {
        s.replace_document(path, "h", &doc_rows(&["d1"]), &strings(&["T"]), false).unwrap();
    }
    let present: HashSet<String> = ["Docs/b.pdf".to_string(), "N.md".to_string()].into();
    assert_eq!(s.remove_missing(&present).unwrap(), 1);
    assert!(s.rows("Docs/a.pdf").unwrap().is_empty() && s.document_texts("Docs/a.pdf").unwrap().is_empty(), "the text left with the rows");
    assert_eq!(s.document_texts("Docs/b.pdf").unwrap(), pairs(&[("d1", "T")]));
    s.remove_documents().unwrap();
    assert!(s.rows("Docs/b.pdf").unwrap().is_empty() && s.document_texts("Docs/b.pdf").unwrap().is_empty());
    assert_eq!(s.rows("N.md").unwrap().len(), 1, "a note's rows stay");
}
