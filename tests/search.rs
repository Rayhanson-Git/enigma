//! acceptance/search.yaml
mod common;
use common::*;
use enigma_mcp::embed::Embedder;
use enigma_mcp::error::Kind;
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::search::*;
use enigma_mcp::vault::{body, str_list};
use enigma_mcp::yaml::Y;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, UNIX_EPOCH};

fn corpus(docs: &[(&str, &str)]) -> Vec<(String, String)> {
    docs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn ranked(docs: &[(&str, &str)], q: &str, limit: usize) -> Vec<String> {
    rank(&corpus(docs), q, limit).into_iter().map(|(r, _)| r).collect()
}

fn paths(hits: &[Value]) -> Vec<String> {
    hits.iter().map(|h| h["path"].as_str().unwrap().to_string()).collect()
}

fn hy(d: &tempfile::TempDir, emb: &dyn Embedder, q: &str, tags: Option<&[String]>, limit: i64) -> Vec<Value> {
    let state = tempfile::tempdir().unwrap();
    lite(state.path());
    hybrid(&open(d), state.path(), emb, q, tags, None, limit).unwrap()
}

/// 04 §4 read plainly: every token of every document counted in a map, then steps 3 to 7.
fn rank_plainly(corpus: &[(String, String)], query: &str, limit: usize) -> Vec<(String, u64)> {
    use std::collections::HashMap;
    if corpus.is_empty() {
        return vec![];
    }
    let docs: Vec<HashMap<String, usize>> = corpus
        .iter()
        .map(|(rel, text)| {
            let mut tf = HashMap::new();
            for t in tokenize(text) {
                *tf.entry(t).or_insert(0) += 1;
            }
            for t in tokenize(Path::new(rel).file_name().unwrap().to_str().unwrap().strip_suffix(".md").unwrap()) {
                *tf.entry(t).or_insert(0) += 3;
            }
            tf
        })
        .collect();
    let lens: Vec<f64> = docs.iter().map(|d| d.values().sum::<usize>() as f64).collect();
    let n = corpus.len() as f64;
    let avgdl = lens.iter().sum::<f64>() / n;
    let df = |t: &str| docs.iter().filter(|d| d.contains_key(t)).count();
    let mut scored: Vec<(String, f64)> = vec![];
    for ((rel, _), (d, dl)) in corpus.iter().zip(docs.iter().zip(&lens)) {
        let mut score = 0.0;
        for t in tokenize(query) {
            let tf = d.get(&t).copied().unwrap_or(0) as f64;
            if tf == 0.0 {
                continue;
            }
            let idf = (n + 1.0).ln() - (df(&t) as f64 + 0.5).ln();
            let c = tf / (1.0 - 0.75 + 0.75 * dl / avgdl);
            score += idf * (1.5 + 1.0) * (c + 0.5) / (1.5 + c + 0.5);
        }
        scored.push((rel.clone(), score));
    }
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    scored.into_iter().filter(|(_, s)| *s > 0.0).take(limit).map(|(rel, s)| (rel, s.to_bits())).collect()
}

#[test]
fn search_bm_07() {
    let long = format!("{} filler words about other things entirely", "varroa ".repeat(400));
    let docs = corpus(&[
        ("Chat Export.md", long.as_str()),
        ("Bees/Varroa Mites.md", "How to COUNT and treat them in a hive; count twice."),
        ("Bees/Queen.md", "the queen, the hive, the brood"),
        ("Same A.md", "equal words about a hive"),
        ("Same B.md", "equal words about a hive"),
        ("Ünï.md", "CAFÉ hive İstanbul \u{212a}9 ΣΟΦΟΣ 日本語 hive_9 count"),
        ("Empty.md", ""),
    ]);
    let mut queries: Vec<String> = ["varroa mites", "hive", "the the hive", "count COUNT varroa", "queen brood hive export", "k9 i", "same", "", "nothing here", "caf 9 hive"].map(String::from).into();
    // long queries: few enough different words to be looked for one by one, just more than that, and hundreds
    let have = ["varroa", "mites", "hive", "count", "queen", "brood", "the", "equal", "words", "about", "export", "9"];
    queries.extend([15, 16, 17, 400].map(|n| long_query(&have, n)));
    let mut compared = 0;
    for corpus in [&docs[..], &docs[1..4], &docs[6..]] {
        for q in &queries {
            for limit in [50, 2] {
                let plain = rank_plainly(corpus, q, limit);
                let got: Vec<(String, u64)> = rank(corpus, q, limit).into_iter().map(|(rel, s)| (rel, s.to_bits())).collect();
                assert_eq!(got, plain, "{q:?}");
                compared += plain.len();
            }
        }
    }
    assert!(compared > 100, "{compared} scores compared");
}

#[test]
fn search_bm_08() {
    // 200 documents of 1,000 words out of 5,000; the long query asks for 2,000 different ones
    let docs: Vec<(String, String)> = (0..200).map(|d| (format!("N{d}.md"), (0..1000).map(|i| format!("w{}", (d * 1000 + i) * 7919 % 5000)).collect::<Vec<_>>().join(" "))).collect();
    let long = (0..2000).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    let best = |q: &str| {
        let run = || {
            let clock = std::time::Instant::now();
            assert!(!rank(&docs, q, 50).is_empty());
            clock.elapsed()
        };
        (0..3).map(|_| run()).min().unwrap()
    };
    let (three, many) = (best("w1 w2 w3"), best(&long));
    assert!(many < three * 20, "three words {three:?}, 2,000 words {many:?}");
}

#[test]
fn search_bm_09() {
    // 300 documents that each have three of the query's 2,000 different words, one of them twice
    let docs: Vec<(String, String)> = (0..300).map(|d| (format!("N{d}.md"), format!("w{d} w{} w{} and other words, w{d} again", d + 300, d + 600))).collect();
    let long = (0..2000).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    let (counts, room) = rank_counts(None, &docs, &long);
    assert_eq!(counts, 900, "one count per document and query word it has");
    assert!(room < 300 * 2000 / 100, "room for {room} counts");
    assert_eq!(rank(&docs, &long, 500).len(), 300);
    assert_eq!(rank_counts(None, &docs, "nothing here").0, 0);
}

#[test]
fn search_bm_06() {
    // a long note that repeats a word many times does not beat the short note about that word
    let long = format!("{} filler words about other things entirely", "varroa ".repeat(400));
    assert_eq!(ranked(&[("Chat Export.md", long.as_str()), ("Varroa Mites.md", "how to count and treat them in a hive")], "varroa mites", 5)[0], "Varroa Mites.md");
    // title words count even when the text never repeats them
    assert_eq!(ranked(&[("a.md", "notes on bees"), ("Boiler Service.md", "annual check, booked for spring")], "boiler", 5), ["Boiler Service.md"]);
}

#[test]
fn search_bm_01() {
    assert_eq!(tokenize("Lighthouse-Grid Pipeline!"), ["lighthouse", "grid", "pipeline"]);
}

#[test]
fn search_bm_02() {
    let docs = [("a.md", "the lighthouse grid pipeline ingests outage data"), ("b.md", "an unrelated note about weather patterns")];
    assert_eq!(ranked(&docs, "lighthouse pipeline", 10), ["a.md"]);
}

#[test]
fn search_bm_03() {
    let docs = [("common.md", "the the the the the project project"), ("rare.md", "zephyr appears exactly once here")];
    assert_eq!(ranked(&docs, "zephyr", 10)[0], "rare.md");
}

#[test]
fn search_bm_04() {
    assert!(ranked(&[], "x", 10).is_empty());
    assert!(ranked(&[("a.md", "some words")], "unknown", 10).is_empty());
}

#[test]
fn search_bm_05() {
    let docs: Vec<(&str, &str)> = (0..10).map(|_| ("same.md", "identical shared words")).collect();
    assert_eq!(ranked(&docs, "shared", 3).len(), 3);
}

#[test]
fn search_se_01() {
    let d = mini_vault();
    write_file(d.path(), ".obsidian/notes.md", "hidden");
    let v = open(&d);
    assert!(walk(&v, None).unwrap().iter().all(|(_, rel)| !rel.contains(".obsidian")));
    let claude = walk(&v, Some("Claude")).unwrap();
    assert!(!claude.is_empty() && claude.iter().all(|(_, rel)| rel.starts_with("Claude/")));
}

#[test]
fn search_se_02() {
    let d = mini_vault();
    let rels: Vec<String> = candidates(&open(&d), None, None).unwrap().into_iter().map(|(r, _)| r).collect();
    assert!(rels.contains(&"Projects/Lighthouse Grid.md".into()) && rels.contains(&"Daily.md".into()));
}

fn tagged(d: &tempfile::TempDir, tags: &[&str]) -> Vec<String> {
    let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
    candidates(&open(d), Some(&tags), None).unwrap().into_iter().map(|(r, _)| r).collect()
}

#[test]
fn search_se_03() {
    let d = mini_vault();
    assert_eq!(tagged(&d, &["grid"]), ["Projects/Lighthouse Grid.md"]);
    assert_eq!(tagged(&d, &["GRID"]), ["Projects/Lighthouse Grid.md"]);
    assert!(!tagged(&d, &["grid", "project"]).is_empty());
    assert!(tagged(&d, &["grid", "nope"]).is_empty());
}

#[test]
fn search_se_04() {
    let d = mini_vault();
    write_file(d.path(), "Scalar.md", "---\ntags: solo\n---\n\nBody\n");
    assert_eq!(tagged(&d, &["solo"]), ["Scalar.md"]);
}

#[test]
fn search_se_05() {
    assert!(str_list(Some(&Y::Null)).is_empty());
    assert_eq!(str_list(Some(&Y::Str("one".into()))), ["one"]);
    assert_eq!(str_list(Some(&Y::Seq(vec![Y::Str("a".into()), Y::Int(2)]))), ["a", "2"]);
}

#[test]
fn search_se_06() {
    assert_eq!(body("---\ntags: [x]\n---\n\n# T\n\nBody.\n"), "\n\n# T\n\nBody.\n");
    assert_eq!(body("# T\n\nBody.\n"), "# T\n\nBody.\n");
    assert_eq!(body("---\ntags: [x]\n\nBody.\n"), "---\ntags: [x]\n\nBody.\n");
}

#[test]
fn search_hy_01() {
    let d = mini_vault();
    write_file(d.path(), "Contractors.md", "Outstanding invoices from contractors need review.\n");
    let hits = paths(&hy(&d, &FnEmb(semantic_vec), "who do I owe money to", None, 20));
    assert!(hits.contains(&"Contractors.md".into()), "{hits:?}");
}

#[test]
fn search_hy_02() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let fused = rrf(&[s(&["x", "y", "z"]), s(&["y", "x", "z"])]);
    assert!(fused[0] == "x" || fused[0] == "y");
    assert_eq!(fused[2], "z");
    assert_eq!(rrf(&[s(&["x"]), vec![]]), ["x"]);
    assert!(rrf(&[vec![], vec![]]).is_empty());
    // HY-13: with equal ranks, a generated entity note comes after the note it was extracted from
    let both = s(&["Claude/Graph/Topics/Varroa.md", "Notes/Varroa Mites.md"]);
    assert_eq!(enigma_mcp::search::rrf_weighted(&[both.clone(), both], |r| if r.starts_with("Claude/Graph/") { 0.5 } else { 1.0 })[0], "Notes/Varroa Mites.md");
}

