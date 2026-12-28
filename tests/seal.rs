//! acceptance/seal.yaml
#![cfg(unix)]
mod common;
use common::{bin, make_executable, write_file};
use enigma_mcp::error::Kind;
use enigma_mcp::extractor::{Cli, Extract};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const MARKER: &str = "PLANTED-PROFILE-MARKER-7731";

struct Stub {
    dir: tempfile::TempDir,
    state: tempfile::TempDir,
}

impl Stub {
    fn new(name: &str) -> Stub {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().canonicalize().unwrap();
        let script = format!(
            r#"#!/bin/bash
out="{out}"
printf '%s\n' "$@" > "$out/args"
env > "$out/env"
ls -A > "$out/cwd"
echo run >> "$out/runs"
cat > "$out/stdin"
case "$(cat "$out/mode" 2>/dev/null)" in
  login) echo "Not logged in · Please run /login" >&2; exit 1 ;;
  hang) sleep 600 & echo $! > "$out/bgpid"; echo $$ > "$out/pid"; wait ;;
  bad) echo "not json at all" ;;
  noisy) echo "please log in to the portal"; echo boom >&2; exit 1 ;;
  errlogin) printf '%s' '{{"type":"result","is_error":true,"result":"Invalid API key · Please run /login"}}'; exit 1 ;;
  jsonfail) printf '%s' '{{"type":"result","is_error":false,"result":"please log in to the portal"}}'; echo boom >&2; exit 1 ;;
  *) printf '%s' '{{"type":"result","is_error":false,"result":"{{\"entities\": [], \"relations\": []}}","modelUsage":{{"claude-opus-x":{{}}}}}}' ;;
esac
"#,
            out = out.display()
        );
        let p = out.join(name);
        std::fs::write(&p, script).unwrap();
        make_executable(&p);
        let state = tempfile::tempdir().unwrap();
        Stub { dir, state }
    }
    fn program(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }
    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }
    fn mode(&self, m: &str) {
        std::fs::write(self.dir.path().join("mode"), m).unwrap();
    }
    fn switches(&self, extra: Value) {
        let mut v = json!({"seal": "on", "claude_bin": self.program("claude"), "codex_bin": self.program("codex")});
        for (k, val) in extra.as_object().unwrap() {
            v[k] = val.clone();
        }
        std::fs::write(self.state.path().join("switches.json"), v.to_string()).unwrap();
    }
    /// `enigma-mcp index` over a vault of three notes, with a planted environment.
    fn index(&self) -> (i32, String) {
        let vault = tempfile::tempdir().unwrap();
        for n in ["A", "B", "C"] {
            write_file(vault.path(), &format!("{n}.md"), &format!("# {n}\n\nbody {n}\n"));
        }
        let cwd = tempfile::tempdir().unwrap();
        std::fs::write(cwd.path().join("CLAUDE.md"), MARKER).unwrap();
        let o = Command::new(bin())
            .args(["index", vault.path().to_str().unwrap(), "--backend", "claude", "--batch", "3"])
            .current_dir(cwd.path())
            .env("ENIGMA_STATE_DIR", self.state.path())
            .env("ENIGMA_VAULT_PATH", vault.path())
            .env("ENIGMA_EXTRACT_MODEL", "opus")
            .env("SSL_CERT_FILE", "/etc/ssl/cert.pem")
            .env("ANTHROPIC_API_KEY", "sk-test-not-real")
            .env("PROFILE_MARKER", MARKER)
            .output()
            .unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stderr).into_owned())
    }
    fn failures(&self) -> Value {
        let m: Value = serde_json::from_slice(&std::fs::read(self.state.path().join("manifest.json")).unwrap_or_default()).unwrap_or(json!({}));
        m["failures"].clone()
    }
}

