//! acceptance/note_lane.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use common::write_file;
use enigma_mcp::search::{self, Hints};
use enigma_mcp::switches::Switches;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The small model's stand-in: counts its calls and fails on every one.
#[derive(Default)]
struct NeverAsk(AtomicUsize);

impl enigma_mcp::embed::Embedder for NeverAsk {
    fn embed(&self, _: &[&str]) -> enigma_mcp::error::Result<Vec<Vec<f64>>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(enigma_mcp::error::Error::vault("the small model was asked"))
    }
}

fn set(f: &Fix, sw: Value) {
    std::fs::write(f.rig.state.join("switches.json"), common::lite_with(sw).to_string()).unwrap();
}

fn and(sw: &Value, key: &str, value: &str) -> Value {
    let mut sw = sw.clone();
    sw[key] = json!(value);
    sw
}

fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().map(|h| h["path"].as_str().unwrap()).collect()
}

fn whys(hits: &[Value], path: &str) -> Vec<String> {
    hits.iter().find(|h| h["path"] == path).map_or(vec![], |h| h["why"].as_array().unwrap().iter().map(|w| w.as_str().unwrap().to_string()).collect())
}

/// One search through search_brain's path with its own embedder.
fn brain(f: &Fix, emb: &dyn enigma_mcp::embed::Embedder, query: &str, tags: Option<&[String]>, folder: Option<&str>, hints: &Hints) -> Vec<Value> {
    let v = Vault::open(f.vault.path()).unwrap();
    search::hybrid_with(&v, &f.rig.state, emb, query, tags, folder, 50, hints).unwrap()
}

/// A chat and a note the night read as they are now, a note changed since, and a note it never read.
fn fix() -> Fix {
    let mut f = Fix::new(&[
        ("Chats/Sea.md", &three_chat()),
        ("Projects/Freight.md", "---\ntags: [harbour]\n---\n\n# Freight\n\nfreight rates for the harbour pilot\n"),
        ("Projects/Changed.md", "# Changed\n\nrates of the harbour\n"),
        ("Unread.md", "# Unread\n\nfreight rates nobody embedded\n"),
    ]);
    f.serve();
    let model = f.model();
    f.store("Chats/Sea.md", &model, &[("t5", &Q)]);
    f.store_or("Projects/Freight.md", &model, &[], &NEAR);
    f.store_or("Projects/Changed.md", &model, &[], &Q);
    write_file(f.vault.path(), "Projects/Changed.md", "# Changed\n\nrates of the harbour, rewritten today\n");
    f
}

