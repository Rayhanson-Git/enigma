//! acceptance/lanes.yaml LN-14 to LN-20: the merge judge follows the recorded lane (27 §2); LN-23 to LN-30: it
//! follows the allowance and the halts; LN-35 and LN-36: under full with no lane it makes no call. The judge reads ENIGMA_EXTRACTOR and ENIGMA_CONSOLIDATE_MODEL from its own
//! process, so LN-14 to LN-18 and LN-30 build it in a child process without them; LN-19, LN-20 and the commands
//! and tools of LN-23, LN-25 and LN-26 start the binary, which is a child already.
#![cfg(unix)]
mod common;
use common::released::{RELEASED, judges, merge, mode, pairs, printed, released, runs};
use common::{FnEmb, Mcp, bin, is_error, lite, now, open, read, sandbox_path, texts};
use enigma_mcp::error::Kind;
use enigma_mcp::extractor::{Cli, Complete};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const ASK: &str = "Some lines in this list may be duplicate entries.";
const NO_LANE: &str = "the merge judge needs a recorded lane while merge_model is not off: record extractor_lane first";
const NO_CLOUD: &str = enigma_mcp::extractor::NO_LANE;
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
            let st = sealed(&dir, json!({"mode": "lite", "merge_model": mode}));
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
    lite(st.path());
    let as_before = |state: Option<&Path>, why: &str| {
        assert_eq!(Cli::consolidation(None, state).unwrap().argv().unwrap(), line(&dir, &default), "{why}");
        assert_eq!(Cli::consolidation(Some("claude"), state).unwrap().argv().unwrap(), line(&dir, "claude"), "{why}");
    };
    as_before(Some(st.path()), "mode lite alone");
    Cli::consolidation(None, Some(st.path())).unwrap().complete_json(ASK).unwrap();
    assert_eq!(ran(&dir), if default == "codex" { (0, 1) } else { (1, 0) });
    assert_eq!(std::fs::read_dir(st.path()).unwrap().count(), 1, "nothing is written to the state folder beside switches.json");
    as_before(None, "no state folder");
    std::fs::write(st.path().join("switches.json"), r#"{"mode": "lite", "merge_model": "off"}"#).unwrap();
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
        Setup::over(released(), extra)
    }
    /// The released switches under the seal, over another vault and store.
    fn over((vault, state): (TempDir, TempDir), extra: Value) -> Setup {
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
    let no_lane = json!({"extractor_lane": null, "mode": "lite"});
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

// ---------------------------------------------- LN-23 to LN-30: the allowance and the halts

const CAP: &str = "cap reached: 2 of 2 calls today";
const WEEK: &str = "cap reached: 1 of 1 Codex calls this week";

fn tomorrow() -> String {
    (chrono::Local::now().date_naive() + chrono::Duration::days(1)).to_string()
}

/// The sentence of a lane that rests.
fn rests(lane: &str, until: &str) -> String {
    format!("the {lane} lane rests until {until} after a usage limit")
}

fn allowance(st: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(st.join("allowance.json")).unwrap_or_default()).unwrap_or(json!({}))
}

/// The allowance as a new day finds it: the count is of another day.
fn new_day(st: &Path) {
    let a = with(allowance(st), json!({"day": "2000-01-01"}));
    std::fs::write(st.join("allowance.json"), a.to_string()).unwrap();
}

fn halt_claude(st: &Path, until: &str) {
    std::fs::write(st.join("allowance.json"), json!({"halts": {"claude": until}}).to_string()).unwrap();
}

/// PAIRS with fresh stand-ins: the released switches under the seal with both programs and codex_home, plus
/// `extra` → (the stand-ins' folder, vault, state, the stand-ins).
fn paired(extra: Value) -> (PathBuf, TempDir, TempDir, TempDir) {
    let (stand_ins, (vault, st)) = (judges(), pairs(50));
    let dir = stand_ins.path().canonicalize().unwrap();
    let sw = with(serde_json::from_str(RELEASED).unwrap(), json!({"seal": "on", "claude_bin": dir.join("claude"), "codex_bin": dir.join("codex"), "codex_home": dir}));
    std::fs::write(st.path().join("switches.json"), with(sw, extra).to_string()).unwrap();
    (dir, vault, st, stand_ins)
}

