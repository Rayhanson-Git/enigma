//! A profile that keeps itself current (28): the nightly focus, proposals that wait seven nights, second ratings.
use crate::error::{Error, Result};
use crate::extractor::Complete;
use crate::switches::Switches;
use crate::vault::Vault;
use chrono::{Duration, NaiveDate};
use serde_json::{Value, json};
use std::path::Path;

const HEADING: &str = "## Current focus";
const FOCUS_CAP: usize = 1200;
const SHRINK: f64 = 0.20;
const WAIT_DAYS: i64 = 7;
const PROPOSALS: &str = "proposals.json";
const DEFAULT_TIMEBOUND: [&str; 2] = ["What he is building", "Current focus"];

pub const PROMPT: &str = "From the notes below, write the owner's current focus as at most 5 short lines. If a note shows that a line of the profile is out of date, propose its replacement. Reply with ONLY a JSON object: {\"focus\": [\"<line>\"], \"proposals\": [{\"old\": \"<a whole line of the profile>\", \"new\": \"<its replacement>\", \"source\": \"<the vault path that shows it>\"}]}.\n";

fn dir(state: &Path) -> std::path::PathBuf {
    state.join("profile")
}

fn keep_history(state: &Path, old: &str, now: &chrono::NaiveDateTime) -> Result<()> {
    let h = dir(state).join("history");
    std::fs::create_dir_all(&h).map_err(|e| Error::io(&e, &h))?;
    let f = h.join(format!("personal-{}.md", now.format("%Y%m%d-%H%M%S")));
    std::fs::write(&f, old).map_err(|e| Error::io(&e, &f))
}

/// The profile with its Current focus section replaced (or appended).
pub fn with_focus(profile: &str, lines: &[String]) -> String {
    let mut focus = String::new();
    for l in lines.iter().take(5) {
        if focus.chars().count() + l.chars().count() + 3 > FOCUS_CAP {
            break;
        }
        focus.push_str(&format!("- {}\n", l.trim().trim_start_matches("- ")));
    }
    let section = format!("{HEADING}\n{focus}");
    match profile.find(HEADING) {
        Some(at) => {
            let rest = &profile[at + HEADING.len()..];
            let end = rest.find("\n## ").map_or(profile.len(), |i| at + HEADING.len() + i + 1);
            format!("{}{section}{}", &profile[..at], &profile[end..])
        }
        None => format!("{}\n\n{section}", profile.trim_end()),
    }
}

/// The sources of the focus (28 §1): this fortnight's sessions, open tasks, this fortnight's decisions.
pub fn sources(v: &Vault, today: NaiveDate) -> String {
    let since = today - Duration::days(14);
    let mut out = String::new();
    for (abs, rel) in crate::search::walk(v, Some("Claude/Sessions")).unwrap_or_default() {
        let fresh = std::fs::metadata(&abs).and_then(|m| m.modified()).is_ok_and(|t| chrono::DateTime::<chrono::Local>::from(t).date_naive() >= since);
        if fresh && let Ok(t) = crate::vault::read_lenient(&abs) {
            out.push_str(&format!("\n--- {rel} ---\n{}\n", t.chars().take(1500).collect::<String>()));
        }
    }
    if let Ok(t) = v.read("Claude/Tasks.md") {
        let open: Vec<&str> = t.lines().filter(|l| l.trim_start().starts_with("- [ ]")).collect();
        out.push_str(&format!("\n--- open tasks ---\n{}\n", open.join("\n")));
    }
    if let Ok(t) = v.read("Claude/Decisions.md") {
        let recent: Vec<&str> = t.lines().filter(|l| l.get(2..12).and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).is_some_and(|d| d >= since)).collect();
        out.push_str(&format!("\n--- recent decisions ---\n{}\n", recent.join("\n")));
    }
    out
}

fn section_of(profile: &str, line: &str) -> Option<String> {
    let at = profile.find(line)?;
    profile[..at].lines().rev().find(|l| l.starts_with("## ")).map(|h| h.trim_start_matches("## ").trim().to_string())
}

fn approved(v: &Vault, source: &str) -> bool {
    !source.starts_with("Claude/Inbox/")
        && crate::passages::kind(source, None) != crate::passages::Kind::Derived
        && v.resolve(source).is_ok_and(|p| p.is_file())
}