#[test]
fn note_lane_nl_01() {
    let d = tempfile::tempdir().unwrap();
    common::lite(d.path());
    assert!(!Switches::load(d.path()).on("note_lane"));
    let switch = |args: &[&str]| {
        let out = std::process::Command::new(common::bin()).arg("switch").args(args).env("ENIGMA_STATE_DIR", d.path()).env_remove("ENIGMA_VAULT_PATH").output().unwrap();
        (out.status.code().unwrap(), serde_json::from_slice::<Value>(&out.stdout).unwrap_or(Value::Null))
    };
    assert_eq!(switch(&[]).1["note_lane"], "off");
    // the mode sets note_lane (22 §1): `switch` refuses it, a file written by hand still turns it on
    assert_eq!(switch(&["note_lane", "on"]).0, 2);
    std::fs::write(d.path().join("switches.json"), r#"{"mode": "lite", "note_lane": "on"}"#).unwrap();
    assert_eq!(switch(&[]).1["note_lane"], "on");
}

#[test]
fn note_lane_nl_02() {
    let mut f = fix();
    let small = common::FnEmb(common::keyword_vec);
    for router in ["off", "shadow", "on", "all"] {
        let sw = json!({"search_lane": "on", "router": router});
        for query in ["freights", "harbour pilot", "rates", "zzz"] {
            set(&f, sw.clone());
            let without = brain(&f, &small, query, None, None, &Hints::default());
            set(&f, and(&sw, "note_lane", "off"));
            assert_eq!(brain(&f, &small, query, None, None, &Hints::default()), without, "router {router}, {query:?}");
        }
    }
    // the two notices the switch changes when it is on (35 §1 step 5) are as before with it off
    f.helper.take().unwrap().stop();
    let failing = NeverAsk::default();
    let media = Hints { scope: Some("media".into()), after: None, before: None };
    for sw in [json!({"search_lane": "on"}), json!({"search_lane": "on", "note_lane": "off"})] {
        set(&f, sw.clone());
        let hits = brain(&f, &failing, "freight rates", None, None, &Hints::default());
        let both = "meaning search with the small model was not used: the small model was asked; meaning search over passages was not used: no model server is running";
        assert_eq!(hits[0]["notice"], both, "{sw}");
        let hits = brain(&f, &failing, "harbour pilot", None, None, &media);
        assert_eq!(hits[0]["notice"], "media search was not used: no model server is running", "{sw}");
    }
}

#[test]
fn note_lane_nl_03() {
    let f = fix();
    let tags = vec!["harbour".to_string()];
    let hint = |scope: Option<&str>, after: Option<&str>| Hints { scope: scope.map(String::from), after: after.map(String::from), before: None };
    // 04 §9 rule 3: only a note settled this long is kept, so the cached path is used
    std::thread::sleep(enigma_mcp::note_cache::SETTLED + std::time::Duration::from_millis(100));
    let rows = ["off", "shadow", "on", "all"].iter().flat_map(|r| [("on", *r, "off"), ("on", *r, "on")]).chain([("shadow", "on", "off"), ("shadow", "off", "on")]);
    for (lane, router, cache) in rows {
        {
            set(&f, json!({"search_lane": lane, "router": router, "search_cache": cache, "note_lane": "on"}));
            let emb = NeverAsk::default();
            let case = format!("passage lane {lane}, router {router}, cache {cache}");
            for query in ["freights", "harbour pilot", "freight", "zzz"] {
                let runs = [
                    brain(&f, &emb, query, None, None, &Hints::default()),
                    brain(&f, &emb, query, None, Some("Projects"), &Hints::default()),
                    brain(&f, &emb, query, Some(&tags), None, &Hints::default()),
                    brain(&f, &emb, query, None, None, &hint(Some("chats"), None)),
                    brain(&f, &emb, query, None, None, &hint(Some("media"), None)),
                    brain(&f, &emb, query, None, None, &hint(Some("archive"), None)),
                    brain(&f, &emb, query, None, None, &hint(None, Some("2026-01-01"))),
                ];
                for hits in &runs {
                    assert!(hits.iter().all(|h| !h["notice"].as_str().is_some_and(|n| n.contains("small model"))), "{case}, {query:?}: {hits:?}");
                }
            }
            assert_eq!(emb.0.load(Ordering::SeqCst), 0, "{case}: the small model is never asked");
            assert!(!f.rig.state.join("fallback_embeddings.json").exists(), "{case}: no small-model vector is written");
            if router == "all" && lane == "on" {
                // "freights" is no word of any note: a meaning place comes from the store alone
                let hits = brain(&f, &emb, "freights", None, None, &Hints::default());
                assert!(whys(&hits, "Projects/Freight.md").contains(&"meaning".to_string()), "{case}: {hits:?}");
                for unread in ["Projects/Changed.md", "Unread.md"] {
                    assert!(!whys(&hits, unread).contains(&"meaning".to_string()), "{case}: {unread} has no fresh row: {hits:?}");
                }
                let hits = brain(&f, &emb, "freight", None, None, &Hints::default());
                let w = whys(&hits, "Unread.md");
                assert!(w.contains(&"words".to_string()) && !w.contains(&"meaning".to_string()) && !w.contains(&"passages".to_string()), "{case}: found by its words: {hits:?}");
            }
        }
    }
}

#[test]
fn note_lane_nl_04() {
    let mut f = fix();
    let emb = NeverAsk::default();
    let notices = |hits: &[Value]| hits.iter().filter_map(|h| h["notice"].as_str().map(String::from)).collect::<Vec<_>>();
    let check = |f: &Fix, sw: Value, reason: &str| {
        set(f, sw.clone());
        let hits = brain(f, &emb, "freight rates", None, None, &Hints::default());
        assert!(!hits.is_empty(), "{sw}: found by words");
        assert!(hits.iter().all(|h| !h.get("why").is_some_and(|w| w.as_array().unwrap().contains(&json!("meaning")))), "{sw}: {hits:?}");
        let n = notices(&hits);
        assert_eq!(n.len(), 1, "{sw}: {hits:?}");
        assert!(n[0].starts_with("meaning search was not used: ") && n[0].contains(reason) && !n[0].contains("over passages"), "{sw}: {n:?}");
        assert_eq!(hits.iter().position(|h| h.get("notice").is_some()), Some(0), "{sw}");
    };
    for router in ["off", "shadow", "on", "all"] {
        check(&f, json!({"note_lane": "on", "router": router}), "the passage lane is off");
    }
    std::fs::rename(f.rig.state.join(enigma_mcp::store::FILE), f.rig.state.join("away.db")).unwrap();
    for router in ["off", "on", "all"] {
        check(&f, json!({"search_lane": "on", "note_lane": "on", "router": router}), "there is no passage store yet");
    }
    std::fs::rename(f.rig.state.join("away.db"), f.rig.state.join(enigma_mcp::store::FILE)).unwrap();
    // a store that cannot be read: written aside and renamed over it, so it is another file
    std::fs::rename(f.rig.state.join(enigma_mcp::store::FILE), f.rig.state.join("away.db")).unwrap();
    std::fs::write(f.rig.state.join("bad.db"), "not a database, not even close to one, and longer than a header").unwrap();
    std::fs::rename(f.rig.state.join("bad.db"), f.rig.state.join(enigma_mcp::store::FILE)).unwrap();
    for router in ["off", "on", "all"] {
        check(&f, json!({"search_lane": "on", "note_lane": "on", "router": router}), "the passage store cannot be read");
    }
    std::fs::rename(f.rig.state.join("away.db"), f.rig.state.join(enigma_mcp::store::FILE)).unwrap();
    f.helper.take().unwrap().stop();
    for router in ["off", "on", "all"] {
        check(&f, json!({"search_lane": "on", "note_lane": "on", "router": router}), "no model server is running");
    }
    assert_eq!(emb.0.load(Ordering::SeqCst), 0);
}

#[test]
fn note_lane_nl_05() {
    // 55 chats the night read, each a little further from the query; one changed since, one never read
    let turns = chat(&["tide one", "tide two", "tide three"]);
    let names: Vec<String> = (0..55).map(|i| format!("Chats/c{i:02}.md")).collect();
    let mut notes: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), turns.as_str())).collect();
    notes.extend([("Chats/stale.md", turns.as_str()), ("Unread.md", "# Unread\n\ntide\n")]);
    let mut f = Fix::new(&notes);
    f.serve();
    let model = f.model();
    for (i, n) in names.iter().enumerate() {
        let a = 0.2 + (i * 37 % 55) as f32 / 70.0;
        // the best row and the mean disagree, so the store lane's shape decides places beyond the fifty
        let best = [a, (1.0 - a * a).sqrt(), 0.0, 0.0];
        let rest = [(i % 7) as f32 / 10.0, 0.9, 0.0, 0.0];
        f.store_or(n, &model, &[("t1", &best)], &rest);
    }
    f.store_or("Chats/stale.md", &model, &[], &Q);
    write_file(f.vault.path(), "Chats/stale.md", &chat(&["tide one", "tide two", "changed"]));
    let v = Vault::open(f.vault.path()).unwrap();
    let small = common::FnEmb(common::keyword_vec);
    let archived = HashSet::new();
    let measured = |q: Option<(&str, &[f32])>, corpus: &HashSet<&str>| {
        q.map_or(vec![], |(m, q)| enigma_mcp::search_check::store_lane(f.vault.path(), &f.rig.state, &archived, m, q, corpus, enigma_mcp::search_check::Shape::Mean).0)
    };
    let nothing = |_: Option<(&str, &[f32])>, _: &HashSet<&str>| Vec::<String>::new();
    let mut decided = 0;
    for router in ["off", "on"] {
        for query in ["tide", "zzz", "tide three"] {
            set(&f, json!({"search_lane": "on", "router": router}));
            let arm = search::hybrid_meaning(&v, &f.rig.state, &small, query, None, None, 100, Some(&measured)).unwrap();
            set(&f, json!({"search_lane": "on", "router": router, "note_lane": "on"}));
            let product = search::hybrid_meaning(&v, &f.rig.state, &NeverAsk::default(), query, None, None, 100, None).unwrap();
            assert_eq!(product, arm, "router {router}, {query:?}");
            set(&f, json!({"search_lane": "on", "router": router}));
            let empty = search::hybrid_meaning(&v, &f.rig.state, &small, query, None, None, 100, Some(&nothing)).unwrap();
            decided += usize::from(paths(&empty) != paths(&product));
        }
    }
    assert!(decided > 0, "the note lane decides some places");
}

