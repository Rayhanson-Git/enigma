//! `enigma-night`: the night program beside the MCP server (20 §4).
use clap::{Parser, Subcommand};
use enigma_mcp::error::{Kind, Result};
use enigma_mcp::attachments;
use enigma_mcp::helper;
use enigma_mcp::media::Tools;
use enigma_mcp::night_embed::{self, Health, Options};
use enigma_mcp::vault::Vault;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

const ATTENDED_MINUTES: u64 = 55;
/// What `embed` and `stages` print under `lite` (20 §4): no model server, no store, no cloud stage.
const LITE: &str = "lite: nothing to do";
/// The time the new keys' vectors and the self-test share from the EG2 slice when the cloud stages ran up to
/// their stop (27 §6, 31 §7).
const PAST_STOP: Duration = Duration::from_secs(120);

/// Enigma's night program: local embedding of the vault, and the attended attachment sort.
#[derive(Parser)]
#[command(name = "enigma-night", version, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Embed what the passage store is missing
    Embed {
        vault: PathBuf,
        #[arg(long)]
        state_dir: Option<PathBuf>,
        /// Absolute deadline, seconds since the epoch; handed down by the night script
        #[arg(long)]
        deadline: Option<u64>,
        /// A run by hand, outside the scheduled night
        #[arg(long)]
        attended: bool,
        /// Deadline of an attended run, minutes from now
        #[arg(long)]
        minutes: Option<u64>,
        /// Text only: the media file is not loaded
        #[arg(long)]
        text_only: bool,
    },
    /// The night's cloud stages: re-read, search keys, captions (27 §6)
    Stages {
        vault: PathBuf,
        #[arg(long)]
        state_dir: Option<PathBuf>,
        #[arg(long)]
        deadline: Option<u64>,
        #[arg(long)]
        attended: bool,
        #[arg(long)]
        minutes: Option<u64>,
    },
    /// The owner's look at the pictures that wait (27 §7.4): with no code, where the page is; with the page's code, the answers
    Look {
        vault: PathBuf,
        /// The code that stands on the page
        code: Option<String>,
        #[arg(long)]
        state_dir: Option<PathBuf>,
    },
    /// Hear the voice clips that have no transcript yet (36 §5)
    Transcribe {
        vault: PathBuf,
        #[arg(long)]
        state_dir: Option<PathBuf>,
        #[arg(long)]
        deadline: Option<u64>,
        #[arg(long)]
        attended: bool,
        #[arg(long)]
        minutes: Option<u64>,
    },
    /// The night: snapshot, sweep, stages, embedding (37 §3)
    Run {
        vault: PathBuf,
        #[command(flatten)]
        args: enigma_mcp::night_run::Args,
    },
    /// The morning check: did the night finish, and was a note set aside (37 §3)
    Morning {
        vault: PathBuf,
        #[command(flatten)]
        night: enigma_mcp::night_run::Shared,
    },
    /// Back up the vault, the state folder and named agent settings files (37 §2)
    Snapshot {
        #[command(subcommand)]
        action: Snap,
    },
    /// Stop a leftover model server
    Stop {
        vault: PathBuf,
        #[arg(long)]
        state_dir: Option<PathBuf>,
    },
    /// Sort an export's loose files into one folder per conversation (dry run unless --apply)
    Attachments {
        vault: PathBuf,
        /// The export folder, vault-relative
        #[arg(long)]
        export: String,
        /// A JSON listing of the vault whose paths must follow the files, vault-relative
        #[arg(long)]
        catalog: Vec<String>,
        #[arg(long)]
        state_dir: Vec<PathBuf>,
        #[arg(long)]
        apply: bool,
        /// Put the last sort back
        #[arg(long)]
        undo: bool,
    },
    /// Count the Markdown links that resolve and that do not
    Links {
        vault: PathBuf,
        /// Print every link that does not resolve
        #[arg(long)]
        list: bool,
    },
}

/// The staged guard (01 §10) for what a snapshot reads whole and where it writes; a no-op for an installed program.
fn refuse_live(s: &enigma_mcp::snapshot::Settings) -> Result<()> {
    use enigma_mcp::config::{refuse_live, refuse_live_tree};
    // no state folder is known for a vault that cannot be read
    [&s.vault, &s.state].into_iter().filter(|p| !p.as_os_str().is_empty()).try_for_each(|p| refuse_live_tree(p))?;
    refuse_live(&s.root)
}

