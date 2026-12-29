//! acceptance/pulse.yaml
#![cfg(unix)]
mod common;
use common::{bin, mini_vault};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const END: &str = "[enigma: end of personal profile]";

struct Hook {
    vault: tempfile::TempDir,
    state: tempfile::TempDir,
    night: tempfile::TempDir,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

impl Hook {
    fn new() -> Hook {
        Hook { vault: mini_vault(), state: tempfile::tempdir().unwrap(), night: tempfile::tempdir().unwrap() }
    }
    fn switches(&self, v: Value) {
        let mut v = v;
        if v.get("night_home").is_none() {
            v["night_home"] = json!(self.night.path());
        }
        std::fs::write(self.state.path().join("switches.json"), v.to_string()).unwrap();
    }
    fn finished(&self, ago: u64, exit: i32) {
        std::fs::write(self.night.path().join("night-finished.stamp"), json!({"finished": now() - ago, "exit": exit}).to_string()).unwrap();
    }
    fn started(&self, ago: u64) {
        std::fs::write(self.night.path().join("night-started.stamp"), (now() - ago).to_string()).unwrap();
    }
    fn cmd(&self, program: &Path, args: &[&str]) -> Command {
        let mut c = Command::new(program);
        c.args(args)
            .env("ENIGMA_VAULT_PATH", self.vault.path())
            .env("ENIGMA_STATE_DIR", self.state.path())
            .env_remove("ENIGMA_CHILD")
            .env("CLAUDE_CODE_ENTRYPOINT", "cli");
        // the test may itself run inside an agent session: none of its markers may leak into the hook
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("OPENCLAW") || (k.starts_with("CLAUDE_CODE_") && k != "CLAUDE_CODE_ENTRYPOINT")) {
            c.env_remove(k);
        }
        c
    }
    fn run(&self, mut c: Command, stdin: &str) -> (i32, String) {
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // a child that refuses before it asks never reads: its exit code is the answer, not the closed pipe
        if let Err(e) = child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
            assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
        }
        let o = child.wait_with_output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
    }
    fn hook_with(&self, source: &str, env: &[(&str, &str)]) -> String {
        let mut c = self.cmd(Path::new(bin()), &["hook", "session-start"]);
        for (k, v) in env {
            c.env(k, v);
        }
        let payload = json!({"cwd": "/work/Lighthouse", "source": source, "hook_event_name": "SessionStart"});
        ok(self.run(c, &payload.to_string()))
    }
    fn hook(&self) -> String {
        self.hook_with("startup", &[])
    }
    fn profile(&self, args: &[&str], stdin: &str) -> (i32, String) {
        let mut a = vec!["profile"];
        a.extend_from_slice(args);
        self.run(self.cmd(Path::new(bin()), &a), stdin)
    }
    fn publish(&self, text: &str) -> i32 {
        let f = self.night.path().join("draft.md");
        std::fs::write(&f, text).unwrap();
        self.profile(&["publish", f.to_str().unwrap()], "publish\n").0
    }
}

/// 15 §3: every session-start path exits 0, so a denial that failed is never taken for one that printed nothing.
fn ok((code, out): (i32, String)) -> String {
    assert_eq!(code, 0, "the session-start hook exited {code}: {out}");
    out
}

#[test]
fn pulse_pu_01() {
    let h = Hook::new();
    let before = h.hook();
    assert_eq!(h.publish("I am the owner."), 0);
    h.finished(40 * 3600, 3);
    h.switches(json!({"pulse": "off", "personal": "off", "personal_entrypoints": ["cli"]}));
    assert_eq!(h.hook(), before);
}

#[test]
fn pulse_pu_02() {
    let h = Hook::new();
    h.switches(json!({"pulse": "on"}));
    h.started(4 * 3600);
    h.finished(3 * 3600, 0);
    assert!(!h.hook().contains("Enigma health"));
}

