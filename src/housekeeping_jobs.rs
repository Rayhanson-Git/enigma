//! The two housekeeping jobs on the Google model (34 §5–§7): their measured settings, read at the start of a run,
//! and whether the passage store may be used. Nothing here is a measured value: every number comes from the switch file.
use crate::consolidate::Ent;
use crate::housekeeping::{self, Shape};
use crate::housekeeping_explore::{Method, NoteShape, ranked_from, rule_pairs_from, tally};
use crate::switches::Switches;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

/// The organizer's method (34 §5), as recorded beside `organizer_model`.
#[derive(Debug, Clone, PartialEq)]
pub struct OrganizerSettings {
    pub min: f64,
    pub neighbours: usize,
    pub shape: Shape,
    pub k: usize,
    pub centred: bool,
    pub id: String,
}

/// The merge job's candidate rule (34 §5), as recorded beside `merge_model`.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeSettings {
    pub min: f64,
    pub shape: Shape,
    pub k: usize,
    pub mutual: bool,
    pub id: String,
}

/// The highest `organizer_model_k` read (34 §5).
pub const MAX_ORGANIZER_K: usize = 50;

/// One setting read with its rule; the reason names it when missing or unreadable (34 §6).
fn setting<T>(sw: &Switches, key: &str, read: impl Fn(&str) -> Option<T>) -> Result<T, String> {
    sw.path(key).and_then(|p| p.to_str().map(str::trim).and_then(&read)).ok_or_else(|| format!("{key} is missing or unreadable"))
}

fn share(x: &str) -> Option<f64> {
    x.parse::<f64>().ok().filter(|m| *m > 0.0 && *m <= 1.0)
}

fn shape(x: &str) -> Option<Shape> {
    match x {
        "first" => Some(Shape::First),
        "mean" => Some(Shape::Mean),
        _ => None,
    }
}

