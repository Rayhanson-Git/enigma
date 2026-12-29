//! Bake-off harness for the proof sheet (roadmap V0): passage search with EmbeddingGemma 2 through `llama-server`
//! against today's hybrid search and against the small model on the same passages. A measuring tool, not part of
//! the binary. Run it through `dev/staged-test.sh` on a vault copy; the question set and results stay outside git.
use enigma_mcp::embed::{Bge, Embedder};
use enigma_mcp::passages::{Kind, kind, split};
use enigma_mcp::search::{candidates, hybrid, rank, rrf};
use enigma_mcp::vault::Vault;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const QUERY_PREFIX: &str = "task: search result | query: ";
const WHOLE: usize = 10_000_000; // one passage per exchange or note
const DEPTH: usize = 20;

struct Args(HashMap<String, String>);

impl Args {
    fn parse() -> (String, Args) {
        let mut it = std::env::args().skip(1);
        let cmd = it.next().unwrap_or_default();
        let rest: Vec<String> = it.collect();
        let pairs = rest.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].trim_start_matches("--").to_string(), c[1].clone()));
        (cmd, Args(pairs.collect()))
    }

    fn get(&self, key: &str) -> Res<&str> {
        self.0.get(key).map(String::as_str).ok_or_else(|| format!("missing --{key}").into())
    }

    fn num(&self, key: &str, default: usize) -> usize {
        self.0.get(key).and_then(|v| v.parse().ok()).unwrap_or(default)
    }
}

struct Row {
    path: String,
    anchor: String,
    text: String,
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// Every passage of the vault at one window size, in walk order.
fn passages(corpus: &[(String, String)], max_chars: usize) -> Vec<Row> {
    let mut rows = vec![];
    for (path, text) in corpus {
        rows.extend(split(path, text, max_chars).into_iter().map(|p| Row { path: path.clone(), anchor: p.anchor, text: p.text }));
    }
    rows
}

/// The text a model is given for a passage: EmbeddingGemma wants `title: … | text: …`, the small model the bare text.
fn document(model: &str, row: &Row) -> String {
    if model == "eg2" { format!("title: {} | text: {}", stem(&row.path), row.text) } else { row.text.clone() }
}

fn key(model: &str, text: &str) -> String {
    Sha256::digest(format!("{model}\n{text}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn open_cache(path: &str) -> Res<Connection> {
    let db = Connection::open(path)?;
    db.execute("CREATE TABLE IF NOT EXISTS vec (key TEXT PRIMARY KEY, v BLOB NOT NULL)", [])?;
    Ok(db)
}

fn cached(db: &Connection, key: &str) -> Res<Option<Vec<f32>>> {
    let mut q = db.prepare_cached("SELECT v FROM vec WHERE key = ?1")?;
    let mut rows = q.query([key])?;
    let Some(row) = rows.next()? else { return Ok(None) };
    let blob: Vec<u8> = row.get(0)?;
    Ok(Some(blob.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()))
}

/// Stores a vector as unit-length f32, so a dot product is the cosine.
fn store(db: &Connection, key: &str, v: &[f64]) -> Res<()> {
    let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    let blob: Vec<u8> = v.iter().flat_map(|x| ((x / norm) as f32).to_le_bytes()).collect();
    db.execute("INSERT OR REPLACE INTO vec (key, v) VALUES (?1, ?2)", rusqlite::params![key, blob])?;
    Ok(())
}

/// One `/v1/embeddings` call: the vectors and the prompt tokens the server counted.
fn server_embed(url: &str, texts: &[&str]) -> Res<(Vec<Vec<f64>>, u64)> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(900))).build().into();
    let body = serde_json::to_vec(&json!({"input": texts, "encoding_format": "float"}))?;
    let mut resp = agent.post(&format!("{url}/v1/embeddings")).header("Content-Type", "application/json").send(&body[..])?;
    let out: Value = serde_json::from_slice(&resp.body_mut().with_config().limit(u64::MAX).read_to_vec()?)?;
    let data = out["data"].as_array().ok_or("no data in the server's reply")?;
    let vecs = data.iter().map(|d| d["embedding"].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()).collect();
    Ok((vecs, out["usage"]["prompt_tokens"].as_u64().unwrap_or(0)))
}

