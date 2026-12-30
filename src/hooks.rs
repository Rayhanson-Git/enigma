//! Claude Code hooks and hook-sync (15 §3–§5).
use crate::error::{Error, Kind, Result};
use crate::extractor::{RunOutcome, json_to_y, run_process_for};
use crate::text::{display, quote_str};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub const NUDGE: &str = "Significant session with no log_session \u{2014} consider filing a session log before finishing.";
const NUDGE_THRESHOLD: usize = 10;
pub const RECALL_TIMEOUT_SECS: u64 = 15;

/// EXE: the absolute canonical path of the running executable.
pub fn exe() -> PathBuf {
    std::env::current_exe().and_then(|p| p.canonicalize()).map(crate::config::plain).unwrap_or_default()
}

/// stdin text as a JSON object; empty → {} (15 §3 step 1, §4 step 1).
fn payload(stdin: &str) -> Option<Map<String, Value>> {
    if stdin.is_empty() {
        return Some(Map::new());
    }
    serde_json::from_str::<Value>(stdin).ok()?.as_object().cloned()
}

/// The project named by a payload's cwd (15 §3 step 2); empty when none.
pub fn project_of(stdin: &str) -> Option<String> {
    let cwd = payload(stdin)?.get("cwd").and_then(Value::as_str).unwrap_or_default().trim().replace('\\', "/");
    let project = cwd.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string();
    Some(project).filter(|p| !p.is_empty())
}

/// hook session-start (15 §3, 23) → (stdout, stderr).
pub fn session_start(stdin: &str) -> (String, String) {
    let (recall, err) = recall_part(stdin);
    let Some(state) = hook_state() else { return (recall, err) };
    let sw = crate::switches::Switches::load(&state);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let skipped = if sw.on("guards") { unreadable_in_reads() } else { 0 };
    let health = crate::pulse::health_line(&sw, skipped, now);
    let source = payload(stdin).and_then(|p| p.get("source").and_then(Value::as_str).map(String::from));
    let names: Vec<String> = std::env::vars_os().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
    let ancestors = (sw.on("personal") || sw.on("canary")).then(crate::profile::ancestors).flatten();
    let gate = crate::profile::allowed(&sw, source.as_deref(), &crate::config::var, &names, ancestors.as_deref());
    if sw.on("canary") {
        canary(&state, source.as_deref(), &names, ancestors.as_deref(), &gate);
    }
    let profile = gate.ok().and_then(|()| crate::profile::published(&state));
    let cwd = payload(stdin).and_then(|p| p.get("cwd").and_then(Value::as_str).map(PathBuf::from));
    let brief = sw.on("repo_briefs").then(|| cwd.as_deref().and_then(|c| crate::briefs::repo_of(&sw, c))).flatten().and_then(|r| crate::briefs::brief(&state, &r));
    if health.is_none() && profile.is_none() && brief.is_none() {
        return (recall, err); // exactly 15 §3
    }
    (assemble_with(health, &recall, profile, brief), err)
}

/// The canary record of one hook run (26 §2): names of variables, never their values, except four that gate the profile.
fn canary(state: &Path, source: Option<&str>, names: &[String], ancestors: Option<&[String]>, gate: &std::result::Result<(), &str>) {
    const SHOWN: [&str; 4] = ["CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_SESSION_ATTENDED", "CLAUDECODE"];
    let values: Map<String, Value> = SHOWN.iter().filter_map(|k| crate::config::var(k).map(|v| ((*k).to_string(), json!(v)))).collect();
    let mut sorted: Vec<&String> = names.iter().collect();
    sorted.sort();
    let firsts: Option<Vec<&str>> = ancestors.map(|a| a.iter().map(|l| l.split_whitespace().next().unwrap_or("")).collect());
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let record = json!({"at": at, "source": source, "values": values, "names": sorted, "ancestors": firsts, "gate": match gate { Ok(()) => "allowed", Err(why) => *why }});
    let dir = state.join("canary");
    if std::fs::create_dir_all(&dir).is_ok() {
        let file = dir.join(format!("session-start-{at}-{}.json", std::process::id()));
        if std::fs::write(&file, crate::json::indented(&record)).is_ok() {
            let _ = crate::config::owner_only(&file, 0o600);
        }
    }
}