/// The settings of a night run or a morning check (37 §3). A vault that cannot be read still gets its lines.
fn night_settings(vault: PathBuf, args: enigma_mcp::night_run::Args) -> Result<enigma_mcp::night_run::Run> {
    use enigma_mcp::{config, night_run, snapshot::Settings};
    let night_run::Args { night, lock, root, keep, snapshot_home: home, file: files, max_moves, no_stages, no_embed, minutes, hear_minutes, no_hear } = args;
    let me = std::env::current_exe().unwrap_or_default();
    // no state folder is derived for a vault that cannot be read: the night says so and exits 2 before using one
    // one that cannot be made keeps its name, so that each step fails on it and none takes another folder
    let place = |v: Vault| config::var("ENIGMA_STATE_DIR").map(PathBuf::from).or_else(|| config::derived_state_dir(&v.root).ok());
    let state = night.state_dir.or_else(|| Vault::open(&vault).ok().and_then(place)).unwrap_or_default();
    let snapshot = Settings {
        vault: vault.clone(),
        state: state.clone(),
        root: root.unwrap_or_else(|| config::home().join(".enigma-snapshots")),
        keep,
        home: home.unwrap_or_else(config::home),
        files: if files.is_empty() { enigma_mcp::snapshot::FILES.map(String::from).to_vec() } else { files },
    };
    refuse_live(&snapshot)?;
    // a folder that is not there yet is made owner-only (01 §4); one that cannot be made fails in each step
    if !state.as_os_str().is_empty()
        && let Err(e) = config::make_state_dir(&state)
    {
        eprintln!("enigma-night: the state folder cannot be made: {e}");
    }
    let home = night.home.unwrap_or_else(|| state.join("night"));
    config::refuse_live(&home)?;
    Ok(night_run::Run {
        home,
        lock: lock.unwrap_or_else(night_run::default_lock),
        bin: night.bin.unwrap_or_else(|| me.with_file_name(if cfg!(windows) { "enigma-mcp.exe" } else { "enigma-mcp" })),
        night_bin: config::var("ENIGMA_NIGHT_BIN").map_or(me, PathBuf::from),
        alert: night.alert,
        vault,
        state,
        snapshot,
        max_moves,
        stages: !no_stages,
        embed: !no_embed,
        minutes,
        hear: (!no_hear).then_some(hear_minutes),
    })
}

