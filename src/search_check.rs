//! The search arms of `examples/toolshed_check.rs` (30 §1) in one warm process, and an arm in which the small
//! model is never asked: an embedder stand-in that answers "not available" to every call, with the passage lane
//! and the router as the release has them. Search itself is not changed. Counts and times only.
//! Three more arms put a note lane from the passage store where search asks the small model (`store_lane`): the
//! candidate notes ranked by the vectors the night stored, against the query vector the passage lane already has.
//! The arms run on a private copy of STATE in the temporary folder, removed afterwards, so the switch sets, the
//! model server's files and the lane's log never land in the state folder it is given.
use crate::embed::Embedder;
use crate::error::{Error, Kind, Result};
use crate::helper::{self, Load, Settings};
use crate::search::{Meaning, hybrid_meaning};
use crate::vault::Vault;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

const TOP: usize = 10;
/// The words of the notice search gives when the small model failed (24 §3).
const SMALL_NOTICE: &str = "meaning search with the small model was not used";
const NO_SMALL: &str = "router without the small model";
const STORE: &str = "router with a note lane from the store";

/// How a note's stored passage vectors give its score in the store lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// the best of its passages
    Best,
    /// its first passage
    First,
    /// the mean of its passages
    Mean,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Best, Shape::First, Shape::Mean];

    pub fn words(self) -> &'static str {
        match self {
            Shape::Best => "best passage",
            Shape::First => "first passage",
            Shape::Mean => "mean of passages",
        }
    }
}

/// store_lane: the candidate notes ranked by the night's stored vectors against the query vector, at most the lane's
/// 50, scores above zero as in the small-model lane; and the candidate notes with no usable row, which get no place.
/// A usable row is one the passage lane may score in a plain search: the query's model and length, a passage of a note
/// (no key, media, document or picture-text row), not of an archived exchange, its note as the night read it.
pub fn store_lane(
    root: &Path,
    state: &Path,
    archived: &HashSet<(String, String)>,
    model: &str,
    q: &[f32],
    corpus: &HashSet<&str>,
    shape: Shape,
) -> (Vec<String>, Vec<String>) {
    let rows = crate::lane::snapshot(state).unwrap_or_default();
    let norm = q.iter().map(|x| x * x).sum::<f32>().sqrt();
    let q: Vec<f32> = if norm == 0.0 { q.to_vec() } else { q.iter().map(|x| x / norm).collect() };
    // per note its rows' scores in the store's order (path, then place in the note), and its note hash
    let mut by_note: BTreeMap<&str, (Vec<f32>, &str)> = BTreeMap::new();
    for r in rows.iter() {
        let passage = r.kind != crate::lane::KEY && !crate::lane::is_media(&r.kind) && r.kind != crate::documents::KIND && r.kind != crate::picture_text::KIND;
        let exchange = r.anchor.split('.').next().unwrap_or(&r.anchor);
        if r.model != model || r.vector.len() != q.len() || !passage || !corpus.contains(r.path.as_str()) || (!archived.is_empty() && archived.contains(&(r.path.clone(), exchange.to_string()))) {
            continue;
        }
        let score: f32 = r.vector.iter().zip(&q).map(|(a, b)| a * b).sum();
        by_note.entry(&r.path).or_insert_with(|| (vec![], &r.note_hash)).0.push(score);
    }
    let mut scored: Vec<(f32, &str)> = by_note
        .into_iter()
        .filter(|(path, (_, hash))| crate::lane::file_hash(&root.join(path)).as_deref() == Some(*hash))
        .map(|(path, (scores, _))| {
            let score = match shape {
                Shape::Best => scores.iter().copied().fold(f32::MIN, f32::max),
                Shape::First => scores[0],
                Shape::Mean => scores.iter().sum::<f32>() / scores.len() as f32,
            };
            (score, path)
        })
        .collect();
    let usable: HashSet<&str> = scored.iter().map(|(_, p)| *p).collect();
    let mut without: Vec<String> = corpus.iter().filter(|p| !usable.contains(**p)).map(|p| p.to_string()).collect();
    without.sort();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    let lane = scored.into_iter().filter(|(s, _)| *s > 0.0).take(crate::lane::DEPTH).map(|(_, p)| p.to_string()).collect();
    (lane, without)
}

/// What a store arm's lane met: the candidate notes it gave no place for want of a usable row, and the times it had no
/// query vector (the passage lane got none), warm-up searches included.
#[derive(Default)]
struct Met {
    without: RefCell<HashSet<String>>,
    no_vector: Cell<usize>,
}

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

