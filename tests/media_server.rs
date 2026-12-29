//! acceptance/media.yaml MD-12: a released picture through the server's own search_brain. One test in its own process,
//! since the server finds its vault and state in the environment.
mod common;
use common::lane_rig::*;
use enigma_mcp::config::Profile;
use enigma_mcp::server::Server;
use enigma_mcp::store::sha256_hex;
use serde_json::{Value, json};
use std::sync::Arc;

#[test]
fn media_md_12_server() {
    const SEEN: &str = "files/file_aaaaaaaa111-seen.png";
    const KEPT: &str = "files/file_bbbbbbbb222-kept.png";
    let turns = chat(&["one ![a](../files/file_aaaaaaaa111-seen.png)", "ok", "two ![b](../files/file_bbbbbbbb222-kept.png)", "ok"]);
    let mut f = Fix::new(&[("Chats/C.md", &turns), (SEEN, "png a"), (KEPT, "png b")]);
    f.serve();
    f.store("Chats/C.md", &f.model(), &[]);
    for pic in [SEEN, KEPT] {
        f.media_row(pic, "image", &NEAR);
    }
    std::fs::create_dir_all(f.rig.state.join("gate")).unwrap();
    std::fs::write(f.rig.state.join("gate/released.tsv"), format!("{}\n{}\n", enigma_mcp::gate::rules(), sha256_hex(b"png a"))).unwrap();
    // SAFETY: the only test of this process, set before the server reads them
    unsafe {
        std::env::set_var("ENIGMA_VAULT_PATH", f.vault.path());
        std::env::set_var("ENIGMA_STATE_DIR", &f.rig.state);
    }
    let srv = Server::new(Profile::Full, Arc::new(common::FnEmb(common::keyword_vec)));
    let ask = |files: &str| -> Vec<Value> {
        let sw = json!({"search_lane": "on", "media_files": files, "captions": "on", "ocr": "on"});
        std::fs::write(f.rig.state.join("switches.json"), sw.to_string()).unwrap();
        let args = json!({"query": "anything", "scope": "pictures"}).as_object().unwrap().clone();
        let r = serde_json::to_value(srv.call("search_brain", &args)).unwrap();
        assert_ne!(r["isError"], json!(true), "{r}");
        r["content"].as_array().unwrap().iter().map(|c| serde_json::from_str(c["text"].as_str().unwrap()).unwrap()).collect()
    };
    let hits = ask("on");
    assert_eq!(hits.len(), 2, "{hits:?}");
    let seen: Vec<&Value> = hits.iter().filter(|h| h.get("open").is_some()).collect();
    assert_eq!(seen.len(), 1, "{hits:?}");
    assert_eq!(seen[0]["file"], SEEN);
    assert_eq!(std::fs::read(seen[0]["open"].as_str().unwrap()).unwrap(), b"png a");
    let whole = json!(hits).to_string();
    assert!(!whole.contains("kept.png"), "{whole}");
    let off = ask("off");
    assert_eq!(off.iter().map(|h| h["path"].as_str().unwrap()).collect::<Vec<_>>(), ["Chats/C.md"]);
    let off = json!(off.iter().map(|h| h.as_object().unwrap().keys().cloned().collect::<Vec<_>>()).collect::<Vec<_>>()).to_string();
    assert!(!off.contains("\"open\"") && !off.contains("\"file\""), "{off}");
}