#[derive(Subcommand)]
enum Snap {
    /// Take a snapshot and print its path
    Take {
        vault: PathBuf,
        #[arg(long)]
        state_dir: Option<PathBuf>,
        /// The snapshot folder: outside the vault and outside any synced folder
        #[arg(long)]
        root: Option<PathBuf>,
        /// How many dated days of snapshots to keep
        #[arg(long, default_value_t = 14)]
        keep: usize,
        /// The folder the agent settings files are relative to
        #[arg(long)]
        home: Option<PathBuf>,
        /// An agent settings file to copy, relative to the home; login and credential files are refused
        #[arg(long)]
        file: Vec<String>,
    },
    /// Put one file or folder of a snapshot back; without --apply it only shows what differs
    Restore {
        vault: PathBuf,
        /// A name printed by list, or latest
        name: String,
        /// vault, state or harness
        kind: String,
        /// The path inside that part
        rel: String,
        #[arg(long)]
        state_dir: Option<PathBuf>,
        #[arg(long)]
        root: Option<PathBuf>,
        /// The folder the agent settings files are relative to
        #[arg(long)]
        home: Option<PathBuf>,
        #[arg(long)]
        apply: bool,
    },
    /// Print the whole snapshots, oldest first
    List {
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Keep a snapshot whatever its age
    Pin {
        /// A name printed by list, or latest
        name: String,
        #[arg(long)]
        root: Option<PathBuf>,
    },
}

/// enigma-night snapshot (37 §2).
fn snapshot(action: Snap) -> Result<i32> {
    use enigma_mcp::snapshot::{self, Done, Settings};
    let root = |given: Option<PathBuf>| given.unwrap_or_else(|| enigma_mcp::config::home().join(".enigma-snapshots"));
    let Done { out, err, code } = match action {
        Snap::Take { vault, state_dir: given, root: at, keep, home, file } => {
            // the vault may be gone: the snapshot then says so itself, as the script does
            let state = match (given, Vault::open(&vault)) {
                (Some(dir), _) => dir,
                (None, Ok(v)) => state_dir(&v, None)?,
                (None, Err(_)) => PathBuf::new(),
            };
            let files = if file.is_empty() { snapshot::FILES.map(String::from).to_vec() } else { file };
            let settings = Settings { vault, state, root: root(at), keep, home: home.unwrap_or_else(enigma_mcp::config::home), files };
            refuse_live(&settings)?;
            snapshot::take(&settings, &enigma_mcp::text::now())
        }
        Snap::Restore { vault, name, kind, rel, state_dir: given, root: at, home, apply } => {
            // the vault may be gone, which is when a copy is wanted back; the state folder is then the one given
            let state = match (given, Vault::open(&vault)) {
                (Some(dir), _) => dir,
                (None, Ok(v)) => state_dir(&v, None)?,
                (None, Err(_)) => PathBuf::new(),
            };
            let settings = Settings { vault, state, root: root(at), keep: 1, home: home.unwrap_or_else(enigma_mcp::config::home), files: vec![] };
            refuse_live(&settings)?;
            snapshot::restore(&settings, &snapshot::Restore { name: &name, kind: &kind, rel: &rel, apply }, &enigma_mcp::text::now())
        }
        Snap::List { root: at } => Done { out: Some(snapshot::list(&root(at)).join("\n")).filter(|names| !names.is_empty()), err: vec![], code: 0 },
        Snap::Pin { name, root: at } => snapshot::pin(&root(at), &name),
    };
    for line in err {
        eprintln!("{line}");
    }
    if let Some(out) = out {
        println!("{out}");
    }
    Ok(i32::from(code))
}

fn attachments(vault: &Path, export: &str, catalogs: &[String], given: Vec<PathBuf>, apply: bool, undo: bool) -> Result<i32> {
    let v = Vault::open(vault)?;
    let states = if given.is_empty() { vec![state_dir(&v, None)?] } else { given.into_iter().map(|dir| state_dir(&v, Some(dir))).collect::<Result<_>>()? };
    let lines = match (undo, apply) {
        (true, _) => attachments::undo(&v, &states, apply)?,
        (false, true) => attachments::sort(&v, export, catalogs, &states, &enigma_mcp::text::now())?,
        (false, false) => {
            let mut lines = attachments::describe(&attachments::plan(&v, export, catalogs)?);
            lines.push("dry run: nothing was changed; add --apply to sort".into());
            lines
        }
    };
    for line in lines {
        println!("{line}");
    }
    Ok(0)
}

fn links(vault: &Path, list: bool) -> Result<i32> {
    let (table, broken) = attachments::link_table(&Vault::open(vault)?)?;
    println!("links: {} resolve, {} do not", table.len(), broken.len());
    for (note, target) in broken.iter().filter(|_| list) {
        println!("{note}: {target}");
    }
    Ok(0)
}

fn state_dir(vault: &Vault, given: Option<PathBuf>) -> Result<PathBuf> {
    let dir = match given {
        Some(dir) => {
            enigma_mcp::config::make_state_dir(&dir)?;
            dir
        }
        None => enigma_mcp::config::state_dir(Some(&vault.root))?,
    };
    // the night reads as the day does (24 §2): a note it cannot read is skipped, not an error
    enigma_mcp::guards::refresh(&dir);
    Ok(dir)
}

/// enigma-night stages (27 §6): the switched-on cloud stages in order, leaving the EG2 slice its minutes.
fn stages(vault: &Path, state: Option<PathBuf>, deadline: SystemTime) -> Result<i32> {
    use enigma_mcp::switches::Switches;
    let v = Vault::open(vault)?;
    let state = state_dir(&v, state)?;
    let sw = Switches::load(&state);
    let words_on = enigma_mcp::picture_words::on(&sw);
    // 36 §8.5: the pass that writes the pictures into the transcript notes or takes them out, as lines
    let picture_pass = |stop: SystemTime| match enigma_mcp::transcripts::picture_pass(&v, &state, enigma_mcp::models::speech_id(), stop) {
        Ok(Some(passed)) => (passed.lines(true), passed.odd + passed.unwritten == 0),
        Ok(None) => (vec!["picture notes: not written: the transcribe step is running".to_string()], false),
        Err(e) => (vec![format!("picture notes: {}", e.msg)], false),
    };
    // 27 §7.5: with the words of pictures switched off, they leave the notes and then none is kept; also under
    // lite and with `captions` off
    if !words_on {
        let (said, clean) = picture_pass(deadline.min(SystemTime::now() + PAST_STOP));
        for line in said {
            println!("{line}");
        }
        if clean && enigma_mcp::picture_words::forget(&state) {
            println!("picture words: the kept words were removed (they are switched off)");
        }
    }
    if sw.mode("mode") == "lite" {
        println!("{LITE}");
        return Ok(0);
    }
    let lock_path = state.join("stages.lock");
    // opened for reading too: a handle opened for appending only cannot be locked on Windows
    let lock = std::fs::OpenOptions::new().read(true).append(true).create(true).open(&lock_path).map_err(|e| enigma_mcp::error::Error::io(&e, &lock_path))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            println!("stages: another night or manual run is working; nothing done");
            return Ok(3);
        }
        // no other run holds it: an error, so the night's step is seen to need attention instead of looking held
        Err(std::fs::TryLockError::Error(e)) => return Err(enigma_mcp::error::Error::io(&e, &lock_path)),
    }
    let slice = sw.path("embed_minutes").and_then(|p| p.to_string_lossy().trim().parse::<u64>().ok()).unwrap_or(10);
    let until = deadline.checked_sub(Duration::from_secs(60 * slice)).unwrap_or(deadline);
    let now = enigma_mcp::text::now();
    let mut lines = vec![];
    if sw.on("profile_refresh") {
        // 28: the nightly focus, then the proposals that are due; first, so the re-read can never starve it (27 §6)
        let focus = enigma_mcp::lanes::stage_agent(&state).and_then(|c| enigma_mcp::focus::refresh(&v, &state, &c, &now));
        lines.push(focus.unwrap_or_else(|e| format!("focus: {}", e.msg)));
        match enigma_mcp::focus::apply(&v, &state, &now) {
            Ok(notices) => lines.extend(notices),
            Err(e) => lines.push(format!("proposals: {}", e.msg)),
        }
    }
    if sw.on("reread") {
        let line = enigma_mcp::lanes::extractor(None, &state).and_then(|ex| enigma_mcp::stages::reread(&v, &state, ex.as_ref(), until, &now));
        lines.push(line.unwrap_or_else(|e| format!("re-read: {}", e.msg)));
    }
    if sw.on("keys_stage") {
        let line = match enigma_mcp::lane::day_settings(&sw) {
            Err(f) => format!("keys: no model settings ({})", f.msg),
            Ok(s) => {
                let model = helper::model_id(&s);
                match enigma_mcp::lanes::stage_agent(&state).and_then(|c| enigma_mcp::keys::stage(&v, &state, &model, &c, until)) {
                    Ok(p) => format!("keys: {} calls, {} exchanges keyed, {} left{}", p.calls, p.keyed, p.left, p.stopped.map_or(String::new(), |s| format!(" ({s})"))),
                    Err(e) => format!("keys: {}", e.msg),
                }
            }
        };
        lines.push(line);
    }
    // the model server's work after the cloud stages: by their stop or, past it, from the EG2 slice (27 §6, 31 §7)
    let by = until.max(SystemTime::now() + PAST_STOP).min(deadline);
    if sw.on("keys_stage")
        && let Ok(s) = enigma_mcp::lane::day_settings(&sw)
    {
        // 27 §5: the new keys get their vectors now, with the night's model server
        let embedded = helper::start(&state, &s, helper::Load::Text, by).map_err(|f| f.to_string()).and_then(|h| {
            let n = enigma_mcp::keys::embed_missing(&state, &h, by).map_err(|e| e.msg);
            h.stop();
            n
        });
        lines.push(match embedded {
            Ok(n) => format!("keys embedded: {n}"),
            Err(why) => format!("keys not embedded: {why}"),
        });
    }
    if sw.on("self_test") {
        // 31 §7: probes from changed chats, with the night's model server; it only queues
        lines.push(match enigma_mcp::lane::day_settings(&sw) {
            Err(f) => format!("self-test: no model settings ({})", f.msg),
            Ok(s) => match helper::start(&state, &s, helper::Load::Text, by) {
                Err(f) => format!("self-test: no model server ({f})"),
                Ok(h) => {
                    let line = enigma_mcp::selftest::run(&v, &state, &h, by, &now.date().to_string()).unwrap_or_else(|e| format!("self-test: {}", e.msg));
                    h.stop();
                    line
                }
            },
        });
    }
    if sw.on("facts") {
        // 31 §2: the claims replayed into the ledger, no model call
        lines.push(enigma_mcp::facts::build(&v, &state, &now.date().to_string()).unwrap_or_else(|e| format!("facts: {}", e.msg)));
    }
    if sw.on("second_rating") {
        lines.push(enigma_mcp::focus::second_ratings(&state).unwrap_or_else(|e| format!("second ratings: {}", e.msg)));
    }
    if sw.on("repo_briefs") {
        let (written, failed) = enigma_mcp::briefs::build(&state);
        lines.push(format!("briefs: {written} written"));
        lines.extend(failed.into_iter().map(|why| format!("briefs: not written: {why}")));
    }
    if sw.on("code_memory") {
        lines.push(match enigma_mcp::code::build(&v, &state) {
            Ok((n, problems)) => format!("code memory: {n} mention(s){}", problems.iter().map(|p| format!("; {p}")).collect::<String>()),
            Err(e) => format!("code memory: {}", e.msg),
        });
    }
    if sw.on("captions") {
        let rows = enigma_mcp::lane::snapshot(&state).unwrap_or_default();
        let mut pictures: Vec<String> = rows.iter().filter(|r| r.kind == "image").map(|r| r.path.clone()).collect();
        pictures.dedup();
        // the gate's reader leads a process group of its own: a signal to this run ends it too (32 §2 step 6)
        enigma_mcp::documents::stop_on_signals();
        // the stages' stop or, when a stage ran up to it, 2 minutes of the EG2 slice (27 §6)
        let by = until.max(SystemTime::now() + PAST_STOP).min(deadline);
        lines.push(enigma_mcp::stages::gate_lists(&v, &state, &pictures, &enigma_mcp::picture_text::Reader::from_env(), by).unwrap_or_else(|e| format!("captions: {}", e.msg)));
    }
    if words_on {
        // after the gate: the words that stand tonight, into the notes (36 §8.5)
        lines.extend(picture_pass(until.max(SystemTime::now() + PAST_STOP).min(deadline)).0);
    }
    for l in &lines {
        println!("{l}");
    }
    Ok(0)
}

