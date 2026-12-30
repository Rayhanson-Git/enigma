//! acceptance/cutover.yaml
#![cfg(target_os = "macos")]
mod common;
use common::{bin, make_executable, mini_vault, write_file};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("dev/cutover").join(name)
}

fn hook(state: &Path, vault: &Path, canary: bool) -> String {
    std::fs::write(state.join("switches.json"), json!({"canary": if canary { "on" } else { "off" }}).to_string()).unwrap();
    let mut c = Command::new(bin());
    c.args(["hook", "session-start"]).env("ENIGMA_VAULT_PATH", vault).env("ENIGMA_STATE_DIR", state).env("CLAUDE_CODE_ENTRYPOINT", "cli").env("SECRET_TOKEN", "abc123");
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(br#"{"cwd": "/w/Lighthouse", "source": "startup"}"#).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn cutover_co_01() {
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let off = hook(st.path(), d.path(), false);
    assert_eq!(hook(st.path(), d.path(), true), off);
    let files: Vec<_> = std::fs::read_dir(st.path().join("canary")).unwrap().flatten().collect();
    assert_eq!(files.len(), 1);
    let text = std::fs::read_to_string(files[0].path()).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["values"]["CLAUDE_CODE_ENTRYPOINT"], "cli");
    assert_eq!(v["source"], "startup");
    assert!(v["names"].as_array().unwrap().contains(&json!("SECRET_TOKEN")));
    assert!(!text.contains("abc123"));
    assert!(v["gate"].is_string());
}

struct Tree {
    root: tempfile::TempDir,
}

impl Tree {
    fn new() -> Tree {
        let root = tempfile::tempdir().unwrap();
        let r = root.path().canonicalize().unwrap();
        // the old build: its running server shows the binary's path first, the way a real binary does
        write_file(&r, "install/enigma-mcp", "#!/bin/bash\nexec -a \"$0\" /bin/sleep \"$@\"\n");
        make_executable(&r.join("install/enigma-mcp"));
        write_file(&r, "new/enigma-mcp", "#!/bin/bash\n[ \"$1\" = --version ] && echo \"enigma-mcp new\" && exit 0\nexec sleep 600\n");
        make_executable(&r.join("new/enigma-mcp"));
        write_file(&r, "state/manifest.json", "{\"hashes\": {}}");
        write_file(&r, "state/graph.db", "graph bytes");
        write_file(&r, "vault/Claude/Graph/Topics/T.md", "# T\n");
        write_file(&r, "harness/settings.json", "{\"a\": 1}");
        let conf = format!(
            "INSTALL_DIR={r}/install\nNEW_MCP={r}/new/enigma-mcp\nSTATE_DIR={r}/state\nVAULT={r}/vault\nBACKUP_ROOT={r}/backups\nHARNESS_FILES=({r}/harness/settings.json)\n",
            r = r.display()
        );
        write_file(&r, "cutover.conf", &conf);
        Tree { root }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.root.path().canonicalize().unwrap().join(rel)
    }
    fn run(&self, name: &str, arg: &Path, env: &[(&str, &str)]) -> (i32, String) {
        let mut c = Command::new(script(name));
        c.arg(arg).env_remove("CLAUDECODE");
        for (k, v) in env {
            c.env(k, v);
        }
        let o = c.output().unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    }
    fn read(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.p(rel)).unwrap()
    }
    fn backup(&self) -> PathBuf {
        let mut b: Vec<PathBuf> = std::fs::read_dir(self.p("backups")).unwrap().flatten().map(|e| e.path()).collect();
        b.sort();
        b.pop().unwrap()
    }
}

#[test]
fn cutover_co_02() {
    let t = Tree::new();
    let before = t.read("install/enigma-mcp");
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[("CLAUDECODE", "1")]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(t.read("install/enigma-mcp"), before);
    assert!(!t.p("backups").exists());
}

