//! The documents check (32) on a vault copy: how many files of each document type there are and what their
//! converters give, how many units the night embedded, and whether search finds the expected document.
//! Prints counts only; never a text, a question or a path. It reads the vault. For the questions it writes the
//! copy's switches.json, which it puts back as it was; its model server and its searches leave in the copy what
//! they leave in any state folder (helper.start.lock, helper.log, lines in search_lane.jsonl).
//! Usage: documents_check VAULT STATE [QUESTIONS]
//! (ENIGMA_PDFTOTEXT and ENIGMA_TEXTUTIL as the night has them; for QUESTIONS, one JSON object a line with
//! `query` and `path`, also the ENIGMA_EG2_* variables of 19 §3.1.)
use enigma_mcp::documents::{self, Failure, Tools, Type, doc_type};
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::search::{Hints, hybrid_with};
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TOP: usize = 10;

/// Per type: files, converted, failed, empty, cut, not downloaded, units.
#[derive(Default)]
struct Tally {
    files: usize,
    converted: usize,
    failed: usize,
    empty: usize,
    cut: usize,
    waiting: usize,
    units: usize,
    /// its converter could not be started
    no_program: bool,
}

fn convert(v: &Vault, tools: &Tools) -> Res<[Tally; 3]> {
    let mut tally: [Tally; 3] = Default::default();
    for (abs, rel) in enigma_mcp::search::walk_files(v, None, false)? {
        let Some(kind) = doc_type(&rel) else { continue };
        let t = &mut tally[kind as usize];
        t.files += 1;
        if enigma_mcp::guards::dataless(&abs) {
            t.waiting += 1; // reading it would fetch it
            continue;
        }
        match documents::text(&abs, kind, tools, documents::LIMIT) {
            Ok(taken) if taken.text.is_empty() => t.empty += 1,
            Ok(taken) => {
                t.converted += 1;
                t.cut += usize::from(taken.cut);
                t.units += documents::units(&taken.text, enigma_mcp::night_embed::MAX_CHARS).len();
            }
            Err(failure) => {
                t.failed += 1;
                t.no_program |= matches!(failure, Failure::NoProgram(..));
            }
        }
    }
    Ok(tally)
}

/// The questions through search_brain's search with documents on: (asked, expected document in the top 10, first).
fn ask(v: &Vault, state: &Path, questions: &Path) -> Res<(usize, usize, usize)> {
    let qs: Vec<Value> = std::fs::read_to_string(questions)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let emb = Bge::load()?;
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let file = state.join("switches.json");
    let before = std::fs::read(&file).ok();
    let mut sw: Value = before.as_deref().and_then(|b| serde_json::from_slice(b).ok()).filter(Value::is_object).unwrap_or(json!({}));
    sw["search_lane"] = json!("on");
    sw["documents"] = json!("on");
    std::fs::write(&file, sw.to_string())?;
    let started = helper::start(state, &s, Load::Text, SystemTime::now() + Duration::from_secs(120));
    let result = match &started {
        Err(fault) => Err(fault.to_string().into()),
        Ok(_) => (|| -> Res<(usize, usize, usize)> {
            let (mut top, mut first) = (0, 0);
            for q in &qs {
                let hits = hybrid_with(v, state, &emb, q["query"].as_str().unwrap_or_default(), None, None, TOP as i64, &Hints::default())?;
                let place = hits.iter().position(|hit| hit["path"] == q["path"]);
                top += usize::from(place.is_some());
                first += usize::from(place == Some(0));
            }
            Ok((qs.len(), top, first))
        })(),
    };
    if let Ok(h) = started {
        h.stop();
    }
    // the copy's switches are left as they were found
    match before {
        Some(bytes) => std::fs::write(&file, bytes)?,
        None => std::fs::remove_file(&file)?,
    }
    result
}

fn main() -> Res<()> {
    documents::stop_on_signals(); // an interrupted check leaves no converter behind (32 §2 step 6)
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        return Err("usage: documents_check VAULT STATE [QUESTIONS]".into());
    }
    let (vault, state) = (Path::new(&a[0]), Path::new(&a[1]));
    let v = Vault::open(vault)?;
    let tally = convert(&v, &Tools::from_env())?;
    println!("{:6} {:>7} {:>10} {:>7} {:>6} {:>5} {:>15} {:>7}", "type", "files", "converted", "failed", "empty", "cut", "not downloaded", "units");
    for (kind, t) in [Type::Pdf, Type::Rich, Type::Text].into_iter().zip(&tally) {
        println!("{:6} {:>7} {:>10} {:>7} {:>6} {:>5} {:>15} {:>7}", kind.name(), t.files, t.converted, t.failed, t.empty, t.cut, t.waiting, t.units);
        if t.no_program {
            println!("{}: its converter could not be started (ENIGMA_PDFTOTEXT, ENIGMA_TEXTUTIL)", kind.name());
        }
    }
    match enigma_mcp::lane::snapshot(state) {
        Err(why) => println!("store: {why}"),
        Ok(rows) => {
            let units: Vec<&str> = rows.iter().filter(|r| r.kind == documents::KIND).map(|r| r.path.as_str()).collect();
            println!("store: {} units embedded in {} documents", units.len(), units.iter().collect::<HashSet<_>>().len());
        }
    }
    if let Some(questions) = a.get(2) {
        let (n, top, first) = ask(&v, state, Path::new(questions))?;
        println!("questions: {n}; expected document in the top {TOP}: {top} ({}%); first: {first}", top * 100 / n.max(1));
    }
    Ok(())
}
