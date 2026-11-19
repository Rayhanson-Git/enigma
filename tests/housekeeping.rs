//! acceptance/housekeeping.yaml
mod common;
use common::bin;
use enigma_mcp::switches::Switches;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

fn switch(state: &Path, args: &[&str]) -> (i32, Value) {
    let o = Command::new(bin()).arg("switch").args(args).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", state).output().unwrap();
    (o.status.code().unwrap_or(-1), serde_json::from_slice(&o.stdout).unwrap_or(Value::Null))
}

const SETTINGS: [&str; 5] = ["organizer_model_min", "organizer_model_id", "merge_model_min", "merge_model_shape", "merge_model_id"];

#[test]
fn housekeeping_hm_01() {
    let d = tempfile::tempdir().unwrap();
    let sw = Switches::load(d.path());
    assert_eq!((sw.mode("organizer_model"), sw.mode("merge_model")), ("off", "off"));
    let printed = switch(d.path(), &[]).1;
    assert_eq!((&printed["organizer_model"], &printed["merge_model"]), (&json!("off"), &json!("off")));
    for key in SETTINGS {
        assert_eq!(printed[key], Value::Null, "{key}");
    }
    assert_eq!(switch(d.path(), &["organizer_model", "propose"]).1["organizer_model"], "propose");
    assert_eq!(switch(d.path(), &["merge_model", "on"]).1["merge_model"], "on");
    let before = std::fs::read(d.path().join("switches.json")).unwrap();
    assert_eq!(switch(d.path(), &["organizer_model", "maybe"]).0, 2);
    assert_eq!(std::fs::read(d.path().join("switches.json")).unwrap(), before);
    assert_eq!(switch(d.path(), &["merge_model_min", "0.9"]).1["merge_model_min"], "0.9");
    assert_eq!(switch(d.path(), &["merge_model_min", "unset"]).1["merge_model_min"], Value::Null);
}

// ---------------------------------------------------------------- the store reader

use common::{FnEmb, now, open, vault_with, write_file};
use enigma_mcp::consolidate::{self, Ent};
use enigma_mcp::housekeeping::{Shape, entity_vectors, note_vectors, store_model};
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};

const M: &str = "m:abc";

/// A row's vector: (model, vector), or none.
type Vector<'a> = Option<(&'a str, &'a [f32])>;
/// Files as (relative path, bytes).
type Files = Vec<(String, Vec<u8>)>;

/// A file's rows in the store: each Some((model, vector)) gets that vector, None gets none.
fn seed(root: &Path, state: &Path, rel: &str, rows: &[Vector], note_hash: Option<&str>) {
    let bytes = std::fs::read(root.join(rel)).unwrap();
    let mut s = Store::open(state).unwrap();
    let rows: Vec<(Row, Vector)> = rows
        .iter()
        .enumerate()
        .map(|(i, v)| (Row { anchor: format!("s{i}"), kind: "note".into(), date: None, hash: window_hash(M, &format!("{rel}#{i}")) }, *v))
        .collect();
    let plain: Vec<Row> = rows.iter().map(|(r, _)| r.clone()).collect();
    s.replace(rel, note_hash.unwrap_or(&sha256_hex(&bytes)), &plain).unwrap();
    for (r, v) in rows {
        if let Some((model, vector)) = v {
            s.put_vector(&r.hash, model, vector).unwrap();
        }
    }
    s.set_meta("stamp", &format!("{M}|1800|3")).unwrap();
}

/// Every file under a folder: (relative path, length, modification time).
fn tree(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut out = vec![];
    for e in walkdir(dir) {
        let m = std::fs::metadata(&e).unwrap();
        out.push((e.strip_prefix(dir).unwrap().to_string_lossy().into_owned(), m.len(), m.modified().unwrap()));
    }
    out.sort();
    out
}

fn walkdir(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() { out.extend(walkdir(&e.path())) } else { out.push(e.path()) }
    }
    out
}

const X: &[f32] = &[1.0, 0.0, 0.0];
const Y: &[f32] = &[0.0, 1.0, 0.0];