#[test]
fn note_lane_nl_10() {
    let f = fix();
    set(&f, json!({"search_lane": "on", "router": "all", "note_lane": "on"}));
    let emb = NeverAsk::default();
    let meaning = |hits: &[Value], path: &str| whys(hits, path).contains(&"meaning".to_string());
    let hits = brain(&f, &emb, "freights", None, None, &Hints::default());
    assert!(meaning(&hits, "Chats/Sea.md") && meaning(&hits, "Projects/Freight.md"), "t5 lies at the query: {hits:?}");
    // 29 §1: the chat's one near exchange, listed and not ticked
    write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Sea#t5]] 2026-11-18\n");
    let hits = brain(&f, &emb, "freights", None, None, &Hints::default());
    assert!(!meaning(&hits, "Chats/Sea.md"), "an archived exchange gives no meaning place: {hits:?}");
    assert!(meaning(&hits, "Projects/Freight.md"), "{hits:?}");
    assert_eq!(emb.0.load(Ordering::SeqCst), 0);
}

#[test]
fn note_lane_nl_11() {
    let f = fix();
    let model = f.model();
    // a chat whose passages lie away from the query, with a search key at the query on its second exchange
    write_file(f.vault.path(), "Chats/Keyed.md", &chat(&["tide one", "tide two", "tide three", "tide four"]));
    f.store("Chats/Keyed.md", &model, &[]);
    let key = enigma_mcp::store::key_hash(&model, "freights at sea");
    let mut s = enigma_mcp::store::Store::open(&f.rig.state).unwrap();
    s.put_keys("Chats/Keyed.md", "t3", &[("question".into(), "freights at sea".into(), key.clone())]).unwrap();
    s.put_vector(&key, &model, &Q).unwrap();
    drop(s);
    set(&f, json!({"search_lane": "on", "router": "all", "note_lane": "on", "search_keys": "on"}));
    let emb = NeverAsk::default();
    let hits = brain(&f, &emb, "freights", None, None, &Hints::default());
    let keyed = hits.iter().find(|h| h["path"] == "Chats/Keyed.md").expect("found by its key");
    assert_eq!(keyed["anchors"][0], "t3", "the key points at its exchange: {keyed}");
    assert_eq!(keyed["why"], json!(["passages", "keys"]), "a key row gives no meaning place: {keyed}");
    assert!(whys(&hits, "Projects/Freight.md").contains(&"meaning".to_string()), "{hits:?}");
    assert_eq!(emb.0.load(Ordering::SeqCst), 0);
}