/// macOS reports 4 when memory pressure is critical; other systems are not asked.
fn pressure_critical() -> bool {
    let level = std::process::Command::new("sysctl").args(["-n", "kern.memorystatus_vm_pressure_level"]).output();
    cfg!(target_os = "macos") && level.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "4")
}

fn embed(vault: &Path, state: Option<PathBuf>, deadline: SystemTime, text_only: bool) -> Result<i32> {
    let v = Vault::open(vault)?;
    let state = state_dir(&v, state)?;
    let sw = enigma_mcp::switches::Switches::load(&state);
    // before the guard and the run: under lite the store is neither read nor written, documents' text included
    if sw.mode("mode") == "lite" {
        println!("{LITE}");
        return Ok(0);
    }
    helper::guard(&state, deadline);
    let documents = sw.on("documents").then(enigma_mcp::documents::Tools::from_env);
    let pictures = sw.on("picture_text").then(enigma_mcp::picture_text::Reader::from_env);
    if documents.is_some() || pictures.is_some() {
        enigma_mcp::documents::stop_on_signals(); // a converter or a reader must not outlive a night that is interrupted
    }
    let options = Options { deadline, text_only, critical: &pressure_critical, tools: Tools::from_env(&state), documents, pictures };
    let report = match enigma_mcp::lane::day_settings(&sw) {
        Ok(settings) => night_embed::run(&v, &state, &settings, &options)?,
        // a missing setting is a pin failure like any other: reported once, never a crash
        Err(f) => night_embed::Report { health: Some((Health::Pin, f.msg)), ..Default::default() },
    };
    for line in report.lines() {
        println!("{line}");
    }
    let (code, line) = night_embed::conclude(&state, &report);
    if let Some(line) = line {
        println!("{line}");
    }
    Ok(code)
}

