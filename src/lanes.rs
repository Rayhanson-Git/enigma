//! Lanes, the daily allowance and the weekly Codex budget (27 §2).
use crate::error::{Error, Kind, Result};
use crate::extractor::{Cli, Extract};
use crate::graph::Extraction;
use crate::switches::Switches;
use chrono::{Datelike, Duration, Local, NaiveDate};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const FILE: &str = "allowance.json";
const LOCK: &str = "allowance.lock";

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn number(sw: &Switches, key: &str) -> Option<u64> {
    sw.path(key).and_then(|p| p.to_string_lossy().trim().parse().ok())
}

/// Runs f on the allowance file under its OS lock and writes it back.
fn with_allowance<T>(state: &Path, f: impl FnOnce(&mut Map<String, Value>) -> Result<T>) -> Result<T> {
    std::fs::create_dir_all(state).map_err(|e| Error::io(&e, state))?;
    let lock_path = state.join(LOCK);
    // write, not append: Windows refuses to lock a handle that may only append ("Access is denied")
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).map_err(|e| Error::io(&e, &lock_path))?;
    lock.lock().map_err(|e| Error::io(&e, &lock_path))?;
    let file = state.join(FILE);
    // only a missing file starts a new ledger: one that cannot be read or parsed would lose today's count and halts
    let broken = |why: String| Error::new(Kind::RunFailure, format!("the allowance {} cannot be read ({why}); no call is made, the file is left as it is", file.display()));
    let mut a: Map<String, Value> = match std::fs::read(&file) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| broken(e.to_string()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(broken(e.to_string())),
    };
    let (day, week) = (today().to_string(), monday(today()).to_string());
    if a.get("day").and_then(Value::as_str) != Some(&day) {
        a.insert("day".into(), json!(day));
        a.insert("used".into(), json!(0));
    }
    if a.get("week").and_then(Value::as_str) != Some(&week) {
        a.insert("week".into(), json!(week));
        a.insert("codex_week_used".into(), json!(0));
    }
    let out = f(&mut a)?;
    let tmp = state.join(format!("{FILE}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, crate::json::indented(&Value::Object(a))).and_then(|_| std::fs::rename(&tmp, &file)).map_err(|e| Error::io(&e, &file))?;
    Ok(out)
}

/// Until when a lane rests after a usage limit, when it does.
pub fn resting(state: &Path, lane: &str) -> Option<NaiveDate> {
    let a: Map<String, Value> = std::fs::read(state.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    a.get("halts").and_then(|h| h.get(lane)).and_then(Value::as_str).and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).filter(|until| *until > today())
}

/// Is a lane resting after a usage limit?
pub fn halted(state: &Path, lane: &str) -> bool {
    resting(state, lane).is_some()
}

/// Rests a lane after a usage limit: Codex until next Monday, Claude until tomorrow → the date.
pub fn halt(state: &Path, lane: &str) -> Result<NaiveDate> {
    let until = if lane == "codex" { monday(today()) + Duration::days(7) } else { today() + Duration::days(1) };
    with_allowance(state, |a| {
        let halts = a.entry("halts").or_insert(json!({}));
        if !halts.is_object() {
            *halts = json!({});
        }
        halts[lane] = json!(until.to_string());
        Ok(until)
    })
}

/// reserve(state, lane): one call counted before it starts, under the lock (27 §2).
/// Today's calls and the day's cap, if one is set (27 §2): the re-read leaves the other stages half (27 §6).
pub fn used_today(state: &Path) -> Result<(u64, Option<u64>)> {
    let cap = number(&Switches::load(state), "daily_calls");
    with_allowance(state, |a| Ok((a.get("used").and_then(Value::as_u64).unwrap_or(0), cap)))
}

pub fn reserve(state: &Path, lane: &str) -> Result<()> {
    let sw = Switches::load(state);
    let (cap, week_cap) = (number(&sw, "daily_calls"), number(&sw, "codex_week_calls"));
    with_allowance(state, |a| {
        // a resting lane gets no call, whoever asks (27 §2): looked at under the same lock as the count
        let rest = a.get("halts").and_then(|h| h.get(lane)).and_then(Value::as_str).and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        if let Some(until) = rest.filter(|until| *until > today()) {
            return Err(Error::new(Kind::Deferred, format!("the {lane} lane rests until {until} after a usage limit")));
        }
        let used = a.get("used").and_then(Value::as_u64).unwrap_or(0);
        if let Some(cap) = cap.filter(|c| used >= *c) {
            return Err(Error::new(Kind::CapReached, format!("cap reached: {used} of {cap} calls today")));
        }
        let week_used = a.get("codex_week_used").and_then(Value::as_u64).unwrap_or(0);
        if lane == "codex" {
            if let Some(w) = week_cap.filter(|w| week_used >= *w) {
                return Err(Error::new(Kind::CapReached, format!("cap reached: {week_used} of {w} Codex calls this week")));
            }
            a.insert("codex_week_used".into(), json!(week_used + 1));
        }
        a.insert("used".into(), json!(used + 1));
        Ok(())
    })
}

/// The lanes of 27 §2 as one extractor.
pub struct Lanes {
    mode: String,
    claude: Cli,
    codex: Cli,
    codex_allowed: bool,
    state: PathBuf,
}

fn key(name: &str, ty: &str) -> (String, String) {
    (crate::text::casefold(name), ty.to_string())
}

fn union(into: &mut Extraction, more: Extraction) {
    let seen: HashSet<(String, String)> = into.entities.iter().map(|e| key(&e.name, &e.ty)).collect();
    into.entities.extend(more.entities.into_iter().filter(|e| !seen.contains(&key(&e.name, &e.ty))));
    let rel = |r: &crate::graph::Relation| format!("{}|{}|{}", crate::text::casefold(&r.from), r.rel, crate::text::casefold(&r.to));
    let rels: HashSet<String> = into.relations.iter().map(rel).collect();
    into.relations.extend(more.relations.into_iter().filter(|r| !rels.contains(&rel(r))));
}

impl Extract for Lanes {
    fn extract(&self, path: &str, content: &str) -> Result<Extraction> {
        let codex_ok = self.codex_allowed && !crate::redact::sensitive(content) && !halted(&self.state, "codex");
        let claude_ok = !halted(&self.state, "claude");
        let plan: Vec<&str> = match self.mode.as_str() {
            "codex" => [codex_ok.then_some("codex")].into_iter().flatten().collect(),
            "both" => [claude_ok.then_some("claude"), codex_ok.then_some("codex")].into_iter().flatten().collect(),
            _ => [claude_ok.then_some("claude")].into_iter().flatten().collect(),
        };
        if plan.is_empty() {
            return Err(Error::new(Kind::Deferred, format!("no lane may read {path} now; it waits")));
        }
        let mut out = Extraction::default();
        for lane in plan {
            reserve(&self.state, lane)?;
            let res = if lane == "codex" { self.codex.extract(path, &crate::redact::redact(content).0) } else { self.claude.extract(path, content) };
            match res {
                Err(e) if e.kind == Kind::UsageLimit => {
                    let until = halt(&self.state, lane)?;
                    return Err(Error::new(Kind::UsageLimit, format!("alert: the {lane} lane hit a usage limit and rests until {until} ({})", e.msg)));
                }
                Err(e) => return Err(e),
                Ok(x) => {
                    // a Codex reply that holds a secret is not kept (27 §2)
                    if lane == "codex" && x.entities.iter().any(|e| crate::redact::sensitive(&format!("{} {}", e.name, e.summary))) {
                        return Err(Error::new(Kind::ExtractorError, "codex reply held: it holds a secret"));
                    }
                    union(&mut out, x);
                }
            }
        }
        Ok(out)
    }

    fn sealed(&self) -> bool {
        self.claude.sealed() && self.codex.sealed()
    }
}

pub const PREFLIGHT: &str = "codex-preflight.json";

/// Has the Codex preflight (planted secret not returned, tool list empty) recorded a pass?
pub fn preflight_passed(state: &Path) -> bool {
    std::fs::read(state.join(PREFLIGHT)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v| v["passed"] == json!(true))
}

/// May Codex be used at all (27 §2)? One test for the notes and the merge judge.
fn codex_allowed(sw: &Switches, state: &Path) -> bool {
    // the preflight itself is not built yet, so Codex stays off
    sw.on("seal") && sw.path("codex_home").is_some() && preflight_passed(state)
}

fn bad_lane(mode: &str) -> Error {
    Error::new(Kind::ExtractorError, format!("extractor_lane must be claude, codex or both, got {mode}"))
}

/// The merge judge's backend under the switches (27 §2). None: no lane is recorded and either the mode is full,
/// where the judge then makes no call, or `merge_model` is off, so 06 §5.4 decides as before.
pub fn judge_backend(state: &Path) -> Result<Option<&'static str>> {
    let sw = Switches::load(state);
    let refuse = |why: &str| Err(Error::new(Kind::ExtractorError, why));
    match sw.path("extractor_lane").map(|p| p.to_string_lossy().into_owned()).as_deref() {
        None if sw.mode("mode") == "full" || sw.mode("merge_model") == "off" => Ok(None),
        None => refuse("the merge judge needs a recorded lane while merge_model is not off: record extractor_lane first"),
        Some("claude" | "both") => Ok(Some("claude")),
        Some("codex") if codex_allowed(&sw, state) => Ok(Some("codex")),
        Some("codex") => refuse("the merge judge cannot use Codex: extractor_lane is codex, and Codex needs seal on, codex_home set and a passed preflight"),
        Some(mode) => Err(bad_lane(mode)),
    }
}