/// The old model's stand-in: the first number of the identity text, one-hot, so a pair shares its vector.
fn numbered(t: &str) -> Vec<f64> {
    let i: usize = t.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()).and_then(|s| s.parse().ok()).unwrap_or(0);
    (0..50).map(|j| if j == i { 1.0 } else { 0.0 }).collect()
}

/// consolidate::run, dry, in the old space, with the judge the switches give for `backend`.
fn run_old(vault: &TempDir, st: &Path, backend: Option<&str>) -> Value {
    let judge = Cli::consolidation(backend, Some(st)).unwrap();
    enigma_mcp::consolidate::run(&open(vault), st, &judge, false, &FnEmb(numbered), &now()).unwrap()
}

/// An extractor that finds nothing: the sweep's index step makes no call.
struct Nothing;

impl enigma_mcp::extractor::Extract for Nothing {
    fn extract(&self, _: &str, _: &str) -> enigma_mcp::error::Result<enigma_mcp::graph::Extraction> {
        Ok(Default::default())
    }
}

/// SWEEP: an applying Librarian sweep `days` after NOW that builds its own judge → its consolidate step.
fn sweep(vault: &TempDir, st: &Path, days: i64) -> Value {
    let deps = enigma_mcp::librarian::Deps { extractor: Some(&Nothing), consolidator: None, emb: &FnEmb(numbered) };
    let r = enigma_mcp::librarian::run_sweep(&open(vault), st, &deps, true, None, &(now() + chrono::Duration::days(days)), false).unwrap();
    assert!(r["errors"].get("consolidate").is_none(), "{}", r["errors"]);
    r["steps"]["consolidate"].clone()
}

fn librarian_state(st: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(st.join("librarian_state.json")).unwrap()).unwrap()
}

/// How many entities the Librarian holds as checked, in the block of the space `merge_model` gives.
fn checked(st: &Path, merge_model: &str) -> usize {
    let state = librarian_state(st);
    let block = if merge_model == "off" { &state["consolidation"] } else { &state["consolidation"]["google"] };
    block["checked_hash"].as_object().map_or(0, |o| o.len())
}

/// (stopped, waiting_batches) of a result; a run that did not stop has neither key.
fn stop(r: &Value) -> (Option<&str>, Option<u64>) {
    (r.get("stopped").and_then(Value::as_str), r.get("waiting_batches").and_then(Value::as_u64))
}

/// The five ways of LN-23, each on PAIRS made anew by `fresh` → what each printed or returned (the Librarian's
/// consolidate step), with its setup and what `librarian --dry-run` printed before its JSON.
fn five_ways(fresh: &dyn Fn(Value) -> Setup) -> Vec<(&'static str, Value, Setup, String)> {
    let mut out = vec![];
    for (site, args) in [("consolidate", &["consolidate"][..]), ("consolidate --apply", &["consolidate", "--apply"]), ("librarian --dry-run", &["librarian", "--dry-run"])] {
        let s = fresh(json!({}));
        let o = s.command(args);
        assert!(o.status.success(), "{site}: {o:?}");
        let r = printed(&o.stdout);
        let r = if site.starts_with("librarian") { r["steps"]["consolidate"].clone() } else { r };
        out.push((site, r, s, String::from_utf8_lossy(&o.stdout).into_owned()));
    }
    for (delegation, site) in [("off", "consolidate_graph"), ("on", "consolidate_graph, delegated")] {
        let s = fresh(json!({"delegation": delegation}));
        let r = s.tool();
        assert!(!is_error(&r), "{site}: {r}");
        out.push((site, serde_json::from_str(&texts(&r).join("")).unwrap(), s, String::new()));
    }
    out
}

