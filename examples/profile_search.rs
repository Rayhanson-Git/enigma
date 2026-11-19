//! One warm search, stage by stage (release-candidate phase 2). Prints milliseconds only, never a query or path.
//! Usage: profile_search VAULT STATE QUESTIONS
use enigma_mcp::embed::{Bge, Embedder};
use enigma_mcp::search;
use enigma_mcp::switches::Switches;
use enigma_mcp::vault::Vault;
use serde_json::Value;
use std::path::Path;
use std::time::Instant;

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn ms<T>(n: usize, mut f: impl FnMut(usize) -> T) -> f64 {
    let clock = Instant::now();
    for i in 0..n {
        std::hint::black_box(f(i));
    }
    clock.elapsed().as_secs_f64() * 1000.0 / n as f64
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, state) = (Path::new(&a[0]), Path::new(&a[1]));
    let qs: Vec<String> = std::fs::read_to_string(&a[2])?.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter_map(|q| q["query"].as_str().map(String::from)).take(20).collect();
    let v = Vault::open(vault)?;
    let emb = Bge::load()?;
    let n = qs.len();
    for q in qs.iter().take(2) {
        search::hybrid(&v, state, &emb, q, None, None, 10)?; // warm the caches
    }
    let corpus = search::candidates(&v, None, None)?;
    let bytes: usize = corpus.iter().map(|(_, t)| t.len()).sum();
    println!("notes {}, text {} MB", corpus.len(), bytes / 1_000_000);
    println!("whole search            {:8.1} ms", ms(n, |i| search::hybrid(&v, state, &emb, &qs[i], None, None, 10).map(|h| h.len()).unwrap_or(0)));
    println!("  walk the vault        {:8.1} ms", ms(n, |_| search::walk(&v, None).map(|w| w.len()).unwrap_or(0)));
    println!("  walk + read notes     {:8.1} ms", ms(n, |_| search::candidates(&v, None, None).map(|c| c.len()).unwrap_or(0)));
    println!("  keyword rank          {:8.1} ms", ms(n, |i| search::rank(&corpus, &qs[i], 50).len()));
    println!("  note vectors (hashes) {:8.1} ms", ms(n, |_| search::note_vectors(&v, state, &emb, Some(&corpus), true).map(|x| x.len()).unwrap_or(0)));
    println!("  embed the query       {:8.1} ms", ms(n, |i| emb.embed(&[qs[i].as_str()]).map(|x| x.len()).unwrap_or(0)));
    println!("  archive list          {:8.1} ms", ms(n, |_| enigma_mcp::archive::archived(&v).len()));
    println!("  switch file (x1)      {:8.2} ms", ms(n * 10, |_| Switches::load(state).problems.len()));
    println!("  corpus clone          {:8.1} ms", ms(n, |_| corpus.clone().len()));
    // 22 §2 step 6: the excerpt of one anchored hit, over the long chats
    let chats: Vec<&(String, String)> = corpus.iter().filter(|(r, t)| enigma_mcp::passages::kind(r, Some(t)) == enigma_mcp::passages::Kind::Chat).collect();
    if !chats.is_empty() {
        println!("  passage excerpt (x1)  {:8.2} ms", ms(chats.len(), |i| search::passage_excerpt(&chats[i].1, &chats[i].0, "t41", &qs[i % n]).len()));
    }
    let (notes, text, words, counts) = enigma_mcp::note_cache::size();
    println!("note cache (04 §9): {notes} notes, {:.1} MB of text, {words} words, {counts} counts", text as f64 / 1e6);
    let rss = std::process::Command::new("/bin/ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output()?;
    println!("resident memory {} MB", String::from_utf8_lossy(&rss.stdout).trim().parse::<u64>().unwrap_or(0) / 1024);
    Ok(())
}