/// The Claude command of a night stage that calls Claude itself (the profile's focus, the keys). Under `full` no
/// lane is built in (27 §2): with none recorded the stage makes no call.
pub fn stage_claude(state: &Path) -> Result<Cli> {
    let sw = Switches::load(state);
    if sw.mode("mode") == "full" && sw.path("extractor_lane").is_none() {
        return Err(Error::new(Kind::Deferred, "no cloud lane is recorded; no call was made (enigma-mcp switch extractor_lane claude)".to_string()));
    }
    Cli::for_lane("claude", state)
}

/// The extractor for indexing (27 §2): the lanes when a lane or a cap is set, else 06 §5.8 as today. Under full the
/// built-in cap always gives the lanes, and with neither a lane nor `--backend` no call is made.
pub fn extractor(backend: Option<&str>, state: &Path) -> Result<Box<dyn Extract>> {
    let sw = Switches::load(state);
    let full = sw.mode("mode") == "full";
    let mode = sw.path("extractor_lane").map(|p| p.to_string_lossy().into_owned());
    // the name 06 §5.4 would use: the flag, else, with no lane recorded, the variable as given (an empty value is a
    // value); the variable is lite's and is never read under full
    let named = backend.map(String::from).or_else(|| std::env::var("ENIGMA_EXTRACTOR").ok().filter(|_| mode.is_none() && !full));
    // an unknown name skips the lanes, so the next line refuses it by name as before (14 §2)
    let unknown = named.as_deref().is_some_and(|b| !["codex", "claude"].contains(&b));
    if unknown || (mode.is_none() && sw.path("daily_calls").is_none() && sw.path("codex_week_calls").is_none()) {
        return Ok(Box::new(Cli::extraction(backend, Some(state))?));
    }
    let mode = match mode.or(named) {
        Some(m) => m,
        // under full no lane is built in: nothing is sent and the notes wait as under a reached cap (27 §2)
        None if full => return Ok(Box::new(Cli::no_lane())),
        None => "codex".into(),
    };
    if !matches!(mode.as_str(), "claude" | "codex" | "both") {
        return Err(bad_lane(&mode));
    }
    let codex = Cli::for_lane("codex", state)?;
    // the CLI reads the switch file again: Codex only when the one it will call was itself built sealed (24 §1)
    let codex_allowed = codex_allowed(&sw, state) && codex.sealed();
    Ok(Box::new(Lanes { mode, claude: Cli::for_lane("claude", state)?, codex, codex_allowed, state: state.to_path_buf() }))
}

#[cfg(test)]
mod tests {
    // text in and out, so this reads the same whatever date library the code uses
    fn monday_of(day: &str) -> String {
        super::monday(day.parse().unwrap()).to_string()
    }

    #[test]
    fn the_week_starts_on_monday() {
        for day in ["2026-07-06", "2026-07-07", "2026-07-08", "2026-07-09", "2026-07-10", "2026-07-11", "2026-07-12"] {
            assert_eq!(monday_of(day), "2026-07-06", "{day}");
        }
        assert_eq!(monday_of("2026-07-13"), "2026-07-13");
        for day in ["2026-12-28", "2026-12-31", "2027-01-01", "2027-01-03"] {
            assert_eq!(monday_of(day), "2026-12-28", "{day}");
        }
        assert_eq!(monday_of("2027-01-04"), "2027-01-04");
        assert_eq!(monday_of("2024-03-02"), "2024-02-26");
    }
}