/// The unreadable notes among the places the recall block reads (11 §4, 24 §2 rule 4).
fn unreadable_in_reads() -> usize {
    let Some(vault) = crate::config::var("ENIGMA_VAULT_PATH") else { return 0 };
    let Ok(v) = crate::vault::Vault::open(Path::new(&vault)) else { return 0 };
    let mut files: Vec<PathBuf> = crate::search::walk(&v, Some("Claude/Sessions")).unwrap_or_default().into_iter().map(|(abs, _)| abs).collect();
    files.extend(["Claude/Decisions.md", "Claude/Tasks.md"].iter().map(|r| v.root.join(r)).filter(|p| p.exists()));
    files.iter().filter(|f| crate::guards::unreadable(f)).count()
}

/// hook session-start --codex (25 §1): the date, the health line, and the profile only for an interactive run.
pub fn session_start_codex() -> String {
    let Some(state) = hook_state() else { return String::new() };
    let sw = crate::switches::Switches::load(&state);
    if !sw.on("codex") {
        return String::new();
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let date = format!("Today is {}.", crate::text::now().strftime("%Y-%m-%d"));
    let health = crate::pulse::health_line(&sw, 0, now).map_or(date.clone(), |h| format!("{date}\n{h}"));
    let names: Vec<String> = std::env::vars_os().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
    let interactive = crate::profile::ancestors().is_some_and(|a| !a.iter().any(|l| codex_batch(l)));
    let fresh = sw.on("personal")
        && interactive
        && crate::config::var("ENIGMA_CHILD").is_none()
        && !names.iter().any(|n| n.starts_with("OPENCLAW"));
    let profile = fresh.then(|| crate::profile::published(&state)).flatten();
    assemble(Some(health), "", profile)
}

/// Is a command line that of `codex exec` (25 §1)?
fn codex_batch(args: &str) -> bool {
    let words: Vec<&str> = args.split_whitespace().collect();
    words.iter().position(|w| *w == "codex" || w.ends_with("/codex")).is_some_and(|i| words[i + 1..].contains(&"exec"))
}

/// hook first-touch (29 §3): the repository brief once per session, JSON for the harness.
pub fn first_touch(stdin: &str) -> Option<String> {
    crate::briefs::first_touch(&hook_state()?, &Value::Object(payload(stdin)?))
}

/// The state folder the hook reads switches from, without creating it.
fn hook_state() -> Option<PathBuf> {
    if let Some(d) = crate::config::var("ENIGMA_STATE_DIR") {
        return Some(PathBuf::from(d));
    }
    let vault = crate::config::var("ENIGMA_VAULT_PATH")?;
    crate::config::derived_state_dir(Path::new(&vault)).ok()
}

/// Every hook block together stays within this many characters (23 §3).
pub const HOOK_BUDGET: usize = 9500;
const RECALL_CUT: &str = "[enigma: recall cut to fit]";
const RECALL_MIN: usize = 200;

/// The health line, the recall block and the personal profile within the budget (23 §3).
pub fn assemble(health: Option<String>, recall: &str, profile: Option<String>) -> String {
    assemble_with(health, recall, profile, None)
}

/// The same with a repository brief after the profile (29 §3): the brief is cut to what the profile leaves.
pub fn assemble_with(health: Option<String>, recall: &str, profile: Option<String>, brief: Option<String>) -> String {
    let chars = |s: &str| s.chars().count();
    let profile = profile.map(|p| format!("{}\n{}", p.trim_end(), crate::profile::END));
    let mut used = health.as_deref().map_or(0, chars) + profile.as_deref().map_or(0, |p| chars(p) + 2);
    let brief = brief.and_then(|b| {
        let room = HOOK_BUDGET.saturating_sub(used + 3).min(crate::briefs::CAP);
        (room >= RECALL_MIN).then(|| b.chars().take(room).collect::<String>())
    });
    used += brief.as_deref().map_or(0, |b| chars(b) + 2);
    let recall = recall.trim_end();
    let left = HOOK_BUDGET.saturating_sub(used + 2 + 1);
    let recall = if recall.is_empty() || left < RECALL_MIN {
        None
    } else if chars(recall) <= left {
        Some(recall.to_string())
    } else {
        let room = left - chars(RECALL_CUT) - 1;
        let head: String = recall.chars().take(room).collect();
        let kept = head.rfind('\n').map_or(head.as_str(), |i| &head[..i]);
        Some(format!("{kept}\n{RECALL_CUT}"))
    };
    used += recall.as_deref().map_or(0, chars);
    debug_assert!(used <= HOOK_BUDGET);
    let parts: Vec<String> = [health, recall, profile, brief].into_iter().flatten().collect();
    format!("{}\n", parts.join("\n\n"))
}

/// The recall part of the hook: exactly 15 §3.
fn recall_part(stdin: &str) -> (String, String) {
    let Some(project) = project_of(stdin) else { return Default::default() };
    let vault = std::env::var("ENIGMA_VAULT_PATH").unwrap_or_default();
    if vault.is_empty() {
        return (String::new(), "enigma session-start: ENIGMA_VAULT_PATH is not set; set it to enable recall.\n".into());
    }
    if !Path::new(&vault).is_dir() {
        let msg = format!("enigma session-start: vault not found at {}; set ENIGMA_VAULT_PATH to enable recall.\n", quote_str(&vault));
        return (String::new(), msg);
    }
    let argv: Vec<String> = [exe().display().to_string(), "recall".into(), "--vault".into(), vault, "--context".into(), "--project".into(), project].into();
    match run_process_for(&argv, "", RECALL_TIMEOUT_SECS) {
        RunOutcome::Exit { code: 0, stdout, .. } => (stdout, String::new()),
        _ => Default::default(),
    }
}

/// Counts tool uses in a transcript and whether any was a log_session (15 §4 step 3).
pub fn tool_uses(text: &str) -> (usize, bool) {
    let (mut count, mut logged) = (0, false);
    for line in text.lines() {
        let Ok(Value::Object(entry)) = serde_json::from_str::<Value>(line.trim()) else { continue };
        let message = match entry.get("message") {
            Some(m) => m.clone(),
            None => Value::Object(entry),
        };
        let Some(content) = message.get("content").and_then(Value::as_array) else { continue };
        for block in content.iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_use")) {
            count += 1;
            logged |= block.get("name").map_or(String::new(), |n| display(&json_to_y(n))).contains("log_session");
        }
    }
    (count, logged)
}

