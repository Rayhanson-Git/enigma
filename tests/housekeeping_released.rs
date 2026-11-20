//! acceptance/housekeeping.yaml HM-25: in the released setup the small model is never asked or loaded by the
//! housekeeping jobs. One test in its own process, since the server finds its vault and state in the environment.
#![cfg(unix)]
mod common;
use common::{bin, open, now, vault_with, write_file};
use enigma_mcp::config::Profile;
use enigma_mcp::server::Server;
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const M: &str = "m:abc";

/// The small model's stand-in: counts its calls and fails on every one.
#[derive(Default)]
struct NeverAsk(AtomicUsize);

impl enigma_mcp::embed::Embedder for NeverAsk {
    fn embed(&self, _: &[&str]) -> enigma_mcp::error::Result<Vec<Vec<f64>>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(enigma_mcp::error::Error::vault("the small model was asked"))
    }
}

/// The judge's stand-in: merges the first pair and counts its calls.
#[derive(Default)]
struct Judge(AtomicUsize);

impl enigma_mcp::extractor::Complete for Judge {
    fn complete_json(&self, _: &str) -> enigma_mcp::error::Result<Value> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"merges": [{"type": "person", "canonical": "Quillmarsh 0", "duplicates": ["Brambleton 0"]}]}))
    }
}

struct Nothing;

impl enigma_mcp::extractor::Extract for Nothing {
    fn extract(&self, _: &str, _: &str) -> enigma_mcp::error::Result<enigma_mcp::graph::Extraction> {
        Ok(enigma_mcp::graph::Extraction::default())
    }
}

fn seed(root: &Path, state: &Path, rel: &str, text: &str, vector: &[f32]) {
    write_file(root, rel, text);
    let mut s = Store::open(state).unwrap();
    let row = Row { anchor: "s0".into(), kind: "note".into(), date: None, hash: window_hash(M, rel) };
    s.replace(rel, &sha256_hex(text.as_bytes()), std::slice::from_ref(&row)).unwrap();
    s.put_vector(&row.hash, M, vector).unwrap();
    s.set_meta("stamp", &format!("{M}|1800|3")).unwrap();
}

const RELEASED: &str = r#"{"note_lane": "on",
    "organizer_model": "on", "organizer_model_min": "0.6", "organizer_model_neighbours": "1", "organizer_model_shape": "first",
    "organizer_model_k": "5", "organizer_model_centred": "no", "organizer_model_id": "m:abc",
    "merge_model": "on", "merge_model_min": "0.9", "merge_model_shape": "mean", "merge_model_k": "2", "merge_model_mutual": "yes",
    "merge_model_id": "m:abc"}"#;

/// HM-18's notes and HM-21's people, every one with one passage in the store.
fn released() -> (tempfile::TempDir, tempfile::TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    let (x, y, z): (&[f32], &[f32], &[f32]) = (&[1.0, 0.0, 0.0], &[0.0, 1.0, 0.0], &[0.0, 0.0, 1.0]);
    for (rel, v) in [
        ("02 - Orbit/Probe Ops.md", x),
        ("02 - Orbit/CubeSat.md", x),
        ("02 - Orbit/Relay.md", x),
        ("05 - Kitchen/Levain.md", y),
        ("05 - Kitchen/Bread.md", y),
        ("05 - Kitchen/Stray.md", x),
        ("Loose Orbit Note.md", &[0.9, 0.1, 0.0]),
    ] {
        seed(d.path(), st.path(), rel, &format!("# {rel}\n\nWords.\n"), v);
    }
    for (i, v) in [x, y, z].into_iter().enumerate() {
        for (name, alias) in [(format!("Quillmarsh {i}"), format!("[Brambleton {i}]")), (format!("Brambleton {i}"), "[]".into())] {
            let text = format!("---\nentity: person\naliases: {alias}\n---\n\n# {name}\n\nDunmerrow.\n");
            seed(d.path(), st.path(), &format!("Claude/Graph/People/{name}.md"), &text, v);
        }
    }
    std::fs::write(st.path().join("switches.json"), RELEASED).unwrap();
    (d, st)
}

