//! Lanes, the daily allowance and the weekly Codex budget (27 §2).
use crate::error::{Error, Kind, Result};
use crate::extractor::{Cli, Extract};
use crate::graph::Extraction;
use crate::switches::Switches;
use jiff::ToSpan;
use jiff::civil::Date;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const FILE: &str = "allowance.json";
const LOCK: &str = "allowance.lock";

fn today() -> Date {
    jiff::ZonedDateTime::now().date()
}

fn monday(d: Date) -> Date {
    d - i64::from(d.weekday().to_monday_zero_offset()).days()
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
        a.remove("by");
    }
    if a.get("week").and_then(Value::as_str) != Some(&week) {
        a.insert("week".into(), json!(week));
        for agent in crate::agents::AGENTS.iter().filter(|g| g.week_cap.is_some()) {
            a.insert(week_key(agent.name), json!(0));
        }
    }
    let out = f(&mut a)?;
    let tmp = state.join(format!("{FILE}.{}.tmp", std::process::id()));
    crate::vault::write_synced(&tmp, crate::json::indented(&Value::Object(a))).and_then(|_| crate::vault::retry("state_replace", || std::fs::rename(&tmp, &file))).map_err(|e| Error::io(&e, &file))?;
    Ok(out)
}

/// The allowance's key of an agent's calls this week.
fn week_key(agent: &str) -> String {
    format!("{agent}_week_used")
}

