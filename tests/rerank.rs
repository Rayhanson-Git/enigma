//! acceptance/rerank.yaml
mod common;
use common::fake_server::{Rig, alive, gone};
use common::lane_rig::{Fix, chat};
use common::write_file;
use enigma_mcp::helper;
use enigma_mcp::search::{self, Hints};
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::time::Duration;

const TODAY: [&str; 3] = ["N/Alpha.md", "N/Beta.md", "N/Gamma.md"];

/// Notes that share the word `lighthouse`, one passage each; the passage lane ranks them in the order given.
fn fix(names: &[String]) -> Fix {
    let notes: Vec<(String, String)> = names.iter().map(|n| (n.clone(), format!("---\ncreated: 2026-01-02\n---\n\nlighthouse word{}\n", name(n).to_lowercase()))).collect();
    let mut f = Fix::new(&notes.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>());
    f.serve();
    for (i, n) in names.iter().enumerate() {
        let near = [1.0, 0.05 * i as f32, 0.0, 0.0];
        f.store(n, &f.model(), &[("s1", &near)]);
    }
    f
}

fn three() -> Fix {
    fix(&TODAY.map(String::from))
}

fn name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap().trim_end_matches(".md")
}

fn set(rig: &Rig, more: Value) {
    let mut sw = rig.rerank_on(json!({"search_lane": "on", "mode": "lite", "query_server": "on"}));
    for (k, v) in more.as_object().unwrap() {
        if v.is_null() { sw.as_object_mut().unwrap().remove(k) } else { sw.as_object_mut().unwrap().insert(k.clone(), v.clone()) };
    }
    std::fs::write(rig.state.join("switches.json"), sw.to_string()).unwrap();
}

fn behave(rig: &Rig, more: Value) {
    let mut b = json!({"fixed": common::lane_rig::Q});
    b.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    rig.behave(b);
}

fn brain(f: &Fix, query: &str, limit: i64) -> Vec<Value> {
    let v = Vault::open(f.vault.path()).unwrap();
    search::hybrid_with(&v, &f.rig.state, &common::FnEmb(common::keyword_vec), query, None, None, limit, &Hints::default()).unwrap()
}

fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().filter_map(|h| h["path"].as_str()).collect()
}

fn notice(hits: &[Value]) -> String {
    hits.iter().filter_map(|h| h["notice"].as_str()).collect::<Vec<_>>().join("; ")
}

#[test]
fn rerank_rr_03_and_04() {
    let f = three();
    set(&f.rig, json!({"rerank": "off"}));
    behave(&f.rig, json!({"prefer": "wordgamma"}));
    f.rig.serve_reranker();
    let off = brain(&f, "lighthouse", 20);
    assert_eq!(paths(&off), TODAY);
    assert!(f.rig.reranked().is_none(), "off: nothing is asked");
    set(&f.rig, json!({}));
    let on = brain(&f, "lighthouse", 20);
    // third by today, first by the model: 1/7+1/5 against 1/5+1/6 and 1/6+1/7
    assert_eq!(paths(&on), ["N/Alpha.md", "N/Gamma.md", "N/Beta.md"]);
    assert_eq!(notice(&on), "");
    let asked = f.rig.reranked().unwrap();
    assert_eq!(asked["query"], "lighthouse");
    assert_eq!(asked["documents"][0], "Alpha\n[2026-01-02] lighthouse wordalpha");
    // a long passage is read to its 600th character, a long question too
    write_file(f.vault.path(), "N/Alpha.md", &format!("lighthouse {}", "é".repeat(900)));
    f.store("N/Alpha.md", &f.model(), &[("s1", &common::lane_rig::Q)]);
    brain(&f, &format!("lighthouse {}", "x".repeat(900)), 20);
    let asked = f.rig.reranked().unwrap();
    assert_eq!(asked["query"].as_str().unwrap().chars().count(), 600);
    let read = asked["documents"].as_array().unwrap().iter().map(|d| d.as_str().unwrap()).find(|d| d.starts_with("Alpha")).unwrap();
    assert_eq!(read.chars().count(), "Alpha\n".len() + 600);
}

