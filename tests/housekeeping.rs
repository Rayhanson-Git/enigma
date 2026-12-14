//! acceptance/housekeeping.yaml
mod common;
use common::bin;
use enigma_mcp::switches::Switches;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

fn switch(state: &Path, args: &[&str]) -> (i32, Value) {
    let o = Command::new(bin()).arg("switch").args(args).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", state).output().unwrap();
    (o.status.code().unwrap_or(-1), serde_json::from_slice(&o.stdout).unwrap_or(Value::Null))
}

const SETTINGS: [&str; 11] = [
    "organizer_model_min",
    "organizer_model_neighbours",
    "organizer_model_shape",
    "organizer_model_k",
    "organizer_model_centred",
    "organizer_model_id",
    "merge_model_min",
    "merge_model_shape",
    "merge_model_k",
    "merge_model_mutual",
    "merge_model_id",
];

#[test]
fn housekeeping_hm_01() {
    let d = tempfile::tempdir().unwrap();
    let sw = Switches::load(d.path());
    assert_eq!((sw.mode("organizer_model"), sw.mode("merge_model")), ("propose", "propose"));
    let printed = switch(d.path(), &[]).1;
    assert_eq!((&printed["organizer_model"], &printed["merge_model"]), (&json!("propose"), &json!("propose")));
    let lite = tempfile::tempdir().unwrap();
    common::lite(lite.path());
    let sw = Switches::load(lite.path());
    assert_eq!((sw.mode("organizer_model"), sw.mode("merge_model")), ("off", "off"), "lite's default");
    let built_in = ["0.70", "3", "first", "5", "yes", "embeddinggemma-2-BF16:68bae29d62fb8c7d", "0.75", "mean", "2", "yes", "embeddinggemma-2-BF16:68bae29d62fb8c7d"];
    for (key, value) in SETTINGS.iter().zip(built_in) {
        assert_eq!(printed[key], value, "{key}");
    }
    assert_eq!(switch(d.path(), &["organizer_model", "propose"]).1["organizer_model"], "propose");
    assert_eq!(switch(d.path(), &["merge_model", "on"]).1["merge_model"], "on");
    let before = std::fs::read(d.path().join("switches.json")).unwrap();
    assert_eq!(switch(d.path(), &["organizer_model", "maybe"]).0, 2);
    assert_eq!(std::fs::read(d.path().join("switches.json")).unwrap(), before);
    assert_eq!(switch(d.path(), &["merge_model_min", "0.9"]).1["merge_model_min"], "0.9");
    assert_eq!(switch(d.path(), &["organizer_model_centred", "yes"]).1["organizer_model_centred"], "yes");
    // a refused command prints nothing, which reads as null too: the exit code and the file tell them apart
    let (code, out) = switch(d.path(), &["merge_model_min", "unset"]);
    assert_eq!((code, &out["merge_model_min"]), (0, &json!("0.75")), "back to its built-in value");
    let file: Value = serde_json::from_slice(&std::fs::read(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(file, json!({"organizer_model": "propose", "merge_model": "on", "organizer_model_centred": "yes"}), "removed, the others kept");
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
    // Windows allows no `?` in a file name
    let odd = st.path().join(if cfg!(windows) { "a state #1 %20" } else { "a state #1 %20?" });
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

// ---------------------------------------------------------------- with the switches off nothing changes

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
    // minimums that would change a result if a job read them with its switch off
    let (organizer_min, merge_min): (f64, f64) = (0.6, 1.0);
    let runs: Vec<(Vec<Value>, Files, Files)> = [false, true]
        .into_iter()
        .map(|switched| {
            let (d, st) = (organizer_vault(), tempfile::tempdir().unwrap());
            common::lite(st.path());
            if switched {
                seed(d.path(), st.path(), "02 - Orbit/CubeSat.md", &[Some((M, X))], None);
                let mut sw = json!({"mode": "lite", "organizer_model": "off", "merge_model": "off"});
                for (k, v) in organizer_set().as_object().unwrap().iter().chain(merge_set().as_object().unwrap()) {
                    sw[k] = v.clone();
                }
                sw["organizer_model_min"] = json!(organizer_min.to_string());
                sw["merge_model_min"] = json!(merge_min.to_string());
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
    assert!(runs[0].0.iter().all(|r| r.get("vectors").is_none()), "no key vectors with the switches off");
    assert!(runs[0].0[1]["moved"].as_array().is_some_and(|m| !m.is_empty()), "the fixture moves a note");
    assert_eq!(runs[0].0[2]["applied"], true, "the fixture applies a merge");
    // the root note's old share and the pair's old cosine lie between today's threshold and the recorded minimum
    let loose = &runs[0].0[0]["proposals"][0];
    let share = loose["share"].as_f64().unwrap();
    assert!(loose["path"] == "Loose Orbit Note.md" && organizer_min <= share && share < enigma_mcp::organizer::VOTE_THRESHOLD, "share {share}");
    let ents = consolidate::gather(&open(&organizer_vault())).unwrap();
    let old = |e: &Ent| vec![consolidate::identity_text(e).len() as f64, 1.0];
    let pair = enigma_mcp::search::cosine(&old(&ents[0]), &old(&ents[1]));
    assert!(consolidate::SIM_THRESHOLD <= pair && pair < merge_min, "cosine {pair}");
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
    // the organizations, then the 24 people in one component, which the cap cuts into three of 8
    let (comps, cut) = (components(&today), clusters(&today));
    let sizes = |g: &[Vec<String>]| g.iter().map(Vec::len).collect::<Vec<_>>();
    assert_eq!((sizes(&comps), sizes(&cut)), (vec![3, 24], vec![3, 8, 8, 8]));
    assert_eq!(cut.concat(), comps.concat(), "the cut keeps every member, in order");
    let mut want = BTreeSet::new();
    for e in &ents {
        let mut near: Vec<&Ent> = ents.iter().filter(|o| o.ty == e.ty && o.path != e.path).collect();
        near.sort_by(|a, b| search_cos(&vecs, e, b).total_cmp(&search_cos(&vecs, e, a)).then_with(|| b.path.cmp(&a.path)));
        for o in near.into_iter().take(K_NEIGHBORS) {
            want.insert(if e.path < o.path { (e.path.clone(), o.path.clone()) } else { (o.path.clone(), e.path.clone()) });
        }
    }
    assert_eq!(candidate_pairs_at(&ents, &ents, &vecs, K_NEIGHBORS, f64::NEG_INFINITY), want, "the nearest lists and no pair more");
    // the threshold itself: p00 and p05 pair only through p00's list
    let edge = ("p00".to_string(), "p05".to_string());
    let c = search_cos(&vecs, &ents[0], &ents[5]);
    assert!(candidate_pairs_at(&ents, &ents, &vecs, K_NEIGHBORS, c).contains(&edge), "a cosine equal to the threshold is kept");
    assert!(!candidate_pairs_at(&ents, &ents, &vecs, K_NEIGHBORS, 0.9).contains(&edge), "a higher threshold drops it");
}

fn search_cos(vecs: &std::collections::HashMap<String, Vec<f64>>, a: &Ent, b: &Ent) -> f64 {
    enigma_mcp::search::cosine(&vecs[&a.path], &vecs[&b.path])
}

// ---------------------------------------------------------------- the bars and the harness

use enigma_mcp::housekeeping_check::*;

fn named(path: &str, ty: &str, aliases: &[&str]) -> Ent {
    Ent { name: path.rsplit('/').next().unwrap().into(), ty: ty.into(), path: path.into(), aliases: aliases.iter().map(|a| a.to_string()).collect(), summary: String::new() }
}

#[test]
fn housekeeping_hm_09() {
    let ents = vec![
        named("P/Ann Lee", "person", &["Annie"]),
        named("P/Annie", "person", &[]),
        named("P/Bo", "person", &["Al"]),
        named("P/Cy", "person", &["al"]),
        named("P/ACDC", "person", &[]),
        named("P/Band", "person", &["AC/DC"]),
        named("P/Zed", "person", &["ann lee"]),
        named("O/Annie Co", "organization", &["Annie"]),
    ];
    // the stub is not live: consolidate::gather leaves it out (HM-07), so it is never given here; Bo and Cy only share an alias
    let want: BTreeSet<(String, String)> =
        [("P/ACDC", "P/Band"), ("P/Ann Lee", "P/Annie"), ("P/Ann Lee", "P/Zed")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    assert_eq!(positives(&ents), want);
}

fn row(agree: usize, right: usize, wrong: usize, few: usize) -> Votes {
    Votes { judged: 30, agree, right, wrong, few, ..Votes::default() }
}

#[test]
fn housekeeping_hm_10() {
    let old = row(8, 6, 2, 0);
    assert_eq!(organizer_verdict(Votes::default(), (100, 100), |_, _| old).met, None, "nothing judged");
    let tiny = Votes { judged: 29, agree: 1, ..Votes::default() };
    assert_eq!(organizer_verdict(tiny, (100, 100), |_, _| tiny).met, None, "29 judged");
    assert_eq!(organizer_verdict(Votes { judged: 30, ..tiny }, (100, 100), |_, _| tiny).met, Some(true), "30 judged");
    // wrong falls with t: 4 at 0.70, 3 at 0.71, 2 from 0.72; right is 6 throughout
    let new = |t: f64, _: usize| row(8, 6, if t < 0.705 { 4 } else if t < 0.715 { 3 } else { 2 }, 0);
    assert_eq!(organizer_verdict(old, (100, 100), new), Verdict { met: Some(true), at: Some(72), min3: false });
    assert_eq!(organizer_verdict(old, (89, 100), new).met, Some(false), "coverage under the floor");
    assert_eq!(organizer_verdict(old, (100, 100), |_, _| row(7, 6, 0, 0)).met, Some(false), "agreement falls");
    assert_eq!(organizer_verdict(old, (100, 100), |_, _| row(8, 5, 0, 0)).met, Some(false), "10 × 5 < 9 × 6");
    // a few-neighbour vote at every t: judged with the minimum of 3, which here passes
    let few = |_: f64, min: usize| if min == 3 { row(8, 6, 1, 0) } else { row(8, 6, 1, 1) };
    assert_eq!(organizer_verdict(old, (100, 100), few), Verdict { met: Some(true), at: Some(70), min3: true });
}

fn blk(found: usize, batches: usize, over_cap: usize) -> Blocking {
    Blocking { found, batches, over_cap, ..Blocking::default() }
}

#[test]
fn housekeeping_hm_11() {
    use enigma_mcp::housekeeping::Shape;
    let old = blk(10, 4, 1);
    // found falls with the threshold: 20 up to 0.80, 18 up to 0.90, then 5
    let rows = |batches: usize, over: usize| -> Vec<(u32, Blocking)> {
        (50..=99).map(|h| (h, blk(if h <= 80 { 20 } else if h <= 90 { 18 } else { 5 }, batches, over))).collect()
    };
    assert_eq!(shape_threshold(old, 30, &rows(6, 1)), Some(90));
    assert_eq!(entity_verdict(29, (100, 100), old, &[(Shape::First, rows(6, 1))]).0.met, None, "29 positives");
    assert_eq!(entity_verdict(30, (100, 100), old, &[(Shape::First, rows(7, 1))]).0.met, Some(false), "2 × 7 > 3 × 4");
    assert_eq!(entity_verdict(30, (100, 100), old, &[(Shape::First, rows(6, 2))]).0.met, Some(false), "over cap 2 > 1");
    assert_eq!(entity_verdict(30, (89, 100), old, &[(Shape::First, rows(6, 1))]).0.met, Some(false), "coverage");
    let (v, shape) = entity_verdict(30, (100, 100), old, &[(Shape::First, rows(6, 1)), (Shape::Mean, rows(5, 1))]);
    assert_eq!((v.met, v.at, shape), (Some(true), Some(90), Some(Shape::Mean)), "fewer batches wins");
    assert_eq!(entity_verdict(30, (100, 100), old, &[(Shape::First, rows(6, 1)), (Shape::Mean, rows(6, 1))]).1, Some(Shape::First), "a tie goes to first");
    // the nearest lists give candidate_pairs_at at every threshold
    let mut ents: Vec<Ent> = (0..24).map(|i| ent(&format!("p{i:02}"), "person")).collect();
    ents.extend((0..3).map(|i| ent(&format!("o{i}"), "organization")));
    let vecs: std::collections::HashMap<String, Vec<f64>> =
        ents.iter().enumerate().map(|(i, e)| (e.path.clone(), vec![(i as f64 * 0.1).cos(), (i as f64 * 0.1).sin()])).collect();
    let near = nearest(&ents, &vecs);
    for t in [0.5, 0.85, 0.95, 0.999] {
        let from_lists: BTreeSet<(String, String)> = near.iter().filter(|(c, _)| *c >= t).map(|(_, p)| p.clone()).collect();
        assert_eq!(from_lists, consolidate::candidate_pairs_at(&ents, &ents, &vecs, consolidate::K_NEIGHBORS, t), "t = {t}");
    }
}

/// HM-12's words: every name, folder and word of a text in the fixture, none of which a line may hold.
const SECRET: [&str; 10] = ["Zephyrfold", "Quillmarsh", "Brambleton", "Vexcalibre", "Orrinwood", "Thistlecomb", "Marrowgate", "Pellucida", "Ashgrove", "Dunmerrow"];

fn secret_vault() -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    let notes = [
        ("Zephyrfold/Quillmarsh.md", "# Quillmarsh\n\nBrambleton orbit.\n"),
        ("Zephyrfold/Vexcalibre.md", "# Vexcalibre\n\nBrambleton orbit again.\n"),
        ("Orrinwood/Thistlecomb.md", "# Thistlecomb\n\nMarrowgate recipe.\n"),
        ("Orrinwood/Pellucida.md", "# Pellucida\n\nMarrowgate recipe again.\n"),
        ("Claude/Graph/People/Ashgrove.md", "---\nentity: person\naliases: [Dunmerrow]\n---\n\n# Ashgrove\n\nBrambleton.\n"),
        ("Claude/Graph/People/Dunmerrow.md", "---\nentity: person\naliases: []\n---\n\n# Dunmerrow\n\nBrambleton.\n"),
    ];
    for (rel, text) in notes {
        write_file(d.path(), rel, text);
        seed(d.path(), st.path(), rel, &[Some((M, if text.contains("orbit") { X } else { Y }))], None);
    }
    (d, st)
}

#[test]
fn housekeeping_hm_12() {
    let (d, st) = secret_vault();
    let (vault_before, state_before) = (tree(d.path()), tree(st.path()));
    let v = open(&d);
    let mut lines = check_notes(&v, st.path(), &FnEmb(cluster));
    lines.extend(check_entities(&v, st.path(), &FnEmb(cluster)));
    assert!(lines.iter().any(|l| l.starts_with("store model: m:abc")));
    assert!(lines.iter().any(|l| l == "common set: 4 filed notes, 4 candidates judged"));
    assert!(lines.iter().any(|l| l == "common set: 2 entities, 1 positive pairs"));
    for l in &lines {
        for word in SECRET {
            assert!(!l.contains(word), "a line names {word}: {l}");
        }
        assert!(!l.contains('/') && !l.contains(".md"), "a line holds a path: {l}");
    }
    assert_eq!((tree(d.path()), tree(st.path())), (vault_before, state_before));
    // no store: every verdict is not measured
    let empty = tempfile::tempdir().unwrap();
    let mut lines = check_notes(&v, empty.path(), &FnEmb(cluster));
    lines.extend(check_entities(&v, empty.path(), &FnEmb(cluster)));
    assert_eq!(lines.iter().filter(|l| l.starts_with("verdict: not measured")).count(), 2);
    assert!(tree(empty.path()).is_empty());
}

/// A copy of the state folder taken while a writer held the store, its last note still in the -wal.
fn copy_beside_a_writer(d: &Path, st: &Path) -> tempfile::TempDir {
    let held = Store::open(st).unwrap();
    seed(d, st, "Notes/G.md", &[Some((M, X))], None);
    let copy = tempfile::tempdir().unwrap();
    common::copy_dir(st, copy.path());
    drop(held);
    assert!(copy.path().join("passages.db-wal").is_file());
    copy
}

#[test]
fn housekeeping_hm_06_beside_a_writer() {
    let (d, st) = reader_fixture();
    let copy = copy_beside_a_writer(d.path(), st.path());
    let got = note_vectors(d.path(), copy.path(), M, &asked(), Shape::Mean).unwrap();
    assert!(got.vectors.contains_key("Notes/G.md"), "the last row, still in the -wal, is read");
}

#[cfg(unix)]
#[test]
fn housekeeping_hm_06_a_writer_comes_during_the_read() {
    let (d, st) = reader_fixture();
    let (db, wal) = (st.path().join("passages.db"), st.path().join("passages.db-wal"));
    assert!(!wal.exists(), "a closed store: the reader opens it immutable");
    // Notes/A.md becomes a named pipe: the reader stops at A's hash, between A's rows and B's, until the pipe is written
    let a = d.path().join("Notes/A.md");
    let bytes = std::fs::read(&a).unwrap();
    std::fs::remove_file(&a).unwrap();
    assert!(Command::new("mkfifo").arg(&a).status().unwrap().success());
    let (root, state) = (d.path().to_path_buf(), st.path().to_path_buf());
    let reader = std::thread::spawn(move || note_vectors(&root, &state, M, &asked(), Shape::Mean));
    // the pipe opens for writing once the reader has opened it; a reader that never comes fails the test, not hangs it
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(std::fs::OpenOptions::new().write(true).open(&a)));
    let mut pipe = rx.recv_timeout(std::time::Duration::from_secs(30)).expect("the reader reaches A's hash").unwrap();
    let before = std::fs::metadata(&db).unwrap().len();
    // a writer comes and goes. Only meta pages change, so the rows still read whole, and the file grows, so no clock is needed
    Store::open(st.path()).unwrap().set_meta("probe", &"x".repeat(20_000)).unwrap();
    assert!(!wal.exists() && std::fs::metadata(&db).unwrap().len() > before, "the writer's close wrote into passages.db");
    std::io::Write::write_all(&mut pipe, &bytes).unwrap();
    drop(pipe);
    let got = reader.join().unwrap();
    assert!(got.as_ref().is_err_and(|e| e.starts_with("the passage store cannot be read")), "a read the store changed under is void: {got:?}");
}

#[test]
fn housekeeping_hm_12_beside_a_writer() {
    let (d, st) = secret_vault();
    write_file(d.path(), "Notes/G.md", "# G\n\nWords about G.\n");
    let copy = copy_beside_a_writer(d.path(), st.path());
    let before = tree(copy.path());
    let lines = check_notes(&open(&d), copy.path(), &FnEmb(cluster));
    assert!(lines.iter().any(|l| l.starts_with("filed notes: 5; new space: 5 of 5 counted")), "the row in the -wal is counted");
    assert_eq!(tree(copy.path()), before);
}

/// HM-12 in a staged build whose marker lists the state folders: run as a child from a stage copy of this binary.
#[test]
fn housekeeping_hm_12_live_state() {
    if let (Ok(vault), Ok(states)) = (std::env::var("HK_VAULT"), std::env::var("HK_STATES")) {
        let v = enigma_mcp::vault::Vault::open(Path::new(&vault)).unwrap();
        // the temporary folder is this child's alone: a copy made in it, even one removed again, changes its time
        let tmp = std::env::temp_dir();
        let touched = || (std::fs::metadata(&tmp).unwrap().modified().unwrap(), std::fs::read_dir(&tmp).unwrap().count());
        for st in states.split('\n').map(Path::new) {
            let before = (tree(st), touched());
            assert_eq!(check_notes(&v, st, &FnEmb(cluster)), ["the state folder is refused as a live path"]);
            assert_eq!(check_entities(&v, st, &FnEmb(cluster)), ["the state folder is refused as a live path"]);
            assert_eq!((tree(st), touched()), before, "nothing is written, nothing is copied");
        }
        return;
    }
    // made first, so its time is older than anything the child does
    let tmp = tempfile::tempdir().unwrap();
    let (d, st) = secret_vault();
    write_file(d.path(), "Notes/G.md", "# G\n\nWords about G.\n");
    let wal = copy_beside_a_writer(d.path(), st.path());
    let states = [st.path().canonicalize().unwrap(), wal.path().canonicalize().unwrap()];
    let stage = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(stage.path().join("bin")).unwrap();
    let exe = stage.path().join("bin/housekeeping");
    // copied by a child process, so no fork of another test thread holds it open ("Text file busy" on Linux)
    #[cfg(unix)]
    common::install_program(&std::env::current_exe().unwrap(), &exe);
    #[cfg(not(unix))]
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    std::fs::write(stage.path().join(".enigma-staged"), states.iter().map(|p| format!("{}\n", p.display())).collect::<String>()).unwrap();
    let joined = states.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
    let temp = ["TMPDIR", "TMP", "TEMP"].map(|k| (k, tmp.path()));
    let out = Command::new(&exe).args(["housekeeping_hm_12_live_state", "--exact", "--nocapture"]).env("HK_VAULT", d.path()).env("HK_STATES", joined).envs(temp).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains("1 passed"), "{text}{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn housekeeping_hm_13() {
    // cast: own folder, another folder, no neighbour above cosine 0
    let vecs: std::collections::HashMap<String, Vec<f64>> =
        [("A/a1", [1.0, 0.0]), ("A/a2", [1.0, 0.0]), ("B/b1", [0.0, 1.0]), ("B/b2", [1.0, 0.0])].iter().map(|(p, v)| (p.to_string(), v.to_vec())).collect();
    let labelled: Vec<String> = ["A/a1", "A/a2", "B/b1"].iter().map(|p| p.to_string()).collect();
    let cands: Vec<String> = ["A/a1", "B/b1", "B/b2"].iter().map(|p| p.to_string()).collect();
    assert_eq!(cast(&cands, &labelled, &vecs), [(Some(true), 1.0, 1), (None, 0.0, 0), (Some(false), 1.0, 2)]);
    // votes: a share exactly at T is confident; a vote on fewer than the minimum has no winner
    let casts: [Cast; 7] = [(Some(true), 0.70, 5), (Some(false), 0.80, 2), (None, 0.0, 0), (Some(false), 0.50, 4), (Some(true), 0.60, 3), (Some(true), 0.90, 1), (Some(false), 0.40, 2)];
    let v = |agree, right, wrong, low, none, few| Votes { judged: 7, agree, right, wrong, low, none, few };
    assert_eq!(votes(&casts, 0.70, 0), v(3, 2, 1, 2, 1, 2));
    assert_eq!(votes(&casts, 0.70, FEW), v(2, 1, 0, 1, 4, 0));
    assert_eq!(votes(&casts, 0.71, 0), v(3, 1, 1, 2, 1, 2));
    // blocking: a chain of 45 above the cap, a pair at 0.8, a pair at 0.5
    let names: Vec<String> = (0..45).map(|i| format!("p{i:02}")).chain(["q0", "q1", "r0", "r1"].map(String::from)).collect();
    let ents: Vec<Ent> = names.iter().map(|n| ent(n, "person")).collect();
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let mut near: Vec<(f64, (String, String))> = (0..44).map(|i| (0.9, pair(&names[i], &names[i + 1]))).collect();
    near.extend([(0.9, pair("p00", "p01")), (0.8, pair("q0", "q1")), (0.5, pair("r0", "r1"))]);
    let pos: BTreeSet<(String, String)> = [pair("p00", "p01"), pair("q0", "q1"), pair("r0", "r1"), pair("s0", "s1")].into();
    let b = |pairs, clusters, batches, found| Blocking { pairs, clusters, over_cap: 1, batches, found };
    assert_eq!(blocking(&ents, &near, 0.85, &pos), b(44, 5, 2, 1));
    assert_eq!(blocking(&ents, &near, 0.80, &pos), b(45, 6, 2, 2));
    assert_eq!(blocking(&ents, &near, f64::NEG_INFINITY, &pos), b(46, 7, 2, 3));
}

/// HM-12: copies left by an interrupted run are swept; a running one's and a link are kept.
#[cfg(unix)]
#[test]
fn housekeeping_hm_12_leftovers() {
    let mut ended = Command::new("true").spawn().unwrap();
    let dead = ended.id();
    ended.wait().unwrap();
    let tmp = std::env::temp_dir();
    let [gone, kept, link] = [format!("{dead}-1"), format!("{}-1", std::process::id()), format!("{dead}-2")].map(|s| tmp.join(format!("enigma-housekeeping-{s}")));
    for dir in [&gone, &kept] {
        write_file(dir, "passages.db", "copy");
    }
    let target = tempfile::tempdir().unwrap();
    write_file(target.path(), "passages.db", "elsewhere");
    std::os::unix::fs::symlink(target.path(), &link).unwrap();
    let (d, st) = secret_vault();
    check_notes(&open(&d), st.path(), &FnEmb(cluster));
    let left = (gone.exists(), kept.exists(), link.symlink_metadata().is_ok() && target.path().join("passages.db").exists());
    let _ = (std::fs::remove_dir_all(&gone), std::fs::remove_dir_all(&kept), std::fs::remove_file(&link));
    assert_eq!(left, (false, true, true), "the ended run's copy is removed; the running one's and the link's target stay");
}

// ---------------------------------------------------------------- the experiment modes (measuring only)

use enigma_mcp::housekeeping_explore::{self as hx, Method, NoteShape};

/// Every line of an experiment holds counts and fixed words only.
fn plain_lines(lines: &[String], words: &[&str]) {
    for l in lines {
        for word in words {
            assert!(!l.contains(word), "a line names {word}: {l}");
        }
        assert!(!l.contains('/') && !l.contains(".md"), "a line holds a path: {l}");
    }
}

fn line_with<'a>(lines: &'a [String], start: &str) -> &'a str {
    lines.iter().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("no line starts with {start}: {lines:#?}"))
}

const XS: &[f32] = &[1.0, 0.0, 0.0];
const YS: &[f32] = &[0.0, 1.0, 0.0];

/// 50 filed notes in each of two folders, three passages each; every 4th note's first passage points at the other
/// folder; with `traitors`, three notes of each folder have every passage pointing at the other folder.
fn explore_vault(traitors: bool) -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    for (folder, word, own, other) in [("Zephyrfold", "orbit", XS, YS), ("Orrinwood", "recipe", YS, XS)] {
        for i in 0..50 {
            let rel = format!("{folder}/Pellucida {word} {i}.md");
            write_file(d.path(), &rel, &format!("# Pellucida {i}\n\nMarrowgate {word} {i}.\n"));
            let rows: Vec<Vector> = if traitors && i < 3 {
                vec![Some((M, other)); 3]
            } else if i % 4 == 0 {
                vec![Some((M, other)), Some((M, own)), Some((M, own))]
            } else {
                vec![Some((M, own)); 3]
            };
            seed(d.path(), st.path(), &rel, &rows, None);
        }
    }
    (d, st)
}