/// Until when a lane rests after a usage limit, when it does.
pub fn resting(state: &Path, lane: &str) -> Option<Date> {
    let a: Map<String, Value> = std::fs::read(state.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    a.get("halts").and_then(|h| h.get(lane)).and_then(Value::as_str).and_then(crate::text::parse_day).filter(|until| *until > today())
}

/// Is a lane resting after a usage limit?
pub fn halted(state: &Path, lane: &str) -> bool {
    resting(state, lane).is_some()
}

/// Rests a lane after a usage limit: an agent with a weekly budget until next Monday, any other until tomorrow → the date.
pub fn halt(state: &Path, lane: &str) -> Result<Date> {
    let weekly = crate::agents::get(lane).is_some_and(|a| a.week_cap.is_some());
    let until = if weekly { monday(today()) + 7.days() } else { today() + 1.days() };
    with_allowance(state, |a| {
        let halts = a.entry("halts").or_insert(json!({}));
        if !halts.is_object() {
            *halts = json!({});
        }
        halts[lane] = json!(until.to_string());
        Ok(until)
    })
}

/// Rests the lane when a call of its own ended at a usage limit (27 §9 step 4), so that no later step of the night asks again.
pub fn halt_on_limit(state: &Path, lane: &str, e: &Error) {
    if e.kind == Kind::UsageLimit {
        let _ = halt(state, lane); // a halt that cannot be written costs the next step one more refused call
    }
}

/// Today's calls and the day's cap, if one is set (27 §2): the re-read leaves the other stages half (27 §6).
pub fn used_today(state: &Path) -> Result<(u64, Option<u64>)> {
    let cap = number(&Switches::load(state), "daily_calls");
    with_allowance(state, |a| Ok((a.get("used").and_then(Value::as_u64).unwrap_or(0), cap)))
}

/// reserve(state, lane): one call counted before it starts, under the lock (27 §2).
pub fn reserve(state: &Path, lane: &str) -> Result<()> {
    let sw = Switches::load(state);
    // a no that was recorded while the run was under way holds from its next call (27 §2)
    if sw.no_cloud() {
        return Err(Error::new(Kind::CapReached, crate::extractor::REFUSED));
    }
    // the agent's weekly budget, when it has one: (its title, the cap if one is set)
    let weekly = crate::agents::get(lane).and_then(|a| Some((a.title, number(&sw, a.week_cap?))));
    let cap = number(&sw, "daily_calls");
    with_allowance(state, |a| {
        // a resting lane gets no call, whoever asks (27 §2): looked at under the same lock as the count
        let rest = a.get("halts").and_then(|h| h.get(lane)).and_then(Value::as_str).and_then(crate::text::parse_day);
        if let Some(until) = rest.filter(|until| *until > today()) {
            return Err(Error::new(Kind::Deferred, format!("the {lane} lane rests until {until} after a usage limit")));
        }
        let used = a.get("used").and_then(Value::as_u64).unwrap_or(0);
        if let Some(cap) = cap.filter(|c| used >= *c) {
            return Err(Error::new(Kind::CapReached, format!("cap reached: {used} of {cap} calls today")));
        }
        if let Some((title, week_cap)) = weekly {
            let week_used = a.get(&week_key(lane)).and_then(Value::as_u64).unwrap_or(0);
            if let Some(w) = week_cap.filter(|w| week_used >= *w) {
                return Err(Error::new(Kind::CapReached, format!("cap reached: {week_used} of {w} {title} calls this week")));
            }
            a.insert(week_key(lane), json!(week_used + 1));
        }
        a.insert("used".into(), json!(used + 1));
        // 27 §9 step 8: the day's calls by agent
        if sw.on("agent_check") {
            let by = a.entry("by").or_insert(json!({}));
            if !by.is_object() {
                *by = json!({}); // edited by hand: a tally stops no call
            }
            by[lane] = json!(by[lane].as_u64().unwrap_or(0) + 1);
        }
        Ok(())
    })
}

/// The lanes of 27 §2 as one extractor.
pub struct Lanes {
    mode: String,
    /// Every agent of the table with its extractor and whether it may be used at all, in the table's order. Under
    /// `agent_check` that is found out at the agent's first note (27 §9): Err holds the line that says why not.
    agents: Vec<(&'static crate::agents::Agent, Cli, Known)>,
    state: PathBuf,
}

/// Whether an agent may be used, once it is known; Err is the line that says why not.
type Known = std::sync::OnceLock<std::result::Result<(), String>>;

impl Lanes {
    fn may(&self, agent: &'static crate::agents::Agent, cli: &Cli, known: &Known) -> bool {
        known.get_or_init(|| crate::agents::usable(&self.state, agent, cli)).is_ok()
    }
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
        // `both` asks every agent; a named lane asks that one; an agent whose text is redacted never gets a sensitive note
        let in_mode: Vec<_> = self.agents.iter().filter(|(a, _, _)| self.mode == "both" || self.mode == a.name).collect();
        // resting comes first: a resting agent gets no call, so it is not checked either (27 §9)
        let plan: Vec<_> = in_mode
            .iter()
            .filter(|(a, cli, known)| !halted(&self.state, a.name) && self.may(a, cli, known) && !(a.redacted && crate::redact::sensitive(content)))
            .collect();
        // 27 §9 step 5: the run stops, as at a reached cap, only when no agent of the lane may be used at all; a
        // note that one agent may not read waits as before
        let barred: Vec<String> = in_mode.iter().filter_map(|(_, _, known)| known.get()?.clone().err()).filter(|line| !line.is_empty()).collect();
        if plan.is_empty() && !barred.is_empty() && barred.len() == in_mode.len() {
            return Err(Error::new(Kind::CapReached, barred[0].clone()));
        }
        if plan.is_empty() {
            return Err(Error::new(Kind::Deferred, format!("no lane may read {path} now; it waits")));
        }
        let mut out = Extraction::default();
        for (agent, cli, _) in plan {
            let lane = agent.name;
            reserve(&self.state, lane)?;
            let res = if agent.redacted { cli.extract(path, &crate::redact::redact(content).0) } else { cli.extract(path, content) };
            match res {
                Err(e) if e.kind == Kind::UsageLimit => {
                    let until = halt(&self.state, lane)?;
                    return Err(Error::new(Kind::UsageLimit, format!("alert: the {lane} lane hit a usage limit and rests until {until} ({})", e.msg)));
                }
                Err(e) => return Err(e),
                Ok(x) => {
                    // a redacted agent's reply that holds a secret is not kept (27 §2)
                    if agent.redacted && x.entities.iter().any(|e| crate::redact::sensitive(&format!("{} {}", e.name, e.summary))) {
                        return Err(Error::new(Kind::ExtractorError, format!("{lane} reply held: it holds a secret")));
                    }
                    union(&mut out, x);
                }
            }
        }
        Ok(out)
    }

    fn sealed(&self) -> bool {
        self.agents.iter().all(|(_, cli, _)| cli.sealed())
    }

    fn alerts(&self) -> Vec<String> {
        // only what was found out: the 2.0 rules leave an empty line, and say nothing
        self.agents.iter().filter_map(|(_, _, known)| known.get()?.clone().err()).filter(|line| !line.is_empty()).collect()
    }
}

pub const PREFLIGHT: &str = "codex-preflight.json";

/// Has the Codex preflight (planted secret not returned, tool list empty) recorded a pass?
pub fn preflight_passed(state: &Path) -> bool {
    std::fs::read(state.join(PREFLIGHT)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v| v["passed"] == json!(true))
}

/// May an agent be used at all under the 2.0 rules (27 §2)? One test for the notes and the merge judge. An agent
/// with a preflight needs the seal, its home and a recorded pass; the preflight itself was never built, so such an
/// agent stays off. With `agent_check` on, 27 §9 decides instead.
fn allowed(agent: &crate::agents::Agent, sw: &Switches, state: &Path) -> bool {
    agent.preflight.is_none() || (sw.on("seal") && agent.home.is_none_or(|(home, _)| sw.path(home).is_some()) && preflight_passed(state))
}

fn bad_lane(mode: &str) -> Error {
    Error::new(Kind::ExtractorError, format!("extractor_lane must be {} or both, got {mode}", crate::agents::names()))
}

/// The merge judge's backend under the switches (27 §2). None: no lane is recorded and either the mode is full,
/// where the judge then makes no call, or `merge_model` is off, so 06 §5.4 decides as before.
pub fn judge_backend(state: &Path) -> Result<Option<&'static str>> {
    let sw = Switches::load(state);
    let refuse = |why: &str| Err(Error::new(Kind::ExtractorError, why));
    match sw.lane().as_deref() {
        None if sw.mode("mode") == "full" || sw.mode("merge_model") == "off" => Ok(None),
        None => refuse("the merge judge needs a recorded lane while merge_model is not off: record extractor_lane first"),
        // `both`: the judge is the first agent of the table
        Some(mode) => match if mode == "both" { crate::agents::AGENTS.first() } else { crate::agents::get(mode) } {
            None => Err(bad_lane(mode)),
            // 27 §9 step 5: under the check the judge is built only for an agent that passed
            Some(agent) if sw.on("agent_check") => match crate::agents::usable(state, agent, &Cli::for_lane(agent.name, state)?) {
                Ok(()) => Ok(Some(agent.name)),
                Err(line) => refuse(&format!("the merge judge cannot use {}: {line}", agent.title)),
            },
            Some(agent) if mode == "both" || allowed(agent, &sw, state) => Ok(Some(agent.name)),
            Some(agent) => refuse(&format!(
                "the merge judge cannot use {title}: extractor_lane is {name}, and {title} needs seal on, {home} set and a passed preflight",
                title = agent.title,
                name = agent.name,
                home = agent.home.map_or("its home", |h| h.0)
            )),
        },
    }
}