/// HM-04's notes A to F, and HM-05's G, a derived note, an empty note and H (not asked for).
fn reader_fixture() -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    for n in ["A", "B", "C", "D", "E", "F", "G", "H"] {
        write_file(d.path(), &format!("Notes/{n}.md"), &format!("# {n}\n\nWords about {n}.\n"));
    }
    write_file(d.path(), "Notes/dreaming/Dream.md", "# Dream\n\nA dream.\n");
    write_file(d.path(), "Notes/Empty.md", "");
    let (r, s) = (d.path(), st.path());
    seed(r, s, "Notes/A.md", &[Some((M, X)), Some((M, Y))], None);
    seed(r, s, "Notes/B.md", &[Some((M, Y))], None);
    seed(r, s, "Notes/C.md", &[Some((M, X)), None], None);
    seed(r, s, "Notes/D.md", &[Some(("other:1", X))], None);
    seed(r, s, "Notes/E.md", &[Some((M, &[1.0, 0.0]))], None);
    seed(r, s, "Notes/F.md", &[Some((M, X))], Some("not the bytes"));
    seed(r, s, "Notes/H.md", &[Some((M, X))], None);
    // a picture's text rows are no file's rows (33 §3): B keeps its vector
    let pic = Row { anchor: "x1".into(), kind: "picture_text".into(), date: None, hash: "no vector".into() };
    Store::open(s).unwrap().put_picture_text("Notes/B.md", "h", &[pic], &["text".into()]).unwrap();
    (d, st)
}

fn asked() -> Vec<String> {
    ["A", "B", "C", "D", "E", "F", "G", "dreaming/Dream", "Empty"].iter().map(|n| format!("Notes/{n}.md")).collect()
}

#[test]
fn housekeeping_hm_03() {
    let st = tempfile::tempdir().unwrap();
    assert_eq!(store_model(st.path()).unwrap(), None);
    assert!(tree(st.path()).is_empty(), "no passages.db is made");
    Store::open(st.path()).unwrap();
    assert_eq!(store_model(st.path()).unwrap(), None, "no stamp");
    Store::open(st.path()).unwrap().set_meta("stamp", "m:abc|1800|3").unwrap();
    assert_eq!(store_model(st.path()).unwrap().as_deref(), Some("m:abc"));
    let odd = st.path().join("a state #1 %20?");
    std::fs::create_dir(&odd).unwrap();
    Store::open(&odd).unwrap().set_meta("stamp", "m:x|y|1800|3").unwrap();
    assert_eq!(store_model(&odd).unwrap().as_deref(), Some("m:x|y"), "an odd folder name; the model id before the last two bars");
}

#[test]
fn housekeeping_hm_04() {
    let (d, st) = reader_fixture();
    let mean = note_vectors(d.path(), st.path(), M, &asked(), Shape::Mean).unwrap();
    let first = note_vectors(d.path(), st.path(), M, &asked(), Shape::First).unwrap();
    let close = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
    assert!(close(&mean.vectors["Notes/A.md"], &[0.5, 0.5, 0.0]));
    assert!(close(&first.vectors["Notes/A.md"], &[1.0, 0.0, 0.0]));
    assert!(close(&mean.vectors["Notes/B.md"], &[0.0, 1.0, 0.0]));
    let mut have: Vec<&String> = mean.vectors.keys().collect();
    have.sort();
    assert_eq!(have, ["Notes/A.md", "Notes/B.md"]);
    assert_eq!((mean.incomplete, mean.stale), (3, 1), "C, D and E incomplete; F stale");
}

#[test]
fn housekeeping_hm_05() {
    let (d, st) = reader_fixture();
    let got = note_vectors(d.path(), st.path(), M, &asked(), Shape::Mean).unwrap();
    assert_eq!((got.without_rows, got.outside), (1, 2), "G counted; the derived and the empty note outside");
    assert_eq!(got.coverage(), (2, 7));
    assert!(!got.covered_enough());
}

