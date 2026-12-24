//! The night's records (37 §1): what the night writes down about itself and what the morning check reads, the same
//! files and fields as the scripts' Python helper writes (17 §3.2, §3.3).
use serde_json::{Map, Value, json};
use std::io::Write;
use std::path::Path;

/// Three attempts set a note aside (06 §4).
const BENCHED_AT: i64 = 3;
/// A finished stamp older than this is a night that did not finish.
const STALE_AFTER: u64 = 20 * 3600;
/// An error text that starts with one of these and a colon is a fault in the note itself (06 §4), not an outage.
const NOTE_FAULTS: [&str; 11] =
    ["VaultError", "NoteExists", "LockBusy", "ProtectedLink", "SheetError", "InvalidArgument", "DecodeError", "InvalidData", "IoError", "NotFound", "Internal"];

fn load(path: &Path) -> std::io::Result<Option<Value>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(std::io::Error::other),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The manifest's failure records; empty when the manifest or the key is missing.
fn failures(manifest: &Path) -> std::io::Result<Map<String, Value>> {
    Ok(load(manifest)?.and_then(|m| m.get("failures").and_then(Value::as_object).cloned()).unwrap_or_default())
}

/// A whole number as the helper reads one: a number cut to its whole part, a text of digits, true and false.
fn whole(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

/// Does the value hold anything (a non-empty list, object or text, a number that is not zero, true)?
fn holds(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// outcome(text) (37 §1.1): (processed, failed, whether errors holds anything) of the sweep's result; None: unparsed.
pub fn outcome(text: &str) -> Option<(i64, i64, bool)> {
    let text: String = text.chars().filter(|c| !matches!(*c as u32, 0..=8 | 0xb | 0xc | 0xe..=0x1f)).collect();
    let start = if text.starts_with('{') { 0 } else { text.rfind("\n{\n").map_or(0, |at| at + 1) };
    let result = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Value>().next()?.ok()?;
    let steps = result.as_object()?.get("steps")?.as_object()?;
    let none = Map::new();
    let index = match steps.get("index") {
        Some(index) if holds(index) => index.as_object()?,
        _ => &none,
    };
    let count = |key: &str| index.get(key).map_or(Some(0), whole);
    Some((count("processed")?, count("failed")?, result.get("errors").is_some_and(holds)))
}

/// save_failures(manifest, pre) (37 §1.2): the pre-run failure records. An unreadable manifest writes nothing.
pub fn save_failures(manifest: &Path, pre: &Path) -> std::io::Result<()> {
    let records = failures(manifest)?;
    std::fs::write(pre, crate::json::compact(&records))
}

/// A record's tries: its `attempts`, 1 when it has none or is not an object, 0 when there is no record.
fn attempts(record: Option<&Value>) -> Option<f64> {
    match record {
        None | Some(Value::Null) => Some(0.0),
        Some(Value::Object(o)) => o.get("attempts").map_or(Some(1.0), Value::as_f64),
        Some(_) => Some(1.0),
    }
}

fn note_fault(record: &Value) -> bool {
    let error = match record {
        Value::Object(o) => o.get("error").map_or(String::new(), |e| e.as_str().map_or_else(|| e.to_string(), String::from)),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    NOTE_FAULTS.iter().any(|kind| error.strip_prefix(kind).is_some_and(|rest| rest.starts_with(": ")))
}

/// take_back(manifest, pre) (37 §1.3): true for an outage, after the tried notes' records were put back.
pub fn take_back(manifest: &Path, pre: &Path) -> bool {
    if !pre.exists() {
        return false;
    }
    let (Ok(Some(Value::Object(before))), Ok(current)) = (load(pre), load(manifest)) else { return false };
    let current = match current {
        Some(Value::Object(current)) => current,
        None => Map::new(),
        Some(_) => return false,
    };
    let now = current.get("failures").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut tried: Vec<&String> = Vec::new();
    for (path, record) in &now {
        // a count that is no number cannot be compared: no outage is declared on it
        let (Some(after), Some(earlier)) = (attempts(Some(record)), attempts(before.get(path))) else { return false };
        if after > earlier {
            tried.push(path);
        }
    }
    if tried.len() < 2 || tried.iter().any(|path| note_fault(&now[*path])) {
        return false;
    }
    let mut records: Map<String, Value> = now.iter().filter(|(path, _)| !tried.contains(path)).map(|(p, r)| (p.clone(), r.clone())).collect();
    records.extend(tried.iter().filter_map(|path| Some(((*path).clone(), before.get(*path)?.clone()))));
    let mut whole = current.clone();
    whole.insert("failures".into(), Value::Object(records));
    crate::vault::replace_file(manifest, crate::json::indented_literal(&whole).as_bytes()).is_ok()
}

/// stamp(home, manifest, code, processed, failed, outage, now) (37 §1.4): the finished stamp and the history line.
pub fn stamp(home: &Path, manifest: &Path, code: i32, processed: i64, failed: i64, outage: bool, now: u64) -> std::io::Result<()> {
    let benched = failures(manifest).unwrap_or_default().values().filter(|r| r.as_object().is_some_and(|o| o.get("attempts").map_or(1, |a| whole(a).unwrap_or(0)) >= BENCHED_AT)).count();
    let line = crate::json::compact(&json!({"finished": now, "exit": code, "processed": processed, "failed": failed, "benched": benched, "outage": outage})) + "\n";
    // a temporary file and a rename, so the morning check never reads half a stamp
    crate::vault::replace_file(&home.join("night-finished.stamp"), line.as_bytes())?;
    std::fs::OpenOptions::new().create(true).append(true).open(home.join("night-history.jsonl"))?.write_all(line.as_bytes())
}

/// morning(home, now) (37 §1.5): the reasons the night needs a look, in their order; none when it passed.
pub fn morning(home: &Path, now: u64) -> Vec<String> {
    let number = |name: &str| std::fs::read_to_string(home.join(name)).ok().and_then(|t| t.trim().parse::<f64>().ok());
    let finished = load(&home.join("night-finished.stamp")).ok().flatten().and_then(|v| v.as_object().cloned());
    let started = number("night-started.stamp").unwrap_or(0.0);
    let done_at = finished.as_ref().and_then(|f| f.get("finished")).and_then(Value::as_f64).unwrap_or(0.0);
    let mut reasons = Vec::new();
    if finished.is_none() || done_at < started || now as f64 - done_at > STALE_AFTER as f64 {
        reasons.push("night did not finish".to_string());
    }
    if let Some(finished) = &finished {
        let seen = std::fs::read_to_string(home.join("benched.seen")).ok().and_then(|t| t.trim().parse::<i64>().ok()).unwrap_or(0);
        let benched = finished.get("benched").and_then(whole).unwrap_or(0);
        if benched > seen {
            reasons.push(format!("{} note(s) set aside after three failed tries", benched - seen));
        }
        // also when it is lower, so that one note set aside alerts exactly once
        let _ = std::fs::write(home.join("benched.seen"), format!("{benched}\n"));
    }
    let history = std::fs::read_to_string(home.join("night-history.jsonl")).unwrap_or_default();
    let lines: Vec<&str> = history.lines().collect();
    let last: Option<Vec<Value>> = lines[lines.len().saturating_sub(3)..].iter().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).ok()).collect();
    if last.is_some_and(|last| last.len() == 3 && last.iter().all(|night| night.get("failed").and_then(Value::as_f64).is_some_and(|f| f > 0.0))) {
        reasons.push("notes failed three nights running".to_string());
    }
    reasons
}
