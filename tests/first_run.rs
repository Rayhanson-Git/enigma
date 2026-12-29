//! acceptance/first_run.yaml: the first run's commands (38 §2) replayed on a sandbox with nothing set. No download, no
//! cloud call and no real scheduler: stand-ins for the agents and the scheduler, and a model address that is closed.
#![cfg(unix)]
mod common;
use common::{make_executable, sandbox_path, write_file};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const GUIDE: &str = include_str!("../AGENTS.md");

struct Machine {
    d: tempfile::TempDir,
    /// every command that was run, as the guide writes it
    ran: Vec<String>,
}

impl Machine {
    fn new() -> Machine {
        let d = tempfile::tempdir().unwrap();
        for dir in ["home", "vault", "bin"] {
            std::fs::create_dir_all(d.path().join(dir)).unwrap();
        }
        write_file(&d.path().join("vault"), "Alpha.md", "# Alpha\n\nThe zebra crossing plan belongs to Mira.\n");
        write_file(&d.path().join("vault"), "Beta.md", "# Beta\n\nA note about lighthouse paint.\n");
        // the agents and the scheduler: each logs that it was started, so a cloud call or a real entry would show
        for name in ["claude", "codex", "launchctl", "systemctl", "schtasks"] {
            let stub = d.path().join("bin").join(name);
            std::fs::write(&stub, format!("#!/bin/sh\necho \"{name} $*\" >> '{}'\n", d.path().join("started").display())).unwrap();
            make_executable(&stub);
        }
        Machine { d, ran: vec![] }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.d.path().join(rel)
    }
    fn vault(&self) -> String {
        self.p("vault").to_string_lossy().into_owned()
    }
    /// One command of the guide, written with `<vault>` and the other names in angle brackets; `values` fills them.
    fn run(&mut self, template: &str, values: &[(&str, &str)]) -> (i32, String) {
        self.ran.push(template.to_string());
        let vault = self.vault();
        let words: Vec<String> = template
            .split(' ')
            .map(|w| values.iter().chain(&[("<vault>", vault.as_str())]).fold(w.to_string(), |word, (name, value)| word.replace(name, value)))
            .collect();
        let program = match words[0].as_str() {
            "enigma-mcp" => env!("CARGO_BIN_EXE_enigma-mcp"),
            "enigma-night" => env!("CARGO_BIN_EXE_enigma-night"),
            other => panic!("the guide's commands start with one of the two programs, not {other}"),
        };
        let mut c = Command::new(program);
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_") || k.starts_with("HF_")) {
            c.env_remove(k);
        }
        let stub = |name: &str| self.p("bin").join(name);
        c.args(&words[1..]).env("HOME", self.p("home")).env("PATH", sandbox_path(&self.p("bin")));
        // a closed address: a fetch that asked for a file would fail, and nothing here may ask
        c.env("ENIGMA_MODELS_BASE", "http://127.0.0.1:9").env("HF_HUB_CACHE", self.hub());
        c.env("ENIGMA_LAUNCHCTL", stub("launchctl")).env("ENIGMA_SYSTEMCTL", stub("systemctl")).env("ENIGMA_SCHTASKS", stub("schtasks"));
        let o = c.output().unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    }
    fn ok(&mut self, template: &str, values: &[(&str, &str)]) -> String {
        let (code, out) = self.run(template, values);
        assert_eq!(code, 0, "{template}: {out}");
        out
    }
    /// The small model's cache: this machine's own, read only, when it holds the model; else an empty folder.
    fn hub(&self) -> PathBuf {
        real_hub().unwrap_or_else(|| self.p("hub"))
    }
    fn switches(&mut self) -> Value {
        let out = self.ok("enigma-mcp switch --vault <vault>", &[]);
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"))
    }
    fn started(&self, name: &str) -> usize {
        std::fs::read_to_string(self.p("started")).unwrap_or_default().lines().filter(|l| l.starts_with(name)).count()
    }
    /// Every file of the sandbox with its bytes, but the logs that only grow and the stand-ins' record.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let (path, kind) = (e.path(), e.file_type().unwrap());
                if kind.is_dir() {
                    walk(&path, base, out);
                } else if kind.is_file() {
                    out.insert(path.strip_prefix(base).unwrap().to_string_lossy().into_owned(), std::fs::read(&path).unwrap_or_default());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(self.d.path(), self.d.path(), &mut out);
        out.retain(|name, _| name != "started" && !name.ends_with(".log"));
        out
    }
}