#[test]
fn housekeeping_hm_06() {
    let (d, st) = reader_fixture();
    let before = tree(st.path());
    store_model(st.path()).unwrap();
    note_vectors(d.path(), st.path(), M, &asked(), Shape::Mean).unwrap();
    let ents = consolidate::gather(&open(&d)).unwrap();
    entity_vectors(d.path(), st.path(), M, &ents, Shape::First).unwrap();
    assert_eq!(tree(st.path()), before);
}

fn entity(name: &str, extra: &str) -> String {
    format!("---\nentity: person\naliases: []\n{extra}---\n\n# {name}\n\nAbout {name}.\n")
}

#[test]
fn housekeeping_hm_07() {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    write_file(d.path(), "Claude/Graph/People/Ann.md", &entity("Ann", ""));
    write_file(d.path(), "Claude/Graph/People/Bo.md", &entity("Bo", ""));
    write_file(d.path(), "Claude/Graph/People/Old.md", &entity("Old", "merged_into: Claude/Graph/People/Ann\n"));
    write_file(d.path(), "Claude/Graph/People/Gone.md", &entity("Gone", "retired: 2026-01-01 10:00\n"));
    for (rel, rows) in [("Ann", vec![Some((M, X)), Some((M, Y))]), ("Bo", vec![Some((M, Y))]), ("Old", vec![Some((M, X))]), ("Gone", vec![Some((M, X))])] {
        seed(d.path(), st.path(), &format!("Claude/Graph/People/{rel}.md"), &rows, None);
    }
    let ents: Vec<Ent> = consolidate::gather(&open(&d)).unwrap();
    assert_eq!(ents.len(), 2, "the stub and the tombstone are not live");
    let first = entity_vectors(d.path(), st.path(), M, &ents, Shape::First).unwrap();
    let mean = entity_vectors(d.path(), st.path(), M, &ents, Shape::Mean).unwrap();
    assert_eq!(first.vectors["Claude/Graph/People/Ann"][0], 1.0);
    assert!((mean.vectors["Claude/Graph/People/Ann"][0] - 0.5).abs() < 1e-6);
    assert!(mean.vectors.contains_key("Claude/Graph/People/Bo"));
    assert_eq!(mean.coverage(), (2, 2));
}

// ---------------------------------------------------------------- phase A acts on nothing

/// "orbit" only → [1,0]; "recipe" only → [0,1]; both or neither → [0.7,0.7] (as tests/organizer.rs).
fn cluster(t: &str) -> Vec<f64> {
    match (t.contains("orbit"), t.contains("recipe")) {
        (true, false) => vec![1.0, 0.0],
        (false, true) => vec![0.0, 1.0],
        _ => vec![0.7, 0.7],
    }
}

fn organizer_vault() -> tempfile::TempDir {
    vault_with(&[
        ("02 - Orbit/Probe Ops.md", "orbit telemetry"),
        ("02 - Orbit/CubeSat.md", "orbit cubesat"),
        ("05 - Kitchen/Levain.md", "recipe starter"),
        ("05 - Kitchen/Stray.md", "orbit stray"),
        ("Loose Orbit Note.md", "orbit transfer"),
        ("Claude/Graph/Organizations/Cedar Cloud.md", "---\nentity: organization\naliases: []\n---\n\n# Cedar Cloud\n\nCloud VM.\n"),
        ("Claude/Graph/Organizations/Cedar Cloud deploy.md", "---\nentity: organization\naliases: []\n---\n\n# Cedar Cloud deploy\n\nCloud VM.\n"),
    ])
}

struct NoMerge;
impl enigma_mcp::extractor::Complete for NoMerge {
    fn complete_json(&self, _: &str) -> enigma_mcp::error::Result<Value> {
        Ok(json!({"merges": [{"type": "organization", "canonical": "Cedar Cloud", "duplicates": ["Cedar Cloud deploy"]}]}))
    }
}

fn files(dir: &Path, leave: &[&str]) -> Files {
    let mut out: Files = walkdir(dir)
        .into_iter()
        .map(|p| (p.strip_prefix(dir).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()))
        .filter(|(rel, _)| !leave.iter().any(|l| rel.starts_with(l)))
        .collect();
    out.sort();
    out
}