#[test]
fn seal_sl_01_and_02() {
    let s = Stub::new("claude");
    s.switches(json!({}));
    let (code, err) = s.index();
    assert_eq!(code, 0, "{err}");
    let args: Vec<String> = s.file("args").lines().map(String::from).collect();
    let want = ["-p", "--model", "opus", "--safe-mode", "--restricted", "--strict-mcp-config", "--tools", "", "--no-session-persistence", "--output-format", "json"];
    assert_eq!(args, want);
    assert_eq!(s.file("cwd"), "", "the working folder must be empty");
    let env = s.file("env");
    for want in ["ENIGMA_CHILD=1", "CLAUDE_CODE_DISABLE_CLAUDE_MDS=1", "CLAUDE_CODE_DISABLE_AUTO_MEMORY=1", "SSL_CERT_FILE=/etc/ssl/cert.pem"] {
        assert!(env.lines().any(|l| l == want), "{want} missing:\n{env}");
    }
    for gone in ["ENIGMA_VAULT_PATH=", "ANTHROPIC_API_KEY=", "PROFILE_MARKER="] {
        assert!(!env.lines().any(|l| l.starts_with(gone)), "{gone} leaked:\n{env}");
    }
    let seen = format!("{}{}{}{}", s.file("args"), env, s.file("cwd"), s.file("stdin"));
    assert!(!seen.contains(MARKER));
}

#[test]
fn seal_sl_03() {
    let s = Stub::new("claude");
    s.switches(json!({}));
    let ex = Cli::extraction(Some("claude"), Some(s.state.path())).unwrap();
    let x = ex.extract("A.md", "# A").unwrap();
    assert!(x.entities.is_empty());
    let log = std::fs::read_to_string(s.state.path().join("calls.jsonl")).unwrap();
    let last: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!((last["asked"].as_str(), last["used"].as_str(), last["outcome"].as_str()), (Some("haiku"), Some("claude-opus-x"), Some("ok")));
}

#[test]
fn seal_sl_04() {
    let s = Stub::new("claude");
    s.switches(json!({"call_timeout": "2"}));
    s.mode("hang");
    let ex = Cli::extraction(Some("claude"), Some(s.state.path())).unwrap();
    let clock = Instant::now();
    let e = ex.extract("A.md", "# A").unwrap_err();
    assert!(e.msg.contains("timed out"), "{}", e.msg);
    assert!(clock.elapsed() < Duration::from_secs(6));
    // a killed child no one reaps stays a zombie, which still answers signal 0: wait until it is gone or a zombie
    for f in ["pid", "bgpid"] {
        let pid: u32 = s.file(f).trim().parse().unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while common::fake_server::alive(pid) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!common::fake_server::alive(pid), "{f} {pid} is still alive");
    }
}

#[test]
fn seal_sl_05() {
    let s = Stub::new("claude");
    s.switches(json!({}));
    s.mode("login");
    let (code, err) = s.index();
    assert_ne!(code, 0);
    assert!(err.contains("RunFailure") || err.contains("logged in"), "{err}");
    assert_eq!(s.failures(), json!({}), "no attempt may be recorded");
    assert_eq!(s.file("runs").lines().count(), 1);
}

#[test]
fn seal_sl_06() {
    let s = Stub::new("claude");
    s.switches(json!({}));
    s.mode("bad");
    let ex = Cli::extraction(Some("claude"), Some(s.state.path())).unwrap();
    let e = ex.extract("A.md", "# A").unwrap_err();
    assert_eq!(e.kind, Kind::ExtractorError, "{}", e.msg);
}

#[test]
fn seal_sl_07() {
    let s = Stub::new("codex");
    s.switches(json!({}));
    let ex = Cli::extraction(Some("codex"), Some(s.state.path())).unwrap();
    let e = ex.extract("A.md", "# A").unwrap_err();
    assert_eq!(e.kind, Kind::RunFailure);
    assert!(e.msg.contains("codex_home"), "{}", e.msg);
    assert_eq!(s.file("runs"), "");
}

#[test]
fn seal_sl_08() {
    let s = Stub::new("claude");
    std::fs::write(s.state.path().join("switches.json"), json!({"seal": "off"}).to_string()).unwrap();
    let ex = Cli::new(Some("claude"), "haiku", Box::new(|_: &str| Some(PathBuf::from("/x/claude"))), Box::new(|_: &[String], _: &str| enigma_mcp::extractor::RunOutcome::SpawnError("x".into()))).unwrap();
    // ENIGMA_EXTRACTOR_NO_TOOLS is a user setting: a falsy value in the shell that runs the tests keeps the tools
    let mut want = vec!["/x/claude", "-p", "--model", "haiku"];
    if !enigma_mcp::config::falsy("ENIGMA_EXTRACTOR_NO_TOOLS") {
        want.extend(["--tools", "", "--strict-mcp-config"]);
    }
    assert_eq!(ex.argv().unwrap(), want);
    // the stub path stands in for PATH, so the case holds on a machine without the claude CLI
    let which = Box::new(|_: &str| Some(PathBuf::from("/x/claude")));
    let ex = Cli::new(Some("claude"), "haiku", which, Box::new(|_: &[String], _: &str| enigma_mcp::extractor::RunOutcome::SpawnError("x".into()))).unwrap().sealed_by(Some(s.state.path()));
    assert!(!ex.argv().unwrap().contains(&"--safe-mode".to_string()));
    let _ = Path::new("");
}

