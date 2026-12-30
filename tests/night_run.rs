//! acceptance/night_program.yaml: the night run beside the script (NP-20 on). Unix only: the script is bash.
#![cfg(unix)]
mod common;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/dev/night");
const ENTRIES: [&str; 7] = [".claude/settings.json", ".codex/config.toml", ".codex/auth.json", ".claude/.credentials.json", "tokens/x.json", "dir", "missing.json"];

/// The sandbox of the scripts' self-test (dev/selftest.sh `fresh`): a vault, a state folder, a home, and stub programs.
struct Sandbox {
    d: TempDir,
    /// what the script reads from night.conf and the program gets as arguments
    stages: bool,
    embed: bool,
    night_bin: Option<String>,
    lock: PathBuf,
    /// the program's arguments for the hearing step, which the script does not have
    hear: Vec<&'static str>,
}

fn program(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Sandbox {
    fn new() -> Sandbox {
        let d = tempfile::tempdir().unwrap();
        let lock = d.path().join("lock");
        let s = Sandbox { d, stages: false, embed: false, night_bin: None, lock, hear: vec!["--no-hear"] };
        let n = s.n();
        for dir in ["vault/Folder", "state/caretaker.lock", "home/.claude", "home/.codex", "home/tokens", "home/dir"] {
            std::fs::create_dir_all(s.p(dir)).unwrap();
        }
        s.put("vault/Note.md", "note one\n");
        s.put("vault/Folder/In.md", "inner\n");
        s.put("state/manifest.json", "{\"hashes\": {\"Note.md\": \"h1\"}, \"failures\": {}}\n");
        for f in [".claude/settings.json", ".codex/config.toml", ".codex/auth.json", ".claude/.credentials.json", "tokens/x.json"] {
            s.put(&format!("home/{f}"), f);
        }
        s.result("5", "0", "{}");
        s.put("stub.rc", "0\n");
        // the installed binary's stand-in: it answers the settings check, then the sweep
        program(&s.p("stub"), &format!("#!/bin/bash\nif [ \"$1\" = switch ]; then\n  {{ echo \"$*\"; [ ! -e \"{n}/stub.calls\" ] || echo \"after the sweep\"; }} >>\"{n}/stub.switch\"\n  [ ! -e \"{n}/stub.settings\" ] || {{ cat \"{n}/stub.settings\"; exit \"$(cat \"{n}/stub.settings.rc\")\"; }}\n  echo \"error: unexpected argument '--restore' found\" >&2\n  exit 2\nfi\necho called >>\"{n}/stub.calls\"\n[ ! -x \"{n}/stub.hook\" ] || \"{n}/stub.hook\"\ncat \"{n}/stub.out\"\nexit \"$(cat \"{n}/stub.rc\")\"\n"));
        program(&s.p("bump"), &format!("#!/bin/bash\npython3 -I - \"{n}/state/manifest.json\" \"$@\" <<'PY'\nimport json, os, sys\npath = sys.argv[1]\nmanifest = json.load(open(path))\nfor key in sys.argv[2:]:\n    record = manifest[\"failures\"].setdefault(key, {{\"error\": \"\", \"attempts\": 0}})\n    record[\"attempts\"] += 1\n    record[\"error\"] = os.environ.get(\"BUMP_ERROR\", \"boom\")\njson.dump(manifest, open(path, \"w\"))\nPY\n"));
        program(&s.p("alert"), &format!("#!/bin/bash\necho \"$1\" >>\"{n}/alerts\"\n"));
        s
    }
    fn n(&self) -> String {
        self.d.path().to_string_lossy().into_owned()
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.d.path().join(rel)
    }
    fn put(&self, rel: &str, text: &str) {
        std::fs::write(self.p(rel), text).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.p(rel)).unwrap_or_default()
    }
    /// What the stub prints: shaped like the real sweep output (noise, then indented JSON).
    fn result(&self, processed: &str, failed: &str, errors: &str) {
        self.put("stub.out", &format!("Loading model\n{{\n  \"steps\": {{\n    \"index\": {{\n      \"processed\": {processed},\n      \"failed\": {failed},\n      \"remaining\": 0\n    }}\n  }},\n  \"errors\": {errors},\n  \"applied\": true\n}}\n"));
    }
    /// The sweep raises these notes' tries, with an error that names no kind, or with `fault`.
    fn hook(&self, notes: &str, fault: Option<&str>) {
        let n = self.n();
        program(&self.p("stub.hook"), &format!("#!/bin/bash\n{}\"{n}/bump\" {notes}\n", fault.map_or(String::new(), |f| format!("BUMP_ERROR=\"{f}\" "))));
    }
    /// What the stub answers to `switch --restore`.
    fn settings(&self, rc: i32, lines: &[&str]) {
        self.put("stub.settings.rc", &format!("{rc}\n"));
        self.put("stub.settings", &lines.iter().map(|l| format!("{l}\n")).collect::<String>());
    }
    /// A night program's stand-in that logs its arguments and whether the sweep's stamp was written, and exits as told.
    fn night_stub(&mut self, stages: i32, embed: i32) {
        let n = self.n();
        program(&self.p("embed"), &format!("#!/bin/bash\necho \"$*\" >>\"{n}/embed.calls\"\n[ -e \"{n}/night/night-finished.stamp\" ] && echo stamped >>\"{n}/embed.calls\"\necho \"$1: stub output\"\n[ \"$1\" != embed ] || [ ! -e \"{n}/embed.sleep\" ] || sleep 2\ncase \"$1\" in stages) exit {stages} ;; embed) exit {embed} ;; transcribe) exit $(cat \"{n}/hear.rc\" 2>/dev/null || echo 0) ;; esac\nexit 0\n"));
        self.night_bin = Some(format!("{n}/embed"));
    }

    fn script(&self) -> i32 {
        let n = self.n();
        let mut conf = format!(
            "ENIGMA_BIN=\"{n}/stub\"\nENIGMA_VAULT_PATH=\"{n}/vault\"\nENIGMA_STATE_DIR=\"{n}/state\"\nNIGHT_HOME=\"{n}/night\"\nSNAPSHOT_ROOT=\"{n}/snaps\"\nSNAPSHOT_HOME=\"{n}/home\"\nSNAPSHOT_FILES=({})\nALERT_CMD=\"{n}/alert\"\nNIGHT_LOCK=\"{}\"\nindexer_running() {{ false; }}\nEMBED_NIGHT={}\nSTAGES_NIGHT={}\n",
            ENTRIES.join(" "),
            self.lock.display(),
            if self.embed { "on" } else { "off" },
            if self.stages { "on" } else { "off" }
        );
        if let Some(bin) = &self.night_bin {
            conf.push_str(&format!("ENIGMA_NIGHT_BIN=\"{bin}\"\n"));
        }
        self.put("night.conf", &conf);
        let o = Command::new("bash").arg(format!("{SCRIPTS}/librarian-nightly.sh")).env("ENIGMA_NIGHT_CONF", self.p("night.conf")).output().unwrap();
        o.status.code().unwrap_or(-1)
    }

    fn program(&self) -> i32 {
        let n = self.n();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_enigma-night"));
        cmd.args(["run", &format!("{n}/vault"), "--state-dir", &format!("{n}/state"), "--bin", &format!("{n}/stub"), "--home", &format!("{n}/night")]);
        cmd.arg("--lock").arg(&self.lock).args(["--root", &format!("{n}/snaps"), "--snapshot-home", &format!("{n}/home"), "--alert", &format!("{n}/alert")]);
        cmd.args(ENTRIES.iter().flat_map(|e| ["--file", e]));
        if !self.embed {
            cmd.arg("--no-embed");
        }
        if !self.stages {
            cmd.arg("--no-stages");
        }
        cmd.args(&self.hear);
        cmd.env("ENIGMA_NIGHT_INDEX_RUNNING", "no").env_remove("ENIGMA_NIGHT_BIN").env_remove("ENIGMA_STATE_DIR").env_remove("ENIGMA_VAULT_PATH");
        if let Some(bin) = &self.night_bin {
            cmd.env("ENIGMA_NIGHT_BIN", bin);
        }
        cmd.output().unwrap().status.code().unwrap_or(-1)
    }

    /// Everything a night leaves behind that the two must agree on.
    fn left(&self) -> Vec<(String, String)> {
        let n = self.n();
        // a case that rewrites the start stamp during the night keeps the run's own start in started.seen
        let started: i64 = [self.read("started.seen"), self.read("night/night-started.stamp")].iter().find_map(|t| t.trim().parse().ok()).unwrap_or(0);
        // the night's own lines: without the clock, the sandbox's path and the snapshot's name
        let log: String = self
            .read("night/nightly.log")
            .lines()
            .filter_map(|l| l.strip_prefix('[').and_then(|l| l.split_once("] ")).map(|(_, text)| text.replace(&n, "N")))
            .map(|l| if l.starts_with("snapshot N/snaps/") { "snapshot SNAP".to_string() } else { l })
            .map(|l| l + "\n")
            .collect();
        let stamp = self.read("night/night-finished.stamp").split_once(", ").map_or(String::new(), |(_, rest)| rest.to_string());
        // a step's deadline is counted from this run's own start
        let calls: String = self
            .read("embed.calls")
            .lines()
            .map(|l| match l.rsplit_once("--deadline ") {
                Some((head, at)) => format!("{}--deadline start+{}\n", head.replace(&n, "N"), at.trim().parse::<i64>().unwrap_or(0) - started),
                None => l.replace(&n, "N") + "\n",
            })
            .collect();
        let lock = if self.p("lock").is_dir() { format!("held: {:?}", { let mut e: Vec<_> = std::fs::read_dir(self.p("lock")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect(); e.sort(); e }) } else { "free".into() };
        let manifest: String = serde_json::from_str::<serde_json::Value>(&self.read("state/manifest.json")).map_or("unreadable".into(), |m| m.to_string());
        let pre: String = serde_json::from_str::<serde_json::Value>(&self.read("night/failures.pre-run.json")).map_or("none".into(), |m| m.to_string());
        vec![
            ("log".into(), log),
            ("stamp".into(), stamp),
            ("history lines".into(), self.read("night/night-history.jsonl").lines().count().to_string()),
            ("alerts".into(), self.read("alerts")),
            ("lock".into(), lock),
            ("sweeps".into(), self.read("stub.calls")),
            ("settings checks".into(), self.read("stub.switch")),
            ("steps".into(), calls),
            ("manifest".into(), manifest),
            ("pre-run records".into(), pre),
            ("snapshots".into(), std::fs::read_dir(self.p("snaps")).map_or(0, |d| d.count()).to_string()),
        ]
    }
}

fn tools() -> bool {
    ["bash", "python3"].iter().all(|tool| Command::new(tool).arg("--version").output().is_ok())
}

/// The same night by the script and by the program: `nights` runs each, the same exit codes and the same things left.
fn beside(what: &str, nights: usize, prepare: impl Fn(&mut Sandbox)) -> Vec<i32> {
    let (mut ours, mut theirs) = (Sandbox::new(), Sandbox::new());
    prepare(&mut ours);
    prepare(&mut theirs);
    let (mut a, mut b) = (vec![], vec![]);
    for night in 0..nights {
        if night > 0 {
            // a snapshot's name has one-second resolution: two nights in one second would be refused
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
        a.push(ours.program());
        b.push(theirs.script());
    }
    assert_eq!(a, b, "{what}: exit codes (the program's, then the script's)");
    for ((name, mine), (_, script)) in ours.left().into_iter().zip(theirs.left()) {
        assert_eq!(mine, script, "{what}: {name} (the program's, then the script's)");
    }
    a
}

#[test]
fn night_run_np_20() {
    // the sweep and its outcome (NW-01, 02, 04 to 10)
    if !tools() {
        return;
    }
    assert_eq!(beside("a clean night", 1, |_| {}), [0]);
    assert_eq!(beside("the vault is gone", 1, |s| std::fs::rename(s.p("vault"), s.p("vault.gone")).unwrap()), [2]);
    assert_eq!(
        beside("an outage", 1, |s| {
            s.put("state/manifest.json", "{\"hashes\": {\"Note.md\": \"h1\"}, \"failures\": {\"a\": {\"error\": \"x\", \"attempts\": 2}}}\n");
            s.hook("a b c", None);
            s.result("0", "3", "{}");
        }),
        [4]
    );
    assert_eq!(
        beside("one note that always fails, three nights", 3, |s| {
            s.hook("planted", None);
            s.result("2", "1", "{}");
        }),
        [0, 0, 0]
    );
    assert_eq!(beside("the sweep reports an error", 1, |s| s.result("5", "0", "{\"index\": \"boom\"}")), [1]);
    assert_eq!(beside("the index step itself failed", 1, |s| s.put("stub.out", "{\n  \"steps\": {\n    \"index\": null\n  },\n  \"errors\": {\"index\": \"outage\"}\n}\n")), [1]);
    assert_eq!(beside("the binary exits 1", 1, |s| s.put("stub.rc", "1\n")), [1]);
    assert_eq!(beside("the binary prints no result", 1, |s| s.put("stub.out", "nothing to see\n")), [1]);
    assert_eq!(beside("the snapshot folder is a file", 1, |s| s.put("snaps", "a file\n")), [5]);
    assert_eq!(
        beside("one failing note is no outage", 1, |s| {
            s.hook("a", None);
            s.result("0", "1", "{}");
        }),
        [0]
    );
    assert_eq!(
        beside("two notes failing for their own reasons", 1, |s| {
            s.hook("a b", Some("IoError: disk hiccup"));
            s.result("0", "2", "{}");
        }),
        [0]
    );
    assert_eq!(
        beside("stale pre-run records are never put back", 1, |s| {
            std::fs::create_dir_all(s.p("night")).unwrap();
            s.put("night/failures.pre-run.json", "{\"z\": {\"error\": \"old\", \"attempts\": 1}}");
            s.put("state/manifest.json", "{ not json");
            let n = s.n();
            program(&s.p("stub.hook"), &format!("#!/bin/bash\necho '{{\"hashes\": {{}}, \"failures\": {{}}}}' >\"{n}/state/manifest.json\"\n\"{n}/bump\" a b\n"));
            s.result("0", "2", "{}");
        }),
        [0]
    );
}

#[test]
fn night_run_np_21() {
    // the lock (NW-03, 27, 29)
    if !tools() {
        return;
    }
    let me = std::process::id();
    assert_eq!(
        beside("the lock is held by a live process", 1, |s| {
            std::fs::create_dir(s.p("lock")).unwrap();
            s.put("lock/pid", &format!("{me}\n"));
        }),
        [3]
    );
    assert_eq!(
        beside("a folder that holds more than a pid file is no lock", 1, |s| {
            std::fs::create_dir(s.p("lock")).unwrap();
            s.put("lock/pid", "999999\n");
            s.put("lock/keep.txt", "");
        }),
        [3]
    );
    assert_eq!(
        beside("a lock left by a process that is gone is taken over", 1, |s| {
            std::fs::create_dir(s.p("lock")).unwrap();
            s.put("lock/pid", "999999\n");
        }),
        [0]
    );
    assert_eq!(beside("a lock without a pid, made just now", 1, |s| std::fs::create_dir(s.p("lock")).unwrap()), [3]);
    assert_eq!(
        beside("the same lock five minutes old", 1, |s| {
            std::fs::create_dir(s.p("lock")).unwrap();
            std::fs::File::open(s.p("lock")).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(300)).unwrap();
        }),
        [0]
    );
}

#[test]
fn night_run_np_22() {
    // the steps after the sweep (NW-12 to 15, 26, 28, 31)
    if !tools() {
        return;
    }
    for (embed, want) in [(0, 0), (12, 6), (75, 0), (3, 0), (137, 0)] {
        assert_eq!(
            beside(&format!("the embedding step exits {embed}"), 1, |s| {
                s.embed = true;
                s.night_stub(0, embed);
            }),
            [want]
        );
    }
    assert_eq!(
        beside("a sweep error keeps its own exit code", 1, |s| {
            s.embed = true;
            s.night_stub(0, 12);
            s.result("5", "0", "{\"index\": \"boom\"}");
        }),
        [1]
    );
    for (stages, embed, want) in [(0, 0, 0), (2, 0, 6), (3, 0, 0), (2, 12, 6)] {
        assert_eq!(
            beside(&format!("stages exits {stages}, embedding {embed}"), 1, |s| {
                (s.stages, s.embed) = (true, true);
                s.night_stub(stages, embed);
            }),
            [want]
        );
    }
    assert_eq!(
        beside("switched on without a program", 1, |s| {
            (s.stages, s.embed) = (true, true);
            s.night_bin = Some(format!("{}/absent", s.n()));
        }),
        [6]
    );
    assert_eq!(
        beside("the start stamp is rewritten during the night", 1, |s| {
            s.embed = true;
            s.night_stub(0, 0);
            let n = s.n();
            program(&s.p("stub.hook"), &format!("#!/bin/bash\ncp \"{n}/night/night-started.stamp\" \"{n}/started.seen\"\necho $(($(date +%s) + 7200)) >\"{n}/night/night-started.stamp\"\n"));
        }),
        [0]
    );
}

#[test]
fn night_run_np_23() {
    // the settings check before the sweep, alone and with a step that needs attention (NW-16 to 26)
    if !tools() {
        return;
    }
    let answers: [(i32, &[&str], i32); 8] = [
        (0, &["switches.json was damaged; the last good copy was put back"], 6),
        (1, &["switches.json is damaged and there is no good copy to put back; the defaults are in use"], 6),
        (1, &["switches.json is damaged and could not be put back; the last good copy is in use"], 6),
        (0, &["switches.json is not damaged; nothing was changed", "settings not allowed: 2"], 6),
        (0, &["switches.json is not damaged; nothing was changed", "settings not allowed: 0"], 0),
        (0, &["switches.json is not damaged; nothing was changed", "settings not allowed: many"], 0),
        (0, &["switches.json is not damaged; nothing was changed"], 0),
        (0, &["something else entirely"], 0),
    ];
    for (rc, lines, want) in answers {
        assert_eq!(beside(&format!("the check answers {lines:?}"), 1, |s| s.settings(rc, lines)), [want]);
    }
    assert_eq!(beside("a binary that does not know --restore", 1, |_| {}), [0]);
    for (stages, embed) in [(2, 0), (0, 12), (2, 12)] {
        assert_eq!(
            beside(&format!("a finding, and stages {stages}, embedding {embed}"), 1, |s| {
                s.settings(0, &["switches.json was damaged; the last good copy was put back"]);
                (s.stages, s.embed) = (true, true);
                s.night_stub(stages, embed);
            }),
            [6]
        );
    }
    assert_eq!(
        beside("a finding, and a step that is no program", 1, |s| {
            s.settings(1, &["switches.json is damaged and there is no good copy to put back; the defaults are in use"]);
            s.stages = true;
            s.night_bin = Some(format!("{}/absent", s.n()));
        }),
        [6]
    );
    assert_eq!(
        beside("a finding on a night with an outage keeps the outage's text", 1, |s| {
            s.settings(0, &["switches.json was damaged; the last good copy was put back"]);
            s.put("state/manifest.json", "{\"hashes\": {}, \"failures\": {}}\n");
            s.hook("a b c", None);
            s.result("0", "3", "{}");
            s.embed = true;
            s.night_stub(0, 12);
        }),
        [4]
    );
}

#[test]
fn night_run_np_24() {
    // the morning check (MC-01, 02): the same exit code, the same lines and the same alert
    if !tools() {
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    type Folder = (&'static str, Vec<(&'static str, String)>, i32);
    let folders: [Folder; 3] = [
        ("a night that finished", vec![("night-started.stamp", (now - 3600).to_string()), ("night-finished.stamp", format!("{{\"finished\": {}, \"benched\": 0}}", now - 60))], 0),
        ("no finished stamp", vec![("night-started.stamp", (now - 3600).to_string())], 1),
        ("a note set aside, and three nights with failures", vec![("night-finished.stamp", format!("{{\"finished\": {}, \"benched\": 2}}", now - 60)), ("night-history.jsonl", "{\"failed\": 1}\n".repeat(3))], 1),
    ];
    for (what, files, want) in folders {
        let (ours, theirs) = (Sandbox::new(), Sandbox::new());
        let mut said = vec![];
        for (s, script) in [(&ours, false), (&theirs, true)] {
            std::fs::create_dir_all(s.p("night")).unwrap();
            for (name, text) in &files {
                s.put(&format!("night/{name}"), text);
            }
            let n = s.n();
            let o = if script {
                s.put("night.conf", &format!("ENIGMA_BIN=\"{n}/stub\"\nENIGMA_VAULT_PATH=\"{n}/vault\"\nENIGMA_STATE_DIR=\"{n}/state\"\nNIGHT_HOME=\"{n}/night\"\nSNAPSHOT_ROOT=\"{n}/snaps\"\nALERT_CMD=\"{n}/alert\"\n"));
                Command::new("bash").arg(format!("{SCRIPTS}/morning-check.sh")).env("ENIGMA_NIGHT_CONF", s.p("night.conf")).output().unwrap()
            } else {
                Command::new(env!("CARGO_BIN_EXE_enigma-night"))
                    .args(["morning", &format!("{n}/vault"), "--state-dir", &format!("{n}/state"), "--bin", &format!("{n}/stub"), "--home", &format!("{n}/night"), "--alert", &format!("{n}/alert")])
                    .output()
                    .unwrap()
            };
            let lines: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().map(|l| l.split_once("] ").map_or(l, |(_, text)| text).replace(&n, "N")).collect();
            said.push((o.status.code().unwrap_or(-1), lines, s.read("alerts"), s.read("night/benched.seen")));
        }
        assert_eq!(said[0], said[1], "{what} (the program's, then the script's)");
        assert_eq!(said[0].0, want, "{what}");
    }
}

/// One piece of what a night left (the names of `left`).
fn piece(s: &Sandbox, name: &str) -> String {
    s.left().into_iter().find(|(n, _)| n == name).map(|(_, text)| text).unwrap()
}

/// The hearing step's call as the stub logged it: its words before the deadline, and the deadline's seconds after the
/// night's start.
fn hearing(s: &Sandbox) -> Option<(String, i64)> {
    let steps = piece(s, "steps");
    let line = steps.lines().find(|l| l.starts_with("transcribe "))?;
    let (head, at) = line.rsplit_once("--deadline start+")?;
    Some((head.to_string(), at.parse().ok()?))
}

#[test]
fn night_run_np_40() {
    if !tools() {
        return;
    }
    for (args, minutes) in [(vec![], 30), (vec!["--hear-minutes", "10"], 10)] {
        let mut s = Sandbox::new();
        (s.stages, s.embed, s.hear) = (true, true, args);
        s.night_stub(0, 0);
        // the embedding step takes two seconds, so the hearing step's start is not the night's
        s.put("embed.sleep", "");
        assert_eq!(s.program(), 0);
        let steps = piece(&s, "steps");
        let lines: Vec<&str> = steps.lines().collect();
        // the last step, after the model server was stopped and the sweep's stamp written
        let at = lines.iter().position(|l| l.starts_with("transcribe ")).unwrap_or_else(|| panic!("no hearing step: {steps}"));
        assert!(lines[..at].contains(&"stop N/vault --state-dir N/state") && lines[at + 1..] == ["stamped"], "{steps}");
        let (head, deadline) = hearing(&s).unwrap();
        assert_eq!(head, "transcribe N/vault --state-dir N/state ");
        // counted from the step's own start, two seconds or more into the night
        assert!((minutes * 60 + 2..minutes * 60 + 60).contains(&deadline), "{deadline}");
        // the step's own output is in the log file, before the night's line about it
        let log = piece(&s, "log");
        assert!(s.read("night/nightly.log").contains("transcribe: stub output\n") && log.ends_with("hearing step rc=0\n"), "{log}");
    }
    let mut s = Sandbox::new();
    (s.stages, s.embed) = (true, true);
    s.night_stub(0, 0);
    assert_eq!(s.program(), 0);
    assert!(hearing(&s).is_none() && !piece(&s, "log").contains("hearing"));
}

#[test]
fn night_run_np_41() {
    if !tools() {
        return;
    }
    // (the embedding step's exit, the sweep's errors, the exit, what the alert names)
    for (embed, errors, want, alert) in [(0, "{}", 6, "the hearing step needs attention (see nightly.log)"), (12, "{}", 6, "the embedding step needs attention"), (0, "{\"index\": \"boom\"}", 1, "the sweep reported an error")] {
        let mut s = Sandbox::new();
        (s.embed, s.hear) = (true, vec![]);
        s.night_stub(0, embed);
        s.put("hear.rc", "2\n");
        s.result("5", "0", errors);
        assert_eq!(s.program(), want);
        assert!(piece(&s, "log").contains("hearing step rc=2\n") && piece(&s, "alerts").contains(alert), "{}", piece(&s, "alerts"));
    }
    // ended by its guard, or killed: what is left waits for the next night, and the night's result stands
    for code in [75, 137] {
        let mut s = Sandbox::new();
        (s.embed, s.hear) = (true, vec![]);
        s.night_stub(0, 0);
        s.put("hear.rc", &format!("{code}\n"));
        assert_eq!(s.program(), 0, "{code}");
        assert!(piece(&s, "log").contains(&format!("hearing step rc={code}\n")) && piece(&s, "alerts").is_empty());
    }
    let mut s = Sandbox::new();
    s.hear = vec![];
    s.night_bin = Some(s.p("nowhere").to_string_lossy().into_owned());
    assert_eq!(s.program(), 6);
    assert!(piece(&s, "log").contains("hearing step: ENIGMA_NIGHT_BIN is not a program\n") && piece(&s, "alerts").contains("the hearing step needs attention"));
}

#[test]
fn night_run_np_45() {
    // the real hearing step and a names file that is no list of names: the night says so, by the line's number alone
    if !tools() {
        return;
    }
    let mut s = Sandbox::new();
    s.hear = vec![];
    s.put("state/switches.json", r#"{"transcripts": "on"}"#);
    s.put("state/speech_names.txt", "Zorbix; rm\n");
    assert_eq!(s.program(), 6, "{}", s.read("night/nightly.log"));
    let log = s.read("night/nightly.log");
    assert!(log.contains("speech_names.txt: line 1 is not a name") && !log.contains("Zorbix") && piece(&s, "log").ends_with("hearing step rc=2\n"), "{log}");
    assert!(piece(&s, "alerts").contains("the hearing step needs attention"), "{}", piece(&s, "alerts"));
}

#[test]
fn night_run_np_43() {
    // the night program's own hearing step, no stand-in: the setting is off, so it says so and reads no clip
    if !tools() {
        return;
    }
    let mut s = Sandbox::new();
    s.hear = vec![];
    assert_eq!(s.program(), 0, "{}", s.read("night/nightly.log"));
    let log = s.read("night/nightly.log");
    assert!(log.contains("transcripts: switched off\n") && piece(&s, "log").ends_with("hearing step rc=0\n"), "{log}");
    assert!(!s.p("state/transcripts.json").exists() && !s.p("vault/Claude/Transcripts").exists());
}

#[test]
fn night_np_51() {
    // 37 §3: the alert is how the owner hears of a failed night; one that does not start is said in the log
    let s = Sandbox::new();
    std::fs::remove_dir_all(s.p("vault")).unwrap();
    std::fs::remove_file(s.p("alert")).unwrap();
    assert_eq!(s.program(), 2);
    let log = s.read("night/nightly.log");
    assert!(log.contains("the alert program did not start") && log.contains("/alert"), "{log}");
}

#[test]
fn night_np_53() {
    // 37 §3: on Windows a pid file older than the program that has its pid now is a dead night's
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let file_time = |secs: u64| 116_444_736_000_000_000 + secs * 10_000_000;
    let after = |secs| enigma_mcp::night_run::made_after(file_time(secs), at);
    assert!(after(1_700_000_002) && !after(1_700_000_001) && !after(1_699_999_000));
}

#[test]
fn night_np_59() {
    // 37 §3: a state folder that cannot be made (a disk that is not there) is still the one every step is told of
    let d = tempfile::tempdir().unwrap();
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    std::fs::create_dir_all(p("vault/Claude")).unwrap();
    std::fs::create_dir_all(p("home")).unwrap();
    std::fs::write(p("file"), "x").unwrap();
    std::fs::write(p("bin"), format!("#!/bin/sh\necho \"[$ENIGMA_STATE_DIR]\" >> '{}'\nexit 1\n", p("told"))).unwrap();
    std::fs::set_permissions(p("bin"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let state = p("file/state");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .args(["run", &p("vault"), "--home", &p("night"), "--root", &p("snaps"), "--snapshot-home", &p("home"), "--lock", &p("lock"), "--bin", &p("bin"), "--no-stages", "--no-embed", "--no-hear"])
        .env("ENIGMA_STATE_DIR", &state)
        .env_remove("ENIGMA_VAULT_PATH")
        .env("HOME", p("home"))
        .current_dir(d.path())
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    let told = std::fs::read_to_string(p("told")).unwrap();
    assert!(!told.is_empty() && told.lines().all(|l| l == format!("[{state}]")), "{told}");
}

#[cfg(unix)]
#[test]
fn night_program_np_60() {
    // 01 §4: a state folder that the night is the first to make is the owner's alone
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let p = |name: &str| d.path().join(name);
    std::fs::create_dir(p("vault")).unwrap();
    let _ = Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .args(["run".into(), p("vault"), "--state-dir".into(), p("new/state"), "--bin".into(), p("none"), "--lock".into(), p("lock"), "--root".into(), p("snaps"), "--snapshot-home".into(), p("home")])
        .args(["--no-embed", "--no-stages"])
        .env("ENIGMA_NIGHT_INDEX_RUNNING", "no")
        .env("HOME", p("home"))
        .env_remove("ENIGMA_STATE_DIR")
        .env_remove("ENIGMA_VAULT_PATH")
        .output()
        .unwrap();
    assert_eq!(std::fs::metadata(p("new/state")).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn night_run_np_61() {
    // 17 §3.2 step 4: a lock whose pid cannot be written is given up, not held without one
    for night in [Sandbox::program as fn(&Sandbox) -> i32, Sandbox::script].into_iter().take(if tools() { 2 } else { 1 }) {
        let mut s = Sandbox::new();
        s.lock = common::longest_lock(s.d.path(), "lock");
        assert_eq!(night(&s), 3, "{}", s.read("night/nightly.log"));
        assert!(s.read("night/nightly.log").contains("] the lock's pid could not be written; skipped\n"), "{}", s.read("night/nightly.log"));
        assert_eq!((s.read("alerts").as_str(), s.read("stub.calls").as_str()), ("Enigma night: skipped, the lock's pid could not be written\n", ""));
        assert!(!s.lock.exists(), "a lock without a pid was left");
    }
}

/// A night in a folder of its own, its steps after the sweep left out, with this text as the installed program.
fn bare_night(d: &Path, installed: &str) -> Command {
    for dir in ["vault/Claude", "home"] {
        std::fs::create_dir_all(d.join(dir)).unwrap();
    }
    program(&d.join("bin"), installed);
    let mut night = Command::new(env!("CARGO_BIN_EXE_enigma-night"));
    night.arg("run").arg(d.join("vault")).args(["--no-stages", "--no-embed", "--no-hear"]);
    for (option, place) in [("--root", "snaps"), ("--snapshot-home", "home"), ("--lock", "lock"), ("--bin", "bin")] {
        night.arg(option).arg(d.join(place));
    }
    night.env("HOME", d.join("home")).env("ENIGMA_NIGHT_INDEX_RUNNING", "no").env_remove("ENIGMA_STATE_DIR").env_remove("ENIGMA_VAULT_PATH").current_dir(d);
    night
}

#[test]
fn night_run_np_63() {
    // 37 §3: a derived state folder that cannot be made keeps its name too, and the reason is said
    let d = tempfile::tempdir().unwrap();
    let told = d.path().join("told");
    let mut night = bare_night(d.path(), &format!("#!/bin/sh\necho \"[$ENIGMA_STATE_DIR]\" >> '{}'\nexit 1\n", told.display()));
    std::fs::write(d.path().join("home/.enigma-mcp"), "a file").unwrap();
    let o = night.output().unwrap();
    let state = d.path().join("home/.enigma-mcp").join(enigma_mcp::config::derived_state_dir(&d.path().join("vault")).unwrap().file_name().unwrap());
    assert_ne!(o.status.code(), Some(0));
    let told = std::fs::read_to_string(told).unwrap();
    assert!(!told.is_empty() && told.lines().all(|l| l == format!("[{}]", state.display())), "{told}");
    assert!(!d.path().join("night").exists(), "the log went to the folder the night was started from");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.lines().any(|l| l.starts_with("enigma-night: the state folder cannot be made: ") && l.contains(&state.display().to_string())), "{err}");
}

#[test]
fn night_run_np_65() {
    // 37 §3 point 1: an extractor variable that is set to nothing gets the default, as in the script
    let d = tempfile::tempdir().unwrap();
    let told = d.path().join("told");
    let mut night = bare_night(d.path(), &format!("#!/bin/sh\necho \"$1 [$ENIGMA_EXTRACTOR][$ENIGMA_EXTRACTOR_NO_TOOLS]\" >> '{}'\nexit 1\n", told.display()));
    night.arg("--state-dir").arg(d.path().join("state")).env("ENIGMA_EXTRACTOR", "").env("ENIGMA_EXTRACTOR_NO_TOOLS", "").output().unwrap();
    let told = std::fs::read_to_string(told).unwrap();
    assert!(told.lines().any(|l| l == "librarian [claude][1]"), "{told}");
}