#[test]
fn housekeeping_hm_02() {
    let runs: Vec<(Vec<Value>, Files, Files)> = [false, true]
        .into_iter()
        .map(|switched| {
            let (d, st) = (organizer_vault(), tempfile::tempdir().unwrap());
            if switched {
                seed(d.path(), st.path(), "02 - Orbit/CubeSat.md", &[Some((M, X))], None);
                let sw = json!({"organizer_model": "on", "organizer_model_min": "0.5", "organizer_model_id": M,
                    "merge_model": "on", "merge_model_min": "0.5", "merge_model_shape": "first", "merge_model_id": M});
                std::fs::write(st.path().join("switches.json"), sw.to_string()).unwrap();
            }
            let v = open(&d);
            let out = vec![
                enigma_mcp::organizer::run(&v, st.path(), &FnEmb(cluster), false, Some(5), &now()).unwrap(),
                enigma_mcp::organizer::run(&v, st.path(), &FnEmb(cluster), true, Some(5), &now()).unwrap(),
                consolidate::run(&v, st.path(), &NoMerge, true, &FnEmb(|t| vec![t.len() as f64, 1.0]), &now()).unwrap(),
            ];
            (out, files(d.path(), &[]), files(st.path(), &["passages.db", "switches.json"]))
        })
        .collect();
    assert_eq!(runs[0], runs[1]);
    assert!(runs[0].0[1]["moved"].as_array().is_some_and(|m| !m.is_empty()), "the fixture moves a note");
    assert_eq!(runs[0].0[2]["applied"], true, "the fixture applies a merge");
}

// ---------------------------------------------------------------- blocking at any threshold

fn ent(path: &str, ty: &str) -> Ent {
    Ent { name: path.into(), ty: ty.into(), path: path.into(), aliases: vec![], summary: String::new() }
}

#[test]
fn housekeeping_hm_08() {
    use consolidate::*;
    // 24 people on a slow arc, so near ones pass 0.85 and far ones do not; 3 organizations
    let mut ents: Vec<Ent> = (0..24).map(|i| ent(&format!("p{i:02}"), "person")).collect();
    ents.extend((0..3).map(|i| ent(&format!("o{i}"), "organization")));
    let vecs: std::collections::HashMap<String, Vec<f64>> =
        ents.iter().enumerate().map(|(i, e)| (e.path.clone(), vec![(i as f64 * 0.1).cos(), (i as f64 * 0.1).sin()])).collect();
    let today = candidate_pairs(&ents, &ents, &vecs, K_NEIGHBORS);
    assert_eq!(today, candidate_pairs_at(&ents, &ents, &vecs, K_NEIGHBORS, SIM_THRESHOLD));
    assert_eq!(candidate_clusters(&ents, &ents, &vecs), candidate_clusters_at(&ents, &ents, &vecs, SIM_THRESHOLD));
    let comps = components(&today);
    assert!(comps.iter().any(|c| c.len() > MAX_CLUSTER), "the fixture has a component above the cap");
    let cut: Vec<Vec<String>> = comps.iter().flat_map(|c| clusters(&c.windows(2).map(|w| (w[0].clone(), w[1].clone())).collect())).collect();
    assert_eq!(clusters(&today), cut);
    let any = candidate_pairs_at(&ents, &ents, &vecs, K_NEIGHBORS, f64::NEG_INFINITY);
    for e in &ents {
        let mut near: Vec<&Ent> = ents.iter().filter(|o| o.ty == e.ty && o.path != e.path).collect();
        near.sort_by(|a, b| search_cos(&vecs, e, b).total_cmp(&search_cos(&vecs, e, a)).then_with(|| b.path.cmp(&a.path)));
        for o in near.into_iter().take(K_NEIGHBORS) {
            let pair = if e.path < o.path { (e.path.clone(), o.path.clone()) } else { (o.path.clone(), e.path.clone()) };
            assert!(any.contains(&pair));
        }
    }
}

fn search_cos(vecs: &std::collections::HashMap<String, Vec<f64>>, a: &Ent, b: &Ent) -> f64 {
    enigma_mcp::search::cosine(&vecs[&a.path], &vecs[&b.path])
}
