//! acceptance/documents.yaml
#![cfg(unix)]
mod common;
use common::fake_server::{Rig, alive};
use common::lane_rig::{AWAY, Fix, NEAR, Q, chat};
use common::{stub_program, write_file};
use enigma_mcp::documents::{self, CAP, Failure, Tools, Type, doc_type};
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::night_embed::{self, Cover, Docs, Options, Report, conclude};
use enigma_mcp::search::{self, Hints};
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::SystemTime;
use tempfile::TempDir;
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
    // an export's data and derived folders are a program's copy of the chats and notes, not documents
    for name in ["Exp/_source-export/conversations.json", "Exp/_source-export/user.JSON", "Tools/skills/run.py", "dreaming/x.txt", "a/snapshots/b/x.json"] {
        assert_eq!(doc_type(name), None, "{name}");
    }
    assert_eq!(doc_type("Exp/_source-export/abc/files/scan.pdf"), Some(Type::Pdf), "what the owner attached");
    for name in ["Exp/_source-export/abc/files/data.json", "Exp/_source-export/list.csv", "skills.txt"] {
        assert_eq!(doc_type(name), Some(Type::Text), "{name}");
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
        assert!(!alive(pid_in(&dir.join(name))), "{name} is still running");
    }
    // a converter that ends well and leaves something running: it ends with the conversion
    let leaves = conv(&dir, &format!("sleep 30 > /dev/null 2>&1 &\necho $! > \"{}/left\"\necho Some text.", dir.display()));
    assert_eq!(documents::text(&pdf, Type::Pdf, &tools(&leaves), LIMIT).unwrap().text, "Some text.");
    assert!(wait_for(|| !alive(pid_in(&dir.join("left"))), Duration::from_secs(5)), "what the converter left is still running");
}

#[test]
fn documents_dc_34() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let pdf = file(&dir, "a.pdf", b"%PDF");
    // it ends well, but what it started holds its output past the limit: the text is never whole
    let holds = conv(&dir, "printf partial\n(sleep 30 &)\nexit 0");
    for _ in 0..3 {
        let got = documents::text(&pdf, Type::Pdf, &tools(&holds), Duration::from_secs(1));
        assert!(matches!(got, Err(Failure::Failed(_))), "{got:?}");
    }
}

fn pid_in(file: &Path) -> u32 {
    std::fs::read_to_string(file).unwrap().trim().parse().unwrap()
}

fn wait_for(what: impl Fn() -> bool, within: Duration) -> bool {
    let until = Instant::now() + within;
    while Instant::now() < until && !what() {
        std::thread::sleep(Duration::from_millis(100));
    }
    what()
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
    // a page that links a picture and a style sheet on this machine: nothing is fetched
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let page = format!("<html><head><link rel=\"stylesheet\" href=\"http://{at}/s.css\"></head><body><p>Buoys mark the channel.</p><img src=\"http://{at}/x.png\"></body></html>");
    let html = file(d.path(), "buoys.html", page.as_bytes());
    assert_eq!(documents::text(&html, Type::Rich, &real, LIMIT).unwrap().text, "Buoys mark the channel.");
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err(), "textutil opened a connection");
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

// ------------------------------------------------------------------ the night

const TWO_PARAGRAPHS: &str = "printf 'First paragraph.\\n\\nSecond paragraph about the windlass.\\n'";
const REPORT: &str = "Docs/report.pdf";
const LIST: &str = "Docs/list.csv";

/// DV of the acceptance file.
fn doc_vault() -> TempDir {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), "Chats/c.md", &chat(&["What is a heap?", "A heap is a tree."]));
    write_file(d.path(), "Notes/2026-03-04 Plan.md", "# Plan\n\nShip it.\n");
    write_file(d.path(), REPORT, "%PDF one");
    write_file(d.path(), LIST, "name,amount\nharbour,42\n");
    write_file(d.path(), "Docs/data.zip", "zip bytes");
    d
}

fn night_until(rig: &Rig, vault: &TempDir, documents: Option<Tools>, deadline: SystemTime) -> Report {
    std::fs::create_dir_all(&rig.state).unwrap();
    let media = enigma_mcp::media::Tools { ffmpeg: "/no/such/ffmpeg".into(), ffprobe: "/no/such/ffprobe".into(), scratch: rig.state.clone() };
    let o = Options { deadline, text_only: false, critical: &|| false, tools: media, documents, pictures: None };
    let rep = night_embed::run(&Vault::open(vault.path()).unwrap(), &rig.state, &rig.settings, &o).unwrap();
    assert!(rep.health.is_none(), "{:?}", rep.health);
    rep
}

fn night(rig: &Rig, vault: &TempDir, documents: Option<Tools>) -> Report {
    night_until(rig, vault, documents, SystemTime::now() + Duration::from_secs(60))
}

fn store(rig: &Rig) -> Store {
    Store::open(&rig.state).unwrap()
}

fn cover(rep: &Report) -> (usize, usize, usize) {
    let c = rep.documents.as_ref().unwrap().cover;
    (c.done, c.total, c.windows)
}

/// A rig, DV, CONV printing two paragraphs, and the first run with documents on.
fn first_run() -> (Rig, TempDir, PathBuf, Report) {
    let (rig, vault) = (Rig::new(), doc_vault());
    let program = conv(rig.dir.path(), TWO_PARAGRAPHS);
    let rep = night(&rig, &vault, Some(tools(&program)));
    (rig, vault, program, rep)
}

#[test]
fn documents_dc_10() {
    let (rig, _vault, _, rep) = first_run();
    let s = store(&rig);
    for path in [REPORT, LIST] {
        let rows = s.rows(path).unwrap();
        assert_eq!((rows.len(), rows[0].anchor.as_str(), rows[0].kind.as_str(), rows[0].date.as_deref()), (1, "d1", "document", None), "{path}");
    }
    assert!(s.rows("Docs/data.zip").unwrap().is_empty());
    assert_eq!(s.document_texts(REPORT).unwrap(), pairs(&[("d1", "First paragraph.\n\nSecond paragraph about the windlass.")]));
    assert_eq!(s.document_texts(LIST).unwrap(), pairs(&[("d1", "name,amount\nharbour,42")]));
    assert_eq!(rep.documents, Some(Docs { cover: Cover { done: 2, total: 2, windows: 2 }, ..Default::default() }));
    assert_eq!((rep.other, rep.left, rep.unreadable, rep.failed), (1, 0, 0, 0));
    let lines = rep.lines();
    let at = lines.iter().position(|l| l.starts_with("embed: coverage video")).unwrap();
    assert_eq!(lines[at + 1], "embed: coverage documents 2 of 2 files (100.0%), 2 windows; 0 without text, 0 failed, 0 cut");
    assert!(lines[at + 2].starts_with("embed: not embedded: 1 other files"), "{}", lines[at + 2]);
    assert!(!rig.starts()[0].contains(&"--mmproj".to_string()), "documents need the text load only");
    let inputs = rig.inputs();
    let place = |start: &str| inputs.iter().position(|i| i.starts_with(start)).unwrap_or_else(|| panic!("{start} not in {inputs:?}"));
    let (note, list, report) = (place("\"title: 2026-03-04 Plan | text: "), place("\"title: list | text: name,amount"), place("\"title: report | text: First paragraph."));
    assert!(note < list && list < report, "the notes' text, then the documents in walk order");
}

#[test]
fn documents_dc_11() {
    let (rig, vault, program, _) = first_run();
    let rep = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((rep.embedded, rep.left, runs(rig.dir.path()).len()), (0, 0, 1), "an unchanged document is not converted twice");
}

