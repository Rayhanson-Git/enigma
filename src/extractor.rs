//! The LLM extractor (06 §5): CLI backends, invocation, reply parsing.
use crate::error::{Error, Kind, Result};
use crate::graph::{Entity, Extraction, Relation};
use crate::text::{collapse_ws, display, split_lines, strip};
use crate::yaml::Y;
use regex::Regex;
use serde_json::Value;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

pub const ENTITY_TYPES: [&str; 7] = ["person", "organization", "domain", "topic", "project", "source", "tool"];
pub const RELATIONS: [&str; 6] = ["mentions", "works_at", "part_of", "operates_in", "about", "related_to"];
const TIMEOUT_SECS: u64 = 120;
/// How long a program may take to say its version (27 §9 step 3).
const VERSION_SECS: u64 = 10;
/// Why nothing is sent under full with no lane recorded (27 §2).
pub const NO_LANE: &str = "no cloud lane is recorded";
/// The same stop after the owner's recorded no (27 §2).
pub const REFUSED: &str = "extractor_lane is none: nothing is sent";

/// Turns one note into an extraction; tests substitute fakes.
pub trait Extract: Send + Sync {
    fn extract(&self, path: &str, content: &str) -> Result<Extraction>;
    /// Does every call leave sealed (24 §1)? Only a CLI built with the seal says yes; a stage that reads every note refuses the rest.
    fn sealed(&self) -> bool {
        false
    }
    /// The lines about agents that this run found it may not use (27 §9 step 5).
    fn alerts(&self) -> Vec<String> {
        vec![]
    }
}

/// Sends a prompt and returns the reply's JSON object; tests substitute fakes.
pub trait Complete: Send + Sync {
    fn complete_json(&self, prompt: &str) -> Result<Value>;
    /// Is each call of this backend reserved against the allowance (27 §2)? Only the counted merge judge says yes.
    fn counted(&self) -> bool {
        false
    }
    /// The agent whose allowance a stage books its call under (27 §2, §9 step 7).
    fn lane(&self) -> &str {
        crate::agents::AGENTS[0].name
    }
    /// As Extract::sealed.
    fn sealed(&self) -> bool {
        false
    }
}

/// What running a command produced.
pub enum RunOutcome {
    Exit { code: i32, stdout: String, stderr: String },
    Timeout,
    SpawnError(String),
}

pub type Runner = Box<dyn Fn(&[String], &str) -> RunOutcome + Send + Sync>;
pub type Which = Box<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

fn err(msg: impl Into<String>) -> Error {
    Error::new(Kind::ExtractorError, msg)
}

/// The extraction prompt (06 §5.3), byte for byte.
pub const PROMPT: &str = include_str!("prompts/extraction.txt");

/// PROMPT with {path} and {content} each filled once, at its own place.
pub fn prompt(path: &str, content: &str) -> String {
    let (head, rest) = PROMPT.split_once("{path}").expect("template has {path}");
    let (mid, tail) = rest.split_once("{content}").expect("template has {content}");
    [head, path, mid, content, tail].concat()
}

/// JSON value as a YAML-model value, so display() applies.
pub fn json_to_y(v: &Value) -> Y {
    match v {
        Value::Null => Y::Null,
        Value::Bool(b) => Y::Bool(*b),
        Value::Number(n) => n.as_i64().map(Y::Int).unwrap_or_else(|| Y::Float(n.as_f64().unwrap_or(f64::NAN))),
        Value::String(s) => Y::Str(s.clone()),
        Value::Array(a) => Y::Seq(a.iter().map(json_to_y).collect()),
        Value::Object(o) => Y::Map(o.iter().map(|(k, v)| (Y::Str(k.clone()), json_to_y(v))).collect()),
    }
}

fn falsy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => true,
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(Value::String(s)) => s.is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => o.is_empty(),
        _ => false,
    }
}

/// What starts a section: a graph note's are found by these words wherever they stand (05 §4 point 1).
static HEADING_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new("##+ ").expect("static regex"));

/// A reply's text on one line and with no heading in it: a graph note's mentions and relations are lines under two
/// headings (05 §2), and a reply must write none of its own.
fn one_line(v: &Value) -> String {
    HEADING_MARK.replace_all(&collapse_ws(&display(&json_to_y(v))), "").into_owned()
}

/// one_line() of a field; falsy → empty.
fn field(o: &serde_json::Map<String, Value>, k: &str) -> String {
    let v = o.get(k);
    if falsy(v) { String::new() } else { one_line(v.unwrap_or(&Value::Null)) }
}

