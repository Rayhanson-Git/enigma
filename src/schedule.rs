//! enigma-mcp schedule: installs, removes or prints one launchd job (15 §9.2), or the night on the system's own
//! scheduler (37 §4).
use crate::mcp_sync::quote_word;
use crate::{config, librarian, nightly};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Folders under HOME that macOS guards with a privacy permission.
const PROTECTED: [&str; 5] = ["Desktop", "Documents", "Downloads", "Library/Mobile Documents", "Library/CloudStorage"];

pub struct Job<'a> {
    pub name: &'a str,
    pub force: bool,
    pub dry_run: bool,
    pub exe: &'a Path,
}

fn label(job: &str) -> String {
    format!("com.enigma.{job}")
}

fn plist(home: &Path, job: &str) -> PathBuf {
    home.join("Library/LaunchAgents").join(format!("{}.plist", label(job)))
}

fn launchctl() -> String {
    config::var("ENIGMA_LAUNCHCTL").unwrap_or_else(|| "/bin/launchctl".into())
}

#[cfg(unix)]
fn domain() -> String {
    format!("gui/{}", unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn domain() -> String {
    "gui/0".into() // never used: schedule refuses before it reaches launchd
}

/// launchd exists only on macOS; Windows is told so at once, and given its night script (15 §9.2, 17 §3.4).
const NOT_ON_WINDOWS: &str = "the index and librarian jobs are macOS launchd jobs; on Windows, schedule the whole night: enigma-mcp schedule install --job night <vault>";

/// The same on Linux, where nothing reads a plist (15 §9.2).
const NOT_ON_LINUX: &str = "the index and librarian jobs are macOS launchd jobs; on Linux, schedule the whole night: enigma-mcp schedule install --job night <vault>";

fn shown(cmd: &[String]) -> String {
    cmd.iter().map(|w| quote_word(w)).collect::<Vec<_>>().join(" ")
}

/// Runs one launchctl command; Err is "(exit N)" or "(OS error)" plus the first stderr line.
fn launch(cmd: &[String]) -> Result<(), String> {
    match Command::new(&cmd[0]).args(&cmd[1..]).stdin(Stdio::null()).stdout(Stdio::null()).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let first = String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or_default().trim().to_string();
            let code = o.status.code().map_or("signal".to_string(), |c| format!("exit {c}"));
            Err(if first.is_empty() { format!("({code})") } else { format!("({code}): {first}") })
        }
        Err(e) => Err(format!("({e})")),
    }
}

/// The protected folder holding the vault, if any.
fn protected(root: &Path, home: &Path) -> Option<PathBuf> {
    let home = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    PROTECTED.iter().map(|f| home.join(f)).chain([PathBuf::from("/Volumes")]).find(|f| root.starts_with(f))
}

fn refuse(msg: String) -> u8 {
    eprintln!("error: {msg}");
    2
}

