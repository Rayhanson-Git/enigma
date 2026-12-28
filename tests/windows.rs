#![cfg(windows)]
//! Windows-only behaviour, including what the POSIX-only test files (schedule, nightly) leave out.
mod common;
use common::*;
use enigma_mcp::faults::{self, Fault};
use std::process::{Command, Output, Stdio};

fn cli(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut c = Command::new(bin());
    for (k, _) in std::env::vars() {
        if k.starts_with("ENIGMA_") {
            c.env_remove(k);
        }
    }
    c.args(args).envs(env.iter().copied()).stdin(Stdio::null()).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn schedule_refuses_on_windows() {
    // 15 §9.2, WN-01: launchd jobs are macOS only, the night job is named; nothing is written or run
    let d = mini_vault();
    let home = tempfile::tempdir().unwrap();
    let vault = d.path().to_str().unwrap();
    for args in [vec!["schedule", "install", "--job", "librarian", vault], vec!["schedule", "uninstall", "--job", "librarian"]] {
        let o = cli(&args, &[("HOME", home.path().to_str().unwrap())]);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(text(&o.stderr).contains("on Windows, schedule the whole night: enigma-mcp schedule install --job night <vault>"), "{}", text(&o.stderr));
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0, "nothing written under HOME");
    }
}