#[test]
fn documents_dc_12() {
    let (rig, vault, _, _) = first_run();
    write_file(vault.path(), REPORT, "%PDF two");
    std::fs::remove_file(vault.path().join(LIST)).unwrap();
    let program = conv(rig.dir.path(), "echo New text.");
    let rep = night(&rig, &vault, Some(tools(&program)));
    let s = store(&rig);
    assert_eq!(runs(rig.dir.path()).len(), 2);
    assert_eq!(s.document_texts(REPORT).unwrap(), pairs(&[("d1", "New text.")]));
    assert!(s.rows(LIST).unwrap().is_empty() && s.document_texts(LIST).unwrap().is_empty());
    assert_eq!((cover(&rep), rep.embedded, rep.left), ((1, 1, 1), 1, 0));
}

#[test]
fn documents_dc_13() {
    let (rig, vault, _, _) = first_run();
    write_file(vault.path(), REPORT, "%PDF two");
    let program = conv(rig.dir.path(), "exit 1");
    let rep = night(&rig, &vault, Some(tools(&program)));
    let s = store(&rig);
    assert!(s.rows(REPORT).unwrap().is_empty() && s.document_texts(REPORT).unwrap().is_empty(), "never a text the file no longer says");
    let docs = rep.documents.unwrap();
    assert_eq!((docs.failed, docs.cover.done, docs.cover.total, rep.left), (1, 1, 2, 0));
}

#[test]
fn documents_dc_14() {
    let (rig, vault) = (Rig::new(), doc_vault());
    write_file(vault.path(), "Docs/scan.txt", "   \n \n");
    for run in 0..3 {
        let rep = night(&rig, &vault, Some(no_tools()));
        let docs = rep.documents.clone().unwrap();
        assert_eq!((docs.failed, docs.empty, docs.cover.done, docs.cover.total, rep.left), (1, 1, 1, 3, 0), "run {run}");
        let named: Vec<String> = rep.lines().into_iter().filter(|l| l.starts_with("embed: documents: cannot run /no/such/converter: ")).collect();
        assert_eq!(named.len(), 1, "{:?}", rep.lines());
        assert_eq!(conclude(&rig.state, &rep).0, 0, "run {run}: a scanned PDF or a missing converter never looks stalled");
    }
}

#[test]
fn documents_dc_15() {
    let (rig, vault) = (Rig::new(), doc_vault());
    let program = conv(rig.dir.path(), TWO_PARAGRAPHS);
    let off = night(&rig, &vault, None);
    assert!(store(&rig).rows(REPORT).unwrap().is_empty() && store(&rig).rows(LIST).unwrap().is_empty());
    assert_eq!((off.other, &off.documents, off.left), (3, &None, 0));
    let starts: Vec<String> = off.lines().iter().map(|l| l.split(' ').take(3).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(starts, ["embed: coverage text", "embed: coverage image", "embed: coverage audio", "embed: coverage video", "embed: not embedded:", "embed: run: 3"]);
    assert!(runs(rig.dir.path()).is_empty());
    night(&rig, &vault, Some(tools(&program)));
    write_file(vault.path(), "Docs/new.pdf", "%PDF new");
    // switched off: no document's text is kept, whatever ends the run
    let late = night_until(&rig, &vault, None, SystemTime::now() - Duration::from_secs(1));
    assert_eq!(late.stopped.as_deref(), Some("the deadline has passed"));
    for path in [REPORT, LIST] {
        assert!(store(&rig).rows(path).unwrap().is_empty() && store(&rig).document_texts(path).unwrap().is_empty(), "{path}");
    }
    assert!(!store(&rig).rows("Chats/c.md").unwrap().is_empty(), "the notes' rows stay");
    let again = night(&rig, &vault, None);
    assert_eq!((again.other, runs(rig.dir.path()).len(), again.embedded), (4, 1, 0), "switched off: nothing is converted");
    let back = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((cover(&back), back.embedded, runs(rig.dir.path()).len()), ((3, 3, 3), 1, 3), "on again: converted once more, only the new one embedded");
    // only the documents are left: with the switch off that is a vault that went away, as before
    for folder in ["Chats", "Notes"] {
        std::fs::remove_dir_all(vault.path().join(folder)).unwrap();
    }
    night(&rig, &vault, None);
    assert!(!store(&rig).rows("Chats/c.md").unwrap().is_empty() && store(&rig).rows(REPORT).unwrap().is_empty(), "no note's row is removed");
    // with the switch on it is a vault whose notes were deleted
    night(&rig, &vault, Some(tools(&program)));
    assert!(store(&rig).rows("Chats/c.md").unwrap().is_empty() && !store(&rig).rows(REPORT).unwrap().is_empty());
}

/// The enigma-night program on this rig, with CONV as its PDF converter.
fn night_program(rig: &Rig, vault: &TempDir, program: &Path) -> String {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
        cmd.env_remove(name);
    }
    cmd.envs(rig.env()).env("ENIGMA_PDFTOTEXT", program).env("ENIGMA_TEXTUTIL", program).arg("embed").arg(vault.path()).arg("--attended").arg("--state-dir").arg(&rig.state);
    let o = cmd.stdin(std::process::Stdio::null()).output().unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned();
    // the report is printed also by a run that ends in a health failure (20 §3)
    assert!(o.status.success(), "{}: {said}{}", o.status, String::from_utf8_lossy(&o.stderr));
    said
}

#[test]
fn documents_dc_15_program() {
    let (rig, vault) = (Rig::new(), doc_vault());
    let program = conv(rig.dir.path(), TWO_PARAGRAPHS);
    std::fs::create_dir_all(&rig.state).unwrap();
    std::fs::write(rig.state.join("switches.json"), r#"{"documents": "off"}"#).unwrap();
    let off = night_program(&rig, &vault, &program);
    assert!(off.contains("embed: not embedded: 3 other files") && !off.contains("documents"), "{off}");
    std::fs::remove_file(rig.state.join("switches.json")).unwrap();
    let on = night_program(&rig, &vault, &program);
    assert!(on.contains("embed: coverage documents 2 of 2 files (100.0%), 2 windows; 0 without text, 0 failed, 0 cut"), "{on}");
    assert_eq!(runs(rig.dir.path()).len(), 1, "ENIGMA_PDFTOTEXT names the converter");
    if cfg!(target_os = "macos") {
        write_file(vault.path(), "Docs/letter.rtf", "{}");
        let rich = night_program(&rig, &vault, &program);
        assert!(rich.contains("embed: coverage documents 3 of 3 files"), "{rich}");
        let letter = vault.path().canonicalize().unwrap().join("Docs/letter.rtf");
        assert_eq!(runs(rig.dir.path())[1..], [format!("[-convert][txt][-stdout][-noload][-nostore][{}]", letter.display())], "ENIGMA_TEXTUTIL names the other");
    }
}

#[test]
fn documents_dc_30() {
    let (rig, vault) = (Rig::new(), tempfile::tempdir().unwrap());
    write_file(vault.path(), "Note.md", "# Note\n\nShip it.\n");
    write_file(vault.path(), "Docs/big.pdf", "%PDF big");
    let endless = conv(rig.dir.path(), "exec tr '\\0' a < /dev/zero");
    let first = night(&rig, &vault, Some(tools(&endless)));
    let s = store(&rig);
    assert_eq!(s.document_texts("Docs/big.pdf").unwrap().iter().map(|(_, unit)| unit.len()).sum::<usize>(), CAP);
    let line = |rep: &Report| rep.lines().into_iter().find(|l| l.starts_with("embed: coverage documents")).unwrap();
    assert!(line(&first).starts_with("embed: coverage documents 1 of 1 files (100.0%)") && line(&first).ends_with("0 without text, 0 failed, 1 cut"), "{}", line(&first));
    assert_eq!((first.documents.as_ref().unwrap().cut, s.documents_cut().unwrap(), first.left), (1, 1, 0));
    let second = night(&rig, &vault, Some(tools(&endless)));
    assert_eq!((second.embedded, runs(rig.dir.path()).len()), (0, 1));
    assert!(line(&second).ends_with("1 cut"), "{}", line(&second));
}

#[test]
fn documents_dc_31() {
    let (rig, vault, _, _) = first_run();
    write_file(vault.path(), REPORT, "%PDF two");
    write_file(vault.path(), "Docs/a-new.pdf", "%PDF new");
    let program = conv(rig.dir.path(), "echo Fresh words.");
    let rep = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((cover(&rep), rep.embedded), ((3, 3, 3), 2));
    let inputs = rig.inputs();
    let place = |start: &str| inputs.iter().position(|i| i.starts_with(start)).unwrap_or_else(|| panic!("{start} not in {inputs:?}"));
    assert!(place("\"title: report | text: Fresh words.") < place("\"title: a-new | text: Fresh words."), "today's change before the backfill: {inputs:?}");
}

#[test]
fn documents_dc_28() {
    use std::os::unix::fs::PermissionsExt;
    let (rig, vault) = (Rig::new(), doc_vault());
    assert!(!rig.state.exists());
    let said = night_program(&rig, &vault, Path::new("/no/such/converter"));
    assert!(said.contains("embed: coverage text"), "{said}");
    let mode = |file: &Path| std::fs::metadata(file).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&rig.state), mode(&rig.state.join("passages.db"))), (0o700, 0o600));
}