#[test]
fn lanes_ln_23() {
    let line = format!("; stopped: {CAP}; 1 batches wait\n");
    for (site, r, s, text) in five_ways(&|extra| Setup::over(pairs(50), with(json!({"daily_calls": "2"}), extra))) {
        assert_eq!(stop(&r), (Some(CAP), Some(1)), "{site}: {r}");
        assert_eq!((&r["proposed"], &r["skipped_batches"]), (&merge(), &json!(0)), "{site}: the batches judged before the stop are kept: {r}");
        assert_eq!((s.ran(), &allowance(s.state.path())["used"]), ((2, 0), &json!(2)), "{site}: two calls, each counted");
        match site {
            "consolidate --apply" => assert_eq!((&r["applied"], &r["merged_entities"]), (&json!(true), &json!(1)), "{r}"),
            "librarian --dry-run" => assert!(text.contains(&line), "{text}"),
            _ => {}
        }
    }
}

#[test]
fn lanes_ln_24() {
    for merge_model in ["off", "on", "propose"] {
        let (dir, vault, st, _stand_ins) = paired(json!({"merge_model": merge_model, "daily_calls": "2"}));
        let first = sweep(&vault, st.path(), 0);
        assert_eq!((&first["ran"], &first["reason"], stop(&first)), (&json!(true), &json!("100 unchecked"), (Some(CAP), Some(1))), "{merge_model}: {first}");
        assert_eq!((ran(&dir), checked(st.path(), merge_model)), ((2, 0), 80), "{merge_model}: the batch that waited is not recorded as checked");
        assert_eq!(stop(&librarian_state(st.path())["steps"]["consolidate"]), (Some(CAP), Some(1)), "{merge_model}: the stored summary");
        let report = read(&vault, "Claude/Librarian.md");
        assert!(report.contains(&format!("; stopped: {CAP}; 1 batches wait\n")), "{merge_model}: {report}");
        new_day(st.path());
        let second = sweep(&vault, st.path(), 0);
        assert_eq!((&second["reason"], stop(&second)), (&json!("20 unchecked"), (None, None)), "{merge_model}: {second}");
        assert_eq!((ran(&dir), checked(st.path(), merge_model)), ((3, 0), 100), "{merge_model}: the next pass took the rest up");
    }
}

#[test]
fn lanes_ln_25() {
    // a rest far ahead, so a run that crosses midnight still finds the lane resting until the date the test expects
    let far = "2999-12-31";
    let why = rests("claude", far);
    let resting = json!({"halts": {"claude": far}});
    let fresh = |extra| {
        let s = Setup::over(pairs(50), extra);
        halt_claude(s.state.path(), far);
        s
    };
    for (site, r, s, _) in five_ways(&fresh) {
        assert_eq!(stop(&r), (Some(why.as_str()), Some(3)), "{site}: {r}");
        assert_eq!((&r["proposed"], &r["skipped_batches"]), (&json!([]), &json!(0)), "{site}: {r}");
        assert_eq!(s.ran(), (0, 0), "{site}: no program starts");
        assert_eq!(allowance(s.state.path()), resting, "{site}: nothing is reserved");
    }
    let today = chrono::Local::now().date_naive().to_string();
    for merge_model in ["off", "on", "propose"] {
        let (dir, vault, st, _stand_ins) = paired(json!({"merge_model": merge_model}));
        halt_claude(st.path(), far);
        let step = sweep(&vault, st.path(), 0);
        assert_eq!((&step["reason"], stop(&step)), (&json!("100 unchecked"), (Some(why.as_str()), Some(3))), "{merge_model}: {step}");
        assert_eq!((ran(&dir), checked(st.path(), merge_model)), ((0, 0), 0), "{merge_model}: nothing was judged, nothing is recorded");
        assert_eq!(allowance(st.path()), resting, "{merge_model}: nothing is reserved");
        // a halt that ends today is over
        halt_claude(st.path(), &today);
        let step = sweep(&vault, st.path(), 0);
        assert_eq!((&step["reason"], stop(&step)), (&json!("100 unchecked"), (None, None)), "{merge_model}: {step}");
        assert_eq!((ran(&dir), checked(st.path(), merge_model)), ((3, 0), 100), "{merge_model}");
        // the backstop's entities were recorded by that pass: a batch of them that waits is taken out again
        halt_claude(st.path(), far);
        let step = sweep(&vault, st.path(), 15);
        assert_eq!((&step["reason"], stop(&step)), (&json!("backstop (100)"), (Some(why.as_str()), Some(3))), "{merge_model}: {step}");
        assert_eq!((ran(&dir), checked(st.path(), merge_model)), ((3, 0), 0), "{merge_model}: the next pass takes them up again");
        halt_claude(st.path(), &today);
        let step = sweep(&vault, st.path(), 15);
        assert_eq!((&step["reason"], stop(&step)), (&json!("100 unchecked"), (None, None)), "{merge_model}: {step}");
        assert_eq!((ran(&dir), checked(st.path(), merge_model)), ((6, 0), 100), "{merge_model}");
    }
}

