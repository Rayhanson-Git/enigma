//! acceptance/lanes.yaml LN-14 to LN-20: the merge judge follows the recorded lane (27 §2). The judge reads
//! ENIGMA_EXTRACTOR and ENIGMA_CONSOLIDATE_MODEL from its own process, so LN-14 to LN-18 build it in a child
//! process without them; LN-19 and LN-20 start the binary, which is a child already.
#![cfg(unix)]
mod common;
use common::released::{RELEASED, judges, merge, printed, released, runs};
use common::{Mcp, bin, is_error, sandbox_path, texts};
use enigma_mcp::error::Kind;
use enigma_mcp::extractor::{Cli, Complete};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const ASK: &str = "Some lines in this list may be duplicate entries.";
const NO_LANE: &str = "the merge judge needs a recorded lane while merge_model is not off: record extractor_lane first";
const NO_CODEX: &str = "the merge judge cannot use Codex: extractor_lane is codex, and Codex needs seal on, codex_home set and a passed preflight";

/// Runs the named test again in a child: no ENIGMA_* variable but `env`, and fresh stand-ins as the only
/// extractor programs on PATH.
fn in_child(test: &str, env: &[(&str, &str)]) {
    let stand_ins = judges();
    let dir = stand_ins.path().canonicalize().unwrap();
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_")) {
        cmd.env_remove(k);
    }
    let out = cmd.args([test, "--exact", "--nocapture"]).env("JUDGES", &dir).env("PATH", sandbox_path(&dir)).envs(env.iter().copied()).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains("1 passed"), "{test} {env:?}: {text}{}", String::from_utf8_lossy(&out.stderr));
}

/// The stand-ins' folder when this process is such a child.
fn child() -> Option<PathBuf> {
    std::env::var_os("JUDGES").map(PathBuf::from)
}

/// `base` with `extra` laid over it; a null takes a key out.
fn with(mut base: Value, extra: Value) -> Value {
    for (k, v) in extra.as_object().unwrap() {
        if v.is_null() {
            base.as_object_mut().unwrap().remove(k);
        } else {
            base[k] = v.clone();
        }
    }
    base
}

/// A state folder with the seal on and both programs set, plus `extra`.
fn sealed(dir: &Path, extra: Value) -> TempDir {
    let st = tempfile::tempdir().unwrap();
    let sw = with(json!({"seal": "on", "claude_bin": dir.join("claude"), "codex_bin": dir.join("codex")}), extra);
    std::fs::write(st.path().join("switches.json"), sw.to_string()).unwrap();
    st
}

/// How often (claude, codex) were started.
fn ran(dir: &Path) -> (usize, usize) {
    (runs(dir, "claude"), runs(dir, "codex"))
}

/// The error of a judge that must not be built.
fn refused(backend: Option<&str>, st: &TempDir) -> (Kind, String) {
    let e = Cli::consolidation(backend, Some(st.path())).err().expect("the judge must not be built");
    (e.kind, e.msg)
}

/// The unsealed command line of 06 §5.4 for a stand-in found on PATH.
fn line(dir: &Path, backend: &str) -> Vec<String> {
    let rest: &[&str] = if backend == "claude" { &["-p", "--model", "sonnet", "--tools", "", "--strict-mcp-config"] } else { &["exec", "--sandbox", "read-only"] };
    std::iter::once(dir.join(backend).to_string_lossy().into_owned()).chain(rest.iter().map(|s| s.to_string())).collect()
}

#[test]
fn lanes_ln_14() {
    for env in [&[][..], &[("ENIGMA_EXTRACTOR", "codex")], &[("ENIGMA_CONSOLIDATE_MODEL", "big")]] {
        in_child("ln_14_child", env);
    }
}

#[test]
fn ln_14_child() {
    let Some(dir) = child() else { return };
    let model = std::env::var("ENIGMA_CONSOLIDATE_MODEL").unwrap_or_else(|_| "sonnet".into());
    let mut calls = 0;
    for lane in ["claude", "both"] {
        for backend in [None, Some("codex")] {
            let st = sealed(&dir, json!({"extractor_lane": lane}));
            Cli::consolidation(backend, Some(st.path())).unwrap().complete_json(ASK).unwrap_or_else(|e| panic!("{lane} {backend:?}: {}", e.msg));
            calls += 1;
            assert_eq!(ran(&dir), (calls, 0), "{lane} {backend:?}: claude judges, codex never starts");
            let args = std::fs::read_to_string(dir.join("claude.args")).unwrap();
            assert!(args.contains(&format!("--model\n{model}\n")), "the judge keeps its own model: {args}");
            let log = std::fs::read_to_string(st.path().join("calls.jsonl")).unwrap();
            let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
            assert_eq!((&last["backend"], &last["asked"], &last["outcome"]), (&json!("claude"), &json!(model), &json!("ok")));
        }
    }
}

