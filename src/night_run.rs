//! The night run (37 §3): what `dev/night/librarian-nightly.sh` does (17 §3.2), in the program. Each step is the
//! child command the script starts, so a step's memory is given back before the next one begins.
use crate::night;
use crate::snapshot;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What `run` and `morning` share on the command line (37 §3).
#[derive(clap::Args, Clone, Default)]
pub struct Shared {
    #[arg(long)]
    pub state_dir: Option<PathBuf>,
    /// The installed enigma-mcp; without it, the one beside this program
    #[arg(long)]
    pub bin: Option<PathBuf>,
    /// The folder of nightly.log and the stamps; without it, `night` in the state folder
    #[arg(long)]
    pub home: Option<PathBuf>,
    /// A program run with the alert's text as its one argument whenever the exit is not 0
    #[arg(long)]
    pub alert: Option<PathBuf>,
}

/// What `run` takes besides the vault (37 §3); `schedule` reads the night job's extra words with it (37 §4).
#[derive(clap::Args, Clone)]
pub struct Args {
    #[command(flatten)]
    pub night: Shared,
    /// Where the lock folder is made
    #[arg(long)]
    pub lock: Option<PathBuf>,
    /// The snapshot folder: outside the vault and outside any synced folder
    #[arg(long)]
    pub root: Option<PathBuf>,
    /// How many dated days of snapshots to keep
    #[arg(long, default_value_t = 14)]
    pub keep: usize,
    /// The folder the agent settings files are relative to
    #[arg(long)]
    pub snapshot_home: Option<PathBuf>,
    /// An agent settings file to copy, relative to that folder; login and credential files are refused
    #[arg(long)]
    pub file: Vec<String>,
    /// How many notes the sweep may move
    #[arg(long, default_value_t = 0)]
    pub max_moves: u32,
    /// Leave the cloud stages out
    #[arg(long)]
    pub no_stages: bool,
    /// Leave the embedding step out
    #[arg(long)]
    pub no_embed: bool,
    /// The steps' deadline, minutes after the start
    #[arg(long, default_value_t = 55)]
    pub minutes: u64,
    /// The hearing step's own cap, minutes after it starts
    #[arg(long, default_value_t = 30)]
    pub hear_minutes: u64,
    /// Leave the hearing step out
    #[arg(long)]
    pub no_hear: bool,
}

impl Args {
    /// The arguments of a morning check, which runs no step.
    pub fn of(night: Shared) -> Args {
        Args { night, lock: None, root: None, keep: 14, snapshot_home: None, file: vec![], max_moves: 0, no_stages: true, no_embed: true, minutes: 55, hear_minutes: 30, no_hear: true }
    }
}

pub struct Run {
    pub vault: PathBuf,
    pub state: PathBuf,
    /// The folder of nightly.log and the stamps.
    pub home: PathBuf,
    pub lock: PathBuf,
    /// The installed `enigma-mcp`, which runs the settings check and the sweep.
    pub bin: PathBuf,
    /// The `enigma-night` that runs the stages, the embedding and the stop.
    pub night_bin: PathBuf,
    pub snapshot: snapshot::Settings,
    /// A program run with the alert's text as its one argument whenever the night exits non-zero.
    pub alert: Option<PathBuf>,
    pub max_moves: u32,
    pub stages: bool,
    pub embed: bool,
    /// The steps' deadline, minutes after the start.
    pub minutes: u64,
    /// The hearing step's cap, minutes after it starts; None leaves the step out (37 §5).
    pub hear: Option<u64>,
}

/// The lock's default place: the script's own, so a night of the script and a night of the program shut each other out.
pub fn default_lock() -> PathBuf {
    if cfg!(windows) { std::env::temp_dir().join("enigma-librarian.lock") } else { PathBuf::from("/tmp/enigma-librarian.lock") }
}

fn epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// One line for an event: to standard output and to nightly.log, with the clock in front.
struct Log(PathBuf);

impl Log {
    fn say(&self, text: &str) {
        let line = format!("[{}] {text}", crate::text::now().strftime("%Y-%m-%d %H:%M:%S"));
        println!("{line}");
        self.raw(&format!("{line}\n"));
    }

    fn raw(&self, text: &str) {
        if let Ok(mut f) = self.file() {
            let _ = f.write_all(text.as_bytes());
        }
    }

    fn file(&self) -> std::io::Result<std::fs::File> {
        std::fs::OpenOptions::new().create(true).append(true).open(&self.0)
    }
}

/// The lock while this run holds it: at the end it is removed only while its pid is the run's own (17 §3.2 step 4).
struct Held<'a>(&'a Path);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        if std::fs::read_to_string(self.0.join("pid")).is_ok_and(|pid| pid.trim() == std::process::id().to_string()) {
            unlock(self.0);
        }
    }
}