/// enigma-night transcribe (36 §5): its lines hold counts, never a word that was heard.
fn transcribe(vault: &Path, state: Option<PathBuf>, deadline: SystemTime) -> Result<i32> {
    use enigma_mcp::speech::{Hear, Whisper};
    let v = Vault::open(vault)?;
    let state = state_dir(&v, state)?;
    let sw = enigma_mcp::switches::Switches::load(&state);
    let idle = if sw.mode("mode") == "lite" {
        Some(LITE)
    } else if !sw.on("transcripts") {
        Some("transcripts: switched off")
    } else if helper::running(&state) {
        // the speech model needs the memory the model server holds
        Some("transcripts: not started: the model server is running")
    } else {
        None
    };
    if let Some(line) = idle {
        println!("{line}");
        return Ok(0);
    }
    // two runs would each load the model and write over each other's record
    let lock = state.join(enigma_mcp::transcripts::LOCK);
    let held = enigma_mcp::lock::Held(std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock).map_err(|e| enigma_mcp::error::Error::io(&e, &lock))?);
    match held.0.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            println!("transcripts: not started: another run is hearing clips");
            return Ok(0);
        }
        // no other run holds it: an error, or a disk that cannot lock would hear no clip on any night and say nothing
        Err(std::fs::TryLockError::Error(e)) => return Err(enigma_mcp::error::Error::io(&e, &lock)),
    }
    helper::guard(&state, deadline);
    let folder = sw.path("speech_model");
    // 36 §7: the owner's names, from his own file; a name is never printed, only how many there are
    let names_file = state.join("speech_names.txt");
    let listed = match std::fs::read_to_string(&names_file) {
        Ok(list) => {
            let _ = enigma_mcp::config::owner_only(&names_file, 0o600);
            enigma_mcp::speech::names(&list)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(_) => Err("speech_names.txt cannot be read".to_string()),
    };
    // a list that is no list fails the step at once, whether or not a clip waits: its owner should not learn of it on the night a clip arrives
    let listed = listed.map_err(|why| enigma_mcp::error::Error::new(enigma_mcp::error::Kind::InvalidData, why))?;
    if !listed.is_empty() {
        println!("transcripts: {} name(s) expected", listed.len());
    }
    let mut load = || -> std::result::Result<Box<dyn Hear>, String> {
        let folder = folder.as_deref().ok_or("the setting speech_model is not set")?;
        let mut model = Whisper::load(folder)?;
        model.expect(listed.clone())?;
        Ok(Box::new(model))
    };
    let options = enigma_mcp::transcripts::Options { deadline, critical: &pressure_critical, tools: Tools::from_env(&state), model: enigma_mcp::models::speech_id(), spelled: sw.on("spelled_words") };
    for line in enigma_mcp::transcripts::run(&v, &state, &mut load, &options)?.lines() {
        println!("{line}");
    }
    Ok(0)
}

