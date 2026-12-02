//! V6 exit test 3, archived half (30 §1, 29 §1), on a clone of the vault copy: archive real exchanges that the
//! known-chat questions target, then search for them under every router mode and scope. Writes only into the
//! clone given; prints counts only. Usage: archive_check VAULT STATE QUESTIONS (ENIGMA_EG2_* set).
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::search::{Hints, hybrid_with};
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CANDIDATES: usize = 20;

/// Hits that return an archived exchange: by its anchor, or by an excerpt that only its words hold.
fn leaks(hits: &[Value], archived: &HashSet<(String, String)>, units: &[(String, String)]) -> usize {
    hits.iter()
        .filter(|h| {
            let path = h["path"].as_str().unwrap_or_default();
            let anchored = h["anchors"].as_array().is_some_and(|a| a.iter().any(|x| archived.contains(&(path.to_string(), x.as_str().unwrap_or_default().to_string()))));
            let ex = h["excerpt"].as_str().unwrap_or_default();
            let from_archived = ex.chars().count() >= 20 && units.iter().any(|(id, t)| id.starts_with(&format!("{path}#")) && t.contains(ex));
            anchored || (from_archived && h.get("archived").is_none())
        })
        .count()
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, st, questions) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]));
    if st.join("switches.json").exists() || st.join("archive-approved.txt").exists() || vault.join("Claude/Archive.md").exists() {
        return Err("run on a fresh clone: no switches.json, no approvals, no archive list".into());
    }
    let v = Vault::open(vault)?;
    let qs: Vec<Value> = std::fs::read_to_string(questions)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let qs: Vec<&Value> = qs.iter().filter(|q| q["set"] == "known-chat").take(CANDIDATES).collect();
    std::fs::write(st.join("archive-approved.txt"), qs.iter().map(|q| format!("{}\n", q["id"].as_str().unwrap_or_default())).collect::<String>())?;
    let emb = Bge::load()?;
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(st, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    let result = (|| -> Res<()> {
        let search = |sw: Value, scope: Option<&str>, q: &str| -> Res<Vec<Value>> {
            std::fs::write(st.join("switches.json"), sw.to_string())?;
            Ok(hybrid_with(&v, st, &emb, q, None, None, 10, &Hints { scope: scope.map(String::from), ..Default::default() })?)
        };
        let target = |q: &Value| (q["path"].as_str().unwrap_or_default().to_string(), q["anchor"].as_str().unwrap_or_default().to_string());
        let on = json!({"search_lane": "on", "router": "on"});
        let mut before = 0;
        for q in &qs {
            let hits = search(on.clone(), None, q["query"].as_str().unwrap_or_default())?;
            let (p, an) = target(q);
            before += usize::from(hits.iter().any(|h| h["path"] == p.as_str() && h["anchors"].as_array().is_some_and(|x| x.iter().any(|y| y == an.as_str()))));
        }
        let listed = enigma_mcp::archive::propose(&v, st, true, "2026-11-18")?;
        let archived = enigma_mcp::archive::archived(&v);
        let units = enigma_mcp::archive::units(&v, &archived);
        let asked: Vec<&&Value> = qs.iter().filter(|q| archived.contains(&target(q))).collect();
        println!("candidates {}, listed {} (others protected), found by anchor before archiving {before}/{}", qs.len(), listed.len(), qs.len());
        let modes: [(&str, Value, Option<&str>); 6] = [
            ("router off", json!({"search_lane": "on"}), None),
            ("router shadow", json!({"search_lane": "on", "router": "shadow"}), None),
            ("router on", on.clone(), None),
            ("router all", json!({"search_lane": "on", "router": "all"}), None),
            ("scope chats", on.clone(), Some("chats")),
            ("scope code", json!({"search_lane": "on", "router": "on", "code_memory": "on"}), Some("code")),
        ];
        for (name, sw, scope) in modes {
            let mut n = 0;
            for q in &asked {
                n += leaks(&search(sw.clone(), scope, q["query"].as_str().unwrap_or_default())?, &archived, &units);
            }
            println!("{name}: hits returning an archived exchange {n} (over {} archived questions)", asked.len());
        }
        let mut found = 0;
        for q in &asked {
            let hits = search(on.clone(), Some("archive"), q["query"].as_str().unwrap_or_default())?;
            found += usize::from(hits.iter().any(|h| h["archived"] == true && (h["path"].as_str().unwrap_or_default(), h["anchors"][0].as_str().unwrap_or_default()) == (target(q).0.as_str(), target(q).1.as_str())));
        }
        println!("scope archive (on purpose): found {found}/{}", asked.len());
        Ok(())
    })();
    h.stop();
    let _ = std::fs::remove_file(st.join("switches.json"));
    result
}