/// The Hugging Face cache of the machine the tests run on, when it holds the small model whole.
fn real_hub() -> Option<PathBuf> {
    let hub = std::env::var_os("HF_HUB_CACHE").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache").join("huggingface").join("hub")))?;
    enigma_mcp::models::TABLE.iter().filter(|r| r.name == enigma_mcp::models::SMALL).all(|r| hub.join(r.folder).join(r.file).is_file()).then_some(hub)
}

/// The upload switches (38 §2): after a no to question 5, every one of them.
fn uploads_off(sw: &Value) {
    assert_eq!(sw["extractor_lane"], json!("none"), "{sw}");
    for key in ["reread", "keys_stage", "captions", "second_rating"] {
        assert_eq!(sw[key], json!("off"), "{key}: {sw}");
    }
}

/// The night that question 12 scheduled, run once as its entry would run it, and then its morning check. Only the
/// lock is the sandbox's own, so that no test holds the lock of a night that really runs on this machine.
fn the_night(m: &Machine, extra: &[&str]) -> (i32, i32, String) {
    let entry = |args: &[&str]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_enigma-night"));
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_") || k.starts_with("HF_")) {
            c.env_remove(k);
        }
        c.args(args).env("HOME", m.p("home")).env("PATH", sandbox_path(&m.p("bin"))).env("HF_HUB_CACHE", m.hub()).env("ENIGMA_NIGHT_INDEX_RUNNING", "no");
        c.output().unwrap().status.code().unwrap_or(-1)
    };
    let (vault, lock) = (m.vault(), m.p("lock").to_string_lossy().into_owned());
    let night = entry(&[&["run", &vault, "--lock", &lock], extra].concat());
    let morning = entry(&["morning", &vault]);
    // the night's own log, in the state folder; a snapshot holds an earlier copy of it, which is not the one
    let mut log = String::new();
    fn walk(dir: &Path, log: &mut String) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_name() == ".enigma-snapshots" {
                continue;
            }
            if e.file_type().is_ok_and(|k| k.is_dir()) {
                walk(&e.path(), log);
            } else if e.file_name() == "nightly.log" {
                *log = std::fs::read_to_string(e.path()).unwrap_or_default();
            }
        }
    }
    walk(&m.p("home"), &mut log);
    (night, morning, log)
}

/// Questions 9 to 12 and the end, which are the same under both modes for a no to question 5.
fn connect_tidy_schedule(m: &mut Machine) {
    m.ok("enigma-mcp provision <vault> --check", &[]);
    m.ok("enigma-mcp skill-sync", &[]);
    let warned = m.ok("enigma-mcp schedule print --job night <vault>", &[]);
    assert!(warned.contains("no Librarian sweep has run on this vault yet"), "{warned}");
    m.ok("enigma-mcp librarian <vault> --dry-run", &[]);
    m.ok("enigma-mcp librarian <vault> --confirm-first-run --max-moves 0", &[]);
    let quiet = m.ok("enigma-mcp schedule print --job night <vault> --at <HH:MM>", &[("<HH:MM>", "02:40")]);
    assert!(!quiet.contains("no Librarian sweep has run"), "after the first sweep the warning is gone: {quiet}");
}