/// Embeds every passage that is not in the cache yet; safe to stop and run again.
fn embed(a: &Args) -> Res<()> {
    let (model, max_chars, batch) = (a.get("model")?, a.num("max-chars", 3500), a.num("batch", 8));
    let url = a.0.get("url").cloned().unwrap_or_else(|| "http://127.0.0.1:18931".into());
    let v = Vault::open(Path::new(a.get("vault")?))?;
    let rows = passages(&candidates(&v, None, None)?, max_chars);
    let db = open_cache(a.get("cache")?)?;
    let bge = if model == "bge" { Some(Bge::load()?) } else { None };
    let mut todo = vec![];
    for row in &rows {
        let doc = document(model, row);
        let k = key(model, &doc);
        if cached(&db, &k)?.is_none() {
            todo.push((k, doc));
        }
    }
    println!("{model} max_chars={max_chars}: {} passages, {} to embed", rows.len(), todo.len());
    let (start, mut tokens, mut done, mut failed) = (Instant::now(), 0u64, 0usize, 0usize);
    for chunk in todo.chunks(batch) {
        let texts: Vec<&str> = chunk.iter().map(|(_, d)| d.as_str()).collect();
        let got = match &bge {
            Some(b) => b.embed(&texts).map(|v| (v, 0)).map_err(|e| e.to_string().into()),
            None => server_embed(&url, &texts),
        };
        match got {
            Ok((vecs, used)) if vecs.len() == chunk.len() => {
                tokens += used;
                for ((k, _), vec) in chunk.iter().zip(&vecs) {
                    store(&db, k, vec)?;
                }
            }
            Ok(_) | Err(_) => failed += chunk.len(),
        }
        done += chunk.len();
        if done % (batch * 25) == 0 || done == todo.len() {
            let secs = start.elapsed().as_secs_f64();
            println!("  {done}/{} passages, {tokens} tokens, {secs:.0}s, {:.0} tokens/s, {failed} failed", todo.len(), tokens as f64 / secs.max(0.001));
            std::io::stdout().flush()?;
        }
    }
    Ok(())
}

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What the user said in an exchange passage, on one line.
fn user_part(text: &str) -> Option<String> {
    let said = text.strip_prefix("User: ")?;
    Some(squeeze(said.split("\n\nAssistant: ").next().unwrap_or(said)))
}

fn shuffled<T>(mut items: Vec<T>, seed: u64) -> Vec<T> {
    fastrand::Rng::with_seed(seed).shuffle(&mut items);
    items
}

fn question(set: &str, row: &Row, query: &str) -> Value {
    json!({"id": format!("{}#{}", row.path, row.anchor), "set": set, "query": query, "path": row.path, "anchor": row.anchor})
}

/// Known-item questions that need no model: the first words of what the user asked, and note titles.
fn generate(a: &Args) -> Res<()> {
    let v = Vault::open(Path::new(a.get("vault")?))?;
    let corpus = candidates(&v, None, None)?;
    let rows = passages(&corpus, WHOLE);
    // export metadata (asset pointers, content-type markers) is not something a person would search for
    let plain = |u: &str| !u.split(' ').take(14).any(|w| w.contains('{') || w.contains("://") || w.starts_with("_Content") || w.starts_with("[asset"));
    let asked = |r: &&Row| r.anchor.starts_with('t') && user_part(&r.text).is_some_and(|u| u.split(' ').count() >= 10 && u.len() >= 60 && plain(&u));
    let chat = shuffled(rows.iter().filter(asked).collect(), a.num("seed", 7) as u64);
    let titled = |r: &&Row| {
        let k = kind(&r.path, None);
        r.anchor == "s1" && (k == Kind::Note || k == Kind::Session) && stem(&r.path).split(' ').count() >= 3
    };
    let title = shuffled(rows.iter().filter(titled).collect(), a.num("seed", 7) as u64);
    let mut out = std::fs::File::create(a.get("out")?)?;
    for row in chat.iter().take(a.num("chat", 150)) {
        let words: Vec<String> = user_part(&row.text).unwrap_or_default().split(' ').take(14).map(String::from).collect();
        writeln!(out, "{}", question("known-chat", row, &words.join(" ")))?;
    }
    for row in title.iter().take(a.num("title", 50)) {
        let name = stem(&row.path);
        let query = name.split_once(' ').filter(|(date, _)| date.len() == 10 && date.starts_with("20")).map_or(name, |(_, rest)| rest);
        writeln!(out, "{}", question("known-title", row, query))?;
    }
    Ok(())
}