fn known(v: String, set: &[&str], fallback: &str) -> String {
    let v = v.to_lowercase();
    if set.contains(&v.as_str()) { v } else { fallback.into() }
}

fn objects<'a>(reply: &'a Value, key: &str) -> Vec<&'a serde_json::Map<String, Value>> {
    reply.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).collect()).unwrap_or_default()
}

/// Coercion of a reply object (06 §5.2).
pub fn coerce(reply: &Value) -> Extraction {
    let mut x = Extraction::default();
    for o in objects(reply, "entities") {
        let name = field(o, "name");
        if name.is_empty() {
            continue;
        }
        let aliases: Vec<String> = match o.get("aliases") {
            Some(Value::String(s)) => s.chars().map(String::from).collect(), // edge case: a string is iterated per character
            Some(Value::Array(a)) => a.iter().map(one_line).collect(),
            _ => vec![],
        };
        // 06 §5.2: a type nobody listed is no topic; the entity is not kept
        let ty = field(o, "type").to_lowercase();
        if !ENTITY_TYPES.contains(&ty.as_str()) {
            continue;
        }
        x.entities.push(Entity {
            name,
            ty,
            aliases: aliases.into_iter().map(|a| strip(&a).to_string()).filter(|a| !a.is_empty()).collect(),
            // a line that starts with a `#` is the note's title (05 §2.3)
            summary: strip(field(o, "summary").trim_start_matches(['#', ' '])).to_string(),
        });
    }
    for o in objects(reply, "relations") {
        let (from, to) = (field(o, "from"), field(o, "to"));
        if from.is_empty() || to.is_empty() {
            continue;
        }
        // a relation makes the entity at each end when it is missing: none under a type nobody gave it
        let (from_type, to_type) = (field(o, "from_type").to_lowercase(), field(o, "to_type").to_lowercase());
        if !ENTITY_TYPES.contains(&from_type.as_str()) || !ENTITY_TYPES.contains(&to_type.as_str()) {
            continue;
        }
        x.relations.push(Relation {
            from,
            from_type,
            rel: known(field(o, "rel"), &RELATIONS, "related_to"),
            to,
            to_type,
            evidence: field(o, "evidence"),
        });
    }
    x
}

static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\x60\x60\x60(?:json)?\s*(\{.*?\})\s*\x60\x60\x60").expect("static regex"));
static LOUD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(ERROR|FATAL)\b").expect("static regex"));

/// Reply parsing (06 §5.6): Ok(object), or Err(Ok(decode detail)) / Err(Err(ExtractorError)).
pub fn parse_reply(text: &str) -> std::result::Result<Value, std::result::Result<String, Error>> {
    if let Some(c) = FENCE.captures(text) {
        return serde_json::from_str::<Value>(&c[1]).map_err(|e| Ok(e.to_string()));
    }
    for (i, _) in text.match_indices('{') {
        if let Some(Ok(v)) = serde_json::Deserializer::from_str(&text[i..]).into_iter::<Value>().next()
            && v.is_object()
        {
            return Ok(v);
        }
    }
    Err(Err(err("no JSON object in extractor output")))
}

pub fn stderr_summary(stderr: &str) -> String {
    let t = strip(stderr);
    if t.is_empty() {
        return String::new();
    }
    if let Some(l) = split_lines(t).into_iter().rev().find(|l| LOUD.is_match(l)) {
        return strip(l).chars().take(300).collect();
    }
    let n = t.chars().count();
    t.chars().skip(n.saturating_sub(300)).collect()
}

/// A CLI-backed extractor (06 §5.4–§5.7).
pub struct Cli {
    backend: String,
    model: String,
    which: Which,
    runner: Runner,
    seal: Option<Seal>,
    /// The state folder whose recorded no (27 §2) is looked up again before each call.
    state: Option<PathBuf>,
    /// The state folder whose allowance (27 §2) counts the retry; the caller reserves the first call.
    allowance: Option<PathBuf>,
    /// The merge judge under a recorded lane or cap: it reserves its own first call too and follows the halts (27 §2).
    counted: bool,
}

/// The settings of the sealed command (24 §1), read from the switches.
#[derive(Debug, Clone)]
pub struct Seal {
    state: PathBuf,
    /// The agents' program and home switches that are set (24 §1 rules 1 and 4), by switch name.
    paths: Vec<(&'static str, PathBuf)>,
    timeout: u64,
    /// `agent_check` is on: the agents' checked lines are used (27 §9 step 6).
    checked: bool,
}

impl Seal {
    fn path(&self, switch: &str) -> Option<&PathBuf> {
        self.paths.iter().find(|(k, _)| *k == switch).map(|(_, p)| p)
    }

