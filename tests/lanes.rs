//! acceptance/lanes.yaml
#![cfg(unix)]
mod common;
use common::{bin, make_executable, sandbox_path, write_file};
use enigma_mcp::error::Kind;
use enigma_mcp::lanes;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

struct Rig {
    dir: tempfile::TempDir,
    state: tempfile::TempDir,
    vault: tempfile::TempDir,
}

const REPLY_CLAUDE: &str = r#"{"type":"result","is_error":false,"result":"{\"entities\": [{\"name\": \"Shared\", \"type\": \"topic\"}, {\"name\": \"FromClaude\", \"type\": \"topic\"}], \"relations\": []}","modelUsage":{"m":{}}}"#;
const REPLY_CODEX: &str = r#"{"entities": [{"name": "Shared", "type": "topic"}, {"name": "FromCodex", "type": "topic"}], "relations": []}"#;
// a reply that holds no JSON object: claude wraps its text in its JSON reply, codex prints it as it is
const PROSE_CLAUDE: &str = r#"{"type":"result","is_error":false,"result":"no json here","modelUsage":{"m":{}}}"#;

impl Rig {
    fn new() -> Rig {
        let r = Rig { dir: tempfile::tempdir().unwrap(), state: tempfile::tempdir().unwrap(), vault: tempfile::tempdir().unwrap() };
        for (name, reply, prose) in [("claude", REPLY_CLAUDE, PROSE_CLAUDE), ("codex", REPLY_CODEX, "no json here")] {
            let out = r.dir.path().canonicalize().unwrap();
            let script = format!(
                "#!/bin/bash\necho run >> \"{o}/{name}.runs\"\ncat > /dev/null\nif [ -f \"{o}/during.json\" ]; then cp \"{o}/during.json\" \"{s}/switches.json\"; fi\nm=\"$(cat \"{o}/{name}.mode\" 2>/dev/null)\"\nif [ \"$m\" = limit ]; then echo \"Error: You have hit your usage limit\" >&2; exit 1; fi\nif [ \"$m\" = jsonlimit ]; then printf '%s' '{{\"type\":\"result\",\"is_error\":true,\"result\":\"Claude AI usage limit reached|1700000000\"}}'; exit 1; fi\nif [ \"$m\" = prose ]; then printf '%s' '{prose}'; exit 0; fi\nprintf '%s' '{reply}'\n",
                o = out.display(),
                s = r.state.path().display()
            );
            std::fs::write(out.join(name), script).unwrap();
            make_executable(&out.join(name));
        }
        for n in ["A", "B", "C"] {
            write_file(r.vault.path(), &format!("{n}.md"), &format!("# {n}\n\nbody {n}\n"));
        }
        r
    }
    fn prog(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }
    fn switches(&self, extra: Value) {
        let mut v = json!({"seal": "on", "claude_bin": self.prog("claude"), "codex_bin": self.prog("codex"), "codex_home": self.dir.path()});
        for (k, val) in extra.as_object().unwrap() {
            if val.is_null() {
                v.as_object_mut().unwrap().remove(k);
            } else {
                v[k] = val.clone();
            }
        }
        std::fs::write(self.state.path().join("switches.json"), v.to_string()).unwrap();
        // the Codex preflight is not built: these tests record its pass by hand
        std::fs::write(self.state.path().join("codex-preflight.json"), r#"{"passed": true}"#).unwrap();
    }
    fn runs(&self, name: &str) -> usize {
        std::fs::read_to_string(self.dir.path().join(format!("{name}.runs"))).map(|t| t.lines().count()).unwrap_or(0)
    }
    fn mode(&self, name: &str, m: &str) {
        std::fs::write(self.dir.path().join(format!("{name}.mode")), m).unwrap();
    }
    fn index(&self, extra: &[&str]) -> (i32, String) {
        self.index_as("claude", extra)
    }
    /// index with this value in ENIGMA_EXTRACTOR.
    fn index_as(&self, extractor: &str, extra: &[&str]) -> (i32, String) {
        let o = Command::new(bin())
            .args(["index", self.vault.path().to_str().unwrap(), "--batch", "3"])
            .args(extra)
            .env("ENIGMA_STATE_DIR", self.state.path())
            .env("ENIGMA_VAULT_PATH", self.vault.path())
            .env("ENIGMA_EXTRACTOR", extractor)
            // only the stand-ins: a case that wrongly makes a call never reaches a real CLI
            .env("PATH", sandbox_path(self.dir.path()))
            .output()
            .unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    }
    fn failures(&self) -> Value {
        let m: Value = serde_json::from_slice(&std::fs::read(self.state.path().join("manifest.json")).unwrap_or_default()).unwrap_or(json!({}));
        m["failures"].clone()
    }
    fn allowance(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.state.path().join("allowance.json")).unwrap_or_default()).unwrap_or(json!({}))
    }
}

