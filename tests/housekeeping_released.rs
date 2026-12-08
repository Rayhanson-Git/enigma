//! acceptance/housekeeping.yaml HM-25 and HR-01: in the released setup, and with no switch file, the small model is
//! never asked or loaded by the housekeeping jobs. Its own process, since HM-25's server finds its vault and state in
//! the environment; HR-01 passes its vault and state by hand and its commands their whole environment.
#![cfg(unix)]
mod common;
use common::released::{RELEASED, judges, merge, printed, released, runs};
use common::{bin, now, open};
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

/// The judge's stand-in: merges the first pair and keeps its prompts.
#[derive(Default)]
struct Judge(std::sync::Mutex<Vec<String>>);

impl enigma_mcp::extractor::Complete for Judge {
    fn complete_json(&self, prompt: &str) -> enigma_mcp::error::Result<Value> {
        self.0.lock().unwrap().push(prompt.to_string());
        Ok(json!({"merges": [{"type": "person", "canonical": "Quillmarsh 0", "duplicates": ["Brambleton 0"]}]}))
    }
}

struct Nothing;

impl enigma_mcp::extractor::Extract for Nothing {
    fn extract(&self, _: &str, _: &str) -> enigma_mcp::error::Result<enigma_mcp::graph::Extraction> {
        Ok(enigma_mcp::graph::Extraction::default())
    }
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
    let prompts = judge.0.lock().unwrap();
    assert_eq!(prompts.len(), 3, "the judge was reached by each consolidation");
    for p in prompts.iter() {
        // by first passages Vexcalibre is apart and not sent; without the mutual test Thistlecomb is sent
        assert!(p.contains("person | Vexcalibre | -") && !p.contains("Thistlecomb"), "the recorded shape and mutual test choose who is sent: {p}");
    }
    // the server's tools: the recorded lane picks the judge among the stand-ins on PATH (27 §2)
    let fake = judges();
    // SAFETY: set before the server reads them; HR-01, the other test of this process, passes its vault and state by hand and gives its commands their whole environment
    unsafe {
        std::env::set_var("ENIGMA_VAULT_PATH", d.path());
        std::env::set_var("ENIGMA_STATE_DIR", s);
        std::env::remove_var("ENIGMA_EXTRACTOR");
        std::env::set_var("PATH", common::sandbox_path(fake.path()));
    }
    let srv = Server::new(Profile::Full, emb.clone());
    let (d2, st2) = released();
    unsafe {
        std::env::set_var("ENIGMA_VAULT_PATH", d2.path());
        std::env::set_var("ENIGMA_STATE_DIR", st2.path());
    }
    assert_eq!(tool(&srv, "organize_vault")["moved"].as_array().unwrap().len(), 2);
    let r = tool(&srv, "consolidate_graph");
    assert_eq!((&r["vectors"]["ready"], &r["proposed"], &r["skipped_batches"]), (&json!(true), &merge(), &json!(0)), "{r}");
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
            .env("PATH", common::sandbox_path(fake.path()))
            .env("HF_HUB_CACHE", empty.path())
            .output()
            .unwrap();
        (o.status.success(), o.stdout.clone(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    for args in [&["organize", "--dry-run"][..], &["consolidate"], &["librarian", "--dry-run"]] {
        let (ok, out, said) = run(args, RELEASED);
        assert!(ok, "{args:?}: {said}");
        // the judge's own reply came back: the call was made and it succeeded
        let r = match args[0] {
            "consolidate" => printed(&out),
            "librarian" => printed(&out)["steps"]["consolidate"].clone(),
            _ => continue,
        };
        assert_eq!((&r["proposed"], &r["skipped_batches"]), (&merge(), &json!(0)), "{args:?}: {said}");
    }
    let (ok, _, said) = run(&["consolidate"], &RELEASED.replace(r#""merge_model": "on""#, r#""merge_model": "off""#));
    assert!(!ok && said.contains("cannot load embedding model"), "{said}");
    assert_eq!((runs(fake.path(), "claude"), runs(fake.path(), "codex")), (3, 0), "claude judged for the tool and the two commands; codex never started");
}

#[test]
fn housekeeping_hr_01() {
    // 22 §1: no switch file is full, and under full no housekeeping path asks or loads the small model
    let emb = NeverAsk::default();
    let (d, st) = released();
    std::fs::remove_file(st.path().join("switches.json")).unwrap();
    let (v, s) = (open(&d), st.path());
    let r = enigma_mcp::organizer::run(&v, s, &emb, false, None, &now()).unwrap();
    assert_eq!(r["moved"], json!([]), "propose moves nothing: {r}");
    let r = enigma_mcp::consolidate::run(&v, s, &Judge::default(), false, &emb, &now()).unwrap();
    assert!(r.get("vectors").is_some(), "the merge job is not off: {r}");
    assert_eq!(emb.0.load(Ordering::SeqCst), 0, "the small model is never asked");
    let empty = tempfile::tempdir().unwrap();
    // consolidate too: with no lane its judge waits (27 §2), so the command reaches its not-ready result
    for args in [&["organize", "--dry-run"][..], &["consolidate"], &["librarian", "--dry-run"]] {
        let o = std::process::Command::new(bin())
            .env_clear()
            .args(&args[..1])
            .arg(d.path())
            .args(&args[1..])
            .env("ENIGMA_STATE_DIR", s)
            .env("HOME", s)
            .env("PATH", common::sandbox_path(empty.path()))
            .env("HF_HUB_CACHE", empty.path())
            .output()
            .unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(o.status.success() && !said.contains("cannot load embedding model"), "{args:?}: {said}");
    }
    assert!(!s.join("switches.json").exists(), "nothing wrote a switch file");
}