const EXPLORE_WORDS: [&str; 6] = ["Zephyrfold", "Orrinwood", "Pellucida", "Marrowgate", "orbit", "recipe"];

#[test]
fn housekeeping_hm_14() {
    for traitors in [false, true] {
        let (d, st) = explore_vault(traitors);
        let (vault_before, state_before) = (tree(d.path()), tree(st.path()));
        let v = open(&d);
        let lines = hx::explore_notes(&v, st.path(), &FnEmb(cluster));
        plain_lines(&lines, &EXPLORE_WORDS);
        assert_eq!((tree(d.path()), tree(st.path())), (vault_before, state_before), "nothing is written");
        assert_eq!(line_with(&lines, "common set:"), "common set: 100 filed notes, 100 candidates judged, 42 in the calibration half, 58 in the report half");
        assert_eq!(line_with(&lines, "methods:").split(';').next(), Some("methods: 60"));
        assert_eq!(lines.iter().filter(|l| l.starts_with("calibration half: ") && !l.starts_with("calibration half: best") && l.contains(" at 0.")).count(), 60 * 26 + 1, "every method at every threshold, and old");
        assert_eq!(line_with(&lines, "calibration half: old at 0.70"), "calibration half: old at 0.70: agree 42, confident right 42, confident wrong 0, low 0, none 0, confident on fewer than 3 neighbours 0");
        assert_eq!(line_with(&lines, "report half: old at 0.70"), "report half: old at 0.70: agree 58, confident right 58, confident wrong 0, low 0, none 0, confident on fewer than 3 neighbours 0");
        if !traitors {
            // the first passage misleads every 4th note; the mean does not
            assert_eq!(
                line_with(&lines, "calibration half: first passage, K 10, raw scores, folders plain at 0.70:"),
                "calibration half: first passage, K 10, raw scores, folders plain at 0.70: agree 19, confident right 19, confident wrong 23, low 0, none 0, confident on fewer than 3 neighbours 0"
            );
            assert_eq!(line_with(&lines, "calibration half: first passage, K 10, raw scores, folders plain:"), "calibration half: first passage, K 10, raw scores, folders plain: meets the bars at no threshold");
            assert_eq!(line_with(&lines, "calibration half: mean, K 10, raw scores, folders plain:"), "calibration half: mean, K 10, raw scores, folders plain: meets the bars from 0.70");
            assert_eq!(line_with(&lines, "calibration half: best"), "calibration half: best mean, K 5, raw scores, folders plain at 0.70; it meets every organizer bar");
            assert_eq!(
                line_with(&lines, "report half: mean"),
                "report half: mean, K 5, raw scores, folders plain at 0.70: agree 58, confident right 58, confident wrong 0, low 0, none 0, confident on fewer than 3 neighbours 0"
            );
            assert_eq!(line_with(&lines, "report half: the organizer bars"), "report half: the organizer bars are met");
        } else {
            assert!(lines.iter().all(|l| !l.ends_with("meets the bars from 0.70")), "a traitor note is confidently wrong in every method");
            assert_eq!(line_with(&lines, "no method meets"), "no method meets the bars on the calibration half; best mean, K 10, raw scores, folders plain at 0.70");
            assert_eq!(line_with(&lines, "report half: the organizer bars"), "report half: the organizer bars are not met");
        }
    }
}