fn names(x: &enigma_mcp::graph::Extraction) -> Vec<String> {
    let mut n: Vec<String> = x.entities.iter().map(|e| e.name.clone()).collect();
    n.sort();
    n
}

#[test]
fn lanes_ln_01() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "both"}));
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    assert_eq!(names(&ex.extract("A.md", "# A\n\nbody\n").unwrap()), ["FromClaude", "FromCodex", "Shared"]);
}

#[test]
fn lanes_ln_02() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "both"}));
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    ex.extract("A.md", "# A\n\nkey AKIAABCDEFGHIJKLMNOP\n").unwrap();
    assert_eq!((r.runs("claude"), r.runs("codex")), (1, 0));
}

#[test]
fn lanes_ln_03() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "codex", "codex_home": null}));
    let (code, out) = r.index(&[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(r.runs("codex"), 0);
    assert_eq!(r.failures(), json!({}));
}

#[test]
fn lanes_ln_04() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "codex"}));
    r.mode("codex", "limit");
    let (code, out) = r.index(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("alert:"), "{out}");
    assert_eq!(r.runs("codex"), 1);
    assert_eq!(r.failures(), json!({}));
    let until = r.allowance()["halts"]["codex"].as_str().unwrap().to_string();
    assert!(common::is_monday(&until), "{until}");
}

#[test]
fn lanes_ln_05() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude"}));
    r.mode("claude", "limit");
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::UsageLimit);
    let tomorrow = common::today_plus(1);
    assert_eq!(r.allowance()["halts"]["claude"], json!(tomorrow));
}

#[test]
fn lanes_ln_06() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude", "daily_calls": "2"}));
    let (code, out) = r.index(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cap reached: 2 of 2 calls today; 1 notes wait"), "{out}");
    assert_eq!(r.runs("claude"), 2);
    assert_eq!(r.failures(), json!({}));
    assert_eq!(r.index(&[]).0, 0);
    assert_eq!(r.runs("claude"), 2);
}

#[test]
fn lanes_ln_07() {
    let r = Rig::new();
    r.switches(json!({"daily_calls": "3"}));
    let ok = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                if lanes::reserve(r.state.path(), "claude").is_ok() {
                    ok.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            });
        }
    });
    assert_eq!(ok.into_inner(), 3);
}

#[test]
fn lanes_ln_08() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude"}));
    let old = r.vault.path().join("A.md");
    let yesterday = std::time::SystemTime::now() - std::time::Duration::from_secs(36 * 3600);
    std::fs::File::options().write(true).open(&old).unwrap().set_modified(yesterday).unwrap();
    std::fs::remove_file(r.vault.path().join("C.md")).unwrap();
    let (code, out) = r.index(&["--changed-today"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(r.runs("claude"), 1);
    let m: Value = serde_json::from_slice(&std::fs::read(r.state.path().join("manifest.json")).unwrap()).unwrap();
    assert!(m["hashes"].get("B.md").is_some() && m["hashes"].get("A.md").is_none(), "{m}");
    let _ = Path::new("");
}

#[test]
fn lanes_ln_09() {
    // without a recorded preflight pass the Codex lane stays off, even with seal, home and lane set
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "both"}));
    std::fs::remove_file(r.state.path().join("codex-preflight.json")).unwrap();
    lanes::extractor(None, r.state.path()).unwrap().extract("A.md", "# A\n\nbody\n").unwrap();
    assert_eq!((r.runs("claude"), r.runs("codex")), (1, 0));
}