/// install / print (15 §9.2); returns the exit code.
pub fn install(job: &Job, vault: &Path) -> u8 {
    if cfg!(windows) {
        return refuse(NOT_ON_WINDOWS.into());
    }
    if System::here() == System::Linux {
        return refuse(NOT_ON_LINUX.into());
    }
    let root = match config::open_root(vault) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let home = config::home();
    let template = if job.name == "index" { nightly::INDEX_PLIST } else { nightly::LIBRARIAN_PLIST };
    let text = nightly::render(template, job.exe, &root, &home);
    let v = root.display();
    let word = crate::mcp_sync::quote_word(&v.to_string());
    if let Some(folder) = protected(&root, &home) {
        eprintln!(
            "warning: {v} is in a folder macOS protects ({}); a launchd job can read it only after you grant Full Disk Access to {} (System Settings > Privacy & Security > Full Disk Access), otherwise the scheduled run fails with \"cannot read vault (macOS privacy permission for enigma-mcp/launchd?)\" or a permission error",
            folder.display(),
            job.exe.display()
        );
    }
    // the job gets no ENIGMA_STATE_DIR, so it uses the derived state dir
    let swept = config::derived_state_dir(&root).is_ok_and(|st| librarian::state_path(&st).exists());
    if job.name == "librarian" && !swept {
        eprintln!(
            "warning: no Librarian sweep has run on this vault yet; the scheduled sweep will refuse until you run \"enigma-mcp librarian {word} --dry-run\", review the report, then run \"enigma-mcp librarian {word} --confirm-first-run --max-moves 0\""
        );
    }
    if job.name == "librarian" {
        eprintln!(
            "warning: the librarian job runs the Librarian only, not the night's snapshot, stages and embedding; the night job runs them all: enigma-mcp schedule install --job night VAULT"
        );
    }
    let night = plist(&home, "night");
    if night.exists() {
        return refuse(format!("com.enigma.night is already installed ({}); it includes the sweep. Remove it first with: enigma-mcp schedule uninstall --job night", night.display()));
    }
    let other = if job.name == "index" { "librarian" } else { "index" };
    let (p, theirs) = (plist(&home, job.name), plist(&home, other));
    if theirs.exists() {
        return refuse(format!(
            "{} is already installed ({}); install only one of the two jobs. Remove it first with: enigma-mcp schedule uninstall --job {other}",
            label(other),
            theirs.display()
        ));
    }
    let existing = fs::read(&p).ok();
    if existing.as_deref() == Some(text.as_bytes()) {
        println!("already installed: {}", p.display());
        return 0;
    }
    if existing.is_some() && !job.force {
        return refuse(format!("{} exists and differs from the plist this command would install; re-run with --force to replace it", p.display()));
    }
    let (lc, dom) = (launchctl(), domain());
    let bootout = vec![lc.clone(), "bootout".into(), format!("{dom}/{}", label(job.name))];
    let bootstrap = vec![lc, "bootstrap".into(), dom.clone(), p.display().to_string()];
    if job.dry_run {
        println!("{text}");
        println!("# would write {}", p.display());
        if existing.is_some() {
            println!("# would run: {}", shown(&bootout));
        }
        println!("# would run: {}", shown(&bootstrap));
        return 0;
    }
    if existing.is_some() {
        let _ = launch(&bootout); // may not be loaded
    }
    let written = (|| -> std::io::Result<()> {
        fs::create_dir_all(p.parent().unwrap_or(&home))?;
        fs::create_dir_all(home.join(".enigma-mcp"))?; // launchd does not create the log folder
        fs::write(&p, &text)
    })();
    if let Err(e) = written {
        eprintln!("error: IoError: {e}: {}", p.display());
        return 1;
    }
    if let Err(why) = launch(&bootstrap) {
        eprintln!(
            "error: launchctl bootstrap failed {why}; {} stays installed and loads at next login; remove it with: enigma-mcp schedule uninstall --job {}",
            p.display(),
            job.name
        );
        return 1;
    }
    println!("installed: {}", p.display());
    println!("loaded: {} ({dom})", label(job.name));
    0
}

/// uninstall (15 §9.2); a clean no-op when nothing is installed.
pub fn uninstall(job: &Job) -> u8 {
    if cfg!(windows) {
        return refuse(NOT_ON_WINDOWS.into());
    }
    let p = plist(&config::home(), job.name);
    if !p.exists() {
        println!("not installed: {}", label(job.name));
        return 0;
    }
    let bootout = vec![launchctl(), "bootout".into(), format!("{}/{}", domain(), label(job.name))];
    if job.dry_run {
        println!("# would run: {}", shown(&bootout));
        println!("# would remove {}", p.display());
        return 0;
    }
    match launch(&bootout) {
        Ok(()) => println!("unloaded: {}", label(job.name)),
        Err(why) => eprintln!("warning: launchctl bootout failed {why}; the job was probably not loaded"),
    }
    if let Err(e) = fs::remove_file(&p) {
        eprintln!("error: IoError: {e}: {}", p.display());
        return 1;
    }
    println!("removed: {}", p.display());
    0
}

/// The system whose scheduler takes the night (37 §4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    Mac,
    Linux,
    Windows,
}

impl System {
    /// The system this program was built for; ENIGMA_SCHEDULE_AS names another, for tests.
    pub fn here() -> System {
        match config::var("ENIGMA_SCHEDULE_AS").as_deref() {
            Some("macos") => System::Mac,
            Some("linux") => System::Linux,
            Some("windows") => System::Windows,
            _ if cfg!(target_os = "macos") => System::Mac,
            _ if cfg!(windows) => System::Windows,
            _ => System::Linux,
        }
    }
}

