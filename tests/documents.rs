//! acceptance/documents.yaml
#![cfg(unix)]
mod common;
use common::fake_server::{Rig, alive};
use common::lane_rig::chat;
use common::{stub_program, write_file};
use enigma_mcp::documents::{self, CAP, Failure, Tools, Type, doc_type};
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::night_embed::{self, Cover, Docs, Options, Report, conclude};
use enigma_mcp::store::{Row, Store, window_hash};
use enigma_mcp::vault::Vault;
use serde_json::json;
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
    let o = Options { deadline, text_only: false, critical: &|| false, tools: media, documents };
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
    let again = night(&rig, &vault, None);
    assert_eq!(store(&rig).document_texts(LIST).unwrap().len(), 1, "rows and texts of an earlier night stay");
    assert_eq!(store(&rig).rows(REPORT).unwrap().len(), 1);
    assert_eq!((again.other, runs(rig.dir.path()).len(), again.embedded), (4, 1, 0), "switched off: nothing is converted");
}

/// The enigma-night program on this rig, with CONV as its PDF converter.
fn night_program(rig: &Rig, vault: &TempDir, program: &Path) -> String {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
        cmd.env_remove(name);
    }
    cmd.envs(rig.env()).env("ENIGMA_PDFTOTEXT", program).arg("embed").arg(vault.path()).arg("--attended").arg("--state-dir").arg(&rig.state);
    String::from_utf8_lossy(&cmd.stdin(std::process::Stdio::null()).output().unwrap().stdout).into_owned()
}

#[test]
fn documents_dc_15_program() {
    let (rig, vault) = (Rig::new(), doc_vault());
    let program = conv(rig.dir.path(), TWO_PARAGRAPHS);
    std::fs::create_dir_all(&rig.state).unwrap();
    let off = night_program(&rig, &vault, &program);
    assert!(off.contains("embed: not embedded: 3 other files") && !off.contains("documents"), "{off}");
    std::fs::write(rig.state.join("switches.json"), r#"{"documents": "on"}"#).unwrap();
    let on = night_program(&rig, &vault, &program);
    assert!(on.contains("embed: coverage documents 2 of 2 files (100.0%), 2 windows; 0 without text, 0 failed, 0 cut"), "{on}");
    assert_eq!(runs(rig.dir.path()).len(), 1, "ENIGMA_PDFTOTEXT names the converter");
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
    let second = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((second.embedded, cover(&second), second.left, runs(rig.dir.path()).len()), (1, (1, 1, 3), 0, 1), "from the stored text: no second conversion");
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
    // not downloaded: counted, not read, its rows kept (list.csv is the first document of the walk)
    let before = store(&rig).note_hash(LIST).unwrap();
    write_file(vault.path(), LIST, "name,amount\nbuoy,7\n");
    faults::arm("dataless", Fault::Os(0), 1);
    let waiting = night(&rig, &vault, Some(tools(&program)));
    faults::reset();
    assert_eq!((waiting.unreadable, waiting.left, store(&rig).note_hash(LIST).unwrap()), (1, 0, before));
    assert_eq!(store(&rig).document_texts(LIST).unwrap(), pairs(&[("d1", "name,amount\nharbour,42")]));
    let read = night(&rig, &vault, Some(tools(&program)));
    assert_eq!((read.unreadable, store(&rig).document_texts(LIST).unwrap()), (0, pairs(&[("d1", "name,amount\nbuoy,7")])));
    // a converter that outlasts the deadline: the first document is stopped there, the second waits for the next night
    let (rig, vault) = (Rig::new(), tempfile::tempdir().unwrap());
    write_file(vault.path(), "Note.md", "# Note\n\nShip it.\n");
    for name in ["Docs/a.pdf", "Docs/b.pdf"] {
        write_file(vault.path(), name, name);
    }
    let slow = conv(rig.dir.path(), "sleep 30");
    let cut_short = night_until(&rig, &vault, Some(tools(&slow)), SystemTime::now() + Duration::from_secs(6));
    let docs = cut_short.documents.clone().unwrap();
    assert_eq!((docs.failed, docs.waiting, cut_short.left, cut_short.stopped.as_deref()), (1, 1, 1, Some("the deadline has passed")));
    let fast = conv(rig.dir.path(), "echo Some text.");
    let next = night(&rig, &vault, Some(tools(&fast)));
    assert_eq!((cover(&next), next.left), ((2, 2, 2), 0));
}
