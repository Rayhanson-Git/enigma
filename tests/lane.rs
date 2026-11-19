//! acceptance/lane.yaml
#![cfg(unix)]
mod common;
use common::fake_server::Rig;
use common::{FnEmb, keyword_vec, write_file};
use enigma_mcp::helper::{self, Load};
use enigma_mcp::night_embed::MAX_CHARS;
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use enigma_mcp::vault::Vault;
use enigma_mcp::{lane, passages, search};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const Q: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
const NEAR: [f32; 4] = [0.9, 0.1, 0.0, 0.0];
const AWAY: [f32; 4] = [0.0, 1.0, 0.0, 0.0];

fn chat(turns: &[&str]) -> String {
    let mut s = String::from("# A chat\n\n");
    for (i, t) in turns.iter().enumerate() {
        let role = if i % 2 == 0 { "User" } else { "Assistant" };
        s.push_str(&format!("### {}. {role} - 2026-01-0{} 10:00:00\n\n{t}\n\n", i + 1, i / 2 + 1));
    }
    s
}

struct Fix {
    vault: TempDir,
    rig: Rig,
    helper: Option<helper::Helper>,
}

impl Fix {
    fn new(notes: &[(&str, &str)]) -> Fix {
        let vault = tempfile::tempdir().unwrap();
        for (rel, text) in notes {
            write_file(vault.path(), rel, text);
        }
        let rig = Rig::new();
        std::fs::create_dir_all(&rig.state).unwrap();
        Fix { vault, rig, helper: None }
    }
    fn serve(&mut self) {
        self.rig.behave(json!({"fixed": Q}));
        self.helper = Some(helper::start(&self.rig.state, &self.rig.settings, Load::Text, SystemTime::now() + Duration::from_secs(30)).unwrap());
    }
    fn model(&self) -> String {
        helper::model_id(&self.rig.settings)
    }
    fn switch(&self, mode: &str) {
        std::fs::write(self.rig.state.join("switches.json"), json!({"search_lane": mode}).to_string()).unwrap();
    }
    /// Rows for the note's present split; vectors by anchor, `AWAY` for the others.
    fn store(&self, rel: &str, model: &str, vectors: &[(&str, &[f32])]) {
        self.store_or(rel, model, vectors, &AWAY);
    }
    fn store_or(&self, rel: &str, model: &str, vectors: &[(&str, &[f32])], other: &[f32]) {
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
    fn search(&self, query: &str, folder: Option<&str>) -> Vec<Value> {
        let v = Vault::open(self.vault.path()).unwrap();
        search::hybrid(&v, &self.rig.state, &FnEmb(keyword_vec), query, None, folder, 20).unwrap()
    }
    fn log(&self) -> Vec<Value> {
        std::fs::read_to_string(self.rig.state.join("search_lane.jsonl"))
            .map(|t| t.lines().map(|l| serde_json::from_str(l).unwrap()).collect())
            .unwrap_or_default()
    }
}

impl Drop for Fix {
    fn drop(&mut self) {
        if let Some(h) = self.helper.take() {
            h.stop();
        }
    }
}

fn paths(hits: &[Value]) -> Vec<&str> {
    hits.iter().map(|h| h["path"].as_str().unwrap()).collect()
}

fn three_chat() -> String {
    chat(&["How do lighthouses work", "They rotate a lens.", "What about buoys", "Buoys float.", "Tell me about the harbour pilot", "The pilot boards ships near the breakwater."])
}

#[test]
fn lane_pl_01() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    let off = f.search("freight", None);
    assert!(off.iter().all(|h| h.get("anchors").is_none() && h.get("notice").is_none()));
    f.switch("off");
    assert_eq!(f.search("freight", None), off);
    assert!(!f.rig.state.join("search_lane.jsonl").exists());
}

#[test]
fn lane_pl_02() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Other.md", "# Other\n\nnothing here\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.switch("on");
    let hits = f.search("zebra quantum", None);
    assert_eq!(paths(&hits)[0], "Chats/Sea.md", "{hits:?}");
    assert_eq!(hits[0]["anchors"][0], "t5");
    let ex = hits[0]["excerpt"].as_str().unwrap();
    assert!(ex.starts_with("User: Tell me about the harbour pilot"), "{ex}");
    assert!(hits[0].get("notice").is_none());
}