/// The night's two entries: what they run and when.
pub struct NightJob<'a> {
    pub home: &'a Path,
    /// enigma-night
    pub program: &'a Path,
    pub vault: &'a Path,
    /// The night's time of day, hour and minute.
    pub at: (u32, u32),
    /// The extra words of `enigma-night run`, and those of them `morning` takes too.
    pub run: &'a [String],
    pub morning: &'a [String],
}

/// The night's entries on a system: the files to write, the commands that load them and those that unload them.
pub struct NightPlan {
    pub files: Vec<(PathBuf, String)>,
    pub load: Vec<Vec<String>>,
    pub unload: Vec<Vec<String>>,
}

/// The morning check runs this many minutes after the night starts. It reads the sweep's stamp, which is
/// written before the steps, so it does not wait for them.
const MORNING_AFTER: u32 = 95;
/// Task Scheduler takes a command of at most this many characters.
const TASK_COMMAND_MAX: usize = 261;
const LINGER: &str = "note: a user timer runs while you are logged in; for nights while logged out, run: loginctl enable-linger";

fn clock((hour, minute): (u32, u32)) -> String {
    format!("{hour:02}:{minute:02}")
}

fn morning_of((hour, minute): (u32, u32)) -> (u32, u32) {
    let t = (hour * 60 + minute + MORNING_AFTER) % (24 * 60);
    (t / 60, t % 60)
}

fn xml(word: &str) -> String {
    word.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A word of a systemd unit line, in double quotes; `$` is doubled only where systemd would expand it.
fn unit_word(word: &str, dollars: bool) -> String {
    let w = word.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%");
    format!("\"{}\"", if dollars { w.replace('$', "$$") } else { w })
}

/// A word of a Windows command line in double quotes; backslashes before the closing quote are doubled, or
/// they would escape it.
fn task_word(word: &str) -> String {
    let tail = word.len() - word.trim_end_matches('\\').len();
    format!("\"{word}{}\"", "\\".repeat(tail))
}

/// The command of a Windows task: the program and the vault quoted, an argument quoted when it needs it.
fn task_command(n: &NightJob, verb: &str, extra: &[String]) -> String {
    let mut cmd = format!("{} {verb} {}", task_word(&n.program.display().to_string()), task_word(&n.vault.display().to_string()));
    for w in extra {
        cmd.push(' ');
        cmd.push_str(&if w.is_empty() || w.contains(' ') { task_word(w) } else { w.clone() });
    }
    cmd
}

fn night_plist(n: &NightJob, label: &str, words: &[String], (hour, minute): (u32, u32)) -> String {
    let home = xml(&n.home.display().to_string());
    let words: String = words.iter().map(|w| format!("    <string>{}</string>\n", xml(w))).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- Enigma's night and its morning check. Install with: enigma-mcp schedule install --job night VAULT
     Remove with: enigma-mcp schedule uninstall --job night -->
<plist version="1.0">
<dict>
  <key>Label</key><string>{label}</string>
  <key>ProgramArguments</key>
  <array>
{words}  </array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key><string>{home}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin</string>
  </dict>
  <key>StartCalendarInterval</key>
  <dict><key>Hour</key><integer>{hour}</integer><key>Minute</key><integer>{minute}</integer></dict>
  <key>StandardOutPath</key><string>{home}/.enigma-mcp/night-task.log</string>
  <key>StandardErrorPath</key><string>{home}/.enigma-mcp/night-task.log</string>
</dict>
</plist>
"#
    )
}

