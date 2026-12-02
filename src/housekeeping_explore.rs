//! Experiment modes beside the harness of 34 §10: other METHODS in the new space, chosen on a calibration half and
//! reported on the other half. They measure only, and spec 34's bars are unchanged; the jobs of 34 §7 call the
//! vote (`tally`) and the candidate rule (`ranked_from`, `rule_pairs_from`) of this file, so what is measured is
//! what acts. An owner's chosen method can be counted on both halves and printed as the settings to record.
//! Lines hold counts, fixed words and the store's model id only: never a name, a path, a folder or a text.
//!
//! Fixed choices, so a run can be read without the code:
//! - Halves: the first byte of the hex SHA-256 of an id, even → calibration, odd → report, as `examples/media_gate.rs`
//!   splits its questions (30 §1). A filed note's id is its vault-relative path; a positive pair's id is the two
//!   entity stems in sorted order joined by a line break. Only the judged items are split: the neighbours of a vote
//!   and the graph a rule blocks are always the whole common set.
//! - Organizer methods: a note shape, K, raw or centred scores, folders plain or weighted by the inverse of their size.
//!   `multi`: each passage of the candidate votes as a candidate would, every filed note scored by its best passage
//!   against that passage; the tallies are summed and the neighbours are the distinct filed notes that voted.
//!   Centred subtracts the candidate's mean score over every other filed note; today's `> 0` filter then applies.
//!   A folder's size leaves the candidate out. Ties keep filed-note order, as `organizer::classify` sorts.
//! - Merge rules: each entity's top k of its type (k ≤ `K_NEIGHBORS`), with or without a minimum cosine (0.50 to
//!   0.95 in steps of 0.05), mutual or not, per stored shape. Pairs, clusters, components and batches are whole-graph
//!   counts; found and within reach are counted on a half's positives.
use crate::consolidate::{self, Ent, K_NEIGHBORS, SIM_THRESHOLD};
use crate::embed::Embedder;
use crate::housekeeping::{self, Shape};
use crate::housekeeping_check::{self as hc, Blocking, Cast, FEW, MIN_JUDGED, MIN_POSITIVES, Map, Votes, block_pairs, hundredths, votes};
use crate::organizer::VOTE_THRESHOLD;
use crate::store::sha256_hex;
use crate::vault::Vault;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;

/// Calibration half (0) or report half (1) of an id (30 §1).
pub fn half(id: &str) -> usize {
    usize::from(sha256_hex(id.as_bytes()).as_bytes()[0]) % 2
}

/// Each entity's nearest of its type with their cosine.
pub type Lists<'a> = HashMap<&'a str, Vec<(f64, &'a str)>>;
type Pairs = BTreeSet<(String, String)>;

const HALVES: [&str; 2] = ["calibration half", "report half"];

// ---------------------------------------------------------------- organizer

/// How a note stands in the new space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteShape {
    Mean,
    First,
    First3,
    Normalised,
    Multi,
}

impl NoteShape {
    pub const ALL: [NoteShape; 5] = [NoteShape::Mean, NoteShape::First, NoteShape::First3, NoteShape::Normalised, NoteShape::Multi];

    pub fn name(self) -> &'static str {
        match self {
            NoteShape::Mean => "mean",
            NoteShape::First => "first passage",
            NoteShape::First3 => "mean of the first 3",
            NoteShape::Normalised => "mean of normalised passages",
            NoteShape::Multi => "multi",
        }
    }
}

/// One organizer method of the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Method {
    pub shape: NoteShape,
    pub k: usize,
    pub centred: bool,
    pub weighted: bool,
}

impl Method {
    /// Every method, in the fixed order that breaks a tie of the selection.
    pub fn grid() -> Vec<Method> {
        let mut out = vec![];
        for shape in NoteShape::ALL {
            for k in [5, 10, 20] {
                for centred in [false, true] {
                    for weighted in [false, true] {
                        out.push(Method { shape, k, centred, weighted });
                    }
                }
            }
        }
        out
    }

    pub fn label(&self) -> String {
        format!(
            "{}, K {}, {} scores, {}",
            self.shape.name(),
            self.k,
            if self.centred { "centred" } else { "raw" },
            if self.weighted { "folders weighted by inverse size" } else { "folders plain" }
        )
    }
}

/// The vote of one candidate (09 §2 with the options). `lists` holds its scores against the filed notes, in
/// filed-note order: one list for a single note vector, one per candidate passage for `multi`, each voting as one
/// candidate would and the tallies summed. `own` is the candidate's folder; `sizes` the filed notes per folder;
/// `folder_of` each filed note's folder. The neighbours are the distinct filed notes that voted.
pub fn vote(lists: &[Vec<(usize, f64)>], folder_of: &[&str], sizes: &HashMap<&str, usize>, own: &str, m: Method) -> Cast {
    let (winner, share, voters) = tally(lists, folder_of, sizes, own, m);
    (winner.map(|w| w == own), share, voters.len())
}

