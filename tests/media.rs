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

#[test]
fn media_md_13() {
    // 22 §5 step 3: an excerpt holds no part of a link's target
    use enigma_mcp::lane::without_targets;
    for (excerpt, clean) in [
        ("here ![scan](pics/(2024) trip/passport.png) of it", "here ![scan] of it"),
        ("cut ![scan](attachments/202", "cut ![scan]"),
        ("cut ![scan](attachments/202\nthe next line stays", "cut ![scan]\nthe next line stays"),
        ("cut in brackets ![scan](pics/(2024", "cut in brackets ![scan]"),
        ("an embed ![[Scans/passport.png|small]] of it, and one cut ![[Scans/pass", "an embed ![[]] of it, and one cut ![["),
        ("[a](x)([b](y)) after (all of it) [[A Note]]", "[a]([b]) after (all of it) [[A Note]]"),
    ] {
        assert_eq!(without_targets(excerpt), clean, "{excerpt:?}");
    }
}

#[test]
fn media_md_17() {
    // 36 §4: a recording that was never closed says it holds nothing; it is the converter's, not a silent clip
    let mut open = enigma_mcp::media::wav(&[7; 1600]);
    open[40..44].copy_from_slice(&0u32.to_le_bytes());
    assert!(enigma_mcp::media::pcm_wav(&open).is_none());
    assert_eq!(enigma_mcp::media::pcm_wav(&enigma_mcp::media::wav(&[])).unwrap().2, Vec::<i16>::new());
}
