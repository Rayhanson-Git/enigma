//! acceptance/media.yaml: media_map::rank on its own.
use enigma_mcp::lane::Vec32;
use enigma_mcp::media_map::{Parent, rank};
use std::collections::HashMap;

fn row(path: &str, anchor: &str, kind: &str, model: &str) -> Vec32 {
    Vec32 { path: path.into(), anchor: anchor.into(), kind: kind.into(), date: None, note_hash: String::new(), model: model.into(), vector: vec![1.0, 0.0] }
}

#[test]
fn media_md_09() {
    // the picture's own vector is of model A, its exchange's of model B: a query by B finds it through the exchange
    let rows = [row("Media/a.png", "m1", "image", "A"), row("Chats/C.md", "t3", "chat", "B")];
    let parents: HashMap<String, Parent> = [("Media/a.png".to_string(), ("Chats/C.md".to_string(), "t3".to_string()))].into();
    let hits = rank(&rows, "B", &[1.0, 0.0], &parents, |_| true);
    assert_eq!(hits.iter().map(|h| (h.file.as_str(), h.kind.as_str())).collect::<Vec<_>>(), [("Media/a.png", "image")]);
    assert!(hits[0].score > 0.99, "{}", hits[0].score);
    // nothing of model B at all: no hit
    assert!(rank(&rows[..1], "B", &[1.0, 0.0], &parents, |_| true).is_empty());
}