#[test]
fn pulse_pu_03() {
    let h = Hook::new();
    h.switches(json!({"pulse": "on"}));
    let starts = |s: &str, what: &str| assert!(s.starts_with("Enigma health: the nightly memory run ") && s.contains(what), "{s}");
    starts(&h.hook(), "has no record of a finished night");
    h.finished(6 * 3600, 0);
    h.started(3 * 3600);
    starts(&h.hook(), "did not finish");
    std::fs::remove_file(h.night.path().join("night-started.stamp")).unwrap();
    h.finished(30 * 3600, 0);
    starts(&h.hook(), "has not finished since");
    h.finished(3600, 5);
    starts(&h.hook(), "ended with a problem");
}

#[test]
fn pulse_pu_04() {
    let h = Hook::new();
    std::fs::write(h.state.path().join("switches.json"), json!({"pulse": "on"}).to_string()).unwrap();
    assert!(!h.hook().contains("Enigma health"));
}

#[test]
fn pulse_pu_05() {
    let h = Hook::new();
    let p = h.state.path().join("profile");
    assert_eq!(h.publish("first"), 0);
    assert_eq!(std::fs::read_to_string(p.join("personal.md")).unwrap(), "first");
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(p.join("personal.md")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert_eq!(h.publish("second"), 0);
    assert_eq!(std::fs::read_to_string(p.join("personal.md")).unwrap(), "second");
    let replaced: Vec<_> = std::fs::read_dir(p.join("replaced")).unwrap().flatten().collect();
    assert_eq!(std::fs::read_to_string(replaced[0].path()).unwrap(), "first");
    assert_eq!(h.profile(&["withdraw"], "").0, 0);
    assert!(!p.join("personal.md").exists());
    assert_eq!(std::fs::read_dir(p.join("withdrawn")).unwrap().count(), 1);
    let (_, out) = h.profile(&["show"], "");
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["published"], false);
}

#[test]
fn pulse_pu_06() {
    let h = Hook::new();
    assert_eq!(h.publish(&"é".repeat(8501)), 2);
    let f = h.night.path().join("ok.md");
    std::fs::write(&f, "fine").unwrap();
    assert_eq!(h.profile(&["publish", f.to_str().unwrap()], "yes\n").0, 1);
    assert!(!h.state.path().join("profile/personal.md").exists());
}

#[test]
fn pulse_pu_12() {
    let h = Hook::new();
    let f = h.night.path().join("draft.md");
    std::fs::write(&f, "I am the owner.").unwrap();
    let (code, said) = h.profile(&["publish", f.to_str().unwrap()], "no\n");
    assert_eq!(code, 1, "{said}");
    // the owner is told before the question: what is printed after the answer does not count
    let (told, _) = said.split_once("Type publish to confirm:").unwrap_or_else(|| panic!("no question: {said}"));
    assert!(told.starts_with("15 characters (at most 8500). "), "{said}");
    assert!(told.contains("no group chat, scheduled job, headless run or Enigma child process starts with it"), "{said}");
    // 28 §1: the nightly focus call is given the profile, so the owner is told before the question
    assert!(told.contains("With the switch profile_refresh on, a sealed cloud call each night reads the whole profile to keep it current: by Claude, or with agent_check on by the agent that extractor_lane names"), "{said}");
    assert!(!said.contains("never get it"), "{said}");
    assert!(!h.state.path().join("profile/personal.md").exists());
}

fn personal() -> Hook {
    let h = Hook::new();
    assert_eq!(h.publish("The owner likes short answers."), 0);
    h.switches(json!({"personal": "on", "personal_entrypoints": ["cli"]}));
    h
}

#[test]
fn pulse_pu_07() {
    let h = personal();
    let out = h.hook();
    assert!(out.trim_end().ends_with(END), "{out}");
    assert!(out.contains("The owner likes short answers."));
}