#[test]
fn lanes_ln_10() {
    // claude puts the limit in its is_error reply on stdout and fails with nothing on stderr
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude"}));
    r.mode("claude", "jsonlimit");
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::UsageLimit);
    let tomorrow = common::today_plus(1);
    assert_eq!(r.allowance()["halts"]["claude"], json!(tomorrow));
}

#[test]
fn lanes_ln_11() {
    // the retry after a reply that is not JSON is a call of its own: with no room left it is not made
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude", "daily_calls": "1"}));
    r.mode("claude", "prose");
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::CapReached);
    assert_eq!(r.runs("claude"), 1);
    assert_eq!(r.allowance()["used"], json!(1));
}

#[test]
fn lanes_ln_12() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude", "daily_calls": "3"}));
    r.mode("claude", "prose");
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::ExtractorError);
    assert_eq!(r.runs("claude"), 2);
    assert_eq!(r.allowance()["used"], json!(2));
}

#[test]
fn lanes_ln_13() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "codex", "codex_week_calls": "1"}));
    r.mode("codex", "prose");
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::CapReached);
    assert_eq!(r.runs("codex"), 1);
    assert_eq!(r.allowance()["codex_week_used"], json!(1));
}

#[test]
fn lanes_ln_21() {
    // 14 §2: a backend name that was given is checked whatever the switches say
    for (sw, name) in [(json!({"extractor_lane": "claude"}), "typo"), (json!({"daily_calls": "3"}), "typo"), (json!({"daily_calls": "3"}), "both")] {
        let r = Rig::new();
        r.switches(sw.clone());
        let (code, out) = r.index(&["--backend", name]);
        assert_eq!(code, 1, "{sw} {name}: {out}");
        assert!(out.contains(&format!("error: ExtractorError: Unknown backend: {name}")), "{sw} {name}: {out}");
        assert_eq!((r.runs("claude"), r.runs("codex")), (0, 0), "{sw} {name}");
    }
    // a known name chooses nothing: the lane still decides who reads (27 §2)
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude"}));
    let (code, out) = r.index(&["--backend", "codex"]);
    assert_eq!((code, r.runs("claude"), r.runs("codex")), (0, 3, 0), "{out}");
}

#[test]
fn lanes_ln_22() {
    // 27 §2: under lite with no lane recorded the name is 06 §5.4's, so the variable's is checked under a cap too
    for (cap, name) in [("daily_calls", "both"), ("daily_calls", "cluade"), ("daily_calls", ""), ("codex_week_calls", "both")] {
        let r = Rig::new();
        r.switches(json!({cap: "3", "mode": "lite"}));
        let (code, out) = r.index_as(name, &[]);
        assert_eq!(code, 1, "{cap} {name:?}: {out}");
        assert!(out.contains(&format!("error: ExtractorError: Unknown backend: {name}\n")), "{cap} {name:?}: {out}");
        assert_eq!((r.runs("claude"), r.runs("codex")), (0, 0), "{cap} {name:?}");
    }
    // under a recorded lane the variable chooses nothing and is not checked
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude"}));
    let (code, out) = r.index_as("both", &[]);
    assert_eq!((code, r.runs("claude"), r.runs("codex")), (0, 3, 0), "{out}");
}

#[test]
fn lanes_ln_33() {
    // CR011: an allowance that cannot be parsed is not started over: no call is reserved and the file stays
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"daily_calls": "5"}).to_string()).unwrap();
    let file = st.path().join(lanes::FILE);
    let cut = format!("{{\"day\": \"{}\", \"used\": 5", common::today());
    std::fs::write(&file, &cut).unwrap();
    let e = lanes::reserve(st.path(), "claude").unwrap_err();
    assert_eq!(e.kind, Kind::RunFailure, "{}", e.msg);
    assert!(e.msg.contains(lanes::FILE), "{}", e.msg);
    assert!(lanes::used_today(st.path()).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), cut);
}