#[test]
fn housekeeping_hm_14_today() {
    // the mean, K 10, raw, plain method casts exactly today's vote of `check_notes`
    let (d, st) = explore_vault(false);
    let v = open(&d);
    let labelled = enigma_mcp::organizer::organized(&v, &enigma_mcp::organizer::taxonomy(&v).unwrap()).unwrap();
    let (new, rows) = enigma_mcp::housekeeping::note_rows(d.path(), st.path(), M, &labelled).unwrap();
    assert_eq!(rows.len(), 100);
    let today = Method { shape: NoteShape::Mean, k: 10, centred: false, weighted: false };
    let grid = Method::grid();
    let at = grid.iter().position(|m| *m == today).unwrap();
    let casts = hx::cast_grid(&labelled, &labelled, &rows, &new.vectors, &grid);
    assert_eq!(casts[at], cast(&labelled, &labelled, &new.vectors));
}

#[test]
fn housekeeping_hm_14_multi() {
    // each passage of the candidate votes with the filed notes' best passage against it; the tallies are summed
    let labelled: Vec<String> = ["A/a", "A/c", "B/b"].iter().map(|p| p.to_string()).collect();
    let rows: enigma_mcp::housekeeping::Rows =
        [("A/a", vec![vec![0.8, 0.6]]), ("A/c", vec![vec![1.0, 0.0], vec![0.6, 0.8]]), ("B/b", vec![vec![0.0, 1.0], vec![1.0, 0.1]])].into_iter().map(|(p, r)| (p.to_string(), r)).collect();
    let means: std::collections::HashMap<String, Vec<f64>> = labelled.iter().map(|p| (p.clone(), vec![1.0, 0.0])).collect();
    let grid = Method::grid();
    let casts = hx::cast_grid(&labelled[1..2], &labelled, &rows, &means, &grid);
    let at = |centred| grid.iter().position(|m| *m == Method { shape: NoteShape::Multi, k: 10, centred, weighted: false }).unwrap();
    // passage 1: a 0.8, b 0.995 (its second passage); passage 2: a 0.96, b 0.8 (its first)
    let b2 = 1.0 / 1.01f64.sqrt();
    let raw = casts[at(false)][0];
    assert_eq!((raw.0, raw.2), (Some(false), 2), "B has 0.995 + 0.8 against A's 0.8 + 0.96");
    assert!((raw.1 - (b2 + 0.8) / (b2 + 0.8 + 0.8 + 0.96)).abs() < 1e-6, "{raw:?}");
    // centred per passage: passage 1 keeps only b, passage 2 only a
    let centred = casts[at(true)][0];
    let (pb, pa) = (b2 - (0.8 + b2) / 2.0, 0.96 - (0.96 + 0.8) / 2.0);
    assert_eq!((centred.0, centred.2), (Some(false), 2));
    assert!((centred.1 - pb / (pb + pa)).abs() < 1e-6, "{centred:?}");
}

#[test]
fn housekeeping_hm_14_vote_and_pick() {
    let scores = [(0, 0.9), (1, 0.8), (2, 0.7), (3, 0.1)];
    let folder_of = ["A", "B", "B", "A"];
    let sizes: std::collections::HashMap<&str, usize> = [("A", 2), ("B", 2)].into();
    let m = |k, centred, weighted| Method { shape: NoteShape::Mean, k, centred, weighted };
    let close = |got: Cast, want: (Option<bool>, f64, usize)| got.0 == want.0 && (got.1 - want.1).abs() < 1e-9 && got.2 == want.2;
    assert!(close(hx::vote(&[scores.to_vec()], &folder_of, &sizes, "A", m(10, false, false)), (Some(false), 1.5 / 2.5, 4)), "today's sum per folder");
    assert!(close(hx::vote(&[scores.to_vec()], &folder_of, &sizes, "A", m(10, true, false)), (Some(true), 0.275 / 0.525, 3)), "centred on the mean 0.625; the last falls under 0");
    assert!(close(hx::vote(&[scores.to_vec()], &folder_of, &sizes, "A", m(10, false, true)), (Some(true), 1.0 / 1.75, 4)), "B weighs a half; A, without the candidate, 1");
    assert!(close(hx::vote(&[scores.to_vec()], &folder_of, &sizes, "A", m(2, false, false)), (Some(true), 0.9 / 1.7, 2)), "K 2");
    let row = |agree, right, wrong| Votes { judged: 30, agree, right, wrong, ..Votes::default() };
    let old = row(8, 6, 2);
    let rows = vec![
        vec![(70, row(9, 6, 3), false), (71, row(9, 6, 2), false)],
        vec![(70, row(9, 7, 2), false), (72, row(9, 7, 2), false)],
        vec![(70, row(10, 5, 0), false)],
        vec![(70, row(9, 7, 2), true)],
    ];
    let p = hx::pick_note_method(old, true, &rows).unwrap();
    assert_eq!((p.method, p.at, p.min3, p.meets), (1, 70, false, true), "meets, then right, then the lowest threshold; a tie keeps the earlier");
    let p = hx::pick_note_method(old, false, &rows).unwrap();
    assert_eq!((p.method, p.at, p.meets), (2, 70, false), "nothing meets under the coverage floor: the highest agree");
    assert!(!hx::pick_note_method(Votes { judged: 29, ..old }, true, &rows).unwrap().meets, "29 judged");
}

/// `n` pairs of people: one named with the other's name as alias. With `split`, the new space parts every pair.
fn pair_vault(n: usize, split: bool) -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    let one_hot = |i: usize| -> Vec<f32> { (0..2 * n).map(|j| if j == i { 1.0 } else { 0.0 }).collect() };
    for i in 0..n {
        for (name, alias, at) in [(format!("Quillmarsh {i}"), format!("[Brambleton {i}]"), i), (format!("Brambleton {i}"), "[]".to_string(), if split { n + i } else { i })] {
            let rel = format!("Claude/Graph/People/{name}.md");
            write_file(d.path(), &rel, &format!("---\nentity: person\naliases: {alias}\n---\n\n# {name}\n\nDunmerrow.\n"));
            seed(d.path(), st.path(), &rel, &[Some((M, &one_hot(at)))], None);
        }
    }
    (d, st)
}

/// The old model: the first number of the identity text, one-hot.
fn numbered(t: &str) -> Vec<f64> {
    let i: usize = t.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()).and_then(|s| s.parse().ok()).unwrap_or(0);
    (0..200).map(|j| if j == i { 1.0 } else { 0.0 }).collect()
}

#[test]
fn housekeeping_hm_15() {
    for split in [false, true] {
        let (d, st) = pair_vault(70, split);
        let (vault_before, state_before) = (tree(d.path()), tree(st.path()));
        let lines = hx::explore_entities(&open(&d), st.path(), &FnEmb(numbered));
        plain_lines(&lines, &["Quillmarsh", "Brambleton", "Dunmerrow", "People"]);
        assert_eq!((tree(d.path()), tree(st.path())), (vault_before, state_before), "nothing is written");
        assert_eq!(line_with(&lines, "common set:"), "common set: 140 entities, 70 positive pairs, 36 in the calibration half, 34 in the report half");
        assert_eq!(lines.iter().filter(|l| l.starts_with("calibration half: new ")).count(), 176, "every rule");
        assert_eq!(
            line_with(&lines, "calibration half: old at 0.85"),
            "calibration half: old at 0.85: pairs 70, clusters 70, components above 10 0, batches 4, positives found 36 of 36, within reach 36 of 36"
        );
        if !split {
            assert_eq!(line_with(&lines, "calibration half: best"), "calibration half: best new first, top 1, no minimum; it meets every entity bar");
            assert_eq!(
                line_with(&lines, "report half: new first"),
                "report half: new first, top 1, no minimum: pairs 70, clusters 70, components above 10 0, batches 4, positives found 34 of 34, within reach 34 of 34"
            );
            assert_eq!(line_with(&lines, "report half: the entity bars"), "report half: the entity bars are met");
        } else {
            assert_eq!(line_with(&lines, "no rule meets"), "no rule meets the bars on the calibration half; best new first, top 2, no minimum");
            assert_eq!(line_with(&lines, "report half: the entity bars"), "report half: the entity bars are not met");
        }
    }
}