/// DC-29's night: DV with documents on and a converter that hangs. `start` gets the enigma-night command line and
/// starts it; then what ran the converter is ended by `end`, and the converter and its program must go.
fn hung_converter(start: impl Fn(&mut std::process::Command, &Path) -> std::process::Child, end: impl Fn(&mut std::process::Child, u32) -> Option<i32>) -> Option<i32> {
    let (rig, vault) = (Rig::new(), doc_vault());
    let dir = rig.dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(&rig.state).unwrap();
    std::fs::write(rig.state.join("switches.json"), r#"{"documents": "on"}"#).unwrap();
    let hangs = conv(&dir, &format!("sleep 300 > /dev/null &\necho $! > \"{0}/child\"\necho $$ > \"{0}/pid\"\nwait", dir.display()));
    let mut cmd = clean(env!("CARGO_BIN_EXE_enigma-night"));
    cmd.args(["embed", vault.path().to_str().unwrap(), "--attended", "--state-dir"]).arg(&rig.state);
    cmd.envs(rig.env()).env("ENIGMA_PDFTOTEXT", &hangs).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let night_pid = dir.join("night.pid");
    let mut started = start(&mut cmd, &night_pid);
    // a file is there before the shell has written its number into it
    let pid = |name: &str| std::fs::read_to_string(dir.join(name)).ok().and_then(|t| t.trim().parse::<u32>().ok());
    assert!(wait_for(|| pid("pid").is_some() && pid("child").is_some(), Duration::from_secs(30)), "the converter was never run");
    let (converter, child) = (pid("pid").unwrap(), pid("child").unwrap());
    assert!(alive(converter) && alive(child));
    let night = std::fs::read_to_string(&night_pid).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(started.id());
    let code = end(&mut started, night);
    enigma_mcp::helper::stop_leftover(&rig.state); // as the night script does after a step that was killed
    let gone = wait_for(|| !alive(converter) && !alive(child) && !alive(night), Duration::from_secs(10));
    assert!(gone, "converter {} its program {} night {}", alive(converter), alive(child), alive(night));
    code
}

#[test]
fn documents_dc_29_guard() {
    // the shell stands in for the night script: it starts the step and waits for it
    let by_shell = |cmd: &mut std::process::Command, night_pid: &Path| {
        let mut shell = clean("sh");
        shell.args(["-c", &format!("\"$@\" & echo $! > '{}'; wait", night_pid.display()), "sh"]).arg(cmd.get_program()).args(cmd.get_args());
        shell.envs(cmd.get_envs().filter_map(|(name, value)| Some((name, value?)))).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        shell.spawn().unwrap()
    };
    hung_converter(by_shell, |shell, _| {
        shell.kill().unwrap();
        shell.wait().unwrap();
        None
    });
}

#[test]
fn documents_dc_29_signal() {
    use std::os::unix::process::ExitStatusExt;
    let signal = hung_converter(
        |cmd, _| cmd.spawn().unwrap(),
        |night, pid| {
            assert!(std::process::Command::new("kill").args(["-TERM", &pid.to_string()]).status().unwrap().success());
            night.wait().unwrap().signal()
        },
    );
    assert_eq!(signal, Some(15), "the night died of the signal it was sent");
}

#[test]
fn documents_dc_33() {
    use std::os::unix::process::ExitStatusExt;
    // HUP as nohup starts it, INT as a script starts a background job: ignored from the start;
    // exec keeps the shell's process id for the night
    for ignored in ["HUP", "INT"] {
        let ignoring = |cmd: &mut std::process::Command, _: &Path| {
            let mut shell = clean("sh");
            shell.args(["-c", &format!("trap '' {ignored}; exec \"$@\""), "sh"]).arg(cmd.get_program()).args(cmd.get_args());
            shell.envs(cmd.get_envs().filter_map(|(name, value)| Some((name, value?)))).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            shell.spawn().unwrap()
        };
        let signal = hung_converter(ignoring, |night, pid| {
            let send = |sig: &str| assert!(std::process::Command::new("kill").args([sig, &pid.to_string()]).status().unwrap().success());
            send(&format!("-{ignored}"));
            std::thread::sleep(Duration::from_secs(2));
            assert!(night.try_wait().unwrap().is_none(), "{ignored}: a signal the night was started to ignore ended it");
            send("-TERM");
            night.wait().unwrap().signal()
        });
        assert_eq!(signal, Some(15), "{ignored}: a signal it does not ignore still ends the converter, then the night");
    }
}

#[test]
fn documents_dc_16() {
    let rig = Rig::new();
    let vault = tempfile::tempdir().unwrap();
    write_file(vault.path(), "Note.md", "# Note\n\nShip it.\n");
    write_file(vault.path(), "Docs/long.pdf", "%PDF long");
    let para = |c: &str| c.repeat(990);
    let program = conv(rig.dir.path(), &format!("printf '%s\\n\\nzebra %s\\n\\n%s\\n' {} {} {}", para("a"), para("b"), para("c")));
    rig.behave(json!({"fail_on": "zebra"}));
    let first = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((store(&rig).rows("Docs/long.pdf").unwrap().len(), store(&rig).document_texts("Docs/long.pdf").unwrap().len()), (3, 3));
    assert_eq!((cover(&first), first.left), ((0, 1, 3), 1));
    rig.behave(json!({}));
    faults::arm("dataless", Fault::Os(0), 2); // the note, scanned first, and long.pdf are not downloaded by now: the stored text needs no file
    let second = night(&rig, &vault, Some(tools(&program)));
    faults::reset();
    assert_eq!((second.embedded, cover(&second), second.left, runs(rig.dir.path()).len()), (1, (1, 1, 3), 0, 1), "from the stored text: no second conversion");
    assert_eq!(second.unreadable, 2);
    assert!(rig.inputs().last().unwrap().starts_with("\"title: long | text: zebra b"));
}

#[test]
fn documents_dc_17() {
    // another stamp: converted again, nothing embedded again
    let (rig, vault, program, _) = first_run();
    store(&rig).set_meta("documents_stamp", "other").unwrap();
    let rep = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((rep.embedded, cover(&rep), runs(rig.dir.path()).len()), (0, (2, 2, 2), 2));
    let model = enigma_mcp::helper::model_id(&rig.settings);
    assert_eq!(store(&rig).meta("documents_stamp").unwrap().unwrap(), format!("{model}|1800|{}|{CAP}", documents::RULES));
    // not downloaded: counted, not read, its rows kept (the two notes are scanned first, then list.csv, the first document of the walk)
    let before = store(&rig).note_hash(LIST).unwrap();
    write_file(vault.path(), LIST, "name,amount\nbuoy,7\n");
    faults::arm("dataless", Fault::Os(0), 3);
    let waiting = night(&rig, &vault, Some(tools(&program)));
    faults::reset();
    assert_eq!((waiting.unreadable, waiting.left, store(&rig).note_hash(LIST).unwrap()), (3, 0, before));
    assert_eq!(store(&rig).document_texts(LIST).unwrap(), pairs(&[("d1", "name,amount\nharbour,42")]));
    let read = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((read.unreadable, store(&rig).document_texts(LIST).unwrap()), (0, pairs(&[("d1", "name,amount\nbuoy,7")])));
    // a converter that outlasts the deadline: the first document is stopped there, the second waits for the next night.
    // The deadline covers only the documents: the note is embedded first, and a model server is already up
    let (rig, vault) = (Rig::new(), tempfile::tempdir().unwrap());
    write_file(vault.path(), "Note.md", "# Note\n\nShip it.\n");
    let slow = conv(rig.dir.path(), "sleep 30");
    assert_eq!(night(&rig, &vault, Some(tools(&slow))).left, 0);
    for name in ["Docs/a.pdf", "Docs/b.pdf"] {
        write_file(vault.path(), name, name);
    }
    enigma_mcp::helper::start(&rig.state, &rig.settings, enigma_mcp::helper::Load::Text, SystemTime::now() + Duration::from_secs(30)).unwrap();
    let cut_short = night_until(&rig, &vault, Some(tools(&slow)), SystemTime::now() + Duration::from_secs(6));
    assert_eq!(rig.starts().len(), 2, "the run used the server that was up");
    let docs = cut_short.documents.clone().unwrap();
    // on a slow machine the deadline may pass before the first is started; a started one is stopped by the deadline
    assert_eq!((docs.failed + docs.waiting, docs.cover.done, cut_short.stopped.as_deref()), (2, 0, Some("the deadline has passed")));
    assert!(docs.waiting >= 1 && cut_short.left == docs.waiting, "{docs:?}, {} left", cut_short.left);
    let fast = conv(rig.dir.path(), "echo Some text.");
    let next = night(&rig, &vault, Some(tools(&fast)));
    assert_eq!((cover(&next), next.left), ((2, 2, 2), 0));
}

// ------------------------------------------------------------------ search and read

const MANUAL: &str = "Docs/manual.pdf";
const SECOND: &str = "Other/second.pdf";
const D1: &str = "Anchor chain\nThe windlass lifts the anchor.";

/// A document's rows, unit texts and vectors as the night would have written them for the file as it is now.
fn store_doc(f: &Fix, rel: &str, units: &[(&str, &[f32])]) {
    let (model, bytes) = (f.model(), std::fs::read(f.vault.path().join(rel)).unwrap());
    let rows: Vec<Row> =
        units.iter().enumerate().map(|(i, (text, _))| Row { anchor: format!("d{}", i + 1), kind: documents::KIND.into(), date: None, hash: window_hash(&model, &format!("{rel}#{text}")) }).collect();
    let mut s = Store::open(&f.rig.state).unwrap();
    s.replace_document(rel, &sha256_hex(&bytes), &rows, &units.iter().map(|(text, _)| text.to_string()).collect::<Vec<_>>(), false).unwrap();
    for (row, (_, vector)) in rows.iter().zip(units) {
        s.put_vector(&row.hash, &model, vector).unwrap();
    }
}

/// The vault of DC-18: notes, a chat and two PDFs that are not text; with `docs` the store holds the PDFs' units.
fn library(docs: bool, served: bool) -> Fix {
    let mut f = Fix::new(&[
        ("Notes/boat.md", "---\ntags: [boat]\ncreated: 2026-01-05\n---\n# Boat\n\nThe windlass is on the foredeck.\n"),
        ("Docs/readme.md", "# Readme\n\nManuals are kept here.\n"),
        ("Chats/sea.md", &chat(&["How does a windlass work", "It winds the chain."])),
    ]);
    for (rel, bytes) in [(MANUAL, &b"%PDF\xff\xfe manual"[..]), (SECOND, b"%PDF\xff\xfe second")] {
        std::fs::create_dir_all(f.vault.path().join(rel).parent().unwrap()).unwrap();
        std::fs::write(f.vault.path().join(rel), bytes).unwrap();
    }
    if served {
        f.serve();
    }
    for (rel, anchor) in [("Notes/boat.md", "s1"), ("Docs/readme.md", "s1"), ("Chats/sea.md", "t1")] {
        f.store_or(rel, &f.model(), &[(anchor, &NEAR)], &AWAY);
    }
    if docs {
        store_doc(&f, MANUAL, &[(D1, &Q), ("Fuel and oil.", &NEAR)]);
        store_doc(&f, SECOND, &[("A second manual about the windlass.", &NEAR)]);
    }
    f
}

/// The switch file `v`, with documents off unless `v` names it (it is on by default, 22 §1).
fn switches(f: &Fix, mut v: Value) {
    v.as_object_mut().unwrap().entry("documents").or_insert(json!("off"));
    std::fs::write(f.rig.state.join("switches.json"), common::lite_with(v).to_string()).unwrap();
}

fn on(f: &Fix) {
    switches(f, json!({"search_lane": "on", "documents": "on"}));
}

/// search_brain's search: the one that may return documents.
fn brain(f: &Fix, query: &str, tags: Option<&[String]>, folder: Option<&str>, hints: &Hints) -> Vec<Value> {
    let v = Vault::open(f.vault.path()).unwrap();
    search::hybrid_with(&v, &f.rig.state, &common::FnEmb(common::keyword_vec), query, tags, folder, 20, hints).unwrap()
}

fn plain(f: &Fix, query: &str) -> Vec<Value> {
    brain(f, query, None, None, &Hints::default())
}

fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().map(|h| h["path"].as_str().unwrap()).collect()
}

