//! The two housekeeping jobs on the Google model (34 §5–§7): their measured settings, read at the start of a run,
//! and whether the passage store may be used. Nothing here is a measured value: every number comes from the switch file.
use crate::housekeeping::{self, Shape};
use crate::switches::Switches;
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
