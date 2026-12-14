//! The health line at session start (23 §1): one sentence when the night has a problem, nothing on a healthy day.
use crate::switches::Switches;
use serde_json::Value;
use std::path::Path;

const UNFINISHED_AFTER: u64 = 2 * 3600;
const STALE_AFTER: u64 = 26 * 3600;

fn local(epoch: u64, format: &str) -> String {
    jiff::Timestamp::from_second(epoch as i64).map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime(format).to_string()).unwrap_or_default()
}

/// The night's problem (23 §1 rules 2-5), or none.
pub fn night_problem(home: &Path, now: u64) -> Option<String> {
    let finished: Option<Value> = std::fs::read(home.join("night-finished.stamp")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let Some((done, exit)) = finished.and_then(|f| Some((f["finished"].as_u64()?, f["exit"].as_i64().unwrap_or(0)))) else {
        return Some("has no record of a finished night".into());
    };
    let started = std::fs::read_to_string(home.join("night-started.stamp")).ok().and_then(|s| s.trim().parse::<f64>().ok()).map(|s| s as u64);
    if let Some(s) = started.filter(|s| *s > done && now.saturating_sub(*s) > UNFINISHED_AFTER) {
        return Some(format!("started at {} and did not finish", local(s, "%H:%M on %Y-%m-%d")));
    }
    if now.saturating_sub(done) > STALE_AFTER {
        return Some(format!("has not finished since {}", local(done, "%Y-%m-%d")));
    }
    (exit != 0).then(|| format!("ended with a problem on {} (exit {exit})", local(done, "%Y-%m-%d")))
}

/// health_line(switches, skipped, now) (23 §1); `skipped` = notes the read guards skipped in this run.
pub fn health_line(sw: &Switches, skipped: usize, now: u64) -> Option<String> {
    if !sw.on("pulse") {
        return None;
    }
    if let Some(home) = sw.path("night_home")
        && let Some(problem) = night_problem(&home, now)
    {
        let log = home.join("nightly.log");
        return Some(format!("Enigma health: the nightly memory run {problem}; memory may be out of date (log: {}).", log.display()));
    }
    (skipped > 0).then(|| format!("Enigma health: {skipped} note(s) could not be read and were skipped; nothing was counted as deleted."))
}