#[test]
fn schedule_prints_the_night_tasks_np_44() {
    // 37 §4: on Windows the night job is two Task Scheduler tasks; print runs and writes nothing
    let d = mini_vault();
    let home = tempfile::tempdir().unwrap();
    let o = cli(&["schedule", "print", "--job", "night", d.path().to_str().unwrap(), "--", "--max-moves", "3"], &[("HOME", home.path().to_str().unwrap())]);
    let out = text(&o.stdout);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o.stderr));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    for (line, (task, verb, at)) in lines.iter().zip([("Enigma night", "run", "03:30"), ("Enigma morning check", "morning", "05:05")]) {
        assert!(line.starts_with("# would run: ") && line.contains("/Create") && line.contains(task) && line.contains(&format!("/ST {at}")), "{line}");
        // the command is one argument of schtasks, so the line shows its quotes escaped
        assert!(line.contains(&format!(r#"enigma-night.exe\" {verb} \""#)) && line.ends_with(" /F"), "{line}");
        assert!(!line.contains(r"\\?\"), "no verbatim prefix in a task's command: {line}");
    }
    assert!(lines[0].contains("--max-moves 3") && !lines[1].contains("--max-moves"), "{out}");
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0, "nothing written under HOME");
}

#[test]
fn search_finds_a_note_fr_06() {
    // 38 §3: the one-shot search, as the first run uses it
    let d = mini_vault();
    let home = tempfile::tempdir().unwrap();
    let o = cli(&["search", "--vault", d.path().to_str().unwrap(), "pipeline", "--limit", "3"], &[("HOME", home.path().to_str().unwrap())]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o.stderr));
    assert!(text(&o.stdout).contains("\"path\": \"Daily.md\""), "{}", text(&o.stdout));
}

#[test]
fn night_runs_on_windows_np_25() {
    // 37 §3: the night's lock, sweep, stamp and exit codes, with a batch file standing in for the installed program
    let d = tempfile::tempdir().unwrap();
    let p = |rel: &str| d.path().join(rel).to_str().unwrap().to_string();
    for dir in ["vault", "state", "home"] {
        std::fs::create_dir_all(d.path().join(dir)).unwrap();
    }
    std::fs::write(d.path().join("vault/Note.md"), "note one\n").unwrap();
    std::fs::write(d.path().join("state/manifest.json"), "{\"hashes\": {\"Note.md\": \"h1\"}, \"failures\": {}}\n").unwrap();
    std::fs::write(d.path().join("stub.out"), "Loading model\n{\n  \"steps\": {\n    \"index\": {\n      \"processed\": 5,\n      \"failed\": 0,\n      \"remaining\": 0\n    }\n  },\n  \"errors\": {},\n  \"applied\": true\n}\n").unwrap();
    // it answers the settings check with nothing, then prints the sweep's result; stub.fail makes the sweep fail
    std::fs::write(d.path().join("stub.cmd"), "@echo off\r\nif \"%~1\"==\"switch\" exit /b 0\r\ntype \"%~dp0stub.out\"\r\nif exist \"%~dp0stub.fail\" exit /b 1\r\nexit /b 0\r\n").unwrap();
    let (vault, lock, snaps, home) = (p("vault"), p("lock"), p("snaps"), p("home"));
    let steps = ["--lock", &lock, "--root", &snaps, "--snapshot-home", &home, "--no-stages", "--no-embed", "--no-hear"];
    let night = |verb: &str, vault: &str, extra: &[&str]| -> Option<i32> {
        let mut c = Command::new(env!("CARGO_BIN_EXE_enigma-night"));
        for (k, _) in std::env::vars() {
            if k.starts_with("ENIGMA_") {
                c.env_remove(k);
            }
        }
        c.args([verb, vault, "--state-dir", &p("state"), "--bin", &p("stub.cmd"), "--home", &p("night")]).args(extra);
        c.env("HOME", &home).env("ENIGMA_NIGHT_INDEX_RUNNING", "no").stdin(Stdio::null()).output().unwrap().status.code()
    };
    let log = || std::fs::read_to_string(d.path().join("night/nightly.log")).unwrap_or_default();
    // a snapshot's name has one-second resolution, so the nights are a second apart
    let pause = || std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(night("run", &p("gone"), &steps), Some(2), "{}", log());
    assert!(log().contains("cannot read vault"), "{}", log());
    assert_eq!(night("run", &vault, &steps), Some(0), "{}", log());
    assert!(log().contains("librarian-nightly done rc=0 processed=5 failed=0 outage=false"), "{}", log());
    assert!(!d.path().join("lock").exists() && d.path().join("night/night-finished.stamp").is_file());
    assert_eq!(std::fs::read_dir(d.path().join("snaps")).unwrap().count(), 1);
    assert_eq!(night("morning", &vault, &[]), Some(0), "{}", log());
    // a lock held by a process that is alive: this test
    pause();
    std::fs::create_dir(d.path().join("lock")).unwrap();
    std::fs::write(d.path().join("lock/pid"), format!("{}\n", std::process::id())).unwrap();
    assert_eq!(night("run", &vault, &steps), Some(3), "{}", log());
    assert!(log().contains("is running; skipped") && d.path().join("lock/pid").is_file(), "{}", log());
    std::fs::remove_dir_all(d.path().join("lock")).unwrap();
    pause();
    std::fs::write(d.path().join("stub.fail"), "").unwrap();
    assert_eq!(night("run", &vault, &steps), Some(1), "{}", log());
    assert!(log().contains("librarian-nightly done rc=1 "), "{}", log());
}

#[test]
fn vault_root_has_no_verbatim_prefix() {
    // 01 §3
    let d = mini_vault();
    let v = open(&d);
    assert!(!v.root.to_string_lossy().starts_with(r"\\?\"), "{}", v.root.display());
    assert!(v.root.is_dir());
}

#[test]
fn claude_folder_matches_in_any_case() {
    // 03 §3: on Windows both sides are lowercased before comparing
    let d = mini_vault();
    let v = open(&d);
    v.write("claude/Sessions/x.md", "x", false, false).unwrap();
    v.append("CLAUDE/Index.md", "y\n", false).unwrap();
    assert!(read(&d, "Claude/Index.md").ends_with("y\n"));
    assert!(v.write("ClaudeFake/x.md", "x", false, false).unwrap_err().msg.contains("outside Claude/"));
    assert!(v.write("Daily.md", "x", true, false).unwrap_err().msg.contains("outside Claude/"));
    assert!(v.read("../outside.md").unwrap_err().msg.contains("escapes the vault"));
}

#[test]
fn notes_match_md_in_any_case_and_sort_lowercased() {
    // 00 §2 and §3.3
    let d = vault_with(&[("Zeta.MD", "# Zeta\n"), ("alpha.md", "# Alpha\n"), ("Beta.md", "# Beta\n"), ("notes.txt", "no\n")]);
    let rels: Vec<String> = enigma_mcp::search::walk(&open(&d), None).unwrap().into_iter().map(|(_, r)| r).collect();
    assert_eq!(rels, ["alpha.md", "Beta.md", "Zeta.MD"]);
}

#[test]
fn a_sharing_violation_is_a_lock_error() {
    // 03 §5.1: retried, then the append goes through
    faults::reset();
    let d = mini_vault();
    faults::arm("append_open", Fault::Os(32), 2);
    open(&d).append("Claude/Index.md", "z\n", false).unwrap();
    assert_eq!(faults::calls("append_open"), 3);
    assert!(read(&d, "Claude/Index.md").ends_with("z\n"));
}

#[test]
fn owner_name_lookup_is_safe() {
    // the account may have no display name; the call must simply answer
    if let Some(name) = enigma_mcp::conventions::system_owner() {
        assert!(!name.trim().is_empty());
    }
}

#[test]
fn nightly_runner_indexes_through_a_cmd_extractor() {
    // 15 §9 on Windows: the lock, the process list, PATHEXT lookup and a .cmd extractor, end to end
    let root = tempfile::tempdir().unwrap();
    let p = |rel: &str| root.path().join(rel);
    for dir in ["home", "tmp", "state", "bin", "vault"] {
        std::fs::create_dir_all(p(dir)).unwrap();
    }
    write_file(&p("vault"), "Note.md", "# Note\n\nOne note to index.\n");
    stub_program(&p("bin"), "claude", "", "[Console]::In.ReadToEnd() | Out-Null\n'{\"entities\": [], \"relations\": []}'\n");
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let cache = var("HF_HUB_CACHE")
        .or_else(|| var("HF_HOME").map(|h| format!("{h}\\hub")))
        .unwrap_or_else(|| format!("{}\\.cache\\huggingface\\hub", var("HOME").or_else(|| var("USERPROFILE")).unwrap_or_default()));
    let o = cli(
        &["index-nightly", p("vault").to_str().unwrap(), p("state").to_str().unwrap()],
        &[("HOME", p("home").to_str().unwrap()), ("TMPDIR", p("tmp").to_str().unwrap()), ("HF_HUB_CACHE", &cache), ("PATH", &sandbox_path(&p("bin")))],
    );
    let out = text(&o.stdout);
    assert_eq!(o.status.code(), Some(0), "{out}\n{}", text(&o.stderr));
    assert!(out.contains("\"remaining\": 0") && out.contains("index-nightly done"), "{out}");
    assert!(!p("tmp/enigma-index.lock").exists(), "the lock is removed");
}

#[test]
fn search_cache_keeps_nothing_on_windows() {
    // 04 §9 rule 3: a file is known here by its modified time and size only, and a rewrite can leave both the same
    let d = vault_with(&[("A.md", "# A\n\nzebra one and more\n")]);
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), r#"{"search_cache": "on"}"#).unwrap();
    let (v, a) = (open(&d), d.path().join("A.md"));
    let ask = || {
        enigma_mcp::guards::refresh(st.path());
        serde_json::to_string(&enigma_mcp::search::hybrid(&v, st.path(), &FnEmb(keyword_vec), "zebra", None, None, 20).unwrap()).unwrap()
    };
    // left alone for long enough to be kept where notes are kept: a note just written is kept on no system
    std::thread::sleep(enigma_mcp::note_cache::SETTLED + std::time::Duration::from_millis(100));
    assert!(ask().contains("zebra one and more"));
    assert_eq!(enigma_mcp::note_cache::size(), (0, 0, 0, 0), "the switch keeps nothing");
    let before = std::fs::metadata(&a).unwrap().modified().unwrap();
    std::fs::write(&a, "# A\n\nzebra six and more\n").unwrap();
    std::fs::File::options().write(true).open(&a).unwrap().set_modified(before).unwrap();
    assert!(ask().contains("zebra six and more"), "the same length and the old modified time");
}

#[test]
fn seal_under_a_non_ascii_path() {
    // 24 §1 on Windows: a sealed call works when the program and the state folder stand under a name outside ASCII,
    // as a home folder named after its owner often does (WN-03)
    use enigma_mcp::extractor::{Cli, Extract};
    let root = tempfile::tempdir().unwrap();
    let (dir, state) = (root.path().join("Zoë Müller").join("outils é"), root.path().join("Zoë Müller").join("état"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let claude = dir.join("claude.cmd");
    let reply = r#"@echo {"type":"result","is_error":false,"result":"{\"entities\": [{\"name\": \"Thing\", \"type\": \"topic\"}], \"relations\": []}"}"#;
    std::fs::write(&claude, format!("{reply}\r\n")).unwrap();
    std::fs::write(state.join("switches.json"), serde_json::json!({"seal": "on", "claude_bin": claude}).to_string()).unwrap();
    let x = Cli::extraction(Some("claude"), Some(&state)).unwrap().extract("A.md", "# A").unwrap();
    assert_eq!(x.entities.len(), 1);
}

#[test]
fn seal_sl_13_windows() {
    // 24 §1 rule 4 on Windows: what a program needs to start, PATH joined with ';', and nothing else of the parent's
    use enigma_mcp::extractor::{Cli, Extract};
    let (dir, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let claude = dir.path().join("claude.cmd");
    let reply = r#"@echo {"type":"result","is_error":false,"result":"{\"entities\": [], \"relations\": []}"}"#;
    std::fs::write(&claude, format!("@set > \"%~dp0env.txt\"\r\n{reply}\r\n")).unwrap();
    std::fs::write(state.path().join("switches.json"), serde_json::json!({"seal": "on", "claude_bin": claude}).to_string()).unwrap();
    let x = Cli::extraction(Some("claude"), Some(state.path())).unwrap().extract("A.md", "# A").unwrap();
    assert!(x.entities.is_empty());
    let env = std::fs::read_to_string(dir.path().join("env.txt")).unwrap();
    let var = |name: &str| env.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()));
    let root = std::env::var("SystemRoot").unwrap();
    assert_eq!(var("SystemRoot").as_deref(), Some(root.as_str()), "{env}");
    let root = std::path::PathBuf::from(root);
    let path = std::env::join_paths([dir.path().to_path_buf(), root.join("System32"), root]).unwrap();
    assert_eq!(var("PATH"), Some(path.to_string_lossy().into_owned()), "{env}");
    assert_eq!(var("ENIGMA_CHILD").as_deref(), Some("1"), "{env}");
    assert!(std::env::var("OS").is_ok() && var("OS").is_none(), "a variable of the parent's that is not kept: {env}");
}

#[test]
fn night_lock_of_another_program_np_53() {
    // 37 §3: the temporary folder outlives a restart, and Windows gives a dead night's pid to another program
    let d = mini_vault();
    let own = tempfile::tempdir().unwrap();
    let p = |rel: &str| own.path().join(rel).to_string_lossy().into_owned();
    let night = || {
        Command::new(env!("CARGO_BIN_EXE_enigma-night"))
            .arg("run")
            .arg(d.path())
            .args(["--state-dir", &p("state"), "--home", &p("night"), "--root", &p("snaps"), "--snapshot-home", &p("home"), "--lock", &p("lock"), "--bin", &p("none.exe")])
            .args(["--no-stages", "--no-embed", "--no-hear"])
            .stdin(Stdio::null())
            .output()
            .unwrap()
            .status
            .code()
    };
    std::fs::create_dir_all(p("lock")).unwrap();
    std::fs::write(p("lock/pid"), std::process::id().to_string()).unwrap(); // this test runs, and is older than the file
    assert_eq!(night(), Some(3), "a night at work is not disturbed");
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    std::fs::File::options().write(true).open(p("lock/pid")).unwrap().set_modified(long_ago).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1)); // a snapshot's name has the second in it
    assert_ne!(night(), Some(3), "a dead night's lock is taken");
}

#[test]
fn transcripts_tr_58() {
    // 36 §1.1: on Windows a chat may end in .MD; its transcript note leads back to it
    let chats = ["Chats/A.MD", "Chats/B.md", "Chats/B.md.md", "Chats/B.MD.md", "Chats/B.md.MD"];
    let notes = chats.map(enigma_mcp::transcripts::path_of);
    assert_eq!(notes.each_ref().map(|note| enigma_mcp::transcripts::chat_of(note)), chats.map(|chat| Some(chat.to_string())));
    assert!(notes.iter().all(|note| enigma_mcp::transcripts::is_note(note)), "{notes:?}");
}
