use clap::{CommandFactory, Parser, Subcommand};
use enigma_mcp::error::{Error, Kind, Result};
use enigma_mcp::vault::Vault;
use enigma_mcp::{
    cleanup, config, consolidate, conventions, embed, evals, extractor, graph, hooks, indexer, json, librarian, lock, mcp_sync, nightly, organizer,
    provision, recall, schedule, server, sheets, switches, text,
};
use std::path::Path;
use rmcp::ServiceExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

/// Enigma MCP: memory server for an Obsidian vault. Without a subcommand it
/// runs the stdio MCP server.
#[derive(Parser)]
#[command(name = "enigma-mcp", version, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Index new and changed notes into the semantic graph
    Index {
        vault: PathBuf,
        /// codex or claude; checked when the extractor is created (exit 1)
        #[arg(long)]
        backend: Option<String>,
        #[arg(long)]
        batch: Option<usize>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        retry_failures: bool,
        #[arg(long)]
        rebuild_only: bool,
        /// Only notes changed today (27 §3)
        #[arg(long)]
        changed_today: bool,
    },
    /// Merge duplicate graph entities (dry run by default)
    Consolidate {
        vault: PathBuf,
        /// codex or claude; checked when the extractor is created (exit 1)
        #[arg(long)]
        backend: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// Neighbour-vote filing sweep
    Organize {
        vault: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// The scheduled caretaker sweep
    Librarian {
        vault: PathBuf,
        #[arg(long)]
        dry_run: bool,
        #[arg(long, allow_negative_numbers = true)]
        max_moves: Option<i64>,
        #[arg(long)]
        auto_cleanup: bool,
        #[arg(long)]
        confirm_first_run: bool,
    },
    /// Deleted-note retraction, relation repair, retirements
    Cleanup {
        vault: PathBuf,
        #[arg(long)]
        apply_repairs: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        apply_retirements: bool,
        #[arg(long, num_args = 0..)]
        paths: Option<Vec<String>>,
    },
    /// Check typed sheets
    Sheets {
        vault: PathBuf,
        #[arg(long, required = true)]
        check: bool,
    },
    /// One search, as the tool search_brain gives it (38 §3)
    Search {
        #[arg(long)]
        vault: PathBuf,
        query: String,
        #[arg(long, default_value_t = 5)]
        limit: u32,
    },
    /// Recall context block
    Recall {
        #[arg(long)]
        vault: PathBuf,
        #[arg(long)]
        context: bool,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value_t = 2000, allow_negative_numbers = true)]
        budget: i64,
    },
    /// Retrieval evaluation harness
    Evals {
        #[arg(long)]
        vault: Option<PathBuf>,
        #[arg(long)]
        golden: Option<PathBuf>,
        #[arg(long)]
        live: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        no_history: bool,
        #[arg(long)]
        init_live: bool,
    },
    /// Nightly index runner
    IndexNightly { vault: Option<PathBuf>, state_dir: Option<PathBuf> },
    /// Install the constitution and vault guides
    InstallConventions { vault: Option<PathBuf> },
    /// Register MCP servers with agent clients
    McpSync {
        #[arg(long)]
        check: bool,
        #[arg(long)]
        vault: Option<PathBuf>,
        #[arg(long)]
        manifest: Option<PathBuf>,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Install bundled skills
    SkillSync {
        #[arg(long)]
        check: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dest: Option<PathBuf>,
    },
    /// Register Claude Code hooks
    HookSync {
        #[arg(long)]
        check: bool,
        #[arg(long)]
        install: bool,
    },
    /// Claude Code hook entry points
    Hook {
        #[arg(value_parser = ["session-start", "stop-nudge", "first-touch"])]
        name: String,
        /// The Codex form of session-start (25 §1)
        #[arg(long)]
        codex: bool,
    },
    /// Step 2 reach: the delivery check of Enigma's harness blocks (25 §3)
    Reach {
        #[arg(value_parser = ["check"])]
        action: String,
        #[arg(long)]
        apply: bool,
    },
    /// Install, remove or print a scheduled job: the night on any system, or a macOS launchd job
    Schedule {
        #[arg(value_parser = ["install", "uninstall", "print"])]
        action: String,
        #[arg(long, required = true, value_parser = ["index", "librarian", "night"])]
        job: String,
        vault: Option<PathBuf>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
        /// The night job's time of day, HH:MM; 03:30 without it
        #[arg(long)]
        at: Option<String>,
        /// After --, arguments of `enigma-night run` for the night job
        #[arg(last = true)]
        night_args: Vec<String>,
    },
    /// Provision Obsidian plugins
    Provision {
        vault: PathBuf,
        #[arg(long)]
        check: bool,
    },
    /// The archive list: show the new lines, or write them with --apply (29 §1)
    Archive {
        vault: PathBuf,
        #[arg(long)]
        apply: bool,
    },
    /// Drawer counts, the attended retraction and its undo (24 §4)
    Shed {
        vault: PathBuf,
        #[arg(long)]
        retract: bool,
        #[arg(long)]
        expect: Option<PathBuf>,
        #[arg(long)]
        undo: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Publish, withdraw or show the personal profile (23 §2)
    Profile {
        #[arg(value_parser = ["publish", "withdraw", "show", "proposals", "tick", "untick"])]
        action: String,
        file: Option<PathBuf>,
    },
    /// Show the switches, or set one (22 §1)
    Switch {
        #[arg(long)]
        vault: Option<PathBuf>,
        /// Put back the last good copy of a damaged switch file
        #[arg(long, conflicts_with = "name")]
        restore: bool,
        name: Option<String>,
        value: Option<String>,
    },
    /// Show the mode, or set it: full or lite (14 §2, 22 §1)
    Mode {
        #[arg(long)]
        vault: Option<PathBuf>,
        #[arg(value_parser = ["full", "lite"])]
        value: Option<String>,
    },
    /// Run the safety check of a night agent, or of every agent of the recorded lane (27 §9)
    AgentCheck {
        #[arg(long)]
        vault: Option<PathBuf>,
        name: Option<String>,
    },
    /// Fetch the model files of the built-in table, each accepted only by its size and SHA-256 (15 §11)
    Fetch {
        #[arg(long)]
        vault: Option<PathBuf>,
        /// The folder the files go to (default: models in the state folder)
        #[arg(long)]
        to: Option<PathBuf>,
        /// Only say which files are there; ask for nothing and write nothing
        #[arg(long)]
        check: bool,
        names: Vec<String>,
    },
}

const SUBCOMMANDS: [&str; 24] = [
    "index", "consolidate", "organize", "librarian", "cleanup", "sheets", "recall", "evals", "index-nightly",
    "install-conventions", "mcp-sync", "skill-sync", "hook-sync", "hook", "schedule", "provision", "switch", "profile", "shed", "reach", "archive",
    "mode", "agent-check", "fetch",
];

fn usage_error(e: clap::Error) -> ExitCode {
    use clap::error::ErrorKind::*;
    if matches!(e.kind(), DisplayHelp | DisplayVersion | DisplayHelpOnMissingArgumentOrSubcommand) {
        let _ = e.print();
        return ExitCode::SUCCESS;
    }
    let sub = std::env::args().nth(1).filter(|a| SUBCOMMANDS.contains(&a.as_str()));
    let prog = sub.map_or("enigma-mcp".to_string(), |s| format!("enigma-mcp {s}"));
    let rendered = e.render().to_string();
    let msg = rendered.lines().next().unwrap_or_default().trim_start_matches("error: ");
    eprintln!("{}\n{prog}: error: {msg}", Cli::command().render_usage());
    ExitCode::from(2)
}

/// A usage error raised by a subcommand's own rule (14 §1).
fn usage_fail(sub: &str, msg: &str) -> ExitCode {
    eprintln!("{}\nenigma-mcp {sub}: error: {msg}", Cli::command().render_usage());
    ExitCode::from(2)
}

const FIRST_RUN: &str = "no Librarian sweep has run on this vault yet. Run it with --dry-run, review the report, then run once by hand with --confirm-first-run --max-moves 0 before scheduling it.";

/// enigma-mcp librarian (14 §2).
fn librarian(vault: &Path, dry_run: bool, max_moves: Option<i64>, auto_cleanup: bool, confirm_first_run: bool) -> ExitCode {
    if max_moves.is_some_and(|m| m < 0) {
        return usage_fail("librarian", "--max-moves must be >= 0");
    }
    let run = || -> Result<Option<serde_json::Value>> {
        let v = Vault::open(vault)?;
        let st = guarded_state(&v)?;
        if !dry_run && !confirm_first_run && !librarian::state_path(&st).exists() {
            return Ok(None);
        }
        let _lock = if dry_run { None } else { Some(lock::acquire(&st)?) };
        let emb = small_model(&st, &["note_lane", "organizer_model", "merge_model"])?;
        let deps = librarian::Deps { extractor: None, consolidator: None, emb: emb.as_ref() };
        let auto = auto_cleanup || config::truthy("ENIGMA_AUTO_CLEANUP");
        librarian::run_sweep(&v, &st, &deps, !dry_run, max_moves, &text::now(), auto).map(Some)
    };
    match run() {
        Ok(None) => usage_fail("librarian", FIRST_RUN),
        Ok(Some(result)) => {
            if dry_run {
                // the section's last line ends with LF; one more LF leaves a blank line before the JSON
                println!("{}", librarian::report_section(&result, &text::now()));
            }
            println!("{}", json::indented(&result));
            if result["errors"].as_object().is_some_and(|e| !e.is_empty()) { ExitCode::from(1) } else { ExitCode::SUCCESS }
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

/// enigma-mcp evals (14 §2).
fn evals(vault: Option<PathBuf>, golden: Option<PathBuf>, live: bool, as_json: bool, no_history: bool, init_live: bool) -> ExitCode {
    let fail = |e: Error| {
        if e.is(Kind::EvalConfigError) || e.is(Kind::VaultError) {
            eprintln!("error: {}", e.msg);
            ExitCode::from(2)
        } else {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    };
    let (vault, golden) = if live || init_live {
        let Some(root) = config::var("ENIGMA_VAULT_PATH").map(PathBuf::from) else {
            return fail(Error::new(Kind::EvalConfigError, "--live/--init-live require ENIGMA_VAULT_PATH"));
        };
        let golden = root.join(evals::LIVE_NOTE);
        (root, golden)
    } else {
        (vault.unwrap_or_else(evals::fixture_vault), golden.unwrap_or_else(evals::fixture_golden))
    };
    if init_live {
        return match config::refuse_live_tree(&vault).and_then(|()| evals::init_live(&vault)) {
            Ok(created) => {
                println!("{}: {}", if created { "created" } else { "already exists" }, golden.display());
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        };
    }
    let run = || -> Result<(evals::Report, PathBuf)> {
        let queries = evals::load_golden(&golden)?;
        let v = Vault::open(&vault)?;
        let st = guarded_state(&v)?;
        // 35 §2: with the note lane its searches never ask the small model, so it is not loaded for them
        let emb: Box<dyn embed::Embedder> = if switches::Switches::load(&st).on("note_lane") { Box::new(embed::Lazy::new()) } else { Box::new(load_model()?) };
        Ok((evals::run(&v, &st, emb.as_ref(), &queries, live)?, st))
    };
    match run() {
        Ok((r, st)) => {
            let result = evals::to_json(&r);
            println!("{}", if as_json { json::indented(&result) } else { evals::table(&r) });
            if !no_history && let Err(e) = evals::append_history(&st, &vault, &golden, &result, &text::now()) {
                eprintln!("warning: could not write eval history: {e}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn serve() -> ExitCode {
    let profile = config::profile();
    if std::env::var_os("RAYON_NUM_THREADS").is_none() {
        // SAFETY: nothing else runs yet: no thread is started before the runtime below (24 §3: two threads per server)
        unsafe { std::env::set_var("RAYON_NUM_THREADS", "2") };
    }
    let emb = embed::Lazy::new();
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: IoError: {e}");
            return ExitCode::from(1);
        }
    };
    let srv = server::Server::new(profile, Arc::new(emb));
    let res = rt.block_on(async {
        let running = srv.serve(rmcp::transport::stdio()).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error>>(())
    });
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: Internal: {e}");
            ExitCode::from(1)
        }
    }
}

/// The state folder of a vault, with the read guards set from its switches (24 §2).
fn guarded_state(v: &Vault) -> Result<PathBuf> {
    let st = config::state_dir(Some(&v.root))?;
    enigma_mcp::guards::refresh(&st);
    Ok(st)
}

/// enigma-mcp shed (24 §4).
fn shed(vault: &Path, retract: bool, expect: Option<PathBuf>, undo: bool, apply: bool) -> ExitCode {
    let run = || -> Result<serde_json::Value> {
        let v = Vault::open(vault)?;
        let st = guarded_state(&v)?;
        match (retract, undo, expect) {
            (true, false, Some(e)) => enigma_mcp::shed::retract(&v, &st, &e, apply),
            (true, _, None) => Err(Error::invalid("--retract needs --expect FILE")),
            (false, true, _) => enigma_mcp::shed::undo(&v, &st, apply),
            (false, false, _) => enigma_mcp::shed::drawers(&v, &st),
            (true, true, _) => Err(Error::invalid("--retract and --undo are separate steps")),
        }
    };
    match run() {
        Ok(r) => {
            println!("{}", json::indented(&r));
            ExitCode::SUCCESS
        }
        Err(e) if e.kind.is(Kind::InvalidArgument) => {
            eprintln!("enigma-mcp shed: {}", e.msg);
            ExitCode::from(2)
        }
        Err(e) => fail(e, 1),
    }
}

/// enigma-mcp profile (23 §2).
fn profile(action: &str, file: Option<PathBuf>) -> ExitCode {
    let state = match config::state_dir(None) {
        Ok(s) => s,
        Err(e) => return fail(e, 1),
    };
    match action {
        "proposals" => match enigma_mcp::focus::proposals(&state) {
            Ok(all) => {
                println!("{}", json::indented(&all));
                ExitCode::SUCCESS
            }
            Err(e) => fail(e, 1),
        },
        "tick" | "untick" => {
            let Some(id) = file else { return usage_fail("profile", "tick and untick need a proposal id") };
            match enigma_mcp::focus::mark(&state, &id.to_string_lossy(), action == "tick") {
                Ok(()) => {
                    println!("{action}ed {}", id.display());
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e, 1),
            }
        }
        "show" => {
            let text = std::fs::read_to_string(enigma_mcp::profile::file(&state)).ok();
            let shown = serde_json::json!({"published": text.is_some(), "characters": text.as_deref().map_or(0, |t| t.chars().count()), "path": enigma_mcp::profile::file(&state)});
            println!("{}", json::indented(&shown));
            ExitCode::SUCCESS
        }
        "withdraw" => match enigma_mcp::profile::withdraw(&state) {
            Ok(Some(to)) => {
                println!("withdrawn: the personal profile is no longer shown; kept at {}", to.display());
                ExitCode::SUCCESS
            }
            Ok(None) => {
                println!("no personal profile is published");
                ExitCode::SUCCESS
            }
            Err(e) => fail(Error::io(&e, &state), 1),
        },
        _ => {
            let Some(draft) = file else { return usage_fail("profile", "publish needs the profile file") };
            let text = match enigma_mcp::profile::check(&draft) {
                Ok(t) => t,
                Err(msg) => {
                    eprintln!("enigma-mcp profile: {msg}");
                    return ExitCode::from(2);
                }
            };
            println!(
                "{} characters (at most {}). Once published, interactive sessions allowed by the switches start with it; no group chat, scheduled job, headless run or Enigma child process starts with it. With the switch profile_refresh on, a sealed cloud call each night reads the whole profile to keep it current: by Claude, or with agent_check on by the agent that extractor_lane names.",
                text.chars().count(),
                enigma_mcp::profile::CAP
            );
            println!("Type publish to confirm:");
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            if line.trim() != "publish" {
                println!("not published");
                return ExitCode::from(1);
            }
            // the night reads and writes the profile in the same turn (28 §2)
            let _turn = match enigma_mcp::focus::turn(&state) {
                Ok(turn) => turn,
                Err(e) => return fail(e, 1),
            };
            match enigma_mcp::profile::publish(&state, &text) {
                Ok(at) => {
                    if let Err(e) = enigma_mcp::focus::owner_published(&state, &text) {
                        return fail(e, 1);
                    }
                    println!("published: {}", at.display());
                    ExitCode::SUCCESS
                }
                Err(e) => fail(Error::io(&e, &state), 1),
            }
        }
    }
}

/// enigma-mcp agent-check (27 §9): one line per agent; exit 1 unless every one passed.
fn agent_check(vault: Option<PathBuf>, name: Option<String>) -> ExitCode {
    use enigma_mcp::agents;
    let state = match config::state_dir(vault.as_deref()) {
        Ok(s) => s,
        Err(e) => return fail(e, 1),
    };
    let sw = switches::Switches::load(&state);
    // a check is a cloud call: after the owner's recorded no there is none, for a named agent either
    if sw.no_cloud() {
        eprintln!("enigma-mcp agent-check: extractor_lane is none: no cloud call is made (enigma-mcp switch extractor_lane claude records a yes)");
        return ExitCode::from(2);
    }
    let lane = name.or_else(|| sw.lane());
    let chosen: Vec<&agents::Agent> = match lane.as_deref() {
        Some("both") => agents::AGENTS.iter().collect(),
        Some(n) => agents::get(n).into_iter().collect(),
        None => vec![],
    };
    if chosen.is_empty() {
        eprintln!("enigma-mcp agent-check: name an agent ({}), or record extractor_lane", agents::names());
        return ExitCode::from(2);
    }
    let mut all_passed = true;
    for agent in chosen {
        let line = match enigma_mcp::extractor::Cli::for_lane(agent.name, &state).and_then(|cli| agents::check(&state, agent, &cli)) {
            Ok(Ok(())) => format!("agents: {} passed its safety check", agent.name),
            Ok(Err(why)) => agents::failed_line(agent.name, why),
            Err(e) => agents::unchecked_line(agent.name, &e),
        };
        all_passed &= line.ends_with("passed its safety check");
        println!("{line}");
    }
    ExitCode::from(u8::from(!all_passed))
}

/// enigma-mcp search (38 §3): the tool search_brain, once, as a connected agent would call it.
fn search(vault: &Path, query: &str, limit: u32) -> ExitCode {
    // the tool reads the vault from the environment, as the server does. SAFETY: nothing else runs yet.
    unsafe { std::env::set_var("ENIGMA_VAULT_PATH", vault) };
    let server = server::Server::new(config::profile(), Arc::new(embed::Lazy::new()));
    let args = serde_json::json!({"query": query, "limit": limit});
    let result = server.call("search_brain", args.as_object().expect("an object"));
    let reply = serde_json::to_value(&result).unwrap_or_default();
    let text: Vec<&str> = reply["content"].as_array().into_iter().flatten().filter_map(|block| block["text"].as_str()).collect();
    if reply["isError"].as_bool() == Some(true) {
        eprintln!("{}", text.join("\n"));
        return ExitCode::from(1);
    }
    println!("{}", text.join("\n"));
    ExitCode::SUCCESS
}

/// enigma-mcp fetch (15 §11).
fn fetch(vault: Option<PathBuf>, to: Option<PathBuf>, check: bool, names: Vec<String>) -> ExitCode {
    use enigma_mcp::models;
    if let Some(unknown) = names.iter().find(|n| !models::TABLE.iter().any(|r| r.name == n.as_str())) {
        eprintln!("fetch: unknown model {unknown}; known: {}", models::names());
        return ExitCode::from(2);
    }
    let rows: Vec<&models::Row> = models::TABLE.iter().filter(|r| names.is_empty() || names.iter().any(|n| n == r.name)).collect();
    let given = to.clone();
    let dir = match to {
        Some(dir) => dir,
        None if rows.iter().all(|r| r.name == models::SMALL) => PathBuf::new(), // no row goes there
        None => match config::state_dir(vault.as_deref()) {
            Ok(state) => state.join("models"),
            Err(e) => return fail(e, 1),
        },
    };
    let base = std::env::var("ENIGMA_MODELS_BASE").ok().filter(|b| !b.is_empty()).unwrap_or_else(|| models::BASE.into());
    let guarded = given.is_some() || rows.iter().any(|r| r.name == models::SMALL);
    // the small model goes where its loader reads it; under --to it lies in DIR in the same layout
    let hub = given.unwrap_or_else(embed::hub_dir);
    if guarded && let Err(e) = config::refuse_live(&hub) {
        return fail(e, 1);
    }
    let (lines, all) = models::fetch_all(&rows, &dir, &hub, &base, check);
    let at = at_vault(vault.as_deref());
    for line in lines {
        println!("{}", if line.starts_with("next: ") { line.replace("enigma-mcp switch ", &format!("enigma-mcp switch{at} ")) } else { line });
    }
    ExitCode::from(u8::from(!all))
}

/// enigma-mcp switch (22 §1).
fn switch(vault: Option<PathBuf>, restore: bool, name: Option<String>, value: Option<String>) -> ExitCode {
    let state = match config::state_dir(vault.as_deref()) {
        Ok(s) => s,
        Err(e) => return fail(e, 1),
    };
    if restore {
        let found = match switches::restore(&state) {
            Ok(f) => f,
            Err(msg) => {
                eprintln!("enigma-mcp switch: {msg}");
                // on stdout too: the night reads nothing else
                println!("{}", switches::NOT_PUT_BACK);
                return ExitCode::from(1);
            }
        };
        println!("{}", found.line());
        // the count the night reads (17 §3.2): only of a file that needed no restore
        let not_allowed = if found == switches::Restore::NotDamaged { switches::Switches::load(&state).problems.len() } else { 0 };
        if not_allowed > 0 {
            println!("settings not allowed: {not_allowed}");
        }
        return ExitCode::from(u8::from(found == switches::Restore::NoGoodCopy));
    }
    match (name, value) {
        (None, _) => {}
        (Some(_), None) => return usage_fail("switch", "a switch name needs a value"),
        (Some(n), Some(v)) => {
            if let Err(msg) = switches::set(&state, &n, &v) {
                eprintln!("enigma-mcp switch: {msg}");
                return ExitCode::from(2);
            }
        }
    }
    let sw = switches::Switches::load(&state);
    for name in &sw.unknown {
        eprintln!("enigma-mcp switch: {name:?} is no switch of this build; it is kept in the file and ignored");
    }
    println!("{}", json::indented(&sw.report()));
    ExitCode::SUCCESS
}

/// ` --vault V`, absolute and as one shell word, for a command that is printed to be pasted; nothing when none was given.
fn at_vault(vault: Option<&Path>) -> String {
    let word = |v: &Path| enigma_mcp::mcp_sync::quote_word(&std::path::absolute(v).unwrap_or_else(|_| v.into()).display().to_string());
    vault.map(|v| format!(" --vault {}", word(v))).unwrap_or_default()
}

/// enigma-mcp mode (14 §2): prints the mode, or sets it through `switches::set` and says what changed.
fn mode(vault: Option<PathBuf>, value: Option<String>) -> ExitCode {
    let state = match config::state_dir(vault.as_deref()) {
        Ok(s) => s,
        Err(e) => return fail(e, 1),
    };
    let was = switches::Switches::load(&state).mode("mode").to_string();
    let Some(value) = value else {
        println!("{was}");
        return ExitCode::SUCCESS;
    };
    if let Err(msg) = switches::set(&state, "mode", &value) {
        eprintln!("enigma-mcp mode: {msg}");
        return ExitCode::from(2);
    }
    let sw = switches::Switches::load(&state);
    let no_lane = sw.lane().is_none() && !sw.no_cloud();
    let at = at_vault(vault.as_deref());
    println!("mode: {value} (was {was})");
    if sw.no_cloud() {
        println!("cloud: extractor_lane is none: nothing is sent and notes wait (enigma-mcp switch{at} extractor_lane claude records a yes)");
    }
    if value == "lite" {
        println!("search: words and the small model; the passage store is kept and not used");
        println!("night: enigma-night embed and stages do nothing in lite");
        println!("organizer and merge: the small model's vote and candidates; the Librarian's applying run moves notes, as before there were modes");
        if no_lane {
            println!("cloud: with no lane or cap, waiting notes go to codex (or ENIGMA_EXTRACTOR) unsealed with no daily limit;");
            println!("  enigma-mcp switch{at} extractor_lane claude and daily_calls N limit it");
        }
        println!("next: the small model (34 MB), fetched and checked into the Hugging Face cache: enigma-mcp fetch small");
    } else {
        println!("search: words, passages and meaning from the store; until the store is built each search says why meaning was not used");
        println!("next: enigma-mcp switch{at} eg2_model PATH; enigma-mcp switch{at} eg2_model_sha256 HEX; then enigma-night embed VAULT --attended");
        if no_lane {
            // the cap in effect: built in at 60 under full (27 §2), or the one the owner set
            let cap = sw.path("daily_calls").unwrap_or_default();
            println!("cloud: sealed; no lane is recorded: notes wait (enigma-mcp switch{at} extractor_lane claude); at most {} calls a day", cap.display());
        }
    }
    ExitCode::SUCCESS
}

fn load_model() -> Result<embed::Bge> {
    embed::Bge::load().map_err(|e| Error::new(Kind::Internal, format!("cannot load embedding model {}: {e}", embed::MODEL)))
}

/// The small model for a command: loaded now, so a missing model fails before anything moves, unless every switch
/// named is set so that no path of the command asks it (34 §7.4); then it is never loaded.
fn small_model(st: &Path, switches: &[&str]) -> Result<Box<dyn embed::Embedder>> {
    let sw = switches::Switches::load(st);
    let google_only = switches.iter().all(|k| if *k == "note_lane" { sw.on(k) } else { sw.mode(k) != "off" });
    Ok(if google_only { Box::new(embed::Lazy::new()) } else { Box::new(load_model()?) })
}

/// enigma-mcp index (14 §2).
fn index(vault: &Path, backend: Option<&str>, opts: indexer::Options, rebuild_only: bool) -> Result<String> {
    let v = Vault::open(vault)?;
    let st = guarded_state(&v)?;
    let _lock = lock::acquire(&st)?;
    if rebuild_only {
        let db = st.join("graph.db");
        graph::rebuild(&v, &db)?;
        return Ok(json::compact(&serde_json::json!({"rebuilt": true, "db": db.to_string_lossy()})));
    }
    let ex = enigma_mcp::lanes::extractor(backend, &st)?;
    // 35 §2: the model is loaded only for the precompute, which the note lane leaves out
    let emb = if switches::Switches::load(&st).on("note_lane") { None } else { Some(load_model()?) };
    let counts = indexer::run(&v, &st, ex.as_ref(), emb.as_ref().map(|e| e as &dyn embed::Embedder), &opts, &text::now())?;
    Ok(json::indented(&counts))
}

/// enigma-mcp organize (14 §2).
fn organize(vault: &Path, dry_run: bool) -> Result<String> {
    let v = Vault::open(vault)?;
    let st = guarded_state(&v)?;
    let _lock = if dry_run { None } else { Some(lock::acquire(&st)?) };
    let emb = small_model(&st, &["note_lane", "organizer_model"])?;
    Ok(json::indented(&organizer::run(&v, &st, emb.as_ref(), !dry_run, None, &text::now())?))
}

/// enigma-mcp cleanup (12 §9).
fn cleanup(vault: &Path, apply_repairs: bool, force: bool, apply_retirements: bool, paths: Option<Vec<String>>) -> Result<String> {
    let v = Vault::open(vault)?;
    let st = guarded_state(&v)?;
    if !apply_repairs && !apply_retirements {
        return Ok(json::indented(&cleanup::report(&v, &st)?));
    }
    let _lock = lock::acquire(&st)?;
    let r = if apply_repairs {
        cleanup::apply_repairs(&v, &st, &text::now(), force)?
    } else {
        cleanup::apply_retirements(&v, &st, paths.as_deref(), &text::now())?
    };
    Ok(json::indented(&r))
}

/// enigma-mcp consolidate (14 §2).
fn consolidate(vault: &Path, backend: Option<&str>, apply: bool) -> Result<String> {
    let v = Vault::open(vault)?;
    let st = guarded_state(&v)?;
    let ex = extractor::Cli::consolidation(backend, Some(&st))?;
    let _lock = if apply { Some(lock::acquire(&st)?) } else { None };
    let emb = small_model(&st, &["merge_model"])?;
    Ok(json::indented(&consolidate::run(&v, &st, &ex, apply, emb.as_ref(), &text::now())?))
}

fn report(r: Result<String>) -> ExitCode {
    match r {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => return usage_error(e),
    };
    match cli.cmd {
        None => serve(),
        Some(Cmd::Index { vault, backend, batch, force, retry_failures, rebuild_only, changed_today }) => {
            let opts = indexer::Options { batch: batch.unwrap_or(indexer::DEFAULT_BATCH), force, retry_failures, changed_today };
            report(index(&vault, backend.as_deref(), opts, rebuild_only))
        }
        Some(Cmd::Consolidate { vault, backend, apply }) => report(consolidate(&vault, backend.as_deref(), apply)),
        Some(Cmd::Organize { vault, dry_run }) => report(organize(&vault, dry_run)),
        Some(Cmd::Librarian { vault, dry_run, max_moves, auto_cleanup, confirm_first_run }) => {
            librarian(&vault, dry_run, max_moves, auto_cleanup, confirm_first_run)
        }
        Some(Cmd::Search { vault, query, limit }) => search(&vault, &query, limit),
        Some(Cmd::Recall { vault, context, project, budget }) => {
            // every runtime failure is swallowed: the session-start hook relies on it (11 §5)
            if context
                && let Ok(v) = Vault::open(&vault)
                && let Ok(st) = guarded_state(&v)
            {
                print!("{}", recall::context_block(&v, &st, project.as_deref().unwrap_or(""), budget));
            }
            ExitCode::SUCCESS
        }
        Some(Cmd::Cleanup { vault, apply_repairs, force, apply_retirements, paths }) => {
            report(cleanup(&vault, apply_repairs, force, apply_retirements, paths))
        }
        Some(Cmd::Evals { vault, golden, live, json, no_history, init_live }) => evals(vault, golden, live, json, no_history, init_live),
        Some(Cmd::Sheets { vault, .. }) => match Vault::open(&vault).and_then(|v| sheets::check_vault(&v)) {
            Ok(r) => {
                println!("{}", json::indented_literal(&r));
                if r["clean"] == serde_json::json!(true) { ExitCode::SUCCESS } else { ExitCode::from(1) }
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(1)
            }
        },
        // a missing VAULT exits 1, not as a usage error (14 §2)
        Some(Cmd::IndexNightly { vault: None, .. }) => no_vault("usage: enigma-mcp index-nightly <vault> [state-dir]"),
        Some(Cmd::IndexNightly { vault: Some(vault), state_dir }) => ExitCode::from(nightly::run(&vault, state_dir.as_deref(), &hooks::exe())),
        Some(Cmd::InstallConventions { vault: None }) => no_vault("Usage: enigma-mcp install-conventions <vault-path>"),
        Some(Cmd::InstallConventions { vault: Some(vault) }) => install_conventions(&vault),
        Some(Cmd::McpSync { check, vault, manifest, config }) => mcp_sync(check, vault, manifest, config),
        Some(Cmd::SkillSync { check, force, dest }) => {
            let dest = dest.unwrap_or_else(|| config::home().join(".claude/skills"));
            match config::refuse_live(&dest).and_then(|()| conventions::skill_sync(&dest, check, force)) {
                Ok(r) => {
                    println!("{}", json::indented(&r));
                    let pending = ["installed", "drift"].iter().any(|k| r[k].as_array().is_some_and(|a| !a.is_empty()));
                    ExitCode::from(u8::from(check && pending))
                }
                Err(e) => fail(e, 1),
            }
        }
        Some(Cmd::HookSync { check, install }) => {
            if !check && !install {
                return usage_fail("hook-sync", "specify --check or --install");
            }
            let settings = hooks::settings_path();
            match config::refuse_live(&settings).and_then(|()| hooks::hook_sync(&settings, &hooks::exe(), install && !check)) {
                Ok(r) => {
                    println!("{}", json::indented(&r));
                    let pending = ["missing", "drift"].iter().any(|k| r[k].as_array().is_some_and(|a| !a.is_empty()));
                    ExitCode::from(u8::from(check && pending))
                }
                Err(e) => fail(e, 2),
            }
        }
        Some(Cmd::Hook { name, codex }) => {
            let mut bytes = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut bytes);
            if codex && name == "session-start" {
                print!("{}", hooks::session_start_codex());
                return ExitCode::SUCCESS;
            }
            // undecodable stdin is not JSON: silence, like any other bad payload
            let stdin = String::from_utf8(bytes).unwrap_or_else(|_| "\u{0}".into());
            if name == "first-touch" {
                if let Some(out) = hooks::first_touch(&stdin) {
                    println!("{out}");
                }
                return ExitCode::SUCCESS;
            }
            if name == "session-start" {
                let (out, err) = hooks::session_start(&stdin);
                print!("{out}");
                eprint!("{err}");
            } else if let Some(nudge) = hooks::stop_nudge(&stdin) {
                println!("{nudge}");
            }
            ExitCode::SUCCESS
        }
        Some(Cmd::Switch { vault, restore, name, value }) => switch(vault, restore, name, value),
        Some(Cmd::Mode { vault, value }) => mode(vault, value),
        Some(Cmd::AgentCheck { vault, name }) => agent_check(vault, name),
        Some(Cmd::Fetch { vault, to, check, names }) => fetch(vault, to, check, names),
        Some(Cmd::Profile { action, file }) => profile(&action, file),
        Some(Cmd::Archive { vault, apply }) => {
            let run = || -> Result<Vec<String>> {
                let v = Vault::open(&vault)?;
                let st = guarded_state(&v)?;
                enigma_mcp::archive::propose(&v, &st, apply, &text::now().strftime("%Y-%m-%d").to_string())
            };
            match run() {
                Ok(lines) => {
                    println!("{} new line(s){}", lines.len(), if apply { ", written" } else { " (not written: pass --apply)" });
                    for l in lines {
                        println!("{l}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) if e.kind.is(Kind::InvalidArgument) => {
                    eprintln!("enigma-mcp archive: {}", e.msg);
                    ExitCode::from(2)
                }
                Err(e) => fail(e, 1),
            }
        }
        Some(Cmd::Shed { vault, retract, expect, undo, apply }) => shed(&vault, retract, expect, undo, apply),
        Some(Cmd::Reach { apply, .. }) => match config::state_dir(None).and_then(|st| enigma_mcp::reach::check(&st, apply)) {
            Ok((report, code)) => {
                for line in report["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str()) {
                    println!("{line}");
                }
                println!("{}", json::indented(&report));
                ExitCode::from(code as u8)
            }
            Err(e) => fail(e, 1),
        },
        Some(Cmd::Schedule { action, job, vault, force, dry_run, at, night_args }) => {
            let exe = hooks::exe();
            let j = schedule::Job { name: &job, force, dry_run: dry_run || action == "print", exe: &exe };
            if job != "night" && (at.is_some() || !night_args.is_empty()) {
                return usage_fail("schedule", "--at and the words after -- belong to --job night");
            }
            if job == "night" {
                // two digits, a colon, two digits, within a day
                let digits = |t: &&str| t.len() == 2 && t.bytes().all(|b| b.is_ascii_digit());
                let at = at.as_deref().unwrap_or("03:30");
                let time = at.split_once(':').filter(|(h, m)| digits(h) && digits(m)).and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok()?))).filter(|(h, m)| *h < 24 && *m < 60);
                let Some(time) = time else { return usage_fail("schedule", "--at is a time of day as HH:MM") };
                return match (action.as_str(), vault) {
                    ("uninstall", _) => ExitCode::from(schedule::uninstall_night(&j)),
                    (_, Some(vault)) => ExitCode::from(schedule::install_night(&j, &vault, time, &night_args)),
                    (_, None) => usage_fail("schedule", "the following required arguments were not provided: <VAULT>"),
                };
            }
            match (action.as_str(), vault) {
                _ if let Err(e) = ["Library/LaunchAgents", ".enigma-mcp"].iter().try_for_each(|d| config::refuse_live(&config::home().join(d))) => fail(e, 1),
                ("uninstall", _) => ExitCode::from(schedule::uninstall(&j)),
                (_, Some(vault)) => ExitCode::from(schedule::install(&j, &vault)),
                (_, None) => usage_fail("schedule", "the following required arguments were not provided: <VAULT>"),
            }
        }
        Some(Cmd::Provision { vault, check }) => {
            let lock = provision::bundled_lock();
            let run = |()| if check { provision::check(&vault, &lock) } else { provision::provision(&vault, &lock, &provision::Http) };
            let r = config::refuse_live_tree(&vault).and_then(run);
            match r {
                Ok(report) => {
                    println!("{}", json::indented(&report));
                    if !check {
                        print!("{}", provision::epilogue(&report));
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e, 2),
            }
        }
    }
}

/// `error: {message}` for the command's own error kind (exit code), `error: {Kind}: {message}` (exit 1) otherwise.
fn fail(e: Error, code: u8) -> ExitCode {
    if code != 1 && matches!(e.kind, Kind::SyncError | Kind::ProvisionError) {
        eprintln!("error: {}", e.msg);
        return ExitCode::from(code);
    }
    eprintln!("error: {e}");
    ExitCode::from(1)
}

fn no_vault(usage: &str) -> ExitCode {
    eprintln!("{usage}");
    ExitCode::from(1)
}

/// enigma-mcp install-conventions (15 §2).
fn install_conventions(vault: &Path) -> ExitCode {
    if !vault.is_dir() {
        eprintln!("Vault not found: {}", vault.display());
        return ExitCode::from(1);
    }
    match config::refuse_live_tree(vault).and_then(|()| conventions::install(vault, None)) {
        Ok(c) if c.is_empty() => {
            println!("Created: nothing (already installed)");
            ExitCode::SUCCESS
        }
        Ok(c) => {
            println!("Created: {}", c.join(", "));
            ExitCode::SUCCESS
        }
        Err(e) => fail(e, 1),
    }
}

/// enigma-mcp mcp-sync (15 §6).
fn mcp_sync(check: bool, vault: Option<PathBuf>, manifest: Option<PathBuf>, config: Option<PathBuf>) -> ExitCode {
    if let Some(m) = manifest.as_ref().filter(|m| !m.is_file()) {
        let msg = format!("manifest not found at {} \u{2014} pass --manifest pointing at your checkout's mcp-servers.json", m.display());
        return usage_fail("mcp-sync", &msg);
    }
    let o = mcp_sync::Options {
        check,
        // each session starts the server in its own folder, so a relative path would name another vault there
        vault: vault.or_else(|| config::var("ENIGMA_VAULT_PATH").map(PathBuf::from)).map(|v| if v.has_root() { v } else { std::path::absolute(&v).unwrap_or(v) }.display().to_string()),
        manifest,
        config: config.unwrap_or_else(|| config::home().join(".claude.json")),
        exe: hooks::exe(),
    };
    if let Err(e) = config::refuse_live(&o.config) {
        return fail(e, 1);
    }
    ExitCode::from(mcp_sync::run(&o, &mut std::io::stdout()) as u8)
}