fn tool(srv: &Server, name: &str) -> Value {
    let args: Map<String, Value> = json!({"apply": false}).as_object().unwrap().clone();
    let r = serde_json::to_value(srv.call(name, &args)).unwrap();
    assert_ne!(r["isError"], json!(true), "{name}: {r}");
    serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn housekeeping_hm_25() {
    let emb = Arc::new(NeverAsk::default());
    let judge = Judge::default();
    let (d, st) = released();
    let (v, s) = (open(&d), st.path());
    let r = enigma_mcp::organizer::run(&v, s, emb.as_ref(), false, None, &now()).unwrap();
    assert_eq!(r["moved"].as_array().unwrap().len(), 2, "{r}");
    let r = enigma_mcp::consolidate::run(&v, s, &judge, false, emb.as_ref(), &now()).unwrap();
    assert_eq!(r["proposed"].as_array().unwrap().len(), 1, "{r}");
    let deps = enigma_mcp::librarian::Deps { extractor: Some(&Nothing), consolidator: Some(&judge), emb: emb.as_ref() };
    let r = enigma_mcp::librarian::run_sweep(&v, s, &deps, true, None, &now(), false).unwrap();
    assert_eq!(r["errors"], json!({}), "{r}");
    assert_eq!(r["steps"]["organize"]["moved"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!((&r["steps"]["consolidate"]["ran"], r["steps"]["consolidate"]["proposed"].as_array().unwrap().len()), (&json!(true), 1));
    let r = enigma_mcp::consolidate::run(&v, s, &judge, true, emb.as_ref(), &now()).unwrap();
    assert_eq!(r["applied"], true, "{r}");
    assert_eq!(judge.0.load(Ordering::SeqCst), 3, "the judge was reached by each consolidation");
    // the server's tools, with the codex stand-in as the consolidation judge
    let fake = common::fake_codex_dir();
    // SAFETY: the only test of this process, set before the server reads them
    unsafe {
        std::env::set_var("ENIGMA_VAULT_PATH", d.path());
        std::env::set_var("ENIGMA_STATE_DIR", s);
        std::env::set_var("ENIGMA_EXTRACTOR", "codex");
        std::env::set_var("PATH", common::sandbox_path(fake.path()));
    }
    let srv = Server::new(Profile::Full, emb.clone());
    let (d2, st2) = released();
    unsafe {
        std::env::set_var("ENIGMA_VAULT_PATH", d2.path());
        std::env::set_var("ENIGMA_STATE_DIR", st2.path());
    }
    assert_eq!(tool(&srv, "organize_vault")["moved"].as_array().unwrap().len(), 2);
    assert_eq!(tool(&srv, "consolidate_graph")["vectors"]["ready"], true);
    assert_eq!(emb.0.load(Ordering::SeqCst), 0, "the small model is never asked");
    // the commands, with no small model on disk
    let empty = tempfile::tempdir().unwrap();
    let run = |args: &[&str], sw: &str| {
        let (d, st) = released();
        std::fs::write(st.path().join("switches.json"), sw).unwrap();
        let mut cmd = std::process::Command::new(bin());
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_")) {
            cmd.env_remove(k);
        }
        let o = cmd
            .args(&args[..1])
            .arg(d.path())
            .args(&args[1..])
            .env("ENIGMA_STATE_DIR", st.path())
            .env("ENIGMA_EXTRACTOR", "codex")
            .env("PATH", common::sandbox_path(fake.path()))
            .env("HF_HUB_CACHE", empty.path())
            .output()
            .unwrap();
        (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    for args in [&["organize", "--dry-run"][..], &["consolidate"], &["librarian", "--dry-run"]] {
        let (ok, said) = run(args, RELEASED);
        assert!(ok, "{args:?}: {said}");
    }
    let (ok, said) = run(&["consolidate"], &RELEASED.replace(r#""merge_model": "on""#, r#""merge_model": "off""#));
    assert!(!ok && said.contains("cannot load embedding model"), "{said}");
}