fn documents_in(hits: &[Value]) -> Vec<&str> {
    hits.iter().filter(|h| h.get("kind").is_some()).map(|h| h["path"].as_str().unwrap()).collect()
}

#[test]
fn documents_dc_09() {
    let f = library(false, true);
    rusqlite::Connection::open(f.rig.state.join("passages.db")).unwrap().execute_batch("DROP TABLE document_text").unwrap();
    on(&f);
    let hits = plain(&f, "windlass");
    assert!(paths(&hits).contains(&"Notes/boat.md") && documents_in(&hits).is_empty(), "{hits:?}");
    assert_eq!(enigma_mcp::lane::document_unit(&f.rig.state, MANUAL, "d1"), None);
    let v = Vault::open(f.vault.path()).unwrap();
    assert!(enigma_mcp::reader::read_in(&v, Some(&f.rig.state), MANUAL, Some("d1"), None).is_err(), "as before: the file is not text");
    assert_eq!(enigma_mcp::reader::read_in(&v, Some(&f.rig.state), "Docs/readme.md", None, None).unwrap(), "# Readme\n\nManuals are kept here.\n");
}

#[test]
fn documents_dc_18() {
    let f = library(true, true);
    on(&f);
    let hits = plain(&f, "windlass");
    let manual = hits.iter().find(|h| h["path"] == MANUAL).unwrap_or_else(|| panic!("{hits:?}"));
    assert_eq!(manual, &json!({"path": MANUAL, "kind": "document", "excerpt": "The windlass lifts the anchor.", "anchors": ["d1", "d2"]}));
    assert!(paths(&hits).contains(&"Notes/boat.md"), "notes are found beside it: {hits:?}");
    let other = plain(&f, "zzz");
    assert_eq!(other.iter().find(|h| h["path"] == MANUAL).unwrap()["excerpt"], D1, "no line holds the query: the unit's start");
    switches(&f, json!({"search_lane": "on", "documents": "on", "router": "on"}));
    let routed = plain(&f, "windlass");
    assert_eq!(routed.iter().find(|h| h["path"] == MANUAL).unwrap()["why"], json!(["passages"]));
}