    /// None when the switch `seal` is off.
    pub fn from_switches(state: &std::path::Path) -> Option<Seal> {
        let sw = crate::switches::Switches::load(state);
        sw.on("seal").then(|| Seal {
            state: state.to_path_buf(),
            paths: crate::agents::AGENTS.iter().flat_map(|a| [Some(a.bin_switch), a.home.map(|h| h.0)]).flatten().filter_map(|k| Some((k, sw.path(k)?))).collect(),
            timeout: sw.path("call_timeout").and_then(|p| p.to_string_lossy().trim().parse().ok()).filter(|t| *t > 0).unwrap_or(TIMEOUT_SECS),
            checked: sw.on("agent_check"),
        })
    }
}

const SEAL_KEEP: [&str; 13] = [
    "HOME", "USER", "LOGNAME", "LANG", "TMPDIR", "SSL_CERT_FILE", "SSL_CERT_DIR", "NODE_EXTRA_CA_CERTS", "REQUESTS_CA_BUNDLE", "CURL_CA_BUNDLE",
    "HTTPS_PROXY", "HTTP_PROXY", "NO_PROXY",
];
#[cfg(not(windows))]
const SEAL_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
/// What a Windows program needs to start and reach the network, passed on besides SEAL_KEEP (24 §1 rule 4).
#[cfg(windows)]
const SEAL_KEEP_WINDOWS: [&str; 12] =
    ["SystemRoot", "SystemDrive", "windir", "ComSpec", "PATHEXT", "TEMP", "TMP", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "HOMEDRIVE", "HOMEPATH"];
/// Texts that say the CLI could not sign in or may not run: a run failure, not the note's (24 §1 rule 7).
static RUN_FAILURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)not logged in|log ?in|sign ?in|authenticat|unauthori[sz]ed|\b40[13]\b|api key|credit balance").expect("static regex")
});
/// Texts that say a usage or rate limit was hit: the lane rests, the run goes on (27 §2).
static USAGE_LIMIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)usage limit|rate limit|quota|\b429\b|too many requests").expect("static regex"));

/// The kind of a failing call from the CLI's own last stderr line or error text (24 §1 rule 7, 27 §2).
fn classify(text: &str, msg: String) -> Error {
    if USAGE_LIMIT.is_match(text) {
        Error::new(Kind::UsageLimit, msg)
    } else if RUN_FAILURE.is_match(text) {
        run_failure(msg)
    } else {
        err(msg)
    }
}

fn run_failure(msg: impl Into<String>) -> Error {
    Error::new(Kind::RunFailure, msg)
}

/// An extractor variable as given: an empty value is a value, not unset (D3).
fn raw_var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The payload of an inline base64 picture, sound or film (24 §1 rule 8); a wrapped payload's further lines are
/// long runs of the base64 letters with no space, which no line of prose is. It may start on the line after the comma.
static INLINE_MEDIA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"((?i:data:(?:image|audio|video)/[a-z0-9.+-]+(?:;[^;,\s]*)*?;base64,))(?:[A-Za-z0-9+/=]+|\s*[A-Za-z0-9+/=]{40,})(?:\r?\n[ \t]*[A-Za-z0-9+/=]{40,})*").expect("static regex"));

impl Cli {
    /// Only the backend name is checked here; the executable is looked up at each invocation.
    pub fn new(backend: Option<&str>, model: &str, which: Which, runner: Runner) -> Result<Cli> {
        let backend = backend.map(String::from).or_else(|| raw_var("ENIGMA_EXTRACTOR")).unwrap_or_else(|| crate::agents::DEFAULT.into());
        if crate::agents::get(&backend).is_none() {
            return Err(err(format!("Unknown backend: {backend}")));
        }
        Ok(Cli { backend, model: model.into(), which, runner, seal: None, state: None, allowance: None, counted: false })
    }

