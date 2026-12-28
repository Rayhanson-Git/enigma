//! acceptance/reach.yaml
#![cfg(unix)]
mod common;
use common::{bin, make_executable, mini_vault};
use serde_json::{Value, json};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const START: &str = "<!-- enigma:open-profile:start -->";
const END: &str = "<!-- enigma:open-profile:end -->";
const PSTART: &str = "<!-- enigma:personal:start -->";
const PEND: &str = "<!-- enigma:personal:end -->";

struct Rig {
    dir: tempfile::TempDir,
    state: tempfile::TempDir,
}

impl Rig {
    fn new() -> Rig {
        Rig { dir: tempfile::tempdir().unwrap(), state: tempfile::tempdir().unwrap() }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.p(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.p(rel)).unwrap_or_default()
    }
    fn switches(&self, v: Value) {
        std::fs::write(self.state.path().join("switches.json"), v.to_string()).unwrap();
    }
    fn publish(&self, text: &str) {
        let p = self.state.path().join("profile");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("personal.md"), text).unwrap();
    }
    fn channels(&self, blocks: Value, extra: Value) {
        let mut v = json!({"blocks": blocks});
        for (k, val) in extra.as_object().unwrap() {
            v[k] = val.clone();
        }
        std::fs::write(self.state.path().join("reach.json"), v.to_string()).unwrap();
    }
    fn open_block(&self) -> Value {
        self.write("master/open.md", "Open profile text.\n");
        json!({"name": "codex-open", "file": self.p("codex/AGENTS.md"), "master": self.p("master/open.md"), "start": START, "end": END, "personal": false})
    }
    fn personal_block(&self, name: &str, file: &str, quiet_hermes: bool) -> Value {
        json!({"name": name, "file": self.p(file), "master": self.state.path().join("profile/personal.md"), "start": PSTART, "end": PEND, "personal": true, "quiet_hermes": quiet_hermes})
    }
    fn check(&self, apply: bool) -> (i32, String) {
        let mut c = Command::new(bin());
        c.args(["reach", "check"]).env("ENIGMA_STATE_DIR", self.state.path()).env_remove("ENIGMA_VAULT_PATH").env("PATH", self.p("nobin"));
        if apply {
            c.arg("--apply");
        }
        let o = c.output().unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    }
    fn baks(&self, dir: &str) -> Vec<PathBuf> {
        std::fs::read_dir(self.p(dir)).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains(".enigma-")).collect()
    }
}