#[test]
fn housekeeping_hm_15_rules_and_pick() {
    // top 5 with no minimum, not mutual, is exactly the nearest lists of 07 §2.3
    let mut ents: Vec<Ent> = (0..24).map(|i| ent(&format!("p{i:02}"), "person")).collect();
    ents.extend((0..3).map(|i| ent(&format!("o{i}"), "organization")));
    let vecs: std::collections::HashMap<String, Vec<f64>> =
        ents.iter().enumerate().map(|(i, e)| (e.path.clone(), vec![(i as f64 * 0.1).cos(), (i as f64 * 0.1).sin()])).collect();
    let lists = hx::ranked(&ents, &vecs);
    let near: BTreeSet<(String, String)> = nearest(&ents, &vecs).into_iter().map(|(_, p)| p).collect();
    assert_eq!(hx::rule_pairs(&lists, 5, None, false), near);
    let at = |t: f64| nearest(&ents, &vecs).into_iter().filter(|(c, _)| *c >= t).map(|(_, p)| p).collect::<BTreeSet<_>>();
    assert_eq!(hx::rule_pairs(&lists, 5, Some(95), false), at(0.95));
    // on the arc each inner person's two nearest are its neighbours: top 1 mutual keeps only pairs that choose each other
    let mutual = hx::rule_pairs(&lists, 1, None, true);
    assert!(mutual.iter().all(|(a, b)| lists[a.as_str()][0].1 == b && lists[b.as_str()][0].1 == a));
    assert!(mutual.len() <= hx::rule_pairs(&lists, 1, None, false).len());
    let old = blk(10, 4, 1);
    let rows = [blk(20, 6, 1), blk(20, 5, 1), blk(25, 7, 1), blk(20, 5, 1)];
    assert_eq!(hx::pick_rule(30, true, old, &rows), Some(hx::RulePick { rule: 1, meets: true }), "meets, then found, then fewer batches; a tie keeps the earlier");
    assert_eq!(hx::pick_rule(29, true, old, &rows), Some(hx::RulePick { rule: 2, meets: false }), "29 positives: nothing meets, the most found");
    assert_eq!(hx::half("a"), usize::from(enigma_mcp::store::sha256_hex(b"a").as_bytes()[0]) % 2);
}

// ---------------------------------------------------------------- phase B: the settings as a job reads them

use enigma_mcp::housekeeping_jobs::{MergeSettings, OrganizerSettings, merge_settings, organizer_settings, usable};

fn organizer_set() -> Value {
    json!({"organizer_model_min": "0.8", "organizer_model_neighbours": "3", "organizer_model_shape": "first",
        "organizer_model_k": "5", "organizer_model_centred": "yes", "organizer_model_id": M})
}

fn merge_set() -> Value {
    json!({"merge_model_min": "0.9", "merge_model_shape": "mean", "merge_model_k": "2", "merge_model_mutual": "yes", "merge_model_id": M})
}

fn loaded(sw: &Value) -> Switches {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("switches.json"), sw.to_string()).unwrap();
    Switches::load(d.path())
}

fn without(sw: &Value, key: &str) -> Value {
    let mut sw = sw.clone();
    sw.as_object_mut().unwrap().remove(key);
    sw
}

fn with(sw: &Value, key: &str, value: &str) -> Value {
    let mut sw = sw.clone();
    sw[key] = json!(value);
    sw
}

#[test]
fn housekeeping_hm_16() {
    let o = organizer_settings(&loaded(&organizer_set())).unwrap();
    assert_eq!(o, OrganizerSettings { min: 0.8, neighbours: 3, shape: Shape::First, k: 5, centred: true, id: M.into() });
    let m = merge_settings(&loaded(&merge_set())).unwrap();
    assert_eq!(m, MergeSettings { min: 0.9, shape: Shape::Mean, k: 2, mutual: true, id: M.into() });
    let missing = |key: &str| format!("{key} is missing or unreadable");
    // a setting not recorded has its built-in value (22 §1)
    let id = "embeddinggemma-2-BF16:68bae29d62fb8c7d".to_string();
    assert_eq!(organizer_settings(&loaded(&without(&organizer_set(), "organizer_model_min"))).unwrap().min, 0.7);
    assert_eq!(merge_settings(&loaded(&without(&merge_set(), "merge_model_id"))).unwrap().id, id);
    assert_eq!(organizer_settings(&loaded(&json!({}))), Ok(OrganizerSettings { min: 0.7, neighbours: 3, shape: Shape::First, k: 5, centred: true, id: id.clone() }));
    assert_eq!(merge_settings(&loaded(&json!({}))), Ok(MergeSettings { min: 0.75, shape: Shape::Mean, k: 2, mutual: true, id }));
    let unreadable = json!({"organizer_model_min": "x", "organizer_model_k": "x"});
    assert_eq!(organizer_settings(&loaded(&unreadable)), Err(missing("organizer_model_min")), "the first in the order of 34 §5");
    // 34 §5: a value the switch file does not allow (here a JSON number) is not read: the built-in value, with a problem line
    let mut typed = organizer_set();
    typed["organizer_model_min"] = json!(0.9);
    let number = loaded(&typed);
    assert_eq!(organizer_settings(&number).unwrap().min, 0.7);
    assert_eq!(number.problems, ["switch organizer_model_min: 0.9 is not allowed; it stays at its default"]);
    for (key, bad) in [
        ("organizer_model_min", "0"),
        ("organizer_model_min", "1.5"),
        ("organizer_model_min", "NaN"),
        ("organizer_model_min", "most"),
        ("organizer_model_neighbours", "2"),
        ("organizer_model_shape", "median"),
        ("organizer_model_k", "0"),
        ("organizer_model_k", "five"),
        ("organizer_model_centred", "maybe"),
    ] {
        assert_eq!(organizer_settings(&loaded(&with(&organizer_set(), key, bad))), Err(missing(key)), "{key} {bad}");
    }
    for (key, bad) in [("merge_model_min", "0"), ("merge_model_k", "6"), ("merge_model_shape", "median"), ("merge_model_mutual", "maybe")] {
        assert_eq!(merge_settings(&loaded(&with(&merge_set(), key, bad))), Err(missing(key)), "{key} {bad}");
    }
    assert_eq!(organizer_settings(&loaded(&with(&organizer_set(), "organizer_model_min", "1"))).unwrap().min, 1.0);
    // the store
    let st = tempfile::tempdir().unwrap();
    assert_eq!(usable(st.path(), Ok(M)), Err("no passage store".into()));
    assert!(tree(st.path()).is_empty(), "no passages.db is made");
    Store::open(st.path()).unwrap().set_meta("stamp", &format!("{M}|1800|3")).unwrap();
    assert_eq!(usable(st.path(), Ok(M)), Err("the passage store holds no vector".into()));
    let st = tempfile::tempdir().unwrap();
    Store::open(st.path()).unwrap().put_vector("h", M, X).unwrap();
    assert_eq!(usable(st.path(), Ok(M)), Err("the passage store has no model stamp".into()));
    Store::open(st.path()).unwrap().set_meta("stamp", &format!("{M}|1800|3")).unwrap();
    assert_eq!(usable(st.path(), Ok(M)), Ok(M.to_string()));
    assert_eq!(usable(st.path(), Ok("m:other")), Err("the settings were measured on another model".into()));
    assert_eq!(usable(st.path(), Err(missing("merge_model_k"))), Err(missing("merge_model_k")), "the store's reasons come first, then the settings'");
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join(enigma_mcp::store::FILE), "not a database").unwrap();
    let before = tree(st.path());
    assert_eq!(usable(st.path(), Ok(M)), Err("the passage store cannot be read".into()));
    assert_eq!(usable(st.path(), Err(missing("merge_model_k"))), Err("the passage store cannot be read".into()), "ahead of a setting");
    assert_eq!(tree(st.path()), before, "an unreadable store is left as it was");
}

// ---------------------------------------------------------------- phase B: the organizer in the new space

/// The small model's stand-in: counts its calls and fails on every one.
#[derive(Default)]
struct NeverAsk(std::sync::atomic::AtomicUsize);

impl enigma_mcp::embed::Embedder for NeverAsk {
    fn embed(&self, _: &[&str]) -> enigma_mcp::error::Result<Vec<Vec<f64>>> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(enigma_mcp::error::Error::vault("the small model was asked"))
    }
}