/// acceptance/rerank.yaml
#[test]
fn rerank_rr_13() {
    let f = library(true, true);
    switches(&f, f.rig.rerank_on(json!({"search_lane": "on", "documents": "on"})));
    f.rig.serve_reranker();
    let hits = plain(&f, "windlass");
    assert!(documents_in(&hits).contains(&MANUAL), "{hits:?}");
    let asked = f.rig.reranked().unwrap();
    let name = MANUAL.rsplit('/').next().unwrap();
    let read = asked["documents"].as_array().unwrap().iter().map(|d| d.as_str().unwrap()).find(|d| d.starts_with(name));
    assert_eq!(read, Some(format!("{name}\n{D1}").as_str()), "{asked}");
    enigma_mcp::helper::stop_leftover(&f.rig.state);
}

#[test]
fn documents_dc_19() {
    let (with, without) = (library(true, true), library(false, true));
    let boat = |f: &Fix| serde_json::to_string(&plain(f, "windlass")).unwrap();
    let folder = |f: &Fix| serde_json::to_string(&brain(f, "windlass", None, Some("Docs"), &Hints::default())).unwrap();
    for sw in [json!({"search_lane": "on"}), json!({"search_lane": "shadow"}), json!({"search_lane": "on", "router": "on"}), json!({})] {
        switches(&with, sw.clone());
        switches(&without, sw.clone());
        assert_eq!(boat(&with), boat(&without), "{sw}: document rows in the store change nothing while documents is off");
        assert_eq!(folder(&with), folder(&without), "{sw}");
        assert!(!boat(&with).contains("pdf"), "{sw}");
    }
    for sw in [json!({"documents": "on"}), json!({"documents": "on", "search_lane": "shadow"})] {
        switches(&with, sw.clone());
        switches(&without, sw.clone());
        assert_eq!(boat(&with), boat(&without), "{sw}: no document without the lane on");
    }
    let unserved = library(true, false);
    on(&unserved);
    let hits = plain(&unserved, "windlass");
    assert!(documents_in(&hits).is_empty() && hits[0]["notice"].as_str().unwrap().contains("meaning search over passages was not used"), "{hits:?}");
}

#[test]
fn documents_dc_20() {
    let f = library(true, true);
    on(&f);
    assert_eq!(documents_in(&plain(&f, "windlass")), [MANUAL, SECOND]);
    let scoped = brain(&f, "windlass", None, None, &Hints { scope: Some("chats".into()), ..Default::default() });
    assert!(!scoped.is_empty() && documents_in(&scoped).is_empty(), "{scoped:?}");
    let dated = brain(&f, "windlass", None, None, &Hints { after: Some("2026-01-01".into()), ..Default::default() });
    assert!(!dated.is_empty() && documents_in(&dated).is_empty(), "{dated:?}");
    let tagged = brain(&f, "windlass", Some(&["boat".to_string()]), None, &Hints::default());
    assert_eq!(paths(&tagged), ["Notes/boat.md"]);
    let in_docs = brain(&f, "windlass", None, Some("Docs"), &Hints::default());
    assert_eq!(documents_in(&in_docs), [MANUAL], "{in_docs:?}");
    assert!(paths(&in_docs).contains(&"Docs/readme.md"));
}

#[test]
fn documents_dc_35() {
    let f = library(true, true);
    on(&f);
    let scoped = |scope: &str, after: Option<&str>| brain(&f, "windlass", None, None, &Hints { scope: Some(scope.into()), after: after.map(String::from), ..Default::default() });
    let only = scoped("documents", None);
    assert_eq!(paths(&only), [MANUAL, SECOND], "{only:?}");
    let both = scoped("documents,notes", None);
    assert!(documents_in(&both) == [MANUAL, SECOND] && paths(&both).contains(&"Notes/boat.md"), "{both:?}");
    assert!(both.iter().all(|h| h.get("kind").is_some() || !h["path"].as_str().unwrap().starts_with("Chats/")), "{both:?}");
    let notice = |hits: &[Value]| hits.len() == 1 && hits[0].as_object().unwrap().len() == 1 && hits[0]["notice"].as_str().unwrap().starts_with("documents were not searched: ");
    let dated = scoped("documents", Some("2026-01-01"));
    assert!(notice(&dated), "{dated:?}");
    let with_date = scoped("documents,notes", Some("2026-01-01"));
    assert!(paths(&with_date).contains(&"Notes/boat.md") && documents_in(&with_date).is_empty(), "{with_date:?}");
    assert!(with_date.iter().all(|h| !h["notice"].as_str().is_some_and(|n| n.starts_with("documents were not searched"))), "{with_date:?}");
    let tagged = brain(&f, "windlass", Some(&["boat".to_string()]), None, &Hints { scope: Some("documents".into()), ..Default::default() });
    assert!(notice(&tagged), "{tagged:?}");
    for sw in [json!({"search_lane": "on"}), json!({"documents": "on"})] {
        switches(&f, sw.clone());
        let off = scoped("documents", None);
        assert!(notice(&off), "{sw}: {off:?}");
    }
}

#[test]
fn documents_dc_21() {
    let f = library(true, true);
    on(&f);
    let found = |f: &Fix| {
        let hits = plain(f, "windlass");
        assert!(paths(&hits).contains(&"Notes/boat.md"), "the notes are found as before: {hits:?}");
        documents_in(&hits).contains(&MANUAL)
    };
    assert!(found(&f));
    faults::arm("dataless", Fault::Os(0), 10_000);
    let waiting = found(&f);
    faults::reset();
    assert!(!waiting, "not downloaded: not returned");
    assert!(found(&f));
    std::fs::write(f.vault.path().join(MANUAL), b"%PDF\xff\xfe manual, second edition").unwrap();
    assert!(!found(&f), "changed since the night: its stored text may be wrong");
    std::fs::remove_file(f.vault.path().join(MANUAL)).unwrap();
    assert!(!found(&f), "deleted");
}

#[test]
fn documents_dc_22() {
    let f = library(true, true);
    on(&f);
    let hits = f.search("windlass", None);
    assert!(!hits.is_empty() && documents_in(&hits).is_empty() && !paths(&hits).contains(&MANUAL), "{hits:?}");
}