fn codex_hook(state: &Path, program: Option<&Path>, env: &[(&str, &str)]) -> String {
    let vault = mini_vault();
    let mut c = match program {
        Some(p) => {
            let mut c = Command::new(p);
            c.args(["exec", "hello"]);
            c
        }
        None => {
            let mut c = Command::new(bin());
            c.args(["hook", "session-start", "--codex"]);
            c
        }
    };
    c.env("ENIGMA_STATE_DIR", state).env("ENIGMA_VAULT_PATH", vault.path()).env_remove("ENIGMA_CHILD");
    for (k, v) in env {
        c.env(k, v);
    }
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(br#"{"cwd": "/w/Lighthouse", "hook_event_name": "SessionStart"}"#).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn reach_re_01() {
    let r = Rig::new();
    assert_eq!(codex_hook(r.state.path(), None, &[]), "");
}

#[test]
fn reach_re_02() {
    let r = Rig::new();
    r.publish("Owner facts.");
    r.switches(json!({"codex": "on", "personal": "on"}));
    let out = codex_hook(r.state.path(), None, &[]);
    assert!(out.starts_with("Today is "), "{out}");
    assert!(out.trim_end().ends_with("[enigma: end of personal profile]"), "{out}");
    let child = codex_hook(r.state.path(), None, &[("ENIGMA_CHILD", "1")]);
    assert!(child.starts_with("Today is ") && !child.contains("Owner facts."), "{child}");
    let stub = r.p("bin/codex");
    std::fs::create_dir_all(stub.parent().unwrap()).unwrap();
    std::fs::write(&stub, format!("#!/bin/bash\n\"{}\" hook session-start --codex\n", bin())).unwrap();
    make_executable(&stub);
    let batch = codex_hook(r.state.path(), Some(&stub), &[]);
    assert!(batch.starts_with("Today is ") && !batch.contains("Owner facts."), "{batch}");
}

#[test]
fn reach_re_03_and_04() {
    let r = Rig::new();
    let block = r.open_block();
    r.channels(json!([block]), json!({}));
    let holding = format!("# Codex\n\n{START}\nOpen profile text.\n{END}\n");
    r.write("codex/AGENTS.md", &holding);
    assert_eq!(r.check(true).0, 0);
    assert_eq!(r.read("codex/AGENTS.md"), holding);
    assert!(r.baks("codex").is_empty());
    r.write("codex/AGENTS.md", "# Codex\n");
    assert_eq!(r.check(false).0, 0);
    assert_eq!(r.read("codex/AGENTS.md"), "# Codex\n");
    let (code, out) = r.check(true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("put back the Enigma block codex-open"), "{out}");
    let now = r.read("codex/AGENTS.md");
    assert!(now.starts_with("# Codex\n") && now.contains(START) && now.contains("Open profile text.") && now.trim_end().ends_with(END), "{now}");
    let baks = r.baks("codex");
    assert_eq!(baks.len(), 1);
    assert_eq!(std::fs::read_to_string(&baks[0]).unwrap(), "# Codex\n");
}

#[test]
fn reach_re_05() {
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("running as root, which writes past folder modes: RE-05 not run");
        return;
    }
    let r = Rig::new();
    r.channels(json!([r.open_block()]), json!({}));
    r.write("codex/AGENTS.md", "# Codex\n");
    let dir = r.p("codex");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    std::fs::set_permissions(r.p("codex/AGENTS.md"), std::fs::Permissions::from_mode(0o400)).unwrap();
    let (c1, o1) = r.check(true);
    let (c2, o2) = r.check(true);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::set_permissions(r.p("codex/AGENTS.md"), std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(c1, 0, "{o1}");
    assert_eq!(c2, 3, "{o2}");
    assert!(o2.contains("alert: the Enigma block codex-open could not be put back twice"), "{o2}");
    assert_eq!(r.check(true).0, 0);
    assert!(r.read("codex/AGENTS.md").contains(START));
}

#[test]
fn reach_re_06() {
    let r = Rig::new();
    r.publish("Owner facts.");
    r.channels(json!([r.personal_block("claude-personal", "claude/personal.md", false)]), json!({}));
    r.write("claude/personal.md", &format!("x\n{PSTART}\nOwner facts.\n{PEND}\n"));
    r.switches(json!({"personal": "off"}));
    assert_eq!(r.check(true).0, 0);
    assert_eq!(r.read("claude/personal.md"), "x\n");
    assert_eq!(r.baks("claude").len(), 1);
    r.switches(json!({"personal": "on"}));
    assert_eq!(r.check(true).0, 0);
    assert!(r.read("claude/personal.md").contains("Owner facts."));
}

#[test]
fn reach_re_07() {
    let r = Rig::new();
    r.publish("Owner facts.");
    r.switches(json!({"personal": "on"}));
    r.write("hermes/config.yaml", "model: x\ntelegram:\n  token: abc\n");
    std::fs::create_dir_all(r.p("hermes/cron")).unwrap();
    r.channels(json!([r.personal_block("hermes-personal", "hermes/SOUL.md", true)]), json!({"hermes": {"config": r.p("hermes/config.yaml"), "cron_dir": r.p("hermes/cron")}}));
    r.write("hermes/SOUL.md", &format!("soul\n{PSTART}\nOwner facts.\n{PEND}\n"));
    assert_eq!(r.check(true).0, 0);
    assert_eq!(r.read("hermes/SOUL.md"), "soul\n");
    r.write("hermes/config.yaml", "model: x\n");
    assert_eq!(r.check(true).0, 0);
    assert!(r.read("hermes/SOUL.md").contains("Owner facts."));
    r.write("hermes/cron/daily-brief.json", "{}");
    assert_eq!(r.check(true).0, 0);
    assert!(!r.read("hermes/SOUL.md").contains("Owner facts."), "a scheduled job withdraws the personal part");
    std::fs::remove_file(r.p("hermes/cron/daily-brief.json")).unwrap();
    assert_eq!(r.check(true).0, 0);
    assert!(r.read("hermes/SOUL.md").contains("Owner facts."));
    r.write("hermes/cron/.job.json", "{}");
    assert_eq!(r.check(true).0, 0);
    assert!(!r.read("hermes/SOUL.md").contains("Owner facts."), "a hidden job file counts too");
}

#[test]
fn reach_re_10() {
    let r = Rig::new();
    r.write("codex/hooks.json", "{\"hooks\": {}}");
    let entry = json!({"name": "codex-hook", "file": r.p("codex/hooks.json"), "marker": "hook session-start --codex"});
    std::fs::write(r.state.path().join("reach.json"), json!({"blocks": [], "entries": [entry]}).to_string()).unwrap();
    let (c1, o1) = r.check(true);
    assert_eq!(c1, 0, "{o1}");
    assert!(o1.contains("the Enigma hook entry codex-hook is missing"), "{o1}");
    assert_eq!(r.read("codex/hooks.json"), "{\"hooks\": {}}", "never written");
    let (c2, o2) = r.check(true);
    assert_eq!(c2, 3, "{o2}");
    r.write("codex/hooks.json", "{\"command\": \"enigma-mcp hook session-start --codex\"}");
    assert_eq!(r.check(true).0, 0);
}

#[test]
fn reach_re_08() {
    let r = Rig::new();
    r.publish("Owner facts.");
    r.switches(json!({"personal": "on"}));
    r.write("oc/telegram-allowFrom.json", r#"{"allowFrom": ["111"]}"#);
    let gate = r.state.path().join("openclaw-gate.json");
    r.channels(json!([]), json!({"openclaw": {"gate": gate, "agent": "main", "allow_files": [r.p("oc/telegram-allowFrom.json")]}}));
    assert_eq!(r.check(true).0, 0);
    let g: Value = serde_json::from_str(&std::fs::read_to_string(&gate).unwrap()).unwrap();
    assert_eq!((g["allowed"].as_bool(), g["agent"].as_str()), (Some(true), Some("main")));
    assert!(g["profile"].as_str().unwrap().ends_with("profile/personal.md"));
    r.write("oc/telegram-allowFrom.json", r#"{"allowFrom": ["111", "222"]}"#);
    r.check(true);
    assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(&gate).unwrap()).unwrap()["allowed"], false);
}

fn node() -> Option<PathBuf> {
    ["/opt/homebrew/bin/node", "/usr/local/bin/node"].into_iter().map(PathBuf::from).chain(std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join("node")).collect::<Vec<_>>()).unwrap_or_default()).find(|p| p.is_file())
}

