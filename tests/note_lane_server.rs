//! acceptance/note_lane.yaml NL-03: context_bundle and similar_on_write through the server. One test in its own
//! process, since the server finds its vault and state in the environment.
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use enigma_mcp::config::Profile;
use enigma_mcp::server::Server;
use serde_json::{Map, Value, json};
use std::sync::Arc;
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

fn text(srv: &Server, tool: &str, args: Value) -> String {
    let args: Map<String, Value> = args.as_object().unwrap().clone();
    let r = serde_json::to_value(srv.call(tool, &args)).unwrap();
    assert_ne!(r["isError"], json!(true), "{tool}: {r}");
    r["content"].as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn note_lane_nl_03_server() {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Projects/Freight.md", "# Freight\n\nfreight rates rose at the harbour\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.store_or("Projects/Freight.md", &f.model(), &[], &NEAR);
    // SAFETY: the only test of this process, set before the server reads them
    unsafe {
        std::env::set_var("ENIGMA_VAULT_PATH", f.vault.path());
        std::env::set_var("ENIGMA_STATE_DIR", &f.rig.state);
    }
    let emb = Arc::new(NeverAsk::default());
    let srv = Server::new(Profile::Full, emb.clone());
    for router in ["off", "on"] {
        let sw = json!({"search_lane": "on", "router": router, "similar_on_write": "on", "note_lane": "on"});
        std::fs::write(f.rig.state.join("switches.json"), common::lite_with(sw).to_string()).unwrap();
        let bundle: Value = serde_json::from_str(&text(&srv, "context_bundle", json!({"query": "freight rates"}))).unwrap();
        assert!(bundle["hits"].as_array().unwrap().iter().any(|h| h["path"] == "Projects/Freight.md"), "{router}: {bundle}");
        let reply = text(&srv, "capture", json!({"content": "freight rates rose again"}));
        assert!(reply.contains("Similar notes: ") && reply.contains("Projects/Freight.md"), "{router}: {reply}");
        assert_eq!(emb.0.load(Ordering::SeqCst), 0, "{router}: the small model is never asked");
    }
    // the same calls with the switch off do ask it: the stand-in is seen
    std::fs::write(f.rig.state.join("switches.json"), json!({"mode": "lite", "search_lane": "on", "similar_on_write": "on"}).to_string()).unwrap();
    text(&srv, "context_bundle", json!({"query": "freight rates"}));
    assert!(emb.0.load(Ordering::SeqCst) > 0);
}
