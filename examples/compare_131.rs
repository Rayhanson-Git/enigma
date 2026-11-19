//! The release compare (RC-STATUS): drives any `enigma-mcp` binary as an MCP server over stdio, so 1.3.1 and the
//! candidate are measured through the same door. Writes only ranks, timings and output hashes (never text) to OUT.
//! Usage: compare_131 sweep BIN VAULT STATE OUT                 (tools/list + read-only tool calls, hashed)
//!        compare_131 search BIN VAULT STATE OUT QUESTIONS...   (search_brain per question: rank of the target, ms)
//! Run inside dev/staged-test.sh with clone paths; the child gets only the variables set here.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Instant;

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    next: i64,
}

impl Mcp {
    fn start(bin: &str, vault: &Path, state: &Path) -> Res<Mcp> {
        let path = std::env::var("COMPARE_PATH").unwrap_or_else(|_| "/usr/bin:/bin".into());
        let mut child = Command::new(bin)
            .env_clear()
            .env("ENIGMA_VAULT_PATH", vault)
            .env("ENIGMA_STATE_DIR", state)
            .env("HF_HUB_OFFLINE", "1")
            .env("HOME", std::env::var("HOME").unwrap_or_default())
            .env("PATH", path)
            .envs(std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_EG2_")))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let out = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut m = Mcp { child, stdin, out, next: 1 };
        m.request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "compare", "version": "1"}}))?;
        writeln!(m.stdin, "{}", json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(m)
    }

    fn request(&mut self, method: &str, params: Value) -> Res<Value> {
        let id = self.next;
        self.next += 1;
        writeln!(self.stdin, "{}", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        self.stdin.flush()?;
        let mut line = String::new();
        loop {
            line.clear();
            if self.out.read_line(&mut line)? == 0 {
                return Err("the server closed".into());
            }
            let v: Value = serde_json::from_str(line.trim()).unwrap_or(Value::Null);
            if v["id"] == json!(id) {
                return Ok(v);
            }
        }
    }

    fn call(&mut self, name: &str, args: Value) -> Res<Value> {
        self.request("tools/call", json!({"name": name, "arguments": args}))
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn hash(v: &Value) -> String {
    enigma_mcp::store::sha256_hex(v.to_string().as_bytes())[..16].to_string()
}

/// The text of a tool reply (MCP content blocks joined).
fn text(r: &Value) -> String {
    r["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
}

/// The items of a list reply: structured content when present, else one JSON object per content block.
fn items(r: &Value) -> Vec<Value> {
    if let Some(a) = r["result"]["structuredContent"]["result"].as_array() {
        return a.clone();
    }
    r["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).filter_map(|t| serde_json::from_str::<Value>(t).ok()).filter(Value::is_object).collect()
}

/// shape: one tool reply's top-level keys with a hash and size each (never the text).
fn shape(bin: &str, vault: &Path, state: &Path, tool: &str, args: &str) -> Res<()> {
    let mut m = Mcp::start(bin, vault, state)?;
    let r = m.call(tool, serde_json::from_str(args)?)?;
    let v: Value = r["result"]["structuredContent"].clone();
    let v = if v.is_null() { serde_json::from_str(&text(&r)).unwrap_or(Value::Null) } else { v };
    match v.as_object() {
        Some(o) => {
            for (k, x) in o {
                let inner = x.as_object().map(|io| io.iter().map(|(ik, iv)| format!("{ik}={}", hash(iv))).collect::<Vec<_>>().join(" ")).unwrap_or_default();
                println!("{k}: {} ({} chars) {inner}", hash(x), x.to_string().len());
            }
        }
        None => println!("not an object: {} ({} chars)", hash(&v), v.to_string().len()),
    }
    Ok(())
}

fn questions(files: &[String]) -> Res<Vec<Value>> {
    let mut qs = vec![];
    for f in files {
        for l in std::fs::read_to_string(f)?.lines().filter(|l| !l.trim().is_empty()) {
            qs.push(serde_json::from_str(l)?);
        }
    }
    Ok(qs)
}

fn sweep(bin: &str, vault: &Path, state: &Path, out: &Path) -> Res<()> {
    let mut m = Mcp::start(bin, vault, state)?;
    let mut rows: Vec<Value> = vec![];
    let tools = m.request("tools/list", json!({}))?;
    for t in tools["result"]["tools"].as_array().into_iter().flatten() {
        rows.push(json!({"call": format!("list:{}", t["name"].as_str().unwrap_or("")), "hash": hash(t), "size": t.to_string().len()}));
    }
    // read-only calls on notes the questions name (the same ones for every arm)
    let qs = questions(&[std::env::var("COMPARE_QUESTIONS").unwrap_or_default()]).unwrap_or_default();
    let paths: Vec<String> = qs.iter().filter_map(|q| q["path"].as_str().map(String::from)).take(12).collect();
    let words: Vec<String> = qs.iter().filter_map(|q| q["query"].as_str().map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "))).take(8).collect();
    let mut calls: Vec<(String, Value)> = vec![
        ("graph_stats".into(), json!({})),
        ("list_recent".into(), json!({"n": 20})),
        ("list_tasks".into(), json!({})),
        ("query_notes".into(), json!({"limit": 40})),
        ("query_notes".into(), json!({"folder": "Claude", "limit": 40})),
        ("librarian_status".into(), json!({})),
        ("recall_bundle".into(), json!({"mode": "digest", "since": "2026-11-01"})),
        ("recall_bundle".into(), json!({"mode": "resume", "project": "enigma"})),
        ("organize_vault".into(), json!({})),
    ];
    for p in &paths {
        calls.push(("read_note".into(), json!({"path": p})));
        calls.push(("get_backlinks".into(), json!({"path": p})));
        calls.push(("related_notes".into(), json!({"path": p})));
    }
    for w in &words {
        calls.push(("find_entity".into(), json!({"query": w})));
        calls.push(("context_bundle".into(), json!({"query": w})));
        calls.push(("search_brain".into(), json!({"query": w})));
    }
    for (name, args) in calls {
        let r = m.call(&name, args.clone())?;
        let t = text(&r);
        rows.push(json!({"call": format!("{name}:{}", hash(&args)), "hash": hash(&json!(t)), "size": t.len(), "error": r["result"]["isError"] == true || r.get("error").is_some()}));
    }
    std::fs::write(out, serde_json::to_string_pretty(&rows)?)?;
    println!("sweep: {} rows", rows.len());
    Ok(())
}

fn search(bin: &str, vault: &Path, state: &Path, out: &Path, files: &[String]) -> Res<()> {
    let qs = questions(files)?;
    let mut m = Mcp::start(bin, vault, state)?;
    let first = Instant::now();
    m.call("search_brain", json!({"query": "warm up", "limit": 10}))?;
    let cold = first.elapsed().as_millis();
    let mut rows: Vec<Value> = vec![];
    for q in &qs {
        let clock = Instant::now();
        let r = m.call("search_brain", json!({"query": q["query"], "limit": 10}))?;
        let ms = clock.elapsed().as_secs_f64() * 1000.0;
        let hits = items(&r);
        let rank = hits.iter().position(|h| h["path"] == q["path"]);
        rows.push(json!({"id": hash(&q["id"]), "set": q["set"], "rank": rank, "ms": ms, "hits": hash(&json!(hits.iter().map(|h| h["path"].clone()).collect::<Vec<_>>()))}));
    }
    // memory after the run: the server itself and any model server (KB of resident memory)
    let rss = |args: &[&str]| -> u64 {
        Command::new("/bin/ps").args(args).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|x| x.parse::<u64>().ok()).sum()).unwrap_or(0)
    };
    let server_kb = rss(&["-o", "rss=", "-p", &m.child.id().to_string()]);
    let model_kb = Command::new("/usr/bin/pgrep").arg("llama-server").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().map(|p| rss(&["-o", "rss=", "-p", p])).sum()).unwrap_or(0);
    std::fs::write(out, serde_json::to_string(&json!({"cold_ms": cold, "server_kb": server_kb, "model_kb": model_kb, "rows": rows}))?)?;
    println!("search: {} questions, cold {cold} ms, server {} MB, model server {} MB", rows.len(), server_kb / 1024, model_kb / 1024);
    Ok(())
}

fn rss_kb(pid: u32) -> u64 {
    Command::new("/bin/ps").args(["-o", "rss=", "-p", &pid.to_string()]).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0)
}

/// bench: server start, idle and after-run memory, and every tool's time over the same calls for each arm.
/// Write tools use made-up text, so run it on a clone. index_brain and consolidate_graph are left out.
fn bench(bin: &str, vault: &Path, state: &Path, out: &Path) -> Res<()> {
    let clock = Instant::now();
    let mut m = Mcp::start(bin, vault, state)?;
    let init_ms = clock.elapsed().as_secs_f64() * 1000.0;
    std::thread::sleep(std::time::Duration::from_millis(400));
    let idle_kb = rss_kb(m.child.id());
    let qs = questions(&[std::env::var("COMPARE_QUESTIONS").unwrap_or_default()]).unwrap_or_default();
    let paths: Vec<String> = qs.iter().filter_map(|q| q["path"].as_str().map(String::from)).take(12).collect();
    let words: Vec<String> = qs.iter().filter_map(|q| q["query"].as_str().map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "))).take(8).collect();
    let mut calls: Vec<(&str, &str, Value)> = vec![("onboard", "onboard", json!({}))];
    for q in qs.iter().take(40) {
        calls.push(("search_brain", "search_brain", json!({"query": q["query"], "limit": 10})));
    }
    for w in &words {
        calls.push(("context_bundle", "context_bundle", json!({"query": w})));
        calls.push(("find_entity", "find_entity", json!({"query": w})));
    }
    for p in &paths {
        calls.push(("read_note", "read_note", json!({"path": p})));
        calls.push(("get_backlinks", "get_backlinks", json!({"path": p})));
        calls.push(("related_notes", "related_notes", json!({"path": p})));
    }
    for _ in 0..3 {
        calls.push(("graph_stats", "graph_stats", json!({})));
        calls.push(("list_recent", "list_recent", json!({"n": 20})));
        calls.push(("list_tasks", "list_tasks", json!({})));
        calls.push(("query_notes", "query_notes", json!({"limit": 40})));
        calls.push(("librarian_status", "librarian_status", json!({})));
        calls.push(("recall_bundle", "recall_bundle", json!({"mode": "digest", "since": "2026-11-01"})));
        calls.push(("organize_vault", "organize_vault", json!({})));
    }
    for i in 0..3 {
        calls.push(("capture", "capture", json!({"content": format!("bench capture {i}: a made-up line about tide tables")})));
        calls.push(("log_session", "log_session", json!({"title": format!("Bench session {i}"), "content": "A made-up session about tide tables.", "project": "bench"})));
        calls.push(("upsert_concept", "upsert_concept", json!({"name": format!("Bench concept {i}"), "content": "A made-up concept about tide tables."})));
        calls.push(("write_note", "write_note", json!({"path": format!("Claude/Bench/n{i}.md"), "content": "# Bench\n\nA made-up note.\n"})));
        calls.push(("add_task", "add_task", json!({"content": format!("bench task {i}")})));
        calls.push(("sheet_upsert", "sheet_upsert", json!({"sheet": "bench", "fields": {"name": format!("row {i}"), "n": i}})));
        calls.push(("sheet_query", "sheet_query", json!({"sheet": "bench"})));
        calls.push(("sheet_schema", "sheet_schema", json!({"sheet": "bench"})));
        calls.push(("undo_move", "undo_move", json!({"path": "Claude/Bench/none.md"})));
    }
    // searches right after the writes: new notes have to be read and embedded by the small model
    for q in qs.iter().skip(40).take(10) {
        calls.push(("search_after_write", "search_brain", json!({"query": q["query"], "limit": 10})));
    }
    let mut tools: std::collections::BTreeMap<&str, (Vec<f64>, usize)> = Default::default();
    for (label, name, args) in calls {
        let clock = Instant::now();
        let r = m.call(name, args)?;
        let e = tools.entry(label).or_default();
        e.0.push(clock.elapsed().as_secs_f64() * 1000.0);
        // undo_move on a note that never moved is an error by design
        e.1 += usize::from(name != "undo_move" && (r["result"]["isError"] == true || r.get("error").is_some()));
    }
    let after_kb = rss_kb(m.child.id());
    let model_kb: u64 = Command::new("/usr/bin/pgrep").arg("llama-server").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|p| p.parse().ok()).map(rss_kb).sum()).unwrap_or(0);
    let size = std::fs::metadata(bin).map(|x| x.len()).unwrap_or(0);
    let t: serde_json::Map<String, Value> = tools.into_iter().map(|(k, (ms, errors))| (k.to_string(), json!({"ms": ms, "errors": errors}))).collect();
    std::fs::write(out, serde_json::to_string(&json!({"init_ms": init_ms, "idle_kb": idle_kb, "after_kb": after_kb, "model_kb": model_kb, "binary_bytes": size, "tools": t}))?)?;
    println!("bench: start {init_ms:.0} ms, idle {} MB, after {} MB, model server {} MB", idle_kb / 1024, after_kb / 1024, model_kb / 1024);
    Ok(())
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (bin, vault, state, out) = (a[1].as_str(), Path::new(&a[2]), Path::new(&a[3]), Path::new(&a[4]));
    match a[0].as_str() {
        "sweep" => sweep(bin, vault, state, out),
        "search" => search(bin, vault, state, out, &a[5..]),
        "shape" => shape(bin, vault, state, &a[4], &a[5]),
        "bench" => bench(bin, vault, state, out),
        other => Err(format!("unknown mode {other}").into()),
    }
}
