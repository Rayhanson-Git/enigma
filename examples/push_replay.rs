//! V6 exit test 6 (30 §7): how often a per-prompt memory push would fire on real past prompts, and how long the
//! hook would take in a fresh process. Reads the prompts read-only; prints counts and times only, never a prompt.
//! Usage: push_replay STATE TRANSCRIPTS_DIR QUESTIONS (ENIGMA_EG2_* set)
//!        push_replay --one STATE   (the cold hook path for one prompt on stdin; timed by the parent)
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::lane::{is_media, rank, snapshot};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SAMPLE: usize = 300;
const COLD_RUNS: usize = 20;

/// The best passage score and its note for one text, through the running model server.
fn top(state: &Path, text: &str) -> Option<(f32, String)> {
    let (model, q) = helper::query_embedding(state, text, Duration::from_secs(10)).ok()?;
    let rows = snapshot(state).ok()?;
    let hits = rank(&rows, &model, &q, |r| !is_media(&r.kind) && r.kind != enigma_mcp::lane::KEY && r.kind != enigma_mcp::picture_text::KIND).ok()?;
    hits.into_iter().next().map(|h| (h.score, h.path))
}

/// What the user typed, from one transcript line: plain text only, no tool results or wrapped commands.
fn prompt(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v["type"] != "user" || v["isMeta"] == true {
        return None;
    }
    let text = match &v["message"]["content"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) if parts.iter().all(|p| p["type"] == "text") => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => return None,
    };
    let t = text.trim();
    (t.chars().count() >= 15 && !t.starts_with('<')).then(|| t.to_string())
}

fn prompts(dir: &Path) -> Vec<String> {
    let mut files: Vec<_> = walkdir::WalkDir::new(dir).max_depth(2).into_iter().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "jsonl")).map(|e| e.into_path()).collect();
    files.sort();
    let mut all: Vec<String> = files.iter().flat_map(|f| std::fs::read_to_string(f).unwrap_or_default().lines().filter_map(prompt).collect::<Vec<_>>()).collect();
    all.sort();
    all.dedup();
    let step = (all.len() / SAMPLE).max(1);
    all.into_iter().step_by(step).take(SAMPLE).collect()
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "--one" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text)?;
        let _ = top(Path::new(&a[1]), &text);
        return Ok(());
    }
    let (state, dir, questions) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]));
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(state, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    let result = (|| -> Res<()> {
        // thresholds from the known questions: the push should fire on questions that memory answers
        let mut known: Vec<(f32, bool)> = vec![];
        for l in std::fs::read_to_string(questions)?.lines().filter(|l| !l.trim().is_empty()) {
            let q: Value = serde_json::from_str(l)?;
            if let Some((score, path)) = top(state, q["query"].as_str().unwrap_or_default()) {
                known.push((score, q["path"] == path.as_str()));
            }
        }
        let mut scores: Vec<f32> = known.iter().map(|k| k.0).collect();
        scores.sort_by(f32::total_cmp);
        let real = prompts(dir);
        let fired: Vec<f32> = real.iter().filter_map(|p| top(state, p).map(|t| t.0)).collect();
        println!("known questions: {}, right note on top: {}; real prompts sampled: {}", known.len(), known.iter().filter(|k| k.1).count(), real.len());
        for p in [25, 50, 75] {
            let t = scores[(scores.len().max(1) - 1) * p / 100];
            let right = known.iter().filter(|k| k.0 >= t && k.1).count();
            let fires = fired.iter().filter(|s| **s >= t).count();
            println!("threshold = known p{p} ({t:.3}): known questions fired with the right note {right}/{}; real prompts fired {fires}/{} ({}%)", known.len(), fired.len(), fires * 100 / fired.len().max(1));
        }
        // the hook's own time: a fresh process that opens the store and asks the running model server
        let exe = std::env::current_exe()?;
        let mut ms: Vec<u128> = vec![];
        for p in real.iter().take(COLD_RUNS) {
            let clock = Instant::now();
            let mut child = std::process::Command::new(&exe).args(["--one", &state.to_string_lossy()]).stdin(std::process::Stdio::piped()).spawn()?;
            child.stdin.take().map(|mut i| i.write_all(p.as_bytes()));
            child.wait()?;
            ms.push(clock.elapsed().as_millis());
        }
        ms.sort();
        println!("cold hook time over {} prompts: p50 {} ms, p95 {} ms", ms.len(), ms[ms.len() / 2], ms[(ms.len() - 1) * 95 / 100]);
        println!("false-push rate: not measured (needs the owner's labels of which pushes were right)");
        Ok(())
    })();
    h.stop();
    result
}