    /// Its row of the agents table; an extractor with no lane (27 §2) has none.
    fn agent(&self) -> Result<&'static crate::agents::Agent> {
        crate::agents::get(&self.backend).ok_or_else(|| err(format!("Unknown backend: {}", self.backend)))
    }

    fn reads_json(&self) -> bool {
        self.agent().is_ok_and(|a| a.reply == crate::agents::Reply::Json)
    }

    /// The same extractor, sealed when the switch `seal` is on in this state folder (24 §1).
    pub fn sealed_by(mut self, state: Option<&std::path::Path>) -> Cli {
        self.seal = state.and_then(Seal::from_switches);
        self.state = state.map(PathBuf::from);
        self
    }

    /// The sealed program (24 §1 rule 1).
    fn sealed_program(&self, seal: &Seal) -> Result<PathBuf> {
        let b = self.backend.as_str();
        let exe = seal.path(self.agent()?.bin_switch).cloned().or_else(|| (self.which)(b)).ok_or_else(|| run_failure(format!("{b} CLI not found")))?;
        if !exe.is_absolute() {
            return Err(run_failure(format!("the sealed command needs an absolute path to {b}, got {}", exe.display())));
        }
        Ok(exe)
    }

    /// The sealed command line (24 §1 rule 2); `folder` is the call's empty working folder.
    pub fn sealed_argv(&self, seal: &Seal, folder: &std::path::Path) -> Result<Vec<String>> {
        let mut argv = vec![self.sealed_program(seal)?.to_string_lossy().into_owned()];
        argv.extend(self.agent()?.sealed_args(&self.model, &folder.to_string_lossy(), seal.checked));
        Ok(argv)
    }

    /// The sealed environment (24 §1 rule 4).
    fn sealed_env(&self, seal: &Seal, exe: &std::path::Path) -> Result<Vec<(String, String)>> {
        let mut env: Vec<(String, String)> = vec![];
        for k in SEAL_KEEP {
            for name in [k.to_string(), k.to_ascii_lowercase()] {
                if let Ok(v) = std::env::var(&name) {
                    env.push((name, v));
                }
            }
        }
        let dir = exe.parent().unwrap_or(std::path::Path::new(""));
        #[cfg(not(windows))]
        env.push(("PATH".into(), format!("{}:{SEAL_PATH}", dir.to_string_lossy())));
        #[cfg(windows)]
        {
            for k in SEAL_KEEP_WINDOWS {
                if let Ok(v) = std::env::var(k) {
                    env.push((k.to_string(), v));
                }
            }
            let root = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
            let path = std::env::join_paths([dir.to_path_buf(), root.join("System32"), root]).map_err(|e| run_failure(format!("the sealed PATH: {e}")))?;
            env.push(("PATH".into(), path.to_string_lossy().into_owned()));
        }
        env.extend([("ENIGMA_CHILD", "1"), ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"), ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")].map(|(k, v)| (k.to_string(), v.to_string())));
        let agent = self.agent()?;
        if let Some((switch, var)) = agent.home {
            let home = seal.path(switch).ok_or_else(|| run_failure(format!("sealed {} calls need the switch {switch}: only a home of its own keeps AGENTS.md out", agent.name)))?;
            env.push((var.into(), home.to_string_lossy().into_owned()));
        }
        Ok(env)
    }

    /// One sealed call (24 §1) → the reply text.
    fn invoke_sealed(&self, seal: &Seal, prompt: &str) -> Result<String> {
        // rule 8: a picture, sound or film written into a note as a data: URI stays home
        let prompt = INLINE_MEDIA.replace_all(prompt, "${1}[inline media removed]");
        let prompt = prompt.as_ref();
        let clock = Instant::now();
        let result = self.sealed_run(seal, prompt, &[]).and_then(|(code, stdout, stderr, _)| match code {
            0 => self.read_sealed(&stdout),
            _ => Err(self.exit_error(code, &stdout, &stderr)),
        });
        let used = result.as_ref().ok().and_then(|(_, used)| used.clone());
        self.log_call(seal, &clock, used, result.as_ref().err());
        result.map(|(text, _)| text)
    }

    /// One sealed run (24 §1 rules 1 to 5 and 7): the folder with `files` in it (none but for the safety check,
    /// 27 §9), the line, the environment, the clock → what the program wrote: (standard output, standard error,
    /// the last-message file when it wrote one), after its exit code.
    fn sealed_run(&self, seal: &Seal, prompt: &str, files: &[(&str, String)]) -> Result<(i32, String, String, String)> {
        let b = &self.backend;
        let folder = std::env::temp_dir().join(format!("enigma-seal-{}-{}", std::process::id(), fastrand::u64(..)));
        // the folder must be new: one that is already there is not ours
        std::fs::create_dir(&folder).map_err(|e| Error::io(&e, &folder))?;
        let result = (|| {
            let mut argv = self.sealed_argv(seal, &folder)?;
            for (name, text) in files {
                std::fs::write(folder.join(name), text).map_err(|e| Error::io(&e, &folder))?;
            }
            if !files.is_empty() {
                argv.extend(self.agent()?.check_args(&folder.to_string_lossy()));
            }
            let env = self.sealed_env(seal, std::path::Path::new(&argv[0]))?;
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..]).env_clear().envs(env).current_dir(&folder);
            match run_command(cmd, prompt, seal.timeout, true) {
                RunOutcome::Timeout => Err(err(format!("{b} timed out after {}s", seal.timeout))),
                RunOutcome::SpawnError(e) => Err(run_failure(format!("failed to run {b}: {e}"))),
                RunOutcome::Exit { code, stdout, stderr } => Ok((code, stdout, stderr, std::fs::read_to_string(folder.join("last.txt")).unwrap_or_default())),
            }
        })();
        let _ = std::fs::remove_dir_all(&folder);
        result
    }

    /// The error of a sealed call that exited with a failing code (24 §1 rule 7).
    pub(crate) fn exit_error(&self, code: i32, stdout: &str, stderr: &str) -> Error {
        let msg = format!("{} exited {code}: {}", self.backend, stderr_summary(&format!("{stderr}\n{stdout}")));
        // the CLI's own last stderr line and claude's own is_error reply only: a note or a reply may mention a login (24 §1 rule 7)
        let last = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
        let said = self.claude_error(stdout).unwrap_or_default();
        classify(&format!("{said}\n{last}"), msg)
    }

    /// One line of `calls.jsonl` (24 §1 rule 6): no prompt or reply text.
    fn log_call(&self, seal: &Seal, clock: &Instant, used: Option<String>, failed: Option<&Error>) {
        let outcome = failed.map_or("ok".to_string(), |e| format!("{:?}", e.kind));
        let line = serde_json::json!({"at": crate::text::now().strftime("%Y-%m-%d %H:%M:%S").to_string(), "backend": self.backend, "asked": self.model, "used": used, "ms": clock.elapsed().as_millis() as u64, "outcome": outcome});
        let log = seal.state.join("calls.jsonl");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
            let _ = writeln!(f, "{line}");
        }
    }

    /// The safety check's call (27 §9 step 1): the sealed call as the night makes it, in a folder that holds
    /// `files`, with the agent's own record asked for → (exit code, standard output, standard error, last message).
    pub fn check_call(&self, prompt: &str, files: &[(&str, String)]) -> Result<(i32, String, String, String)> {
        let seal = self.seal.as_ref().ok_or_else(|| err("the agent check needs the seal on"))?;
        let clock = Instant::now();
        let result = self.sealed_run(seal, prompt, files);
        self.log_call(seal, &clock, None, result.as_ref().err());
        result
    }

    /// What a passed check covers (27 §9 step 3): the program, its version, and the sealed line with the names of
    /// the environment passed on, as a hash.
    pub fn covered(&self) -> Result<(String, String, String)> {
        let seal = self.seal.as_ref().ok_or_else(|| err("the agent check needs the seal on"))?;
        let (b, agent) = (&self.backend, self.agent()?);
        let exe = self.sealed_program(seal)?;
        let env = self.sealed_env(seal, &exe)?;
        let mut cmd = Command::new(&exe);
        cmd.arg("--version").env_clear().envs(env).current_dir(std::env::temp_dir());
        let version = match run_command(cmd, "", VERSION_SECS, true) {
            RunOutcome::Exit { code: 0, stdout, .. } => stdout.lines().map(str::trim).find(|l| !l.is_empty()).map(String::from),
            _ => None,
        }
        .ok_or_else(|| run_failure(format!("the version of {b} cannot be read")))?;
        // the line, the names that may pass into its environment (not which of them this caller has set), and the
        // agent's home with the instruction and settings files the program reads there
        let mut parts = agent.sealed_args("{model}", "{folder}", seal.checked);
        parts.extend(SEAL_KEEP.map(String::from));
        parts.push(crate::agents::RULES.into());
        if let Some(home) = agent.home.and_then(|(switch, _)| seal.path(switch)) {
            parts.push(home.to_string_lossy().into_owned());
            parts.extend(["AGENTS.md", "config.toml"].map(|f| std::fs::read(home.join(f)).map_or("-".into(), |b| crate::store::sha256_hex(&b))));
        }
        Ok((exe.to_string_lossy().into_owned(), version, crate::store::sha256_hex(parts.join("\n").as_bytes())))
    }

    /// The `result` of claude's JSON reply when it says `is_error`; any other output is never read (24 §1 rule 7).
    fn claude_error(&self, stdout: &str) -> Option<String> {
        if !self.reads_json() {
            return None;
        }
        let v: Value = serde_json::from_str(stdout.trim()).ok()?;
        v.get("is_error").and_then(Value::as_bool).unwrap_or(false).then(|| v.get("result").and_then(Value::as_str).unwrap_or_default().to_string())
    }

    /// The reply of a sealed call (24 §1 rule 6) → (text, the model that answered).
    pub(crate) fn read_sealed(&self, stdout: &str) -> Result<(String, Option<String>)> {
        if !self.reads_json() {
            return Ok((stdout.to_string(), None));
        }
        let b = &self.backend;
        let Ok(v) = serde_json::from_str::<Value>(stdout.trim()) else { return Err(err(format!("{b} reply is not JSON: {}", stderr_summary(stdout)))) };
        let text = v.get("result").and_then(Value::as_str).unwrap_or_default().to_string();
        if v.get("is_error").and_then(Value::as_bool).unwrap_or(false) {
            let msg = format!("{b} reported an error: {}", stderr_summary(&text));
            return Err(classify(&text, msg));
        }
        let used = v.get("modelUsage").and_then(Value::as_object).and_then(|m| m.keys().next().cloned());
        Ok((text, used))
    }

    /// The command line for one invocation (06 §5.4; 24 §1 when sealed, shown with a placeholder folder).
    pub fn argv(&self) -> Result<Vec<String>> {
        if let Some(seal) = &self.seal {
            return self.sealed_argv(seal, std::path::Path::new("{folder}"));
        }
        let backend = self.backend.as_str();
        let exe = (self.which)(backend).ok_or_else(|| err(format!("{backend} CLI not found on PATH")))?;
        let path = exe.to_string_lossy().into_owned();
        let ext = exe.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut argv: Vec<String> = match ext.as_str() {
            "cmd" | "bat" => vec!["cmd".into(), "/c".into(), path],
            "ps1" => ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"].iter().map(|s| s.to_string()).chain([path]).collect(),
            _ => vec![path],
        };
        // note text is untrusted, so the extractor gets no tools unless the owner opts out
        argv.extend(self.agent()?.unsealed_args(&self.model, !crate::config::falsy("ENIGMA_EXTRACTOR_NO_TOOLS")));
        Ok(argv)
    }

    /// The extraction extractor (06 §5.8) with the real process runner, sealed when switched (24 §1).
    pub fn extraction(backend: Option<&str>, state: Option<&std::path::Path>) -> Result<Cli> {
        let model = raw_var("ENIGMA_EXTRACT_MODEL").unwrap_or_else(|| "haiku".into());
        Ok(Cli::new(backend, &model, which_box(), Box::new(run_process))?.sealed_by(state))
    }

    /// One lane's extractor (27 §2): claude with the extraction model, codex with its own default; sealed when switched.
    pub fn for_lane(lane: &str, state: &std::path::Path) -> Result<Cli> {
        let model = match crate::agents::get(lane).and_then(|a| a.extract_model) {
            Some(default) => raw_var("ENIGMA_EXTRACT_MODEL").unwrap_or_else(|| default.into()),
            None => String::new(),
        };
        let cli = Cli::new(Some(lane), &model, which_box(), Box::new(run_process))?.sealed_by(Some(state));
        Ok(Cli { allowance: Some(state.to_path_buf()), ..cli })
    }

    /// The extractor of full with no lane recorded, or of the recorded no (27 §2): it starts nothing, and every note or
    /// batch it is given waits. `why` stands where a model's name would: it is what the stop says.
    pub(crate) fn no_lane(why: &str) -> Cli {
        Cli { backend: String::new(), model: why.into(), which: which_box(), runner: Box::new(run_process), seal: None, state: None, allowance: None, counted: false }
    }

    /// The consolidation extractor (06 §5.8), sealed when switched (24 §1): the merge judge. A recorded lane
    /// decides its backend, or it is not built; under a lane or a cap it is counted (27 §2).
    pub fn consolidation(backend: Option<&str>, state: Option<&std::path::Path>) -> Result<Cli> {
        let model = raw_var("ENIGMA_CONSOLIDATE_MODEL").unwrap_or_else(|| "sonnet".into());
        // the owner's recorded no (27 §2): the judge reads nothing, whatever the flag or the mode
        if state.is_some_and(|st| crate::switches::Switches::load(st).no_cloud()) {
            return Ok(Cli::no_lane(REFUSED));
        }
        // a flag with an unknown name skips the lane, so Cli::new refuses it by name as before
        let state_known = state.filter(|_| backend.is_none_or(|b| crate::agents::get(b).is_some()));
        let lane = match state_known {
            Some(st) => crate::lanes::judge_backend(st)?,
            None => None,
        };
        // under full the judge reads only a recorded lane: with none it makes no call and its batches wait
        if lane.is_none() && state_known.is_some_and(|st| crate::switches::Switches::load(st).mode("mode") == "full") {
            return Ok(Cli::no_lane(NO_LANE));
        }
        let cli = Cli::new(lane.or(backend), &model, which_box(), Box::new(run_process))?.sealed_by(state);
        // 27 §9 step 5: a judge no lane names is checked here; one a lane names was checked when the lane was read
        if let Some(st) = state.filter(|st| lane.is_none() && crate::switches::Switches::load(st).on("agent_check")) {
            let agent = cli.agent()?;
            crate::agents::usable(st, agent, &cli).map_err(|line| err(format!("the merge judge cannot use {}: {line}", agent.title)))?;
        }
        let counted = state.filter(|st| {
            let sw = crate::switches::Switches::load(st);
            lane.is_some() || sw.path("daily_calls").is_some() || cli.agent().ok().and_then(|a| a.week_cap).is_some_and(|cap| sw.path(cap).is_some())
        });
        Ok(Cli { counted: counted.is_some(), allowance: counted.map(PathBuf::from), ..cli })
    }

    fn invoke(&self, prompt: &str) -> Result<String> {
        // under lite a call may be uncounted, so the no is not left to `lanes::reserve` alone
        if self.state.as_deref().is_some_and(|st| crate::switches::Switches::load(st).no_cloud()) {
            return Err(Error::new(Kind::CapReached, REFUSED));
        }
        // 27 §1: text for Codex is always redacted, whoever calls
        let redacted;
        let prompt = if self.agent().is_ok_and(|a| a.redacted) {
            redacted = crate::redact::redact(prompt).0;
            redacted.as_str()
        } else {
            prompt
        };
        if let Some(seal) = &self.seal {
            return self.invoke_sealed(seal, prompt);
        }
        let b = &self.backend;
        match (self.runner)(&self.argv()?, prompt) {
            RunOutcome::Timeout => Err(err(format!("{b} timed out after {TIMEOUT_SECS}s"))),
            RunOutcome::SpawnError(e) => Err(err(format!("failed to run {b}: {e}"))),
            RunOutcome::Exit { code: 0, stdout, .. } => Ok(stdout),
            RunOutcome::Exit { code, stderr, .. } => {
                let line = stderr_summary(&stderr);
                let msg = format!("{b} exited {code}: {line}");
                // 27 §2: a usage limit rests the lane whatever the seal; every other failure stays the note's (06 §5.7)
                Err(if USAGE_LIMIT.is_match(&line) { Error::new(Kind::UsageLimit, msg) } else { err(msg) })
            }
        }
    }
}