#[test]
fn first_run_fr_01() {
    // Lite, and no to the cloud. The small model is this machine's own copy, found and checked, with nothing fetched.
    if real_hub().is_none() {
        return;
    }
    let mut m = Machine::new();
    m.ok("enigma-mcp install-conventions <vault>", &[]);
    let said = m.ok("enigma-mcp mode --vault <vault> lite", &[]);
    assert!(said.contains("enigma-mcp fetch small"), "{said}");
    let fetched = m.ok("enigma-mcp fetch --vault <vault> small", &[]);
    assert_eq!(fetched.lines().filter(|l| l.starts_with("small ") && l.contains(": ok ")).count(), 3, "{fetched}");
    m.ok("enigma-mcp switch --vault <vault> extractor_lane none", &[]);
    connect_tidy_schedule(&mut m);
    let out = m.ok("enigma-mcp schedule install --job night <vault> --at <HH:MM>", &[("<HH:MM>", "02:40")]);
    assert!(out.contains("scheduled: the night at 02:40, the morning check at 04:15"), "{out}");
    // the night it scheduled runs clean: notes that wait for no agent are neither an outage nor an error
    let (night, morning, log) = the_night(&m, &[]);
    assert_eq!((night, morning), (0, 0), "{log}");
    assert!(log.contains("librarian-nightly done rc=0 ") && log.contains("outage=false"), "{log}");
    // the switches equal the answers, nothing else was set, and every upload switch is off
    let sw = m.switches();
    assert_eq!(sw["mode"], json!("lite"));
    uploads_off(&sw);
    assert_eq!(sw["problems"], json!([]));
    let file: Value = serde_json::from_slice(&m.files().into_iter().find(|(name, _)| name.ends_with("switches.json")).expect("a settings file").1).unwrap();
    assert_eq!(file, json!({"mode": "lite", "extractor_lane": "none"}), "only what was answered is recorded");
    // no agent was started for a note, and the scheduler's stand-in was, for the night
    assert_eq!((m.started("claude"), m.started("codex")), (0, 0), "{}", std::fs::read_to_string(m.p("started")).unwrap_or_default());
    assert!(m.started("launchctl") + m.started("systemctl") + m.started("schtasks") > 0);
    // a first search that works
    let found = m.ok("enigma-mcp search --vault <vault> <words>", &[("<words>", "zebra")]);
    assert!(found.contains("\"path\": \"Alpha.md\""), "{found}");
    // a second run with the same answers changes nothing: every command again, but the one first sweep
    let before = m.files();
    for (template, values) in [
        ("enigma-mcp install-conventions <vault>", vec![]),
        ("enigma-mcp mode --vault <vault> lite", vec![]),
        ("enigma-mcp fetch --vault <vault> small", vec![]),
        ("enigma-mcp switch --vault <vault> extractor_lane none", vec![]),
        ("enigma-mcp skill-sync", vec![]),
        ("enigma-mcp schedule install --job night <vault> --at <HH:MM>", vec![("<HH:MM>", "02:40")]),
        ("enigma-mcp switch --vault <vault>", vec![]),
    ] {
        m.ok(template, &values);
    }
    let after = m.files();
    let changed: Vec<&String> = before.keys().chain(after.keys()).filter(|name| before.get(*name) != after.get(*name)).collect();
    assert!(changed.is_empty(), "a second run changed {changed:?}");
    guide_holds(&m.ran);
}

#[test]
fn first_run_fr_02() {
    // Full: no to the downloads, no to transcripts, no to the cloud. Search by words works; meaning waits
    let mut m = Machine::new();
    m.ok("enigma-mcp install-conventions <vault>", &[]);
    m.ok("enigma-mcp mode --vault <vault> full", &[]);
    let server = m.p("bin").join("claude").to_string_lossy().into_owned();
    m.ok("enigma-mcp switch --vault <vault> eg2_server <path>", &[("<path>", &server)]);
    m.ok("enigma-mcp switch --vault <vault> transcripts off", &[]);
    m.ok("enigma-mcp switch --vault <vault> extractor_lane none", &[]);
    connect_tidy_schedule(&mut m);
    // with a no to the model files the night is scheduled without its embedding step
    let out = m.ok("enigma-mcp schedule install --job night <vault> --at <HH:MM> -- --no-embed", &[("<HH:MM>", "02:40")]);
    assert!(out.contains("scheduled: the night at 02:40, the morning check at 04:15"), "{out}");
    let (night, morning, log) = the_night(&m, &["--no-embed"]);
    assert_eq!((night, morning), (0, 0), "{log}");
    assert!(!log.contains("embedding step") && log.contains("hearing step rc=0"), "{log}");
    // the same night with the step left in needs attention every time: that is why the guide leaves it out
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (night, _, log) = the_night(&m, &[]);
    assert_eq!(night, 6, "{log}");
    let sw = m.switches();
    assert_eq!((sw["mode"].clone(), sw["transcripts"].clone()), (json!("full"), json!("off")));
    uploads_off(&sw);
    assert_eq!((m.started("claude"), m.started("codex")), (0, 0));
    let found = m.ok("enigma-mcp search --vault <vault> <words>", &[("<words>", "zebra")]);
    assert!(found.contains("\"path\": \"Alpha.md\"") && found.contains("meaning search was not used"), "{found}");
    guide_holds(&m.ran);
}