/// enigma-night look (27 §7.4): the owner's answers at the page. It prints counts, fixed sentences and the page's path.
fn look(vault: &Path, code: Option<String>, state: Option<PathBuf>) -> Result<i32> {
    use enigma_mcp::look;
    use std::io::IsTerminal;
    let v = Vault::open(vault)?;
    let state = state_dir(&v, state)?;
    // no tool of the server and no piped run gives the look
    if code.is_some() && !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        println!("{}", look::NO_TERMINAL);
        return Ok(2);
    }
    if code.is_none() {
        // a no that was written by hand holds from here on
        look::hold(&state).map_err(|e| enigma_mcp::error::Error::io(&e, &state))?;
    }
    let (wait, looks) = match look::page_now(&state) {
        Ok(page) => page,
        Err(why) => {
            println!("{why}");
            return Ok(2);
        }
    };
    let shown = look::shown(&wait, &looks);
    let Some(code) = code.map(|code| code.trim().to_ascii_lowercase()) else {
        println!("the page: {}", state.join(enigma_mcp::gate::DIR).join(look::PAGE_FILE).display());
        println!("{} pictures wait for your look", look::waits(&wait, &looks));
        return Ok(0);
    };
    let refusal = if shown.is_empty() { Some(look::NONE_WAIT) } else { (look::code(&shown) != code).then_some(look::OTHER_PAGE) };
    if let Some(why) = refusal {
        println!("{why}");
        return Ok(2);
    }
    // a line that cannot be read is no answer: an empty one would keep no picture back
    let typed = |question: String| {
        println!("{question}");
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).ok().map(|_| line)
    };
    println!("The page shows {} of {} pictures that wait.", shown.len(), look::waits(&wait, &looks));
    let Some(numbers) = typed("Numbers of the pictures you keep back, with spaces between (Return for none):".into()) else {
        println!("nothing recorded");
        return Ok(1);
    };
    let kept = match look::kept_back(&numbers, shown.len()) {
        Ok(kept) => kept.len(),
        Err(why) => {
            println!("{why}");
            return Ok(2);
        }
    };
    if !typed(format!("{kept} kept back for good. Type yes to release the other {} at the next night's run:", shown.len() - kept)).is_some_and(|answer| look::said_yes(&answer)) {
        println!("nothing recorded");
        return Ok(1);
    }
    Ok(match look::record(&v, &state, &code, &numbers) {
        Ok(done) => {
            println!("recorded: {} yes, {} no; {} changed since the page was written and wait; {} still wait; a yes releases at the next night's run", done.yes, done.no, done.changed, done.waits);
            0
        }
        Err((why, exit)) => {
            println!("{why}");
            exit
        }
    })
}