impl Complete for Cli {
    /// complete_json (06 §5.7). The counted merge judge first reserves its call, and a resting lane gets none (27 §2).
    fn complete_json(&self, prompt: &str) -> Result<Value> {
        // full with no lane: a reached cap's stop, so the note or the batch waits and costs no attempt (27 §2)
        if self.backend.is_empty() {
            return Err(Error::new(Kind::CapReached, self.model.clone()));
        }
        let Some(state) = self.allowance.as_deref().filter(|_| self.counted) else { return self.ask(prompt) };
        let lane = self.backend.as_str();
        let rests = |until| Error::new(Kind::Deferred, format!("the {lane} lane rests until {until} after a usage limit"));
        if let Some(until) = crate::lanes::resting(state, lane) {
            return Err(rests(until));
        }
        crate::lanes::reserve(state, lane)?;
        match self.ask(prompt) {
            Err(e) if e.kind == Kind::UsageLimit => Err(rests(crate::lanes::halt(state, lane)?)),
            reply => reply,
        }
    }

    fn counted(&self) -> bool {
        self.counted
    }

    fn lane(&self) -> &str {
        &self.backend
    }

    fn sealed(&self) -> bool {
        self.seal.is_some()
    }
}

impl Cli {
    /// One prompt, with exactly one retry on a parse failure (06 §5.7).
    fn ask(&self, prompt: &str) -> Result<Value> {
        if let Ok(v) = parse_reply(&self.invoke(prompt)?) {
            return Ok(v);
        }
        let again = format!("{prompt}\n\nYour previous reply was not valid JSON. Reply with ONLY the JSON object.");
        // 27 §2: the retry is a cloud call of its own
        if let Some(state) = &self.allowance {
            crate::lanes::reserve(state, &self.backend)?;
        }
        match parse_reply(&self.invoke(&again)?) {
            Ok(v) => Ok(v),
            Err(Ok(detail)) => Err(err(format!("invalid JSON after retry: {detail}"))),
            Err(Err(e)) => Err(e),
        }
    }
}

