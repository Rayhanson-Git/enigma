//! The search arms of `examples/toolshed_check.rs` (30 §1) in one warm process, and an arm in which the small
//! model is never asked: an embedder stand-in that answers "not available" to every call, with the passage lane
//! and the router as the release has them. Search itself is not changed. Counts and times only.
//! The arms run on a private copy of STATE in the temporary folder, removed afterwards, so the switch sets, the
//! model server's files and the lane's log never land in the state folder it is given.
use crate::embed::Embedder;
use crate::error::{Error, Kind, Result};
use crate::helper::{self, Load, Settings};
use crate::search::hybrid;
use crate::vault::Vault;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

const TOP: usize = 10;
/// The words of the notice search gives when the small model failed (24 §3).
const SMALL_NOTICE: &str = "meaning search with the small model was not used";
const NO_SMALL: &str = "router without the small model";

/// The stand-in: no small model, for every call.
#[derive(Default)]
pub struct NoSmallModel {
    pub calls: AtomicUsize,
}

impl Embedder for NoSmallModel {
    fn embed(&self, _: &[&str]) -> Result<Vec<Vec<f64>>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(Error::new(Kind::Internal, "not available"))
    }
}

fn arms() -> Vec<(&'static str, Value, bool)> {
    vec![
        ("V5", json!({"search_lane": "on"}), false),
        ("all lanes", json!({"search_lane": "on", "router": "all"}), false),
        ("router", json!({"search_lane": "on", "router": "on"}), false),
        (NO_SMALL, json!({"search_lane": "on", "router": "on"}), true),
    ]
}

/// A private copy of the state folder; removed when dropped.
struct StateCopy(PathBuf);

impl Drop for StateCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Files and folders only; the model server's own records are left behind, so no server of the original is reused.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (kind, name) = (e.file_type()?, e.file_name());
        if name.to_string_lossy().starts_with("helper.") {
            continue;
        }
        if kind.is_dir() {
            copy_tree(&e.path(), &to.join(&name))?;
        } else if kind.is_file() {
            std::fs::copy(e.path(), to.join(&name))?;
        }
    }
    Ok(())
}

fn private_copy(state: &Path) -> std::io::Result<StateCopy> {
    let stamp = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    // the housekeeping prefix, so a copy left by a killed run is swept as the housekeeping check sweeps its own
    let dir = StateCopy(std::env::temp_dir().join(format!("enigma-housekeeping-{}-search-{stamp}", std::process::id())));
    std::fs::create_dir(&dir.0)?;
    crate::config::owner_only(&dir.0, 0o700)?;
    copy_tree(state, &dir.0)?;
    Ok(dir)
}

/// One arm's result: per question the target's rank in the top 10, the searches with the small model's notice,
/// the searches that failed, and the mean milliseconds a query.
struct Arm {
    name: &'static str,
    ranks: Vec<Option<usize>>,
    notices: usize,
    errors: usize,
    ms: f64,
}

fn run_arm(v: &Vault, state: &Path, emb: &dyn Embedder, qs: &[Value], name: &'static str) -> Arm {
    let query = |q: &Value| q["query"].as_str().unwrap_or_default().to_string();
    for q in qs.iter().take(5) {
        let _ = hybrid(v, state, emb, &query(q), None, None, TOP as i64); // warm
    }
    let clock = Instant::now();
    let mut arm = Arm { name, ranks: vec![], notices: 0, errors: 0, ms: 0.0 };
    for q in qs {
        match hybrid(v, state, emb, &query(q), None, None, TOP as i64) {
            Ok(hits) => {
                arm.notices += usize::from(hits.iter().any(|h| h["notice"].as_str().is_some_and(|n| n.contains(SMALL_NOTICE))));
                arm.ranks.push(hits.iter().position(|h| h["path"] == q["path"]));
            }
            Err(_) => {
                arm.errors += 1;
                arm.ranks.push(None);
            }
        }
    }
    arm.ms = clock.elapsed().as_secs_f64() * 1000.0 / qs.len().max(1) as f64;
    arm
}