#[test]
fn documents_dc_23() {
    let f = library(true, false);
    on(&f);
    let v = Vault::open(f.vault.path()).unwrap();
    let read = |path: &str, anchor: Option<&str>, offset: Option<i64>| enigma_mcp::reader::read_in(&v, Some(&f.rig.state), path, anchor, offset);
    assert_eq!(read(MANUAL, Some("d2"), None).unwrap(), "Fuel and oil.");
    assert_eq!(read("Docs/manual.pdf#d2", None, None).unwrap(), "Fuel and oil.");
    assert_eq!(read(MANUAL, Some("d2"), Some(5)).unwrap(), "and oil.");
    let mut server = common::Mcp::vault(f.vault.path(), &f.rig.state, &[]);
    assert_eq!(common::texts(&server.call("read_note", json!({"path": MANUAL, "anchor": "d2"}))), ["Fuel and oil."], "the read_note tool");
    server.close();
    let before = enigma_mcp::reader::read(&v, MANUAL, Some("d2"), None).unwrap_err().msg;
    assert_eq!(read(MANUAL, Some("d9"), None).unwrap_err().msg, before, "an anchor that is not stored: as before");
    assert_eq!(read(MANUAL, None, None).unwrap_err().msg, before, "no anchor: as before");
    switches(&f, json!({"search_lane": "on"}));
    assert_eq!(read(MANUAL, Some("d2"), None).unwrap_err().msg, before, "documents off: as before");
    on(&f);
    std::fs::write(f.vault.path().join(MANUAL), b"%PDF\xff\xfe manual, second edition").unwrap();
    assert!(read(MANUAL, Some("d2"), None).is_err(), "changed since the night: never the old text");
}

#[test]
fn documents_dc_24() {
    let state = tempfile::tempdir().unwrap();
    let lanes = |v: Value| {
        std::fs::write(state.path().join("switches.json"), common::lite_with(v).to_string()).unwrap();
        enigma_mcp::guards::status(state.path()).unwrap()["lanes"].clone()
    };
    assert_eq!(lanes(json!({"search_lane": "on", "router": "on", "documents": "on"})), "words, meaning, passages with documents; router on; scopes chats, media, archive");
    assert_eq!(lanes(json!({"search_lane": "on", "router": "on", "documents": "on", "search_keys": "on"})), "words, meaning, passages with documents, keys; router on; scopes chats, media, archive");
    assert_eq!(lanes(json!({"router": "on", "documents": "on"})), "words, meaning; router on; scopes chats, media, archive");
}

const EXPORT_DATA: &str = "Exp/_source-export/conversations.json";

#[test]
fn documents_dc_26() {
    let f = library(true, true);
    let said = r#"[{"id": "c1", "messages": ["How does a windlass work", "It winds the chain."]}]"#;
    for (rel, text) in [("Claude/Archive.md", "- [ ] [[Chats/sea#t1]] 2026-11-01\n"), (EXPORT_DATA, said), ("Exp/_source-export/abc/files/memo.txt", "Order a new windlass."), ("Tools/skills/run.py", "print('windlass')\n")] {
        write_file(f.vault.path(), rel, text);
    }
    store_doc(&f, EXPORT_DATA, &[("The unit a night before this rule stored: how does a windlass work", &Q)]);
    on(&f);
    let hits = plain(&f, "windlass");
    assert!(paths(&hits).contains(&"Notes/boat.md") && !paths(&hits).contains(&"Chats/sea.md"), "{hits:?}");
    assert_eq!(documents_in(&hits), [MANUAL, SECOND], "an archived exchange is not found again in the export's data: {hits:?}");
    let v = Vault::open(f.vault.path()).unwrap();
    let read = |state: Option<&Path>| enigma_mcp::reader::read_in(&v, state, EXPORT_DATA, Some("d1"), None).map_err(|e| e.msg);
    assert_eq!(read(Some(&f.rig.state)), read(None), "read_note is what it was before documents: never the stored unit");
    let program = conv(f.rig.dir.path(), "echo A manual.");
    let rep = night(&f.rig, &f.vault, Some(tools(&program)));
    let s = store(&f.rig);
    assert!(s.rows(EXPORT_DATA).unwrap().is_empty() && s.document_texts(EXPORT_DATA).unwrap().is_empty(), "the next night forgets it");
    assert!(s.rows("Tools/skills/run.py").unwrap().is_empty());
    assert_eq!(s.document_texts("Exp/_source-export/abc/files/memo.txt").unwrap(), pairs(&[("d1", "Order a new windlass.")]));
    assert_eq!((cover(&rep).1, rep.other), (3, 2), "the two PDFs and the memo are documents; the data and the script are other files");
}

#[test]
fn documents_dc_27() {
    let mut f = Fix::new(&[]);
    let lean = |tan: f32| [1.0, tan, 0.0, 0.0]; // the smaller, the nearer the query
    let notes: Vec<String> = (0..60).map(|i| format!("Notes/n{i:02}.md")).collect();
    for rel in &notes {
        write_file(f.vault.path(), rel, &format!("# {rel}\n\nA note.\n"));
    }
    f.serve();
    for (i, rel) in notes.iter().enumerate() {
        f.store_or(rel, &f.model(), &[], &lean(0.01 * (i + 1) as f32));
    }
    let docs: Vec<String> = (0..10).map(|k| format!("Docs/d{k}.txt")).collect();
    for (k, rel) in docs.iter().enumerate() {
        write_file(f.vault.path(), rel, &format!("document {k}"));
        store_doc(&f, rel, &[("a unit", &lean(0.305 + 0.0001 * k as f32))]);
    }
    on(&f);
    let (root, sw) = (Vault::open(f.vault.path()).unwrap().root, enigma_mcp::switches::Switches::load(&f.rig.state));
    let small: Vec<String> = notes.iter().rev().cloned().collect();
    // (the lane, each hit's anchors, the documents among them, whether the small model was asked)
    let lane = |candidates: &[String], documents: bool| {
        let asked = std::cell::Cell::new(false);
        let ask = |_: &str, _: &[f32]| {
            asked.set(true);
            &small[..]
        };
        let corpus: HashSet<&str> = candidates.iter().map(String::as_str).collect();
        let any: &dyn Fn(&str) -> bool = &|_| true;
        let out = enigma_mcp::lane::run(&root, &f.rig.state, &sw, "q", &corpus, &ask, None, &HashSet::new(), documents.then_some(any), None).unwrap();
        (out.lane.unwrap_or_else(|| panic!("{:?}", out.reason)), out.anchors, out.documents, asked.get())
    };
    let is_note = |p: &String| notes.contains(p);
    let (without, anchors, none, asked) = lane(&notes, false);
    let (with, anchors_with, found, asked_with) = lane(&notes, true);
    assert!(without.len() == 50 && none.is_empty());
    assert_eq!(with.iter().filter(|p| is_note(p)).collect::<Vec<_>>(), without.iter().collect::<Vec<_>>(), "no note's place depends on the documents");
    assert_eq!(anchors_with.iter().filter(|(p, _)| is_note(p)).collect::<std::collections::BTreeMap<_, _>>(), anchors.iter().collect(), "nor its anchors");
    assert_eq!((found, asked_with), (docs.iter().cloned().collect(), asked));
    let first = with.iter().position(|p| p == &docs[0]).unwrap();
    assert_eq!((&with[first..first + 10], with[first + 10].as_str()), (&docs[..], "Notes/n30.md"), "{with:?}");
    let (without, _, _, asked) = lane(&notes[..45], false);
    let (with, _, found, asked_with) = lane(&notes[..45], true);
    assert_eq!((asked, asked_with), (false, false), "every candidate is fresh: the small model is not asked");
    assert_eq!((without.as_slice(), with.iter().filter(|p| is_note(p)).count(), found.len(), with.len()), (&notes[..45], 45, 10, 55));
}

