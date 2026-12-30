//! Step 2 reach (25): Enigma's blocks in harness files, the delivery check, and the OpenClaw gate.
use crate::error::{Error, Result};
use crate::switches::Switches;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const CHANNELS: &str = "reach.json";
pub const STATE: &str = "reach-state.json";
const ALERT_AFTER: u64 = 2;
const PLATFORMS: &str = "telegram|discord|slack|whatsapp|signal|matrix|email";
static PLATFORM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r#"(?m)^\s*["']?({PLATFORMS})["']?\s*:[ \t]*(\S*)"#)).expect("static regex"));

struct Block {
    name: String,
    file: PathBuf,
    master: PathBuf,
    start: String,
    end: String,
    personal: bool,
    quiet_hermes: bool,
}

fn block(v: &Value) -> Option<Block> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(String::from);
    Some(Block {
        name: s("name")?,
        file: s("file")?.into(),
        master: s("master")?.into(),
        start: s("start")?,
        end: s("end")?,
        personal: v.get("personal").and_then(Value::as_bool).unwrap_or(false),
        quiet_hermes: v.get("quiet_hermes").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// The byte range of a block: the last start marker line before an end marker, through that end marker, its line ending
/// included (25 §3 rule 1), so taking it out leaves every other byte as it was.
fn span(text: &str, b: &Block) -> Option<(usize, usize)> {
    let (mut at, mut start) = (0, None);
    for line in text.split_inclusive('\n') {
        match start {
            None if line.trim() == b.start => start = Some(at),
            Some(a) if line.trim() == b.end => return Some((a, at + line.len())),
            // a start marker whose end was lost: the lines below it are the owner's
            Some(_) if line.trim() == b.start => start = Some(at),
            _ => {}
        }
        at += line.len();
    }
    None
}

fn stamp() -> String {
    crate::text::now().strftime("%Y%m%d-%H%M%S").to_string()
}

/// Writes a harness file anew: a dated copy of the old bytes beside it, then a temporary file and a rename.
fn rewrite(file: &Path, text: &str) -> std::io::Result<()> {
    if file.exists() {
        let bak = file.with_file_name(format!("{}.enigma-{}.bak", file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), stamp()));
        std::fs::copy(file, &bak)?;
    }
    crate::vault::replace_owned(file, ".enigma-tmp", "harness_replace", None, text.as_bytes())
}

/// Counts one more night a block could not be made right (25 §3 rule 3); the second one is an alert.
fn failed_again(failures: &mut Map<String, Value>, alerts: &mut Vec<String>, name: &str, what: &str) {
    let n = failures.get(name).and_then(Value::as_u64).unwrap_or(0) + 1;
    failures.insert(name.into(), json!(n));
    if n >= ALERT_AFTER {
        alerts.push(format!("alert: the Enigma block {name} could not be {what} twice"));
    }
}

/// Does Hermes have a messaging platform or a scheduled job (25 §5)? What is not named or cannot be read counts as yes.
fn hermes_busy(h: &Value) -> bool {
    let path = |k: &str| h.get(k).and_then(Value::as_str).map(PathBuf::from);
    let Some(config) = path("config").and_then(|p| std::fs::read_to_string(p).ok()) else { return true };
    let platform = PLATFORM.captures_iter(&config).any(|c| !matches!(&c[2], "null" | "~" | "false" | "{}" | "[]" | "''" | "\"\""));
    let jobs = match path("cron_dir") {
        None => true,
        Some(d) => match std::fs::read_dir(&d) {
            // every entry counts, hidden ones too: a job file may start with a dot
            Ok(mut rd) => rd.next().is_some(),
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        },
    };
    platform || jobs
}

fn strings(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::String(s) if !s.is_empty() => {
            out.insert(s.clone());
        }
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// The OpenClaw gate (25 §4): allowed only for the sole paired sender with a published profile.
fn openclaw_gate(state: &Path, oc: &Value, personal: bool, apply: bool, lines: &mut Vec<String>, alerts: &mut Vec<String>) {
    let Some(gate) = oc.get("gate").and_then(Value::as_str).map(PathBuf::from) else { return };
    // taken before the allow files are read: the handler refuses once any of them is this new or newer
    let read_at_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let files: Vec<&str> = oc.get("allow_files").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let mut senders = BTreeSet::new();
    let mut readable = true;
    for &f in &files {
        match std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            Some(v) => strings(&v, &mut senders),
            None => readable = false,
        }
    }
    let allowed = personal && readable && senders.len() == 1;
    let profile = crate::profile::file(state);
    let record = json!({"allowed": allowed, "agent": oc.get("agent").and_then(Value::as_str).unwrap_or("main"), "profile": profile, "senders": senders.len(), "allow_files": files, "read_at_ms": read_at_ms, "switches": state.join(crate::switches::FILE)});
    lines.push(format!("openclaw gate: allowed {allowed} ({} sender(s))", senders.len()));
    if !apply {
        return;
    }
    let tmp = gate.with_extension("enigma-tmp");
    if let Err(e) = crate::vault::write_synced(&tmp, crate::json::indented(&record)).and_then(|_| crate::vault::retry("state_replace", || std::fs::rename(&tmp, &gate))) {
        let _ = std::fs::remove_file(&tmp);
        // fail closed: an old gate may still say allowed, and with no gate the handler adds nothing
        alerts.push(match std::fs::remove_file(&gate) {
            Err(r) if r.kind() != std::io::ErrorKind::NotFound => format!("alert: the OpenClaw gate {} could not be written ({e}) or removed ({r}); it may still allow the personal profile", gate.display()),
            _ => format!("alert: the OpenClaw gate {} could not be written ({e}); it was removed, so OpenClaw gets no personal profile", gate.display()),
        });
    }
}

fn versions() -> Value {
    let mut out = Map::new();
    for name in ["claude", "codex", "openclaw", "hermes"] {
        let v = crate::extractor::which_on_path(name).and_then(|p| match crate::extractor::run_process_for(&[p.to_string_lossy().into_owned(), "--version".into()], "", 5) {
            crate::extractor::RunOutcome::Exit { code: 0, stdout, .. } => stdout.lines().next().map(String::from),
            _ => None,
        });
        out.insert(name.into(), v.map_or(Value::Null, Value::String));
    }
    Value::Object(out)
}

/// The delivery check (25 §3) → (report, exit code: 0, or 3 with an alert).
pub fn check(state: &Path, apply: bool) -> Result<(Value, i32)> {
    let file = state.join(CHANNELS);
    let Some(channels) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
        return Ok((json!({"problem": "no channels file", "path": file}), 0));
    };
    let sw = Switches::load(state);
    let personal = sw.on("personal") && crate::profile::published(state).is_some();
    let busy = channels.get("hermes").is_none_or(hermes_busy);
    let state_file = state.join(STATE);
    let mut failures: Map<String, Value> = std::fs::read(&state_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let (mut lines, mut alerts, mut rows) = (vec![], vec![], vec![]);
    for b in channels.get("blocks").and_then(Value::as_array).into_iter().flatten().filter_map(block) {
        let wanted = !b.personal || (personal && !(b.quiet_hermes && busy));
        // only a file that is not there is empty: one that cannot be read as text is never rebuilt from the block alone
        let (text, readable) = match std::fs::read_to_string(&b.file) {
            Ok(t) => (t, true),
            Err(e) => (String::new(), e.kind() == std::io::ErrorKind::NotFound),
        };
        let present = span(&text, &b);
        let mut action = "none";
        if wanted && present.is_none() {
            action = "missing";
            if apply {
                let master = std::fs::read_to_string(&b.master).unwrap_or_default();
                let sep = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
                let new = format!("{text}{sep}{}\n{}\n{}\n", b.start, master.trim_end(), b.end);
                // a marker line inside the text would leave part of it behind when the block is taken out
                let clear = !master.lines().any(|line| line.trim() == b.start || line.trim() == b.end);
                let ok = readable && clear && !master.trim().is_empty() && rewrite(&b.file, &new).is_ok() && std::fs::read_to_string(&b.file).is_ok_and(|t| span(&t, &b).is_some());
                if ok {
                    action = "put back";
                    lines.push(format!("put back the Enigma block {} in {}", b.name, b.file.display()));
                    failures.remove(&b.name);
                } else {
                    lines.push(format!("could not put back the Enigma block {} in {}", b.name, b.file.display()));
                    failed_again(&mut failures, &mut alerts, &b.name, "put back");
                }
            }
        } else if !wanted && let Some((a, z)) = present {
            action = "taken out";
            if apply {
                match rewrite(&b.file, &format!("{}{}", &text[..a], &text[z..])) {
                    Ok(()) => {
                        lines.push(format!("took out the Enigma block {} from {}", b.name, b.file.display()));
                        failures.remove(&b.name);
                    }
                    Err(e) => {
                        lines.push(format!("could not take out the Enigma block {}: {e}", b.name));
                        failed_again(&mut failures, &mut alerts, &b.name, "taken out");
                    }
                }
            }
        } else if !wanted && !readable {
            // the block may be in there: a profile that was withdrawn must not stay without a word
            action = "unreadable";
            lines.push(format!("could not take out the Enigma block {}: {} cannot be read as text", b.name, b.file.display()));
            if apply {
                failed_again(&mut failures, &mut alerts, &b.name, "taken out");
            }
        } else if present.is_some() || !wanted {
            failures.remove(&b.name);
        }
        rows.push(json!({"name": b.name, "present": present.is_some(), "wanted": wanted, "action": action}));
    }
    for e in channels.get("entries").and_then(Value::as_array).into_iter().flatten() {
        let (Some(name), Some(file), Some(marker)) = (e["name"].as_str(), e["file"].as_str(), e["marker"].as_str()) else { continue };
        let present = std::fs::read_to_string(file).is_ok_and(|t| t.contains(marker));
        rows.push(json!({"name": name, "present": present, "wanted": true, "action": if present { "none" } else { "missing" }}));
        if present {
            failures.remove(name);
            continue;
        }
        lines.push(format!("the Enigma hook entry {name} is missing from {file}"));
        if apply {
            let n = failures.get(name).and_then(Value::as_u64).unwrap_or(0) + 1;
            failures.insert(name.into(), json!(n));
            if n >= ALERT_AFTER {
                alerts.push(format!("alert: the Enigma hook entry {name} has been missing for two nights"));
            }
        }
    }
    if let Some(oc) = channels.get("openclaw") {
        openclaw_gate(state, oc, personal, apply, &mut lines, &mut alerts);
    }
    if apply {
        std::fs::write(&state_file, crate::json::indented(&Value::Object(failures))).map_err(|e| Error::io(&e, &state_file))?;
    }
    let code = if alerts.is_empty() { 0 } else { 3 };
    lines.extend(alerts.iter().cloned());
    Ok((json!({"blocks": rows, "hermes_busy": busy, "lines": lines, "versions": versions()}), code))
}
