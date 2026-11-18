//! `enigma-night`: the night program beside the MCP server (20 §4).
use clap::{Parser, Subcommand};
use enigma_mcp::error::{Kind, Result};
use enigma_mcp::attachments;
use enigma_mcp::helper::{self, Settings};
use enigma_mcp::media::Tools;
use enigma_mcp::night_embed::{self, Health, Options};
use enigma_mcp::vault::Vault;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

const ATTENDED_MINUTES: u64 = 55;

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
    let Some(dir) = given else { return enigma_mcp::config::state_dir(Some(&vault.root)) };
    enigma_mcp::config::refuse_live_tree(&dir)?;
    std::fs::create_dir_all(&dir).map_err(|e| enigma_mcp::error::Error::io(&e, &dir))?;
    Ok(dir)
}

/// macOS reports 4 when memory pressure is critical; other systems are not asked.
fn pressure_critical() -> bool {
    let level = std::process::Command::new("sysctl").args(["-n", "kern.memorystatus_vm_pressure_level"]).output();
    cfg!(target_os = "macos") && level.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "4")
}

fn embed(vault: &Path, state: Option<PathBuf>, deadline: SystemTime, text_only: bool) -> Result<i32> {
    let v = Vault::open(vault)?;
    let state = state_dir(&v, state)?;
    helper::guard(&state, deadline);
    let options = Options { deadline, text_only, critical: &pressure_critical, tools: Tools::from_env(&state) };
    let report = match Settings::from_env() {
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

fn main() -> ExitCode {
    let done = match Cli::parse().cmd {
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
        Cmd::Attachments { vault, export, catalog, state_dir, apply, undo } => attachments(&vault, &export, &catalog, state_dir, apply, undo),
        Cmd::Links { vault, list } => links(&vault, list),
        Cmd::Stop { vault, state_dir: given } => Vault::open(&vault).and_then(|v| state_dir(&v, given)).map(|state| {
            println!("{}", if helper::stop_leftover(&state) { "stopped a leftover model server" } else { "no model server was left" });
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