impl NeverAsk {
    fn asked(&self) -> usize {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

const LOOSE: &[f32] = &[0.9, 0.1, 0.0];

/// Three Orbit notes, two Kitchen notes and a stray Orbit-like note filed in Kitchen, and a root note near Orbit,
/// each with one passage in the store.
fn phase_b_vault() -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    let notes: [(&str, &[f32]); 7] = [
        ("02 - Orbit/Probe Ops.md", X),
        ("02 - Orbit/CubeSat.md", X),
        ("02 - Orbit/Relay.md", X),
        ("05 - Kitchen/Levain.md", Y),
        ("05 - Kitchen/Bread.md", Y),
        ("05 - Kitchen/Stray.md", X),
        ("Loose Orbit Note.md", LOOSE),
    ];
    for (rel, vector) in notes {
        write_file(d.path(), rel, &format!("# {rel}\n\nWords.\n"));
        seed(d.path(), st.path(), rel, &[Some((M, vector))], None);
    }
    (d, st)
}

/// The organizer's settings of HM-18 and the given mode, with `extra` laid over them.
fn organizer_switches(st: &Path, mode: &str, extra: Value) {
    let mut sw = with(&organizer_set(), "organizer_model", mode);
    for (k, v) in [("organizer_model_shape", "first"), ("organizer_model_k", "5"), ("organizer_model_centred", "no"), ("organizer_model_neighbours", "1"), ("organizer_model_min", "0.6")] {
        sw[k] = json!(v);
    }
    for (k, v) in extra.as_object().unwrap() {
        if v.is_null() {
            sw.as_object_mut().unwrap().remove(k);
        } else {
            sw[k] = v.clone();
        }
    }
    std::fs::write(st.join("switches.json"), sw.to_string()).unwrap();
}

fn organize(d: &tempfile::TempDir, st: &Path, emb: &NeverAsk, apply: bool) -> Value {
    enigma_mcp::organizer::run(&open(d), st, emb, apply, None, &now()).unwrap()
}

fn moves(r: &Value, key: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = r[key].as_array().unwrap().iter().map(|m| (m["from"].as_str().unwrap().into(), m["to_folder"].as_str().unwrap().into())).collect();
    out.sort();
    out
}

fn both_moves() -> Vec<(String, String)> {
    vec![("05 - Kitchen/Stray.md".into(), "02 - Orbit".into()), ("Loose Orbit Note.md".into(), "02 - Orbit".into())]
}

#[test]
fn housekeeping_hm_17() {
    let cases: [(&str, Value, &str); 5] = [
        ("no store", json!({}), "no passage store"),
        ("unreadable", json!({"organizer_model_k": "five"}), "the passage store cannot be read"),
        ("a setting unreadable", json!({"organizer_model_k": "five"}), "organizer_model_k is missing or unreadable"),
        ("another model", json!({"organizer_model_id": "m:other"}), "the settings were measured on another model"),
        ("coverage", json!({}), "coverage is under the floor"),
    ];
    for mode in ["on", "propose"] {
        for (case, extra, reason) in &cases {
            let (d, st) = if *case == "no store" { (phase_b_vault().0, tempfile::tempdir().unwrap()) } else { phase_b_vault() };
            organizer_switches(st.path(), mode, extra.clone());
            if *case == "coverage" {
                write_file(d.path(), "02 - Orbit/Relay.md", "# changed since the night\n");
            }
            if *case == "unreadable" {
                std::fs::write(st.path().join(enigma_mcp::store::FILE), "not a database").unwrap();
            }
            let (vault, state) = (files(d.path(), &[]), files(st.path(), &[]));
            let emb = NeverAsk::default();
            for apply in [false, true] {
                let r = organize(&d, st.path(), &emb, apply);
                let mut want = json!({"moved": [], "proposals": [], "skipped": [], "cache_rebuilt": false, "vectors": {"mode": mode, "ready": false, "reason": reason}});
                if *case == "coverage" {
                    want["vectors"]["covered"] = json!(5);
                    want["vectors"]["counted"] = json!(6);
                }
                if mode == "propose" && apply {
                    want["message"] = json!("organizer_model is propose: nothing was moved and no suggestion was written; set it to on to act");
                }
                assert_eq!(r, want, "{mode} {case} apply {apply}");
            }
            assert_eq!((files(d.path(), &[]), files(st.path(), &[])), (vault, state), "{mode} {case}: nothing changes");
            assert_eq!(emb.asked(), 0, "{mode} {case}");
        }
    }
}

#[test]
fn housekeeping_hm_18() {
    let (d, st) = phase_b_vault();
    organizer_switches(st.path(), "propose", json!({}));
    let (vault, state) = (files(d.path(), &[]), files(st.path(), &[]));
    let emb = NeverAsk::default();
    for apply in [false, true] {
        let r = organize(&d, st.path(), &emb, apply);
        assert_eq!(r["moved"], json!([]), "{r}");
        assert_eq!(moves(&r, "would_move"), both_moves(), "{r}");
        assert_eq!(r["vectors"], json!({"mode": "propose", "ready": true, "covered": 6, "counted": 6}));
        assert_eq!(r["cache_rebuilt"], false);
        assert_eq!(r.get("message").is_some(), apply, "{r}");
        if apply {
            assert_eq!(r["message"], "organizer_model is propose: nothing was moved and no suggestion was written; set it to on to act");
        }
    }
    assert_eq!((files(d.path(), &[]), files(st.path(), &[])), (vault, state), "nothing moves and nothing is written");
    assert_eq!(emb.asked(), 0);
}

#[test]
fn housekeeping_hm_19() {
    let (d, st) = phase_b_vault();
    let lane = json!({"note_lane": "on"});
    organizer_switches(st.path(), "on", lane.clone());
    let emb = NeverAsk::default();
    let vault = files(d.path(), &[]);
    let dry = organize(&d, st.path(), &emb, false);
    assert_eq!(moves(&dry, "moved"), both_moves(), "{dry}");
    assert!(dry.get("would_move").is_none() && dry.get("message").is_none());
    assert_eq!(files(d.path(), &[]), vault, "a dry run moves nothing");
    let r = organize(&d, st.path(), &emb, true);
    assert_eq!(moves(&r, "moved"), both_moves(), "{r}");
    assert_eq!((&r["cache_rebuilt"], &r["vectors"]), (&json!(true), &json!({"mode": "on", "ready": true, "covered": 6, "counted": 6})));
    assert!(d.path().join("02 - Orbit/Stray.md").is_file() && d.path().join("02 - Orbit/Loose Orbit Note.md").is_file());
    assert!(!st.path().join("fallback_embeddings.json").exists(), "the new path writes no vector cache");
    enigma_mcp::mover::undo_move(&open(&d), st.path(), "02 - Orbit/Stray.md", &now()).unwrap();
    assert!(d.path().join("05 - Kitchen/Stray.md").is_file(), "journaled: undo brings it back");
    // the recorded minimum and the recorded fewest neighbours are the ones used
    let (d, st) = phase_b_vault();
    organizer_switches(st.path(), "on", with(&lane, "organizer_model_min", "0.75"));
    let r = organize(&d, st.path(), &emb, false);
    assert_eq!(moves(&r, "moved"), vec![both_moves()[0].clone()], "{r}");
    let loose = &r["proposals"][0];
    assert_eq!((&loose["path"], &loose["suggested"], &loose["reason"]), (&json!("Loose Orbit Note.md"), &json!("02 - Orbit"), &json!("low confidence")));
    assert!((loose["share"].as_f64().unwrap() - 0.73).abs() < 0.01, "{loose}");
    organizer_switches(st.path(), "on", with(&lane, "organizer_model_neighbours", "3"));
    let r = organize(&d, st.path(), &emb, false);
    let levain = r["skipped"].as_array().unwrap().iter().find(|s| s["path"] == "05 - Kitchen/Levain.md").unwrap();
    assert_eq!(levain["reason"], "no vector or no labeled neighbors", "one neighbour under a minimum of 3");
    // a root note of another length than the filed notes has no vector: one length for the whole run (34 §2, §7.1)
    let (d, st) = phase_b_vault();
    seed(d.path(), st.path(), "Loose Orbit Note.md", &[Some((M, &[0.9, 0.1, 0.0, 0.2]))], None);
    organizer_switches(st.path(), "on", lane.clone());
    let r = organize(&d, st.path(), &emb, false);
    assert_eq!(moves(&r, "moved"), vec![both_moves()[0].clone()], "{r}");
    let loose = r["skipped"].as_array().unwrap().iter().find(|s| s["path"] == "Loose Orbit Note.md").unwrap();
    assert_eq!(loose["reason"], "no vector or no labeled neighbors", "{r}");
    assert_eq!(r["vectors"], json!({"mode": "on", "ready": true, "covered": 6, "counted": 6}));
    // a root note of several passages is read in the recorded shape (34 §5, §7.1): its first passage is Orbit's, its mean Kitchen's
    let (d, st) = phase_b_vault();
    seed(d.path(), st.path(), "Loose Orbit Note.md", &[Some((M, X)), Some((M, Y)), Some((M, Y))], None);
    organizer_switches(st.path(), "on", lane.clone());
    let r = organize(&d, st.path(), &emb, false);
    assert_eq!(moves(&r, "moved"), both_moves(), "{r}");
    organizer_switches(st.path(), "on", with(&lane, "organizer_model_shape", "mean"));
    let r = organize(&d, st.path(), &emb, false);
    assert_eq!(moves(&r, "moved"), vec![both_moves()[0].clone()], "{r}");
    let loose = &r["proposals"][0];
    assert_eq!((&loose["path"], &loose["suggested"], &loose["reason"]), (&json!("Loose Orbit Note.md"), &json!("05 - Kitchen"), &json!("low confidence")), "{r}");
    assert_eq!(emb.asked(), 0);
}

#[test]
fn housekeeping_hm_28() {
    use enigma_mcp::mover::LOG_NOTE;
    use enigma_mcp::organizer::{SUGGESTIONS_FILE, load_suggestions, run};
    const ROOT: &str = "Loose Orbit Note.md";
    let (d, st) = phase_b_vault();
    organizer_switches(st.path(), "on", json!({"note_lane": "on", "organizer_model_min": "0.75"}));
    let emb = NeverAsk::default();
    let day = |n: u32| chrono::NaiveDate::from_ymd_opt(2026, 7, n).unwrap().and_hms_opt(12, 0, 0).unwrap();
    // a cap of 0: the stray filed note stays, so the filed notes stay covered 6 of 6 and every run is ready
    let sweep = |n: u32| run(&open(&d), st.path(), &emb, true, Some(0), &day(n)).unwrap();
    let state = || std::fs::read(st.path().join(SUGGESTIONS_FILE)).unwrap();
    let history = |n: u32, what: &str| format!("- 2026-07-{n:02} 12:00:00 \u{2014} suggestion {what}: \u{60}{ROOT}\u{60} \u{2192} **02 - Orbit**\n");

    let r = sweep(5);
    assert_eq!((&r["proposals"][0]["path"], &r["proposals"][0]["reason"]), (&json!(ROOT), &json!("low confidence")), "{r}");
    let (log, before) = (common::read(&d, LOG_NOTE), state());
    assert!(log.contains("(low confidence) \u{2014} proposed 2026-07-05\n"), "{log}");

    // the owner changes the note; the night has not read it again
    write_file(d.path(), ROOT, "# Loose Orbit Note.md\n\nWords, and a line added today.\n");
    let r = sweep(6);
    assert_eq!(r["vectors"], json!({"mode": "on", "ready": true, "covered": 6, "counted": 6}));
    assert!(r["skipped"].as_array().unwrap().contains(&json!({"path": ROOT, "reason": "no vector or no labeled neighbors"})), "{r}");
    assert_eq!(common::read(&d, LOG_NOTE), log, "not judged: nothing is dropped and nothing is logged");
    assert_eq!(state(), before);

    // the night's embed reads the changed note: the same suggestion, with its first date
    seed(d.path(), st.path(), ROOT, &[Some((M, LOOSE))], None);
    sweep(7);
    assert_eq!(common::read(&d, LOG_NOTE), log);
    assert_eq!(load_suggestions(st.path()).unwrap().open[0].proposed, "2026-07-05");

    // judged with no winner (no filed note scores above 0): this one no longer applies
    seed(d.path(), st.path(), ROOT, &[Some((M, &[0.0, 0.0, 1.0]))], None);
    sweep(8);
    assert!(common::read(&d, LOG_NOTE).ends_with(&history(8, "dropped (no longer applies)")));
    assert!(load_suggestions(st.path()).unwrap().open.is_empty());

    // proposed afresh, then not judged for 15 days: it expires like any other
    seed(d.path(), st.path(), ROOT, &[Some((M, LOOSE))], None);
    sweep(9);
    write_file(d.path(), ROOT, "# Loose Orbit Note.md\n\nWords, changed once more.\n");
    sweep(24);
    assert!(common::read(&d, LOG_NOTE).ends_with(&history(24, "expired after 15 days")));
    assert!(load_suggestions(st.path()).unwrap().open.is_empty());
    assert_eq!(emb.asked(), 0);
}

#[test]
fn housekeeping_hm_29() {
    use enigma_mcp::organizer::run;
    let (d, st) = phase_b_vault();
    // note_lane off: the refresh after a move needs the small model
    organizer_switches(st.path(), "on", json!({"mode": "lite"}));
    let (vault, state) = (files(d.path(), &[]), files(st.path(), &[]));
    let emb = NeverAsk::default();
    assert_eq!(moves(&organize(&d, st.path(), &emb, false), "moved"), both_moves());
    let capped = run(&open(&d), st.path(), &emb, true, Some(0), &now()).unwrap();
    assert_eq!(capped["moved"], json!([]), "{capped}");
    assert_eq!(emb.asked(), 0, "a dry run and a run that tries no move never ask it");
    let err = run(&open(&d), st.path(), &emb, true, None, &now()).unwrap_err();
    assert_eq!((emb.asked(), err.msg.as_str()), (1, "the small model was asked"));
    assert_eq!((files(d.path(), &[]), files(st.path(), &[])), (vault, state), "it fails before any note moves");
    // a model that answers: the moves and the refresh as today
    let r = run(&open(&d), st.path(), &FnEmb(cluster), true, None, &now()).unwrap();
    assert_eq!(moves(&r, "moved"), both_moves(), "{r}");
    assert!(st.path().join("fallback_embeddings.json").is_file(), "the refresh of search's vectors ran");
}

#[test]
fn housekeeping_hm_20() {
    let (d, st) = explore_vault(true);
    let v = open(&d);
    let labelled = enigma_mcp::organizer::organized(&v, &enigma_mcp::organizer::taxonomy(&v).unwrap()).unwrap();
    let cands = enigma_mcp::organizer::candidates(&v, &labelled).unwrap();
    assert_eq!(cands, labelled);
    let (means, rows) = enigma_mcp::housekeeping::note_rows(d.path(), st.path(), M, &labelled).unwrap();
    for (shape, k, centred) in [("first", "5", "yes"), ("mean", "10", "no"), ("mean", "20", "yes")] {
        let sw = loaded(&with(&with(&with(&with(&organizer_set(), "organizer_model_shape", shape), "organizer_model_k", k), "organizer_model_centred", centred), "organizer_model_neighbours", "1"));
        let space = enigma_mcp::housekeeping_jobs::note_space(d.path(), st.path(), &sw, &labelled, &cands).unwrap();
        let method = Method { shape: if shape == "first" { NoteShape::First } else { NoteShape::Mean }, k: k.parse().unwrap(), centred: centred == "yes", weighted: false };
        let harness = &hx::cast_grid(&labelled, &labelled, &rows, &means.vectors, &[method])[0];
        let product: Vec<Cast> = labelled
            .iter()
            .map(|c| {
                let (winner, share, neighbours) = space.classify(c);
                (winner.map(|w| w == c.split('/').next().unwrap()), share, neighbours.len())
            })
            .collect();
        assert_eq!(&product, harness, "{shape} {k} {centred}");
        assert!(product.iter().any(|c| c.0 == Some(false)), "the traitors vote for the other folder");
        // these first passages score exactly 1 or 0, so centring changes no cast of theirs: the mean shape shows it
        if (shape, centred) == ("mean", "yes") {
            let raw = &hx::cast_grid(&labelled, &labelled, &rows, &means.vectors, &[Method { centred: false, ..method }])[0];
            assert_ne!(harness, raw, "the centred casts are not the raw ones");
        }
    }
}

// ---------------------------------------------------------------- phase B: the merge candidates in the new space

/// The judge's stand-in: merges the first pair and counts its calls.
#[derive(Default)]
struct Judge(std::sync::atomic::AtomicUsize);

impl enigma_mcp::extractor::Complete for Judge {
    fn complete_json(&self, prompt: &str) -> enigma_mcp::error::Result<Value> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        assert!(prompt.contains("Quillmarsh 2") && prompt.contains("Brambleton 2"), "the three pairs reach the judge");
        Ok(json!({"merges": [{"type": "person", "canonical": "Quillmarsh 0", "duplicates": ["Brambleton 0"]}]}))
    }
}