#[test]
fn seal_sl_09() {
    let s = Stub::new("claude");
    s.switches(json!({}));
    s.mode("noisy");
    let ex = Cli::extraction(Some("claude"), Some(s.state.path())).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::ExtractorError);
}

#[test]
fn seal_sl_10() {
    let s = Stub::new("claude");
    s.switches(json!({}));
    s.mode("errlogin");
    let (code, err) = s.index();
    assert_ne!(code, 0, "{err}");
    assert!(err.contains("RunFailure") || err.contains("/login"), "{err}");
    assert_eq!(s.failures(), json!({}), "no attempt may be recorded");
    assert_eq!(s.file("runs").lines().count(), 1);
}

#[test]
fn seal_sl_11() {
    let s = Stub::new("claude");
    s.switches(json!({}));
    s.mode("jsonfail");
    let ex = Cli::extraction(Some("claude"), Some(s.state.path())).unwrap();
    assert_eq!(ex.extract("A.md", "# A").unwrap_err().kind, Kind::ExtractorError);
}

#[test]
fn seal_sl_12() {
    // 24 §1 rule 8: inline media stays home. The payload of an inline picture or sound is not in a sealed call.
    let s = Stub::new("claude");
    s.switches(json!({}));
    let payload = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk".repeat(20);
    let wrapped = format!("{}\n{}", &payload[..76], &payload[76..152]);
    let note = format!(
        "# A\n\nbefore ![shot](data:image/png;base64,{payload}) after\n<audio src=\"data:audio/mpeg;base64,{wrapped}\">\nthe next line of plain words stays\nplain data:text/plain;base64,aGVsbG8= stays\nupper ![x](DATA:IMAGE/PNG;BASE64,{payload}) case\nnamed ![y](data:image/png;name=shot.png;base64,{payload}) too\n"
    );
    let ex = Cli::extraction(Some("claude"), Some(s.state.path())).unwrap();
    ex.extract("A.md", &note).unwrap();
    let sent = s.file("stdin");
    assert!(!sent.contains(&payload[..40]) && !sent.contains(&payload[76..120]), "a payload was sent");
    assert!(sent.contains("before ![shot](data:image/png;base64,[inline media removed]) after"), "{sent}");
    assert!(sent.contains("<audio src=\"data:audio/mpeg;base64,[inline media removed]\">\nthe next line of plain words stays"), "{sent}");
    assert!(sent.contains("plain data:text/plain;base64,aGVsbG8= stays"), "text is not media: {sent}");
    assert!(sent.contains("upper ![x](DATA:IMAGE/PNG;BASE64,[inline media removed]) case"), "the type's letter case does not matter: {sent}");
    assert!(sent.contains("named ![y](data:image/png;name=shot.png;base64,[inline media removed]) too"), "a parameter of the type does not matter: {sent}");
}

#[test]
fn seal_sl_14() {
    // 24 §1 rule 8: a payload that starts only on the line after the comma stays home too
    let s = Stub::new("claude");
    s.switches(json!({}));
    let line = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkQVR42mNkAAAAAA==";
    let note = format!("# A\n\n<img src=\"data:image/png;base64,\n    {line}\n    {line}\">\nthe picture ends here\ndata:image/png;base64,\nthis is prose and it stays\n");
    Cli::extraction(Some("claude"), Some(s.state.path())).unwrap().extract("A.md", &note).unwrap();
    let sent = s.file("stdin");
    assert!(!sent.contains(line), "a payload was sent");
    assert!(sent.contains("base64,[inline media removed]\">\nthe picture ends here\ndata:image/png;base64,\nthis is prose and it stays"), "{sent}");
}