/// What `schedule --job night` writes and runs on a system (37 §4). Nothing here touches the machine.
pub fn night_plan(system: System, n: &NightJob) -> NightPlan {
    let entry = |verb: &str, extra: &[String]| -> Vec<String> {
        [n.program.display().to_string(), verb.to_string(), n.vault.display().to_string()].into_iter().chain(extra.iter().cloned()).collect()
    };
    // name, the program's command, its words, its time
    let entries = [("night", "run", n.run, n.at), ("morning", "morning", n.morning, morning_of(n.at))];
    match system {
        System::Mac => {
            let (lc, dom) = (launchctl(), domain());
            let agents = n.home.join("Library/LaunchAgents");
            let file = |name: &str| agents.join(format!("{}.plist", label(name)));
            NightPlan {
                files: entries.iter().map(|(name, verb, extra, at)| (file(name), night_plist(n, &label(name), &entry(verb, extra), *at))).collect(),
                load: entries.iter().map(|(name, ..)| vec![lc.clone(), "bootstrap".into(), dom.clone(), file(name).display().to_string()]).collect(),
                unload: entries.iter().map(|(name, ..)| vec![lc.clone(), "bootout".into(), format!("{dom}/{}", label(name))]).collect(),
            }
        }
        System::Linux => {
            let sc = config::var("ENIGMA_SYSTEMCTL").unwrap_or_else(|| "systemctl".into());
            let units = n.home.join(".config/systemd/user");
            let path = unit_word(&format!("PATH={}/.local/bin:/usr/local/bin:/usr/bin:/bin", n.home.display()), false);
            let mut files = Vec::new();
            for (name, verb, extra, at) in entries {
                let what = if name == "night" { "Enigma night" } else { "Enigma morning check" };
                let exec = entry(verb, extra).iter().map(|w| unit_word(w, true)).collect::<Vec<_>>().join(" ");
                files.push((units.join(format!("enigma-{name}.service")), format!("[Unit]\nDescription={what}\n\n[Service]\nType=oneshot\nEnvironment={path}\nExecStart={exec}\n")));
                // only the night catches up on a missed time: a check that fired with it would find the night unfinished
                let catch_up = if name == "night" { "Persistent=true\n" } else { "" };
                files.push((units.join(format!("enigma-{name}.timer")), format!("[Unit]\nDescription={what}\n\n[Timer]\nOnCalendar=*-*-* {}:00\n{catch_up}\n[Install]\nWantedBy=timers.target\n", clock(at))));
            }
            let timers = ["enigma-night.timer", "enigma-morning.timer"].map(String::from);
            let with = |words: &[&str]| -> Vec<String> { [sc.as_str(), "--user"].iter().chain(words).map(|w| w.to_string()).chain(timers.iter().cloned()).collect() };
            NightPlan { files, load: vec![vec![sc.clone(), "--user".into(), "daemon-reload".into()], with(&["enable", "--now"])], unload: vec![with(&["disable", "--now"])] }
        }
        System::Windows => {
            let st = config::var("ENIGMA_SCHTASKS").unwrap_or_else(|| "schtasks".into());
            let task = |name: &str| if name == "night" { "Enigma night" } else { "Enigma morning check" };
            let word = |w: &str| w.to_string();
            NightPlan {
                files: vec![],
                load: entries.iter().map(|(name, verb, extra, at)| vec![st.clone(), word("/Create"), word("/TN"), word(task(name)), word("/SC"), word("DAILY"), word("/ST"), clock(*at), word("/TR"), task_command(n, verb, extra), word("/F")]).collect(),
                unload: entries.iter().map(|(name, ..)| vec![st.clone(), word("/Delete"), word("/TN"), word(task(name)), word("/F")]).collect(),
            }
        }
    }
}

/// The night job's extra words, read with `enigma-night run`'s own parser.
#[derive(clap::Parser)]
#[command(no_binary_name = true, disable_help_flag = true)]
struct Extra {
    #[command(flatten)]
    args: crate::night_run::Args,
}

/// The words `morning` takes of the extra ones; Err is the refusal.
fn morning_words(extra: &[String]) -> Result<(crate::night_run::Args, Vec<String>), String> {
    use clap::Parser;
    let args = Extra::try_parse_from(extra).map_err(|e| e.render().to_string().lines().next().unwrap_or_default().trim_start_matches("error: ").to_string())?.args;
    let night = &args.night;
    let shared = [("--state-dir", &night.state_dir), ("--bin", &night.bin), ("--home", &night.home), ("--alert", &night.alert)];
    let paths = shared.iter().copied().chain([("--lock", &args.lock), ("--root", &args.root), ("--snapshot-home", &args.snapshot_home)]);
    if let Some((option, _)) = paths.filter_map(|(o, p)| Some((o, p.as_ref()?))).find(|(_, p)| !p.is_absolute()) {
        return Err(format!("{option} must be a full path: a scheduled job does not start in your folder"));
    }
    if let Some(line) = crate::snapshot::refusal(args.keep, &args.file) {
        return Err(line);
    }
    let words = shared.iter().filter_map(|(o, p)| Some([o.to_string(), p.as_ref()?.display().to_string()])).flatten().collect();
    Ok((args, words))
}

fn night_program(exe: &Path) -> PathBuf {
    exe.with_file_name(if cfg!(windows) { "enigma-night.exe" } else { "enigma-night" })
}