/// The vote itself, as the organizer casts it in the new space (34 §7): the winning folder, its share and the
/// filed notes that voted (indices into `folder_of`), nearest first. `vote` is this, seen from the harness.
pub fn tally<'a>(lists: &[Vec<(usize, f64)>], folder_of: &[&'a str], sizes: &HashMap<&str, usize>, own: &str, m: Method) -> (Option<&'a str>, f64, Vec<usize>) {
    let mut tally: Vec<(&str, f64)> = vec![];
    let mut voters: Vec<usize> = vec![];
    for scores in lists.iter().filter(|l| !l.is_empty()) {
        let shift = if m.centred { scores.iter().map(|(_, s)| s).sum::<f64>() / scores.len() as f64 } else { 0.0 };
        let mut kept: Vec<(usize, f64)> = scores.iter().map(|&(i, s)| (i, s - shift)).filter(|(_, s)| *s > 0.0).collect();
        kept.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        kept.truncate(m.k);
        for &(i, s) in &kept {
            let folder = folder_of[i];
            let weight = if m.weighted {
                let size = sizes.get(folder).copied().unwrap_or(1) - usize::from(folder == own);
                1.0 / size.max(1) as f64
            } else {
                1.0
            };
            match tally.iter_mut().find(|(f, _)| *f == folder) {
                Some(t) => t.1 += s * weight,
                None => tally.push((folder, s * weight)),
            }
            if !voters.contains(&i) {
                voters.push(i);
            }
        }
    }
    if tally.is_empty() {
        return (None, 0.0, voters);
    }
    let total: f64 = tally.iter().map(|(_, s)| s).sum();
    let best = tally.iter().map(|(_, s)| *s).fold(f64::MIN, f64::max);
    let winner = tally.iter().find(|(_, s)| *s == best).map(|(f, _)| *f);
    (winner, best / total, voters)
}

/// The row a method is judged on at one threshold (bar 5): the plain row, or the row with the minimum of 3
/// neighbours when the plain one has a confident vote on fewer.
pub fn judged_row(cast: &[Cast], t: f64) -> (Votes, bool) {
    let plain = votes(cast, t, 0);
    if plain.few > 0 { (votes(cast, t, FEW), true) } else { (plain, false) }
}

/// The organizer bars on the report half (34 §8.1), with the neighbour minimum the calibration half chose: bars 2 to
/// 4, and bar 5, since without that minimum a confident vote on fewer than 3 neighbours is not allowed.
fn report_bars(old: Votes, report: Votes, coverage_ok: bool) -> Option<bool> {
    (old.judged >= MIN_JUDGED).then(|| coverage_ok && hc::bars_hold(old, report) && report.few == 0)
}

/// One choice of the selection: a method's index in the grid, the threshold in hundredths, the minimum of 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotePick {
    pub method: usize,
    pub at: u32,
    pub min3: bool,
    pub row: Votes,
    pub meets: bool,
}

/// The best method and threshold on the calibration half: meets every organizer bar (34 §8.1), then highest
/// agree, then highest confident right, then lowest threshold; a tie keeps the earlier method of the grid.
/// `rows[m]` is method m's judged rows by threshold, in rising order.
pub fn pick_note_method(old: Votes, coverage_ok: bool, rows: &[Vec<(u32, Votes, bool)>]) -> Option<NotePick> {
    let mut best: Option<NotePick> = None;
    for (method, r) in rows.iter().enumerate() {
        for &(at, row, min3) in r {
            let meets = old.judged >= MIN_JUDGED && coverage_ok && hc::bars_hold(old, row);
            let p = NotePick { method, at, min3, row, meets };
            let better = best.is_none_or(|b| (p.meets, p.row.agree, p.row.right, std::cmp::Reverse(p.at)) > (b.meets, b.row.agree, b.row.right, std::cmp::Reverse(b.at)));
            if better {
                best = Some(p);
            }
        }
    }
    best
}

/// Unit-length copies, so a dot product is a cosine.
fn unit(v: &[f32]) -> Vec<f32> {
    let n = v.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>().sqrt();
    if n == 0.0 { v.to_vec() } else { v.iter().map(|x| (f64::from(*x) / n) as f32).collect() }
}