#[test]
fn lanes_ln_34() {
    // 27 §2: under full no lane is built in and ENIGMA_EXTRACTOR (claude here) is not read: nothing is sent, the notes wait
    for file in [false, true] {
        let r = Rig::new();
        if file {
            r.switches(json!({}));
        }
        let (code, out) = r.index(&[]);
        assert_eq!(code, 0, "{file}: {out}");
        assert!(out.contains("no cloud lane is recorded; 3 notes wait"), "{file}: {out}");
        assert_eq!((r.runs("claude"), r.runs("codex")), (0, 0), "{file}: no program starts");
        assert_eq!(r.failures(), json!({}), "{file}: no attempt is recorded");
        assert!(!r.state.path().join(lanes::FILE).exists(), "{file}: nothing is reserved");
    }
    // --backend names the lane for that one run: sealed and counted like a recorded lane
    let r = Rig::new();
    r.switches(json!({}));
    let (code, out) = r.index(&["--backend", "claude"]);
    assert_eq!((code, r.runs("claude"), r.runs("codex")), (0, 3, 0), "{out}");
    assert_eq!(r.allowance()["used"], json!(3));
}

#[test]
fn lanes_ln_37() {
    // 22 §1, 27 §2: under full an unset daily_calls is 60; under lite it is no cap
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude"}));
    let today = common::today();
    std::fs::write(r.state.path().join(lanes::FILE), json!({"day": today, "used": 60}).to_string()).unwrap();
    let (code, out) = r.index(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cap reached: 60 of 60 calls today; 3 notes wait"), "{out}");
    assert_eq!(r.runs("claude"), 0);
    r.switches(json!({"extractor_lane": "claude", "mode": "lite"}));
    lanes::reserve(r.state.path(), "claude").unwrap();
    assert_eq!(r.allowance()["used"], json!(61), "no cap under lite");
}

#[test]
fn lanes_ln_40() {
    // 27 §2: under lite an unset lane sends waiting notes to an agent. This is that behaviour, and the proof that the
    // rig sees a call
    let r = Rig::new();
    r.switches(json!({"mode": "lite", "seal": null}));
    let (code, out) = r.index(&[]);
    assert!(r.runs("claude") + r.runs("codex") > 0, "{code} {out}");
    // the recorded no: nothing starts, whatever the variable or the flag names, and the notes wait without a try
    for extra in [&[][..], &["--backend", "claude"], &["--backend", "codex"]] {
        for mode in ["lite", "full"] {
            let r = Rig::new();
            r.switches(json!({"mode": mode, "seal": null, "extractor_lane": "none"}));
            let (code, out) = r.index(extra);
            assert_eq!((code, r.runs("claude"), r.runs("codex")), (0, 0, 0), "{mode} {extra:?}: {out}");
            assert!(out.contains("extractor_lane is none: nothing is sent; 3 notes wait") && !out.contains("no cloud lane is recorded") && r.failures() == json!({}), "{mode} {extra:?}: {out}");
            assert!(!r.state.path().join(lanes::FILE).exists(), "{mode}: nothing is reserved");
        }
    }
}

/// A command of the program on the rig, with only the stand-ins on PATH.
fn cli(r: &Rig, args: &[&str]) -> (i32, String) {
    let o = Command::new(bin()).args(args).env("ENIGMA_STATE_DIR", r.state.path()).env("ENIGMA_VAULT_PATH", r.vault.path()).env("ENIGMA_EXTRACTOR", "claude").env("PATH", sandbox_path(r.dir.path())).output().unwrap();
    (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}

#[test]
fn lanes_ln_41() {
    // the recorded no at the other doors: the merge judge, a night stage's own call, the agent check, the Librarian.
    // Every call here is sealed, so one that was made would start a stand-in and be counted.
    use enigma_mcp::extractor::{Cli, Extract};
    for mode in ["lite", "full"] {
        // with a lane these doors do start the agent: the proof that this rig would see a call
        let r = Rig::new();
        r.switches(json!({"mode": mode, "extractor_lane": "claude"}));
        let _ = lanes::stage_agent(r.state.path()).unwrap().extract("A.md", "# A\n\nbody\n");
        let _ = Cli::consolidation(None, Some(r.state.path())).unwrap().extract("A.md", "# A\n\nbody\n");
        assert_eq!(r.runs("claude"), 2, "{mode}: the stage and the judge each start the stand-in");
        let r = Rig::new();
        r.switches(json!({"mode": mode, "extractor_lane": "none"}));
        let e = lanes::stage_agent(r.state.path()).err().expect("a stage makes no call");
        assert_eq!((e.kind, e.msg.as_str()), (Kind::Deferred, "extractor_lane is none: nothing is sent"), "{mode}");
        // a re-read left on from an earlier yes
        r.switches(json!({"mode": mode, "extractor_lane": "none", "reread": "on", "reread_snapshot": r.vault.path()}));
        let ex = lanes::extractor(None, r.state.path()).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        let e = enigma_mcp::stages::reread(&enigma_mcp::vault::Vault::open(r.vault.path()).unwrap(), r.state.path(), ex.as_ref(), later, &enigma_mcp::text::now()).unwrap_err();
        assert_eq!(e.msg, "extractor_lane is none: nothing is sent", "{mode}");
        for merge_model in ["off", "propose", "on"] {
            r.switches(json!({"mode": mode, "extractor_lane": "none", "merge_model": merge_model}));
            let e = Cli::consolidation(None, Some(r.state.path())).unwrap().extract("A.md", "# A\n\nbody\n").expect_err("the judge reads nothing");
            assert_eq!((e.kind, e.msg.as_str()), (Kind::CapReached, "extractor_lane is none: nothing is sent"), "{mode} {merge_model}");
            assert!(Cli::consolidation(Some("claude"), Some(r.state.path())).unwrap().extract("A.md", "# A\n\nbody\n").is_err(), "{mode} {merge_model}: a named judge neither");
        }
        let vault = r.vault.path().to_str().unwrap();
        for args in [&["agent-check"][..], &["agent-check", "claude"], &["agent-check", "codex"]] {
            let (code, out) = cli(&r, args);
            assert_eq!(code, 2, "{mode} {args:?}: {out}");
            assert!(out.contains("extractor_lane is none: no cloud call is made"), "{mode} {args:?}: {out}");
        }
        let (code, out) = cli(&r, &["mode", mode]);
        assert!(code == 0 && out.contains("cloud: extractor_lane is none: nothing is sent and notes wait") && !out.contains("waiting notes go to"), "{mode}: {out}");
        // the commands that build these doors themselves
        cli(&r, &["consolidate", vault, "--backend", "claude"]);
        cli(&r, &["librarian", vault, "--confirm-first-run", "--max-moves", "0"]);
        assert_eq!((r.runs("claude"), r.runs("codex")), (0, 0), "{mode}: no program starts");
    }
}

#[test]
fn lanes_ln_42() {
    // the recorded no fails closed: a near miss typed at the command is the no, a word that is no lane is refused,
    // and a value in the file that cannot be read as a lane sends nothing
    let r = Rig::new();
    r.switches(json!({}));
    for typed in ["None", " none ", "NONE"] {
        let (code, out) = cli(&r, &["switch", "extractor_lane", typed]);
        assert_eq!(code, 0, "{typed}: {out}");
        let file: Value = serde_json::from_slice(&std::fs::read(r.state.path().join("switches.json")).unwrap()).unwrap();
        assert_eq!(file["extractor_lane"], json!("none"), "{typed}");
    }
    let (code, out) = cli(&r, &["switch", "extractor_lane", "nope"]);
    assert!(code == 2 && out.contains("switch extractor_lane: nope is not allowed; it is claude, codex, both or none"), "{out}");
    let file: Value = serde_json::from_slice(&std::fs::read(r.state.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(file["extractor_lane"], json!("none"), "a refused value sets nothing");
    // written into the file by hand
    for mode in ["lite", "full"] {
        for written in [json!("None"), json!(" none"), json!(5), json!(["none"]), json!(true), json!({})] {
            let r = Rig::new();
            r.switches(json!({"mode": mode, "extractor_lane": written}));
            let (code, out) = r.index(&["--backend", "claude"]);
            assert_eq!((code, r.runs("claude"), r.runs("codex")), (0, 0, 0), "{mode} {written}: {out}");
            assert!(out.contains("3 notes wait"), "{mode} {written}: {out}");
            assert_eq!(lanes::stage_agent(r.state.path()).err().map(|e| e.kind), Some(Kind::Deferred), "{mode} {written}");
            assert!(enigma_mcp::switches::Switches::load(r.state.path()).no_cloud(), "{mode} {written}");
        }
        // a word that names no lane: a stage does not take it for the first agent
        let r = Rig::new();
        r.switches(json!({"mode": mode, "extractor_lane": "gemini"}));
        let e = lanes::stage_agent(r.state.path()).err().expect("no agent is built for a word that names none");
        assert!(e.msg.contains("extractor_lane must be claude, codex or both, got gemini"), "{}", e.msg);
        assert_eq!((r.runs("claude"), r.runs("codex")), (0, 0));
    }
}

#[test]
fn lanes_ln_43() {
    // 22 §1: the owner may have written his no into the file that cannot be read, so its good copy sends nothing,
    // neither while it is in use nor once `switch --restore` has put it back, as every night does before its sweep
    const DAMAGED: &str = "{\"extractor_lane\": \"none\",}";
    let no_cloud = |r: &Rig| enigma_mcp::switches::Switches::load(r.state.path()).no_cloud();
    let file = |r: &Rig| -> Value { serde_json::from_slice(&std::fs::read(r.state.path().join("switches.json")).unwrap()).unwrap() };
    // under lite no recorded lane means the default agent, so a copy that names none sends too
    for copy in [json!({"mode": "lite", "extractor_lane": "claude"}), json!({"mode": "lite"}), json!({"mode": "full", "extractor_lane": "claude"}), json!({"extractor_lane": "both"})] {
        let r = Rig::new();
        r.switches(copy.clone());
        std::fs::rename(r.state.path().join("switches.json"), r.state.path().join("switches.good.json")).unwrap();
        std::fs::write(r.state.path().join("switches.json"), DAMAGED).unwrap();
        let sends_nothing = |when: &str| {
            assert!(no_cloud(&r), "{copy} {when}");
            assert_eq!(lanes::stage_agent(r.state.path()).err().map(|e| e.kind), Some(Kind::Deferred), "{copy} {when}");
            let (code, out) = r.index(&["--backend", "claude"]);
            assert!(code == 0 && out.contains("3 notes wait"), "{copy} {when}: {out}");
            cli(&r, &["librarian", r.vault.path().to_str().unwrap(), "--confirm-first-run", "--max-moves", "0"]);
            assert_eq!((r.runs("claude"), r.runs("codex")), (0, 0), "{copy} {when}: no program starts");
        };
        sends_nothing("while the copy is in use");
        let (code, out) = cli(&r, &["switch", "--restore"]);
        assert_eq!(code, 0, "{out}");
        // the night takes only the whole answer for a finding (17 §3.2 step 6): the word about the lane is on stderr
        assert!(out.starts_with("switches.json was damaged; the last good copy was put back\nenigma-mcp switch: extractor_lane is none now"), "{copy}: {out}");
        sends_nothing("after the restore");
        // every other key is the copy's, and the lane is his to record again
        let mut want: Value = serde_json::from_slice(&std::fs::read(r.state.path().join("switches.good.json")).unwrap()).unwrap();
        want["extractor_lane"] = json!("none");
        assert_eq!(file(&r), want, "{copy}");
        cli(&r, &["switch", "extractor_lane", "claude"]);
        r.index(&[]);
        assert!(r.runs("claude") > 0, "{copy}: this rig would see a call");
    }
    // a copy that sends nothing comes back byte for byte, its own no included
    for copy in ["{\"mode\":\"full\",\n \"daily_calls\":\"60\"}", "{\"mode\":\"lite\",\n \"extractor_lane\":\"none\"}"] {
        let r = Rig::new();
        std::fs::write(r.state.path().join("switches.good.json"), copy).unwrap();
        std::fs::write(r.state.path().join("switches.json"), DAMAGED).unwrap();
        assert_eq!(cli(&r, &["switch", "--restore"]), (0, "switches.json was damaged; the last good copy was put back\n".to_string()));
        assert_eq!(std::fs::read_to_string(r.state.path().join("switches.json")).unwrap(), copy);
    }
    // and with no copy to use, a flag that names an agent opens no door either
    let r = Rig::new();
    std::fs::write(r.state.path().join("switches.json"), DAMAGED).unwrap();
    let (_, out) = r.index(&["--backend", "claude"]);
    assert!(no_cloud(&r) && r.runs("claude") == 0, "{out}");
}

#[test]
fn lanes_ln_44() {
    // 27 §9 step 8: the tally by agent is only a tally; one that is no object is begun anew and stops no call
    let r = Rig::new();
    r.switches(json!({"agent_check": "on", "extractor_lane": "claude"}));
    lanes::reserve(r.state.path(), "claude").unwrap();
    let file = r.state.path().join("allowance.json");
    let mut a: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    a["by"] = json!(false);
    std::fs::write(&file, a.to_string()).unwrap();
    lanes::reserve(r.state.path(), "claude").unwrap();
    let a: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!((&a["used"], &a["by"]), (&json!(2), &json!({"claude": 1})), "{a}");
}

#[test]
fn lanes_ln_45() {
    // 27 §2: a no recorded while a run is under way holds from its next call, in a lane, under both, under a cap, and
    // under lite with neither, where no call is counted; so does a settings file damaged meanwhile
    let cases = [json!({"extractor_lane": "claude"}), json!({"extractor_lane": "both"}), json!({"mode": "lite", "daily_calls": "9"}), json!({"mode": "lite"})];
    for (case, during) in cases.iter().flat_map(|c| [(c, "{\"extractor_lane\": \"none\"}"), (c, "{\"extractor_lane\": \"none\",}")]) {
        let r = Rig::new();
        r.switches(case.clone());
        std::fs::copy(r.state.path().join("switches.json"), r.state.path().join("switches.good.json")).unwrap();
        std::fs::write(r.dir.path().join("during.json"), during).unwrap();
        let (code, out) = r.index(&[]);
        assert_eq!((r.runs("claude"), r.runs("codex")), (1, 0), "{case} {during}: {out}");
        // under both the first note is not whole yet, so it waits too
        let left = if case["extractor_lane"] == "both" { 3 } else { 2 };
        assert!(code == 0 && out.contains(&format!("extractor_lane is none: nothing is sent; {left} notes wait")), "{case} {during}: {out}");
        assert_eq!(r.failures(), json!({}), "{case} {during}: no attempt is used");
        // the count every other caller goes through: the judge, the keys, the focus, the check
        let before = std::fs::read(r.state.path().join("allowance.json")).ok();
        assert_eq!(lanes::reserve(r.state.path(), "claude").err().map(|e| (e.kind, e.msg)), Some((Kind::CapReached, "extractor_lane is none: nothing is sent".into())));
        assert_eq!(std::fs::read(r.state.path().join("allowance.json")).ok(), before, "nothing is counted");
    }
}

#[test]
fn lanes_ln_46() {
    // 27 §2: a usage limit is the lane's, not the note's, with the seal off as well
    let r = Rig::new();
    r.switches(json!({"mode": "lite", "seal": "off"}));
    r.mode("codex", "limit");
    let (code, out) = r.index_as("codex", &[]);
    assert_eq!(r.failures(), json!({}), "exit {code}: {out}");
    assert_eq!(r.runs("codex"), 1, "the run goes on asking after the limit: {out}");
}