fn load(state: &Path) -> Vec<Value> {
    std::fs::read(dir(state).join(PROPOSALS)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(state: &Path, all: &[Value]) -> Result<()> {
    let f = dir(state).join(PROPOSALS);
    std::fs::write(&f, crate::json::indented(&all)).map_err(|e| Error::io(&e, &f))
}

/// refresh(v, state, complete, now) (28 §1-2): one sealed call; the focus replaced; proposals kept → its line.
pub fn refresh(v: &Vault, state: &Path, complete: &dyn Complete, now: &chrono::NaiveDateTime) -> Result<String> {
    let sw = Switches::load(state);
    if !sw.on("seal") {
        return Err(Error::vault("the profile refresh needs the seal on"));
    }
    let Some(profile) = crate::profile::published(state) else { return Ok("focus: no profile is published".into()) };
    crate::lanes::reserve(state, "claude")?;
    let reply = complete.complete_json(&format!("{PROMPT}\n--- the profile ---\n{profile}\n{}", sources(v, now.date())))?;
    let lines: Vec<String> = reply["focus"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)).collect();
    let built = with_focus(&profile, &lines);
    let (old_n, new_n) = (profile.chars().count() as f64, built.chars().count() as f64);
    if new_n < old_n * (1.0 - SHRINK) {
        return Ok(format!("profile refresh refused: it would shrink by {:.0}%", (1.0 - new_n / old_n) * 100.0));
    }
    let mut all = load(state);
    let mut kept = 0;
    for p in reply["proposals"].as_array().into_iter().flatten() {
        let (Some(old), Some(new), Some(source)) = (p["old"].as_str(), p["new"].as_str(), p["source"].as_str()) else { continue };
        if !approved(v, source) || !built.contains(old) {
            continue;
        }
        let id = crate::store::sha256_hex(format!("{old}\n{new}").as_bytes())[..8].to_string();
        if !all.iter().any(|x| x["id"] == json!(id)) {
            all.push(json!({"id": id, "section": section_of(&built, old), "old": old, "new": new, "source": source, "created": now.date().to_string(), "status": "pending"}));
            kept += 1;
        }
    }
    std::fs::create_dir_all(dir(state)).map_err(|e| Error::io(&e, &dir(state)))?;
    save(state, &all)?;
    if built != profile {
        keep_history(state, &profile, now)?;
        crate::profile::publish(state, &built).map_err(|e| Error::io(&e, state))?;
    }
    Ok(format!("focus: refreshed ({} lines); {kept} new proposal(s)", lines.len().min(5)))
}

/// apply(state, now) (28 §2): time-bound proposals after 7 nights, ticked ones at once → notice lines.
pub fn apply(v: &Vault, state: &Path, now: &chrono::NaiveDateTime) -> Result<Vec<String>> {
    let Some(mut profile) = crate::profile::published(state) else { return Ok(vec![]) };
    let sw = Switches::load(state);
    let listed = sw.list("timebound_sections");
    let timebound: Vec<String> = if listed.is_empty() { DEFAULT_TIMEBOUND.iter().map(|s| s.to_string()).collect() } else { listed };
    let mut all = load(state);
    let mut notices = vec![];
    let before = profile.clone();
    for p in all.iter_mut().filter(|p| matches!(p["status"].as_str(), Some("pending" | "ticked"))) {
        let section = p["section"].as_str().unwrap_or("");
        let created = p["created"].as_str().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).unwrap_or(now.date());
        let due = p["status"] == "ticked" || (timebound.iter().any(|t| t == section) && now.date() >= created + Duration::days(WAIT_DAYS));
        let text = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let (old, new, source) = (text("old"), text("new"), text("source"));
        if !due || !profile.contains(&old) || !approved(v, &source) {
            continue;
        }
        profile = profile.replacen(&old, &new, 1);
        p["status"] = json!("applied");
        notices.push(format!("{} updated \"{new}\" (source {source})", now.date()));
    }
    if profile != before {
        keep_history(state, &before, now)?;
        crate::profile::publish(state, &profile).map_err(|e| Error::io(&e, state))?;
        let log = dir(state).join("notices.log");
        let mut text = std::fs::read_to_string(&log).unwrap_or_default();
        text.push_str(&notices.iter().map(|n| format!("{n}\n")).collect::<String>());
        std::fs::write(&log, text).map_err(|e| Error::io(&e, &log))?;
    }
    save(state, &all)?;
    Ok(notices)
}

/// tick or untick a proposal (28 §2).
pub fn mark(state: &Path, id: &str, ticked: bool) -> Result<()> {
    let mut all = load(state);
    let p = all.iter_mut().find(|p| p["id"] == json!(id)).ok_or_else(|| Error::invalid(format!("no proposal {id}")))?;
    p["status"] = json!(if ticked { "ticked" } else { "unticked" });
    save(state, &all)
}

pub fn proposals(state: &Path) -> Vec<Value> {
    load(state)
}

/// Second ratings (28 §3): the bottom 15% of the first family's values; without the Codex lane they wait.
pub fn second_ratings(state: &Path) -> Result<String> {
    let store = crate::store::Store::open(state)?;
    let n = store.values()?.len();
    let bottom = (n * 15).div_ceil(100);
    if !crate::lanes::preflight_passed(state) {
        return Ok(format!("second ratings: {bottom} wait (the Codex lane is off)"));
    }
    Ok(format!("second ratings: {bottom} to rate by the second family; the rating call is not built yet"))
}