impl Extract for Cli {
    fn extract(&self, path: &str, content: &str) -> Result<Extraction> {
        Ok(coerce(&self.complete_json(&prompt(path, content))?))
    }

    fn sealed(&self) -> bool {
        self.seal.is_some()
    }
}

fn which_box() -> Which {
    Box::new(which_on_path)
}

/// Finds an executable file named name on PATH.
#[cfg(unix)]
pub fn which_on_path(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file() && std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0))
}

/// Finds name on PATH, trying each PATHEXT extension in turn (06 §5.4).
#[cfg(windows)]
pub fn which_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts = std::env::var("PATHEXT").ok().filter(|e| !e.is_empty()).unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into());
    // a name given with its extension is tried as it stands first
    let as_given = std::path::Path::new(name).extension().map(|_| name.to_string());
    let names: Vec<String> = as_given.into_iter().chain(exts.split(';').filter(|e| !e.is_empty()).map(|e| format!("{name}{e}"))).collect();
    std::env::split_paths(&path).find_map(|d| names.iter().map(|n| d.join(n)).find(|p| p.is_file()))
}

/// A finished process's exit code; death by a POSIX signal is minus the signal number.
pub fn exit_code(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.code().unwrap_or_else(|| -status.signal().unwrap_or(0))
    }
    #[cfg(not(unix))]
    status.code().unwrap_or(0)
}

