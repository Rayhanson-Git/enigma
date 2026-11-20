//! The measurement of 34 §8 and §10: both spaces counted on a vault copy and the bars judged from the counts.
//! Its lines hold counts, fixed words and the store's model id only: never a name, a path, a folder or a text.
use crate::consolidate::{self, Ent, K_NEIGHBORS, MAX_CLUSTER, MAX_ENTITIES_PER_CALL, SIM_THRESHOLD};
use crate::embed::Embedder;
use crate::housekeeping::{self, Shape, Vectors};
use crate::notes::safe_filename;
use crate::organizer::{self, VOTE_THRESHOLD};
use crate::search::cosine;
use crate::store;
use crate::text::casefold;
use crate::vault::Vault;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Fewer neighbours than this under a confident vote is bar 5 of 34 §8.1.
pub const FEW: usize = 3;
/// The entity bar is not measured on fewer positive pairs (34 §8.2 bar 1).
pub const MIN_POSITIVES: usize = 30;
/// The organizer bar is not measured on fewer judged filed candidates (34 §8.1).
pub const MIN_JUDGED: usize = 30;
/// Recall floor of the entity bar in tenths: found ≥ 0.6 × positives (34 §8.2 bar 3).
pub(crate) const RECALL_TENTHS: usize = 6;
/// The thresholds swept, in hundredths (34 §8.1, §8.2).
pub(crate) const VOTE_STEPS: std::ops::RangeInclusive<u32> = 70..=95;
const SIM_STEPS: std::ops::RangeInclusive<u32> = 50..=99;

pub(crate) type Map = HashMap<String, Vec<f64>>;

pub(crate) fn hundredths(h: u32) -> f64 {
    f64::from(h) / 100.0
}

// ---------------------------------------------------------------- organizer

/// The counts of 34 §8.1 at one threshold.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Votes {
    pub judged: usize,
    pub agree: usize,
    pub right: usize,
    pub wrong: usize,
    pub low: usize,
    pub none: usize,
    pub few: usize,
}

/// One candidate's vote: whether its winner is its own folder (none without a winner), the share, the neighbours.
pub type Cast = (Option<bool>, f64, usize);

/// Leave-one-out votes of the filed candidates, cast once: none of it depends on the threshold.
pub fn cast(cands: &[String], labelled: &[String], vecs: &Map) -> Vec<Cast> {
    cands
        .iter()
        .map(|c| {
            let own = c.split('/').next().unwrap_or_default();
            let (winner, share, neighbours) = organizer::classify(c, vecs, labelled);
            (winner.map(|w| w == own), share, neighbours.len())
        })
        .collect()
}

/// The counts at threshold `t`; a vote on fewer than `min_neighbours` has no winner.
pub fn votes(cast: &[Cast], t: f64, min_neighbours: usize) -> Votes {
    let mut out = Votes { judged: cast.len(), ..Votes::default() };
    for &(agree, share, neighbours) in cast {
        let Some(agree) = agree.filter(|_| neighbours >= min_neighbours) else {
            out.none += 1;
            continue;
        };
        out.agree += usize::from(agree);
        if share >= t {
            out.right += usize::from(agree);
            out.wrong += usize::from(!agree);
            out.few += usize::from(neighbours < FEW);
        } else if !agree {
            out.low += 1;
        }
    }
    out
}

/// A job's verdict: `met` None = not measured; the chosen threshold in hundredths; the organizer's minimum of 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    pub met: Option<bool>,
    pub at: Option<u32>,
    pub min3: bool,
}

pub(crate) fn covered_enough((covered, counted): (usize, usize)) -> bool {
    counted > 0 && covered as f64 >= housekeeping::COVERAGE_FLOOR * counted as f64
}

/// The organizer's bars (34 §8.1): `new(t, min_neighbours)` gives the new space's counts.
pub fn organizer_verdict(old: Votes, coverage: (usize, usize), new: impl Fn(f64, usize) -> Votes) -> Verdict {
    if old.judged < MIN_JUDGED {
        return Verdict { met: None, at: None, min3: false };
    }
    let pick = VOTE_STEPS.into_iter().find_map(|h| {
        let plain = new(hundredths(h), 0);
        let (row, min3) = if plain.few > 0 { (new(hundredths(h), FEW), true) } else { (plain, false) };
        bars_hold(old, row).then_some((h, min3))
    });
    Verdict { met: Some(covered_enough(coverage) && pick.is_some()), at: pick.map(|p| p.0), min3: pick.is_some_and(|p| p.1) }
}