/// Removes the lock: its pid file, then the folder. A folder that holds anything else is not a lock and is left as
/// it is: nothing here removes a folder with what is in it.
fn unlock(lock: &Path) -> bool {
    if !lock.is_dir() {
        return true;
    }
    let other = std::fs::read_dir(lock).map_or(true, |entries| entries.flatten().any(|e| e.file_name() != "pid"));
    if other {
        return false;
    }
    let _ = std::fs::remove_file(lock.join("pid"));
    std::fs::remove_dir(lock).is_ok()
}

/// Was a program made (Windows FILETIME: units of 100 ns since 1601) clearly after this time?
pub fn made_after(filetime: u64, at: SystemTime) -> bool {
    UNIX_EPOCH + Duration::from_nanos(filetime.saturating_sub(116_444_736_000_000_000) * 100) > at + Duration::from_secs(1)
}

/// Was the lock's pid given to another program since? Then the night that wrote it is gone. On Windows only: there the
/// temporary folder, and a lock left in it, outlives a restart.
fn taken_over(pid: u32, file: &Path) -> bool {
    #[cfg(windows)]
    {
        let wrote = std::fs::metadata(file).and_then(|m| m.modified());
        matches!((crate::helper::started(pid), wrote), (Some(born), Ok(wrote)) if made_after(born, wrote))
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, file);
        false
    }
}

/// Takes the lock, or says why the night is skipped: (the log's line, the alert's text).
fn take_lock(lock: &Path) -> Result<(), (String, &'static str)> {
    if std::fs::create_dir(lock).is_err() {
        let pid = std::fs::read_to_string(lock.join("pid")).unwrap_or_default().trim().to_string();
        if pid.parse().is_ok_and(|pid| crate::helper::alive(pid) && !taken_over(pid, &lock.join("pid"))) {
            return Err((format!("another sweep (pid {pid}) is running; skipped"), "Enigma night: skipped, another sweep is running"));
        }
        // a lock with no pid yet is one being made (the folder, then the pid): live until it is a minute old
        let young = std::fs::metadata(lock).and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age <= Duration::from_secs(60)));
        if pid.is_empty() && young {
            return Err(("a lock without a pid, made under a minute ago; skipped".into(), "Enigma night: skipped, another sweep is starting"));
        }
        if !unlock(lock) {
            return Err(("NIGHT_LOCK is not a lock folder; skipped".into(), "Enigma night: skipped, NIGHT_LOCK is not a lock folder (it holds more than a pid file)"));
        }
        if std::fs::create_dir(lock).is_err() {
            return Err(("lock race; skipped".into(), "Enigma night: skipped, lost the lock"));
        }
    }
    // a lock left without a pid would let a second night work beside this one
    if std::fs::write(lock.join("pid"), format!("{}\n", std::process::id())).is_err() {
        unlock(lock);
        return Err(("the lock's pid could not be written; skipped".into(), "Enigma night: skipped, the lock's pid could not be written"));
    }
    Ok(())
}

/// The finding of the settings check (17 §3.2 step 6): only these exact answers are one.
fn finding(stdout: &str) -> Option<String> {
    let answer = stdout.trim_end_matches('\n');
    match answer {
        "switches.json was damaged; the last good copy was put back" => Some("the settings file was damaged; the last good copy was put back, but no note goes to an agent until extractor_lane is set again".into()),
        "switches.json is damaged and there is no good copy to put back; the defaults are in use" => Some("the settings file is damaged and there is no good copy to put back; the defaults are in use".into()),
        "switches.json is damaged and could not be put back; the last good copy is in use" => Some("the settings file is damaged and could not be put back; the last good copy is in use".into()),
        _ => {
            let n = answer.strip_prefix("switches.json is not damaged; nothing was changed\nsettings not allowed: ")?;
            (!n.is_empty() && n != "0" && n.bytes().all(|b| b.is_ascii_digit())).then(|| format!("{n} setting(s) in the settings file are not allowed and stay at their default"))
        }
    }
}

/// A step of the night program, its output into the log: its exit code, or nothing when it could not be started.
fn step(r: &Run, log: &Log, args: &[&str]) -> Option<i32> {
    let out = log.file().ok()?;
    let status = Command::new(&r.night_bin).args(args).stdin(Stdio::null()).stdout(out.try_clone().ok()?).stderr(out).status().ok()?;
    // a step that a signal ended has no code: 128 and the signal, as a shell shows it
    Some(status.code().unwrap_or_else(|| signal_of(&status)))
}