#[test]
fn lane_pl_03() {
    let turns: Vec<String> = (0..10).map(|i| format!("turn {i}")).collect();
    let refs: Vec<&str> = turns.iter().map(String::as_str).collect();
    let mut f = Fix::new(&[("Long.md", &chat(&refs))]);
    f.serve();
    let v = [[1.0, 0.0, 0.0, 0.0], [0.99, 0.1, 0.0, 0.0], [0.9, 0.3, 0.0, 0.0], [0.8, 0.5, 0.0, 0.0], [0.7, 0.7, 0.0, 0.0]];
    f.store("Long.md", &f.model(), &[("t3", &v[1]), ("t1", &v[2]), ("t9", &v[0]), ("t5", &v[3]), ("t7", &v[4])]);
    f.switch("on");
    let hits = f.search("zebra", None);
    assert_eq!(hits[0]["anchors"], json!(["t9", "t3", "t1"]));
}

#[test]
fn lane_pl_04_and_05() {
    for (model, vector) in [("other:0000000000000000", &Q[..]), ("", &[1.0f32, 0.0][..])] {
        let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates\n")]);
        f.serve();
        let model = if model.is_empty() { f.model() } else { model.to_string() };
        f.store_or("Chats/Sea.md", &model, &[], vector);
        f.switch("off");
        let today = f.search("freight", None);
        f.switch("on");
        let mut hits = f.search("freight", None);
        let notice = hits[0].as_object_mut().unwrap().remove("notice").expect("a notice");
        assert!(notice.as_str().unwrap().starts_with("meaning search over passages was not used: "), "{notice}");
        assert_eq!(hits, today);
        assert_eq!(f.log().last().unwrap()["used"], false);
    }
}

#[test]
fn lane_pl_06() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Gone.md", &chat(&["a", "b"])), ("Other.md", "# Other\n\nx\n")]);
    f.serve();
    f.store("Gone.md", &f.model(), &[("t1", &Q)]);
    f.store("Chats/Sea.md", &f.model(), &[("t5", &NEAR)]);
    std::fs::remove_file(f.vault.path().join("Gone.md")).unwrap();
    f.switch("on");
    let hits = f.search("zebra", None);
    assert!(!paths(&hits).contains(&"Gone.md"));
    assert_eq!(paths(&hits)[0], "Chats/Sea.md");
}

#[test]
fn lane_pl_07() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let fresh: HashSet<&str> = ["A", "C"].into();
    assert_eq!(lane::merge(&s(&["A", "B", "C"]), &s(&["N", "B", "A"]), |p| fresh.contains(p)), s(&["A", "N", "B", "C"]));
}

#[test]
fn lane_pl_08() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Other.md", "# Other\n\nx\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    write_file(f.vault.path(), "Chats/Sea.md", &format!("{}zebra appended today\n", three_chat()));
    f.switch("on");
    let hits = f.search("zebra", None);
    let sea = hits.iter().find(|h| h["path"] == "Chats/Sea.md").expect("still found by keyword");
    assert!(sea.get("anchors").is_none(), "{sea}");
}

#[test]
fn lane_pl_09() {
    let f = Fix::new(&[("Freight.md", "# Freight\n\nfreight rates\n")]);
    f.switch("off");
    let today = f.search("freight", None);
    f.switch("on");
    let mut hits = f.search("freight", None);
    let notice = hits[0].as_object_mut().unwrap().remove("notice").unwrap();
    assert!(notice.as_str().unwrap().contains("no model server"), "{notice}");
    assert_eq!(hits, today);
    f.switch("shadow");
    assert_eq!(f.search("freight", None), today);
    let log = f.log();
    assert_eq!(log.len(), 2);
    assert!(log.iter().all(|l| l["used"] == false));
}

#[test]
fn lane_pl_10() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.switch("off");
    let today = f.search("freight", None);
    f.switch("shadow");
    assert_eq!(f.search("freight", None), today);
    let line = f.log().pop().unwrap();
    assert_eq!(line["used"], true);
    assert!(line["hits"].as_u64().unwrap() >= 1);
    assert!(!line.to_string().contains("freight"), "{line}");
}

#[test]
fn lane_pl_11() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Projects/Plan.md", "# Plan\n\nzebra\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.switch("on");
    let hits = f.search("zebra", Some("Projects"));
    assert_eq!(paths(&hits), ["Projects/Plan.md"]);
    let _ = Path::new("");
}

#[test]
fn lane_pl_12() {
    let f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Other.md", "# Other\n\nnothing\n")]);
    f.rig.behave(json!({"fixed": Q}));
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    let s = &f.rig.settings;
    let sw = json!({"search_lane": "on", "query_server": "on", "eg2_server": s.server, "eg2_model": s.model, "eg2_model_sha256": s.model_sha256});
    std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
    let hits = f.search("zebra", None);
    assert_eq!(hits[0]["anchors"][0], "t5", "{hits:?}");
    assert_eq!(f.rig.starts().len(), 1);
    helper::stop_leftover(&f.rig.state);
}