#[test]
fn lanes_ln_26() {
    // the program rests the lane until its own tomorrow: the expected words come from the date it recorded, which is
    // tomorrow as the test saw it before or after the call, should the run cross midnight
    let halted = |st: &Path, before: &str| {
        let until = allowance(st)["halts"]["claude"].as_str().unwrap_or_default().to_string();
        assert!(until == before || until == tomorrow(), "halted until {until:?}");
        until
    };
    // from its first start, by the command
    let s = Setup::over(pairs(50), json!({}));
    mode(s.judges.path(), "claude", "limit1");
    for run in ["the limit's reply", "the lane rests"] {
        let before = tomorrow();
        let o = s.command(&["consolidate"]);
        assert!(o.status.success(), "{run}: {o:?}");
        let r = printed(&o.stdout);
        let why = rests("claude", &halted(s.state.path(), &before));
        assert_eq!((stop(&r), &r["skipped_batches"]), ((Some(why.as_str()), Some(3)), &json!(0)), "{run}: {r}");
        assert_eq!((s.ran(), &allowance(s.state.path())["used"]), ((1, 0), &json!(1)), "{run}: one call, and the lane is halted");
    }
    // from its third start, in an applying sweep: the limit is the last batch's reply
    for merge_model in ["off", "on", "propose"] {
        let (dir, vault, st, _stand_ins) = paired(json!({"merge_model": merge_model}));
        mode(&dir, "claude", "limit3");
        let before = tomorrow();
        let step = sweep(&vault, st.path(), 0);
        let why = rests("claude", &halted(st.path(), &before));
        assert_eq!((stop(&step), &step["skipped_batches"]), ((Some(why.as_str()), Some(1)), &json!(0)), "{merge_model}: {step}");
        assert_eq!(&step[if merge_model == "propose" { "would_merge" } else { "proposed" }], &merge(), "{merge_model}: {step}");
        assert_eq!(ran(&dir), (3, 0), "{merge_model}");
        assert_eq!(checked(st.path(), merge_model), 80, "{merge_model}: the batch whose reply was the limit is not recorded as checked");
    }
}

#[test]
fn lanes_ln_27() {
    let run = |extra: Value, reply: &str| {
        let (dir, vault, st, _stand_ins) = paired(with(json!({"merge_model": "off"}), extra));
        mode(&dir, "claude", reply);
        let r = run_old(&vault, st.path(), None);
        (ran(&dir).0, allowance(st.path())["used"].clone(), r)
    };
    let (starts, used, r) = run(json!({}), "");
    assert_eq!((starts, used, stop(&r)), (3, json!(3), (None, None)), "one counted call for each batch: {r}");
    let (starts, used, r) = run(json!({}), "prose");
    assert_eq!((starts, used, &r["skipped_batches"], stop(&r)), (6, json!(6), &json!(3), (None, None)), "each retry is a call of its own: {r}");
    let (starts, used, r) = run(json!({"daily_calls": "3"}), "prose");
    assert_eq!((starts, used, &r["skipped_batches"]), (3, json!(3), &json!(1)), "{r}");
    assert_eq!(stop(&r), (Some("cap reached: 3 of 3 calls today"), Some(2)), "the second batch's retry is refused: {r}");
}