#[test]
fn pulse_pu_08() {
    let h = personal();
    for env in [[("ENIGMA_CHILD", "1")], [("OPENCLAW_SESSION", "x")], [("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")]] {
        assert!(!h.hook_with("startup", &env).contains(END), "{env:?}");
    }
    assert!(!h.hook_with("resume", &[]).contains(END));
    h.switches(json!({"personal": "on", "personal_entrypoints": []}));
    assert!(!h.hook().contains(END));
    h.switches(json!({"personal": "on", "personal_entrypoints": ["cli"]}));
    // a headless parent: a program named claude started with -p runs the hook
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("claude");
    std::fs::write(&claude, format!("#!/bin/bash\n\"{}\" hook session-start\n", bin())).unwrap();
    common::make_executable(&claude);
    let payload = json!({"cwd": "/work/Lighthouse", "source": "startup"}).to_string();
    let out = ok(h.run(h.cmd(&claude, &["-p", "hello"]), &payload));
    assert!(!out.contains(END), "{out}");
    let out = ok(h.run(h.cmd(&claude, &["hello"]), &payload));
    assert!(out.contains(END), "the same parent without -p is interactive: {out}");
}

#[test]
fn pulse_pu_09() {
    let h = Hook::new();
    let text = "日本語のテキスト。".repeat(944); // 8,496 characters, 25,000 bytes
    assert_eq!(h.publish(&text), 0);
    h.switches(json!({"pulse": "on", "personal": "on", "personal_entrypoints": ["cli"]}));
    let sessions = h.vault.path().join("Claude/Sessions");
    for i in 0..12 {
        std::fs::write(sessions.join(format!("2026-07-0{} Lighthouse {i}.md", i % 9 + 1)), format!("---\nproject: Lighthouse\n---\n\n{}\n", "ä".repeat(400))).unwrap();
    }
    let out = h.hook();
    assert!(out.starts_with("Enigma health: "), "{}", &out[..80]);
    assert!(out.contains(&text) && out.trim_end().ends_with(END));
    assert!(out.chars().count() <= 9500, "{}", out.chars().count());
}

#[test]
fn pulse_pu_10() {
    let h = personal();
    h.switches(json!({"personal": "on", "personal_entrypoints": ["cli"], "personal_require": ["CLAUDE_CODE_SESSION_ATTENDED=1"]}));
    assert!(!h.hook().contains(END));
    assert!(h.hook_with("startup", &[("CLAUDE_CODE_SESSION_ATTENDED", "1")]).contains(END));
    assert!(!h.hook_with("startup", &[("CLAUDE_CODE_SESSION_ATTENDED", "0")]).contains(END));
    h.switches(json!({"personal": "on", "personal_entrypoints": ["cli"], "personal_deny": ["CLAUDE_CODE_CHILD_SESSION"]}));
    assert!(h.hook().contains(END));
    assert!(!h.hook_with("startup", &[("CLAUDE_CODE_CHILD_SESSION", "1")]).contains(END));
    // the hook's parent here is the bash of a stand-in program
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("launcher");
    std::fs::write(&parent, format!("#!/bin/bash\n\"{}\" hook session-start\n", bin())).unwrap();
    common::make_executable(&parent);
    let payload = json!({"cwd": "/work/Lighthouse", "source": "startup"}).to_string();
    h.switches(json!({"personal": "on", "personal_entrypoints": ["cli"], "personal_deny_ancestors": ["launcher"]}));
    assert!(!ok(h.run(h.cmd(&parent, &[]), &payload)).contains(END));
    h.switches(json!({"personal": "on", "personal_entrypoints": ["cli"]}));
    assert!(ok(h.run(h.cmd(&parent, &[]), &payload)).contains(END));
    // 23 §2.1 rule 7: the first two words, so a program an interpreter runs is named; the third is not
    h.switches(json!({"personal": "on", "personal_entrypoints": ["cli"], "personal_deny_ancestors": ["worker"]}));
    let sw = enigma_mcp::switches::Switches::load(h.state.path());
    let var = |n: &str| (n == "CLAUDE_CODE_ENTRYPOINT").then(|| "cli".to_string());
    let gate = |line: &str| enigma_mcp::profile::allowed(&sw, Some("startup"), &var, &[], Some(&[line.to_string()]));
    assert_eq!(gate("node worker"), Err("a denied parent program"));
    assert_eq!(gate("/usr/bin/worker --x"), Err("a denied parent program"));
    assert_eq!(gate("node run worker"), Ok(()));
}