impl Judge {
    fn calls(&self) -> usize {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

fn merge_switches(st: &Path, mode: &str, extra: Value) {
    let mut sw = with(&merge_set(), "merge_model", mode);
    for (k, v) in extra.as_object().unwrap() {
        if v.is_null() {
            sw.as_object_mut().unwrap().remove(k);
        } else {
            sw[k] = v.clone();
        }
    }
    std::fs::write(st.join("switches.json"), sw.to_string()).unwrap();
}

const MERGED: &str = "Claude/Graph/People/Brambleton 0.md";

/// Ann with the passage X, Bo with the passages X, Y, Y and Cy with the passage Y. By first passages Ann and Bo
/// are the same and Cy is apart. By means Bo and Cy choose each other (cosine 0.89), and Ann chooses Bo (0.45),
/// who does not choose Ann back.
fn three_people() -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    for (name, rows) in [("Ann", vec![Some((M, X))]), ("Bo", vec![Some((M, X)), Some((M, Y)), Some((M, Y))]), ("Cy", vec![Some((M, Y))])] {
        let rel = format!("Claude/Graph/People/{name}.md");
        write_file(d.path(), &rel, &entity(name, ""));
        seed(d.path(), st.path(), &rel, &rows, None);
    }
    (d, st)
}

/// Pairs of people, by name.
type NamePairs = &'static [(&'static str, &'static str)];

/// What `three_people` give under top 1 and cosine at least 0.40, by recorded shape and mutual test: the candidate
/// pairs, and so the people sent to the judge.
const THREE: [(&str, &str, NamePairs, &[&str]); 4] = [
    ("mean", "yes", &[("Bo", "Cy")], &["Bo", "Cy"]),
    ("mean", "no", &[("Ann", "Bo"), ("Bo", "Cy")], &["Ann", "Bo", "Cy"]),
    ("first", "yes", &[("Ann", "Bo")], &["Ann", "Bo"]),
    ("first", "no", &[("Ann", "Bo")], &["Ann", "Bo"]),
];

/// One rule of `THREE` as the merge job's settings.
fn three_rule(shape: &str, mutual: &str) -> Value {
    let mut sw = merge_set();
    for (k, v) in [("merge_model_shape", shape), ("merge_model_k", "1"), ("merge_model_min", "0.4"), ("merge_model_mutual", mutual)] {
        sw[k] = json!(v);
    }
    sw
}

/// Those of `three_people` that a judge's prompt lists.
fn listed(prompt: &str) -> Vec<&'static str> {
    ["Ann", "Bo", "Cy"].into_iter().filter(|n| prompt.contains(&format!("person | {n} | -"))).collect()
}

#[test]
fn housekeeping_hm_21() {
    let emb = NeverAsk::default();
    let consolidate = |d: &tempfile::TempDir, st: &Path, judge: &Judge, apply: bool| consolidate::run(&open(d), st, judge, apply, &emb, &now()).unwrap();
    let cases: [(&str, Value, &str); 4] = [
        ("no store", json!({}), "no passage store"),
        ("a setting unreadable", json!({"merge_model_mutual": "maybe"}), "merge_model_mutual is missing or unreadable"),
        ("another model", json!({"merge_model_id": "m:other"}), "the settings were measured on another model"),
        ("coverage", json!({}), "coverage is under the floor"),
    ];
    for mode in ["on", "propose"] {
        for (case, extra, reason) in &cases {
            let (d, st) = if *case == "no store" { (pair_vault(3, false).0, tempfile::tempdir().unwrap()) } else { pair_vault(3, false) };
            merge_switches(st.path(), mode, extra.clone());
            if *case == "coverage" {
                write_file(d.path(), MERGED, "---\nentity: person\naliases: []\n---\n\n# Brambleton 0\n\nChanged.\n");
            }
            let (vault, state) = (files(d.path(), &[]), files(st.path(), &[]));
            let judge = Judge::default();
            for apply in [false, true] {
                let r = consolidate(&d, st.path(), &judge, apply);
                assert_eq!((&r["proposed"], &r["applied"], &r["vectors"]["ready"], &r["vectors"]["reason"]), (&json!([]), &json!(false), &json!(false), &json!(reason)), "{mode} {case}: {r}");
                assert_eq!(r.get("message").is_some(), mode == "propose" && apply, "{r}");
            }
            assert_eq!((files(d.path(), &[]), files(st.path(), &[])), (vault, state), "{mode} {case}");
            assert_eq!(judge.calls(), 0, "{mode} {case}");
        }
    }
    // propose
    let (d, st) = pair_vault(3, false);
    merge_switches(st.path(), "propose", json!({}));
    let (vault, state) = (files(d.path(), &[]), files(st.path(), &[]));
    let judge = Judge::default();
    for apply in [false, true] {
        let r = consolidate(&d, st.path(), &judge, apply);
        assert_eq!((&r["proposed"], &r["applied"]), (&json!([]), &json!(false)), "{r}");
        assert_eq!(r["would_merge"], json!([{"type": "person", "canonical": "Quillmarsh 0", "duplicates": ["Brambleton 0"]}]));
        assert_eq!(r["vectors"], json!({"mode": "propose", "ready": true, "covered": 6, "counted": 6}));
        if apply {
            assert_eq!(r["message"], "merge_model is propose: nothing was merged; set it to on to act");
        }
    }
    assert_eq!(judge.calls(), 2);
    assert_eq!((files(d.path(), &[]), files(st.path(), &[])), (vault, state), "propose changes nothing");
    // on
    let (d, st) = pair_vault(3, false);
    merge_switches(st.path(), "on", json!({}));
    let vault = files(d.path(), &[]);
    let r = consolidate(&d, st.path(), &judge, false);
    assert_eq!((r["proposed"].as_array().unwrap().len(), &r["applied"]), (1, &json!(false)), "{r}");
    assert!(r.get("would_merge").is_none() && r.get("message").is_none());
    assert_eq!(files(d.path(), &[]), vault);
    let r = consolidate(&d, st.path(), &judge, true);
    assert_eq!((&r["applied"], &r["merged_entities"]), (&json!(true), &json!(1)), "{r}");
    assert!(common::read(&d, MERGED).contains("merged_into: Claude/Graph/People/Quillmarsh 0"));
    assert!(st.path().join("graph.db").exists());
    assert!(!st.path().join("entity_vectors.json").exists(), "the new path writes no entity vectors");
    // the recorded shape and the mutual test decide who reaches the judge: the people of a candidate pair, and no other
    let (d, st) = three_people();
    for (shape, mutual, _, sent) in THREE {
        merge_switches(st.path(), "on", three_rule(shape, mutual));
        let judge = Prompts::default();
        let r = consolidate::run(&open(&d), st.path(), &judge, false, &emb, &now()).unwrap();
        assert_eq!(r["vectors"], json!({"mode": "on", "ready": true, "covered": 3, "counted": 3}), "{shape} {mutual}");
        let prompts = judge.0.lock().unwrap();
        assert_eq!(prompts.len(), 1, "{shape} {mutual}");
        assert_eq!(listed(&prompts[0]), sent, "{shape} {mutual}");
    }
    assert_eq!(emb.asked(), 0);
}

/// 24 people on an arc and 3 organizations, each with one stored passage.
fn arc_vault() -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    for (i, (folder, ty)) in std::iter::repeat_n(("People", "person"), 24).chain(std::iter::repeat_n(("Organizations", "organization"), 3)).enumerate() {
        let rel = format!("Claude/Graph/{folder}/Wend {i:02}.md");
        write_file(d.path(), &rel, &format!("---\nentity: {ty}\naliases: []\n---\n\n# Wend {i:02}\n\nDunmerrow.\n"));
        let v = [(i as f32 * 0.1).cos(), (i as f32 * 0.1).sin(), 0.0];
        seed(d.path(), st.path(), &rel, &[Some((M, &v))], None);
    }
    (d, st)
}

#[test]
fn housekeeping_hm_22() {
    let (d, st) = arc_vault();
    let ents = consolidate::gather(&open(&d)).unwrap();
    for (shape, k, min, mutual) in [("mean", "2", "0.99", "yes"), ("first", "1", "0.5", "no")] {
        let sw = loaded(&with(&with(&with(&with(&merge_set(), "merge_model_shape", shape), "merge_model_k", k), "merge_model_min", min), "merge_model_mutual", mutual));
        let space = enigma_mcp::housekeeping_jobs::merge_space(d.path(), st.path(), &sw, &ents).unwrap();
        let vecs = entity_vectors(d.path(), st.path(), M, &ents, if shape == "mean" { Shape::Mean } else { Shape::First }).unwrap().vectors;
        let lists = hx::ranked(&ents, &vecs);
        let (k, h): (usize, u32) = (k.parse().unwrap(), (min.parse::<f64>().unwrap() * 100.0).round() as u32);
        let whole = hx::rule_pairs(&lists, k, Some(h), mutual == "yes");
        assert!(!whole.is_empty());
        assert_eq!(space.pairs(&ents, &ents), whole, "{shape} {k}");
        let slice = &ents[3..9];
        let mine = hx::rule_pairs_from(&lists, slice.iter().map(|e| e.path.as_str()), k, Some(min.parse().unwrap()), mutual == "yes");
        assert_eq!(space.pairs(slice, &ents), mine, "{shape} {k}: a slice");
        assert!(mine.len() < whole.len() && mine.iter().all(|p| whole.contains(p)));
    }
    // on the arc both shapes read the same vector and every pair above a minimum is chosen from both sides: three
    // people where the recorded shape and the mutual test each decide the pairs
    let (d, st) = three_people();
    let ents = consolidate::gather(&open(&d)).unwrap();
    for (shape, mutual, pairs, _) in THREE {
        let space = enigma_mcp::housekeeping_jobs::merge_space(d.path(), st.path(), &loaded(&three_rule(shape, mutual)), &ents).unwrap();
        let got = space.pairs(&ents, &ents);
        let stems: Vec<(&str, &str)> = got.iter().map(|(a, b)| (a.rsplit('/').next().unwrap(), b.rsplit('/').next().unwrap())).collect();
        assert_eq!(stems, pairs, "{shape} {mutual}");
    }
}

// ---------------------------------------------------------------- phase B: the Librarian's consolidate step

/// Extracts nothing.
struct Nothing;

impl enigma_mcp::extractor::Extract for Nothing {
    fn extract(&self, _: &str, _: &str) -> enigma_mcp::error::Result<enigma_mcp::graph::Extraction> {
        Ok(enigma_mcp::graph::Extraction::default())
    }
}

fn sweep(d: &tempfile::TempDir, st: &Path, judge: &dyn enigma_mcp::extractor::Complete, emb: &NeverAsk) -> Value {
    let deps = enigma_mcp::librarian::Deps { extractor: Some(&Nothing), consolidator: Some(judge), emb };
    let r = enigma_mcp::librarian::run_sweep(&open(d), st, &deps, true, None, &now(), false).unwrap();
    // the organizer, still on the old model here, fails on the stand-in, as consolidate does with merge_model off
    assert!(r["errors"].get("cleanup").is_none(), "{}", r["errors"]);
    if Switches::load(st).mode("merge_model") != "off" {
        assert!(r["errors"].get("consolidate").is_none(), "{}", r["errors"]);
    }
    r
}

fn librarian_state(st: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(st.join("librarian_state.json")).unwrap()).unwrap()
}

