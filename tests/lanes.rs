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
                "#!/bin/bash\necho run >> \"{o}/{name}.runs\"\ncat > /dev/null\nm=\"$(cat \"{o}/{name}.mode\" 2>/dev/null)\"\nif [ \"$m\" = limit ]; then echo \"Error: You have hit your usage limit\" >&2; exit 1; fi\nif [ \"$m\" = jsonlimit ]; then printf '%s' '{{\"type\":\"result\",\"is_error\":true,\"result\":\"Claude AI usage limit reached|1700000000\"}}'; exit 1; fi\nif [ \"$m\" = prose ]; then printf '%s' '{prose}'; exit 0; fi\nprintf '%s' '{reply}'\n",
                o = out.display()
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
    let monday = chrono::NaiveDate::parse_from_str(&until, "%Y-%m-%d").unwrap();
    assert_eq!(chrono::Datelike::weekday(&monday), chrono::Weekday::Mon);
}

#[test]
fn lanes_ln_05() {
    let r = Rig::new();
    r.switches(json!({"extractor_lane": "claude"}));
    r.mode("claude", "limit");
    let ex = lanes::extractor(None, r.state.path()).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::UsageLimit);
    let tomorrow = (chrono::Local::now().date_naive() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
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
    let tomorrow = (chrono::Local::now().date_naive() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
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
    let cut = format!("{{\"day\": \"{}\", \"used\": 5", chrono::Local::now().date_naive());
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
    let today = chrono::Local::now().date_naive().to_string();
    std::fs::write(r.state.path().join(lanes::FILE), json!({"day": today, "used": 60}).to_string()).unwrap();
    let (code, out) = r.index(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cap reached: 60 of 60 calls today; 3 notes wait"), "{out}");
    assert_eq!(r.runs("claude"), 0);
    r.switches(json!({"extractor_lane": "claude", "mode": "lite"}));
    lanes::reserve(r.state.path(), "claude").unwrap();
    assert_eq!(r.allowance()["used"], json!(61), "no cap under lite");
}