/// The command of a night stage that makes its own call (the profile's focus, the keys). Under `full` no lane is
/// built in (27 §2): with none recorded the stage makes no call. The call goes to the first agent of the table;
/// under `agent_check` to the recorded lane's agent, and only when it passed its check (27 §9 steps 5 and 7).
pub fn stage_agent(state: &Path) -> Result<Cli> {
    let sw = Switches::load(state);
    let lane = sw.lane();
    // a word in the file that names no lane is not taken for the first agent
    if let Some(word) = lane.as_deref().filter(|l| *l != "both" && crate::agents::get(l).is_none()) {
        return Err(bad_lane(word));
    }
    if sw.no_cloud() {
        return Err(Error::new(Kind::Deferred, crate::extractor::REFUSED));
    }
    if sw.mode("mode") == "full" && lane.is_none() {
        return Err(Error::new(Kind::Deferred, "no cloud lane is recorded; no call was made (enigma-mcp switch extractor_lane claude)".to_string()));
    }
    let first = &crate::agents::AGENTS[0];
    if !sw.on("agent_check") {
        return Cli::for_lane(first.name, state);
    }
    let agent = lane.as_deref().and_then(crate::agents::get).unwrap_or(first);
    let cli = Cli::for_lane(agent.name, state)?;
    crate::agents::usable(state, agent, &cli).map_err(|line| Error::new(Kind::Deferred, line))?;
    Ok(cli)
}

/// The extractor for indexing (27 §2): the lanes when a lane or a cap is set, else 06 §5.8 as today. Under full the
/// built-in cap always gives the lanes, and with neither a lane nor `--backend` no call is made.
pub fn extractor(backend: Option<&str>, state: &Path) -> Result<Box<dyn Extract>> {
    let sw = Switches::load(state);
    // the owner's recorded no closes every door first: no flag, variable or mode opens one
    if sw.no_cloud() {
        return Ok(Box::new(Cli::no_lane(crate::extractor::REFUSED)));
    }
    let full = sw.mode("mode") == "full";
    let mode = sw.lane();
    // the name 06 §5.4 would use: the flag, else, with no lane recorded, the variable as given (an empty value is a
    // value); the variable is lite's and is never read under full
    let named = backend.map(String::from).or_else(|| std::env::var("ENIGMA_EXTRACTOR").ok().filter(|_| mode.is_none() && !full));
    // an unknown name skips the lanes, so the next line refuses it by name as before (14 §2)
    let unknown = named.as_deref().is_some_and(|b| crate::agents::get(b).is_none());
    // 27 §9: under the check every call goes through the lanes, where the check is, so this door is closed
    if unknown || (!sw.on("agent_check") && mode.is_none() && sw.path("daily_calls").is_none() && sw.path("codex_week_calls").is_none()) {
        return Ok(Box::new(Cli::extraction(backend, Some(state))?));
    }
    let mode = match mode.or(named) {
        Some(m) => m,
        // under full no lane is built in: nothing is sent and the notes wait as under a reached cap (27 §2)
        None if full => return Ok(Box::new(Cli::no_lane(crate::extractor::NO_LANE))),
        None => crate::agents::DEFAULT.into(),
    };
    if mode != "both" && crate::agents::get(&mode).is_none() {
        return Err(bad_lane(&mode));
    }
    let mut agents = vec![];
    for agent in &crate::agents::AGENTS {
        let cli = Cli::for_lane(agent.name, state)?;
        let known = Known::new();
        if !sw.on("agent_check") {
            // the CLI reads the switch file again: an agent with a preflight only when the one it will call was itself built sealed (24 §1)
            let may = allowed(agent, &sw, state) && (agent.preflight.is_none() || cli.sealed());
            let _ = known.set(if may { Ok(()) } else { Err(String::new()) });
        }
        agents.push((agent, cli, known));
    }
    Ok(Box::new(Lanes { mode, agents, state: state.to_path_buf() }))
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
