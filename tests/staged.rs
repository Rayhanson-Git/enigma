//! acceptance/staged.yaml
#![cfg(unix)]
mod common;
use common::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REFUSAL: &str = "error: VaultError: staged build refuses live path: ";

struct Stage {
    dir: tempfile::TempDir,
}

impl Stage {
    /// temp/stage/bin/enigma-mcp plus an optional marker holding `marker`.
    fn new(marker: Option<&[u8]>) -> Stage {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        fs::create_dir_all(r.join("stage/bin")).unwrap();
        fs::copy(bin(), r.join("stage/bin/enigma-mcp")).unwrap();
        if let Some(m) = marker {
            fs::write(r.join("stage/.enigma-staged"), m).unwrap();
        }
        for (name, body) in [("live", "# Live\n"), ("test", "# Test\n")] {
            write_file(r, &format!("{name}/Note.md"), body);
        }
        fs::create_dir_all(r.join("home")).unwrap();
        Stage { dir }
    }

    fn p(&self, rel: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(rel)
    }

    fn run(&self, args: &[&str], state: Option<&Path>) -> Output {
        self.run_env(args, state, &[])
    }

    fn run_env(&self, args: &[&str], state: Option<&Path>, env: &[(&str, &Path)]) -> Output {
        self.run_bin("enigma-mcp", args, state, env)
    }

    fn run_bin(&self, name: &str, args: &[&str], state: Option<&Path>, env: &[(&str, &Path)]) -> Output {
        let mut cmd = Command::new(self.p("stage/bin").join(name));
        for (k, _) in std::env::vars() {
            if k.starts_with("ENIGMA_") || k == "CLAUDE_SETTINGS_PATH" {
                cmd.env_remove(k);
            }
        }
        if let Some(s) = state {
            cmd.env("ENIGMA_STATE_DIR", s);
        }
        cmd.envs(env.iter().copied()).env("HOME", self.p("home")).args(args);
        // Linux: another test thread's fork can still hold the freshly copied binary open ("Text file busy")
        for _ in 0..100 {
            match cmd.output() {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => std::thread::sleep(std::time::Duration::from_millis(20)),
                r => return r.unwrap(),
            }
        }
        cmd.output().unwrap()
    }

    fn rebuild(&self, vault: &str, state: Option<&Path>) -> Output {
        self.run(&["index", self.p(vault).to_str().unwrap(), "--rebuild-only"], state)
    }
}

fn marker(lines: &[&Path]) -> Vec<u8> {
    lines.iter().map(|l| format!("{}\n", l.display())).collect::<String>().into_bytes()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// A stage whose marker lists the given paths (relative to the temp root).
fn stage_refusing(rels: &[&str]) -> Stage {
    let s = Stage::new(None);
    let paths: Vec<PathBuf> = rels.iter().map(|r| s.p(r)).collect();
    fs::write(s.p("stage/.enigma-staged"), marker(&paths.iter().map(PathBuf::as_path).collect::<Vec<_>>())).unwrap();
    s
}

#[test]
fn staged_sg_01() {
    let s = stage_refusing(&["live"]);
    let o = s.rebuild("live", Some(&s.p("state")));
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), format!("{REFUSAL}{}\n", s.p("live").display()));
    assert!(!s.p("state").exists());
}

#[test]
fn staged_sg_02() {
    let s = stage_refusing(&["live"]);
    let o = s.rebuild("test", Some(&s.p("state")));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("\"rebuilt\": true"));
}

#[test]
fn staged_sg_03() {
    let s = stage_refusing(&["state-live"]);
    let o = s.rebuild("test", Some(&s.p("state-live/sub")));
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), format!("{REFUSAL}{}\n", s.p("state-live/sub").display()));
    assert!(!s.p("state-live").exists());
}