#[test]
fn search_hy_03() {
    let d = mini_vault();
    write_file(d.path(), "Freight.md", "This note is about supply chain freight operations.");
    assert!(paths(&hy(&d, &FnEmb(keyword_vec), "freight", None, 20)).contains(&"Freight.md".into()));
}

#[test]
fn search_hy_04() {
    let d = mini_vault();
    let tags = vec!["grid".to_string()];
    assert_eq!(paths(&hy(&d, &FnEmb(keyword_vec), "e", Some(&tags), 20)), ["Projects/Lighthouse Grid.md"]);
}

#[test]
fn search_hy_05() {
    let notes: Vec<(String, &str)> = (0..5).map(|i| (format!("n{i}.md"), "shared keyword here")).collect();
    let refs: Vec<(&str, &str)> = notes.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let d = vault_with(&refs);
    assert_eq!(hy(&d, &FnEmb(keyword_vec), "keyword", None, 2).len(), 2);
}

#[test]
fn search_hy_06() {
    let d = mini_vault();
    assert!(hy(&d, &FnEmb(keyword_vec), "zzzznomatch", None, 20).is_empty());
}

#[test]
fn search_hy_07() {
    let d = vault_with(&[("aaa.md", "an important announcement was made"), ("zzz.md", "the port of hamburg is busy")]);
    let hits = paths(&hy(&d, &FnEmb(keyword_vec), "port", None, 20));
    assert!(hits.contains(&"zzz.md".into()) && !hits.contains(&"aaa.md".into()));
}