#[test]
fn cutover_co_03_to_05() {
    let t = Tree::new();
    let old = [t.read("install/enigma-mcp"), t.read("state/manifest.json"), t.read("state/graph.db"), t.read("vault/Claude/Graph/Topics/T.md"), t.read("harness/settings.json")];
    // an old-build server that is running before the swap
    let mut server = Command::new(t.p("install/enigma-mcp")).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    assert_eq!(code, 1, "the stale gate must hold while the old server runs: {out}");
    assert!(out.contains("old build still running"), "{out}");
    assert_eq!(t.read("install/enigma-mcp"), t.read("new/enigma-mcp"));
    let b = t.backup();
    for f in ["bin/enigma-mcp", "state/manifest.json", "state/graph.db", "vault/Claude/Graph/Topics/T.md", "harness/1-settings.json"] {
        assert!(b.join(f).is_file(), "{f}");
    }
    assert!(Command::new("shasum").args(["-a", "256", "-c", "--quiet", "SHA256SUMS"]).current_dir(&b).status().unwrap().success());
    server.kill().unwrap();
    server.wait().unwrap();
    let (code, out) = t.run("stale-check.sh", &t.p("cutover.conf"), &[]);
    assert_eq!(code, 0, "{out}");
    // the cutover's world changes, then the rollback
    write_file(&t.p(""), "state/manifest.json", "{\"hashes\": {\"x\": 1}}");
    write_file(&t.p(""), "state/graph.db", "changed");
    write_file(&t.p(""), "vault/Claude/Graph/Topics/T.md", "# T changed\n");
    write_file(&t.p(""), "vault/Claude/Graph/Topics/U.md", "# U\n");
    write_file(&t.p(""), "harness/settings.json", "{\"a\": 2}");
    let (code, out) = t.run("rollback.sh", &b, &[]);
    assert_eq!(code, 0, "{out}");
    let now = [t.read("install/enigma-mcp"), t.read("state/manifest.json"), t.read("state/graph.db"), t.read("vault/Claude/Graph/Topics/T.md"), t.read("harness/settings.json")];
    assert_eq!(now, old);
    assert!(t.p("vault/Claude/Graph/Topics/U.md").is_file(), "nothing is deleted");
    let kept: Vec<PathBuf> = std::fs::read_dir(&b).unwrap().flatten().map(|e| e.path()).filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("replaced-")).collect();
    assert_eq!(std::fs::read_to_string(kept[0].join("vault/Claude/Graph/Topics/T.md")).unwrap(), "# T changed\n", "the replaced version is kept");
}