// ------------------------------------------------------------------ a document moves no note (DC-32)

const WORDS: [&str; 10] = ["harbour", "ledger", "copper", "orchard", "signal", "ferry", "granite", "lantern", "tariff", "meadow"];
/// (folder, its notes, how many of them changed since the night, how many the night never read, its documents)
const SHELVES: [(&str, usize, usize, usize, usize); 3] = [("Notes", 56, 8, 8, 4), ("Small", 12, 0, 0, 2), ("Mixed", 10, 3, 2, 2)];
const WHOLE: i64 = 500;

/// The small model's stand-in: which of WORDS a text holds, and one part every text has, so every note has a place in its lane.
fn word_vec(t: &str) -> Vec<f64> {
    WORDS.iter().map(|w| f64::from(u8::from(t.contains(w)))).chain([0.2 + (t.len() % 7) as f64 / 10.0]).collect()
}

/// A small model that cannot be used (24 §3): the search says so in a notice.
struct NoEmb;

impl enigma_mcp::embed::Embedder for NoEmb {
    fn embed(&self, _: &[&str]) -> enigma_mcp::error::Result<Vec<Vec<f64>>> {
        Err(enigma_mcp::error::Error::vault("no small model"))
    }
}

/// A number in [0, 1) from a seed: the fixture is generated, and the same in every run.
fn noise(seed: u64) -> f32 {
    ((seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) % 10_000) as f32 / 10_000.0
}

/// The vault of DC-32 with its store, FAKE giving each query a vector of its own, and a fact for every third note.
fn shelves() -> Fix {
    let mut f = Fix::new(&[]);
    f.serve();
    f.rig.behave(json!({}));
    let (model, mut n, mut facts) = (f.model(), 0u64, vec![]);
    for (folder, notes, changed, unread, documents) in SHELVES {
        for i in 0..notes {
            n += 1;
            let rel = format!("{folder}/n{i:02}.md");
            let word = |k: u64| WORDS[((n * (k + 2) + k * k) % 10) as usize];
            write_file(f.vault.path(), &rel, &format!("# Note {n}\n\nAbout the {} and the {}.\n\n## More\n\nAlso the {}.\n", word(0), word(1), word(2)));
            if i >= notes - unread {
                continue;
            }
            let vector: Vec<f32> = (0..4).map(|k| noise(n * 4 + k) * 1.3 - 0.3).collect();
            f.store_or(&rel, &model, &[], &vector);
            if i < changed {
                write_file(f.vault.path(), &rel, &format!("# Note {n}\n\nRewritten about the {}.\n", word(1)));
            }
            if n % 3 == 0 {
                facts.push(json!({"id": format!("f{n}"), "fact": format!("Note {n} was checked"), "sources": [{"path": rel, "anchor": "s1", "first_seen": "2026-01-01"}]}));
            }
        }
        for k in 0..documents as u64 {
            let rel = format!("{folder}/d{k}.txt");
            write_file(f.vault.path(), &rel, &format!("document {k} of {folder}"));
            // FAKE's vectors have only positive parts, so a vector whose parts are alike lies near every query
            let vector: Vec<f32> = (0..4).map(|j| 0.5 + 0.3 * noise(1000 + n * 8 + k * 4 + j)).collect();
            store_doc(&f, &rel, &[(&format!("A unit about the {} and the {}.", WORDS[k as usize], WORDS[k as usize + 5]), &vector)]);
        }
    }
    write_file(&f.rig.state, enigma_mcp::facts::FILE, &Value::Array(facts).to_string());
    f
}

fn asked(f: &Fix, emb: &dyn enigma_mcp::embed::Embedder, query: &str, folder: Option<&str>, limit: i64) -> Vec<Value> {
    let v = Vault::open(f.vault.path()).unwrap();
    search::hybrid_with(&v, &f.rig.state, emb, query, None, folder, limit, &Hints::default()).unwrap()
}

fn is_document(hit: &Value) -> bool {
    hit["kind"] == documents::KIND
}

fn notes_of(hits: &[Value]) -> Vec<Value> {
    hits.iter().filter(|h| !is_document(h)).cloned().collect()
}

/// The same switches with one more.
fn and(sw: &Value, key: &str, value: &str) -> Value {
    let mut sw = sw.clone();
    sw[key] = json!(value);
    sw
}

#[test]
fn documents_dc_32() {
    let f = shelves();
    let queries = [
        "harbour", "ledger", "copper", "signal", "ferry", "meadow", "orchard granite", "lantern tariff", "harbour ferry signal", "About the", "Also the copper",
        "Rewritten", "zzz", "quarterly plan", "windlass", "what did we decide", "xylophone", "a unit", "checked", "tide tables",
    ];
    let lane = json!({"search_lane": "on"});
    let (small, none) = (common::FnEmb(word_vec), NoEmb);
    let mut settings: Vec<(Value, &dyn enigma_mcp::embed::Embedder)> = vec![];
    for router in ["off", "shadow", "on", "all"] {
        for cache in ["off", "on"] {
            settings.push((and(&and(&lane, "router", router), "search_cache", cache), &small));
        }
    }
    settings.push((and(&lane, "facts", "on"), &small));
    settings.push((and(&and(&lane, "facts", "on"), "router", "on"), &small));
    settings.push((lane.clone(), &none));
    settings.push((and(&lane, "router", "on"), &none));
    // 35: the note lane from the store in place of the small model, which is never asked
    for router in ["off", "shadow", "on", "all"] {
        settings.push((and(&and(&lane, "router", router), "note_lane", "on"), &none));
    }
    settings.push((and(&and(&and(&lane, "router", "on"), "note_lane", "on"), "search_cache", "on"), &none));
    let limits = [1, 3, 10, 20, -3];
    let (mut turn, mut held, mut pushed, mut led, mut alone, mut facts, mut unanchored) = (0, 0, 0, 0, 0, 0, 0);
    for (sw, emb) in &settings {
        // (documents off, documents on) of one search, and the lane's log line of each
        let both = |query: &str, folder: Option<&str>, limit: i64| {
            let _ = std::fs::remove_file(f.rig.state.join(enigma_mcp::lane::LOG));
            switches(&f, sw.clone());
            let off = asked(&f, *emb, query, folder, limit);
            switches(&f, and(sw, "documents", "on"));
            (off, asked(&f, *emb, query, folder, limit), f.log())
        };
        for query in queries {
            for folder in [None, Some("Notes"), Some("Small"), Some("Mixed")] {
                let case = format!("{sw} {query:?} in {folder:?}");
                let (off, on, lines) = both(query, folder, WHOLE);
                assert_eq!(notes_of(&on), off, "{case}: the notes with documents on are the notes with documents off");
                let bare = |line: &Value| json!([line["mode"], line["used"], line["reason"], line["hits"]]);
                assert_eq!((bare(&lines[0]), lines[0]["used"] == true), (bare(&lines[1]), true), "{case}: the lane is used both ways and its log counts the same notes");
                assert!(on.iter().filter(|h| is_document(h)).all(|h| h.get("why").is_none_or(|why| why == &json!(["passages"]))), "{case}: {on:?}");
                held += usize::from(on.len() > off.len());
                facts += off.iter().filter(|h| h.get("facts").is_some()).count();
                unanchored += off.iter().filter(|h| h.get("anchors").is_none()).count();
                turn += 1;
                let limit = limits[turn % limits.len()];
                let (cut_off, cut_on, _) = both(query, folder, limit);
                assert_eq!(paths(&cut_on), search::slice(paths(&on), limit), "{case} limit {limit}: the cut comes after the documents are put in");
                let notes = notes_of(&cut_on);
                // a negative limit drops from the end of the list with its documents, so there the shorter list is the other one
                let (short, long) = if limit < 0 { (&cut_off, &notes) } else { (&notes, &cut_off) };
                assert_eq!(short[..], long[..short.len().min(long.len())], "{case} limit {limit}: the notes are the first notes of the result without documents");
                if limit >= 0 && notes.len() == cut_on.len() {
                    assert_eq!(cut_on, cut_off, "{case} limit {limit}: no document, so the same result");
                }
                if limit > 0 && (cut_on.len() as i64) < limit {
                    assert_eq!(notes, cut_off, "{case} limit {limit}: nothing was cut, so every note is there");
                }
                pushed += usize::from(limit > 0 && notes.len() < cut_off.len());
                led += usize::from(cut_on.len() > 1 && is_document(&cut_on[0]) && cut_on[0].get("notice").is_none() && cut_on.iter().any(|h| h.get("notice").is_some()));
                alone += usize::from(!cut_on.is_empty() && notes.is_empty() && cut_on[0].get("notice").is_some());
            }
        }
    }
    assert!(held > 0 && pushed > 0 && led > 0, "{held} results held a document, in {pushed} a document left a note out, in {led} a document stood before the noticed note");
    assert!(alone > 0, "{alone} results held documents only, the notice on the first");
    assert!(facts > 0 && unanchored > 0, "{facts} hits with facts, {unanchored} notes placed by the small model");
}