#[test]
fn search_hy_08() {
    assert_eq!(excerpt("---\ntags: [x]\n---\n\n# Title Line\n\nReal content here.\n", "n.md", "unrelated"), "# Title Line");
}

#[test]
fn search_hy_09() {
    let t = "---\ntags: [billing]\n---\n\nInvoice for the billing cycle.\n";
    assert_eq!(excerpt(t, "n.md", "billing"), "Invoice for the billing cycle.");
}

#[test]
fn search_hy_10() {
    assert_eq!(excerpt("---\ntags: [x]\n---\n", "n.md", "query"), "");
}

#[test]
fn search_hy_11() {
    assert_eq!(excerpt("anything", "Claude/Sessions/Weekly Review.md", "weekly"), "(title match)");
}

#[test]
fn search_hy_12() {
    let d = mini_vault();
    write_file(d.path(), "Bills.md", "---\ntags: [money]\n---\n\nPay the outstanding invoice soon.\nSecond line.\n");
    let hits = hy(&d, &FnEmb(semantic_vec), "who do I owe", None, 20);
    let bills = hits.iter().find(|h| h["path"] == "Bills.md").unwrap();
    assert_eq!(bills["excerpt"], "Pay the outstanding invoice soon.");
}

// ------------------------------------------------------------- vectors