fn mean(rows: &[Vec<f32>]) -> Vec<f64> {
    let mut sum = vec![0.0; rows.first().map_or(0, Vec::len)];
    for r in rows {
        sum.iter_mut().zip(r).for_each(|(s, x)| *s += f64::from(*x));
    }
    sum.iter_mut().for_each(|s| *s /= rows.len().max(1) as f64);
    sum
}

/// A note's single vector in a shape (not `multi`); the mean is the reader's own, so it is today's vector exactly.
fn shaped(shape: NoteShape, rows: &[Vec<f32>], reader_mean: &[f64]) -> Vec<f64> {
    match shape {
        NoteShape::Mean | NoteShape::Multi => reader_mean.to_vec(),
        NoteShape::First => rows[0].iter().map(|x| f64::from(*x)).collect(),
        NoteShape::First3 => mean(&rows[..rows.len().min(3)]),
        NoteShape::Normalised => mean(&rows.iter().map(|r| unit(r)).collect::<Vec<_>>()),
    }
}

/// The filed notes as the scorer needs them.
struct Space<'a> {
    labelled: &'a [String],
    /// one vector per filed note and its norm, computed as `search::cosine` computes it
    single: Vec<(Vec<f64>, f64)>,
    /// every passage of every filed note, unit length, with its note
    passages: Vec<(usize, Vec<f32>)>,
    multi: bool,
}

impl Space<'_> {
    /// The candidate's scores against every other filed note, in filed-note order: one list, or for `multi` one
    /// list per candidate passage, each filed note scored by its best passage against that passage.
    fn scores(&self, me: usize, mine: &[Vec<f32>]) -> Vec<Vec<(usize, f64)>> {
        if self.multi {
            return mine
                .iter()
                .map(|p| {
                    let p = unit(p);
                    let mut best = vec![f64::NEG_INFINITY; self.labelled.len()];
                    for (owner, q) in &self.passages {
                        let dot: f64 = p.iter().zip(q).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum();
                        best[*owner] = best[*owner].max(dot);
                    }
                    best.into_iter().enumerate().filter(|(i, s)| *i != me && s.is_finite()).collect()
                })
                .collect();
        }
        vec![scores_against(&self.single[me], &self.single, Some(me))]
    }
}

/// One note vector's scores against every filed note but `skip`, in filed-note order; each vector with its `norm`.
pub fn scores_against((mv, mn): &(Vec<f64>, f64), single: &[(Vec<f64>, f64)], skip: Option<usize>) -> Vec<(usize, f64)> {
    single
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != skip)
        .map(|(i, (v, n))| {
            // the same operations as search::cosine, so the mean shape gives today's vote exactly
            let dot: f64 = mv.iter().zip(v).map(|(x, y)| x * y).sum();
            (i, if *mn == 0.0 || *n == 0.0 { 0.0 } else { dot / (mn * n) })
        })
        .collect()
}