#[test]
fn staged_sg_04() {
    let s = stage_refusing(&["home/.enigma-mcp"]);
    let o = s.rebuild("test", None);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).starts_with(&format!("{REFUSAL}{}", s.p("home/.enigma-mcp").display())), "{}", err(&o));
    assert!(!s.p("home/.enigma-mcp").exists());
}

#[test]
fn staged_sg_05() {
    let s = stage_refusing(&["home/.claude", "home/.claude.json"]);
    let test = s.p("test");
    for args in [vec!["skill-sync"], vec!["hook-sync", "--install"], vec!["mcp-sync", "--vault", test.to_str().unwrap()]] {
        let o = s.run(&args, Some(&s.p("state")));
        assert_ne!(o.status.code(), Some(0), "{args:?}");
        assert!(err(&o).contains("staged build refuses live path: "), "{args:?}: {}", err(&o));
    }
    assert_eq!(fs::read_dir(s.p("home")).unwrap().count(), 0);
}

#[test]
fn staged_sg_06() {
    let s = Stage::new(None);
    assert_eq!(s.rebuild("live", Some(&s.p("state"))).status.code(), Some(0));
}

#[test]
fn staged_sg_07() {
    let s = stage_refusing(&["li"]);
    assert_eq!(s.rebuild("live", Some(&s.p("state"))).status.code(), Some(0));
}

#[test]
fn staged_sg_08() {
    let s = Stage::new(Some(&[0xff, 0xfe, b'x']));
    for vault in ["live", "test"] {
        let o = s.rebuild(vault, Some(&s.p("state")));
        assert_eq!(o.status.code(), Some(1));
        assert!(err(&o).starts_with(REFUSAL));
    }
}

#[test]
fn staged_sg_09() {
    let s = Stage::new(None);
    fs::write(s.p("stage/.enigma-staged"), format!("\n# comment\n{}\n", s.p("live").display())).unwrap();
    assert_eq!(s.rebuild("live", Some(&s.p("state"))).status.code(), Some(1));
    assert_eq!(s.rebuild("test", Some(&s.p("state"))).status.code(), Some(0));
}

#[test]
fn staged_sg_10() {
    let s = stage_refusing(&["live"]);
    let live = s.p("live");
    let l = live.to_str().unwrap();
    let state = s.p("state");
    let runs = [
        s.run(&["install-conventions", l], Some(&state)),
        s.run(&["provision", l], Some(&state)),
        s.run(&["provision", l, "--check"], Some(&state)),
        s.run_env(&["evals", "--init-live"], Some(&state), &[("ENIGMA_VAULT_PATH", &live)]),
    ];
    for o in &runs {
        assert_ne!(o.status.code(), Some(0));
        assert!(err(o).contains("staged build refuses live path: "), "{}", err(o));
    }
    let left: Vec<_> = fs::read_dir(&live).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["Note.md"]);
}

#[test]
fn staged_sg_11() {
    let s = stage_refusing(&["live/inner"]);
    let o = s.rebuild("live", Some(&s.p("state")));
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), format!("{REFUSAL}{}\n", s.p("live").display()));
    assert_eq!(s.rebuild("test", Some(&s.p("state"))).status.code(), Some(0));
}

#[test]
fn staged_sg_12() {
    let s = Stage::new(Some(b"live\n"));
    for vault in ["live", "test"] {
        assert_eq!(s.rebuild(vault, Some(&s.p("state"))).status.code(), Some(1), "{vault}");
    }
}