fn yes_no(x: &str) -> Option<bool> {
    match x {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn whole(most: usize) -> impl Fn(&str) -> Option<usize> {
    move |x| x.parse::<usize>().ok().filter(|k| (1..=most).contains(k))
}

/// The organizer's settings, in the order of 34 §5.
pub fn organizer_settings(sw: &Switches) -> Result<OrganizerSettings, String> {
    Ok(OrganizerSettings {
        min: setting(sw, "organizer_model_min", share)?,
        neighbours: setting(sw, "organizer_model_neighbours", |x| matches!(x, "1" | "3").then(|| x.parse().unwrap_or(1)))?,
        shape: setting(sw, "organizer_model_shape", shape)?,
        k: setting(sw, "organizer_model_k", whole(MAX_ORGANIZER_K))?,
        centred: setting(sw, "organizer_model_centred", yes_no)?,
        id: setting(sw, "organizer_model_id", |x| (!x.is_empty()).then(|| x.to_string()))?,
    })
}

/// The merge job's settings, in the order of 34 §5.
pub fn merge_settings(sw: &Switches) -> Result<MergeSettings, String> {
    Ok(MergeSettings {
        min: setting(sw, "merge_model_min", share)?,
        shape: setting(sw, "merge_model_shape", shape)?,
        k: setting(sw, "merge_model_k", whole(crate::consolidate::K_NEIGHBORS))?,
        mutual: setting(sw, "merge_model_mutual", yes_no)?,
        id: setting(sw, "merge_model_id", |x| (!x.is_empty()).then(|| x.to_string()))?,
    })
}

/// The store's model when a job may use it with settings measured on `id`, or the reason it may not (34 §6).
pub fn usable(state: &Path, settings: Result<&str, String>) -> Result<String, String> {
    let model = match housekeeping::store_state(state) {
        Err(_) => return Err("the passage store cannot be read".into()),
        Ok(None) => return Err("no passage store".into()),
        Ok(Some((false, _))) => return Err("the passage store holds no vector".into()),
        Ok(Some((true, None))) => return Err("the passage store has no model stamp".into()),
        Ok(Some((true, Some(m)))) => m,
    };
    if settings? != model {
        return Err("the settings were measured on another model".into());
    }
    Ok(model)
}

/// What a run with its switch not `off` carries as `vectors` (34 §7).
pub fn vectors(mode: &str, reason: Option<&str>, coverage: Option<(usize, usize)>) -> Value {
    let mut out = json!({"mode": mode, "ready": reason.is_none()});
    if let Some(r) = reason {
        out["reason"] = json!(r);
    }
    if let Some((covered, counted)) = coverage {
        out["covered"] = json!(covered);
        out["counted"] = json!(counted);
    }
    out
}

/// The sentence that ends a run asked to apply while its switch is `propose` (34 §7).
pub fn propose_message(switch: &str, what: &str) -> String {
    format!("{switch} is propose: nothing was {what}; set it to on to act")
}

// ---------------------------------------------------------------- the organizer (34 §7.1)

/// The filed notes as neighbours in the new space, for one run.
pub struct NoteSpace {
    pub settings: OrganizerSettings,
    /// the filed notes with a vector, in filed-note order, each with its vector and norm
    filed: Vec<String>,
    single: Vec<(Vec<f64>, f64)>,
    /// every candidate's vector, filed or not
    vectors: HashMap<String, Vec<f64>>,
    pub coverage: (usize, usize),
}

/// The new space of one organizer run, or `vectors` saying why it is not ready (34 §6).
pub fn note_space(root: &Path, state: &Path, sw: &Switches, labelled: &[String], cands: &[String]) -> Result<NoteSpace, Value> {
    let mode = sw.mode("organizer_model");
    let settings = organizer_settings(sw);
    let model = usable(state, settings.as_ref().map(|s| s.id.as_str()).map_err(Clone::clone)).map_err(|r| vectors(mode, Some(&r), None))?;
    let settings = settings.expect("usable checked the settings");
    let unreadable = |_| vectors(mode, Some("the passage store cannot be read"), None);
    let filed = housekeeping::note_vectors(root, state, &model, labelled, settings.shape).map_err(unreadable)?;
    let coverage = filed.coverage();
    if !filed.covered_enough() {
        return Err(vectors(mode, Some("coverage is under the floor"), Some(coverage)));
    }
    let set: HashSet<&String> = labelled.iter().collect();
    let roots: Vec<String> = cands.iter().filter(|c| !set.contains(c)).cloned().collect();
    // the root candidates take the filed notes' length: one length for every vector of the run (34 §2, §7.1)
    let mut all = if roots.is_empty() { HashMap::new() } else { housekeeping::note_vectors_at(root, state, &model, &roots, settings.shape, filed.dim).map_err(unreadable)?.vectors };
    let neighbours: Vec<String> = labelled.iter().filter(|p| filed.vectors.contains_key(*p)).cloned().collect();
    let single = neighbours.iter().map(|p| (filed.vectors[p].clone(), crate::housekeeping_explore::norm(&filed.vectors[p]))).collect();
    all.extend(filed.vectors);
    Ok(NoteSpace { settings, filed: neighbours, single, vectors: all, coverage })
}

impl NoteSpace {
    /// Whether the candidate has a vector in this run (34 §7.1 step 4).
    pub fn has(&self, path: &str) -> bool {
        self.vectors.contains_key(path)
    }

    /// classify (09 §2) with the recorded method: the winning folder, its share and the neighbours that voted.
    pub fn classify(&self, path: &str) -> (Option<String>, f64, Vec<String>) {
        let Some(me) = self.vectors.get(path) else { return (None, 0.0, vec![]) };
        let skip = self.filed.iter().position(|p| p == path);
        let scores = crate::housekeeping_explore::scores_against(&(me.clone(), crate::housekeeping_explore::norm(me)), &self.single, skip);
        let folder_of: Vec<&str> = self.filed.iter().map(|p| p.split('/').next().unwrap_or_default()).collect();
        let s = &self.settings;
        let shape = if s.shape == Shape::First { NoteShape::First } else { NoteShape::Mean };
        let method = Method { shape, k: s.k, centred: s.centred, weighted: false };
        let (winner, share, voters) = tally(&[scores], &folder_of, &HashMap::new(), "", method);
        if voters.len() < s.neighbours {
            return (None, 0.0, vec![]);
        }
        (winner.map(String::from), share, voters.into_iter().map(|i| self.filed[i].clone()).collect())
    }
}

// ---------------------------------------------------------------- the merge candidates (34 §7.2)

/// The live entities' vectors in the new space, for one run.
pub struct MergeSpace {
    pub settings: MergeSettings,
    vectors: HashMap<String, Vec<f64>>,
    pub coverage: (usize, usize),
}

/// The new space of one merge run, or `vectors` saying why it is not ready (34 §6).
pub fn merge_space(root: &Path, state: &Path, sw: &Switches, ents: &[Ent]) -> Result<MergeSpace, Value> {
    let mode = sw.mode("merge_model");
    let settings = merge_settings(sw);
    let model = usable(state, settings.as_ref().map(|s| s.id.as_str()).map_err(Clone::clone)).map_err(|r| vectors(mode, Some(&r), None))?;
    let settings = settings.expect("usable checked the settings");
    let read = housekeeping::entity_vectors(root, state, &model, ents, settings.shape).map_err(|_| vectors(mode, Some("the passage store cannot be read"), None))?;
    let coverage = read.coverage();
    if !read.covered_enough() {
        return Err(vectors(mode, Some("coverage is under the floor"), Some(coverage)));
    }
    Ok(MergeSpace { settings, vectors: read.vectors, coverage })
}

impl MergeSpace {
    /// Whether the entity has a vector in this run (34 §7.3).
    pub fn has(&self, path: &str) -> bool {
        self.vectors.contains_key(path)
    }

    /// The candidate pairs of the slice (07 §2.3 with the recorded rule), smaller path first.
    pub fn pairs(&self, slice: &[Ent], all: &[Ent]) -> BTreeSet<(String, String)> {
        let s = &self.settings;
        let mine = ranked_from(slice, all, &self.vectors);
        // the mutual test reads the lists of the slice's nearest too
        let wanted: HashSet<&str> = if s.mutual { mine.values().flat_map(|l| l.iter().take(s.k).map(|(_, p)| *p)).filter(|p| !mine.contains_key(p)).collect() } else { HashSet::new() };
        let more: Vec<Ent> = all.iter().filter(|e| wanted.contains(e.path.as_str())).cloned().collect();
        let mut lists = mine.clone();
        lists.extend(ranked_from(&more, all, &self.vectors));
        rule_pairs_from(&lists, mine.keys().copied(), s.k, Some(s.min), s.mutual)
    }

    /// The clusters of the slice's pairs (07 §2.4).
    pub fn clusters(&self, slice: &[Ent], all: &[Ent]) -> Vec<Vec<Ent>> {
        crate::consolidate::clusters_of(&self.pairs(slice, all), all)
    }
}