pub fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// The casts of every method for the judged candidates: `casts[method][candidate]`. Spread over the machine's cores.
pub fn cast_grid(judged: &[String], labelled: &[String], rows: &housekeeping::Rows, means: &Map, grid: &[Method]) -> Vec<Vec<Cast>> {
    let index: HashMap<&str, usize> = labelled.iter().enumerate().map(|(i, p)| (p.as_str(), i)).collect();
    let folder_of: Vec<&str> = labelled.iter().map(|p| p.split('/').next().unwrap_or_default()).collect();
    let mut sizes: HashMap<&str, usize> = HashMap::new();
    folder_of.iter().for_each(|f| *sizes.entry(f).or_default() += 1);
    let mut out = vec![vec![(None, 0.0, 0); judged.len()]; grid.len()];
    for shape in NoteShape::ALL {
        let single: Vec<(Vec<f64>, f64)> = labelled
            .iter()
            .map(|p| {
                let v = shaped(shape, &rows[p], &means[p]);
                let n = norm(&v);
                (v, n)
            })
            .collect();
        let passages = if shape == NoteShape::Multi { labelled.iter().enumerate().flat_map(|(i, p)| rows[p].iter().map(move |r| (i, unit(r)))).collect() } else { vec![] };
        let space = Space { labelled, single, passages, multi: shape == NoteShape::Multi };
        let methods: Vec<(usize, Method)> = grid.iter().copied().enumerate().filter(|(_, m)| m.shape == shape).collect();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(judged.len().max(1));
        let chunk = judged.len().div_ceil(threads).max(1);
        let parts: Vec<Vec<Vec<Cast>>> = std::thread::scope(|scope| {
            let handles: Vec<_> = judged
                .chunks(chunk)
                .map(|part| {
                    let (space, methods, index, folder_of, sizes) = (&space, &methods, &index, &folder_of, &sizes);
                    scope.spawn(move || {
                        part.iter()
                            .map(|c| {
                                let own = c.split('/').next().unwrap_or_default();
                                let scores = space.scores(index[c.as_str()], &rows[c]);
                                methods.iter().map(|(_, m)| vote(&scores, folder_of, sizes, own, *m)).collect()
                            })
                            .collect()
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().expect("a scoring thread")).collect()
        });
        for (ci, per) in parts.into_iter().flatten().enumerate() {
            for (mi, cast) in per.into_iter().enumerate() {
                out[methods[mi].0][ci] = cast;
            }
        }
    }
    out
}

fn of_half<T: Copy>(items: &[T], halves: &[usize], h: usize) -> Vec<T> {
    items.iter().zip(halves).filter(|(_, x)| **x == h).map(|(c, _)| *c).collect()
}

fn at_label(label: &str, h: u32, min3: bool) -> String {
    format!("{label} at {:.2}{}", hundredths(h), if min3 { " with at least 3 neighbours" } else { "" })
}

/// `housekeeping_check notes-explore VAULT STATE`.
pub fn explore_notes(v: &Vault, state: &Path, emb: &dyn Embedder) -> Vec<String> {
    explore_notes_with(v, state, emb, None)
}

/// A method the owner chose, at its threshold in hundredths, with its fewest neighbours (1 or 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteChoice {
    pub method: Method,
    pub at: u32,
    pub neighbours: usize,
}

/// `notes-explore VAULT STATE SHAPE K CENTRED MIN NEIGHBOURS`: SHAPE `first` or `mean`, K from 1 to `MAX_ORGANIZER_K`,
/// CENTRED `yes` or `no`, MIN with two decimals, NEIGHBOURS 1 or 3 (the names of 34 §5); None when one is not of these.
pub fn note_choice(args: &[String]) -> Option<NoteChoice> {
    let [shape, k, centred, min, neighbours] = args else { return None };
    let shape = match shape.as_str() {
        "first" => NoteShape::First,
        "mean" => NoteShape::Mean,
        _ => return None,
    };
    let centred = match centred.as_str() {
        "yes" => true,
        "no" => false,
        _ => return None,
    };
    let k = k.parse().ok().filter(|k| (1..=crate::housekeeping_jobs::MAX_ORGANIZER_K).contains(k))?;
    let neighbours = neighbours.parse().ok().filter(|n| *n == 1 || *n == FEW)?;
    Some(NoteChoice { method: Method { shape, k, centred, weighted: false }, at: hundredths_of(min)?, neighbours })
}

/// "0.74" → 74; None unless a number above 0 and at most 1 with at most two decimals.
fn hundredths_of(x: &str) -> Option<u32> {
    let v: f64 = x.parse().ok().filter(|v: &f64| *v > 0.0 && *v <= 1.0)?;
    let h = (v * 100.0).round();
    ((v * 100.0 - h).abs() < 1e-9).then_some(h as u32)
}

/// `notes-explore`, with the owner's chosen method counted on both halves and its settings to record.
pub fn explore_notes_with(v: &Vault, state: &Path, emb: &dyn Embedder, chosen: Option<NoteChoice>) -> Vec<String> {
    let mut out = vec![];
    let view = match hc::store_view(state) {
        Ok(view) => view,
        Err(line) => return vec![line.into()],
    };
    let Some(model) = hc::model_line(&view.dir, &mut out) else {
        out.push("nothing to measure: no store model".into());
        return out;
    };
    let Ok((labelled, cands)) = hc::filed(v) else {
        out.push("the vault cannot be read".into());
        return out;
    };
    let Ok(old) = crate::search::note_vectors(v, state, emb, None, false) else {
        out.push("the old model could not give the note vectors".into());
        return out;
    };
    let clock = Instant::now();
    let Ok((new, rows)) = housekeeping::note_rows(&v.root, &view.dir, &model, &labelled) else {
        out.push("the passage store cannot be read".into());
        return out;
    };
    out.push(format!("filed notes: {}; {}; store read {} ms", labelled.len(), hc::coverage_line(&new), clock.elapsed().as_millis()));
    let old: Map = old.into_iter().collect();
    let common: Vec<String> = labelled.into_iter().filter(|p| old.contains_key(p) && new.vectors.contains_key(p)).collect();
    let old = hc::only(&old, &common);
    let judged: Vec<String> = cands.into_iter().filter(|c| old.contains_key(c)).collect();
    let halves: Vec<usize> = judged.iter().map(|c| half(c)).collect();
    let in_half = |h: usize| halves.iter().filter(|x| **x == h).count();
    out.push(format!("common set: {} filed notes, {} candidates judged, {} in the calibration half, {} in the report half", common.len(), judged.len(), in_half(0), in_half(1)));
    let clock = Instant::now();
    let grid = Method::grid();
    let casts = cast_grid(&judged, &common, &rows, &new.vectors, &grid);
    out.push(format!("methods: {}; votes cast in {} ms", grid.len(), clock.elapsed().as_millis()));
    let old_cast = hc::cast(&judged, &common, &old);
    let old_rows: Vec<Votes> = (0..2).map(|h| votes(&of_half(&old_cast, &halves, h), VOTE_THRESHOLD, 0)).collect();
    let coverage_ok = new.covered_enough();
    out.push(format!("bar coverage: {}", hc::met(Some(coverage_ok))));
    out.push(hc::vote_line(&format!("calibration half: old at {VOTE_THRESHOLD:.2}"), old_rows[0]));
    let mut judged_rows: Vec<Vec<(u32, Votes, bool)>> = vec![];
    for (m, cast) in grid.iter().zip(&casts) {
        let cal = of_half(cast, &halves, 0);
        let mut per = vec![];
        for h in hc::VOTE_STEPS {
            let plain = votes(&cal, hundredths(h), 0);
            out.push(hc::vote_line(&format!("calibration half: {}", at_label(&m.label(), h, false)), plain));
            let (row, min3) = judged_row(&cal, hundredths(h));
            if min3 {
                out.push(hc::vote_line(&format!("calibration half: {}", at_label(&m.label(), h, true)), row));
            }
            per.push((h, row, min3));
        }
        let from = per.iter().find(|(_, row, _)| old_rows[0].judged >= MIN_JUDGED && coverage_ok && hc::bars_hold(old_rows[0], *row)).map(|(h, ..)| *h);
        out.push(format!("calibration half: {}: {}", m.label(), from.map_or("meets the bars at no threshold".into(), |h| format!("meets the bars from {:.2}", hundredths(h)))));
        judged_rows.push(per);
    }
    let Some(best) = pick_note_method(old_rows[0], coverage_ok, &judged_rows) else {
        out.push("no method to judge".into());
        return out;
    };
    if old_rows[0].judged < MIN_JUDGED {
        out.push(format!("calibration half: fewer than {MIN_JUDGED} candidates judged; the organizer bars are not measured"));
    }
    let label = grid[best.method].label();
    out.push(if best.meets {
        format!("calibration half: best {}; it meets every organizer bar", at_label(&label, best.at, best.min3))
    } else {
        format!("no method meets the bars on the calibration half; best {}", at_label(&label, best.at, best.min3))
    });
    if chosen.is_none() {
        out.extend(organizer_record(grid[best.method], best.at, best.min3, &model));
    }
    let report = votes(&of_half(&casts[best.method], &halves, 1), hundredths(best.at), if best.min3 { FEW } else { 0 });
    out.push(hc::vote_line(&format!("report half: old at {VOTE_THRESHOLD:.2}"), old_rows[1]));
    out.push(hc::vote_line(&format!("report half: {}", at_label(&label, best.at, best.min3)), report));
    out.push(format!("report half: the organizer bars are {}", hc::met(report_bars(old_rows[1], report, coverage_ok))));
    if let Some(c) = chosen {
        let cast = &cast_grid(&judged, &common, &rows, &new.vectors, &[c.method])[0];
        let label = at_label(&c.method.label(), c.at, c.neighbours == FEW);
        let min = if c.neighbours == FEW { FEW } else { 0 };
        for (h, name) in HALVES.iter().enumerate() {
            out.push(hc::vote_line(&format!("chosen, {name}: {label}"), votes(&of_half(cast, &halves, h), hundredths(c.at), min)));
        }
        out.extend(organizer_record(c.method, c.at, c.neighbours == FEW, &model));
    }
    out
}

// ---------------------------------------------------------------- entities

/// One merge-candidate rule of the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub shape: Shape,
    pub k: usize,
    /// the minimum cosine in hundredths, or none
    pub min: Option<u32>,
    pub mutual: bool,
}

impl Rule {
    /// Every rule, in the fixed order that breaks a tie of the selection.
    pub fn grid() -> Vec<Rule> {
        let mut out = vec![];
        for shape in [Shape::First, Shape::Mean] {
            for k in [1, 2, 3, 5] {
                for min in std::iter::once(None).chain((50..=95).step_by(5).map(Some)) {
                    for mutual in [false, true] {
                        out.push(Rule { shape, k, min, mutual });
                    }
                }
            }
        }
        out
    }

    pub fn label(&self) -> String {
        format!(
            "new {}, top {}, {}{}",
            self.shape.name(),
            self.k,
            self.min.map_or("no minimum".into(), |h| format!("cosine at least {:.2}", hundredths(h))),
            if self.mutual { ", mutual" } else { "" }
        )
    }
}

/// Each entity's `K_NEIGHBORS` nearest of its type with their cosine, in the order of 07 §2.3 (as `nearest`).
pub fn ranked<'a>(ents: &'a [Ent], vecs: &Map) -> Lists<'a> {
    ranked_from(ents, ents, vecs)
}