#[test]
fn staged_sg_13() {
    // 17 §1: every line of the marker is a denied path, the last one too when the file does not end with a line break
    let d = tempfile::tempdir().unwrap();
    let r = d.path().canonicalize().unwrap();
    fs::create_dir_all(r.join("repo/dev")).unwrap();
    fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/staged-test.sh"), r.join("repo/dev/staged-test.sh")).unwrap();
    fs::write(r.join("repo/.enigma-staged"), "# comment\n/first/path\n\n/last/path").unwrap();
    // stand-ins: the sandbox program prints the profile it was given, and the clock is outside the night window
    write_file(&r, "stubs/sandbox-exec", "#!/bin/bash\nprintf '%s\\n' \"$2\"\n");
    write_file(&r, "stubs/date", "#!/bin/bash\n[ \"${1:-}\" = +%H%M ] && { echo 1200; exit 0; }\nexec /bin/date \"$@\"\n");
    for s in ["stubs/sandbox-exec", "stubs/date"] {
        make_executable(&r.join(s));
    }
    let path = format!("{}:{}", r.join("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let o = Command::new("bash").arg(r.join("repo/dev/staged-test.sh")).arg("true").env("PATH", path).output().unwrap();
    assert!(o.status.success(), "{}", err(&o));
    let profile = String::from_utf8_lossy(&o.stdout).into_owned();
    for p in ["/first/path", "/last/path"] {
        assert!(profile.contains(&format!("(deny file-write* (subpath \"{p}\"))")), "{p} is not denied: {profile}");
    }
    assert_eq!(profile.matches("(deny file-write*").count(), 2, "{profile}");
}

#[test]
fn staged_sg_14() {
    // 01 §10: the night program too refuses before it writes a stamp, a log line, a lock or a snapshot
    let s = stage_refusing(&["live", "live-state"]);
    fs::copy(env!("CARGO_BIN_EXE_enigma-night"), s.p("stage/bin/enigma-night")).unwrap();
    fs::create_dir_all(s.p("live-state")).unwrap();
    let night = |words: &[&str]| s.run_bin("enigma-night", words, None, &[]);
    let p = |rel: &str| s.p(rel).to_string_lossy().into_owned();
    let (live, live_state, inside, test, state, snaps, lock) = (p("live"), p("live-state"), p("live-state/x"), p("test"), p("state"), p("snaps"), p("lock"));
    for start in [vec!["run", "--lock", &lock], vec!["snapshot", "take"]] {
        let mut asked = vec![
            [start.clone(), vec![&live, "--state-dir", &state, "--root", &snaps]].concat(),
            [start.clone(), vec![&test, "--state-dir", &live_state, "--root", &snaps]].concat(),
            [start.clone(), vec![&test, "--state-dir", &state, "--root", &inside]].concat(),
        ];
        if start[0] == "run" {
            asked.push([start.clone(), vec![&test, "--state-dir", &state, "--root", &snaps, "--home", &inside]].concat());
        }
        for words in asked {
            let o = night(&words);
            assert_eq!(o.status.code(), Some(2), "{words:?}: {}", err(&o));
            assert!(err(&o).contains("staged build refuses live path: "), "{words:?}: {}", err(&o));
        }
    }
    let o = night(&["snapshot", "restore", &live, "latest", "vault", "Note.md", "--state-dir", &state, "--root", &snaps, "--apply"]);
    assert!(o.status.code() == Some(2) && err(&o).contains("staged build refuses live path: "), "{}", err(&o));
    assert_eq!(fs::read_dir(s.p("live")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(s.p("live-state")).unwrap().count(), 0);
    assert!(!s.p("lock").exists() && !s.p("snaps").exists());
    let o = night(&["snapshot", "take", &test, "--state-dir", &state, "--root", &snaps]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
}

#[test]
fn staged_sg_21() {
    // 01 §10: the folder --to names is checked for every model, not only for the small one
    let s = stage_refusing(&["live"]);
    let fetch = |to: &str| s.run(&["fetch", "--check", "--to", s.p(to).to_str().unwrap(), "embed"], Some(&s.p("state")));
    let o = fetch("live/models");
    assert_eq!((o.status.code(), err(&o)), (Some(1), format!("{REFUSAL}{}\n", s.p("live/models").display())));
    assert!(o.stdout.is_empty() && !s.p("live/models").exists());
    let o = fetch("test/models");
    assert_eq!((o.status.code(), String::from_utf8_lossy(&o.stdout).as_ref()), (Some(1), "embed: missing\n"), "{}", err(&o));
}