/// Runs argv with the prompt on stdin; stdout/stderr decoded with replacement.
pub fn run_process(argv: &[String], stdin: &str) -> RunOutcome {
    run_process_for(argv, stdin, TIMEOUT_SECS)
}

/// run_process with its own timeout in seconds.
pub fn run_process_for(argv: &[String], stdin: &str, timeout_secs: u64) -> RunOutcome {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    run_command(cmd, stdin, timeout_secs, false)
}

/// Runs a prepared command with the prompt on stdin; `group` starts it in its own process group, killed whole at the deadline.
pub fn run_command(mut cmd: Command, stdin: &str, timeout_secs: u64, group: bool) -> RunOutcome {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    if group {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    // Windows has no process groups here: the child alone is killed at the deadline
    #[cfg(not(unix))]
    let _ = group;
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return RunOutcome::SpawnError(e.to_string()),
    };
    let input = stdin.as_bytes().to_vec();
    let mut sin = child.stdin.take();
    let feeder = std::thread::spawn(move || {
        if let Some(s) = sin.as_mut() {
            let _ = s.write_all(&input);
        }
    });
    let (mut so, mut se) = (child.stdout.take(), child.stderr.take());
    let out = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(s) = so.as_mut() {
            let _ = s.read_to_end(&mut b);
        }
        b
    });
    let errs = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(s) = se.as_mut() {
            let _ = s.read_to_end(&mut b);
        }
        b
    });
    let (start, limit) = (Instant::now(), Duration::from_secs(timeout_secs));
    // the whole group: a CLI's own children must not outlive the call (24 §1 rule 5)
    let kill_group = |pid: u32| {
        #[cfg(unix)]
        if group {
            unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
        }
        #[cfg(not(unix))]
        let _ = pid;
    };
    // a program it started may still hold a pipe after it exits: that is waited for within the same deadline, and the
    // child is reaped only once its output is in, so until then its id, and so its group, cannot be anyone else's
    let status = loop {
        if feeder.is_finished() && out.is_finished() && errs.is_finished() {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {}
                Err(e) => return RunOutcome::SpawnError(e.to_string()),
            }
        }
        if start.elapsed() >= limit {
            // readers still blocked by a holder outside the group are left behind: they must not hold the call
            kill_group(child.id());
            let _ = child.kill();
            let _ = child.wait();
            return RunOutcome::Timeout;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let _ = feeder.join();
    let stdout = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&errs.join().unwrap_or_default()).into_owned();
    RunOutcome::Exit { code: exit_code(status), stdout, stderr }
}
