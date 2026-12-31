#![cfg(unix)] // launchd is macOS only; tests/windows.rs covers the Windows refusal
//! acceptance/sync.yaml SC-01..09: enigma-mcp schedule; WN-02: the Windows night script's commands. HOME is a
//! temp dir and ENIGMA_LAUNCHCTL a stub that only logs its arguments; the real launchctl is never run.
mod common;
use common::*;
use enigma_mcp::nightly::{INDEX_PLIST, LIBRARIAN_PLIST, render};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

struct S {
    root: TempDir,
}

impl S {
    fn new() -> S {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("home")).unwrap();
        fs::create_dir_all(root.path().join("vault")).unwrap();
        let stub = root.path().join("launchctl");
        let log = root.path().join("launchctl.log");
        let code = root.path().join("exit-code");
        fs::write(&stub, format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit $(cat '{}' 2>/dev/null || echo 0)\n", log.display(), code.display())).unwrap();
        fs::set_permissions(&stub, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        S { root }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }
    fn vault(&self) -> PathBuf {
        self.p("vault").canonicalize().unwrap()
    }
    fn agents(&self, job: &str) -> PathBuf {
        self.p(&format!("home/Library/LaunchAgents/com.enigma.{job}.plist"))
    }
    fn fail_with(&self, code: i32) {
        fs::write(self.p("exit-code"), code.to_string()).unwrap();
    }
    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.p("launchctl.log")).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
    }
    fn go(&self, args: &[&str]) -> Output {
        self.go_as("macos", args)
    }
    fn go_as(&self, system: &str, args: &[&str]) -> Output {
        let mut c = Command::new(bin());
        for (k, _) in std::env::vars() {
            if k.starts_with("ENIGMA_") {
                c.env_remove(k);
            }
        }
        c.arg("schedule").args(args).env("HOME", self.p("home")).env("ENIGMA_LAUNCHCTL", self.p("launchctl")).env("ENIGMA_SCHEDULE_AS", system).output().unwrap()
    }
    fn rendered(&self, job: &str, vault: &Path) -> String {
        let exe = Path::new(bin()).canonicalize().unwrap();
        render(if job == "index" { INDEX_PLIST } else { LIBRARIAN_PLIST }, &exe, vault, &self.p("home"))
    }
}

fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}
fn err(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}
fn uid() -> u32 {
    unsafe { libc::getuid() }
}