fn main() -> ExitCode {
    let done = match Cli::parse().cmd {
        Cmd::Transcribe { vault, state_dir, deadline, attended, minutes } => {
            let deadline = match (deadline, attended) {
                (Some(epoch), _) => SystemTime::UNIX_EPOCH + Duration::from_secs(epoch),
                (None, true) => SystemTime::now() + Duration::from_secs(60 * minutes.unwrap_or(ATTENDED_MINUTES)),
                (None, false) => {
                    eprintln!("enigma-night: transcribe runs only for the scheduled night (--deadline) or by hand with --attended");
                    return ExitCode::from(2);
                }
            };
            transcribe(&vault, state_dir, deadline)
        }
        Cmd::Embed { vault, state_dir, deadline, attended, minutes, text_only } => {
            let deadline = match (deadline, attended) {
                (Some(epoch), _) => SystemTime::UNIX_EPOCH + Duration::from_secs(epoch),
                (None, true) => SystemTime::now() + Duration::from_secs(60 * minutes.unwrap_or(ATTENDED_MINUTES)),
                (None, false) => {
                    eprintln!("enigma-night: embed runs only for the scheduled night (--deadline) or by hand with --attended");
                    return ExitCode::from(2);
                }
            };
            embed(&vault, state_dir, deadline, text_only)
        }
        Cmd::Stages { vault, state_dir, deadline, attended, minutes } => {
            let deadline = match (deadline, attended) {
                (Some(epoch), _) => SystemTime::UNIX_EPOCH + Duration::from_secs(epoch),
                (None, true) => SystemTime::now() + Duration::from_secs(60 * minutes.unwrap_or(ATTENDED_MINUTES)),
                (None, false) => {
                    eprintln!("enigma-night: stages run only for the scheduled night (--deadline) or by hand with --attended");
                    return ExitCode::from(2);
                }
            };
            stages(&vault, state_dir, deadline)
        }
        Cmd::Attachments { vault, export, catalog, state_dir, apply, undo } => attachments(&vault, &export, &catalog, state_dir, apply, undo),
        Cmd::Links { vault, list } => links(&vault, list),
        Cmd::Run { vault, args } => night_settings(vault, args).map(|r| enigma_mcp::night_run::run(&r).into()),
        Cmd::Morning { vault, night } => night_settings(vault, enigma_mcp::night_run::Args::of(night)).map(|r| enigma_mcp::night_run::morning(&r).into()),
        Cmd::Look { vault, code, state_dir } => look(&vault, code, state_dir),
        Cmd::Snapshot { action } => snapshot(action),
        Cmd::Stop { vault, state_dir: given } => Vault::open(&vault).and_then(|v| state_dir(&v, given)).map(|state| {
            let line = match helper::stop_found(&state) {
                helper::Leftover::Absent => "no model server was left",
                helper::Leftover::Cleared => "stopped a leftover model server",
                helper::Leftover::Kept => "a model server could not be checked and was left running",
            };
            println!("{line}");
            0
        }),
    };
    match done {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) if e.is(Kind::LockBusy) => {
            eprintln!("enigma-night: {e}");
            ExitCode::from(3)
        }
        Err(e) => {
            eprintln!("enigma-night: {e}");
            ExitCode::from(2)
        }
    }
}