/// The lists of the `sources` only, each against all of `ents`: a slice's lists, as a pass of 07 §2.6 needs.
pub fn ranked_from<'a>(sources: &'a [Ent], ents: &'a [Ent], vecs: &Map) -> Lists<'a> {
    let mut out = HashMap::new();
    for s in sources {
        let Some(sv) = vecs.get(&s.path) else { continue };
        let mut near: Vec<(f64, &str)> =
            ents.iter().filter(|o| o.ty == s.ty && o.path != s.path).filter_map(|o| vecs.get(&o.path).map(|ov| (crate::search::cosine(sv, ov), o.path.as_str()))).collect();
        near.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| b.1.cmp(a.1)));
        near.truncate(K_NEIGHBORS);
        out.insert(s.path.as_str(), near);
    }
    out
}

/// The candidate pairs of a rule (its shape's lists given), smaller path first.
pub fn rule_pairs(lists: &Lists, k: usize, min: Option<u32>, mutual: bool) -> Pairs {
    rule_pairs_from(lists, lists.keys().copied(), k, min.map(hundredths), mutual)
}

/// The candidate pairs of a rule from the lists of `from` only; the mutual test reads every list given.
pub fn rule_pairs_from<'a>(lists: &Lists, from: impl IntoIterator<Item = &'a str>, k: usize, min: Option<f64>, mutual: bool) -> Pairs {
    let top = |a: &str, b: &str| lists.get(a).is_some_and(|l| l.iter().take(k).any(|(_, p)| *p == b));
    let mut out = BTreeSet::new();
    for (s, list) in from.into_iter().filter_map(|s| lists.get_key_value(s)) {
        for &(c, o) in list.iter().take(k) {
            if min.is_none_or(|m| c >= m) && (!mutual || top(o, s)) {
                out.insert(if *s < o { (s.to_string(), o.to_string()) } else { (o.to_string(), s.to_string()) });
            }
        }
    }
    out
}