#[test]
fn lanes_ln_28() {
    let codex = |extra: Value, reply: &str| {
        let (dir, vault, st, _stand_ins) = paired(with(json!({"merge_model": "off", "extractor_lane": "codex"}), extra));
        std::fs::write(st.path().join("codex-preflight.json"), r#"{"passed": true}"#).unwrap();
        mode(&dir, "codex", reply);
        let r = run_old(&vault, st.path(), None);
        (ran(&dir), allowance(st.path()), r)
    };
    let (starts, a, r) = codex(json!({"codex_week_calls": "1"}), "");
    assert_eq!((starts, &a["codex_week_used"], stop(&r)), ((0, 1), &json!(1), (Some(WEEK), Some(2))), "{r}");
    let (starts, a, r) = codex(json!({}), "limit1");
    let until = a["halts"]["codex"].as_str().expect("the codex lane is halted").to_string();
    let monday = chrono::NaiveDate::parse_from_str(&until, "%Y-%m-%d").unwrap();
    assert_eq!((starts, chrono::Datelike::weekday(&monday)), ((0, 1), chrono::Weekday::Mon));
    assert_eq!(stop(&r), (Some(rests("codex", &until).as_str()), Some(3)), "{r}");
}

#[test]
fn lanes_ln_29() {
    let no_lane = |extra: Value, backend: &str| {
        let (dir, vault, st, _stand_ins) = paired(with(json!({"mode": "lite", "merge_model": "off", "extractor_lane": null}), extra));
        let r = run_old(&vault, st.path(), Some(backend));
        (ran(&dir), st.path().join("allowance.json").exists(), r)
    };
    let (starts, _, r) = no_lane(json!({"daily_calls": "2"}), "claude");
    assert_eq!((starts, stop(&r)), ((2, 0), (Some(CAP), Some(1))), "{r}");
    let (starts, _, r) = no_lane(json!({"codex_week_calls": "1"}), "codex");
    assert_eq!((starts, stop(&r)), ((0, 1), (Some(WEEK), Some(2))), "{r}");
    // the weekly Codex budget does not count a claude judge
    let (starts, written, r) = no_lane(json!({"codex_week_calls": "1"}), "claude");
    assert_eq!((starts, written, stop(&r)), ((3, 0), false, (None, None)), "{r}");
}

#[test]
fn lanes_ln_30() {
    for env in [&[][..], &[("ENIGMA_EXTRACTOR", "claude")]] {
        in_child("ln_30_child", env);
    }
}

#[test]
fn ln_30_child() {
    let Some(dir) = child() else { return };
    let claude = std::env::var("ENIGMA_EXTRACTOR").is_ok();
    let files = |st: &Path| {
        let mut names: Vec<String> = std::fs::read_dir(st).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    };
    let result = |proposed: Value, skipped: u64| json!({"entities": 100, "proposed": proposed, "applied": false, "merged_entities": 0, "skipped_batches": skipped});
    // lite with nothing else set: the judge of 06 §5.4, a call for each batch and the result's five keys
    let (vault, st) = pairs(50);
    lite(st.path());
    let before = files(st.path());
    assert_eq!(run_old(&vault, st.path(), None), result(if claude { merge() } else { json!([]) }, 0));
    assert_eq!(ran(&dir), if claude { (3, 0) } else { (0, 3) }, "the calls of before");
    assert_eq!(files(st.path()), before, "nothing is written to the state folder");
    if !claude {
        return;
    }
    // under the seal with neither a lane nor a cap a usage limit is a skipped batch, and the next batch is still asked
    std::fs::write(st.path().join("switches.json"), json!({"mode": "lite", "seal": "on", "claude_bin": dir.join("claude")}).to_string()).unwrap();
    mode(&dir, "claude", "limit1");
    assert_eq!(run_old(&vault, st.path(), None), result(json!([]), 3));
    assert_eq!(ran(&dir), (6, 0), "every batch still gets its call");
    assert!(!st.path().join("allowance.json").exists(), "nothing is reserved and no lane is halted");
}

#[test]
fn lanes_ln_31() {
    // 08 §3.5 step 8: a counted judge's batch whose call failed got no verdict; its entities are not held as checked
    for merge_model in ["off", "propose"] {
        let (dir, vault, st, _stand_ins) = paired(json!({"mode": "lite", "merge_model": merge_model}));
        mode(&dir, "claude", "prose");
        let first = sweep(&vault, st.path(), 0);
        assert_eq!((&first["skipped_batches"], stop(&first)), (&json!(3), (None, None)), "{merge_model}: {first}");
        assert_eq!(checked(st.path(), merge_model), 0, "{merge_model}: no batch got a verdict, so none is recorded as checked");
        mode(&dir, "claude", "");
        let second = sweep(&vault, st.path(), 0);
        assert_eq!((&second["reason"], &second["skipped_batches"]), (&json!("100 unchecked"), &json!(0)), "{merge_model}: {second}");
        assert_eq!(checked(st.path(), merge_model), 100, "{merge_model}: the next pass took them up");
    }
    // a judge that is not counted (no lane, no cap) records a skipped batch as before
    let (dir, vault, st, _stand_ins) = paired(json!({"mode": "lite", "merge_model": "off"}));
    std::fs::write(st.path().join("switches.json"), json!({"mode": "lite", "seal": "on", "claude_bin": dir.join("claude")}).to_string()).unwrap();
    mode(&dir, "claude", "prose");
    let deps = enigma_mcp::librarian::Deps { extractor: Some(&Nothing), consolidator: Some(&Cli::consolidation(Some("claude"), Some(st.path())).unwrap()), emb: &FnEmb(numbered) };
    let r = enigma_mcp::librarian::run_sweep(&open(&vault), st.path(), &deps, true, None, &now(), false).unwrap();
    assert_eq!(r["steps"]["consolidate"]["skipped_batches"], json!(3), "{r}");
    assert_eq!(checked(st.path(), "off"), 100, "an uncounted judge is as in 1.3.1");
}

#[test]
fn lanes_ln_35() {
    for env in [&[][..], &[("ENIGMA_EXTRACTOR", "claude")]] {
        in_child("ln_35_child", env);
    }
}

#[test]
fn ln_35_child() {
    let Some(dir) = child() else { return };
    // under full the judge reads only a recorded lane: with none, whatever merge_model, the flag and the variable say,
    // it is built, and each batch it is given waits with nothing started and nothing reserved
    for merge_model in ["on", "propose", "off"] {
        for backend in [None, Some("claude"), Some("codex")] {
            let st = sealed(&dir, json!({"merge_model": merge_model, "codex_home": dir}));
            let e = Cli::consolidation(backend, Some(st.path())).unwrap().complete_json(ASK).unwrap_err();
            assert_eq!((e.kind, e.msg.as_str()), (Kind::CapReached, NO_CLOUD), "{merge_model} {backend:?}");
            assert_eq!(std::fs::read_dir(st.path()).unwrap().count(), 1, "{merge_model} {backend:?}: only switches.json");
        }
    }
    let st = tempfile::tempdir().unwrap();
    let e = Cli::consolidation(None, Some(st.path())).unwrap().complete_json(ASK).unwrap_err();
    assert_eq!((e.kind, e.msg.as_str()), (Kind::CapReached, NO_CLOUD), "no switch file");
    assert_eq!(ran(&dir), (0, 0), "no program starts");
}

#[test]
fn lanes_ln_36() {
    let line = format!("; stopped: {NO_CLOUD}; 3 batches wait\n");
    for (site, r, s, text) in five_ways(&|extra| Setup::over(pairs(50), with(json!({"extractor_lane": null}), extra))) {
        assert_eq!(stop(&r), (Some(NO_CLOUD), Some(3)), "{site}: {r}");
        assert_eq!((&r["proposed"], &r["skipped_batches"]), (&json!([]), &json!(0)), "{site}: {r}");
        assert_eq!(s.ran(), (0, 0), "{site}: no program starts");
        assert!(!s.state.path().join("allowance.json").exists(), "{site}: nothing is reserved");
        if site == "librarian --dry-run" {
            assert!(text.contains(&line), "{text}");
        }
    }
}
