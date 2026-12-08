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

fn answer(prompt: &str) -> Value {
    let anchors: Vec<&str> = prompt.lines().filter_map(|l| l.strip_prefix("--- exchange ").and_then(|r| r.strip_suffix(" ---"))).collect();
    json!({"exchanges": anchors.iter().map(|a| json!({"anchor": a, "context": format!("context of {a}"), "questions": ["q1?", "q2?"], "value": 4})).collect::<Vec<_>>()})
}

struct Stub(AtomicUsize);
impl Complete for Stub {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn complete_json(&self, prompt: &str) -> Result<Value> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(answer(prompt))
    }
}

/// Keeps every prompt it was given.
struct Prompts(std::sync::Mutex<String>);
impl Complete for Prompts {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn complete_json(&self, prompt: &str) -> Result<Value> {
        self.0.lock().unwrap().push_str(prompt);
        let mut reply = answer(prompt);
        for item in reply["exchanges"].as_array_mut().unwrap() {
            item["claims"] = json!([format!("2026-01-01: claim of {}", item["anchor"].as_str().unwrap())]);
        }
        Ok(reply)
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

#[test]
fn keys_ky_05() {
    // 27 §5: the model reads the whole exchange, not its first window
    let long = format!("{}the ferry leaves from zanzibar", "word ".repeat(500));
    let text = chat(&["a short question", &long, "What about buoys", "Buoys float."]);
    let f = Fix::new(&[("Chats/C.md", &text)]);
    std::fs::write(f.rig.state.join("switches.json"), r#"{"seal": "on", "facts": "on"}"#).unwrap();
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let seen = Prompts(Default::default());
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    enigma_mcp::keys::stage(&v, &f.rig.state, "m", &seen, later).unwrap();
    assert!(seen.0.lock().unwrap().contains("zanzibar"), "the answer's last part reached the model");
    let window = enigma_mcp::passages::split("Chats/C.md", &text, enigma_mcp::night_embed::MAX_CHARS).into_iter().find(|p| p.anchor == "t3").unwrap();
    let hashes = Store::open(&f.rig.state).unwrap().passage_hashes().unwrap();
    assert_eq!(hashes[&("Chats/C.md".to_string(), "t3".to_string())], enigma_mcp::store::sha256_hex(window.text.as_bytes()), "a one-window exchange keeps its hash: nothing is keyed again");
    enigma_mcp::facts::build(&v, &f.rig.state, "2026-11-19").unwrap();
    assert!(enigma_mcp::facts::load(&f.rig.state).iter().any(|x| x.fact == "claim of t1"), "the ledger reads the same whole text the keys stage hashed");
}

#[test]
fn keys_ky_06() {
    // 27 §5: after a model change the keys are hashed and embedded again under the night's model
    let mut f = Fix::new(&[("X.md", &three_chat()), ("Y.md", &chat(&["boats", "ships"]))]);
    f.serve();
    f.store_or("X.md", &f.model(), &[], &AWAY);
    f.store("Y.md", &f.model(), &[("t1", &NEAR)]);
    let old = window_hash("old-model:0", "key: harbour pilot boarding");
    let mut s = Store::open(&f.rig.state).unwrap();
    s.put_keys("X.md", "t3", &[("question".into(), "harbour pilot boarding".into(), old.clone())]).unwrap();
    s.put_vector(&old, "old-model:0", &Q).unwrap();
    drop(s);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    assert_eq!(enigma_mcp::keys::embed_missing(&f.rig.state, f.helper.as_ref().unwrap(), later).unwrap(), 1);
    assert!(Store::open(&f.rig.state).unwrap().has_vector(&window_hash(&f.model(), "key: harbour pilot boarding")).unwrap());
    std::fs::write(f.rig.state.join("switches.json"), json!({"search_lane": "on", "search_keys": "on"}).to_string()).unwrap();
    assert_eq!(f.search("zebra", None)[0]["path"], "X.md", "the key scores under the present model");
}

#[test]
fn keys_ky_07() {
    // 27 §6: a stage that ran up to its stop still leaves the new keys time for their vectors
    let f = Fix::new(&[("Chats/C.md", &three_chat())]);
    let hash = enigma_mcp::store::key_hash(&f.model(), "harbour pilot boarding");
    Store::open(&f.rig.state).unwrap().put_keys("Chats/C.md", "t1", &[("question".into(), "harbour pilot boarding".into(), hash.clone())]).unwrap();
    // a lane is recorded: under full the keys stage makes no call without one (27 §2)
    std::fs::write(f.rig.state.join("switches.json"), r#"{"seal": "on", "keys_stage": "on", "extractor_lane": "claude"}"#).unwrap();
    let bin = tempfile::tempdir().unwrap();
    let calls = bin.path().join("calls.log");
    for name in ["claude", "codex"] {
        let p = bin.path().join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho {name} >> '{}'\n", calls.display())).unwrap();
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{}", bin.path().display(), std::env::var("PATH").unwrap_or_default());
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .args(["stages", f.vault.path().to_str().unwrap(), "--state-dir", f.rig.state.to_str().unwrap(), "--attended", "--minutes", "1"])
        .envs(f.rig.env())
        .env("PATH", path)
        .env_remove("ENIGMA_VAULT_PATH")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("(deadline)") && out.contains("keys embedded: 1"), "{out} {}", String::from_utf8_lossy(&o.stderr));
    assert!(Store::open(&f.rig.state).unwrap().has_vector(&hash).unwrap());
    assert!(!calls.exists(), "no cloud call");
}

/// Names the first exchange of each pack twice and no other.
struct Twice;
impl Complete for Twice {
    fn sealed(&self) -> bool {
        true // a stand-in: nothing leaves
    }
    fn complete_json(&self, prompt: &str) -> Result<Value> {
        let first = answer(prompt)["exchanges"][0].clone();
        Ok(json!({"exchanges": [first.clone(), first]}))
    }
}

#[test]
fn keys_ky_08() {
    // CR093: a reply that names t1 twice keys one exchange; t3 is still left
    let f = Fix::new(&[("Chats/C.md", &chat(&["boats", "ships", "trains", "rails"]))]);
    std::fs::write(f.rig.state.join("switches.json"), r#"{"seal": "on"}"#).unwrap();
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    let p = enigma_mcp::keys::stage(&v, &f.rig.state, "m", &Twice, later).unwrap();
    assert_eq!((p.calls, p.keyed, p.left), (1, 1, 1));
}