/// The folders the night job writes into, which a staged build must not find in the live home (01 §10).
fn night_folders(home: &Path) -> crate::error::Result<()> {
    ["Library/LaunchAgents", ".enigma-mcp", ".config/systemd/user"].iter().try_for_each(|d| config::refuse_live(&home.join(d)))
}

/// install / print of the night job (37 §4); returns the exit code.
pub fn install_night(job: &Job, vault: &Path, at: (u32, u32), extra: &[String]) -> u8 {
    let system = System::here();
    let (args, morning) = match morning_words(extra) {
        Ok(read) => read,
        Err(why) => return refuse(why),
    };
    let program = night_program(job.exe);
    if !program.is_file() {
        return refuse(format!("{} is not there; the night job needs enigma-night beside enigma-mcp", program.display()));
    }
    let home = config::home();
    let root = match night_folders(&home).and_then(|()| config::open_root(vault)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let n = NightJob { home: &home, program: &program, vault: &root, at, run: extra, morning: &morning };
    if [&program, &root, &home].iter().any(|p| p.to_str().is_none()) {
        return refuse("a path that is not valid UTF-8 cannot be scheduled".into());
    }
    let shown_words = [program.display().to_string(), root.display().to_string(), home.display().to_string()];
    // U+FFFE and U+FFFF are no control characters, but no property list may hold them
    if shown_words.iter().chain(extra).any(|w| w.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))) {
        return refuse("a path with a line break or another control character cannot be scheduled".into());
    }
    if system == System::Windows {
        if shown_words.iter().chain(extra).any(|w| w.contains('"')) {
            return refuse("a path or argument with a double quote in it cannot be put in a Windows task".into());
        }
        // shortcut: refused because Task Scheduler may expand %NAME% and has no escape for it; allow it once a real run shows a lone % is kept
        if shown_words[..2].iter().chain(extra).any(|w| w.contains('%')) {
            return refuse("a path or argument with a percent sign in it cannot be put in a Windows task".into());
        }
        let longest = task_command(&n, "morning", &morning).chars().count().max(task_command(&n, "run", extra).chars().count());
        if longest > TASK_COMMAND_MAX {
            return refuse(format!("the task's command would be {longest} characters; Task Scheduler takes at most {TASK_COMMAND_MAX}: use shorter paths"));
        }
    }
    let v = root.display();
    let word = crate::mcp_sync::quote_word(&v.to_string());
    if system == System::Mac
        && let Some(folder) = protected(&root, &home)
    {
        eprintln!(
            "warning: {v} is in a folder macOS protects ({}); a launchd job can read it only after you grant Full Disk Access to {} (System Settings > Privacy & Security > Full Disk Access), otherwise the scheduled run fails with \"cannot read vault (macOS privacy)\"",
            folder.display(),
            program.display()
        );
    }
    let state = args.night.state_dir.clone().map_or_else(|| config::derived_state_dir(&root), Ok);
    if !state.is_ok_and(|st| librarian::state_path(&st).exists()) {
        eprintln!(
            "warning: no Librarian sweep has run on this vault yet; the night's sweep will refuse until you run \"enigma-mcp librarian {word} --dry-run\", review the report, then run \"enigma-mcp librarian {word} --confirm-first-run --max-moves 0\""
        );
    }
    if system == System::Mac
        && let Some(other) = ["index", "librarian"].into_iter().find(|j| plist(&home, j).exists())
    {
        return refuse(format!(
            "{} is already installed ({}); the night job includes the sweep. Remove it first with: enigma-mcp schedule uninstall --job {other}",
            label(other),
            plist(&home, other).display()
        ));
    }
    let plan = night_plan(system, &n);
    // a file that is there but cannot be read is not an absent one
    let read = |p: &PathBuf| match fs::read(p) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("IoError: {e}: {}", p.display())),
    };
    let existing: Vec<Option<Vec<u8>>> = match plan.files.iter().map(|(p, _)| read(p)).collect() {
        Ok(existing) => existing,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let any = existing.iter().any(Option::is_some);
    let differs = plan.files.iter().zip(&existing).find(|((_, text), on_disk)| on_disk.as_deref().is_some_and(|d| d != text.as_bytes()));
    let same = !plan.files.is_empty() && plan.files.iter().zip(&existing).all(|((_, text), on_disk)| on_disk.as_deref() == Some(text.as_bytes()));
    if !job.force {
        if same {
            println!("already installed: {}", plan.files[0].0.display());
            return 0;
        }
        if let Some(((p, _), _)) = differs {
            return refuse(format!("{} exists and differs from what this command would install; re-run with --force to replace it", p.display()));
        }
    }
    if job.dry_run {
        for (p, text) in &plan.files {
            println!("{text}");
            println!("# would write {}", p.display());
        }
        for cmd in plan.unload.iter().filter(|_| any).chain(&plan.load) {
            println!("# would run: {}", shown(cmd));
        }
        return 0;
    }
    if any {
        for cmd in &plan.unload {
            let _ = launch(cmd); // may not be loaded
        }
    }
    let written = plan.files.iter().try_for_each(|(p, text)| -> std::io::Result<()> {
        fs::create_dir_all(p.parent().unwrap_or(&home))?;
        fs::write(p, text)
    });
    // a half-made install would be called installed by the next run: what was loaded is unloaded, what was written removed
    let undo = |what: String| -> u8 {
        for cmd in &plan.unload {
            let _ = launch(cmd);
        }
        for (p, _) in &plan.files {
            let _ = fs::remove_file(p);
        }
        eprintln!("error: {what}; the night is not scheduled: fix that, then install again");
        1
    };
    // launchd does not create the log folder
    if let Err(e) = written.and_then(|()| if system == System::Mac { fs::create_dir_all(home.join(".enigma-mcp")) } else { Ok(()) }) {
        return undo(format!("IoError: {e}"));
    }
    for cmd in &plan.load {
        if let Err(why) = launch(cmd) {
            return undo(format!("{} failed {why}", shown(cmd)));
        }
    }
    for (p, _) in &plan.files {
        println!("installed: {}", p.display());
    }
    println!("scheduled: the night at {}, the morning check at {}", clock(at), clock(morning_of(at)));
    if system == System::Linux {
        println!("{LINGER}");
    }
    0
}

