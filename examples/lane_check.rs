//! Exit test 5 of release V2 (22 §2): the generated known-item queries and the short-note questions, through
//! the real search with the passage lane off and then on. Prints counts only; never a question or a path.
//! Usage: lane_check VAULT STATE QUESTIONS (with the ENIGMA_EG2_* variables of 19 §3.1 set).
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::passages::{Kind, kind};
use enigma_mcp::search::hybrid;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TOP: usize = 10;

fn ranks(v: &Vault, state: &Path, emb: &Bge, qs: &[Value], mode: &str) -> Res<(Vec<Option<usize>>, f64)> {
    std::fs::write(state.join("switches.json"), json!({"search_lane": mode}).to_string())?;
    let clock = Instant::now();
    let mut out = Vec::new();
    for q in qs {
        let hits = hybrid(v, state, emb, q["query"].as_str().unwrap_or_default(), None, None, TOP as i64)?;
        out.push(hits.iter().position(|h| h["path"] == q["path"]));
    }
    Ok((out, clock.elapsed().as_secs_f64() * 1000.0 / qs.len().max(1) as f64))
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, state, questions) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]));
    let v = Vault::open(vault)?;
    // the run writes its own switches.json and removes it: an owner's file there would be lost
    if state.join("switches.json").exists() {
        return Err("the state already has a switches.json; run on a clone without one".into());
    }
    let qs: Vec<Value> = std::fs::read_to_string(questions)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let emb = Bge::load()?;
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(state, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    let result = (|| -> Res<()> {
        ranks(&v, state, &emb, &qs[..3], "off")?; // warm both caches
        let (off, off_ms) = ranks(&v, state, &emb, &qs, "off")?;
        let (on, on_ms) = ranks(&v, state, &emb, &qs, "on")?;
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, q) in qs.iter().enumerate() {
            groups.entry(q["set"].as_str().unwrap_or("?").to_string()).or_default().push(i);
            let text = std::fs::read_to_string(vault.join(q["path"].as_str().unwrap_or_default())).unwrap_or_default();
            if kind(q["path"].as_str().unwrap_or_default(), Some(&text)) != Kind::Chat {
                groups.entry("short-note (target not a chat)".into()).or_default().push(i);
            }
        }
        println!("{:32} {:>5} {:>10} {:>10} {:>9} {:>9} {:>6}", "set", "n", "off top10", "on top10", "off 1st", "on 1st", "lost");
        for (name, idx) in &groups {
            let top = |r: &[Option<usize>]| idx.iter().filter(|&&i| r[i].is_some()).count();
            let first = |r: &[Option<usize>]| idx.iter().filter(|&&i| r[i] == Some(0)).count();
            let lost = idx.iter().filter(|&&i| off[i].is_some() && on[i].is_none()).count();
            println!("{name:32} {:>5} {:>10} {:>10} {:>9} {:>9} {:>6}", idx.len(), top(&off), top(&on), first(&off), first(&on), lost);
        }
        println!("ms a query: off {off_ms:.0}, on {on_ms:.0}");
        Ok(())
    })();
    h.stop();
    let _ = std::fs::remove_file(state.join("switches.json"));
    result
}