#[test]
fn housekeeping_hm_23() {
    let emb = NeverAsk::default();
    let old = json!({"checked_hash": {"Claude/Graph/People/Quillmarsh 0": "h"}, "cursor": "Claude/Graph/People/Quillmarsh 0", "pending_proposals": [{"type": "person"}, {"type": "person"}]});
    let people: BTreeSet<String> = (0..3).flat_map(|i| [format!("Claude/Graph/People/Quillmarsh {i}"), format!("Claude/Graph/People/Brambleton {i}")]).collect();
    for mode in ["on", "propose"] {
        let (d, st) = pair_vault(3, false);
        merge_switches(st.path(), mode, json!({"note_lane": "on"}));
        let state = json!({"last_sweep": null, "steps": {}, "health": {}, "errors": {}, "consolidation": old});
        std::fs::write(st.path().join("librarian_state.json"), state.to_string()).unwrap();
        let judge = Judge::default();
        let r = sweep(&d, st.path(), &judge, &emb);
        let c = &r["steps"]["consolidate"];
        assert_eq!((&c["ran"], &c["reason"], &c["vectors"]["ready"]), (&json!(true), &json!("6 unchecked"), &json!(true)), "{mode}: {c}");
        let (proposed, would) = (c["proposed"].as_array().unwrap().len(), c.get("would_merge").map(|w| w.as_array().unwrap().len()));
        assert_eq!((proposed, would), if mode == "on" { (1, None) } else { (0, Some(1)) }, "{mode}: {c}");
        let cons = &librarian_state(st.path())["consolidation"];
        for key in ["checked_hash", "cursor", "pending_proposals"] {
            assert_eq!(cons[key], old[key], "{mode}: the old space's {key} is left as it was");
        }
        let google = &cons["google"];
        let checked: BTreeSet<String> = google["checked_hash"].as_object().unwrap().keys().cloned().collect();
        assert_eq!(checked, people, "{mode}");
        assert_eq!((&google["model"], &google["mode"]), (&json!(M), &json!(mode)));
        let key = if mode == "on" { "pending_proposals" } else { "would_merge" };
        assert_eq!(google[key].as_array().unwrap().len(), 1, "{mode}: {google}");
        // a second sweep finds nothing to check; the health count reads the google block
        let r = sweep(&d, st.path(), &judge, &emb);
        assert_eq!(r["steps"]["consolidate"]["reason"], "nothing to check", "{mode}");
        assert_eq!(r["health"]["pending_proposals"], json!(if mode == "on" { 1 } else { 0 }), "{mode}: not the old space's 2");
        assert_eq!(judge.calls(), 1, "{mode}");
        let reason = || sweep(&d, st.path(), &judge, &emb)["steps"]["consolidate"]["reason"].clone();
        // the same rule written another way keeps the block
        merge_switches(st.path(), mode, json!({"note_lane": "on", "merge_model_min": "0.90"}));
        assert_eq!(reason(), "nothing to check", "{mode}: the same rule");
        // another rule recorded under the same model and mode, and set back: each time the block is begun again
        for (setting, value) in [("merge_model_min", "0.8"), ("merge_model_shape", "first"), ("merge_model_k", "1"), ("merge_model_mutual", "no")] {
            for extra in [json!({"note_lane": "on", setting: value}), json!({"note_lane": "on"})] {
                merge_switches(st.path(), mode, extra);
                assert_eq!(reason(), "6 unchecked", "{mode}: {setting} recorded anew");
                assert_eq!(reason(), "nothing to check", "{mode}: {setting}, kept while the rule stays");
            }
        }
        assert_eq!(judge.calls(), 9, "{mode}: the pairs are judged again under each rule");
        // a block stored without its rule counts as made with another
        let mut state = librarian_state(st.path());
        state["consolidation"]["google"].as_object_mut().unwrap().remove("rule");
        std::fs::write(st.path().join("librarian_state.json"), state.to_string()).unwrap();
        assert_eq!(reason(), "6 unchecked", "{mode}: no rule stored");
        assert_eq!(librarian_state(st.path())["consolidation"]["google"]["rule"], "0.9 mean 2 yes", "{mode}");
        // another mode recorded: the block is begun again
        merge_switches(st.path(), if mode == "on" { "propose" } else { "on" }, json!({"note_lane": "on"}));
        assert_eq!(sweep(&d, st.path(), &judge, &emb)["steps"]["consolidate"]["reason"], "6 unchecked", "{mode}");
        // a block made with another model, in the mode now set: begun again, and stored with the recorded model
        let mut state = librarian_state(st.path());
        state["consolidation"]["google"]["model"] = json!("m:other");
        std::fs::write(st.path().join("librarian_state.json"), state.to_string()).unwrap();
        assert_eq!(sweep(&d, st.path(), &judge, &emb)["steps"]["consolidate"]["reason"], "6 unchecked", "{mode}: another model");
        assert_eq!(librarian_state(st.path())["consolidation"]["google"]["model"], json!(M), "{mode}");
        assert!(!st.path().join("entity_vectors.json").exists());
    }
    // not ready: no judge, no state change
    let (d, st) = pair_vault(3, false);
    merge_switches(st.path(), "on", json!({"note_lane": "on"}));
    write_file(d.path(), MERGED, "---\nentity: person\naliases: []\n---\n\n# Brambleton 0\n\nChanged.\n");
    let judge = Judge::default();
    let r = sweep(&d, st.path(), &judge, &emb);
    assert_eq!((&r["steps"]["consolidate"]["ran"], &r["steps"]["consolidate"]["reason"]), (&json!(false), &json!("coverage is under the floor")));
    assert!(librarian_state(st.path())["consolidation"].get("google").is_none());
    assert_eq!(judge.calls(), 0);
    // cleanup prunes the google block only while merge_model is not off
    for (mode, kept) in [("on", false), ("off", true)] {
        let (d, st) = pair_vault(3, false);
        merge_switches(st.path(), mode, json!({"note_lane": "on"}));
        let google = json!({"checked_hash": {"Claude/Graph/People/Gone": "h"}, "model": M, "mode": "on"});
        let state = json!({"last_sweep": null, "steps": {}, "health": {}, "errors": {}, "consolidation": {"google": google}});
        std::fs::write(st.path().join("librarian_state.json"), state.to_string()).unwrap();
        let r = sweep(&d, st.path(), &Judge::default(), &emb);
        let still = librarian_state(st.path())["consolidation"]["google"]["checked_hash"].get("Claude/Graph/People/Gone").is_some();
        assert_eq!(still, kept, "{mode}");
        assert_eq!(r["steps"]["cleanup"]["pruned_cache_keys"], json!(usize::from(!kept)), "{mode}");
    }
    // the recorded shape and the mutual test decide who the step sends to the judge: the people of a candidate pair, and no other
    let (d, st) = three_people();
    for (shape, mutual, _, sent) in THREE {
        merge_switches(st.path(), "on", with(&three_rule(shape, mutual), "note_lane", "on"));
        let judge = Prompts::default();
        let c = sweep(&d, st.path(), &judge, &emb)["steps"]["consolidate"].clone();
        assert_eq!((&c["reason"], &c["vectors"]["covered"]), (&json!("3 unchecked"), &json!(3)), "{shape} {mutual}: {c}");
        let prompts = judge.0.lock().unwrap();
        assert_eq!(prompts.len(), 1, "{shape} {mutual}");
        assert_eq!(listed(&prompts[0]), sent, "{shape} {mutual}");
    }
}

/// A judge's stand-in that keeps every prompt and merges nothing.
#[derive(Default)]
struct Prompts(std::sync::Mutex<Vec<String>>);

impl enigma_mcp::extractor::Complete for Prompts {
    fn complete_json(&self, prompt: &str) -> enigma_mcp::error::Result<Value> {
        self.0.lock().unwrap().push(prompt.to_string());
        Ok(json!({"merges": []}))
    }
}

#[test]
fn housekeeping_hm_27() {
    let emb = NeverAsk::default();
    let new = "Claude/Graph/People/Quillmarsh 4b";
    for mode in ["on", "propose"] {
        let (d, st) = pair_vault(5, false);
        merge_switches(st.path(), mode, json!({"note_lane": "on"}));
        let judge = Prompts::default();
        let night = || sweep(&d, st.path(), &judge, &emb)["steps"]["consolidate"].clone();
        let checked = || librarian_state(st.path())["consolidation"]["google"]["checked_hash"].as_object().unwrap().clone();
        let calls = || judge.0.lock().unwrap().len();
        assert_eq!(night()["reason"], "10 unchecked", "{mode}");
        assert_eq!((calls(), checked().len()), (1, 10), "{mode}");
        // a twin of pair 4 that the night has not embedded: no row, so no vector
        write_file(d.path(), &format!("{new}.md"), "---\nentity: person\naliases: []\n---\n\n# Quillmarsh 4b\n\nDunmerrow.\n");
        let c = night();
        assert_eq!(c["vectors"], json!({"mode": mode, "ready": true, "covered": 10, "counted": 11}), "{mode}");
        assert!(!checked().contains_key(new), "{mode}: compared with nothing, so not recorded as checked");
        assert_eq!((&c["ran"], &c["reason"]), (&json!(false), &json!("nothing to check")), "{mode}: it is not in the slice");
        assert_eq!(calls(), 1, "{mode}");
        // the night embeds it: the next sweep sends it with its pair to the judge, and only then records it
        let v: Vec<f32> = (0..10).map(|j| if j == 4 { 1.0 } else { 0.0 }).collect();
        seed(d.path(), st.path(), &format!("{new}.md"), &[Some((M, &v))], None);
        assert_eq!(night()["reason"], "1 unchecked", "{mode}");
        assert_eq!(calls(), 2, "{mode}");
        let last = judge.0.lock().unwrap()[1].clone();
        // read by whole lines: Quillmarsh 4's line holds the name Brambleton 4 as its alias
        let sent: Vec<&str> = last.lines().filter(|l| l.starts_with("person | ")).collect();
        assert_eq!(sent, ["person | Brambleton 4 | -", "person | Quillmarsh 4 | Brambleton 4", "person | Quillmarsh 4b | -"], "{mode}: the new person with both of pair 4, and no other");
        assert!(checked().contains_key(new), "{mode}");
    }
}

#[test]
fn housekeeping_hm_24() {
    use enigma_mcp::librarian::{report_section, summary};
    let ready = |mode: &str| json!({"mode": mode, "ready": true, "covered": 6, "counted": 6});
    let organize = json!({"moved": [], "proposals": [{}], "skipped": [{}, {}], "cache_rebuilt": false});
    let consolidate = json!({"ran": true, "reason": "6 unchecked", "proposed": [{}], "skipped_batches": 0});
    let mut steps = serde_json::Map::new();
    steps.insert("organize".into(), organize.clone());
    steps.insert("consolidate".into(), consolidate.clone());
    let today = summary(&steps);
    assert_eq!(today["organize"], json!({"moved": 0, "proposals": 1, "skipped": 2}));
    assert_eq!(today["consolidate"], json!({"ran": true, "reason": "6 unchecked", "proposed": 1, "skipped_batches": 0}));
    let lines = |steps: &serde_json::Map<String, Value>| {
        let result = json!({"steps": steps, "health": {}, "errors": {}, "applied": true});
        report_section(&result, &now()).lines().filter(|l| l.starts_with("- organize") || l.starts_with("- consolidate")).map(String::from).collect::<Vec<_>>()
    };
    assert_eq!(lines(&steps), ["- organize: moved 0, proposals 1, skipped 2", "- consolidate: ran (6 unchecked) \u{2014} 1 merge proposals"]);
    let mut o = organize.clone();
    o["would_move"] = json!([{}, {}]);
    o["vectors"] = ready("propose");
    let mut c = consolidate.clone();
    c["vectors"] = ready("on");
    steps.insert("organize".into(), o.clone());
    steps.insert("consolidate".into(), c);
    let s = summary(&steps);
    assert_eq!(s["organize"], json!({"moved": 0, "proposals": 1, "skipped": 2, "would_move": 2, "vectors": ready("propose")}));
    assert_eq!(s["consolidate"]["vectors"], ready("on"));
    assert_eq!(
        lines(&steps),
        [
            "- organize: moved 0, proposals 1, skipped 2; Google model propose: covered 6 of 6, would move 2",
            "- consolidate: ran (6 unchecked) \u{2014} 1 merge proposals; Google model on: covered 6 of 6"
        ]
    );
    let not_ready = json!({"mode": "on", "ready": false, "reason": "coverage is under the floor", "covered": 5, "counted": 6});
    steps.insert("consolidate".into(), json!({"ran": false, "reason": "coverage is under the floor", "proposed": [], "skipped_batches": 0, "vectors": not_ready}));
    assert_eq!(lines(&steps)[1], "- consolidate: skipped (coverage is under the floor); Google model on: not ready (coverage is under the floor)");
    // through a sweep: stored, shown by librarian_status, written to the report
    let (d, st) = phase_b_vault();
    organizer_switches(st.path(), "propose", json!({"note_lane": "on"}));
    let r = sweep(&d, st.path(), &Judge::default(), &NeverAsk::default());
    assert_eq!(r["steps"]["organize"]["message"], "organizer_model is propose: nothing was moved and no suggestion was written; set it to on to act");
    let status = enigma_mcp::guards::status(st.path()).unwrap();
    assert_eq!(status["steps"]["organize"]["vectors"], ready("propose"), "{status}");
    assert_eq!(status["steps"]["organize"]["would_move"], 2);
    assert!(common::read(&d, "Claude/Librarian.md").contains("; Google model propose: covered 6 of 6, would move 2\n"));
    // with the guards on (24 §2 rule 5), asked of a server, which reads the switches itself: the short status holds the same
    organizer_switches(st.path(), "propose", json!({"note_lane": "on", "guards": "on"}));
    let mut m = common::Mcp::vault(d.path(), st.path(), &[]);
    let text = common::texts(&m.call("librarian_status", json!({})))[0].clone();
    m.close();
    let short: Value = serde_json::from_str(&text).unwrap();
    assert!(text.len() <= 2048, "{text}");
    assert!(short.get("consolidation").is_none() && short.get("detail").is_some(), "the short status, not the whole state: {text}");
    assert_eq!(short["steps"], status["steps"], "{text}");
    assert_eq!(short["steps"]["organize"]["vectors"], ready("propose"), "{text}");
}