/// An extractor that finds nothing.
struct Nothing;

impl enigma_mcp::extractor::Extract for Nothing {
    fn extract(&self, _: &str, _: &str) -> enigma_mcp::error::Result<enigma_mcp::graph::Extraction> {
        Ok(Default::default())
    }
}

/// "orbit" only → [1,0]; "recipe" only → [0,1]; both or neither → [0.7,0.7] (as acceptance/organizer.yaml).
fn cluster(t: &str) -> Vec<f64> {
    match (t.contains("orbit"), t.contains("recipe")) {
        (true, false) => vec![1.0, 0.0],
        (false, true) => vec![0.0, 1.0],
        _ => vec![0.7, 0.7],
    }
}

#[test]
fn note_lane_nl_06() {
    let note_lane = |st: &std::path::Path, on: &str| std::fs::write(st.join("switches.json"), json!({"mode": "lite", "note_lane": on}).to_string()).unwrap();
    // the index step
    let d = common::mini_vault();
    let st = tempfile::tempdir().unwrap();
    common::lite(st.path());
    note_lane(st.path(), "on");
    let emb = NeverAsk::default();
    let opts = enigma_mcp::indexer::Options::default();
    enigma_mcp::indexer::run(&common::open(&d), st.path(), &Nothing, Some(&emb), &opts, &common::now()).unwrap();
    assert_eq!(emb.0.load(Ordering::SeqCst), 0, "the index step never asks the small model");
    assert!(!search::fallback_path(st.path()).exists());
    note_lane(st.path(), "off");
    assert!(enigma_mcp::indexer::run(&common::open(&d), st.path(), &Nothing, Some(&emb), &opts, &common::now()).is_err(), "off: it asks as before");
    // the organizer's refresh after a move
    for (on, kept) in [("on", false), ("off", true)] {
        let d = common::vault_with(&[
            ("02 - Orbit/Probe Ops.md", "orbit telemetry anomaly research"),
            ("02 - Orbit/CubeSat.md", "orbit conference cubesat"),
            ("02 - Orbit/Signals.md", "orbit lstm telemetry"),
            ("05 - Kitchen/Levain.md", "recipe starter flour"),
            ("05 - Kitchen/Pho.md", "recipe broth noodles"),
            ("Loose Orbit Note.md", "orbit transfer telemetry note"),
        ]);
        let st = tempfile::tempdir().unwrap();
        common::lite(st.path());
        note_lane(st.path(), on);
        let r = enigma_mcp::organizer::run(&common::open(&d), st.path(), &common::FnEmb(cluster), true, None, &common::now()).unwrap();
        assert_eq!(r["cache_rebuilt"], true, "{on}: {r}");
        let cache = search::load_cache(&search::fallback_path(st.path()));
        assert_eq!(cache.contains_key("02 - Orbit/Loose Orbit Note.md"), kept, "{on}: {:?}", cache.keys().collect::<Vec<_>>());
    }
    // enigma-mcp index with no small model on disk
    let fake = common::fake_codex_dir();
    let empty = tempfile::tempdir().unwrap();
    for (on, ok) in [("on", true), ("off", false)] {
        let d = common::mini_vault();
        let st = tempfile::tempdir().unwrap();
        common::lite(st.path());
        note_lane(st.path(), on);
        let mut cmd = std::process::Command::new(common::bin());
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_")) {
            cmd.env_remove(k);
        }
        let o = cmd
            .args(["index", d.path().to_str().unwrap()])
            .env("ENIGMA_STATE_DIR", st.path())
            .env("PATH", common::sandbox_path(fake.path()))
            .env("HF_HUB_CACHE", empty.path())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.success(), ok, "{on}: {said}");
        assert!(ok || said.contains("cannot load embedding model"), "{on}: {said}");
    }
}