/// hook stop-nudge (15 §4): Some(NUDGE) when the transcript earns one.
pub fn stop_nudge(stdin: &str) -> Option<&'static str> {
    let path = payload(stdin)?.get("transcript_path").and_then(Value::as_str).filter(|p| !p.is_empty())?.to_string();
    if !Path::new(&path).is_file() {
        return None;
    }
    // invalid UTF-8 is dropped, not replaced
    let text = String::from_utf8_lossy(&std::fs::read(&path).ok()?).replace('\u{FFFD}', "");
    let (count, logged) = tool_uses(&text);
    (count >= NUDGE_THRESHOLD && !logged).then_some(NUDGE)
}

// ---------------------------------------------------------------- hook-sync (§5)

pub const EVENTS: [(&str, &str); 2] = [("SessionStart", "session-start"), ("Stop", "stop-nudge")];

/// S: CLAUDE_SETTINGS_PATH when set and non-empty, else ~/.claude/settings.json.
pub fn settings_path() -> PathBuf {
    match std::env::var("CLAUDE_SETTINGS_PATH") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => crate::config::home().join(".claude/settings.json"),
    }
}

pub fn expected(exe: &Path, sub: &str) -> String {
    format!("\"{}\" hook {sub}", exe.display())
}

fn sync_error(msg: String) -> Error {
    Error::new(Kind::SyncError, msg)
}