fn sc_line(rel: &str, vec: &str, at: f64) -> String {
    format!(r#""smart_sources:{rel}": {{"path": "{rel}", "embeddings": {{"TaylorAI/bge-micro-v2": {{"vec": {vec}}}}}, "last_embed": {{"at": {at}}}}},"#)
}

fn write_sc(root: &Path, lines: &[String]) {
    write_file(root, ".smart-env/multi/notes.ajson", &(lines.join("\n") + "\n"));
}

const FUTURE: f64 = 4_000_000_000_000.0;

fn vec_of(vs: &[(String, Vec<f64>)], rel: &str) -> Vec<f64> {
    vs.iter().find(|(r, _)| r == rel).unwrap().1.clone()
}

#[test]
fn search_em_01() {
    let d = mini_vault();
    let lines: Vec<String> = walk(&open(&d), None)
        .unwrap()
        .iter()
        .map(|(_, rel)| sc_line(rel, if rel == "Daily.md" { "[1, 2]" } else { "[3, 4]" }, FUTURE))
        .collect();
    write_sc(d.path(), &lines);
    let (state, emb) = (tempfile::tempdir().unwrap(), LenEmb::default());
    let vs = note_vectors(&open(&d), state.path(), &emb, None, true).unwrap();
    assert_eq!(vec_of(&vs, "Daily.md"), [1.0, 2.0]);
    assert_eq!(emb.texts.load(Ordering::SeqCst), 0);
}

#[test]
fn search_em_02() {
    let d = mini_vault();
    write_sc(d.path(), &[sc_line("Daily.md", "[1, 2]", 0.0)]);
    let (state, emb) = (tempfile::tempdir().unwrap(), LenEmb::default());
    let vs = note_vectors(&open(&d), state.path(), &emb, None, true).unwrap();
    let daily = read(&d, "Daily.md");
    assert_eq!(vec_of(&vs, "Daily.md"), [daily.chars().count() as f64, 0.0]);
    assert!(emb.texts.load(Ordering::SeqCst) > 0);
}

#[test]
fn search_em_03() {
    let d = mini_vault();
    let (state, emb) = (tempfile::tempdir().unwrap(), LenEmb::default());
    let n = walk(&open(&d), None).unwrap().len();
    note_vectors(&open(&d), state.path(), &emb, None, true).unwrap();
    assert_eq!(emb.texts.load(Ordering::SeqCst), n);
    note_vectors(&open(&d), state.path(), &emb, None, true).unwrap();
    assert_eq!(emb.texts.load(Ordering::SeqCst), n);
}

#[test]
fn search_em_04() {
    let d = mini_vault();
    let cold = tempfile::tempdir().unwrap();
    assert!(!stale_notes(&open(&d), cold.path()).unwrap().is_empty());
    assert!(!fallback_path(cold.path()).exists());
    let state = tempfile::tempdir().unwrap();
    note_vectors(&open(&d), state.path(), &LenEmb::default(), None, true).unwrap();
    assert!(stale_notes(&open(&d), state.path()).unwrap().is_empty());
    write_file(d.path(), "Daily.md", "# Daily\n\nEdited.\n");
    assert_eq!(stale_notes(&open(&d), state.path()).unwrap(), ["Daily.md"]);
}

fn entry(v: f64) -> Entry {
    Entry { hash: "h".into(), vec: vec![v, 0.5] }
}

#[test]
fn search_em_05() {
    let state = tempfile::tempdir().unwrap();
    let path = fallback_path(state.path());
    let mut a = Cache::new();
    a.insert("a.md".into(), entry(1.0));
    save_cache(&path, &a).unwrap();
    assert_eq!(load_cache(&path), a);
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"a.md": {"hash": "h", "vec": [1.0, 0.5]}}"#);
    let mut b = Cache::new();
    b.insert("b.md".into(), entry(2.0));
    b.insert("c.md".into(), entry(3.0));
    fs::write(&path, serde_json::to_string(&b).unwrap()).unwrap();
    fs::File::options().write(true).open(&path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(2_000_000_000)).unwrap();
    assert_eq!(load_cache(&path), b);
    let mut loaded = load_cache(&path);
    loaded.insert("x.md".into(), entry(9.0));
    assert_eq!(load_cache(&path), b);
    fs::write(&path, "{corrupt").unwrap();
    assert!(load_cache(&path).is_empty());
}