fn run_arm(v: &Vault, state: &Path, emb: &dyn Embedder, qs: &[Value], name: &'static str, meaning: Option<Meaning>) -> Arm {
    let query = |q: &Value| q["query"].as_str().unwrap_or_default().to_string();
    for q in qs.iter().take(5) {
        let _ = hybrid_meaning(v, state, emb, &query(q), None, None, TOP as i64, meaning); // warm
    }
    let clock = Instant::now();
    let mut arm = Arm { name, ranks: vec![], notices: 0, errors: 0, ms: 0.0 };
    for q in qs {
        match hybrid_meaning(v, state, emb, &query(q), None, None, TOP as i64, meaning) {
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
        table.push(run_arm(v, &copy.0, emb, qs, name, None));
    }
    // the store arms: the router with a stand-in that must never be asked, the store's lane in its place
    let untouched = NoSmallModel::default();
    let archived = crate::archive::archived(v);
    let mut store = vec![];
    if failed.is_none() && std::fs::write(copy.0.join("switches.json"), json!({"search_lane": "on", "router": "on"}).to_string()).is_err() {
        failed = Some("the switch set cannot be written to the copy".to_string());
    }
    for shape in Shape::ALL.into_iter().filter(|_| failed.is_none()) {
        let met = Met::default();
        let lane = |q: Option<(&str, &[f32])>, corpus: &HashSet<&str>| {
            let Some((model, q)) = q else {
                met.no_vector.set(met.no_vector.get() + 1);
                return vec![];
            };
            let (lane, without) = store_lane(&v.root, &copy.0, &archived, model, q, corpus, shape);
            met.without.borrow_mut().extend(without);
            lane
        };
        let arm = run_arm(v, &copy.0, &untouched, qs, shape.words(), Some(&lane));
        store.push((arm, met.without.borrow().len(), met.no_vector.get()));
    }
    h.stop();
    drop(copy);
    if let Some(e) = failed {
        return Err(e);
    }
    let asked = untouched.calls.load(Ordering::SeqCst);
    if asked > 0 {
        return Err(format!("the small model was asked {asked} times in an arm with a note lane from the store"));
    }
    let mut out = lines(qs, &table, stand_in.calls.load(Ordering::SeqCst));
    out.extend(store_lines(qs, &table, &store, asked));
    Ok(out)
}

/// The store arms beside the router arm: (the arm, candidate notes without a usable row, searches without a query vector).
fn store_lines(qs: &[Value], table: &[Arm], store: &[(Arm, usize, usize)], asked: usize) -> Vec<String> {
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, q) in qs.iter().enumerate() {
        groups.entry(q["set"].as_str().unwrap_or("?")).or_default().push(i);
    }
    let router = table.iter().find(|a| a.name == "router").expect("the router arm runs");
    let each = |f: &dyn Fn(&(Arm, usize, usize)) -> String| store.iter().map(|s| format!("{} {}", s.0.name, f(s))).collect::<Vec<_>>();
    let mut out = vec![];
    for (set, idx) in &groups {
        let count = |pick: &dyn Fn(usize, &Arm) -> bool, a: &Arm| idx.iter().filter(|&&i| pick(i, a)).count();
        let cells = each(&|(a, ..)| format!("top 10 {}, first {}", count(&|i, a| a.ranks[i].is_some(), a), count(&|i, a| a.ranks[i] == Some(0), a)));
        out.push(format!("set {set}: {STORE} | {}", cells.join(" | ")));
        let left = each(&|(a, ..)| count(&|i, a| router.ranks[i].is_some() && a.ranks[i].is_none(), a).to_string());
        let lost = each(&|(a, ..)| count(&|i, a| router.ranks[i] == Some(0) && a.ranks[i] != Some(0), a).to_string());
        out.push(format!("set {set}: against the router arm, with a note lane from the store the target left the top 10 for {}; lost first place for {}", left.join(", "), lost.join(", ")));
    }
    out.push(format!("{STORE}, ms a query: {}", each(&|(a, ..)| format!("{:.0}", a.ms)).join(" | ")));
    out.push(format!("{STORE}, searches failed: {}", each(&|(a, ..)| a.errors.to_string()).join(" | ")));
    out.push(format!(
        "{STORE}: searches carrying the notice that the small model was not used: {} (of {} each); the stand-in was asked {asked} times",
        each(&|(a, ..)| a.notices.to_string()).join(" | "),
        qs.len()
    ));
    out.push(format!(
        "{STORE}: candidate notes given no place for want of a usable stored row: {}; searches whose lane had no query vector, warm-up searches included: {}",
        each(&|(_, without, _)| without.to_string()).join(" | "),
        each(&|(_, _, none)| none.to_string()).join(" | ")
    ));
    out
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