#[test]
fn documents_dc_32_no_note_row() {
    let mut f = Fix::new(&[("Notes/boat.md", "# Boat\n\nThe windlass is on the foredeck.\n")]);
    write_file(f.vault.path(), "Notes/manual.txt", "The windlass lifts the anchor.");
    f.serve();
    store_doc(&f, "Notes/manual.txt", &[("The windlass lifts the anchor.", &Q)]);
    f.switch("on");
    let off = plain(&f, "windlass");
    on(&f);
    assert_eq!(plain(&f, "windlass"), off, "no note's row may score: the lane is not used, with documents or without");
    assert!(off[0]["notice"].as_str().unwrap().contains("meaning search over passages was not used"), "{off:?}");
}

// ------------------------------------------------------------------ nothing leaves this machine

const NOTEMARK: &str = "NOTEMARK-7731";
const DOCMARK: &str = "DOCMARK-9942";
const CLAUDE_REPLY: &str = r#"{"type":"result","is_error":false,"result":"{\"entities\": [], \"relations\": [], \"exchanges\": [], \"focus\": []}","modelUsage":{"m":{}}}"#;

/// A command with no ENIGMA_ variable of this process.
fn clean(program: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
        cmd.env_remove(name);
    }
    cmd.stdin(std::process::Stdio::null());
    cmd
}

#[test]
fn documents_dc_25() {
    let f = Fix::new(&[
        ("Chats/sea.md", &chat(&[&format!("{NOTEMARK} how does a windlass work"), "It winds the chain."])),
        ("Claude/Sessions/2026-11-18 log.md", &format!("# Log\n\n{NOTEMARK} we fixed the windlass.\n")),
        ("Notes/plan.md", &format!("# Plan\n\n{NOTEMARK} ship it.\n")),
        ("Docs/secret.txt", &format!("{DOCMARK} the account number is in this file.\n")),
        ("Docs/secret.pdf", "%PDF secret"),
    ]);
    let stand = tempfile::tempdir().unwrap();
    let dir = stand.path().canonicalize().unwrap();
    // the night stores both documents' text in the state folder
    let program = conv(&dir, &format!("echo '{DOCMARK} from the scanned contract.'"));
    assert_eq!(cover(&night(&f.rig, &f.vault, Some(tools(&program)))), (2, 2, 2));
    for path in ["Docs/secret.txt", "Docs/secret.pdf"] {
        assert!(store(&f.rig).document_texts(path).unwrap()[0].1.contains(DOCMARK), "{path}");
    }
    // a claude that records every argument and prompt it is given
    let log = dir.join("prompts.log");
    let script = format!("#!/bin/bash\n{{ printf '%s\\n' \"$@\"; cat; echo; }} >> \"{}\"\nprintf '%s' '{CLAUDE_REPLY}'\n", log.display());
    let claude = stub_program(&dir, "claude", &script, "");
    enigma_mcp::profile::publish(&f.rig.state, "# Profile\n\n## Current focus\n- Boats.\n").unwrap();
    let snapshot = tempfile::tempdir().unwrap();
    let mut sw = json!({"seal": "on", "claude_bin": claude, "extractor_lane": "claude", "reread_snapshot": snapshot.path(), "documents": "on", "search_lane": "on"});
    for stage in ["reread", "keys_stage", "search_keys", "profile_refresh", "facts", "second_rating", "repo_briefs", "code_memory", "captions", "self_test"] {
        sw[stage] = json!("on");
    }
    // under full, since the night's stages do nothing under lite (20 §4); focus_edits keeps lite's value
    sw["focus_edits"] = json!("off");
    std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
    let (vault, state) = (f.vault.path().to_str().unwrap(), f.rig.state.to_str().unwrap());
    let stages = clean(env!("CARGO_BIN_EXE_enigma-night")).args(["stages", vault, "--state-dir", state, "--attended", "--minutes", "30"]).envs(f.rig.env()).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&stages.stdout), String::from_utf8_lossy(&stages.stderr));
    assert!(stages.status.success() && said.contains("self-test: "), "{said}");
    let packs: usize = said.split("re-read: ").nth(1).and_then(|rest| rest.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!(packs >= 1, "the re-read read its packs: {said}");
    let index = clean(common::bin()).args(["index", vault]).env("ENIGMA_VAULT_PATH", vault).env("ENIGMA_STATE_DIR", state).env("ENIGMA_EXTRACTOR", "claude").output().unwrap();
    assert!(index.status.success(), "{}{}", String::from_utf8_lossy(&index.stdout), String::from_utf8_lossy(&index.stderr));
    let prompts = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(prompts.contains(NOTEMARK), "the stand-in was called with the notes' text: {said}\n{prompts}");
    assert!(prompts.contains("--- the profile ---"), "the focus stage called it: {said}");
    assert!(prompts.contains("--- exchange t1 ---"), "the keys stage called it: {said}");
    let indexed: Value = serde_json::from_slice(&index.stdout).unwrap_or_default();
    assert_eq!(indexed["processed"], 3, "the index read the three notes and nothing else: {indexed}");
    assert!(!prompts.contains(DOCMARK) && !prompts.contains("secret"), "no document text and no document name in any prompt or argument");
    assert!(!said.contains(DOCMARK));
}

#[test]
fn documents_dc_25_self_test() {
    let mut f = Fix::new(&[("Chats/sea.md", &chat(&["How does a windlass work in a storm", "It winds the chain."]))]);
    f.serve();
    f.store("Chats/sea.md", &f.model(), &[("t1", &NEAR)]);
    // twelve documents nearer the probe than the chat itself: ranked, they would push it out of the first ten
    for i in 0..12 {
        let rel = format!("Docs/d{i}.txt");
        write_file(f.vault.path(), &rel, &format!("document {i}"));
        store_doc(&f, &rel, &[("a unit", &Q)]);
    }
    let v = Vault::open(f.vault.path()).unwrap();
    let later = SystemTime::now() + Duration::from_secs(60);
    let line = enigma_mcp::selftest::run(&v, &f.rig.state, f.helper.as_ref().unwrap(), later, "2026-11-19").unwrap();
    assert!(line.starts_with("self-test: 1 probe(s), 0 missed"), "{line}");
}