/// One choice of the selection: a rule's index in the grid, and whether it meets the entity bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RulePick {
    pub rule: usize,
    pub meets: bool,
}

/// Whether a rule's counts meet the entity bars of 34 §8.2 on a half: `old.found` and `new.found` are the half's.
pub fn entity_bars_hold(positives: usize, coverage_ok: bool, old: Blocking, new: Blocking) -> bool {
    positives >= MIN_POSITIVES && coverage_ok && new.found >= old.found && 10 * new.found >= hc::RECALL_TENTHS * positives && hc::volume_holds(old, new)
}

/// The best rule on the calibration half: meets the entity bars, then most positives found, then fewest batches;
/// a tie keeps the earlier rule of the grid.
pub fn pick_rule(positives: usize, coverage_ok: bool, old: Blocking, rows: &[Blocking]) -> Option<RulePick> {
    let mut best: Option<(RulePick, Blocking)> = None;
    for (rule, b) in rows.iter().enumerate() {
        let p = RulePick { rule, meets: entity_bars_hold(positives, coverage_ok, old, *b) };
        let key = |p: &RulePick, b: &Blocking| (p.meets, b.found, std::cmp::Reverse(b.batches));
        if best.as_ref().is_none_or(|(bp, bb)| key(&p, b) > key(bp, bb)) {
            best = Some((p, *b));
        }
    }
    best.map(|(p, _)| p)
}

fn found(pairs: &BTreeSet<(String, String)>, positives: &BTreeSet<(String, String)>) -> usize {
    positives.iter().filter(|p| pairs.contains(*p)).count()
}

fn rule_line(label: &str, b: Blocking, positives: usize, reach: usize) -> String {
    format!("{}, within reach {reach} of {positives}", hc::block_line(label, b, positives))
}

/// `housekeeping_check entities-explore VAULT STATE`.
pub fn explore_entities(v: &Vault, state: &Path, emb: &dyn Embedder) -> Vec<String> {
    explore_entities_with(v, state, emb, None)
}