/// The OpenClaw handler run on bootstrap events for three sessions → one row per session, `{key}={records}`.
fn bootstrap(node: &Path, gate: &Path) -> Vec<String> {
    let handler = Path::new(env!("CARGO_MANIFEST_DIR")).join("dev/reach/openclaw/enigma-profile/handler.js");
    let script = format!(
        r#"const h = (await import({h:?})).default; const out = [];
for (const key of ["agent:main:main", "agent:main:telegram:group:1", "agent:main:cron:x"]) {{
  const ev = {{type: "agent", action: "bootstrap", sessionKey: key, context: {{sessionKey: key, agentId: "main", bootstrapFiles: []}}, messages: []}};
  await h(ev); out.push(key + "=" + ev.context.bootstrapFiles.map(f => f.name + ":" + f.content).join(","));
}}
console.log(JSON.stringify(out));"#,
        h = handler.to_string_lossy()
    );
    let o = Command::new(node).args(["--input-type=module", "-e", &script]).env("ENIGMA_OPENCLAW_GATE", gate).output().unwrap();
    // a handler that throws adds nothing either, but is broken in OpenClaw
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

#[test]
fn reach_re_09() {
    let Some(node) = node() else {
        eprintln!("node not found: RE-09 not run");
        return;
    };
    let r = Rig::new();
    r.publish("Owner facts.");
    r.switches(json!({"personal": "on"}));
    r.write("oc/allow.json", r#"{"allowFrom": ["111"]}"#);
    let gate = r.p("gate.json");
    let run = |allowed: bool| -> Vec<String> {
        let switches = r.state.path().join("switches.json");
        std::fs::write(&gate, json!({"allowed": allowed, "agent": "main", "profile": r.state.path().join("profile/personal.md"), "allow_files": [r.p("oc/allow.json")], "read_at_ms": now_ms() + 1000, "switches": switches}).to_string()).unwrap();
        bootstrap(&node, &gate)
    };
    let profile = "ENIGMA-PROFILE.md:Owner facts.\n[enigma: end of personal profile]\n";
    assert_eq!(run(true), [format!("agent:main:main={profile}"), "agent:main:telegram:group:1=".into(), "agent:main:cron:x=".into()]);
    assert_eq!(run(false), ["agent:main:main=", "agent:main:telegram:group:1=", "agent:main:cron:x="]);
}

#[test]
fn reach_re_14() {
    // 25 §4: an allow file changed after the gate was written withdraws the profile until the next check
    let Some(node) = node() else {
        eprintln!("node not found: RE-14 not run");
        return;
    };
    let r = Rig::new();
    r.publish("Owner facts.");
    r.switches(json!({"personal": "on"}));
    r.write("oc/allow.json", r#"{"allowFrom": ["111"]}"#);
    let gate = r.state.path().join("openclaw-gate.json");
    r.channels(json!([]), json!({"openclaw": {"gate": gate, "agent": "main", "allow_files": [r.p("oc/allow.json")]}}));
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(r.p("oc/allow.json")).unwrap().set_modified(old).unwrap();
    assert_eq!(r.check(true).0, 0);
    assert!(bootstrap(&node, &gate)[0].starts_with("agent:main:main=ENIGMA-PROFILE.md:"));
    r.write("oc/allow.json", r#"{"allowFrom": ["111", "222"]}"#);
    let rows = bootstrap(&node, &gate);
    assert!(!rows.concat().contains("ENIGMA-PROFILE.md"), "a newer allow file: {rows:?}");
    r.write("oc/allow.json", r#"{"allowFrom": ["111"]}"#);
    std::fs::File::options().write(true).open(r.p("oc/allow.json")).unwrap().set_modified(old).unwrap();
    let mut g: Value = serde_json::from_str(&std::fs::read_to_string(&gate).unwrap()).unwrap();
    g.as_object_mut().unwrap().remove("read_at_ms");
    std::fs::write(&gate, g.to_string()).unwrap();
    let rows = bootstrap(&node, &gate);
    assert!(!rows.concat().contains("ENIGMA-PROFILE.md"), "a gate written before the check recorded its time: {rows:?}");
}

#[test]
fn reach_re_16() {
    // 25 §4: personal switched off withdraws the profile at the next session, before any check is run
    let Some(node) = node() else {
        eprintln!("node not found: RE-16 not run");
        return;
    };
    let r = Rig::new();
    r.publish("Owner facts.");
    r.switches(json!({"personal": "on"}));
    r.write("oc/allow.json", r#"{"allowFrom": ["111"]}"#);
    let gate = r.state.path().join("openclaw-gate.json");
    r.channels(json!([]), json!({"openclaw": {"gate": gate, "agent": "main", "allow_files": [r.p("oc/allow.json")]}}));
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(r.p("oc/allow.json")).unwrap().set_modified(old).unwrap();
    assert_eq!(r.check(true).0, 0);
    let added = |rows: Vec<String>| rows.concat().contains("ENIGMA-PROFILE.md");
    assert!(added(bootstrap(&node, &gate)));
    r.switches(json!({"personal": "off"}));
    assert!(!added(bootstrap(&node, &gate)), "personal off");
    r.switches(json!({}));
    assert!(!added(bootstrap(&node, &gate)), "personal unset is off");
    std::fs::write(r.state.path().join("switches.json"), "{damaged").unwrap();
    assert!(!added(bootstrap(&node, &gate)), "a switches file that cannot be read");
    r.switches(json!({"personal": "on"}));
    assert!(added(bootstrap(&node, &gate)), "on again");
    let mut g: Value = serde_json::from_str(&std::fs::read_to_string(&gate).unwrap()).unwrap();
    g.as_object_mut().unwrap().remove("switches");
    std::fs::write(&gate, g.to_string()).unwrap();
    assert!(!added(bootstrap(&node, &gate)), "a gate that does not name the switches file");
}

#[test]
fn reach_re_11() {
    // 25 §5: a platform key in quotes is a platform too, or the personal part reaches a Hermes that messages
    for config in ["model: x\n\"telegram\": enabled\n", "model: x\n  'discord' : {token: abc}\n"] {
        let r = Rig::new();
        r.publish("Owner facts.");
        r.switches(json!({"personal": "on"}));
        r.write("hermes/config.yaml", config);
        r.channels(json!([r.personal_block("hermes-personal", "hermes/SOUL.md", true)]), json!({"hermes": {"config": r.p("hermes/config.yaml"), "cron_dir": r.p("hermes/cron")}}));
        r.write("hermes/SOUL.md", "soul\n");
        assert_eq!(r.check(true).0, 0);
        assert_eq!(r.read("hermes/SOUL.md"), "soul\n", "{config:?}");
    }
}

#[test]
fn reach_re_12() {
    // 25 §3: a harness file that is there but cannot be read as text is never replaced by the block alone
    let r = Rig::new();
    r.channels(json!([r.open_block()]), json!({}));
    let file = r.p("codex/AGENTS.md");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let bytes = b"owner's rules \xff\xfe not UTF-8\n".to_vec();
    std::fs::write(&file, &bytes).unwrap();
    let (_, out) = r.check(true);
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "the file was replaced: {out}");
    assert!(out.contains("could not put back the Enigma block codex-open"), "{out}");
}

#[test]
fn reach_re_13() {
    // 25 §4: a gate that cannot be written never leaves an old allowed:true in effect
    let r = Rig::new();
    r.publish("Owner facts.");
    r.switches(json!({"personal": "off"}));
    r.write("oc/allow.json", r#"{"allowFrom": ["111"]}"#);
    let gate = r.p("gate/openclaw-gate.json");
    r.write("gate/openclaw-gate.json", r#"{"allowed": true, "agent": "main", "profile": "x"}"#);
    r.channels(json!([]), json!({"openclaw": {"gate": gate, "agent": "main", "allow_files": [r.p("oc/allow.json")]}}));
    std::fs::create_dir_all(gate.with_extension("enigma-tmp")).unwrap(); // the temporary file cannot be made
    assert_eq!(r.check(false).0, 0);
    assert!(gate.exists(), "a dry run never touches the gate");
    let (code, out) = r.check(true);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("alert: the OpenClaw gate") && out.contains("it was removed"), "{out}");
    assert!(!gate.exists(), "{out}");
    if unsafe { libc::geteuid() } != 0 {
        // neither written nor removed: the alert says the old gate may still allow
        std::fs::remove_dir(gate.with_extension("enigma-tmp")).unwrap();
        r.write("gate/openclaw-gate.json", r#"{"allowed": true, "agent": "main", "profile": "x"}"#);
        std::fs::set_permissions(r.p("gate"), std::fs::Permissions::from_mode(0o500)).unwrap();
        let (code, out) = r.check(true);
        std::fs::set_permissions(r.p("gate"), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(code, 3, "{out}");
        assert!(out.contains("may still allow the personal profile"), "{out}");
    }
}

#[test]
fn reach_re_15() {
    // 25 §3 rule 4: taking a block out leaves every byte outside it as it was
    let r = Rig::new();
    r.publish("Owner facts.");
    r.channels(json!([r.personal_block("hermes-personal", "hermes/SOUL.md", false)]), json!({}));
    r.write("hermes/SOUL.md", &format!("a\r\n{PSTART}\r\nX\r\n{PEND}\r\nb"));
    r.switches(json!({"personal": "off"}));
    assert_eq!(r.check(true).0, 0);
    assert_eq!(r.read("hermes/SOUL.md"), "a\r\nb");
}

#[test]
fn reach_re_17() {
    // 25 §5: what reach.json does not name was not looked at, and counts as a platform
    let quiet = |r: &Rig| json!({"config": r.p("hermes/config.yaml"), "cron_dir": r.p("hermes/cron")});
    for left_out in ["hermes", "config", "cron_dir", ""] {
        let r = Rig::new();
        r.publish("Owner facts.");
        r.switches(json!({"personal": "on"}));
        r.write("hermes/config.yaml", "model: x\n");
        r.write("hermes/SOUL.md", "soul\n");
        let mut hermes = quiet(&r);
        hermes.as_object_mut().unwrap().remove(left_out);
        let extra = if left_out == "hermes" { json!({}) } else { json!({"hermes": hermes}) };
        r.channels(json!([r.personal_block("hermes-personal", "hermes/SOUL.md", true)]), extra);
        assert_eq!(r.check(true).0, 0);
        assert_eq!(r.read("hermes/SOUL.md").contains("Owner facts."), left_out.is_empty(), "without {left_out:?}");
    }
}

#[test]
fn reach_re_18() {
    // 25 §3 rules 3 and 4: a withdrawn profile that may still stand in a file is never passed over in silence
    let r = Rig::new();
    r.switches(json!({"personal": "off"}));
    r.channels(json!([r.personal_block("codex-personal", "codex/AGENTS.md", false)]), json!({}));
    let file = r.p("codex/AGENTS.md");
    let text = format!("mine\n{PSTART}\nOwner facts.\n{PEND}\n");
    let broken = [text.as_bytes(), b"\xff\n"].concat();
    r.write("codex/AGENTS.md", "");
    std::fs::write(&file, &broken).unwrap();
    for (night, code) in [(1, 0), (2, 3)] {
        let (got, out) = r.check(true);
        assert_eq!(got, code, "night {night}: {out}");
        assert!(out.contains("could not take out the Enigma block codex-personal"), "{out}");
        assert_eq!(out.contains("alert: the Enigma block codex-personal could not be taken out twice"), code == 3, "{out}");
        assert_eq!(std::fs::read(&file).unwrap(), broken);
    }
    std::fs::write(&file, &text).unwrap();
    assert_eq!(r.check(true).0, 0);
    assert_eq!(r.read("codex/AGENTS.md"), "mine\n");
}

#[test]
fn reach_re_19() {
    // 03 §5.4: a harness file keeps its permissions, and a linked one stays a link
    let r = Rig::new();
    r.write("dotfiles/AGENTS.md", "mine\n");
    std::fs::set_permissions(r.p("dotfiles/AGENTS.md"), std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::create_dir_all(r.p("codex")).unwrap();
    std::os::unix::fs::symlink(r.p("dotfiles/AGENTS.md"), r.p("codex/AGENTS.md")).unwrap();
    r.channels(json!([r.open_block()]), json!({}));
    assert_eq!(r.check(true).0, 0);
    assert!(std::fs::symlink_metadata(r.p("codex/AGENTS.md")).unwrap().file_type().is_symlink());
    assert!(r.read("dotfiles/AGENTS.md").contains("Open profile text."));
    assert_eq!(std::fs::metadata(r.p("dotfiles/AGENTS.md")).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn reach_re_20() {
    // 25 §3 rule 1: a block whose end marker was lost, and the owner's own lines below what is left of it
    let r = Rig::new();
    let own = format!("{PSTART}\nold profile\nmy own line\n");
    r.write("codex/AGENTS.md", &own);
    r.channels(json!([r.personal_block("codex-personal", "codex/AGENTS.md", false)]), json!({}));
    r.publish("Personal text.\n");
    r.switches(json!({"personal": "on"}));
    assert_eq!(r.check(true).0, 0);
    assert!(r.read("codex/AGENTS.md").contains("Personal text."));
    r.switches(json!({"personal": "off"}));
    assert_eq!(r.check(true).0, 0);
    let now = r.read("codex/AGENTS.md");
    assert!(now.starts_with(&own) && !now.contains("Personal text.") && !now.contains(PEND), "{now}");
}

#[test]
fn reach_re_21() {
    // 25 §3 rule 2: a master that holds one of its own marker lines could not be taken out whole again, so it is not written
    for line in [PSTART, PEND] {
        let r = Rig::new();
        r.write("codex/AGENTS.md", "mine\n");
        r.channels(json!([r.personal_block("codex-personal", "codex/AGENTS.md", false)]), json!({}));
        r.publish(&format!("Before.\n {line}\nAfter.\n"));
        r.switches(json!({"personal": "on"}));
        let (code, report) = r.check(true);
        assert!(code == 0 && report.to_string().contains("could not put back the Enigma block codex-personal"), "{report}");
        assert_eq!(r.read("codex/AGENTS.md"), "mine\n", "{line}");
        assert_eq!(r.check(true).0, 3, "the second night is an alert");
    }
}
