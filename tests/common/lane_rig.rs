//! The rig of acceptance/lane.yaml and hints.yaml: a vault, the fake model server, a passage store.
#![allow(dead_code)]
use super::fake_server::Rig;
use super::{FnEmb, keyword_vec, write_file};
use enigma_mcp::helper::{self, Load};
use enigma_mcp::night_embed::MAX_CHARS;
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use enigma_mcp::vault::Vault;
use enigma_mcp::{passages, search};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

pub const Q: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
pub const NEAR: [f32; 4] = [0.9, 0.1, 0.0, 0.0];
pub const AWAY: [f32; 4] = [0.0, 1.0, 0.0, 0.0];

pub fn chat(turns: &[&str]) -> String {
    let mut s = String::from("# A chat\n\n");
    for (i, t) in turns.iter().enumerate() {
        let role = if i % 2 == 0 { "User" } else { "Assistant" };
        s.push_str(&format!("### {}. {role} - 2026-01-0{} 10:00:00\n\n{t}\n\n", i + 1, i / 2 + 1));
    }
    s
}

pub struct Fix {
    pub vault: TempDir,
    pub rig: Rig,
    pub helper: Option<helper::Helper>,
}

impl Fix {
    pub fn new(notes: &[(&str, &str)]) -> Fix {
        let vault = tempfile::tempdir().unwrap();
        for (rel, text) in notes {
            write_file(vault.path(), rel, text);
        }
        let rig = Rig::new();
        std::fs::create_dir_all(&rig.state).unwrap();
        Fix { vault, rig, helper: None }
    }
    pub fn serve(&mut self) {
        self.rig.behave(json!({"fixed": Q}));
        let start = || helper::start(&self.rig.state, &self.rig.settings, Load::Text, SystemTime::now() + Duration::from_secs(30)).unwrap();
        self.helper = Some(start());
        // attached once more, which reads the server's command line until it is read: on Windows that is done once
        // per process and takes about a second, which a search's own read may not get (helper.yaml EH-17 times it)
        start();
    }
    pub fn model(&self) -> String {
        helper::model_id(&self.rig.settings)
    }
    pub fn switch(&self, mode: &str) {
        std::fs::write(self.rig.state.join("switches.json"), json!({"search_lane": mode, "mode": "lite"}).to_string()).unwrap();
    }
    /// Rows for the note's present split; vectors by anchor, `AWAY` for the others.
    pub fn store(&self, rel: &str, model: &str, vectors: &[(&str, &[f32])]) {
        self.store_or(rel, model, vectors, &AWAY);
    }
    pub fn store_or(&self, rel: &str, model: &str, vectors: &[(&str, &[f32])], other: &[f32]) {
        let bytes = std::fs::read(self.vault.path().join(rel)).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let mut s = Store::open(&self.rig.state).unwrap();
        let rows: Vec<Row> = passages::split(rel, &text, MAX_CHARS)
            .into_iter()
            .map(|p| Row { hash: window_hash(model, &format!("{rel}#{}", p.anchor)), anchor: p.anchor, kind: "chat".into(), date: p.date })
            .collect();
        s.replace(rel, &sha256_hex(&bytes), &rows).unwrap();
        for r in rows {
            let v = vectors.iter().find(|(a, _)| *a == r.anchor).map_or(other, |(_, v)| *v);
            s.put_vector(&r.hash, model, v).unwrap();
        }
    }
    pub fn search(&self, query: &str, folder: Option<&str>) -> Vec<Value> {
        let v = Vault::open(self.vault.path()).unwrap();
        search::hybrid(&v, &self.rig.state, &FnEmb(keyword_vec), query, None, folder, 20).unwrap()
    }
    pub fn log(&self) -> Vec<Value> {
        std::fs::read_to_string(self.rig.state.join("search_lane.jsonl"))
            .map(|t| t.lines().map(|l| serde_json::from_str(l).unwrap()).collect())
            .unwrap_or_default()
    }
    pub fn search_with(&self, query: &str, hints: &search::Hints) -> enigma_mcp::error::Result<Vec<Value>> {
        let v = Vault::open(self.vault.path()).unwrap();
        search::hybrid_with(&v, &self.rig.state, &FnEmb(keyword_vec), query, None, None, 20, hints)
    }
    pub fn media_row(&self, rel: &str, kind: &str, vector: &[f32]) {
        let mut s = Store::open(&self.rig.state).unwrap();
        let hash = window_hash(&self.model(), &format!("media {rel}"));
        s.replace(rel, &sha256_hex(rel.as_bytes()), &[Row { anchor: "m1".into(), kind: kind.into(), date: None, hash: hash.clone() }]).unwrap();
        s.put_vector(&hash, &self.model(), vector).unwrap();
    }
}

impl Drop for Fix {
    fn drop(&mut self) {
        if let Some(h) = self.helper.take() {
            h.stop();
        }
        enigma_mcp::helper::stop_leftover(&self.rig.state);
    }
}

pub fn three_chat() -> String {
    chat(&["How do lighthouses work", "They rotate a lens.", "What about buoys", "Buoys float.", "Tell me about the harbour pilot", "The pilot boards ships near the breakwater."])
}