/// Prints exchanges (cut short) that are not in the generated set, for drafting paraphrased questions by hand.
fn sample(a: &Args) -> Res<()> {
    let v = Vault::open(Path::new(a.get("vault")?))?;
    let taken = std::fs::read_to_string(a.get("skip")?)?;
    let rows = passages(&candidates(&v, None, None)?, WHOLE);
    let fits = |r: &&Row| {
        let id = format!("{}#{}", r.path, r.anchor);
        r.anchor.starts_with('t') && r.text.contains("\n\nAssistant: ") && (400..8000).contains(&r.text.len()) && !taken.contains(&id)
    };
    for row in shuffled(rows.iter().filter(fits).collect(), a.num("seed", 11) as u64).iter().take(a.num("n", 40)) {
        let user: String = user_part(&row.text).unwrap_or_default().chars().take(500).collect();
        let reply: String = squeeze(row.text.split("\n\nAssistant: ").nth(1).unwrap_or_default()).chars().take(350).collect();
        println!("{}", json!({"path": row.path, "anchor": row.anchor, "user": user, "assistant": reply}));
    }
    Ok(())
}

fn stats(a: &Args) -> Res<()> {
    let v = Vault::open(Path::new(a.get("vault")?))?;
    let corpus = candidates(&v, None, None)?;
    let mut kinds: HashMap<String, (usize, usize)> = HashMap::new();
    for (path, text) in &corpus {
        let e = kinds.entry(format!("{:?}", kind(path, Some(text)))).or_default();
        *e = (e.0 + 1, e.1 + text.len());
    }
    println!("{} notes, {} bytes", corpus.len(), corpus.iter().map(|(_, t)| t.len()).sum::<usize>());
    for (k, (n, bytes)) in kinds {
        println!("  {k}: {n} notes, {bytes} bytes");
    }
    for max_chars in [1800, 3500, 7000, WHOLE] {
        let rows = passages(&corpus, max_chars);
        println!("max_chars {max_chars}: {} passages, {} chars to embed", rows.len(), rows.iter().map(|r| r.text.chars().count()).sum::<usize>());
    }
    Ok(())
}

#[derive(Default, Clone, Copy)]
struct Tally {
    n: usize,
    at1: usize,
    at5: usize,
    at10: usize,
    rr: f64,
}

impl Tally {
    fn add(self, rank: Option<usize>) -> Tally {
        let hit = |k: usize| usize::from(rank.is_some_and(|r| r <= k));
        Tally { n: self.n + 1, at1: self.at1 + hit(1), at5: self.at5 + hit(5), at10: self.at10 + hit(10), rr: self.rr + rank.map_or(0.0, |r| 1.0 / r as f64) }
    }