#[cfg(unix)]
fn signal_of(status: &std::process::ExitStatus) -> i32 {
    128 + std::os::unix::process::ExitStatusExt::signal(status).unwrap_or(0)
}

#[cfg(not(unix))]
fn signal_of(_: &std::process::ExitStatus) -> i32 {
    1
}

/// The sweep: its exit code and everything it wrote, standard error among standard output as it came.
fn sweep(r: &Run) -> (i32, String) {
    let run = || -> std::io::Result<(i32, String)> {
        let (mut reader, writer) = std::io::pipe()?;
        let mut cmd = Command::new(&r.bin);
        cmd.arg("librarian").arg(&r.vault).args(["--max-moves", &r.max_moves.to_string()]);
        cmd.env("ENIGMA_VAULT_PATH", &r.vault).env("ENIGMA_STATE_DIR", &r.state);
        for (name, value) in [("ENIGMA_EXTRACTOR", "claude"), ("ENIGMA_EXTRACTOR_NO_TOOLS", "1")] {
            if std::env::var_os(name).is_none_or(|v| v.is_empty()) {
                cmd.env(name, value);
            }
        }
        let mut child = cmd.stdin(Stdio::null()).stdout(writer.try_clone()?).stderr(writer).spawn()?;
        // the command keeps its own copies of the pipe's writing end until it is dropped
        drop(cmd);
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut out)?;
        let status = child.wait()?;
        Ok((status.code().unwrap_or_else(|| signal_of(&status)), String::from_utf8_lossy(&out).into_owned()))
    };
    run().unwrap_or_else(|e| (127, format!("{}: {e}\n", r.bin.display())))
}

/// Is this path a program that can be started (the script's `-x`)?
fn is_program(path: &Path) -> bool {
    #[cfg(unix)]
    let runs = |m: &std::fs::Metadata| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runs = |_: &std::fs::Metadata| true;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && runs(&m))
}

/// Ends the night: the alert program gets the text of every exit that is not 0 (17 §3.2 step 10).
fn finish(r: &Run, code: u8, text: &str) -> u8 {
    if let Some(alert) = r.alert.as_ref().filter(|_| code != 0)
        && let Err(e) = Command::new(alert).arg(text).stdin(Stdio::null()).status()
    {
        Log(r.home.join("nightly.log")).say(&format!("the alert program did not start ({e}): {}", alert.display()));
    }
    code
}