/// Bars 2 to 4 of 34 §8.1 for one new row against the old row (bar 5 is the caller's choice of row).
pub fn bars_hold(old: Votes, row: Votes) -> bool {
    row.agree >= old.agree && row.wrong <= old.wrong && 10 * row.right >= 9 * old.right
}

pub(crate) fn vote_line(label: &str, v: Votes) -> String {
    format!("{label}: agree {}, confident right {}, confident wrong {}, low {}, none {}, confident on fewer than 3 neighbours {}", v.agree, v.right, v.wrong, v.low, v.none, v.few)
}

/// The folder the store is read from: the state folder, or a private copy of the store when a `-wal` lies beside
/// it, since reading through a `-wal` rewrites SQLite's `-shm` file in the state folder (34 §10).
pub(crate) struct StoreView {
    pub(crate) dir: PathBuf,
    own: bool,
}

impl Drop for StoreView {
    fn drop(&mut self) {
        if self.own {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

const REFUSED: &str = "the state folder is refused as a live path";
const UNREADABLE: &str = "the passage store cannot be read";

/// The store's view, after the staged guard: a refused state folder is never read or copied (34 §10).
pub(crate) fn store_view(state: &Path) -> Result<StoreView, &'static str> {
    crate::config::refuse_live_tree(state).map_err(|_| REFUSED)?;
    sweep_leftovers(&std::env::temp_dir());
    copy_view(state).map_err(|_| UNREADABLE)
}

/// Removes the private copies of runs stopped before their `Drop` ran (34 §10): this user's folders of ended processes.
pub(crate) fn sweep_leftovers(tmp: &Path) {
    let Ok(rd) = std::fs::read_dir(tmp) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let pid = name.strip_prefix("enigma-housekeeping-").and_then(|r| r.split('-').next()).and_then(|p| p.parse::<i32>().ok());
        if pid.is_some_and(|p| p > 0 && ended(p)) && own_folder(&e.path()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(unix)]
fn ended(pid: i32) -> bool {
    // signal 0 only asks; ESRCH means no such process, while EPERM is another user's live one
    (unsafe { libc::kill(pid, 0) }) != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

#[cfg(unix)]
fn own_folder(p: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && m.uid() == unsafe { libc::getuid() })
}

// shortcut: no process check off Unix, so nothing is swept there; add one if the harness runs on Windows
#[cfg(not(unix))]
fn ended(_: i32) -> bool {
    false
}

#[cfg(not(unix))]
fn own_folder(_: &Path) -> bool {
    false
}

fn copy_view(state: &Path) -> std::io::Result<StoreView> {
    let wal = format!("{}-wal", store::FILE);
    if !state.join(&wal).is_file() {
        return Ok(StoreView { dir: state.to_path_buf(), own: false });
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let view = StoreView { dir: std::env::temp_dir().join(format!("enigma-housekeeping-{}-{stamp}", std::process::id())), own: true };
    std::fs::create_dir(&view.dir)?;
    crate::config::owner_only(&view.dir, 0o700)?;
    for name in [store::FILE, wal.as_str()] {
        std::fs::copy(state.join(name), view.dir.join(name))?;
    }
    Ok(view)
}

/// `housekeeping_check notes` (34 §10).
pub fn check_notes(v: &Vault, state: &Path, emb: &dyn Embedder) -> Vec<String> {
    let mut out = vec![];
    let view = match store_view(state) {
        Ok(view) => view,
        Err(line) => return vec![line.into()],
    };
    let Some(model) = model_line(&view.dir, &mut out) else {
        out.push("verdict: not measured; the organizer stays on the old model".into());
        return out;
    };
    let Ok((labelled, cands)) = filed(v) else {
        out.push("the vault cannot be read".into());
        return out;
    };
    let Ok(old) = crate::search::note_vectors(v, state, emb, None, false) else {
        out.push("the old model could not give the note vectors".into());
        return out;
    };
    let clock = Instant::now();
    let Ok(new) = housekeeping::note_vectors(&v.root, &view.dir, &model, &labelled, Shape::Mean) else {
        out.push("the passage store cannot be read".into());
        return out;
    };
    out.push(format!("filed notes: {}; {}; store read {} ms", labelled.len(), coverage_line(&new), clock.elapsed().as_millis()));
    let old: Map = old.into_iter().collect();
    let common: Vec<String> = labelled.into_iter().filter(|p| old.contains_key(p) && new.vectors.contains_key(p)).collect();
    let (old, new_c) = (only(&old, &common), only(&new.vectors, &common));
    let judged: Vec<String> = cands.into_iter().filter(|c| old.contains_key(c)).collect();
    out.push(format!("common set: {} filed notes, {} candidates judged", common.len(), judged.len()));
    let (old_cast, new_cast) = (cast(&judged, &common, &old), cast(&judged, &common, &new_c));
    let old_row = votes(&old_cast, VOTE_THRESHOLD, 0);
    out.push(vote_line(&format!("old at {VOTE_THRESHOLD:.2}"), old_row));
    for h in VOTE_STEPS {
        out.push(vote_line(&format!("new at {:.2}", hundredths(h)), votes(&new_cast, hundredths(h), 0)));
        out.push(vote_line(&format!("new at {:.2} with at least 3 neighbours", hundredths(h)), votes(&new_cast, hundredths(h), FEW)));
    }
    let verdict = organizer_verdict(old_row, new.coverage(), |t, min| votes(&new_cast, t, min));
    out.push(format!("bar coverage: {}", met(Some(new.covered_enough()))));
    out.push(match (verdict.met, verdict.at) {
        (None, _) => "verdict: not measured; the organizer stays on the old model".into(),
        (Some(true), Some(h)) => format!("verdict: met at {:.2}; record the settings below", hundredths(h)),
        _ => format!("verdict: not met{}; the organizer stays on the old model", verdict.at.map_or(String::from(" at any threshold"), |h| format!(" (bars 2 to 5 hold from {:.2}, coverage does not)", hundredths(h)))),
    });
    if let (Some(true), Some(h)) = (verdict.met, verdict.at) {
        // the vote of this check is today's: the mean, the 10 nearest, raw scores, folders plain
        let today = crate::housekeeping_explore::Method { shape: crate::housekeeping_explore::NoteShape::Mean, k: 10, centred: false, weighted: false };
        out.extend(crate::housekeeping_explore::organizer_record(today, h, verdict.min3, &model));
    }
    out
}

/// Every filed note, and the candidates among them (09 §1, §3).
pub(crate) fn filed(v: &Vault) -> crate::error::Result<(Vec<String>, Vec<String>)> {
    let labelled = organizer::organized(v, &organizer::taxonomy(v)?)?;
    let set: HashSet<&String> = labelled.iter().collect();
    let cands = organizer::candidates(v, &labelled)?.into_iter().filter(|c| set.contains(c)).collect();
    Ok((labelled, cands))
}

pub(crate) fn only(map: &Map, keep: &[String]) -> Map {
    keep.iter().filter_map(|k| map.get(k).map(|v| (k.clone(), v.clone()))).collect()
}

pub(crate) fn model_line(state: &Path, out: &mut Vec<String>) -> Option<String> {
    match housekeeping::store_model(state) {
        Ok(Some(m)) => {
            out.push(format!("store model: {m}"));
            Some(m)
        }
        Ok(None) => {
            out.push("store model: none (no passage store, or no model stamp)".into());
            None
        }
        Err(_) => {
            out.push("the passage store cannot be read".into());
            None
        }
    }
}

pub(crate) fn coverage_line(n: &Vectors) -> String {
    let (covered, counted) = n.coverage();
    format!(
        "new space: {covered} of {counted} counted have a vector, {} stale, {} incomplete, {} without rows, {} outside the count",
        n.stale, n.incomplete, n.without_rows, n.outside
    )
}

pub(crate) fn met(m: Option<bool>) -> &'static str {
    match m {
        None => "not measured",
        Some(true) => "met",
        Some(false) => "not met",
    }
}

// ---------------------------------------------------------------- entities

/// positive_pairs (34 §8.2): live entities of one type where one's stem is an alias of the other, as 05 §2.5 matches.
pub fn positives(ents: &[Ent]) -> BTreeSet<(String, String)> {
    let stems: HashMap<(&str, String), &str> = ents.iter().map(|e| ((e.ty.as_str(), casefold(&e.name)), e.path.as_str())).collect();
    let mut out = BTreeSet::new();
    for e in ents {
        for alias in &e.aliases {
            for form in [casefold(alias), casefold(&safe_filename(alias))] {
                if let Some(&p) = stems.get(&(e.ty.as_str(), form)).filter(|p| **p != e.path) {
                    // smaller path first, as `blocking` looks pairs up
                    out.insert(if p < e.path.as_str() { (p.into(), e.path.clone()) } else { (e.path.clone(), p.into()) });
                }
            }
        }
    }
    out
}

/// Each entity's K_NEIGHBORS nearest of its type, with their cosine, in the order of 07 §2.3: computed once, so the
/// pairs at a threshold are those of these with a cosine at least it (the same as `candidate_pairs_at`).
pub fn nearest(ents: &[Ent], vecs: &Map) -> Vec<(f64, (String, String))> {
    let mut out = vec![];
    for s in ents {
        let Some(sv) = vecs.get(&s.path) else { continue };
        let mut near: Vec<(f64, &str)> = ents.iter().filter(|o| o.ty == s.ty && o.path != s.path).filter_map(|o| vecs.get(&o.path).map(|ov| (cosine(sv, ov), o.path.as_str()))).collect();
        near.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| b.1.cmp(a.1)));
        out.extend(near.into_iter().take(K_NEIGHBORS).map(|(c, p)| (c, if s.path.as_str() < p { (s.path.clone(), p.into()) } else { (p.into(), s.path.clone()) })));
    }
    out
}

/// The counts of 34 §8.2 at one threshold.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Blocking {
    pub pairs: usize,
    pub clusters: usize,
    pub over_cap: usize,
    pub batches: usize,
    pub found: usize,
}

