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
    std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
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
    assert!(!Switches::load(d.path()).on("note_lane"));
    let switch = |args: &[&str]| {
        let out = std::process::Command::new(common::bin()).arg("switch").args(args).env("ENIGMA_STATE_DIR", d.path()).env_remove("ENIGMA_VAULT_PATH").output().unwrap();
        (out.status.code().unwrap(), serde_json::from_slice::<Value>(&out.stdout).unwrap_or(Value::Null))
    };
    assert_eq!(switch(&[]).1["note_lane"], "off");
    assert_eq!(switch(&["note_lane", "on"]), (0, switch(&[]).1));
    assert_eq!(switch(&[]).1["note_lane"], "on");
    assert_eq!(switch(&["note_lane", "maybe"]).0, 2);
}

#[test]
fn note_lane_nl_02() {
    let f = fix();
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
}

#[test]
fn note_lane_nl_03() {
    let f = fix();
    let tags = vec!["harbour".to_string()];
    let hint = |scope: Option<&str>, after: Option<&str>| Hints { scope: scope.map(String::from), after: after.map(String::from), before: None };
    for router in ["off", "shadow", "on", "all"] {
        for cache in ["off", "on"] {
            set(&f, json!({"search_lane": "on", "router": router, "search_cache": cache, "note_lane": "on"}));
            let emb = NeverAsk::default();
            let case = format!("router {router}, cache {cache}");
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
            if router == "all" {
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
    f.helper.take().unwrap().stop();
    for router in ["off", "on", "all"] {
        check(&f, json!({"search_lane": "on", "note_lane": "on", "router": router}), "");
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
