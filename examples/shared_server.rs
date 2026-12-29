//! The night and the day share one model server (22 §3, 19 §3): searches run while `enigma-night embed` works.
//! Prints counts only. Usage: shared_server VAULT STATE QUESTIONS SECONDS (switches set in STATE by the caller).
use enigma_mcp::embed::Bge;
use enigma_mcp::search::hybrid;
use enigma_mcp::vault::Vault;
use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn servers() -> usize {
    let out = std::process::Command::new("/bin/ps").args(["-Ao", "args="]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    out.lines().filter(|l| l.split_whitespace().next().is_some_and(|w| w.ends_with("/llama-server"))).count()
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, st, questions, secs) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]), a[3].parse::<u64>()?);
    let v = Vault::open(vault)?;
    let emb = Bge::load()?;
    let qs: Vec<Value> = std::fs::read_to_string(questions)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let clock = Instant::now();
    let (mut n, mut answered, mut lane, mut most) = (0usize, 0usize, 0usize, 0usize);
    while clock.elapsed() < Duration::from_secs(secs) {
        let q = &qs[n % qs.len()];
        n += 1;
        let hits = hybrid(&v, st, &emb, q["query"].as_str().unwrap_or(""), None, None, 10)?;
        // an item that holds only a notice is no answer
        answered += usize::from(hits.iter().any(|h| h.get("path").is_some()));
        lane += usize::from(hits.iter().any(|h| h.get("anchors").is_some()));
        most = most.max(servers());
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("searches {n}, answered {answered}, used the passage lane {lane}, most model servers at once {most}");
    Ok(())
}
