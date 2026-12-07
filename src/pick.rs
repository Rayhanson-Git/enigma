//! Model pick (27 §8): which arm earns the night's calls, with the smallest gap the scores can tell apart.
use crate::switches::Switches;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;

pub const FILE: &str = "picks.jsonl";
const RESAMPLES: usize = 1000;
const SEED: u64 = 0x5eed;

/// One arm: its name, the model(s) it calls, calls per item, and a score per item (higher is better).
pub struct Arm {
    pub name: String,
    pub model: String,
    pub calls: u32,
    pub scores: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub arm: String,
    pub model: String,
    pub score: f64,
    pub gap: f64,
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 }
}

/// The half-width of a 95% bootstrap interval of the mean paired difference a - b (fixed seed).
fn gap(a: &[f64], b: &[f64]) -> f64 {
    let d: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    if d.is_empty() {
        return 0.0;
    }
    let mut rng = fastrand::Rng::with_seed(SEED);
    let mut means: Vec<f64> = (0..RESAMPLES).map(|_| mean(&(0..d.len()).map(|_| d[rng.usize(..d.len())]).collect::<Vec<_>>())).collect();
    means.sort_by(f64::total_cmp);
    (means[RESAMPLES * 975 / 1000 - 1] - means[RESAMPLES * 25 / 1000]) / 2.0
}

/// pick(arms) (27 §8): the pair only when it beats the best single arm by more than the gap.
pub fn pick(arms: &[Arm]) -> Pick {
    let mut ranked: Vec<&Arm> = arms.iter().collect();
    // best mean first; on a tie the cheaper arm
    ranked.sort_by(|a, b| mean(&b.scores).total_cmp(&mean(&a.scores)).then(a.calls.cmp(&b.calls)));
    let singles: Vec<&&Arm> = ranked.iter().filter(|a| a.calls == 1).collect();
    let (best, single) = (ranked[0], singles.first().copied().copied().unwrap_or(ranked[0]));
    let g = gap(&best.scores, ranked.get(1).map_or(&best.scores, |a| &a.scores));
    let chosen = if best.calls > 1 && mean(&best.scores) - mean(&single.scores) <= gap(&best.scores, &single.scores) { single } else { best };
    Pick { arm: chosen.name.clone(), model: chosen.model.clone(), score: mean(&chosen.scores), gap: g }
}

/// Appends a pick row (27 §8).
pub fn record(state: &Path, job: &str, p: &Pick) -> std::io::Result<()> {
    use std::io::Write;
    let line = json!({"job": job, "arm": p.arm, "score": p.score, "gap": p.gap, "model": p.model});
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(state.join(FILE))?;
    writeln!(f, "{line}")
}

/// Retired and new model names against the lists in the switches (27 §8).
pub fn check(state: &Path) -> Vec<String> {
    let sw = Switches::load(state);
    let listed: HashSet<String> = sw.list("claude_models").into_iter().chain(sw.list("codex_models")).collect();
    let picked: Vec<String> = std::fs::read_to_string(state.join(FILE))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| v["model"].as_str().map(String::from))
        .flat_map(|m| m.split('+').map(String::from).collect::<Vec<_>>())
        .collect();
    let mut out: Vec<String> = picked.iter().filter(|m| !listed.contains(*m)).map(|m| format!("model {m} is retired; pick again")).collect();
    let seen: HashSet<&String> = picked.iter().collect();
    let mut new: Vec<&String> = listed.iter().filter(|m| !seen.contains(m)).collect();
    new.sort();
    out.extend(new.into_iter().map(|m| format!("model {m} is new; pick again")));
    let mut said = HashSet::new();
    out.retain(|l| said.insert(l.clone())); // a model picked again later is said once, not only when picked twice in a row
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retired_model_is_said_once() {
        let d = tempfile::tempdir().unwrap();
        let rows: String = ["A", "B", "A"].iter().map(|m| format!("{}\n", json!({"job": "extraction", "arm": m, "model": m}))).collect();
        std::fs::write(d.path().join(FILE), rows).unwrap();
        assert_eq!(check(d.path()), ["model A is retired; pick again", "model B is retired; pick again"]);
    }
}