/// `entities-explore VAULT STATE SHAPE K MIN MUTUAL`: SHAPE `first` or `mean`, K from 1 to `K_NEIGHBORS`, MIN with
/// two decimals, MUTUAL `yes` or `no` (the names of 34 §5); None when one is not of these.
pub fn rule_choice(args: &[String]) -> Option<Rule> {
    let [shape, k, min, mutual] = args else { return None };
    let shape = match shape.as_str() {
        "first" => Shape::First,
        "mean" => Shape::Mean,
        _ => return None,
    };
    let mutual = match mutual.as_str() {
        "yes" => true,
        "no" => false,
        _ => return None,
    };
    let k = k.parse().ok().filter(|k| (1..=K_NEIGHBORS).contains(k))?;
    Some(Rule { shape, k, min: Some(hundredths_of(min)?), mutual })
}

/// `entities-explore`, with the owner's chosen rule counted on both halves and its settings to record.
pub fn explore_entities_with(v: &Vault, state: &Path, emb: &dyn Embedder, chosen: Option<Rule>) -> Vec<String> {
    let mut out = vec![];
    let view = match hc::store_view(state) {
        Ok(view) => view,
        Err(line) => return vec![line.into()],
    };
    let Some(model) = hc::model_line(&view.dir, &mut out) else {
        out.push("nothing to measure: no store model".into());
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
    let (Ok(first), Ok(mean)) = (
        housekeeping::entity_vectors(&v.root, &view.dir, &model, &ents, Shape::First),
        housekeeping::entity_vectors(&v.root, &view.dir, &model, &ents, Shape::Mean),
    ) else {
        out.push("the passage store cannot be read".into());
        return out;
    };
    out.push(format!("live entities: {}; {}", ents.len(), hc::coverage_line(&mean)));
    let common: Vec<Ent> = ents.into_iter().filter(|e| old.contains_key(&e.path) && mean.vectors.contains_key(&e.path)).collect();
    let pos = hc::positives(&common);
    let stem: HashMap<&str, &str> = common.iter().map(|e| (e.path.as_str(), e.name.as_str())).collect();
    let halves: [BTreeSet<(String, String)>; 2] = [0, 1].map(|h| {
        pos.iter()
            .filter(|(a, b)| {
                let mut s = [stem[a.as_str()], stem[b.as_str()]];
                s.sort();
                half(&s.join("\n")) == h
            })
            .cloned()
            .collect()
    });
    out.push(format!("common set: {} entities, {} positive pairs, {} in the calibration half, {} in the report half", common.len(), pos.len(), halves[0].len(), halves[1].len()));
    out.push("pairs, clusters, components and batches count the whole common set; found and within reach count a half's positives".into());
    let coverage_ok = mean.covered_enough();
    out.push(format!("bar coverage: {}", hc::met(Some(coverage_ok))));
    let old_near = hc::nearest(&common, &old);
    let old_pairs: BTreeSet<(String, String)> = old_near.iter().filter(|(c, _)| *c >= SIM_THRESHOLD).map(|(_, p)| p.clone()).collect();
    let old_reach: BTreeSet<(String, String)> = old_near.iter().map(|(_, p)| p.clone()).collect();
    let old_rows = [0, 1].map(|h| block_pairs(&common, &old_pairs, &halves[h]));
    let old_line = |h: usize| rule_line(&format!("{}: old at {SIM_THRESHOLD:.2}", HALVES[h]), old_rows[h], halves[h].len(), found(&old_reach, &halves[h]));
    out.push(old_line(0));
    let grid = Rule::grid();
    let lists: Vec<(Shape, Lists)> = [(Shape::First, &first.vectors), (Shape::Mean, &mean.vectors)].into_iter().map(|(s, vecs)| (s, ranked(&common, vecs))).collect();
    let mut rows: Vec<(Blocking, Pairs, Pairs)> = vec![];
    for r in &grid {
        let list = &lists.iter().find(|(s, _)| *s == r.shape).expect("both shapes").1;
        let pairs = rule_pairs(list, r.k, r.min, r.mutual);
        let reach = rule_pairs(list, r.k, None, r.mutual);
        let b = block_pairs(&common, &pairs, &halves[0]);
        out.push(rule_line(&format!("calibration half: {}", r.label()), b, halves[0].len(), found(&reach, &halves[0])));
        rows.push((b, pairs, reach));
    }
    let cal: Vec<Blocking> = rows.iter().map(|(b, ..)| *b).collect();
    let Some(best) = pick_rule(halves[0].len(), coverage_ok, old_rows[0], &cal) else {
        out.push("no rule to judge".into());
        return out;
    };
    if halves[0].len() < MIN_POSITIVES {
        out.push(format!("calibration half: fewer than {MIN_POSITIVES} positive pairs; the entity bars are not measured"));
    }
    let label = grid[best.rule].label();
    out.push(if best.meets { format!("calibration half: best {label}; it meets every entity bar") } else { format!("no rule meets the bars on the calibration half; best {label}") });
    if chosen.is_none() {
        out.extend(merge_record(grid[best.rule], &model));
    }
    let (b, pairs, reach) = &rows[best.rule];
    let report = Blocking { found: found(pairs, &halves[1]), ..*b };
    out.push(old_line(1));
    out.push(rule_line(&format!("report half: {label}"), report, halves[1].len(), found(reach, &halves[1])));
    let on_report = (halves[1].len() >= MIN_POSITIVES).then(|| entity_bars_hold(halves[1].len(), coverage_ok, old_rows[1], report));
    out.push(format!("report half: the entity bars are {}", hc::met(on_report)));
    if let Some(r) = chosen {
        let list = &lists.iter().find(|(s, _)| *s == r.shape).expect("both shapes").1;
        let (pairs, reach) = (rule_pairs(list, r.k, r.min, r.mutual), rule_pairs(list, r.k, None, r.mutual));
        for (h, name) in HALVES.iter().enumerate() {
            out.push(rule_line(&format!("chosen, {name}: {}", r.label()), block_pairs(&common, &pairs, &halves[h]), halves[h].len(), found(&reach, &halves[h])));
        }
        out.extend(merge_record(r, &model));
    }
    out
}

// ---------------------------------------------------------------- the settings to record (34 §5, §10)

/// The `enigma-mcp switch` lines that record an organizer method at a threshold (34 §5), in its order; a shape the
/// organizer does not read gives one line saying so. Fixed words, numbers and the store's model id only.
pub fn organizer_record(m: Method, at: u32, min3: bool, model: &str) -> Vec<String> {
    let shape = match m.shape {
        NoteShape::First => "first",
        NoteShape::Mean => "mean",
        _ => return vec![format!("settings to record: none; the organizer reads only the first or mean shape, not {}", m.shape.name())],
    };
    if m.weighted {
        return vec!["settings to record: none; the organizer counts folders plain, not weighted".into()];
    }
    record(&[
        ("organizer_model_min", format!("{:.2}", hundredths(at))),
        ("organizer_model_neighbours", (if min3 { FEW } else { 1 }).to_string()),
        ("organizer_model_shape", shape.into()),
        ("organizer_model_k", m.k.to_string()),
        ("organizer_model_centred", (if m.centred { "yes" } else { "no" }).into()),
        ("organizer_model_id", model.into()),
    ])
}

/// The `enigma-mcp switch` lines that record a merge-candidate rule (34 §5); a rule with no minimum cosine gives one
/// line saying it cannot be recorded.
pub fn merge_record(r: Rule, model: &str) -> Vec<String> {
    let Some(min) = r.min else { return vec!["settings to record: none; the merge job needs a minimum cosine, and this rule has none".into()] };
    record(&[
        ("merge_model_min", format!("{:.2}", hundredths(min))),
        ("merge_model_shape", r.shape.name().into()),
        ("merge_model_k", r.k.to_string()),
        ("merge_model_mutual", (if r.mutual { "yes" } else { "no" }).into()),
        ("merge_model_id", model.into()),
    ])
}

fn record(pairs: &[(&str, String)]) -> Vec<String> {
    pairs.iter().map(|(k, v)| format!("settings to record: enigma-mcp switch {k} {}", shell_word(v))).collect()
}

/// A value as one word of a shell line (34 §10): a plain word as it stands, any other in single quotes, and after
/// `--` when it starts with `-`, which the switch command would read as an option.
fn shell_word(v: &str) -> String {
    if !v.is_empty() && !v.starts_with('-') && v.chars().all(|c| c.is_ascii_alphanumeric() || "._:+-".contains(c)) {
        return v.into();
    }
    format!("{}'{}'", if v.starts_with('-') { "-- " } else { "" }, v.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_half_needs_bar_5() {
        let old = Votes { judged: MIN_JUDGED, agree: 10, right: 10, wrong: 1, ..Votes::default() };
        let report = Votes { judged: MIN_JUDGED, agree: 10, right: 10, wrong: 1, ..Votes::default() };
        assert_eq!(report_bars(old, report, true), Some(true));
        assert_eq!(report_bars(old, Votes { few: 1, ..report }, true), Some(false), "a confident vote on fewer than 3 neighbours");
        assert_eq!(report_bars(Votes { judged: 0, ..old }, report, true), None);
    }
}
