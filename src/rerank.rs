//! The reranker (40): a small model on this machine reads the first results with the question and puts them in order.
use crate::helper::{self, Settings};
use crate::passages::Passage;
use crate::switches::Switches;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

// 40 §2 and §3: chosen on one set of real questions, tested once on another
const READ: usize = 8;
const CHARS: usize = 600;
const PLACE: f64 = 5.0;
const BUDGET: Duration = Duration::from_secs(2);

/// The settings of 40 §4: the program and the idle seconds are the embedding helper's, the file its own.
fn settings(sw: &Switches) -> Result<Settings, String> {
    let text = |key: &str| sw.path(key).map(|p| p.to_string_lossy().into_owned());
    let need = |key: &str| text(key).ok_or_else(|| format!("the switch {key} is not set"));
    let (model, pin) = (need("rerank_model")?, need("rerank_model_sha256")?);
    Settings::from(|name| match name {
        "ENIGMA_EG2_MODEL" => Some(model.clone()),
        "ENIGMA_EG2_MODEL_SHA256" => Some(pin.clone()),
        "ENIGMA_EG2_MMPROJ" | "ENIGMA_EG2_MMPROJ_SHA256" => None,
        _ => text(&helper::switch_of(name)).or_else(|| crate::config::var(name)),
    })
    .map_err(|f| f.to_string())
}

fn cut(text: &str) -> String {
    text.chars().take(CHARS).collect()
}

fn read_as(title: &str, date: Option<&str>, passage: &str) -> String {
    let date = date.map(|d| format!("[{}] ", d.chars().take(10).collect::<String>())).unwrap_or_default();
    format!("{title}\n{date}{}", cut(passage))
}

/// What the reranker reads of a note (40 §2): nothing when it has no passage that may be read. `heard` is the text of
/// its transcript note.
pub fn note_text(rel: &str, raw: &str, heard: Option<&str>, anchor: Option<&str>, question: &str, archived: &HashSet<(String, String)>) -> Option<String> {
    let mut passages = readable(rel, raw, archived);
    if let Some(heard) = heard {
        passages.extend(readable(&crate::transcripts::path_of(rel), heard, archived));
    }
    // from the back: at an anchor both hold, what was heard and not the clip's link
    let named = passages.iter().rev().find(|p| Some(p.anchor.as_str()) == anchor);
    let p = named.or_else(|| most_words(&passages, question)).filter(|p| !p.text.trim().is_empty())?;
    let day = p.date.clone().or_else(|| crate::night_embed::note_date(rel, raw));
    Some(read_as(crate::search::stem_of(rel), day.as_deref(), &p.text))
}

/// The passages of a note without its archived exchanges.
fn readable(rel: &str, raw: &str, archived: &HashSet<(String, String)>) -> Vec<Passage> {
    let mut passages = crate::passages::split(rel, raw, crate::night_embed::MAX_CHARS);
    if !archived.is_empty() {
        passages.retain(|p| !archived.contains(&(rel.to_string(), p.anchor.split('.').next().unwrap_or(&p.anchor).to_string())));
    }
    passages
}

/// The passage that holds the most different words of the question, the first of equals.
fn most_words<'p>(passages: &'p [Passage], question: &str) -> Option<&'p Passage> {
    let question = question.to_lowercase();
    let words: HashSet<&str> = question.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2).collect();
    let held = |p: &Passage| {
        let text = p.text.to_lowercase();
        words.iter().filter(|w| text.contains(**w)).count()
    };
    // max_by_key keeps the last of equals: from the back, the first
    passages.iter().rev().max_by_key(|p| held(p))
}

/// What the reranker reads of a document: the text the night stored for its first anchor.
pub fn document_text(state: &Path, rel: &str, anchor: Option<&str>) -> Option<String> {
    let (text, _) = crate::lane::document_unit(state, rel, anchor?)?;
    (!text.trim().is_empty()).then(|| read_as(rel.rsplit('/').next().unwrap_or(rel), None, &text))
}

/// 40 §3: for results that stand in today's order with these scores, their new order.
fn order(scores: &[f64]) -> Vec<usize> {
    let mut model: Vec<usize> = (0..scores.len()).collect();
    model.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
    let mut sum: Vec<(usize, f64)> = (0..scores.len()).map(|i| (i, 1.0 / (PLACE + i as f64))).collect();
    for (m, i) in model.iter().enumerate() {
        sum[*i].1 += 1.0 / (PLACE + m as f64);
    }
    // a stable sort: equal ones stay as they were
    sum.sort_by(|a, b| b.1.total_cmp(&a.1));
    sum.into_iter().map(|(i, _)| i).collect()
}

/// Before the search's own lanes run: a server that is not up yet begins to load (40 §4).
pub fn warm(state: &Path, sw: &Switches) {
    if sw.on("rerank") && sw.on("query_server") && sw.mode("search_lane") == "on"
        && let Ok(s) = settings(sw)
    {
        helper::warm_reranker(state, &s);
    }
}

/// The list with its first results in the reranker's order, and why it was not used, if it was not.
/// `text` gives what is read of a result; one without a text keeps its place.
pub fn reorder(state: &Path, sw: &Switches, question: &str, listed: Vec<String>, text: &dyn Fn(&str) -> Option<String>) -> (Vec<String>, Option<String>) {
    let (places, texts): (Vec<usize>, Vec<String>) = listed.iter().take(READ).enumerate().filter_map(|(i, rel)| Some((i, text(rel)?))).unzip();
    if places.len() < 2 {
        return (listed, None);
    }
    let scores = settings(sw).and_then(|s| helper::rerank_or_start(state, &s, sw.on("query_server"), &cut(question), &texts, BUDGET));
    match scores {
        Ok(scores) => (placed(&listed, &places, &order(&scores)), None),
        Err(reason) => (listed, Some(format!("the reranker was not used: {reason}"))),
    }
}

/// The results at `places` in the order given, every other one where it stands.
fn placed(listed: &[String], places: &[usize], order: &[usize]) -> Vec<String> {
    let mut out = listed.to_vec();
    for (at, from) in places.iter().zip(order) {
        out[*at] = listed[places[*from]].clone();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rr_01_the_order_is_half_the_models() {
        assert_eq!(order(&[8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0]), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(order(&[1.0; 8]), [0, 1, 2, 3, 4, 5, 6, 7]);
        // rising: the sums are symmetric, 1/5+1/12 for the two ends down to 1/8+1/9 in the middle
        assert_eq!(order(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]), [0, 7, 1, 6, 2, 5, 3, 4]);
        // last by today and first by the model, 1/12+1/5 = 0.283: behind the first, 1/5+1/6 = 0.367, and the second,
        // 1/6+1/7 = 0.310, before the third, 1/7+1/8 = 0.268
        assert_eq!(order(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 9.0]), [0, 1, 7, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn rr_19_a_short_date_is_kept() {
        assert_eq!(read_as("T", Some("2026-03"), "x"), "T\n[2026-03] x");
        assert_eq!(read_as("T", Some("2026-03-04 10:00:00"), "x"), "T\n[2026-03-04] x");
    }

    #[test]
    fn rr_02_a_result_that_keeps_its_place_is_moved_around() {
        let list: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        assert_eq!(placed(&list, &[0, 2, 3], &[2, 0, 1]), ["d", "b", "a", "c"]);
    }
}