#[test]
fn note_lane_nl_07() {
    let d = common::mini_vault();
    let st = tempfile::tempdir().unwrap();
    let v = common::open(&d);
    search::note_vectors(&v, st.path(), &common::FnEmb(common::keyword_vec), None, true).unwrap();
    write_file(d.path(), "Daily.md", "# Daily\n\nChanged since it was embedded.\n");
    let none = serde_json::Map::new();
    for (on, stale, part) in [("on", json!("not applicable"), "stale_embeddings not applicable |"), ("off", json!(1), "stale_embeddings 1 ⚠")] {
        std::fs::write(st.path().join("switches.json"), json!({"note_lane": on}).to_string()).unwrap();
        let health = enigma_mcp::librarian::health(&v, st.path(), &none, &none, &none);
        assert_eq!(health["stale_embeddings"], stale, "{on}");
        let result = json!({"last_sweep": "2026-07-09 12:00:00", "applied": true, "steps": {}, "health": health, "errors": {}});
        let report = enigma_mcp::librarian::report_section(&result, &common::now());
        let line = report.lines().find(|l| l.starts_with("- health: ")).unwrap();
        assert!(line.contains(part), "{on}: {line}");
    }
}

#[test]
fn note_lane_nl_08() {
    let st = tempfile::tempdir().unwrap();
    let lanes = |mut sw: Value| {
        // documents is on by default (22 §1); these lines are read without it
        sw.as_object_mut().unwrap().entry("documents").or_insert(json!("off"));
        std::fs::write(st.path().join("switches.json"), common::lite_with(sw).to_string()).unwrap();
        search::lanes_line(st.path())
    };
    let scopes = "router on; scopes chats, media, archive";
    assert_eq!(lanes(json!({"router": "on", "search_lane": "on", "note_lane": "on"})), format!("words, meaning from the store, passages; {scopes}"));
    assert_eq!(lanes(json!({"router": "on", "search_lane": "shadow", "note_lane": "on"})), format!("words, meaning from the store; {scopes}"));
    assert_eq!(lanes(json!({"router": "on", "note_lane": "on"})), format!("words; {scopes}"));
    assert_eq!(lanes(json!({"router": "on", "search_lane": "on", "note_lane": "off"})), format!("words, meaning, passages; {scopes}"));
}