/// Blocking of a full pass at threshold `t` from the nearest lists (07 §2.3–§2.5).
pub fn blocking(ents: &[Ent], near: &[(f64, (String, String))], t: f64, positives: &BTreeSet<(String, String)>) -> Blocking {
    let pairs: BTreeSet<(String, String)> = near.iter().filter(|(c, _)| *c >= t).map(|(_, p)| p.clone()).collect();
    block_pairs(ents, &pairs, positives)
}

/// Blocking of a full pass over given candidate pairs (07 §2.4, §2.5).
pub fn block_pairs(ents: &[Ent], pairs: &BTreeSet<(String, String)>, positives: &BTreeSet<(String, String)>) -> Blocking {
    let by_path: HashMap<&str, &Ent> = ents.iter().map(|e| (e.path.as_str(), e)).collect();
    let clusters: Vec<Vec<Ent>> = consolidate::clusters(pairs)
        .into_iter()
        .map(|c| c.iter().filter_map(|p| by_path.get(p.as_str()).map(|e| (*e).clone())).collect::<Vec<_>>())
        .filter(|c| c.len() >= 2)
        .collect();
    Blocking {
        pairs: pairs.len(),
        clusters: clusters.len(),
        over_cap: consolidate::components(pairs).iter().filter(|c| c.len() > MAX_CLUSTER).count(),
        batches: consolidate::batch_clusters(clusters, MAX_ENTITIES_PER_CALL).len(),
        found: positives.iter().filter(|p| pairs.contains(*p)).count(),
    }
}