    fn json(self) -> Value {
        let share = |x: usize| (x as f64 / self.n.max(1) as f64 * 1000.0).round() / 1000.0;
        json!({"n": self.n, "hit@1": share(self.at1), "hit@5": share(self.at5), "hit@10": share(self.at10), "mrr": (self.rr / self.n.max(1) as f64 * 1000.0).round() / 1000.0})
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn dedup(paths: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    paths.filter(|p| seen.insert(p.clone())).collect()
}

fn position(list: &[String], want: &str) -> Option<usize> {
    list.iter().take(DEPTH).position(|p| p == want).map(|i| i + 1)
}

/// Scores every system on the question set: passage level where a system returns passages, note level for all.
fn score(a: &Args) -> Res<()> {
    let v = Vault::open(Path::new(a.get("vault")?))?;
    let state = Path::new(a.get("state")?);
    let url = a.0.get("url").cloned().unwrap_or_else(|| "http://127.0.0.1:18931".into());
    let db = open_cache(a.get("cache")?)?;
    let bge = Bge::load()?;
    let corpus = candidates(&v, None, None)?;
    let questions: Vec<Value> = std::fs::read_to_string(a.get("questions")?)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let field = |q: &Value, k: &str| q[k].as_str().unwrap_or_default().to_string();
    let mut tallies: HashMap<(String, String, &str), Tally> = HashMap::new();
    let mut bump = |system: &str, set: &str, level: &'static str, rank: Option<usize>| {
        for scope in [set, "all"] {
            let t = tallies.entry((system.to_string(), scope.to_string(), level)).or_default();
            *t = t.add(rank);
        }
    };
    // today's search and the keyword lane on its own
    let mut keyword: Vec<Vec<String>> = vec![];
    let mut today_secs = 0.0;
    for q in &questions {
        let (query, set, path) = (field(q, "query"), field(q, "set"), field(q, "path"));
        let clock = Instant::now();
        let today: Vec<String> = hybrid(&v, state, &bge, &query, None, None, DEPTH as i64)?.iter().map(|h| field(h, "path")).collect();
        today_secs += clock.elapsed().as_secs_f64();
        bump("today (keyword + small model on whole notes)", &set, "note", position(&today, &path));
        // shortcut: ranks every candidate, also a transcript note whose turns hold nothing, which search leaves out
        // (36 §2 rule 7); leave those out here too before this lane is compared on a vault that has such notes.
        let lane: Vec<String> = rank(&corpus, &query, 50).into_iter().map(|(p, _)| p).collect();
        bump("keyword only", &set, "note", position(&lane, &path));
        keyword.push(lane);
    }
    println!("today's search: {:.0} ms a query over {} queries", today_secs * 1000.0 / questions.len().max(1) as f64, questions.len());
    let sizes: Vec<usize> = a.get("sizes")?.split(',').filter_map(|s| s.parse().ok()).collect();
    for (model, size) in sizes.iter().map(|s| ("eg2", *s)).chain([("bge", 1800)]) {
        let rows = passages(&corpus, size);
        let mut vecs = Vec::with_capacity(rows.len());
        let mut kept = Vec::with_capacity(rows.len());
        for row in &rows {
            if let Some(vec) = cached(&db, &key(model, &document(model, row)))? {
                vecs.push(vec);
                kept.push(row);
            }
        }
        let name = format!("{} passages, {} chars", if model == "eg2" { "EmbeddingGemma 2" } else { "small model" }, size);
        println!("{name}: {} of {} passages have vectors", kept.len(), rows.len());
        for (q, lane) in questions.iter().zip(&keyword) {
            let (query, set, path, anchor) = (field(q, "query"), field(q, "set"), field(q, "path"), field(q, "anchor"));
            let qkey = key(model, &format!("query\n{query}"));
            let qv = match cached(&db, &qkey)? {
                Some(vec) => vec,
                None => {
                    let raw = if model == "eg2" { server_embed(&url, &[&format!("{QUERY_PREFIX}{query}")])?.0 } else { bge.embed(&[&query])? };
                    store(&db, &qkey, raw.first().ok_or("no query vector")?)?;
                    cached(&db, &qkey)?.ok_or("query vector not stored")?
                }
            };
            let mut order: Vec<(f32, usize)> = vecs.iter().enumerate().map(|(i, vec)| (dot(vec, &qv), i)).collect();
            order.sort_by(|x, y| y.0.total_cmp(&x.0));
            // a hit is any window of the expected exchange or section
            let found = order.iter().take(DEPTH).position(|(_, i)| kept[*i].path == path && kept[*i].anchor.split('.').next() == Some(anchor.as_str()));
            bump(&name, &set, "passage", found.map(|i| i + 1));
            let notes = dedup(order.iter().take(200).map(|(_, i)| kept[*i].path.clone()));
            bump(&name, &set, "note", position(&notes, &path));
            let fused = rrf(&[lane.clone(), notes.into_iter().take(50).collect()]);
            bump(&format!("keyword + {name}"), &set, "note", position(&fused, &path));
        }
    }
    let mut out: Vec<Value> = tallies.iter().map(|((system, set, level), t)| json!({"system": system, "set": set, "level": level, "scores": t.json()})).collect();
    out.sort_by_key(|r| (r["set"].to_string(), r["level"].to_string(), r["system"].to_string()));
    for r in &out {
        let s = &r["scores"];
        println!("{:<12} {:<8} {:<58} n={:<4} hit@1 {:<6} hit@5 {:<6} hit@10 {:<6} mrr {}", r["set"].as_str().unwrap_or(""), r["level"].as_str().unwrap_or(""), r["system"].as_str().unwrap_or(""), s["n"], s["hit@1"], s["hit@5"], s["hit@10"], s["mrr"]);
    }
    std::fs::write(a.get("out")?, serde_json::to_string_pretty(&out)?)?;
    Ok(())
}

fn main() -> Res<()> {
    let (cmd, args) = Args::parse();
    match cmd.as_str() {
        "stats" => stats(&args),
        "gen" => generate(&args),
        "sample" => sample(&args),
        "embed" => embed(&args),
        "score" => score(&args),
        _ => Err("usage: bakeoff stats|gen|sample|embed|score --vault DIR …".into()),
    }
}