// ---------------------------------------------------------------- phase B: the settings the harness prints

/// Runs the printed `enigma-mcp switch` lines into a fresh state folder.
fn recorded(lines: &[String]) -> tempfile::TempDir {
    let st = tempfile::tempdir().unwrap();
    for l in lines.iter().filter_map(|l| l.strip_prefix("settings to record: enigma-mcp switch ")) {
        let (k, v) = l.split_once(' ').unwrap();
        let (code, _) = switch(st.path(), &[k, v]);
        assert_eq!(code, 0, "{l}");
    }
    st
}

#[test]
fn housekeeping_hm_26() {
    for traitors in [false, true] {
        let (d, st) = explore_vault(traitors);
        let lines = hx::explore_notes(&open(&d), st.path(), &FnEmb(cluster));
        let record: Vec<String> = lines.iter().filter(|l| l.starts_with("settings to record: ")).cloned().collect();
        let k = if traitors { "10" } else { "5" };
        let want: Vec<String> = [("organizer_model_min", "0.70"), ("organizer_model_neighbours", "1"), ("organizer_model_shape", "mean"), ("organizer_model_k", k), ("organizer_model_centred", "no"), ("organizer_model_id", M)]
            .iter()
            .map(|(k, v)| format!("settings to record: enigma-mcp switch {k} {v}"))
            .collect();
        assert_eq!(record, want, "{traitors}");
        let back = organizer_settings(&Switches::load(recorded(&record).path())).unwrap();
        assert_eq!(back, OrganizerSettings { min: 0.70, neighbours: 1, shape: Shape::Mean, k: k.parse().unwrap(), centred: false, id: M.into() });
    }
    let rule = hx::Rule { shape: Shape::Mean, k: 2, min: Some(90), mutual: true };
    let back = merge_settings(&Switches::load(recorded(&hx::merge_record(rule, M)).path())).unwrap();
    assert_eq!(back, MergeSettings { min: 0.9, shape: Shape::Mean, k: 2, mutual: true, id: M.into() });
    let none = |lines: Vec<String>| lines.len() == 1 && lines[0].starts_with("settings to record: none; ");
    assert!(none(hx::merge_record(hx::Rule { min: None, ..rule }, M)));
    assert!(none(hx::organizer_record(Method { shape: NoteShape::First3, k: 5, centred: true, weighted: false }, 70, false, M)));
    assert!(none(hx::organizer_record(Method { shape: NoteShape::First, k: 5, centred: true, weighted: true }, 70, false, M)));
    let (d, st) = pair_vault(70, false);
    let lines = hx::explore_entities(&open(&d), st.path(), &FnEmb(numbered));
    assert_eq!(line_with(&lines, "settings to record: "), "settings to record: none; the merge job needs a minimum cosine, and this rule has none");
}

/// HM-26: the checks on vaults large enough to be measured, their verdict and the settings they print.
#[test]
fn housekeeping_hm_26_checks() {
    let (d, st) = explore_vault(false);
    let lines = check_notes(&open(&d), st.path(), &FnEmb(cluster));
    plain_lines(&lines, &EXPLORE_WORDS);
    assert_eq!(line_with(&lines, "verdict:"), "verdict: met at 0.70; record the settings below");
    let back = organizer_settings(&Switches::load(recorded(&lines).path())).unwrap();
    assert_eq!(back, OrganizerSettings { min: 0.70, neighbours: 1, shape: Shape::Mean, k: 10, centred: false, id: M.into() });
    let (d, st) = pair_vault(70, false);
    let lines = check_entities(&open(&d), st.path(), &FnEmb(numbered));
    plain_lines(&lines, &["Quillmarsh", "Brambleton", "Dunmerrow", "People"]);
    assert_eq!(line_with(&lines, "verdict:"), "verdict: met with first at 0.99; record the settings below");
    let back = merge_settings(&Switches::load(recorded(&lines).path())).unwrap();
    assert_eq!(back, MergeSettings { min: 0.99, shape: Shape::First, k: 5, mutual: false, id: M.into() });
    // the new space is the one judged: where it parts what the old space keeps together, the bar is not met
    let (d, st) = explore_vault(true);
    assert_eq!(check_notes(&open(&d), st.path(), &FnEmb(cluster)).last().unwrap(), "verdict: not met at any threshold; the organizer bar is not met");
    let (d, st) = pair_vault(70, true);
    assert_eq!(check_entities(&open(&d), st.path(), &FnEmb(numbered)).last().unwrap(), "verdict: not met; the entity bar is not met");
}

#[test]
fn housekeeping_hm_26_chosen() {
    let args = |a: &str| a.split(' ').map(String::from).collect::<Vec<_>>();
    let choice = hx::note_choice(&args("first 5 yes 0.74 1")).unwrap();
    assert_eq!(choice, hx::NoteChoice { method: Method { shape: NoteShape::First, k: 5, centred: true, weighted: false }, at: 74, neighbours: 1 });
    for bad in ["median 5 yes 0.74 1", "first 0 yes 0.74 1", "first 51 yes 0.74 1", "first 5 maybe 0.74 1", "first 5 yes 0.745 1", "first 5 yes 0 1", "first 5 yes 0.74 2", "first 5 yes 0.74"] {
        assert_eq!(hx::note_choice(&args(bad)), None, "{bad}");
    }
    // the highest K the organizer reads (34 §5) is taken, and its lines read back
    let top = hx::note_choice(&args("mean 50 no 0.74 3")).unwrap();
    let back = organizer_settings(&Switches::load(recorded(&hx::organizer_record(top.method, top.at, top.neighbours == 3, M)).path())).unwrap();
    assert_eq!(back, OrganizerSettings { min: 0.74, neighbours: 3, shape: Shape::Mean, k: 50, centred: false, id: M.into() });
    let rule = hx::rule_choice(&args("mean 2 0.90 yes")).unwrap();
    assert_eq!(rule, hx::Rule { shape: Shape::Mean, k: 2, min: Some(90), mutual: true });
    for bad in ["median 2 0.90 yes", "mean 6 0.90 yes", "mean 2 1.5 yes", "mean 2 0.90 maybe"] {
        assert_eq!(hx::rule_choice(&args(bad)), None, "{bad}");
    }
    let (d, st) = explore_vault(false);
    let run = |a: &str| hx::explore_notes_with(&open(&d), st.path(), &FnEmb(cluster), hx::note_choice(&args(a)));
    // each half's whole line, its counts as (agree, confident right, confident wrong, low, none)
    let both = |lines: &[String], label: &str, counts: [[usize; 5]; 2]| {
        for (half, c) in ["calibration half", "report half"].iter().zip(counts) {
            let row = format!("agree {}, confident right {}, confident wrong {}, low {}, none {}, confident on fewer than 3 neighbours 0", c[0], c[1], c[2], c[3], c[4]);
            assert_eq!(line_with(lines, &format!("chosen, {half}: ")), format!("chosen, {half}: {label}: {row}"));
        }
    };
    let lines = run("first 5 yes 0.74 1");
    plain_lines(&lines, &EXPLORE_WORDS);
    // the half and the method: every vote has share 1 on 5 neighbours of one folder
    both(&lines, "first passage, K 5, centred scores, folders plain at 0.74", [[19, 19, 23, 0, 0], [31, 31, 27, 0, 0]]);
    // the threshold: shares of 0.80 and 0.87 lie between the best method's 0.70 and the chosen 0.90
    both(&run("first 15 yes 0.90 1"), "first passage, K 15, centred scores, folders plain at 0.90", [[19, 14, 6, 17, 0], [31, 23, 7, 20, 0]]);
    // the minimum of neighbours: every vote has 2
    both(&run("first 2 yes 0.74 3"), "first passage, K 2, centred scores, folders plain at 0.74 with at least 3 neighbours", [[0, 0, 0, 0, 42], [0, 0, 0, 0, 58]]);
    let record: Vec<String> = lines.iter().filter(|l| l.starts_with("settings to record: ")).cloned().collect();
    assert_eq!(record.len(), 6, "only the chosen method's: {record:?}");
    let back = organizer_settings(&Switches::load(recorded(&record).path())).unwrap();
    assert_eq!(back, OrganizerSettings { min: 0.74, neighbours: 1, shape: Shape::First, k: 5, centred: true, id: M.into() });
    let (d, st) = pair_vault(70, false);
    let lines = hx::explore_entities_with(&open(&d), st.path(), &FnEmb(numbered), Some(rule));
    assert_eq!(
        line_with(&lines, "chosen, calibration half: "),
        "chosen, calibration half: new mean, top 2, cosine at least 0.90, mutual: pairs 70, clusters 70, components above 10 0, batches 4, positives found 36 of 36, within reach 36 of 36"
    );
    assert!(line_with(&lines, "chosen, report half: ").ends_with("positives found 34 of 34, within reach 34 of 34"));
    let record: Vec<String> = lines.iter().filter(|l| l.starts_with("settings to record: ")).cloned().collect();
    let back = merge_settings(&Switches::load(recorded(&record).path())).unwrap();
    assert_eq!(back, MergeSettings { min: 0.9, shape: Shape::Mean, k: 2, mutual: true, id: M.into() });
}

#[test]
fn housekeeping_hm_30() {
    let lines = |id: &str| {
        let organizer = hx::organizer_record(Method { shape: NoteShape::Mean, k: 5, centred: false, weighted: false }, 70, false, id);
        [organizer, hx::merge_record(hx::Rule { shape: Shape::Mean, k: 2, min: Some(90), mutual: true }, id)].concat()
    };
    // (the words after each `_model_id`, the other lines)
    let split = |id: &str| -> (Vec<String>, Vec<String>) {
        let (ids, rest): (Vec<String>, Vec<String>) = lines(id).into_iter().partition(|l| l.contains("_model_id "));
        (ids.iter().map(|l| l.split_once("_model_id ").unwrap().1.to_string()).collect(), rest)
    };
    let (plain, others) = split(M);
    assert_eq!(plain, [M, M], "a plain word is printed as it stands");
    assert_eq!(others.len(), 9);
    for (id, word) in [
        ("embedding gemma 2:0123456789abcdef", "'embedding gemma 2:0123456789abcdef'"),
        ("o'neil $HOME:0123456789abcdef", r"'o'\''neil $HOME:0123456789abcdef'"),
        ("-m:0123456789abcdef", "-- '-m:0123456789abcdef'"),
    ] {
        #[cfg(unix)]
        {
            let st = tempfile::tempdir().unwrap();
            for l in lines(id) {
                let rest = l.strip_prefix("settings to record: enigma-mcp ").unwrap();
                let o = Command::new("sh").args(["-c", &format!("\"$BIN\" {rest}")]).env("BIN", bin()).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", st.path()).output().unwrap();
                assert_eq!(o.status.code(), Some(0), "{l}: {}", String::from_utf8_lossy(&o.stderr));
            }
            let sw = Switches::load(st.path());
            assert_eq!((organizer_settings(&sw).unwrap().id.as_str(), merge_settings(&sw).unwrap().id.as_str()), (id, id));
        }
        assert_eq!(split(id), (vec![word.to_string(); 2], others.clone()), "{id}");
    }
}