/// A shape's threshold (34 §8.2 bar 3): the largest step where recall holds, in hundredths.
pub fn shape_threshold(old: Blocking, positives: usize, rows: &[(u32, Blocking)]) -> Option<u32> {
    rows.iter().filter(|(_, b)| b.found >= old.found && 10 * b.found >= RECALL_TENTHS * positives).map(|(h, _)| *h).max()
}

/// Bar 4 at a shape's threshold.
pub fn volume_holds(old: Blocking, new: Blocking) -> bool {
    2 * new.batches <= 3 * old.batches && new.over_cap <= old.over_cap
}

/// The entity bars (34 §8.2) → the verdict and the winning shape; `rows` per shape, in the order first, mean.
pub fn entity_verdict(positives: usize, coverage: (usize, usize), old: Blocking, rows: &[(Shape, Vec<(u32, Blocking)>)]) -> (Verdict, Option<Shape>) {
    if positives < MIN_POSITIVES {
        return (Verdict { met: None, at: None, min3: false }, None);
    }
    let passing = rows.iter().filter_map(|(shape, r)| {
        let h = shape_threshold(old, positives, r)?;
        let at = r.iter().find(|(x, _)| *x == h)?.1;
        (covered_enough(coverage) && volume_holds(old, at)).then_some((*shape, h, at.batches))
    });
    // min_by_key keeps the first of equals: a tie goes to `first`
    match passing.min_by_key(|(_, _, batches)| *batches) {
        Some((shape, h, _)) => (Verdict { met: Some(true), at: Some(h), min3: false }, Some(shape)),
        None => (Verdict { met: Some(false), at: None, min3: false }, None),
    }
}

