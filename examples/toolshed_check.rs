//! V6 exit test 2 and bar 3 (30 §1): the same questions through plain search under several switch sets, in one
//! warm process. Prints counts and times only. Usage: toolshed_check VAULT STATE QUESTIONS... (ENIGMA_EG2_* set).
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::search::hybrid;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TOP: usize = 10;

fn arms() -> Vec<(&'static str, Value)> {
    vec![
        ("V5", json!({"search_lane": "on"})),
        ("all lanes", json!({"search_lane": "on", "router": "all"})),
        ("router", json!({"search_lane": "on", "router": "on"})),
    ]
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, state) = (Path::new(&a[0]), Path::new(&a[1]));
    let v = Vault::open(vault)?;
    if state.join("switches.json").exists() {
        return Err("the state already has a switches.json; run on a clone without one".into());
    }
    let mut qs: Vec<Value> = vec![];
    for f in &a[2..] {
        for l in std::fs::read_to_string(f)?.lines().filter(|l| !l.trim().is_empty()) {
            qs.push(serde_json::from_str(l)?);
        }
    }
    let emb = Bge::load()?;
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(state, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    let result = (|| -> Res<()> {
        let mut table: Vec<(&str, Vec<Option<usize>>, f64)> = vec![];
        for (name, sw) in arms() {
            std::fs::write(state.join("switches.json"), sw.to_string())?;
            for q in qs.iter().take(5) {
                hybrid(&v, state, &emb, q["query"].as_str().unwrap_or_default(), None, None, TOP as i64)?; // warm
            }
            let clock = Instant::now();
            let mut ranks = vec![];
            for q in &qs {
                let hits = hybrid(&v, state, &emb, q["query"].as_str().unwrap_or_default(), None, None, TOP as i64)?;
                ranks.push(hits.iter().position(|h| h["path"] == q["path"]));
            }
            table.push((name, ranks, clock.elapsed().as_secs_f64() * 1000.0 / qs.len().max(1) as f64));
        }
        let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, q) in qs.iter().enumerate() {
            groups.entry(q["set"].as_str().unwrap_or("?")).or_default().push(i);
        }
        print!("{:16} {:>4}", "set", "n");
        for (name, ..) in &table {
            print!(" | {name:>10} top10 1st");
        }
        println!();
        for (set, idx) in &groups {
            print!("{set:16} {:>4}", idx.len());
            for (_, r, _) in &table {
                let top = idx.iter().filter(|&&i| r[i].is_some()).count();
                let first = idx.iter().filter(|&&i| r[i] == Some(0)).count();
                print!(" | {:>16} {:>3}", top, first);
            }
            println!();
        }
        print!("{:21}", "ms a query");
        for (_, _, ms) in &table {
            print!(" | {ms:>20.0}");
        }
        println!();
        Ok(())
    })();
    h.stop();
    let _ = std::fs::remove_file(state.join("switches.json"));
    result
}