#[test]
fn first_run_fr_03() {
    // Full and yes to the cloud: the switches equal the answers. The safety check itself is acceptance/agents.yaml's
    let mut m = Machine::new();
    m.ok("enigma-mcp install-conventions <vault>", &[]);
    m.ok("enigma-mcp mode --vault <vault> full", &[]);
    let claude = m.p("bin").join("claude").to_string_lossy().into_owned();
    for (template, values) in [
        ("enigma-mcp switch --vault <vault> transcripts on", vec![]),
        ("enigma-mcp switch --vault <vault> extractor_lane claude", vec![]),
        ("enigma-mcp switch --vault <vault> claude_bin <path>", vec![("<path>", claude.as_str())]),
        ("enigma-mcp switch --vault <vault> agent_check on", vec![]),
        ("enigma-mcp switch --vault <vault> keys_stage on", vec![]),
        ("enigma-mcp switch --vault <vault> search_keys on", vec![]),
        ("enigma-mcp switch --vault <vault> daily_calls <n>", vec![("<n>", "40")]),
        ("enigma-mcp switch --vault <vault> captions on", vec![]),
        ("enigma-mcp switch --vault <vault> ocr on", vec![]),
    ] {
        m.ok(template, &values);
    }
    let sw = m.switches();
    for (key, value) in [("transcripts", "on"), ("extractor_lane", "claude"), ("agent_check", "on"), ("keys_stage", "on"), ("search_keys", "on"), ("daily_calls", "40"), ("captions", "on"), ("ocr", "on"), ("reread", "off"), ("second_rating", "off")] {
        assert_eq!(sw[key], json!(value), "{key}");
    }
    assert_eq!(sw["claude_bin"], json!(claude));
    guide_holds(&m.ran);
}

/// The install section of AGENTS.md, from its heading to the next heading of its level.
fn section() -> &'static str {
    let from = GUIDE.find("## Installing Enigma for a user").expect("the install section");
    let rest = &GUIDE[from + 3..];
    &rest[..rest.find("\n## ").unwrap_or(rest.len())]
}

/// Every command the replay ran stands in the guide as it was run, so the two cannot drift apart.
fn guide_holds(ran: &[String]) {
    let guide = section().replace('\n', " ");
    let guide: String = guide.split_whitespace().collect::<Vec<_>>().join(" ");
    for command in ran {
        let known = guide.contains(&format!("`{command}`"))
            // an on-or-off pair the guide writes once, and a value it writes as a name in angle brackets
            || ["on", "off"].iter().any(|v| command.ends_with(&format!(" {v}")) && ["on", "off"].iter().any(|w| guide.contains(&format!("`{} {w}`", command.rsplit_once(' ').unwrap().0))))
            || guide.contains(&format!("`{}", command.replace("<words>", "\"<words")))
            // the ending the guide gives in words for a night without its embedding step
            || command.strip_suffix(" -- --no-embed").is_some_and(|plain| guide.contains(&format!("`{plain}`")) && guide.contains("`-- --no-embed`"));
        assert!(known, "the guide does not hold `{command}`");
    }
}

#[test]
fn first_run_fr_04() {
    // every command the guide names is a command of the two programs: its first word after the program is known
    let section = section();
    let mut seen = 0;
    for piece in section.split('`').skip(1).step_by(2) {
        let words: Vec<&str> = piece.split_whitespace().collect();
        let program = match words.first().copied() {
            Some("enigma-mcp") => env!("CARGO_BIN_EXE_enigma-mcp"),
            Some("enigma-night") => env!("CARGO_BIN_EXE_enigma-night"),
            _ => continue,
        };
        let Some(sub) = words.get(1) else { continue };
        let o = Command::new(program).args([sub, "--help"]).output().unwrap();
        assert!(o.status.success(), "`{piece}`: {} is no command of {}", sub, words[0]);
        seen += 1;
    }
    assert!(seen >= 30, "the guide names its commands in backticks: {seen} found");
    // the twelve questions, in order
    let asked: Vec<usize> = (1..=12).filter_map(|n| section.find(&format!("\n**{n}. "))).collect();
    assert!(asked.len() == 12 && asked.windows(2).all(|w| w[0] < w[1]), "{asked:?}");
}

#[test]
fn first_run_fr_05() {
    // 38 §3: one search, as the tool gives it
    let mut m = Machine::new();
    m.ok("enigma-mcp mode --vault <vault> full", &[]);
    let found = m.ok("enigma-mcp search --vault <vault> <words>", &[("<words>", "zebra")]);
    assert!(found.contains("\"path\": \"Alpha.md\"") && found.contains("zebra crossing"), "{found}");
    let one = m.ok("enigma-mcp search --vault <vault> <words> --limit 1", &[("<words>", "note")]);
    assert_eq!(one.matches("\"path\":").count(), 1, "{one}");
    let gone = m.p("nowhere").to_string_lossy().into_owned();
    let (code, out) = m.run("enigma-mcp search --vault <gone> zebra", &[("<gone>", &gone)]);
    assert!(code == 1 && out.contains("Error executing tool search_brain"), "{code}: {out}");
}