pub fn read_settings(path: &Path) -> Result<Map<String, Value>> {
    let text = match std::fs::read(path) {
        // a file that is not UTF-8 is refused: rewritten, its bytes would be others
        Ok(b) => String::from_utf8(b).map_err(|e| sync_error(format!("{}: {e}", path.display())))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(sync_error(format!("{}: {e}", path.display()))),
    };
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(&text).map_err(|e| sync_error(format!("{}: {e}", path.display())))? {
        Value::Object(m) => Ok(m),
        _ => Err(sync_error(format!("{}: settings.json must be a JSON object", path.display()))),
    }
}

/// The command of the first hook object of ours for an event, if any.
fn ours(settings: &Map<String, Value>, event: &str, sub: &str) -> Option<String> {
    let markers = [format!("enigma-mcp hook {sub}"), format!("enigma-mcp.exe hook {sub}")];
    let entries = settings.get("hooks")?.get(event)?.as_array()?;
    entries.iter().filter_map(|e| e.get("hooks")?.as_array()).flatten().find_map(|h| {
        let cmd = h.get("command").and_then(Value::as_str).unwrap_or_default();
        let bare = cmd.replace('"', "");
        markers.iter().any(|m| bare.contains(m.as_str())).then(|| cmd.to_string())
    })
}

/// classify → {missing, present, drift} (15 §5).
pub fn classify(settings: &Map<String, Value>, exe: &Path) -> Value {
    let (mut missing, mut present, mut drift) = (vec![], vec![], vec![]);
    for (event, sub) in EVENTS {
        match ours(settings, event, sub) {
            None => missing.push(event),
            Some(cmd) if cmd == expected(exe, sub) => present.push(event),
            Some(_) => drift.push(event),
        }
    }
    json!({"missing": missing, "present": present, "drift": drift})
}

/// Refuses hook data hook-sync cannot merge into without discarding it (15 §5).
fn check_shape(settings: &Map<String, Value>, path: &Path) -> Result<()> {
    let bad = |what: String| Err(Error::new(Kind::InvalidData, format!("{}: {what}; settings left unchanged", path.display())));
    let hooks = match settings.get("hooks") {
        None | Some(Value::Null) => return Ok(()),
        Some(Value::Object(h)) => h,
        Some(_) => return bad("\"hooks\" is not a JSON object".into()),
    };
    for (event, _) in EVENTS {
        match hooks.get(event) {
            None | Some(Value::Null) => {}
            Some(Value::Array(a)) if a.iter().all(Value::is_object) => {}
            Some(Value::Array(_)) => return bad(format!("hooks.{event} holds an entry that is not a JSON object")),
            Some(_) => return bad(format!("hooks.{event} is not a list")),
        }
    }
    Ok(())
}

/// hook-sync: the classification taken before any write; installs missing events when asked.
pub fn hook_sync(path: &Path, exe: &Path, install: bool) -> Result<Value> {
    let mut settings = read_settings(path)?;
    check_shape(&settings, path)?;
    let report = classify(&settings, exe);
    let missing: Vec<&str> = report["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if install && !missing.is_empty() {
        let hooks = settings.entry("hooks").or_insert(Value::Null);
        if !hooks.is_object() {
            *hooks = json!({});
        }
        let hooks = hooks.as_object_mut().expect("just made an object");
        for (event, sub) in EVENTS.iter().filter(|(e, _)| missing.contains(e)) {
            let list = hooks.entry(*event).or_insert(Value::Null);
            if !list.is_array() {
                *list = json!([]);
            }
            if let Some(a) = list.as_array_mut() {
                a.push(json!({"hooks": [{"type": "command", "command": expected(exe, sub)}]}));
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(&e, parent))?;
        }
        // temp file, then rename: a crash can never leave settings.json cut short
        let text = format!("{}\n", crate::json::indented(&settings));
        crate::vault::replace_owned(path, ".enigma-tmp", "settings_replace", None, text.as_bytes()).map_err(|e| Error::io(&e, path))?;
    }
    Ok(report)
}