#[test]
fn rerank_rr_05() {
    let f = three();
    let section = |word: &str| format!("# {word}\n\n{}\n\n", format!("{word} ").repeat(500));
    write_file(f.vault.path(), "N/Alpha.md", &format!("{}{}{}", section("opening"), section("middle"), section("buoy lighthouse")));
    set(&f.rig, json!({}));
    f.rig.serve_reranker();
    brain(&f, "Lighthouse and buoy", 20);
    let asked = f.rig.reranked().unwrap();
    let read = asked["documents"].as_array().unwrap().iter().map(|d| d.as_str().unwrap()).find(|d| d.starts_with("Alpha")).unwrap();
    assert!(read.contains("# buoy lighthouse"), "{read}");
}

#[test]
fn rerank_rr_06() {
    let names: Vec<String> = "ABCDEFGHIJ".chars().map(|c| format!("N/{c}{c}.md")).collect();
    let f = fix(&names);
    set(&f.rig, json!({}));
    f.rig.serve_reranker();
    behave(&f.rig, json!({"prefer": "wordjj"}));
    assert_eq!(paths(&brain(&f, "lighthouse", 20)), names);
    assert_eq!(f.rig.reranked().unwrap()["documents"].as_array().unwrap().len(), 8);
    behave(&f.rig, json!({"prefer": "wordhh"}));
    let hits = brain(&f, "lighthouse", 20);
    assert_eq!(paths(&hits).iter().map(|p| name(p)).collect::<Vec<_>>(), ["AA", "BB", "HH", "CC", "DD", "EE", "FF", "GG", "II", "JJ"]);
    // the limit cuts the new order
    assert_eq!(paths(&brain(&f, "lighthouse", 3)), ["N/AA.md", "N/BB.md", "N/HH.md"]);
}

#[test]
fn rerank_rr_07() {
    let f = three();
    set(&f.rig, json!({}));
    f.rig.serve_reranker();
    for (how, why) in [(json!({"rerank_fail": true}), "HTTP 500"), (json!({"rerank_null": true}), "not one score for each text"), (json!({"rerank_twice": true}), "not one score for each text"), (json!({"rerank_delay": 4}), "did not answer within 2 seconds")] {
        behave(&f.rig, how);
        let hits = brain(&f, "lighthouse", 20);
        assert_eq!(paths(&hits), TODAY, "{why}");
        let said = notice(&hits);
        assert!(said.starts_with("the reranker was not used: ") && said.contains(why), "{said}");
    }
}

#[test]
fn rerank_rr_08() {
    let f = three();
    set(&f.rig, json!({}));
    let hits = f.search("lighthouse", None);
    assert_eq!(paths(&hits), TODAY);
    std::thread::sleep(Duration::from_millis(300));
    assert!(f.rig.reranked().is_none() && f.rig.starts().len() == 1, "only the embedding server runs");
    // under lite with the passage lane off the reranker is not asked either
    set(&f.rig, json!({"search_lane": "off"}));
    brain(&f, "lighthouse", 20);
    assert!(f.rig.reranked().is_none() && f.rig.starts().len() == 1);
}