#[test]
fn schedule_sc_01() {
    let s = S::new();
    let v = s.vault();
    let o = s.go(&["install", "--job", "index", v.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let p = s.agents("index");
    assert_eq!(fs::read_to_string(&p).unwrap(), s.rendered("index", &v));
    assert!(s.p("home/.enigma-mcp").is_dir());
    assert_eq!(s.calls(), [format!("bootstrap gui/{} {}", uid(), p.display())]);
    assert_eq!(out(&o), format!("installed: {}\nloaded: com.enigma.index (gui/{})\n", p.display(), uid()));
}

#[test]
fn schedule_sc_02() {
    let s = S::new();
    let v = s.vault();
    let p = s.agents("librarian");
    let want = format!(
        "{}\n# would write {}\n# would run: {} bootstrap gui/{} {}\n",
        s.rendered("librarian", &v),
        p.display(),
        s.p("launchctl").display(),
        uid(),
        p.display()
    );
    for args in [vec!["print", "--job", "librarian"], vec!["install", "--dry-run", "--job", "librarian"]] {
        let mut a = args.clone();
        let vs = v.to_str().unwrap().to_string();
        a.push(&vs);
        let o = s.go(&a);
        assert_eq!((o.status.code(), out(&o)), (Some(0), want.clone()), "{args:?}");
    }
    assert!(!s.p("home/Library").exists() && !s.p("home/.enigma-mcp").exists());
    assert!(s.calls().is_empty());
}

#[test]
fn schedule_sc_03() {
    let s = S::new();
    let v = s.vault().display().to_string();
    s.go(&["install", "--job", "index", &v]);
    let o = s.go(&["install", "--job", "librarian", &v]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).ends_with(&format!(
        "error: com.enigma.index is already installed ({}); install only one of the two jobs. Remove it first with: enigma-mcp schedule uninstall --job index\n",
        s.agents("index").display()
    )));
    assert!(!s.agents("librarian").exists());
    assert_eq!(s.calls().len(), 1, "only the first install ran launchctl");
}

#[test]
fn schedule_sc_04() {
    let s = S::new();
    let v = s.vault();
    let p = s.agents("index");
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, "mine").unwrap();
    let o = s.go(&["install", "--job", "index", v.to_str().unwrap()]);
    assert_eq!((o.status.code(), err(&o)), (Some(2), format!("error: {} exists and differs from the plist this command would install; re-run with --force to replace it\n", p.display())));
    assert_eq!(fs::read_to_string(&p).unwrap(), "mine");
    assert!(s.calls().is_empty());
    let o = s.go(&["install", "--job", "index", "--force", v.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(s.calls(), [format!("bootout gui/{}/com.enigma.index", uid()), format!("bootstrap gui/{} {}", uid(), p.display())]);
    assert_eq!(fs::read_to_string(&p).unwrap(), s.rendered("index", &v));
}

#[test]
fn schedule_sc_05() {
    let s = S::new();
    let v = s.vault().display().to_string();
    s.go(&["install", "--job", "index", &v]);
    let o = s.go(&["install", "--job", "index", &v]);
    assert_eq!((o.status.code(), out(&o)), (Some(0), format!("already installed: {}\n", s.agents("index").display())));
    assert_eq!(s.calls().len(), 1);
}

#[test]
fn schedule_sc_06() {
    let s = S::new();
    let o = s.go(&["uninstall", "--job", "index"]);
    assert_eq!((o.status.code(), out(&o)), (Some(0), "not installed: com.enigma.index\n".to_string()));
    assert!(s.calls().is_empty());
    s.go(&["install", "--job", "index", s.vault().to_str().unwrap()]);
    let p = s.agents("index");
    let o = s.go(&["uninstall", "--job", "index"]);
    assert_eq!((o.status.code(), out(&o)), (Some(0), format!("unloaded: com.enigma.index\nremoved: {}\n", p.display())));
    assert_eq!(s.calls().last().unwrap(), &format!("bootout gui/{}/com.enigma.index", uid()));
    assert!(!p.exists());
    // a failing bootout only warns
    s.go(&["install", "--job", "index", s.vault().to_str().unwrap()]);
    s.fail_with(3);
    let o = s.go(&["uninstall", "--job", "index"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(err(&o).starts_with("warning: launchctl bootout failed (exit 3)"), "{}", err(&o));
    assert!(!p.exists());
}

#[test]
fn schedule_sc_07() {
    let s = S::new();
    let icloud = s.p("home/Library/Mobile Documents/iCloud~md~obsidian/Documents/V");
    fs::create_dir_all(&icloud).unwrap();
    let o = s.go(&["install", "--job", "index", icloud.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
    let home = s.p("home").canonicalize().unwrap();
    let e = err(&o);
    assert!(e.starts_with(&format!("warning: {} is in a folder macOS protects ({}/Library/Mobile Documents)", icloud.canonicalize().unwrap().display(), home.display())), "{e}");
    assert!(e.contains("Full Disk Access") && e.lines().count() == 1);
    assert!(s.agents("index").is_file());
    let s = S::new();
    let o = s.go(&["install", "--job", "index", s.vault().to_str().unwrap()]);
    assert!(err(&o).is_empty());
}

#[test]
fn schedule_sc_08() {
    let s = S::new();
    let v = s.vault();
    let o = s.go(&["print", "--job", "librarian", v.to_str().unwrap()]);
    assert!(err(&o).starts_with("warning: no Librarian sweep has run on this vault yet;"), "{}", err(&o));
    let o = s.go(&["install", "--job", "librarian", v.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
    assert!(err(&o).contains("--confirm-first-run --max-moves 0\""), "{}", err(&o));
    // with a Librarian state in the derived state dir the warning goes
    s.go(&["uninstall", "--job", "librarian"]);
    let hex = derived(&s, &v);
    fs::create_dir_all(&hex).unwrap();
    fs::write(enigma_mcp::librarian::state_path(&hex), "{}").unwrap();
    let o = s.go(&["install", "--job", "librarian", v.to_str().unwrap()]);
    assert!(!err(&o).contains("no Librarian sweep"), "{}", err(&o));
}

const EMBEDS_NOTHING: &str = "warning: the librarian job runs the Librarian only, not the night's snapshot, stages and embedding; the night job runs them all: enigma-mcp schedule install --job night VAULT\n";

#[test]
fn schedule_sc_10() {
    let s = S::new();
    let v = s.vault();
    let vs = v.to_str().unwrap();
    let o = s.go(&["print", "--job", "librarian", vs]);
    assert!(err(&o).lines().next().unwrap_or_default().starts_with("warning: no Librarian sweep"), "{}", err(&o));
    assert!(err(&o).ends_with(EMBEDS_NOTHING), "{}", err(&o));
    // swept: the line stands alone, and the job is still installed
    let st = derived(&s, &v);
    fs::create_dir_all(&st).unwrap();
    fs::write(enigma_mcp::librarian::state_path(&st), "{}").unwrap();
    let o = s.go(&["install", "--job", "librarian", vs]);
    assert_eq!((o.status.code(), err(&o)), (Some(0), EMBEDS_NOTHING.to_string()));
    assert!(s.agents("librarian").is_file());
    s.go(&["uninstall", "--job", "librarian"]);
    let o = s.go(&["install", "--job", "index", vs]);
    assert!(err(&o).is_empty(), "{}", err(&o));
}

/// The state dir the job will use: HOME/.enigma-mcp/<digest of the vault>.
fn derived(s: &S, v: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let hex: String = Sha256::digest(v.to_string_lossy().as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect();
    s.p("home/.enigma-mcp").join(hex)
}

#[test]
fn schedule_sc_09() {
    let s = S::new();
    for action in ["install", "print"] {
        let o = s.go(&[action, "--job", "index"]);
        assert_eq!(o.status.code(), Some(2), "{action}");
    }
    let gone = s.p("gone");
    let o = s.go(&["install", "--job", "index", gone.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).starts_with("error: VaultError: Vault root does not exist: "), "{}", err(&o));
    s.fail_with(5);
    let o = s.go(&["install", "--job", "index", s.vault().to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).starts_with("error: launchctl bootstrap failed (exit 5)"), "{}", err(&o));
    assert!(s.agents("index").is_file(), "P stays");
}

/// WN-02 (17 §3.4): each command of the Windows night script, run as the script runs it, on a lite state and a
/// vault never swept: the two programs accept every word of it, in the script's order.
#[test]
fn night_windows_commands_wn_02() {
    let script = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("dev/night/night-windows.cmd")).unwrap();
    let (vault, state, home) = (mini_vault(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    lite(state.path());
    let v = vault.path().to_str().unwrap();
    let mut seen = vec![];
    for line in script.lines().map(str::trim) {
        let (program, rest) = match line.split_once(' ') {
            Some((r#""%ENIGMA_BIN%""#, rest)) => (bin(), rest),
            Some((r#""%ENIGMA_NIGHT_BIN%""#, rest)) => (env!("CARGO_BIN_EXE_enigma-night"), rest),
            _ => continue,
        };
        // the words before the redirections; the vault is the only quoted word
        let args: Vec<&str> = rest.split_whitespace().take_while(|w| !w.starts_with('<') && !w.contains('>')).map(|w| if w == r#""%VAULT%""# { v } else { w }).collect();
        assert!(args.iter().all(|w| !w.contains('"') && !w.contains('%')), "{line}");
        let mut c = Command::new(program);
        for (k, _) in std::env::vars() {
            if k.starts_with("ENIGMA_") {
                c.env_remove(k);
            }
        }
        let env = [("HOME", home.path().to_str().unwrap()), ("ENIGMA_STATE_DIR", state.path().to_str().unwrap()), ("ENIGMA_VAULT_PATH", v), ("ENIGMA_EXTRACTOR", "claude"), ("ENIGMA_EXTRACTOR_NO_TOOLS", "1")];
        let o = c.args(&args).envs(env).stdin(std::process::Stdio::null()).output().unwrap();
        seen.push((args[0].to_string(), o.status.code(), format!("{}{}", out(&o), err(&o))));
    }
    let want = [
        ("switch", 0, "switches.json is not damaged; nothing was changed"),
        ("librarian", 2, "no Librarian sweep has run on this vault yet"),
        ("stages", 0, "lite: nothing to do"),
        ("embed", 0, "lite: nothing to do"),
        ("stop", 0, "no model server was left"),
    ];
    assert_eq!(seen.len(), want.len(), "{seen:?}");
    for ((sub, code, text), (w_sub, w_code, w_text)) in seen.iter().zip(want) {
        assert_eq!((sub.as_str(), *code), (w_sub, Some(w_code)), "{text}");
        assert!(text.contains(w_text), "{sub}: {text}");
    }
    // 17 §3.4 step 5: embed's exit code is kept, and after 3 the script jumps past stop
    let lines: Vec<&str> = script.lines().map(str::trim).collect();
    let at = |start: &str| lines.iter().position(|l| l.starts_with(start)).unwrap_or_else(|| panic!("no line starts with {start}"));
    let embed = at(r#""%ENIGMA_NIGHT_BIN%" embed"#);
    assert_eq!(lines[embed + 1], r#"set "erc=%errorlevel%""#);
    let (skip, stop, done) = (at(r#"if %erc%==3 if exist "%ENIGMA_NIGHT_BIN%" goto done"#), at(r#""%ENIGMA_NIGHT_BIN%" stop"#), at(":done"));
    assert!(embed < skip && skip < stop && stop < done, "{embed} {skip} {stop} {done}");
}

#[test]
fn schedule_sc_11() {
    // 15 §9: the printed commands take a vault whose path has a space as one word
    let s = S::new();
    let v = s.p("My vault");
    std::fs::create_dir_all(&v).unwrap();
    let o = s.go(&["print", "--job", "librarian", v.to_str().unwrap()]);
    let word = enigma_mcp::mcp_sync::quote_word(&std::fs::canonicalize(&v).map(enigma_mcp::config::plain).unwrap().display().to_string());
    assert!(err(&o).contains(&format!("enigma-mcp librarian {word} --dry-run")) && err(&o).contains(&format!("enigma-mcp librarian {word} --confirm-first-run")), "{}", err(&o));
}

#[test]
fn schedule_sc_17() {
    // 15 §9.2: Linux has no launchd, so the two launchd jobs are refused there; a file an earlier version left can go
    let s = S::new();
    let v = s.vault().display().to_string();
    for action in ["install", "print"] {
        for job in ["index", "librarian"] {
            let o = s.go_as("linux", &[action, "--job", job, &v]);
            let want = "error: the index and librarian jobs are macOS launchd jobs; on Linux, schedule the whole night: enigma-mcp schedule install --job night <vault>\n";
            assert_eq!((o.status.code(), err(&o).as_str(), out(&o).as_str()), (Some(2), want, ""), "{action} {job}");
        }
    }
    assert!(s.calls().is_empty() && !s.p("home/Library").exists());
    s.go(&["install", "--job", "index", &v]);
    assert!(s.agents("index").is_file());
    assert_eq!(s.go_as("linux", &["uninstall", "--job", "index"]).status.code(), Some(0));
    assert!(!s.agents("index").exists());
}