#[test]
fn search_em_06() {
    faults::reset();
    let state = tempfile::tempdir().unwrap();
    let path = fallback_path(state.path());
    let mut old = Cache::new();
    old.insert("a.md".into(), entry(1.0));
    save_cache(&path, &old).unwrap();
    let mut new = old.clone();
    new.insert("b.md".into(), entry(2.0));
    faults::arm("cache_rename", Fault::Os(13), 1);
    assert_eq!(save_cache(&path, &new).unwrap_err().kind, Kind::IoError);
    let names: Vec<String> = fs::read_dir(state.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
    assert_eq!(names, ["fallback_embeddings.json"]);
    assert_eq!(load_cache(&path), old);
}

#[test]
fn search_em_07() {
    let d = mini_vault();
    let state = tempfile::tempdir().unwrap();
    let vs = note_vectors(&open(&d), state.path(), &LenEmb::default(), None, false).unwrap();
    assert!(!vs.is_empty());
    assert!(!fallback_path(state.path()).exists());
}

// ------------------------------------------------------ Smart Connections

fn set_mtime(path: &Path, secs: u64) {
    fs::File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
}

#[test]
fn search_sc_01() {
    let d = mini_vault();
    set_mtime(&d.path().join("Daily.md"), 1_700_000_000);
    set_mtime(&d.path().join("Claude/Index.md"), 1_700_000_000);
    write_sc(
        d.path(),
        &[sc_line("Daily.md", "[0.1, 0.2, 0.3]", 1_700_000_001_000.0), sc_line("Claude/Index.md", "[1]", 1_699_999_999_000.0)],
    );
    let sc = smart_vectors(d.path());
    assert_eq!(sc["Daily.md"], ScVec { vec: vec![0.1, 0.2, 0.3], fresh: true });
    assert!(!sc["Claude/Index.md"].fresh);
}

#[test]
fn search_sc_02() {
    let d = mini_vault();
    write_sc(d.path(), &[sc_line("Daily.md", "[1]", FUTURE), sc_line("Daily.md", "[2]", FUTURE)]);
    assert_eq!(smart_vectors(d.path())["Daily.md"].vec, [2.0]);
}

#[test]
fn search_sc_03() {
    let d = mini_vault();
    assert!(smart_vectors(d.path()).is_empty());
}

#[test]
fn search_sc_04() {
    let d = mini_vault();
    let block = r#""smart_blocks:Daily.md#Daily": {"path": "Daily.md", "embeddings": {"TaylorAI/bge-micro-v2": {"vec": [9]}}, "last_embed": {"at": 4000000000000}},"#;
    write_sc(d.path(), &[block.to_string(), sc_line("Daily.md", "[1]", FUTURE)]);
    let sc = smart_vectors(d.path());
    assert_eq!(sc.keys().collect::<Vec<_>>(), ["Daily.md"]);
    assert_eq!(sc["Daily.md"].vec, [1.0]);
}

// ------------------------------------------------ review fixes (Step A)

#[test]
fn walk_skips_symlinks_that_leave_the_vault() {
    let d = mini_vault();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.md"), "- [ ] SECRET-TOKEN-123 secretword\n").unwrap();
    symlink(outside.path().join("secret.md"), &d.path().join("leak.md"));
    symlink(outside.path(), &d.path().join("Outside"));
    symlink("Daily.md", &d.path().join("alias.md"));
    let v = open(&d);
    let rels: Vec<String> = walk(&v, None).unwrap().into_iter().map(|(_, r)| r).collect();
    assert!(rels.contains(&"alias.md".into()), "in-vault symlinks are still walked");
    assert!(!rels.iter().any(|r| r == "leak.md" || r.starts_with("Outside")));
    let tasks = enigma_mcp::notes::list_tasks(&v, true, None).unwrap();
    assert!(!serde_json::to_string(&tasks).unwrap().contains("SECRET"));
    let hits = hy(&d, &FnEmb(keyword_vec), "secretword", None, 20);
    assert!(paths(&hits).iter().all(|p| p != "leak.md"));
    assert!(!serde_json::to_string(&hits).unwrap().contains("SECRET"));
}

#[test]
fn embedding_order_and_batching_do_not_change_vectors() {
    let bge = enigma_mcp::embed::Bge::load().unwrap();
    let texts: Vec<String> = (0..40).map(|i| format!("note {i} {}", "word ".repeat((i * 37) % 300))).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let mut rev = refs.clone();
    rev.reverse();
    let a = bge.embed(&refs).unwrap();
    let mut b = bge.embed(&rev).unwrap();
    b.reverse();
    let close = |x: &[f64], y: &[f64]| x.iter().zip(y).all(|(p, q)| (p - q).abs() < 1e-5);
    assert!(a.iter().zip(&b).all(|(x, y)| close(x, y)));
    for i in [0, 7, 39] {
        let single = bge.embed(&[refs[i]]).unwrap();
        assert!(close(&single[0], &a[i]), "text {i} differs from its unbatched vector");
    }
}

#[cfg(unix)]
#[test]
fn search_private_state() {
    // vectors are derived from private notes: the cache file and a new state dir are owner-only
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("fallback_embeddings.json");
    enigma_mcp::search::save_cache(&path, &Default::default()).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let fresh = d.path().join("state");
    enigma_mcp::config::owner_only(d.path(), 0o755).unwrap();
    // state_dir is driven by the environment, so the helper is checked directly here
    std::fs::create_dir(&fresh).unwrap();
    enigma_mcp::config::owner_only(&fresh, 0o700).unwrap();
    assert_eq!(std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777, 0o700);
}

/// BM-10's corpus: titles, repeated words, and a query that asks some words twice.
fn bm_10_docs() -> Vec<(String, String)> {
    let words = ["freight", "harbour", "pilot", "tide", "buoy", "lens", "ship", "quay", "crane", "dock"];
    (0..40)
        .map(|d| {
            let text: Vec<&str> = (0..(d % 7 + 3)).map(|i| words[(d * 3 + i * i) % words.len()]).collect();
            (format!("Notes/{} {d}.md", words[d % words.len()]), text.join(" "))
        })
        .collect()
}

#[test]
fn search_bm_10() {
    // CR026: rank's scores are the same bit for bit, for a short query and one past LOOKED_THROUGH
    let docs = bm_10_docs();
    let long: String = (0..40).map(|i| format!("x{i} ")).collect::<String>() + "harbour freight pilot harbour crane";
    // the sha256 of each result's {(path, score bits)} list, taken before the change
    let want = [
        ("freight harbour freight pilot zeta harbour", 36, "82b296f5264da29c8d99cf58c83878a6ffc4d853d7a429039967fa1ddf6054e0"),
        (long.as_str(), 38, "10bcc05036547640f5803383c847acd6c812fadb77e66a7d8306ddf8f206d825"),
    ];
    for (q, n, hash) in want {
        let got: Vec<(String, u64)> = rank(&docs, q, 100).into_iter().map(|(p, s)| (p, s.to_bits())).collect();
        assert_eq!((got.len(), enigma_mcp::store::sha256_hex(format!("{got:?}").as_bytes()).as_str()), (n, hash), "{q:?}: {got:?}");
    }
}

#[test]
fn search_bm_11() {
    // CR026: 100,000 one-word documents: a 5,000-word query costs about what a 3-word one does, not 5,000 times more
    let docs: Vec<(String, String)> = (0..100_000).map(|d| (format!("N{d}.md"), format!("w{}", d % 7000))).collect();
    let long = (0..5000).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    let best = |q: &str| {
        let run = || {
            let clock = std::time::Instant::now();
            assert!(!rank(&docs, q, 50).is_empty());
            clock.elapsed()
        };
        (0..2).map(|_| run()).min().unwrap()
    };
    let (three, many) = (best("w1 w2 w3"), best(&long));
    assert!(many < three * 20, "three words {three:?}, 5,000 words {many:?}");
}