#[test]
fn pulse_pu_13() {
    // 23 §2.1 rule 7: a denied variable that is set and empty is set
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"personal": "on", "personal_entrypoints": ["cli"], "personal_deny": ["FOO"]}).to_string()).unwrap();
    let sw = enigma_mcp::switches::Switches::load(st.path());
    let var = |n: &str| (n == "CLAUDE_CODE_ENTRYPOINT").then(|| "cli".to_string()); // what config::var says of an empty FOO
    let gate = |names: &[String]| enigma_mcp::profile::allowed(&sw, Some("startup"), &var, names, Some(&["zsh".to_string()]));
    assert_eq!(gate(&[]), Ok(()));
    assert_eq!(gate(&["FOO".to_string()]), Err("a denied variable is set"));
}

/// The ancestor walk over a stand-in process list: a pid missing from `table` is a reader that failed.
fn walk(start: u32, table: &[(u32, &str)]) -> Option<Vec<String>> {
    let t: std::collections::HashMap<u32, String> = table.iter().map(|(p, l)| (*p, l.to_string())).collect();
    enigma_mcp::profile::ancestors_from(start, &|pid| t.get(&pid).cloned())
}

#[test]
fn pulse_pu_11() {
    let full = [(40, "   30 /bin/bash /tmp/launcher\n"), (30, "20 claude --resume"), (20, "1 /bin/zsh -l")];
    assert_eq!(walk(40, &full), Some(vec!["/bin/bash /tmp/launcher".to_string(), "claude --resume".into(), "/bin/zsh -l".into()]));
    let long: Vec<(u32, String)> = (10..30).map(|p| (p, format!("{} prog{p}", p + 1))).collect();
    let long: Vec<(u32, &str)> = long.iter().map(|(p, l)| (*p, l.as_str())).collect();
    assert_eq!(walk(10, &long).map(|a| a.len()), Some(8), "8 levels are a complete walk");
    // an incomplete walk is no answer
    assert_eq!(walk(40, &[(40, "30 /bin/bash x")]), None, "the reader fails at the second level");
    assert_eq!(walk(40, &[(40, "30 /bin/bash x"), (30, "")]), None, "it prints nothing");
    assert_eq!(walk(40, &[(40, "30 /bin/bash x"), (30, "20")]), None, "a line without a space");
    assert_eq!(walk(40, &[(40, "x /bin/bash x")]), None, "a parent id that is not a number");
    assert_eq!(walk(1, &full), None, "the hook's parent has gone");
    // and no answer means no profile
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"personal": "on", "personal_entrypoints": ["cli"]}).to_string()).unwrap();
    let sw = enigma_mcp::switches::Switches::load(st.path());
    let var = |n: &str| (n == "CLAUDE_CODE_ENTRYPOINT").then(|| "cli".to_string());
    assert_eq!(enigma_mcp::profile::allowed(&sw, Some("startup"), &var, &[], None), Err("cannot tell whether the run is headless"));
    assert_eq!(enigma_mcp::profile::allowed(&sw, Some("startup"), &var, &[], Some(&[])), Ok(()));
}

#[test]
#[cfg(target_os = "macos")]
fn pulse_pu_11_parent_gone() {
    let h = personal();
    // with "gone" the launcher ends first and the hook is handed to the first process (launchd)
    let dir = tempfile::tempdir().unwrap();
    let launcher = dir.path().join("launcher");
    let body = format!("#!/bin/bash\npayload=\"$(cat)\"\nif [ \"${{1:-}}\" = gone ]; then (sleep 1; exec \"{b}\" hook session-start <<<\"$payload\") & else exec \"{b}\" hook session-start <<<\"$payload\"; fi\n", b = bin());
    std::fs::write(&launcher, body).unwrap();
    common::make_executable(&launcher);
    let payload = json!({"cwd": "/work/Lighthouse", "source": "startup"}).to_string();
    assert!(ok(h.run(h.cmd(&launcher, &[]), &payload)).contains(END), "the launcher passes the payload on");
    let (_, out) = h.run(h.cmd(&launcher, &["gone"]), &payload);
    assert!(!out.contains(END), "a hook whose parent has gone cannot tell whether the run is headless: {out}");
}