/// `toolshed_check VAULT STATE QUESTIONS...`: every arm over the questions (JSON lines with set, query, path).
pub fn check(v: &Vault, state: &Path, settings: &Settings, small: &dyn Embedder, qs: &[Value]) -> std::result::Result<Vec<String>, String> {
    crate::config::refuse_live_tree(state).map_err(|_| "the state folder is refused as a live path".to_string())?;
    if state.join("switches.json").exists() {
        return Err("the state already has a switches.json; run on a clone without one".into());
    }
    crate::housekeeping_check::sweep_leftovers(&std::env::temp_dir());
    let copy = private_copy(state).map_err(|_| "the state folder cannot be copied".to_string())?;
    let h = helper::start(&copy.0, settings, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|_| "the model server cannot be started".to_string())?;
    let stand_in = NoSmallModel::default();
    let mut table = vec![];
    let mut failed = None;
    for (name, sw, without) in arms() {
        if std::fs::write(copy.0.join("switches.json"), sw.to_string()).is_err() {
            failed = Some("the switch set cannot be written to the copy".to_string());
            break;
        }
        let emb: &dyn Embedder = if without { &stand_in } else { small };
        table.push(run_arm(v, &copy.0, emb, qs, name));
    }
    h.stop();
    drop(copy);
    if let Some(e) = failed {
        return Err(e);
    }
    Ok(lines(qs, &table, stand_in.calls.load(Ordering::SeqCst)))
}

fn lines(qs: &[Value], table: &[Arm], calls: usize) -> Vec<String> {
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, q) in qs.iter().enumerate() {
        groups.entry(q["set"].as_str().unwrap_or("?")).or_default().push(i);
    }
    let arm = |name: &str| table.iter().find(|a| a.name == name).expect("every arm runs");
    let (router, without) = (arm("router"), arm(NO_SMALL));
    let mut out = vec![];
    for (set, idx) in &groups {
        let cells: Vec<String> = table
            .iter()
            .map(|a| format!("{} top 10 {}, first {}", a.name, idx.iter().filter(|&&i| a.ranks[i].is_some()).count(), idx.iter().filter(|&&i| a.ranks[i] == Some(0)).count()))
            .collect();
        out.push(format!("set {set}: {} questions | {}", idx.len(), cells.join(" | ")));
        let left = idx.iter().filter(|&&i| router.ranks[i].is_some() && without.ranks[i].is_none()).count();
        let lost = idx.iter().filter(|&&i| router.ranks[i] == Some(0) && without.ranks[i] != Some(0)).count();
        out.push(format!("set {set}: against the router arm, without the small model the target left the top 10 for {left}, lost first place for {lost}"));
    }
    out.push(format!("ms a query: {}", table.iter().map(|a| format!("{} {:.0}", a.name, a.ms)).collect::<Vec<_>>().join(" | ")));
    // a failed search counts as a miss in every arm above, so each arm's failures are shown
    out.push(format!("searches failed: {}", table.iter().map(|a| format!("{} {}", a.name, a.errors)).collect::<Vec<_>>().join(" | ")));
    out.push(format!(
        "{NO_SMALL}: {} of {} searches carry the notice that the small model was not used; the stand-in was asked {calls} times, warm-up searches included",
        without.notices,
        qs.len()
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_arm_says_how_many_searches_failed() {
        let qs = [json!({"set": "a", "query": "q", "path": "p"})];
        let arm = |name, rank, errors| Arm { name, ranks: vec![rank], notices: 0, errors, ms: 0.0 };
        let table = [arm("V5", Some(0), 0), arm("all lanes", Some(0), 0), arm("router", None, 1), arm(NO_SMALL, None, 0)];
        let out = lines(&qs, &table, 0);
        assert!(out.contains(&"searches failed: V5 0 | all lanes 0 | router 1 | router without the small model 0".to_string()), "{out:#?}");
    }
}