pub(crate) fn block_line(label: &str, b: Blocking, positives: usize) -> String {
    format!("{label}: pairs {}, clusters {}, components above {MAX_CLUSTER} {}, batches {}, positives found {} of {positives}", b.pairs, b.clusters, b.over_cap, b.batches, b.found)
}

/// `housekeeping_check entities` (34 §10).
pub fn check_entities(v: &Vault, state: &Path, emb: &dyn Embedder) -> Vec<String> {
    let mut out = vec![];
    let not_wired = "verdict: not measured; the merge job stays on the old model";
    let view = match store_view(state) {
        Ok(view) => view,
        Err(line) => return vec![line.into()],
    };
    let Some(model) = model_line(&view.dir, &mut out) else {
        out.push(not_wired.into());
        return out;
    };
    let Ok(ents) = consolidate::gather(v) else {
        out.push("the vault cannot be read".into());
        return out;
    };
    let Ok(old) = consolidate::compute_entity_vectors(state, &ents, emb, false) else {
        out.push("the old model could not give the entity vectors".into());
        return out;
    };
    let clock = Instant::now();
    let (Ok(first), Ok(mean)) = (
        housekeeping::entity_vectors(&v.root, &view.dir, &model, &ents, Shape::First),
        housekeeping::entity_vectors(&v.root, &view.dir, &model, &ents, Shape::Mean),
    ) else {
        out.push("the passage store cannot be read".into());
        return out;
    };
    out.push(format!("live entities: {}; {}; store read {} ms", ents.len(), coverage_line(&mean), clock.elapsed().as_millis()));
    let common: Vec<Ent> = ents.into_iter().filter(|e| old.contains_key(&e.path) && mean.vectors.contains_key(&e.path)).collect();
    let pos = positives(&common);
    out.push(format!("common set: {} entities, {} positive pairs", common.len(), pos.len()));
    let old_near = nearest(&common, &old);
    let old_row = blocking(&common, &old_near, SIM_THRESHOLD, &pos);
    out.push(block_line(&format!("old at {SIM_THRESHOLD:.2}"), old_row, pos.len()));
    out.push(format!("old: positives within reach {} of {}", blocking(&common, &old_near, f64::NEG_INFINITY, &pos).found, pos.len()));
    let mut rows = vec![];
    for (shape, vecs) in [(Shape::First, &first.vectors), (Shape::Mean, &mean.vectors)] {
        let near = nearest(&common, vecs);
        out.push(format!("new {}: positives within reach {} of {}", shape.name(), blocking(&common, &near, f64::NEG_INFINITY, &pos).found, pos.len()));
        let r: Vec<(u32, Blocking)> = SIM_STEPS.map(|h| (h, blocking(&common, &near, hundredths(h), &pos))).collect();
        for (h, b) in &r {
            out.push(block_line(&format!("new {} at {:.2}", shape.name(), hundredths(*h)), *b, pos.len()));
        }
        let at = shape_threshold(old_row, pos.len(), &r);
        let volume = at.and_then(|h| r.iter().find(|(x, _)| *x == h)).map(|(_, b)| volume_holds(old_row, *b));
        out.push(format!("new {}: threshold {}, bar volume {}", shape.name(), at.map_or("none".into(), |h| format!("{:.2}", hundredths(h))), met(volume)));
        rows.push((shape, r));
    }
    out.push(format!("bar positives: {}", met(Some(pos.len() >= MIN_POSITIVES))));
    out.push(format!("bar coverage: {}", met(Some(mean.covered_enough()))));
    out.push(match entity_verdict(pos.len(), mean.coverage(), old_row, &rows) {
        (Verdict { met: None, .. }, _) => not_wired.into(),
        (Verdict { at: Some(h), .. }, Some(shape)) => {
            // the blocking of this check is today's: each entity's K_NEIGHBORS nearest at the threshold, not mutual
            let rule = crate::housekeeping_explore::Rule { shape, k: K_NEIGHBORS, min: Some(h), mutual: false };
            out.push(format!("verdict: met with {} at {:.2}; record the settings below", shape.name(), hundredths(h)));
            out.extend(crate::housekeeping_explore::merge_record(rule, &model));
            return out;
        }
        _ => "verdict: not met; the merge job stays on the old model".into(),
    });
    out
}
