//! acceptance/keys.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use enigma_mcp::error::Result;
use enigma_mcp::extractor::Complete;
use enigma_mcp::store::{Store, window_hash};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn keys_ky_01() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    s.replace("C.md", "h", &[enigma_mcp::store::Row { anchor: "t1".into(), kind: "chat".into(), date: None, hash: "w".into() }]).unwrap();
    s.put_keys("C.md", "t1", &[("context".into(), "about boats".into(), window_hash("m", "key: about boats"))]).unwrap();
    assert_eq!(s.keys_missing().unwrap().len(), 1);
    assert_eq!(s.files().unwrap(), vec![("C.md".to_string(), 1, 1)]);
    s.remove_missing(&HashSet::new()).unwrap();
    assert!(s.keyed().unwrap().is_empty());
}

#[test]
fn keys_ky_02() {
    let mut f = Fix::new(&[("X.md", &three_chat()), ("Y.md", &chat(&["boats", "ships", "more", "less"]))]);
    f.serve();
    f.store_or("X.md", &f.model(), &[], &AWAY);
    f.store("Y.md", &f.model(), &[("t1", &NEAR)]);
    let hash = window_hash(&f.model(), "key: harbour pilot boarding");
    let mut s = Store::open(&f.rig.state).unwrap();
    s.put_keys("X.md", "t3", &[("question".into(), "harbour pilot boarding".into(), hash.clone())]).unwrap();
    s.put_vector(&hash, &f.model(), &Q).unwrap();
    let first = |keys: &str| {
        std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "on", "search_keys": keys}).to_string()).unwrap();
        f.search("zebra", None)[0].clone()
    };
    let on = first("on");
    assert_eq!((on["path"].as_str(), on["anchors"][0].as_str()), (Some("X.md"), Some("t3")), "{on}");
    assert!(on["excerpt"].as_str().unwrap().starts_with("User: What about buoys"), "{on}");
    assert_eq!(first("off")["path"], "Y.md");
}

struct Stub(AtomicUsize);
impl Complete for Stub {
    fn complete_json(&self, prompt: &str) -> Result<Value> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let anchors: Vec<&str> = prompt.lines().filter_map(|l| l.strip_prefix("--- exchange ").and_then(|r| r.strip_suffix(" ---"))).collect();
        Ok(json!({"exchanges": anchors.iter().map(|a| json!({"anchor": a, "context": format!("context of {a}"), "questions": ["q1?", "q2?"], "value": 4})).collect::<Vec<_>>()}))
    }
}

#[test]
fn keys_ky_03() {
    let f = Fix::new(&[("Chats/C.md", &three_chat())]);
    std::fs::write(f.rig.state.join("switches.json"), r#"{"seal": "on"}"#).unwrap();
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let stub = Stub(AtomicUsize::new(0));
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    let p = enigma_mcp::keys::stage(&v, &f.rig.state, "m", &stub, later).unwrap();
    assert_eq!((p.calls, p.keyed, p.left), (1, 3, 0));
    let s = Store::open(&f.rig.state).unwrap();
    let keyed: HashSet<String> = s.keyed().unwrap().into_iter().map(|(_, a)| a).collect();
    assert_eq!(keyed, ["t1", "t3", "t5"].iter().map(|s| s.to_string()).collect());
    assert_eq!(s.keys_missing().unwrap().len(), 5, "three contexts and the two shared questions, one vector per text; the value is not embedded");
    let p = enigma_mcp::keys::stage(&v, &f.rig.state, "m", &stub, later).unwrap();
    assert_eq!(p.calls, 0);
}

#[test]
fn keys_ky_04() {
    // stage, then embed with the model server, then search: keys found without a hand-planted vector
    let mut f = Fix::new(&[("X.md", &three_chat()), ("Y.md", &chat(&["boats", "ships"]))]);
    f.serve();
    f.store_or("X.md", &f.model(), &[], &AWAY);
    f.store("Y.md", &f.model(), &[("t1", &NEAR)]);
    std::fs::write(f.rig.state.join("switches.json"), r#"{"seal": "on"}"#).unwrap();
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    enigma_mcp::keys::stage(&v, &f.rig.state, &f.model(), &Stub(AtomicUsize::new(0)), later).unwrap();
    let n = enigma_mcp::keys::embed_missing(&f.rig.state, f.helper.as_ref().unwrap(), later).unwrap();
    assert!(n > 0);
    std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "on", "search_keys": "on", "seal": "on"}).to_string()).unwrap();
    assert_eq!(f.search("zebra", None)[0]["path"], "X.md", "the fake server embeds every key at the query: X's keys now win");
}