#[test]
fn lanes_ln_15() {
    in_child("ln_15_child", &[("ENIGMA_EXTRACTOR", "claude")]);
}

#[test]
fn ln_15_child() {
    let Some(dir) = child() else { return };
    let pass = |st: &TempDir| std::fs::write(st.path().join("codex-preflight.json"), r#"{"passed": true}"#).unwrap();
    let st = sealed(&dir, json!({"extractor_lane": "codex", "codex_home": dir}));
    pass(&st);
    Cli::consolidation(Some("claude"), Some(st.path())).unwrap().complete_json(ASK).unwrap();
    assert_eq!(ran(&dir), (0, 1), "codex judges, claude never starts");
    // one of the three conditions missing: the seal, the home, the preflight
    for (extra, passed) in [(json!({"codex_home": dir, "seal": "off"}), true), (json!({}), true), (json!({"codex_home": dir}), false)] {
        let st = sealed(&dir, with(json!({"extractor_lane": "codex"}), extra.clone()));
        if passed {
            pass(&st);
        }
        assert_eq!(refused(Some("claude"), &st), (Kind::ExtractorError, NO_CODEX.into()), "{extra}");
    }
    assert_eq!(ran(&dir), (0, 1), "a refusal starts nothing");
}

#[test]
fn lanes_ln_16() {
    for env in [&[][..], &[("ENIGMA_EXTRACTOR", "claude")]] {
        in_child("ln_16_child", env);
    }
}

#[test]
fn ln_16_child() {
    let Some(dir) = child() else { return };
    for mode in ["on", "propose"] {
        for backend in [None, Some("claude")] {
            let st = sealed(&dir, json!({"merge_model": mode}));
            assert_eq!(refused(backend, &st), (Kind::ExtractorError, NO_LANE.into()), "{mode} {backend:?}");
        }
    }
    assert_eq!(ran(&dir), (0, 0), "a refusal starts nothing");
}

#[test]
fn lanes_ln_17() {
    for env in [&[][..], &[("ENIGMA_EXTRACTOR", "claude")]] {
        in_child("ln_17_child", env);
    }
}

#[test]
fn ln_17_child() {
    let Some(dir) = child() else { return };
    let default = std::env::var("ENIGMA_EXTRACTOR").unwrap_or_else(|_| "codex".into());
    let st = tempfile::tempdir().unwrap();
    let as_before = |state: Option<&Path>, why: &str| {
        assert_eq!(Cli::consolidation(None, state).unwrap().argv().unwrap(), line(&dir, &default), "{why}");
        assert_eq!(Cli::consolidation(Some("claude"), state).unwrap().argv().unwrap(), line(&dir, "claude"), "{why}");
    };
    as_before(Some(st.path()), "no switches.json");
    Cli::consolidation(None, Some(st.path())).unwrap().complete_json(ASK).unwrap();
    assert_eq!(ran(&dir), if default == "codex" { (0, 1) } else { (1, 0) });
    assert_eq!(std::fs::read_dir(st.path()).unwrap().count(), 0, "nothing is written to the state folder");
    as_before(None, "no state folder");
    std::fs::write(st.path().join("switches.json"), r#"{"merge_model": "off"}"#).unwrap();
    as_before(Some(st.path()), "merge_model off and no lane");
}

#[test]
fn lanes_ln_18() {
    in_child("ln_18_child", &[]);
}

#[test]
fn ln_18_child() {
    let Some(dir) = child() else { return };
    let st = sealed(&dir, json!({"extractor_lane": "gemini"}));
    assert_eq!(refused(None, &st), (Kind::ExtractorError, "extractor_lane must be claude, codex or both, got gemini".into()));
    for extra in [json!({"extractor_lane": "claude"}), json!({"merge_model": "on"})] {
        assert_eq!(refused(Some("bogus"), &sealed(&dir, extra.clone())), (Kind::ExtractorError, "Unknown backend: bogus".into()), "{extra}");
    }
    assert_eq!(ran(&dir), (0, 0));
}

/// The released setup under the seal: HM-25's vault, store and switches, the judge's stand-ins and an empty
/// model cache.
struct Setup {
    vault: TempDir,
    state: TempDir,
    judges: TempDir,
    no_model: TempDir,
}

impl Setup {
    fn new(extra: Value) -> Setup {
        let (vault, state) = released();
        let judges = judges();
        let sw = with(serde_json::from_str(RELEASED).unwrap(), json!({"seal": "on", "claude_bin": judges.path().canonicalize().unwrap().join("claude")}));
        std::fs::write(state.path().join("switches.json"), with(sw, extra).to_string()).unwrap();
        Setup { vault, state, judges, no_model: tempfile::tempdir().unwrap() }
    }
    /// The environment of a plain shell, or of a server as `mcp-sync` registers it: no ENIGMA_EXTRACTOR.
    fn env(&self) -> [(&'static str, String); 3] {
        let path = |d: &TempDir| d.path().to_string_lossy().into_owned();
        [("ENIGMA_STATE_DIR", path(&self.state)), ("PATH", sandbox_path(self.judges.path())), ("HF_HUB_CACHE", path(&self.no_model))]
    }
    /// `enigma-mcp {args[0]} VAULT {args[1..]}`.
    fn command(&self, args: &[&str]) -> Output {
        let mut cmd = Command::new(bin());
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_")) {
            cmd.env_remove(k);
        }
        cmd.args(&args[..1]).arg(self.vault.path()).args(&args[1..]).envs(self.env()).output().unwrap()
    }
    /// consolidate_graph() of a server over this vault → its result.
    fn tool(&self) -> Value {
        let env = self.env();
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let mut m = Mcp::vault(self.vault.path(), self.state.path(), &env);
        let r = m.call("consolidate_graph", json!({}));
        m.close();
        r
    }
    fn ran(&self) -> (usize, usize) {
        ran(self.judges.path())
    }
}

#[test]
fn lanes_ln_19() {
    let judged = |r: &Value, s: &Setup, site: &str| {
        assert_eq!((&r["proposed"], &r["skipped_batches"]), (&merge(), &json!(0)), "{site}: {r}");
        assert_eq!(s.ran(), (1, 0), "{site}: claude judged once, codex never started");
    };
    let s = Setup::new(json!({}));
    let o = s.command(&["consolidate"]);
    assert!(o.status.success(), "{o:?}");
    judged(&printed(&o.stdout), &s, "enigma-mcp consolidate");
    let s = Setup::new(json!({}));
    let o = s.command(&["librarian", "--dry-run"]);
    assert!(o.status.success(), "{o:?}");
    judged(&printed(&o.stdout)["steps"]["consolidate"], &s, "the Librarian's consolidate step");
    for (delegation, site) in [("off", "consolidate_graph"), ("on", "consolidate_graph, delegated")] {
        let s = Setup::new(json!({"delegation": delegation}));
        let r = s.tool();
        assert!(!is_error(&r), "{site}: {r}");
        judged(&serde_json::from_str(&texts(&r).join("")).unwrap(), &s, site);
    }
}

#[test]
fn lanes_ln_20() {
    let no_lane = json!({"extractor_lane": null});
    // the command and the tool refuse before the store is read: no not-ready result
    let s = Setup::new(no_lane.clone());
    std::fs::remove_file(s.state.path().join("passages.db")).unwrap();
    let o = s.command(&["consolidate"]);
    assert_eq!((o.status.code(), String::from_utf8_lossy(&o.stdout).as_ref(), String::from_utf8_lossy(&o.stderr).as_ref()), (Some(1), "", format!("error: ExtractorError: {NO_LANE}\n").as_str()));
    let r = s.tool();
    assert!(is_error(&r) && texts(&r).join("").ends_with(NO_LANE), "{r}");
    assert_eq!(s.ran(), (0, 0));
    // the Librarian has a slice to check: the refusal is its consolidate step's error
    let s = Setup::new(no_lane);
    let o = s.command(&["librarian", "--dry-run"]);
    let r = printed(&o.stdout);
    assert_eq!((o.status.code(), &r["errors"]["consolidate"]), (Some(1), &json!(format!("ExtractorError: {NO_LANE}"))), "{r}");
    assert_eq!(s.ran(), (0, 0));
}