#[test]
fn cutover_co_06_07() {
    let t = Tree::new();
    let mut server = Command::new(t.p("install/enigma-mcp")).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    // a day-first locale: ps prints the start time as "Thu 19 Nov ..."
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[("LC_ALL", "en_GB.UTF-8")]);
    assert_eq!(code, 1, "the stale gate must hold in any locale: {out}");
    assert!(out.contains("old build still running") && !out.contains("start time unreadable"), "{out}");
    // a start time that cannot be read counts as old
    write_file(&t.p(""), "stubs/date", "#!/bin/bash\nexit 1\n");
    make_executable(&t.p("stubs/date"));
    let path = format!("{}:{}", t.p("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let (code, out) = t.run("stale-check.sh", &t.p("cutover.conf"), &[("PATH", &path)]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("start time unreadable"), "{out}");
    server.kill().unwrap();
    server.wait().unwrap();
    let (code, out) = t.run("stale-check.sh", &t.p("cutover.conf"), &[("PATH", &path)]);
    assert_eq!(code, 0, "{out}");
}

/// CO-08/09: an installed enigma-night and night folder, their new versions, and the settings that name them.
fn night_tree(t: &Tree) -> String {
    let r = t.p("install").parent().unwrap().to_path_buf();
    write_file(&r, "install/enigma-night", "#!/bin/bash\necho enigma-night old\n");
    make_executable(&r.join("install/enigma-night"));
    write_file(&r, "new/enigma-night", "#!/bin/bash\n[ \"$1\" = --version ] && echo \"enigma-night new\" && exit 0\nexit 1\n");
    make_executable(&r.join("new/enigma-night"));
    write_file(&r, "night/librarian-nightly.sh", "old nightly");
    make_executable(&r.join("night/librarian-nightly.sh"));
    write_file(&r, "night/lib.sh", "old lib");
    write_file(&r, "night/night.conf", "STAGES_NIGHT=off\n");
    for (name, body) in [("librarian-nightly.sh", "new nightly"), ("lib.sh", "new lib"), ("snapshot.sh", "new snapshot"), ("night.conf", "STAGES_NIGHT=on\n")] {
        write_file(&r, &format!("newnight/{name}"), body);
    }
    make_executable(&r.join("newnight/librarian-nightly.sh"));
    make_executable(&r.join("newnight/snapshot.sh"));
    format!("NEW_NIGHT={r}/new/enigma-night\nNIGHT_DIR={r}/night\nNEW_NIGHT_SCRIPTS={r}/newnight\n", r = r.display())
}

fn conf_with(t: &Tree, extra: &str) -> PathBuf {
    let conf = String::from_utf8(t.read("cutover.conf")).unwrap() + extra;
    std::fs::write(t.p("night-cutover.conf"), conf).unwrap();
    t.p("night-cutover.conf")
}

#[test]
fn cutover_co_08() {
    use std::os::unix::fs::PermissionsExt;
    let t = Tree::new();
    let conf = conf_with(&t, &night_tree(&t));
    let mode = |rel: &str| std::fs::metadata(t.p(rel)).unwrap().permissions().mode() & 0o777;
    let old_night = t.read("install/enigma-night");
    let (code, out) = t.run("cutover.sh", &conf, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(t.read("install/enigma-night"), t.read("new/enigma-night"));
    assert_eq!(mode("install/enigma-night"), 0o755);
    for s in ["librarian-nightly.sh", "lib.sh", "snapshot.sh"] {
        assert_eq!(t.read(&format!("night/{s}")), t.read(&format!("newnight/{s}")), "{s}");
        assert_eq!(mode(&format!("night/{s}")), mode(&format!("newnight/{s}")), "{s} keeps its mode");
    }
    assert_eq!(t.read("night/night.conf"), b"STAGES_NIGHT=off\n", "night.conf is the owner's: STAGES_NIGHT stays off");
    assert!(out.contains("a step it does not name runs (EMBED_NIGHT and STAGES_NIGHT are on by default)"), "{out}");
    assert!(out.contains("a setting it does not hold takes its mode's default"), "{out}");
    let left: Vec<String> = std::fs::read_dir(t.p("night")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with('.')).collect();
    assert!(left.is_empty(), "no half-copied script is left: {left:?}");
    let b = t.backup();
    assert_eq!(std::fs::read(b.join("bin/enigma-night")).unwrap(), old_night);
    assert_eq!(std::fs::read(b.join("night/librarian-nightly.sh")).unwrap(), b"old nightly");
    assert_eq!(std::fs::read(b.join("night/lib.sh")).unwrap(), b"old lib");
    assert!(!b.join("night/night.conf").exists() && !b.join("night/snapshot.sh").exists(), "only the replaced scripts are kept");
    let (code, out) = t.run("rollback.sh", &b, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(t.read("install/enigma-night"), old_night);
    assert_eq!(mode("install/enigma-night"), 0o755);
    assert_eq!(t.read("night/librarian-nightly.sh"), b"old nightly");
    assert_eq!(mode("night/librarian-nightly.sh"), 0o755);
    assert_eq!(t.read("night/lib.sh"), b"old lib");
    assert!(t.p("night/snapshot.sh").is_file(), "nothing is deleted");
    assert_eq!(t.read("night/night.conf"), b"STAGES_NIGHT=off\n");
}

#[test]
fn cutover_co_09() {
    let t = Tree::new();
    let settings = night_tree(&t);
    let before = [t.read("install/enigma-mcp"), t.read("install/enigma-night"), t.read("night/librarian-nightly.sh")];
    let unchanged = |t: &Tree| {
        assert_eq!([t.read("install/enigma-mcp"), t.read("install/enigma-night"), t.read("night/librarian-nightly.sh")], before);
        assert!(!t.p("backups").exists());
    };
    // a new enigma-night that cannot say its version
    std::fs::write(t.p("broken-night"), "#!/bin/bash\nexit 1\n").unwrap();
    make_executable(&t.p("broken-night"));
    let conf = conf_with(&t, &format!("{settings}NEW_NIGHT={}\n", t.p("broken-night").display()));
    let (code, out) = t.run("cutover.sh", &conf, &[]);
    assert_eq!(code, 2, "{out}");
    unchanged(&t);
    // a night folder without the new scripts
    let conf = conf_with(&t, &format!("NIGHT_DIR={}\n", t.p("night").display()));
    let (code, out) = t.run("cutover.sh", &conf, &[]);
    assert_eq!(code, 2, "{out}");
    unchanged(&t);
}

#[test]
fn cutover_co_10() {
    // 26 §3: a process list that cannot be read never passes the gate
    let t = Tree::new();
    let mut server = Command::new(t.p("install/enigma-mcp")).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    // the swap came after the server's start, so it is an old-build server
    let swapped = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 1;
    write_file(&t.p("backups"), "20260101-000000/SWAPPED_AT", &format!("{swapped}\n"));
    write_file(&t.p("stubs"), "ps", "#!/bin/bash\nexit 1\n");
    make_executable(&t.p("stubs/ps"));
    let path = format!("{}:{}", t.p("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let (code, out) = t.run("stale-check.sh", &t.p("cutover.conf"), &[("PATH", &path)]);
    server.kill().unwrap();
    server.wait().unwrap();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("the process list could not be read") && !out.contains("no server of the old build is running"), "{out}");
}

#[test]
fn cutover_co_11() {
    // 26 §1 step 2: the switch file's last good copy is kept and comes back like the file itself
    let t = Tree::new();
    write_file(&t.p(""), "state/switches.json", "{\"pulse\": \"on\"}\n");
    write_file(&t.p(""), "state/switches.good.json", "{\"pulse\": \"on\", \"seal\": \"on\"}\n");
    let old = [t.read("state/switches.json"), t.read("state/switches.good.json")];
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    assert_eq!(code, 0, "{out}");
    let b = t.backup();
    assert!(b.join("state/switches.good.json").is_file(), "the good copy is in the backup");
    assert_eq!([std::fs::read(b.join("state/switches.json")).unwrap(), std::fs::read(b.join("state/switches.good.json")).unwrap()], old);
    assert!(Command::new("shasum").args(["-a", "256", "-c", "--quiet", "SHA256SUMS"]).current_dir(&b).status().unwrap().success());
    write_file(&t.p(""), "state/switches.json", "{\"pulse\": \"off\"}\n");
    write_file(&t.p(""), "state/switches.good.json", "{}\n");
    let (code, out) = t.run("rollback.sh", &b, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!([t.read("state/switches.json"), t.read("state/switches.good.json")], old);
}

#[test]
fn cutover_co_12() {
    // 26 §1: the cutover refuses while a night of this install runs, at any hour, and by nothing else of the clock
    let t = Tree::new();
    let before = t.read("install/enigma-mcp");
    std::fs::copy(t.p("install/enigma-mcp"), t.p("install/enigma-night")).unwrap();
    let mut night = Command::new(t.p("install/enigma-night")).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    night.kill().unwrap();
    night.wait().unwrap();
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("night is running"), "{out}");
    assert_eq!(t.read("install/enigma-mcp"), before);
    assert!(!t.p("backups").exists());
    // a process list that cannot be read is a refusal too: the cutover never swaps on what it cannot tell
    write_file(&t.p("stubs"), "ps", "#!/bin/bash\nexit 1\n");
    make_executable(&t.p("stubs/ps"));
    let path = format!("{}:{}", t.p("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[("PATH", &path)]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the process list could not be read"), "{out}");
    assert_eq!(t.read("install/enigma-mcp"), before);
    assert!(!t.p("backups").exists());
    // with no night running it goes through
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(t.read("install/enigma-mcp"), t.read("new/enigma-mcp"));
}

#[test]
fn cutover_co_13() {
    // 26 §1: a backup folder is made once; a second cutover in the same second refuses and never writes into it
    let t = Tree::new();
    let old = t.read("install/enigma-mcp");
    // a clock that stands still for the backup's name
    write_file(&t.p("stubs"), "date", "#!/bin/bash\n[ \"${1:-}\" = +%Y%m%d-%H%M%S ] && { echo 20260101-000000; exit 0; }\nexec /bin/date \"$@\"\n");
    make_executable(&t.p("stubs/date"));
    let path = format!("{}:{}", t.p("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[("PATH", &path)]);
    assert_eq!(code, 0, "{out}");
    let b = t.backup();
    assert_eq!(std::fs::read(b.join("bin/enigma-mcp")).unwrap(), old);
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[("PATH", &path)]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("already exists"), "{out}");
    assert_eq!(std::fs::read(b.join("bin/enigma-mcp")).unwrap(), old, "the first backup still holds the old build");
    assert!(Command::new("shasum").args(["-a", "256", "-c", "--quiet", "SHA256SUMS"]).current_dir(&b).status().unwrap().success());
    assert_eq!(std::fs::read_dir(t.p("backups")).unwrap().count(), 1);
}

#[test]
fn cutover_co_14() {
    // 26 §3: the gate never passes on what it cannot tell. An install folder with a space in its name, and an old
    // server whose start falls in the swap's own second, are both still found.
    let t = Tree::new();
    std::fs::create_dir_all(t.p("in stall")).unwrap();
    std::fs::copy(t.p("install/enigma-mcp"), t.p("in stall/enigma-mcp")).unwrap();
    let conf = std::fs::read_to_string(t.p("cutover.conf")).unwrap().replace(&format!("INSTALL_DIR={}", t.p("install").display()), &format!("INSTALL_DIR=\"{}\"", t.p("in stall").display()));
    assert!(conf.contains("in stall"));
    write_file(&t.p(""), "spaced.conf", &conf);
    let mut server = Command::new(t.p("in stall/enigma-mcp")).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (code, out) = t.run("cutover.sh", &t.p("spaced.conf"), &[]);
    assert_eq!(code, 1, "an old server under a path with a space must hold the gate: {out}");
    assert!(out.contains("old build still running"), "{out}");
    // the same second: the swap's time is set to the very second the old server started in
    let lib = script("lib.sh");
    let o = Command::new("bash").args(["-c", ". \"$1\"; epoch_of_pid \"$2\"", "_", lib.to_str().unwrap(), &server.id().to_string()]).output().unwrap();
    let started = String::from_utf8_lossy(&o.stdout).trim().to_string();
    assert!(started.parse::<u64>().is_ok(), "{started:?}");
    std::fs::write(t.backup().join("SWAPPED_AT"), format!("{started}\n")).unwrap();
    let (code, out) = t.run("stale-check.sh", &t.p("spaced.conf"), &[]);
    assert_eq!(code, 1, "a start in the swap's own second counts as old: {out}");
    server.kill().unwrap();
    server.wait().unwrap();
    let (code, out) = t.run("stale-check.sh", &t.p("spaced.conf"), &[]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn cutover_co_15() {
    // 26 §1: the process list is matched against the install and night folders as text, so one written with a
    // slash at its end would hide a running server or night; it is refused before anything is looked at
    let t = Tree::new();
    let before = t.read("install/enigma-mcp");
    let plain = format!("INSTALL_DIR={}", t.p("install").display());
    let conf = std::fs::read_to_string(t.p("cutover.conf")).unwrap().replace(&plain, &format!("{plain}/"));
    assert!(conf.contains("/install/\n"));
    write_file(&t.p(""), "slashed.conf", &conf);
    let mut server = Command::new(t.p("install/enigma-mcp")).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    // the swap came after the server's start, so it is an old-build server
    let swapped = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 1;
    write_file(&t.p("backups"), "20260101-000000/SWAPPED_AT", &format!("{swapped}\n"));
    let gate = t.run("stale-check.sh", &t.p("slashed.conf"), &[]);
    let swap = t.run("cutover.sh", &t.p("slashed.conf"), &[]);
    server.kill().unwrap();
    server.wait().unwrap();
    for (code, out) in [gate, swap] {
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("INSTALL_DIR must not end with /") && !out.contains("no server of the old build is running"), "{out}");
    }
    assert_eq!(t.read("install/enigma-mcp"), before);
    assert_eq!(std::fs::read_dir(t.p("backups")).unwrap().count(), 1, "no backup was made");
    // the night folder is matched the same way
    let n = Tree::new();
    let before = n.read("install/enigma-mcp");
    let night = format!("NIGHT_DIR={}", n.p("night").display());
    let settings = night_tree(&n).replace(&format!("{night}\n"), &format!("{night}/\n"));
    assert!(settings.contains("/night/\n"));
    let (code, out) = n.run("cutover.sh", &conf_with(&n, &settings), &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("NIGHT_DIR must not end with /"), "{out}");
    assert_eq!(n.read("install/enigma-mcp"), before);
    assert!(!n.p("backups").exists());
}

#[test]
fn cutover_co_17() {
    // 26 §1: a `.` or `..` folder in the install or night folder is another spelling of the same place, and the
    // process list is matched as text: `install/.` would hide a server started as `install/enigma-mcp`
    for (dotted, shown) in [("/.", "/install/.\n"), ("/../install", "/install/../install\n")] {
        let t = Tree::new();
        let before = t.read("install/enigma-mcp");
        let plain = format!("INSTALL_DIR={}", t.p("install").display());
        let conf = std::fs::read_to_string(t.p("cutover.conf")).unwrap().replace(&plain, &format!("{plain}{dotted}"));
        assert!(conf.contains(shown));
        write_file(&t.p(""), "dotted.conf", &conf);
        let mut server = Command::new(t.p("install/enigma-mcp")).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let swapped = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 1;
        write_file(&t.p("backups"), "20260101-000000/SWAPPED_AT", &format!("{swapped}\n"));
        let gate = t.run("stale-check.sh", &t.p("dotted.conf"), &[]);
        let swap = t.run("cutover.sh", &t.p("dotted.conf"), &[]);
        server.kill().unwrap();
        server.wait().unwrap();
        for (code, out) in [gate, swap] {
            assert_eq!(code, 2, "{out}");
            assert!(out.contains("INSTALL_DIR must not hold a . or .. folder") && !out.contains("no server of the old build is running"), "{out}");
        }
        assert_eq!(t.read("install/enigma-mcp"), before);
        assert_eq!(std::fs::read_dir(t.p("backups")).unwrap().count(), 1, "no backup was made");
    }
    // the night folder is matched the same way; a folder whose name only begins with a dot is a plain spelling
    let n = Tree::new();
    let before = n.read("install/enigma-mcp");
    let night = format!("NIGHT_DIR={}", n.p("night").display());
    let settings = night_tree(&n).replace(&format!("{night}\n"), &format!("{night}/.\n"));
    assert!(settings.contains("/night/.\n"));
    let (code, out) = n.run("cutover.sh", &conf_with(&n, &settings), &[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("NIGHT_DIR must not hold a . or .. folder"), "{out}");
    assert_eq!(n.read("install/enigma-mcp"), before);
    assert!(!n.p("backups").exists());
}

#[test]
fn cutover_co_16() {
    // 26 §1: a backup folder that cannot be made is reported with mkdir's reason, not as a cutover in the same second
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("running as root, which writes past folder modes: CO-16 not run");
        return;
    }
    let t = Tree::new();
    let before = t.read("install/enigma-mcp");
    std::fs::create_dir(t.p("backups")).unwrap();
    std::fs::set_permissions(t.p("backups"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    std::fs::set_permissions(t.p("backups"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("could not be made (mkdir:") && !out.contains("already exists"), "{out}");
    assert_eq!(t.read("install/enigma-mcp"), before);
    assert_eq!(std::fs::read_dir(t.p("backups")).unwrap().count(), 0, "no backup was made");
}

#[test]
fn cutover_co_18() {
    // 26 §4: the program that comes back knows no transcript notes, so the rollback names the folder that holds them
    for held in [false, true] {
        let t = Tree::new();
        t.run("cutover.sh", &t.p("cutover.conf"), &[]);
        if held {
            write_file(&t.p(""), "vault/Claude/Transcripts/Chats/A (transcript).md", "---\ntype: transcript\n---\n\n");
        }
        let (code, out) = t.run("rollback.sh", &t.backup(), &[]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(out.contains("vault/Claude/Transcripts holds transcript notes"), held, "{out}");
        assert!(!held || (out.contains("sends them to the cloud agent") && t.p("vault/Claude/Transcripts/Chats/A (transcript).md").is_file()), "{out}");
    }
    // a vault that had no graph folder at the cutover; and a backup an older cutover.sh made, which names no vault
    for older in [false, true] {
        let t = Tree::new();
        if !older {
            std::fs::remove_dir_all(t.p("vault/Claude/Graph")).unwrap();
        }
        t.run("cutover.sh", &t.p("cutover.conf"), &[]);
        let b = t.backup();
        if older {
            let sums = std::fs::read_to_string(b.join("SHA256SUMS")).unwrap();
            std::fs::write(b.join("SHA256SUMS"), sums.lines().filter(|l| !l.ends_with(" ./VAULT_PATH")).map(|l| format!("{l}\n")).collect::<String>()).unwrap();
            let _ = std::fs::remove_file(b.join("VAULT_PATH"));
        }
        write_file(&t.p(""), "vault/Claude/Transcripts/Chats/A (transcript).md", "---\ntype: transcript\n---\n\n");
        let (code, out) = t.run("rollback.sh", &b, &[]);
        assert!(code == 0 && out.contains("vault/Claude/Transcripts holds transcript notes"), "{out}");
    }
    // a backup that names the vault in neither way: the word is general, and it is still said
    let t = Tree::new();
    std::fs::remove_dir_all(t.p("vault/Claude/Graph")).unwrap();
    t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    let b = t.backup();
    let sums = std::fs::read_to_string(b.join("SHA256SUMS")).unwrap();
    std::fs::write(b.join("SHA256SUMS"), sums.lines().filter(|l| !l.ends_with(" ./VAULT_PATH")).map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    std::fs::remove_file(b.join("VAULT_PATH")).unwrap();
    let (code, out) = t.run("rollback.sh", &b, &[]);
    assert!(code == 0 && out.contains("this backup does not name the vault") && out.contains("Claude/Transcripts"), "{out}");
}

#[test]
fn cutover_co_19() {
    // 26 §4: a night that runs would write its newer manifest over the restored one, so the rollback refuses beside it
    let t = Tree::new();
    let conf = conf_with(&t, &night_tree(&t));
    let sleeper = t.read("install/enigma-mcp");
    t.run("cutover.sh", &conf, &[]);
    let b = t.backup();
    write_file(&t.p(""), "state/manifest.json", "newer");
    // as this install's night program, and as the night script alone (between two of its steps)
    for night in ["install/enigma-night", "night/librarian-nightly.sh"] {
        std::fs::write(t.p(night), &sleeper).unwrap();
        make_executable(&t.p(night));
        let mut running = Command::new(t.p(night)).arg("600").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let (code, out) = t.run("rollback.sh", &b, &[]);
        running.kill().unwrap();
        running.wait().unwrap();
        assert_eq!(code, 2, "{night}: {out}");
        assert!(out.contains("night is running") && out.contains("nothing was changed"), "{out}");
        assert_eq!(t.read("state/manifest.json"), b"newer");
    }
    write_file(&t.p("stubs"), "ps", "#!/bin/bash\nexit 1\n");
    make_executable(&t.p("stubs/ps"));
    let path = format!("{}:{}", t.p("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let (code, out) = t.run("rollback.sh", &b, &[("PATH", &path)]);
    assert!(code == 2 && out.contains("the process list could not be read"), "{out}");
    assert_eq!(t.read("state/manifest.json"), b"newer");
    // with no night it goes through, and says where the replaced files are and that notes are read again
    let (code, out) = t.run("rollback.sh", &b, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(t.read("state/manifest.json"), b"{\"hashes\": {}}");
    assert!(out.contains(&format!("{}/replaced-", b.display())) && out.contains("are read again"), "{out}");
}

/// CO-20, CO-22: a tree with settings after a cutover; `None` leaves a file out.
fn settled(before: [Option<&str>; 2], now: [Option<&str>; 2]) -> (Tree, PathBuf) {
    let t = Tree::new();
    let put = |texts: [Option<&str>; 2]| {
        for (f, text) in SETTINGS.iter().zip(texts) {
            let _ = std::fs::remove_file(t.p(f));
            if let Some(text) = text {
                write_file(&t.p(""), f, text);
            }
        }
    };
    put(before);
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    assert_eq!(code, 0, "{out}");
    put(now);
    let b = t.backup();
    (t, b)
}

const SETTINGS: [&str; 2] = ["state/switches.json", "state/switches.good.json"];
const CLAUDE: &str = "{\n  \"zeta\": \"a/b é\",\n  \"extractor_lane\": \"claude\",\n  \"daily_calls\": \"60\"\n}\n";

#[test]
fn cutover_co_20() {
    // 26 §4: a no to cloud calls recorded since the cutover outlives the way back, and so does a file that may hold one.
    // The lane alone does not hold a 2.0 night: its focus and keys stages ask the day's cap only, so the cap is 0 too.
    use std::os::unix::fs::PermissionsExt;
    let no = "{\"extractor_lane\": \"none\"}\n";
    let held = CLAUDE.replace("\"claude\"", "\"none\"").replace("\"60\"", "\"0\"");
    let alone = "{\n  \"extractor_lane\": \"none\",\n  \"daily_calls\": \"0\"\n}\n";
    let was_no = CLAUDE.replace("claude", "none");
    let (c, bad) = (Some(CLAUDE), Some("{\"extractor_lane\": \"none\",}"));
    for (name, before, now, after) in [
        ("a no", [c, c], [Some(no), Some(no)], held.as_str()),
        ("a near miss", [c, c], [Some("{\"extractor_lane\": \" None\"}"), c], &held),
        ("damaged", [c, c], [bad, c], &held),
        ("the file is gone, its copy holds the no", [c, c], [None, Some(no)], &held),
        ("no settings at the cutover", [None, None], [Some(no), Some(no)], alone),
        ("no settings at the cutover, damaged since", [None, None], [bad, c], &held),
        ("a kept file that cannot be read", [Some("{bad"), c], [Some(no), Some(no)], &held),
        ("no readable settings at all", [None, None], [bad, None], alone),
        ("the no was there at the cutover, with a cap", [Some(&was_no), c], [Some(&was_no), c], &held),
        ("the file is gone and its copy cannot be read", [c, c], [None, bad], &held),
    ] {
        let (t, b) = settled(before, now);
        let (code, out) = t.run("rollback.sh", &b, &[]);
        assert_eq!(code, 0, "{name}: {out}");
        for f in SETTINGS {
            assert_eq!(String::from_utf8(t.read(f)).unwrap(), after, "{name}: {f}");
            assert_eq!(std::fs::metadata(t.p(f)).unwrap().permissions().mode() & 0o777, 0o600, "{name}: {f}");
        }
        assert!(out.contains("extractor_lane is none and daily_calls is 0"), "{name}: {out}");
        assert_eq!(out.contains("a 1.x program reads no settings file"), before[0].is_none(), "{name}: {out}");
        assert!(before[0].is_some() || out.find("CAREFUL") < out.find("extractor_lane is none and"), "the warning comes first: {out}");
        assert!(Command::new("shasum").args(["-a", "256", "-c", "--quiet", "SHA256SUMS"]).current_dir(&b).status().unwrap().success(), "the backup itself is not changed");
    }
    // a backup of an install that had no state yet: the settings are not found, so both lines are printed
    let t = Tree::new();
    std::fs::remove_dir_all(t.p("state")).unwrap();
    std::fs::create_dir(t.p("state")).unwrap();
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = t.run("rollback.sh", &t.backup(), &[]);
    assert!(code == 0 && out.contains("record it again") && out.contains("a 1.x program reads no settings file"), "{out}");
    // no no: the settings of the cutover, byte for byte
    let (t, b) = settled([c, c], [Some(&CLAUDE.replace("claude", "both")); 2]);
    let (code, out) = t.run("rollback.sh", &b, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("daily_calls is 0"), "{out}");
    for f in SETTINGS {
        assert_eq!(String::from_utf8(t.read(f)).unwrap(), CLAUDE, "{f}");
    }
}

#[test]
fn cutover_co_22() {
    // 26 §4: what cannot be looked at or put back stops the rollback before its first change
    use std::os::unix::fs::PermissionsExt;
    let (t, b) = settled([Some(CLAUDE); 2], [Some("{\"extractor_lane\": \"none\"}\n"); 2]);
    write_file(&t.p(""), "state/manifest.json", "newer");
    let refused = |env: &[(&str, &str)], why: &str| {
        let (code, out) = t.run("rollback.sh", &b, env);
        assert!(code == 2 && out.contains(why) && out.contains("nothing was changed"), "{out}");
        assert_eq!(t.read("install/enigma-mcp"), t.read("new/enigma-mcp"));
        assert_eq!(t.read("state/manifest.json"), b"newer");
    };
    write_file(&t.p("stubs"), "osascript", "#!/bin/bash\nexit 1\n");
    make_executable(&t.p("stubs/osascript"));
    let path = format!("{}:{}", t.p("stubs").display(), std::env::var("PATH").unwrap_or_default());
    refused(&[("PATH", &path)], "osascript failed");
    // the settings, and an entity note deep in the graph folder: unreadable, then a folder in its place
    for rel in ["state/switches.json", "vault/Claude/Graph/Topics/T.md"] {
        let file = t.p(rel);
        let text = std::fs::read(&file).unwrap();
        if unsafe { libc::geteuid() } != 0 {
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
            refused(&[], "is not a file that can be read");
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        refused(&[], "is not a file that can be read");
        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, text).unwrap();
    }
    // the folder an entity note goes into: a file in its place, then one nobody may enter
    let topics = t.p("vault/Claude/Graph/Topics");
    let aside = t.p("vault/aside");
    std::fs::rename(&topics, &aside).unwrap();
    std::fs::write(&topics, "a file").unwrap();
    refused(&[], "is not a folder that can be written to");
    std::fs::remove_file(&topics).unwrap();
    std::fs::rename(&aside, &topics).unwrap();
    if unsafe { libc::geteuid() } != 0 {
        std::fs::set_permissions(&topics, std::fs::Permissions::from_mode(0o000)).unwrap();
        refused(&[], "is not a folder that can be written to");
        std::fs::set_permissions(&topics, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // a good copy the cutover did not have, with a folder in its place now
    let (t, b) = settled([Some(CLAUDE), None], [Some("{\"extractor_lane\": \"none\"}\n"), None]);
    std::fs::create_dir(t.p("state/switches.good.json")).unwrap();
    let (code, out) = t.run("rollback.sh", &b, &[]);
    assert!(code == 2 && out.contains("is not a file that can be read"), "{out}");
    assert_eq!(t.read("install/enigma-mcp"), t.read("new/enigma-mcp"));
}

#[test]
fn cutover_co_21() {
    // 26 §1 step 2: a clone of a folder that stops half way leaves no second copy inside the first
    let t = Tree::new();
    write_file(&t.p("stubs"), "cp", "#!/bin/bash\nif [ \"$1\" = -cRp ] && [ -d \"$2\" ]; then mkdir -p \"$3\"; exit 1; fi\nexec /bin/cp \"$@\"\n");
    make_executable(&t.p("stubs/cp"));
    let path = format!("{}:{}", t.p("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let (code, out) = t.run("cutover.sh", &t.p("cutover.conf"), &[("PATH", &path)]);
    assert_eq!(code, 0, "{out}");
    let b = t.backup();
    assert!(b.join("vault/Claude/Graph/Topics/T.md").is_file());
    assert!(!b.join("vault/Claude/Graph/Graph").exists(), "a second copy stands inside the first");
}

#[test]
fn cutover_co_23() {
    // 26 §4: a vault that is no longer at its place may still hold the folder, so the word is general and still said
    let t = Tree::new();
    t.run("cutover.sh", &t.p("cutover.conf"), &[]);
    write_file(&t.p(""), "vault/Claude/Transcripts/Chats/A (transcript).md", "---\ntype: transcript\n---\n\n");
    std::fs::rename(t.p("vault"), t.p("moved")).unwrap();
    let (code, out) = t.run("rollback.sh", &t.backup(), &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("the vault is no longer at {}", t.p("vault").display())) && out.contains("sends them to the cloud agent"), "{out}");
}
