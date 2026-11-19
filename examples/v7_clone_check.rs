//! V7 exit tests on a clone of the vault copy (31 §1 bars 2-4). The claims are synthetic ("synthetic fact N"),
//! seeded on real chat exchanges of the clone's store; prints counts only.
//! Usage: v7_clone_check seed VAULT STATE QUESTIONS        (claims on exchanges, incl. the first 20 known-chat targets)
//!        v7_clone_check archive VAULT STATE QUESTIONS     (archive those targets, then look for their facts everywhere)
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::search::{Hints, hybrid_with};
use enigma_mcp::store::Store;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TARGETS: usize = 20;
const SPREAD: usize = 300;

fn targets(questions: &Path) -> Res<Vec<Value>> {
    let qs: Vec<Value> = std::fs::read_to_string(questions)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    Ok(qs.into_iter().filter(|q| q["set"] == "known-chat").take(TARGETS).collect())
}

fn seed(state: &Path, questions: &Path) -> Res<()> {
    let mut store = Store::open(state)?;
    if !store.claims()?.is_empty() || state.join("switches.json").exists() {
        return Err("seed only a fresh clone: it already has claims or a switch file".into());
    }
    let rows: Vec<(String, String)> = {
        let mut x: Vec<(String, String)> = store.exchanges()?.into_iter().filter(|(_, a)| a.starts_with('t') && !a.contains('.')).collect();
        x.sort();
        x
    };
    let step = (rows.len() / SPREAD).max(1);
    let mut n = 0;
    for (i, (p, a)) in rows.iter().step_by(step).take(SPREAD).enumerate() {
        // every tenth claim restates the one before it on another exchange
        let text = if i % 10 == 9 { format!("synthetic fact {}", n - 1) } else { format!("synthetic fact {n}") };
        store.put_keys(p, a, &[("claim".into(), text, format!("seed-{i}"))])?;
        n += 1;
    }
    let qs = targets(questions)?;
    for (i, q) in qs.iter().enumerate() {
        let (p, a) = (q["path"].as_str().unwrap_or_default(), q["anchor"].as_str().unwrap_or_default());
        // a target fact only in the target, and one also stated on a live seeded exchange
        let shared = format!("synthetic fact {}", i * 3);
        store.put_keys(p, a, &[("claim".into(), format!("synthetic target fact {i}"), format!("t-{i}")), ("claim".into(), shared, format!("s-{i}"))])?;
    }
    println!("seeded {n} spread claims and {} target exchanges", qs.len());
    Ok(())
}

fn archive(vault: &Path, st: &Path, questions: &Path) -> Res<()> {
    if st.join("switches.json").exists() || st.join("archive-approved.txt").exists() {
        return Err("run on a fresh clone".into());
    }
    let v = Vault::open(vault)?;
    let qs = targets(questions)?;
    std::fs::write(st.join("archive-approved.txt"), qs.iter().map(|q| format!("{}\n", q["id"].as_str().unwrap_or_default())).collect::<String>())?;
    let emb = Bge::load()?;
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(st, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    let result = (|| -> Res<()> {
        let search = |sw: Value, scope: Option<&str>, q: &str| -> Res<Vec<Value>> {
            std::fs::write(st.join("switches.json"), sw.to_string())?;
            Ok(hybrid_with(&v, st, &emb, q, None, None, 10, &Hints { scope: scope.map(String::from), ..Default::default() })?)
        };
        let on = json!({"search_lane": "on", "router": "on", "facts": "on"});
        let shows_target = |hits: &[Value]| hits.iter().flat_map(|h| h["facts"].as_array().cloned().unwrap_or_default()).filter(|f| f["fact"].as_str().unwrap_or("").starts_with("synthetic target fact")).count();
        let mut before = 0;
        for q in &qs {
            before += shows_target(&search(on.clone(), None, q["query"].as_str().unwrap_or_default())?);
        }
        // archived with the facts switch off: restated targets would otherwise be protected (31 §4)
        std::fs::write(st.join("switches.json"), "{}")?;
        let listed = enigma_mcp::archive::propose(&v, st, true, "2026-11-19")?;
        let archived: HashSet<(String, String)> = enigma_mcp::archive::archived(&v);
        let asked: Vec<&Value> = qs.iter().filter(|q| archived.contains(&(q["path"].as_str().unwrap_or_default().to_string(), q["anchor"].as_str().unwrap_or_default().to_string()))).collect();
        // the target-only facts of the archived targets: these must never be shown
        let hidden: HashSet<String> = qs
            .iter()
            .enumerate()
            .filter(|(_, q)| archived.contains(&(q["path"].as_str().unwrap_or_default().to_string(), q["anchor"].as_str().unwrap_or_default().to_string())))
            .map(|(i, _)| format!("synthetic target fact {i}"))
            .collect();
        println!("targets {}, archived {} (the rest protected), target facts shown before archiving {before}", qs.len(), listed.len());
        let modes: [(&str, Value, Option<&str>); 5] = [
            ("router off", json!({"search_lane": "on", "facts": "on"}), None),
            ("router on", on.clone(), None),
            ("router all", json!({"search_lane": "on", "router": "all", "facts": "on"}), None),
            ("scope chats", on.clone(), Some("chats")),
            ("scope code", json!({"search_lane": "on", "router": "on", "facts": "on", "code_memory": "on"}), Some("code")),
        ];
        for (name, sw, scope) in modes {
            let (mut leaks, mut from_archived, mut shared) = (0, 0, 0);
            for q in &asked {
                let hits = search(sw.clone(), scope, q["query"].as_str().unwrap_or_default())?;
                for f in hits.iter().flat_map(|h| h["facts"].as_array().cloned().unwrap_or_default()) {
                    let src = f["source"].as_str().unwrap_or_default();
                    let (p, a) = src.rsplit_once('#').unwrap_or((src, ""));
                    from_archived += usize::from(archived.contains(&(p.to_string(), a.to_string())));
                    leaks += usize::from(hidden.contains(f["fact"].as_str().unwrap_or("")));
                    shared += usize::from(f["fact"].as_str().unwrap_or("").starts_with("synthetic fact"));
                }
            }
            println!("{name}: archived targets' own facts shown {leaks}; facts shown from an archived source {from_archived}; shared facts shown from their live source {shared} (over {} archived targets)", asked.len());
        }
        Ok(())
    })();
    h.stop();
    let _ = std::fs::remove_file(st.join("switches.json"));
    result
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, state, questions) = (Path::new(&a[1]), Path::new(&a[2]), Path::new(&a[3]));
    match a[0].as_str() {
        "seed" => seed(state, questions),
        "archive" => archive(vault, state, questions),
        other => Err(format!("unknown mode {other}").into()),
    }
}
