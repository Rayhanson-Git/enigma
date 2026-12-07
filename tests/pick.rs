//! acceptance/pick.yaml
use enigma_mcp::pick::{Arm, check, pick, record};
use serde_json::json;

fn arms(a: Vec<f64>, b: Vec<f64>, ab: Vec<f64>) -> Vec<Arm> {
    vec![Arm { name: "A".into(), model: "model-a".into(), calls: 1, scores: a }, Arm { name: "B".into(), model: "model-b".into(), calls: 1, scores: b }, Arm { name: "A+B".into(), model: "model-a+model-b".into(), calls: 2, scores: ab }]
}

fn noisy(base: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| base + if i % 2 == 0 { 0.08 } else { -0.08 }).collect()
}

#[test]
fn pick_pk_01_and_03() {
    let a = arms(noisy(0.8, 40), noisy(0.5, 40), noisy(0.82, 40).into_iter().rev().collect());
    let p = pick(&a);
    assert_eq!(p.arm, "A");
    assert!(p.gap > 0.0);
    assert_eq!(pick(&a).gap, p.gap);
    let d = tempfile::tempdir().unwrap();
    record(d.path(), "extraction", &p).unwrap();
    let row: serde_json::Value = serde_json::from_str(std::fs::read_to_string(d.path().join("picks.jsonl")).unwrap().lines().next().unwrap()).unwrap();
    assert_eq!((row["job"].as_str(), row["arm"].as_str(), row["model"].as_str()), (Some("extraction"), Some("A"), Some("model-a")));
}

#[test]
fn pick_pk_02() {
    let a = arms(noisy(0.6, 40), noisy(0.5, 40), noisy(0.9, 40));
    assert_eq!(pick(&a).arm, "A+B");
}

#[test]
fn pick_pk_04() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("picks.jsonl"), json!({"job": "extraction", "arm": "A", "score": 0.8, "gap": 0.02, "model": "old-1", "lane": "claude"}).to_string() + "\n").unwrap();
    std::fs::write(d.path().join("switches.json"), json!({"claude_models": ["new-2"]}).to_string()).unwrap();
    let lines = check(d.path());
    assert!(lines.contains(&"model old-1 is retired; pick again".to_string()), "{lines:?}");
    assert!(lines.contains(&"model new-2 is new; pick again".to_string()), "{lines:?}");
}