/// run(settings) (37 §3): the night, and its exit code.
pub fn run(r: &Run) -> u8 {
    let started = epoch();
    let _ = std::fs::create_dir_all(&r.home);
    let log = Log(r.home.join("nightly.log"));
    // kept here too: a second run that starts (and then skips) rewrites the stamp, which must not move this run's deadline
    let _ = std::fs::write(r.home.join("night-started.stamp"), format!("{started}\n"));
    log.say("librarian-nightly start");
    if std::fs::read_dir(&r.vault).is_err() {
        log.say("cannot read vault");
        return finish(r, 2, "Enigma night: cannot read the vault");
    }
    // before the lock and skip checks, so a skipped night still backs up
    let taken = snapshot::take(&r.snapshot, &crate::text::now());
    for line in &taken.err {
        log.raw(&format!("{line}\n"));
    }
    let Some(snap) = taken.out.filter(|_| taken.code == 0) else {
        log.say("snapshot failed; no sweep");
        return finish(r, 5, "Enigma night: the snapshot failed, so the sweep did not run");
    };
    log.say(&format!("snapshot {snap}"));
    if let Err((line, alert)) = take_lock(&r.lock) {
        log.say(&line);
        return finish(r, 3, alert);
    }
    let _held = Held(&r.lock);
    if crate::nightly::index_running() {
        log.say("indexer running; skipped");
        return finish(r, 3, "Enigma night: skipped, an index run is in progress");
    }
    let (manifest, pre) = (r.state.join("manifest.json"), r.home.join("failures.pre-run.json"));
    // a copy left by an earlier night must never be put back, so it goes before the new one is written
    let _ = std::fs::remove_file(&pre);
    if night::save_failures(&manifest, &pre).is_err() {
        log.say("could not save the pre-run failure records");
    }
    // the settings file first: a damaged one is put back before the sweep reads it. Only its standard output is read.
    let answer = Command::new(&r.bin).args(["switch", "--restore"]).env("ENIGMA_VAULT_PATH", &r.vault).env("ENIGMA_STATE_DIR", &r.state).stdin(Stdio::null()).stderr(Stdio::null()).output();
    let settings = answer.ok().and_then(|o| finding(&String::from_utf8_lossy(&o.stdout)));
    if let Some(found) = &settings {
        log.say(found);
    }
    let (rc, out) = sweep(r);
    let noise = ["HTTP", "Batches", "Loading", "Redirects", "offline"];
    log.raw(&out.lines().filter(|l| !noise.iter().any(|word| l.contains(word))).map(|l| format!("{l}\n")).collect::<String>());
    // no numbers at all means the result could not be read: that is not a clean night
    let (processed, failed, errors) = night::outcome(&out).unwrap_or((0, 0, true));
    let (mut code, mut outage, mut text) = (0u8, false, String::new());
    // every note tried failed for a reason outside the notes: the tries are put back so no note is set aside for it
    if processed == 0 && night::take_back(&manifest, &pre) {
        (code, outage) = (4, true);
        text = format!("Enigma night: all {failed} notes failed (outage?). No note lost a try.");
    }
    if rc != 0 || errors {
        code = 1;
        text = "Enigma night: the sweep reported an error (see nightly.log)".into();
    }
    let _ = night::stamp(&r.home, &manifest, i32::from(code), processed, failed, outage, epoch());
    log.say(&format!("librarian-nightly done rc={code} processed={processed} failed={failed} outage={outage}"));
    // decided here, after the sweep's stamp and before the steps, whose own code 6 must not replace this text
    let found = code == 0 && settings.is_some();
    if let Some(what) = settings.filter(|_| found) {
        (code, text) = (6, format!("Enigma night: {what}"));
    }
    let mut attention = |step: &str| {
        if code == 0 {
            (code, text) = (6, format!("Enigma night: the {step} step needs attention (see nightly.log)"));
        } else if found {
            text.push_str(&format!("; the {step} step also needs attention (see nightly.log)"));
        }
    };
    let (vault, state) = (r.vault.to_string_lossy(), r.state.to_string_lossy());
    let deadline = (started + r.minutes * 60).to_string();
    let program = is_program(&r.night_bin);
    // the stages step runs before the embedding step, which keeps its minutes (20 §5)
    if r.stages && program {
        let src = step(r, &log, &["stages", &vault, "--state-dir", &state, "--deadline", &deadline]).unwrap_or(127);
        log.say(&format!("stages step rc={src}"));
        if src != 0 && src != 3 {
            attention("stages");
        }
    } else if r.stages {
        log.say("stages step: ENIGMA_NIGHT_BIN is not a program");
        attention("stages");
    }
    // the embedding step runs last: the sweep's result is already written, so the step can never change it
    if r.embed && !program {
        log.say("embedding step: ENIGMA_NIGHT_BIN is not a program");
        attention("embedding");
    } else if r.embed {
        let erc = step(r, &log, &["embed", &vault, "--state-dir", &state, "--deadline", &deadline]).unwrap_or(127);
        log.say(&format!("embedding step rc={erc}"));
        // a step that was killed cannot stop its own model server; after exit 3 the server is the other run's (20 §5)
        if erc != 3 {
            let _ = step(r, &log, &["stop", &vault, "--state-dir", &state]);
        }
        if (10..=14).contains(&erc) {
            attention("embedding");
        }
    }
    // the hearing step is the last: this night's model server is stopped, so the speech model has the memory (37 §5)
    if let Some(minutes) = r.hear.filter(|_| program) {
        let deadline = (epoch() + minutes * 60).to_string();
        let hrc = step(r, &log, &["transcribe", &vault, "--state-dir", &state, "--deadline", &deadline]).unwrap_or(127);
        log.say(&format!("hearing step rc={hrc}"));
        // ended by its guard or killed: every clip heard so far is kept, and the rest waits for the next night
        if hrc != 0 && hrc != crate::helper::GUARD_EXIT && hrc < 128 {
            attention("hearing");
        }
    } else if r.hear.is_some() {
        log.say("hearing step: ENIGMA_NIGHT_BIN is not a program");
        attention("hearing");
    }
    finish(r, code, &text)
}

/// morning(settings) (37 §4): the morning check's lines, and its exit code.
pub fn morning(r: &Run) -> u8 {
    let reasons = night::morning(&r.home, epoch());
    if reasons.is_empty() {
        return 0;
    }
    let _ = std::fs::create_dir_all(&r.home);
    let log = Log(r.home.join("nightly.log"));
    for reason in &reasons {
        log.say(&format!("morning check: {reason}"));
    }
    let quote = |p: &Path| crate::mcp_sync::quote_word(&p.to_string_lossy());
    println!("To retry: ENIGMA_VAULT_PATH={} ENIGMA_STATE_DIR={} {} index {} --retry-failures", quote(&r.vault), quote(&r.state), quote(&r.bin), quote(&r.vault));
    finish(r, 1, &format!("Enigma morning check: {}", reasons.join(";")))
}