/// uninstall of the night job (37 §4); a clean no-op when nothing is installed.
pub fn uninstall_night(job: &Job) -> u8 {
    let (system, home) = (System::here(), config::home());
    if let Err(e) = night_folders(&home) {
        eprintln!("error: {e}");
        return 1;
    }
    // the paths and the unload commands do not depend on what the entries run
    let plan = night_plan(system, &NightJob { home: &home, program: Path::new(""), vault: Path::new(""), at: (0, 0), run: &[], morning: &[] });
    let present: Vec<&PathBuf> = plan.files.iter().map(|(p, _)| p).filter(|p| p.exists()).collect();
    if system != System::Windows && present.is_empty() {
        println!("not installed: night");
        return 0;
    }
    let reload: Vec<Vec<String>> = if system == System::Linux { plan.load[..1].to_vec() } else { vec![] };
    if job.dry_run {
        for cmd in &plan.unload {
            println!("# would run: {}", shown(cmd));
        }
        for p in &present {
            println!("# would remove {}", p.display());
        }
        for cmd in &reload {
            println!("# would run: {}", shown(cmd));
        }
        return 0;
    }
    let mut code = 0;
    for cmd in &plan.unload {
        // Task Scheduler answers alike for a task that is not there and one it does not let go of, so it is asked
        let there = || system == System::Windows && launch(&[cmd[0].as_str(), "/Query", "/TN", cmd[3].as_str()].map(String::from)).is_ok();
        match launch(cmd) {
            Ok(()) => println!("unloaded: {}", cmd.last().map_or("", String::as_str)),
            Err(why) if there() => {
                eprintln!("error: {} failed {why}; the task is still scheduled", shown(cmd));
                code = 1;
            }
            Err(why) => eprintln!("warning: {} failed {why}; it was probably not scheduled", shown(cmd)),
        }
    }
    for p in present {
        match fs::remove_file(p) {
            Ok(()) => println!("removed: {}", p.display()),
            Err(e) => {
                eprintln!("error: IoError: {e}: {}", p.display());
                code = 1;
            }
        }
    }
    for cmd in &reload {
        if let Err(why) = launch(cmd) {
            eprintln!("warning: {} failed {why}", shown(cmd));
        }
    }
    code
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_refusal_names_the_night_script_wn_01() {
        assert!(super::NOT_ON_WINDOWS.contains("on Windows, schedule the whole night: enigma-mcp schedule install --job night <vault>"));
    }
}
