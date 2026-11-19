//! V6 exit test 2 and bar 3 (30 §1): the same questions through plain search under several switch sets, in one
//! warm process, an arm with no small model at all, and three with a note lane from the passage store in its place
//! (`search_check`). Prints counts and times only; runs on a private copy of STATE.
//! Usage: toolshed_check VAULT STATE QUESTIONS... (ENIGMA_EG2_* set).
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::Settings;
use enigma_mcp::vault::Vault;
use serde_json::Value;
use std::path::Path;

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [vault, state, files @ ..] = a.as_slice() else {
        return Err("usage: toolshed_check VAULT STATE QUESTIONS...".into());
    };
    let v = Vault::open(Path::new(vault))?;
    let mut qs: Vec<Value> = vec![];
    for f in files {
        for l in std::fs::read_to_string(f)?.lines().filter(|l| !l.trim().is_empty()) {
            qs.push(serde_json::from_str(l)?);
        }
    }
    let emb = Bge::load()?;
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    for line in enigma_mcp::search_check::check(&v, Path::new(state), &s, &emb, &qs)? {
        println!("{line}");
    }
    Ok(())
}