#[test]
fn rerank_rr_09() {
    let f = three();
    set(&f.rig, json!({}));
    behave(&f.rig, json!({"prefer": "wordgamma"}));
    // the first search may give up while the server starts (Windows); a later one attaches
    let used = |f: &Fix| notice(&brain(f, "lighthouse", 20)).is_empty();
    assert!(common::fake_server::eventually(|| used(&f)), "started by a search");
    let starts = f.rig.starts();
    assert_eq!(starts.len(), 2, "one embedding server, one reranker");
    let (own, model) = (&starts[1], f.rig.settings.mmproj.as_ref().unwrap().to_string_lossy().into_owned());
    assert!(own.contains(&"--rerank".to_string()) && own.contains(&model) && !own.contains(&"--embedding".to_string()), "{own:?}");
    // 40 §4: four places of 2,048 tokens, or one text of 600 Chinese letters makes it refuse the whole search
    assert!(own.windows(2).any(|w| w == ["-c", "8192"]) && own.windows(2).any(|w| w == ["-np", "4"]), "{own:?}");
    let pid = |file: &str| serde_json::from_slice::<Value>(&std::fs::read(f.rig.state.join(file)).unwrap()).unwrap()["pid"].as_u64().unwrap() as u32;
    let both = [pid("helper.lock"), pid("rerank/helper.lock")];
    assert!(both.iter().all(|p| alive(*p)) && both[0] != both[1]);
    assert!(helper::stop_leftover(&f.rig.state));
    assert!(both.iter().all(|p| gone(*p)));
    assert!(!f.rig.state.join("rerank/helper.lock").exists());
}

#[test]
fn rerank_rr_10_and_11() {
    let f = three();
    set(&f.rig, json!({}));
    let night = std::fs::File::create(f.rig.state.join("embed.lock")).unwrap();
    night.lock().unwrap();
    let said = |f: &Fix| {
        let hits = brain(f, "lighthouse", 20);
        assert_eq!(paths(&hits), TODAY);
        notice(&hits)
    };
    assert_eq!(said(&f), "the reranker was not used: the night is using the model");
    // that search's background start looks for the night too, and on a slow machine only now: it has its turn first
    let turn = || std::fs::File::open(f.rig.state.join("rerank/helper.start.lock")).is_ok_and(|l| l.try_lock().is_ok());
    assert!(common::fake_server::eventually(turn));
    night.unlock().unwrap();
    set(&f.rig, json!({"rerank_model": null}));
    assert_eq!(said(&f), "the reranker was not used: the switch rerank_model is not set");
    set(&f.rig, json!({"rerank_model_sha256": "0".repeat(64)}));
    assert!(common::fake_server::eventually(|| said(&f).contains("does not match its pinned SHA-256")));
    assert_eq!(f.rig.starts().len(), 1, "only the embedding server was started");
}

#[test]
fn rerank_rr_12() {
    let f = three();
    write_file(f.vault.path(), "Chats/Old.md", &chat(&["secretword lighthouse buoy", "yes", "something about the lighthouse", "no"]));
    write_file(f.vault.path(), "Claude/Archive.md", "# Archive\n\n- [ ] [[Chats/Old#t1]] 2026-11-18\n");
    set(&f.rig, json!({}));
    f.rig.serve_reranker();
    let hits = brain(&f, "lighthouse buoy", 20);
    assert!(paths(&hits).contains(&"Chats/Old.md"), "{hits:?}");
    let asked = f.rig.reranked().unwrap().to_string();
    assert!(asked.contains("something about the lighthouse") && !asked.contains("secretword"), "{asked}");
}

#[test]
fn rerank_rr_16() {
    let f = three();
    let s = &f.rig.settings;
    set(&f.rig, json!({}));
    f.rig.serve_reranker();
    assert_eq!(notice(&brain(&f, "lighthouse", 20)), "");
    behave(&f.rig, json!({"prefer": "wordgamma"}));
    // the owner names another file, here the embedding model's
    let other = |server: &str| json!({"rerank_model": s.model, "rerank_model_sha256": s.model_sha256, "query_server": server});
    set(&f.rig, other("off"));
    let hits = brain(&f, "lighthouse", 20);
    assert_eq!((paths(&hits), notice(&hits).as_str()), (TODAY.to_vec(), "the reranker was not used: the running reranker has another model"));
    set(&f.rig, other("on"));
    assert!(common::fake_server::eventually(|| notice(&brain(&f, "lighthouse", 20)).is_empty()), "replaced by a search");
    let lock: Value = serde_json::from_slice(&std::fs::read(f.rig.state.join("rerank/helper.lock")).unwrap()).unwrap();
    assert_eq!(lock["model"], helper::model_id(s));
}