#[test]
fn note_lane_nl_09() {
    let d = common::vault_with(&[("Notes/A.md", "alpha content"), ("Notes/B.md", "beta content")]);
    let g = tempfile::tempdir().unwrap();
    let golden = g.path().join("g.yaml");
    std::fs::write(&golden, "- {id: q1, query: alpha, expect: [Notes/A.md]}\n").unwrap();
    let empty = tempfile::tempdir().unwrap();
    for (on, ok) in [("on", true), ("off", false)] {
        let st = tempfile::tempdir().unwrap();
        std::fs::write(st.path().join("switches.json"), json!({"note_lane": on}).to_string()).unwrap();
        let mut cmd = std::process::Command::new(common::bin());
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_")) {
            cmd.env_remove(k);
        }
        let o = cmd
            .args(["evals", "--vault", d.path().to_str().unwrap(), "--golden", golden.to_str().unwrap(), "--no-history"])
            .env("ENIGMA_STATE_DIR", st.path())
            .env("HF_HUB_CACHE", empty.path())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&o.stderr);
        let out = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.success(), ok, "{on}: {said}{out}");
        assert!(ok || said.contains("cannot load embedding model"), "{on}: {said}");
        // the report (13 §6.1): q1 found first by its words, and the totals line
        assert!(!ok || (out.lines().any(|l| l.split_whitespace().eq(["q1", "1", "1.00"])) && out.trim_end().ends_with("MRR 1.00")), "{on}: {out}");
    }
}
