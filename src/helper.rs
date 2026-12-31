//! The embedding helper (19 §3): `llama-server` as its own process, reached over loopback HTTP.
use crate::store::file_sha256;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

pub const LOCK: &str = "helper.lock";
pub const LOG: &str = "helper.log";
/// Exit code of a process ended by its guard (19 §3.5).
pub const GUARD_EXIT: i32 = 75;
// measured, not taste: video fails at the server's default batch of 512
const MODEL_FLAGS: [&str; 11] = ["--embedding", "-c", "8192", "-b", "8192", "-ub", "8192", "-np", "1", "--video-fps", "1"];
// two threads: the graphics chip does the work, and more of them only wait (40 §4)
const RERANK_FLAGS: [&str; 11] = ["--rerank", "-c", "8192", "-b", "2048", "-ub", "2048", "-np", "4", "-t", "2"];
/// The reranker's folder in the state folder.
pub const RERANK_DIR: &str = "rerank";
const READY_WITHIN: Duration = Duration::from_secs(120);
const HEALTH_WITHIN: Duration = Duration::from_secs(2);
const REQUEST_CAP: Duration = Duration::from_secs(600);
const TERM_GRACE: Duration = Duration::from_secs(5);
/// How often a stop makes a check that cannot be made (19 §3.4).
const STOP_READS: usize = 5;
const GUARD_GRACE: Duration = Duration::from_secs(15);
// long enough that a pause between two searches seldom loads the model again
const DEFAULT_IDLE_SECONDS: u64 = 300;
const REPLY_LIMIT: u64 = 64 << 20;
const START_TRIES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Pin,
    Start,
    Server,
    Deadline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub fault: Fault,
    pub msg: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} fault: {}", format!("{:?}", self.fault).to_lowercase(), self.msg)
    }
}

pub type Res<T> = std::result::Result<T, Failure>;

fn fail<T>(fault: Fault, msg: impl Into<String>) -> Res<T> {
    Err(Failure { fault, msg: msg.into() })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Load {
    Text,
    Full,
    /// The reranker's server (40 §4), in a folder of its own.
    Rerank,
}

impl Load {
    fn name(self) -> &'static str {
        match self {
            Load::Text => "text",
            Load::Full => "full",
            Load::Rerank => "rerank",
        }
    }
}

/// 19 §3.1.
#[derive(Debug, Clone)]
pub struct Settings {
    pub server: PathBuf,
    pub model: PathBuf,
    pub model_sha256: String,
    pub mmproj: Option<PathBuf>,
    pub mmproj_sha256: Option<String>,
    pub idle_seconds: u64,
}

/// The switch that holds a setting's value (22 §1): `ENIGMA_EG2_MODEL` → `eg2_model`.
pub fn switch_of(variable: &str) -> String {
    variable.trim_start_matches("ENIGMA_").to_ascii_lowercase()
}

impl Settings {
    pub fn from(var: impl Fn(&str) -> Option<String>) -> Res<Settings> {
        // the switch first: it is where a setup records the value, and what the night's reader can act on
        let unset = |name: &str| Failure { fault: Fault::Pin, msg: format!("{0} is not set (the switch {0}, or the variable {name})", switch_of(name)) };
        let need = |name: &str| var(name).ok_or_else(|| unset(name));
        Ok(Settings {
            server: var("ENIGMA_EG2_SERVER").unwrap_or_else(|| "llama-server".into()).into(),
            model: need("ENIGMA_EG2_MODEL")?.into(),
            model_sha256: need("ENIGMA_EG2_MODEL_SHA256")?,
            mmproj: var("ENIGMA_EG2_MMPROJ").map(PathBuf::from),
            mmproj_sha256: var("ENIGMA_EG2_MMPROJ_SHA256"),
            idle_seconds: var("ENIGMA_EG2_IDLE_SECONDS").and_then(|v| v.trim().parse().ok()).unwrap_or(DEFAULT_IDLE_SECONDS),
        })
    }

    pub fn from_env() -> Res<Settings> {
        Self::from(crate::config::var)
    }
}

/// The model id (19 §3.1): the text model's file name and the start of its pin.
pub fn model_id(s: &Settings) -> String {
    let stem = s.model.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{stem}:{}", s.model_sha256.to_lowercase().chars().take(16).collect::<String>())
}

type PinKey = (PathBuf, u128, u64);
// a file whose time and size did not change keeps its hash: the text model is half a gigabyte (22 §3 step 6)
static PINS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<PinKey, String>>> = std::sync::LazyLock::new(Default::default);

fn hash_of(file: &Path) -> std::io::Result<String> {
    let m = std::fs::metadata(file)?;
    let at = m.modified()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let key = (file.to_path_buf(), at, m.len());
    if let Some(h) = PINS.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return Ok(h.clone());
    }
    let h = file_sha256(file)?;
    PINS.lock().unwrap_or_else(|e| e.into_inner()).insert(key, h.clone());
    Ok(h)
}

fn check_pin(file: &Path, pin: &str) -> Res<()> {
    match hash_of(file) {
        Ok(found) if found.eq_ignore_ascii_case(pin.trim()) => Ok(()),
        Ok(_) => fail(Fault::Pin, format!("{} does not match its pinned SHA-256", file.display())),
        Err(e) => fail(Fault::Pin, format!("{e}: {}", file.display())),
    }
}

#[derive(Serialize, Deserialize)]
struct Lock {
    pid: u32,
    port: u16,
    load: String,
    model: String,
    server: String,
    /// The server's creation time as the system reports it; a lock of an older build has none (19 §3.2 step 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    started: Option<u64>,
}

fn read_lock(state: &Path) -> Option<Lock> {
    serde_json::from_slice(&std::fs::read(state.join(LOCK)).ok()?).ok()
}

/// How long a check may spend reading a process's command line (Windows, 19 §3).
const READ_WITHIN: Duration = Duration::from_secs(2);

/// Does a process's command line name `server` and `--port {port}`? A line read on Windows is compared without
/// letter case, quotes or `.exe`, on both sides (19 §3.2 step 2).
pub fn names_server(line: &str, server: &str, port: u16, windows: bool) -> bool {
    let (line, server) = if windows { (crate::nightly::windows_command(line), crate::nightly::windows_command(server)) } else { (line.to_string(), server.to_string()) };
    line.contains(&server) && line.contains(&format!("--port {port} "))
}

/// The check of 19 §3.2 step 2 for a live process, over what was read of it: the recorded and the present creation
/// time, and its command line (None: not read). None: unchecked.
pub fn is_server(recorded: Option<u64>, now: Option<u64>, line: impl FnOnce() -> Option<String>, server: &str, port: u16, windows: bool) -> Option<bool> {
    let same = match (recorded, now) {
        // the pid went to another process: nothing of it is read
        (Some(recorded), Some(now)) if recorded != now => return Some(false),
        (recorded, now) => recorded.is_some() && now.is_some(),
    };
    match line() {
        Some(line) if !line.is_empty() => Some(names_server(&line, server, port, windows)),
        // the recorded process by its creation time, whose command line cannot be read: it keeps its lock
        Some(_) if !same => Some(false),
        _ => None,
    }
}

/// Is the lock's process alive and still the server it recorded, on the port it recorded? None: unchecked.
fn check_server(lock: &Lock, within: Duration) -> Option<bool> {
    if !os::alive(lock.pid) {
        return Some(false);
    }
    let now = lock.started.and_then(|_| os::started(lock.pid));
    is_server(lock.started, now, || os::command_line(lock.pid, within.min(READ_WITHIN)), &lock.server, lock.port, cfg!(windows))
}

/// What a child wrote to its output, when it ended well and its output reached its end within the time given.
#[cfg(any(windows, test))]
fn read_within(mut child: std::process::Child, within: Duration) -> Option<String> {
    use std::io::Read;
    let mut out = child.stdout.take()?;
    let (done, text) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        let _ = done.send(text);
    });
    let until = std::time::Instant::now() + within;
    let read = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if std::time::Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    if !read {
        return None;
    }
    // never joined: what the child left behind can hold the pipe open, and the reader then ends with it (19 §3)
    text.recv_timeout(until.saturating_duration_since(std::time::Instant::now()).max(Duration::from_millis(100))).ok()
}

#[cfg(unix)]
mod os {
    use std::process::Command;
    use std::time::Duration;

    pub fn alive(pid: u32) -> bool {
        let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
        // collected first when it is our own child: a child that has exited still answers signal 0
        pid > 1 && unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) != pid && libc::kill(pid, 0) == 0 }
    }

    pub fn signal_group(pid: u32, kill: bool) {
        if let Ok(pid) = libc::pid_t::try_from(pid)
            && pid > 1
        {
            unsafe { libc::kill(-pid, if kill { libc::SIGKILL } else { libc::SIGTERM }) };
        }
    }

    pub fn command_line(pid: u32, _within: Duration) -> Option<String> {
        let out = Command::new("ps").args(["-o", "command=", "-p", &pid.to_string()]).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// The creation time of a process, where this system reports it: with it a pid names one process even after the
    /// pid is given out again.
    #[cfg(target_os = "macos")]
    pub fn started(pid: u32) -> Option<u64> {
        let pid = libc::pid_t::try_from(pid).ok()?;
        let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
        // SAFETY: proc_bsdinfo is plain numbers and byte arrays, for which all zeros is a value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        // SAFETY: `info` is a live buffer of `size` bytes, and the call writes no more than that.
        let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
        (got == size).then(|| info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
    }

    #[cfg(target_os = "linux")]
    pub fn started(pid: u32) -> Option<u64> {
        // field 22 of the stat line, in clock ticks since the system started; the name before it can hold spaces and brackets
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn started(_pid: u32) -> Option<u64> {
        None
    }

    /// Starts the command in its own process group, so the group can be stopped as one.
    pub fn spawn(cmd: &mut Command) -> std::io::Result<u32> {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0).spawn().map(|child| child.id())
    }

    pub fn parent() -> u32 {
        unsafe { libc::getppid() }.cast_unsigned()
    }
}

#[cfg(windows)]
mod os {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::{LazyLock, Mutex};
    use std::time::Duration;

    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const HANDLE_FLAG_INHERIT: u32 = 1;

    // kernel32, which std always links: a liveness check runs on every query and every 100 ms of a start
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn GetExitCodeProcess(process: *mut c_void, code: *mut u32) -> i32;
        fn GetProcessTimes(process: *mut c_void, created: *mut u64, exited: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
    }

    /// The creation time of a running process: with it a pid names one process even after Windows reuses the pid.
    pub fn started(pid: u32) -> Option<u64> {
        // SAFETY: plain values in; a null handle is checked below.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let (mut code, mut created, mut exited, mut kernel, mut user) = (0u32, 0u64, 0u64, 0u64, 0u64);
        // SAFETY: the handle is open; `code` is a live u32 the call writes.
        let running = unsafe { GetExitCodeProcess(handle, &mut code) } != 0 && code == STILL_ACTIVE;
        // SAFETY: the handle is open; each u64 is a live 8-byte FILETIME the call writes.
        let timed = running && unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) } != 0;
        // SAFETY: the handle was opened above and is closed once, here.
        unsafe { CloseHandle(handle) };
        timed.then_some(created)
    }

    pub fn alive(pid: u32) -> bool {
        started(pid).is_some()
    }

    fn quiet(program: &str) -> Command {
        let mut cmd = Command::new(program);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
        cmd
    }

    /// Windows has no SIGTERM: the process and every process it started end at once (19 §3.4).
    pub fn signal_group(pid: u32, _kill: bool) {
        let _ = quiet("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
    }

    static LINES: LazyLock<Mutex<HashMap<(u32, u64), String>>> = LazyLock::new(Default::default);

    /// Read through CIM, which takes about a second, once per process while it lives. None: not read in time.
    pub fn command_line(pid: u32, within: Duration) -> Option<String> {
        let Some(at) = started(pid) else { return Some(String::new()) };
        if let Some(line) = LINES.lock().unwrap_or_else(|e| e.into_inner()).get(&(pid, at)) {
            return Some(line.clone());
        }
        // the line comes as UTF-16 code numbers: plain ASCII whatever the console's code page
        let script = format!("$l = (Get-CimInstance Win32_Process -Filter 'ProcessId={pid}').CommandLine; if ($l) {{ [int[]][char[]]$l -join ' ' }}");
        let child = quiet("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).stdout(Stdio::piped()).spawn().ok()?;
        let text = super::read_within(child, within)?;
        let units: Vec<u16> = text.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        let line = String::from_utf16_lossy(&units);
        // a process that ended meanwhile reads as no line: nothing to keep
        if !line.is_empty() {
            LINES.lock().unwrap_or_else(|e| e.into_inner()).insert((pid, at), line.clone());
        }
        Some(line)
    }

    /// Starts the command in its own process group and with no console window.
    pub fn spawn(cmd: &mut Command) -> std::io::Result<u32> {
        // this program's own standard handles came to it inheritable, and every child would hold them open: a client
        // reading our output to its end would wait for the server (19 §3.2 step 3). std duplicates them for a child
        // that inherits them on purpose, so clearing the flag here changes nothing else.
        for n in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: a plain value in; the handle that comes back is only passed on.
            let handle = unsafe { GetStdHandle(n) };
            if !handle.is_null() && handle as isize != -1 {
                // SAFETY: a handle of this process; a failure leaves it as it was.
                unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
            }
        }
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW).spawn().map(|child| child.id())
    }

    /// No parent check on Windows: the guard stops at the deadline (19 §3.5).
    pub fn parent() -> u32 {
        0
    }
}

fn wait_gone(pid: u32, within: Duration) -> bool {
    let until = std::time::Instant::now() + within;
    while os::alive(pid) {
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// SIGTERM to the server's group, SIGKILL when it is still there, and still that server, after the grace (19 §3.4).
/// false: it is still there and could not be checked, so it got no second signal and keeps its lock.
/// A stop's check (19 §3.4): made again while it cannot be made, STOP_READS times in all. One slow read of a
/// command line must not leave a server loaded that the next read would have known.
fn check_again(lock: &Lock, check: &dyn Fn(&Lock) -> Option<bool>) -> Option<bool> {
    for read in 0..STOP_READS {
        if read > 0 {
            std::thread::sleep(Duration::from_millis(200));
        }
        if let Some(answer) = check(lock) {
            return Some(answer);
        }
    }
    None
}

fn stop_group(lock: &Lock, check: &dyn Fn(&Lock) -> Option<bool>) -> bool {
    os::signal_group(lock.pid, false);
    if wait_gone(lock.pid, TERM_GRACE) {
        return true;
    }
    // the pid may have gone to another process in those seconds: that one is never signalled
    match check_again(lock, check) {
        Some(true) => {
            os::signal_group(lock.pid, true);
            wait_gone(lock.pid, TERM_GRACE);
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// What stop_leftover found: no lock, a lock dealt with, or a live process that could not be checked and keeps its lock.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Leftover {
    Absent,
    Cleared,
    Kept,
}

fn checked(lock: &Lock) -> Option<bool> {
    check_server(lock, READ_WITHIN)
}

/// When a process was made, on the clock of Windows; the night's lock asks (night_run.rs).
#[cfg(windows)]
pub(crate) fn started(pid: u32) -> Option<u64> {
    os::started(pid)
}

/// Is a process with this id running?
pub fn alive(pid: u32) -> bool {
    os::alive(pid)
}

/// Is a model server of this state folder running, the reranker's too (36 §5.1, 40 §4)? A lock whose server cannot be told counts as running.
pub fn running(state: &Path) -> bool {
    [state.to_path_buf(), state.join(RERANK_DIR)].iter().any(|own| read_lock(own).is_some_and(|lock| checked(&lock) != Some(false)))
}

/// stop_leftover(state) (19 §3.4): true when there was a lock.
pub fn stop_leftover(state: &Path) -> bool {
    stop_found(state) != Leftover::Absent
}

/// stop_leftover, and what it found. The reranker's server goes with it (40 §4); of the two, one that was kept is told.
pub fn stop_found(state: &Path) -> Leftover {
    leftover(state, &checked).max(leftover(&state.join(RERANK_DIR), &checked))
}

fn leftover(state: &Path, check: &dyn Fn(&Lock) -> Option<bool>) -> Leftover {
    let file = state.join(LOCK);
    if !file.exists() {
        return Leftover::Absent;
    }
    // only the recorded server is ever signalled: the pid may belong to something else by now
    let read = read_lock(state);
    match read.as_ref().map(|lock| (lock, check_again(lock, check))) {
        Some((lock, Some(true))) if stop_group(lock, check) => {}
        // a live process that could not be checked keeps its lock: never signalled again, never forgotten
        Some((_, Some(true) | None)) => return Leftover::Kept,
        _ => {}
    }
    // once this server died, a query may have recorded its own: that lock stays
    if read.is_none() || read_lock(state).map(|l| l.pid) == read.map(|r| r.pid) {
        let _ = std::fs::remove_file(file);
    }
    Leftover::Cleared
}

/// The client of the helper alone. It goes to loopback directly: no proxy of the environment and no redirect is
/// followed, or the text to embed could leave for another host (19 §3).
fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).proxy(None).max_redirects(0).build().into()
}

fn healthy(port: u16, within: Duration) -> bool {
    agent(within).get(&format!("http://127.0.0.1:{port}/health")).call().is_ok_and(|r| r.status().as_u16() == 200)
}

fn log_tail(state: &Path) -> String {
    let text = std::fs::read(state.join(LOG)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().rev().take(3).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

pub struct Helper {
    pub pid: u32,
    pub port: u16,
    pub model: String,
    state: PathBuf,
    server: String,
    started: Option<u64>,
}

/// start(state, settings, load, deadline) (19 §3.2): under helper.start.lock, waited for until the deadline.
pub fn start(state: &Path, s: &Settings, load: Load, deadline: SystemTime) -> Res<Helper> {
    let at = state.join(START_LOCK);
    let failed = |e: std::io::Error| Failure { fault: Fault::Start, msg: format!("{e}: {}", at.display()) };
    std::fs::create_dir_all(state).map_err(failed)?;
    let turn = crate::lock::Held(std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&at).map_err(failed)?);
    // a query's start under way is never stopped by this one, nor run beside it (22 §3 step 3)
    loop {
        match turn.0.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if SystemTime::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            Err(std::fs::TryLockError::WouldBlock) => return fail(Fault::Start, format!("a query's start held {} until the deadline", at.display())),
            Err(std::fs::TryLockError::Error(e)) => return Err(failed(e)),
        }
    }
    start_held(state, s, load, deadline)
}

/// start with helper.start.lock already held by the caller.
fn start_held(state: &Path, s: &Settings, load: Load, deadline: SystemTime) -> Res<Helper> {
    check_pin(&s.model, &s.model_sha256)?;
    let media = match (load, &s.mmproj, &s.mmproj_sha256) {
        (Load::Text | Load::Rerank, ..) => None,
        (Load::Full, Some(file), Some(pin)) => {
            check_pin(file, pin)?;
            Some(file)
        }
        (Load::Full, ..) => return fail(Fault::Pin, "a full load needs ENIGMA_EG2_MMPROJ and ENIGMA_EG2_MMPROJ_SHA256"),
    };
    let model = model_id(s);
    std::fs::create_dir_all(state).map_err(|e| Failure { fault: Fault::Start, msg: format!("{e}: {}", state.display()) })?;
    if let Some(lock) = read_lock(state) {
        // a second server is never launched beside a live recorded one that could not be checked (Windows): waited for
        let until = deadline.min(SystemTime::now() + READY_WITHIN);
        let server = loop {
            match check_server(&lock, READ_WITHIN) {
                Some(server) => break server,
                None if SystemTime::now() < until => std::thread::sleep(Duration::from_millis(100)),
                None => return fail(Fault::Start, "the recorded model server could not be checked"),
            }
        };
        let covers = lock.load == load.name() || (lock.load == Load::Full.name() && load == Load::Text);
        let ours = lock.model == model && covers && server;
        if ours && healthy(lock.port, HEALTH_WITHIN) {
            return Ok(Helper { pid: lock.pid, port: lock.port, model, state: state.to_path_buf(), server: lock.server, started: lock.started });
        }
    }
    // a second server is never launched beside one that is still there and could not be checked (19 §3.2 step 2)
    if leftover(state, &checked) == Leftover::Kept {
        return fail(Fault::Start, "the recorded model server could not be checked");
    }
    let limit = deadline.min(SystemTime::now() + READY_WITHIN);
    for attempt in 1.. {
        match launch(state, s, media, load, &model, limit) {
            // another program can take the free port before the server binds it: once more, on another port
            Err((true, failure)) if attempt < START_TRIES => eprintln!("embedding helper: {}; starting it once more", failure.msg),
            done => return done.map_err(|(_, failure)| failure),
        }
    }
    unreachable!("the loop returns")
}

/// One start of the server (19 §3.2 step 3). The flag of an error says the server exited by itself.
fn launch(state: &Path, s: &Settings, media: Option<&PathBuf>, load: Load, model: &str, limit: SystemTime) -> std::result::Result<Helper, (bool, Failure)> {
    let start_fault = |what: String| (false, Failure { fault: Fault::Start, msg: what });
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| start_fault(format!("no loopback port: {e}")))?.port();
    let log = std::fs::File::create(state.join(LOG)).map_err(|e| start_fault(format!("{e}: {}", state.join(LOG).display())))?;
    let errors = log.try_clone().map_err(|e| start_fault(e.to_string()))?;
    let mut cmd = Command::new(&s.server);
    cmd.arg("-m").arg(&s.model);
    if let Some(file) = media {
        cmd.arg("--mmproj").arg(file);
    }
    cmd.args(if load == Load::Rerank { RERANK_FLAGS } else { MODEL_FLAGS }).args(["--host", "127.0.0.1", "--port", &port.to_string()]);
    cmd.args(["--sleep-idle-seconds", &s.idle_seconds.to_string(), "--offline", "--no-webui"]);
    cmd.stdin(Stdio::null()).stdout(log).stderr(errors);
    let pid = os::spawn(&mut cmd).map_err(|e| start_fault(format!("cannot start {}: {e}", s.server.display())))?;
    let lock = Lock { pid, port, load: load.name().into(), model: model.to_string(), server: s.server.to_string_lossy().into_owned(), started: os::started(pid) };
    let helper = Helper { pid, port, model: model.to_string(), state: state.to_path_buf(), server: lock.server.clone(), started: lock.started };
    if let Err(e) = std::fs::write(state.join(LOCK), serde_json::to_vec(&lock).unwrap_or_default()) {
        helper.stop();
        return Err(start_fault(format!("{e}: {}", state.join(LOCK).display())));
    }
    loop {
        let exited = !os::alive(pid);
        // alive first: after losing the port, a health answer would come from whoever took it
        if !exited && healthy(port, HEALTH_WITHIN) {
            return Ok(helper);
        }
        if exited || SystemTime::now() >= limit {
            helper.stop();
            let why = if exited { "the model server exited while starting" } else { "the model server was not ready in time" };
            return Err((exited, Failure { fault: Fault::Start, msg: format!("{why}: {}", log_tail(state)) }));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn cut(text: &str) -> String {
    text.chars().take(200).collect()
}

impl Helper {
    /// One POST to the server → its reply, read as JSON.
    fn post(&self, path: &str, body: &Value, deadline: SystemTime) -> Res<Value> {
        let Ok(left) = deadline.duration_since(SystemTime::now()) else { return fail(Fault::Deadline, "the deadline has passed") };
        let late = |e: String| {
            let fault = if SystemTime::now() >= deadline { Fault::Deadline } else { Fault::Server };
            Failure { fault, msg: cut(&e) }
        };
        let body = serde_json::to_vec(body).map_err(|e| late(e.to_string()))?;
        let url = format!("http://127.0.0.1:{}{path}", self.port);
        let mut resp = agent(left.min(REQUEST_CAP)).post(&url).header("Content-Type", "application/json").send(&body[..]).map_err(|e| late(e.to_string()))?;
        let status = resp.status().as_u16();
        let bytes = resp.body_mut().with_config().limit(REPLY_LIMIT).read_to_vec().map_err(|e| late(e.to_string()))?;
        if status != 200 {
            return fail(Fault::Server, format!("HTTP {status}: {}", cut(&String::from_utf8_lossy(&bytes))));
        }
        serde_json::from_slice(&bytes).map_err(|e| late(format!("unreadable reply: {e}")))
    }

    /// embed(inputs, deadline) (19 §3.3) → the vectors and the prompt tokens the server counted.
    pub fn embed(&self, inputs: &[Value], deadline: SystemTime) -> Res<(Vec<Vec<f32>>, u64)> {
        let out = self.post("/v1/embeddings", &json!({"input": inputs, "encoding_format": "float"}), deadline)?;
        // a coordinate that is not a finite number (NaN is sent as null) makes the whole vector unreadable
        let vector = |d: &Value| d["embedding"].as_array()?.iter().map(|x| x.as_f64().map(|f| f as f32).filter(|f| f.is_finite())).collect::<Option<Vec<f32>>>();
        let vectors: Vec<Vec<f32>> = out["data"].as_array().map(|data| data.iter().filter_map(vector).collect()).unwrap_or_default();
        if vectors.len() != inputs.len() || vectors.iter().any(Vec::is_empty) {
            return fail(Fault::Server, format!("{} vectors for {} inputs", vectors.len(), inputs.len()));
        }
        Ok((vectors, out["usage"]["prompt_tokens"].as_u64().unwrap_or(0)))
    }

    /// The reranker's score of each text for the question (40 §3), in the order of the texts.
    fn rerank(&self, question: &str, texts: &[String], deadline: SystemTime) -> Res<Vec<f64>> {
        let out = self.post("/v1/rerank", &json!({"query": question, "documents": texts}), deadline)?;
        let mut scores = vec![None; texts.len()];
        // as many entries as texts, and below none left empty: one score for each
        for r in out["results"].as_array().filter(|all| all.len() == texts.len()).into_iter().flatten() {
            if let Some(place) = r["index"].as_u64().and_then(|i| scores.get_mut(usize::try_from(i).ok()?)) {
                *place = r["relevance_score"].as_f64().filter(|s| s.is_finite());
            }
        }
        scores.into_iter().collect::<Option<Vec<f64>>>().ok_or_else(|| Failure { fault: Fault::Server, msg: "not one score for each text".into() })
    }

    /// stop (19 §3.4).
    pub fn stop(self) {
        // the pid may belong to something else by now: only this helper's own server is signalled
        let ours = Lock { pid: self.pid, port: self.port, load: String::new(), model: String::new(), server: self.server, started: self.started };
        match check_again(&ours, &checked) {
            Some(true) if stop_group(&ours, &checked) => {}
            // unchecked, at first or after the grace: never signalled again, its lock kept
            Some(true) | None => return,
            Some(false) => {}
        }
        // once this server died, a query may have recorded its own: that lock stays
        if read_lock(&self.state).is_some_and(|l| l.pid == self.pid) {
            let _ = std::fs::remove_file(self.state.join(LOCK));
        }
    }
}

/// guard(state, deadline) (19 §3.5): a process that must not outlive its night.
pub fn guard(state: &Path, deadline: SystemTime) {
    let (state, parent) = (state.to_path_buf(), os::parent());
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if SystemTime::now() >= deadline + GUARD_GRACE || os::parent() != parent {
                stop_leftover(&state);
                crate::documents::stop_running(); // 32 §2 step 6: a converter is in a group of its own
                std::process::exit(GUARD_EXIT);
            }
        }
    });
}

/// query_vector(state, text, budget) (19 §3.6): the query's vector, or nothing; never an error, never a start.
pub fn query_vector(state: &Path, text: &str, budget: Duration) -> Option<Vec<f32>> {
    query_embedding(state, text, budget).ok().map(|(_, v)| v)
}

/// The same with the model id that made the vector, or the reason there is none (22 §2).
pub fn query_embedding(state: &Path, text: &str, budget: Duration) -> std::result::Result<(String, Vec<f32>), String> {
    let until = SystemTime::now() + budget;
    let helper = attached(state, budget)?;
    match helper.embed(&[json!(query(text))], until) {
        Ok((vectors, _)) => vectors.into_iter().next().map(|v| (helper.model, v)).ok_or_else(|| "the model server sent no vector".into()),
        Err(f) => Err(unanswered(&f, budget)),
    }
}

/// The recorded server, which alone may get a query's text.
fn attached(state: &Path, budget: Duration) -> std::result::Result<Helper, String> {
    let lock = read_lock(state).ok_or("no model server is running")?;
    // the query text goes to the recorded server or to nobody
    match check_server(&lock, budget) {
        Some(true) => {}
        Some(false) => return Err("the recorded model server is gone".into()),
        None => return Err("the recorded model server could not be checked".into()),
    }
    Ok(Helper { pid: lock.pid, port: lock.port, model: lock.model, state: state.to_path_buf(), server: lock.server, started: lock.started })
}

fn unanswered(f: &Failure, budget: Duration) -> String {
    match f.fault {
        Fault::Deadline => format!("the model server did not answer within {} seconds", budget.as_secs_f32()),
        _ => format!("the model server failed: {}", f.msg),
    }
}

pub fn document(title: &str, text: &str) -> String {
    format!("title: {title} | text: {text}")
}

pub fn query(text: &str) -> String {
    format!("task: search result | query: {text}")
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = byte(0) << 16 | byte(1) << 8 | byte(2);
        for i in 0..4 {
            out.push(if i <= chunk.len() { TABLE[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub fn image(bytes: &[u8], name: &str) -> Value {
    let mime = match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    };
    json!({"content": [{"type": "image_url", "image_url": {"url": format!("data:{mime};base64,{}", base64(bytes))}}]})
}

/// A mono 16 kHz WAV file.
pub fn audio(wav: &[u8]) -> Value {
    json!({"content": [{"type": "input_audio", "input_audio": {"data": base64(wav), "format": "wav"}}]})
}

pub fn video(bytes: &[u8]) -> Value {
    json!({"content": [{"type": "input_video", "input_video": {"data": base64(bytes)}}]})
}

// ------------------------------------------------------------------ day path (22 §3)

pub const START_LOCK: &str = "helper.start.lock";
const NIGHT_LOCK: &str = "embed.lock";
const RETRY_AFTER: Duration = Duration::from_secs(600);

type FailKey = (PathBuf, PathBuf, String);
static FAILED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<FailKey, (std::time::Instant, String)>>> =
    std::sync::LazyLock::new(Default::default);

fn fail_key(state: &Path, s: &Settings) -> FailKey {
    (state.to_path_buf(), s.model.clone(), s.model_sha256.clone())
}

fn recent_failure(state: &Path, s: &Settings) -> Option<String> {
    let failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
    failed.get(&fail_key(state, s)).filter(|(at, _)| at.elapsed() < RETRY_AFTER).map(|(_, why)| why.clone())
}

/// May this recorded server answer for these settings? Vectors name their model and scores do not, so the reranker's
/// must be of the model the settings name (40 §4).
fn answers(lock: &Lock, s: &Settings, load: Load) -> bool {
    load != Load::Rerank || lock.model == model_id(s)
}

/// Is a live server recorded that may answer, whatever its health? One that could not be checked counts as live:
/// nothing starts beside it.
fn recorded_alive(state: &Path, s: &Settings, load: Load, within: Duration) -> bool {
    read_lock(state).is_some_and(|l| answers(&l, s, load) && check_server(&l, within) != Some(false))
}

/// Is the night's embedding run holding its lock (20 §2 step 1)?
pub fn night_busy(state: &Path) -> bool {
    let Ok(f) = std::fs::File::open(state.join(NIGHT_LOCK)).map(crate::lock::Held) else { return false };
    // shared: two searches that look at once never take each other for the night
    matches!(f.0.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}

/// One background start under helper.start.lock, never waited for (22 §3 step 3).
fn start_in_background(state: &Path, night: &Path, s: &Settings, load: Load) {
    let (state, night, s) = (state.to_path_buf(), night.to_path_buf(), s.clone());
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&state);
        let Ok(f) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(state.join(START_LOCK)).map(crate::lock::Held) else { return };
        if f.0.try_lock().is_err() || recorded_alive(&state, &s, load, READ_WITHIN) || night_busy(&night) {
            return;
        }
        if let Err(e) = start_held(&state, &s, load, SystemTime::now() + READY_WITHIN) {
            FAILED.lock().unwrap_or_else(|e| e.into_inner()).insert(fail_key(&state, &s), (std::time::Instant::now(), e.to_string()));
        }
    });
}

/// query_or_start(state, settings, text, budget) (22 §3): attach, or start a text server when allowed and wait within the budget.
pub fn query_or_start(state: &Path, s: Option<&Settings>, text: &str, budget: Duration) -> std::result::Result<(String, Vec<f32>), String> {
    ask_or_start(state, state, s, Load::Text, budget, &|left| query_embedding(state, text, left))
}

/// The reranker's scores (40 §4), from its own server in the state folder, attached or, if it `may_start`, started as a query's.
pub fn rerank_or_start(state: &Path, s: &Settings, may_start: bool, question: &str, texts: &[String], budget: Duration) -> std::result::Result<Vec<f64>, String> {
    let own = state.join(RERANK_DIR);
    ask_or_start(&own, state, may_start.then_some(s), Load::Rerank, budget, &|left| {
        let until = SystemTime::now() + left;
        let helper = attached(&own, left)?;
        if helper.model != model_id(s) {
            return Err("the running reranker has another model".into());
        }
        helper.rerank(question, texts, until).map_err(|f| unanswered(&f, left))
    })
}

/// Starts the reranker's server when none is recorded, and never waits: a search calls it before its other model
/// loads, so that a cold start loads both at once (40 §4).
pub fn warm_reranker(state: &Path, s: &Settings) {
    let own = state.join(RERANK_DIR);
    if recent_failure(&own, s).is_none() {
        start_in_background(&own, state, s, Load::Rerank);
    }
}

/// `state` holds the server's own files, `night` the night's lock.
fn ask_or_start<T>(
    state: &Path,
    night: &Path,
    s: Option<&Settings>,
    load: Load,
    budget: Duration,
    ask: &dyn Fn(Duration) -> std::result::Result<T, String>,
) -> std::result::Result<T, String> {
    let clock = std::time::Instant::now();
    let first = ask(budget);
    let (Some(s), true) = (s, first.is_err()) else { return first };
    // a live server is never replaced by a query, only waited for (22 §3 step 5): it may still be loading
    let starting = !recorded_alive(state, s, load, budget.saturating_sub(clock.elapsed()));
    if !starting && clock.elapsed() >= budget {
        return first;
    }
    if starting {
        if let Some(why) = recent_failure(state, s) {
            return Err(format!("the model server could not start: {why}"));
        }
        if night_busy(night) {
            return Err("the night is using the model".into());
        }
        start_in_background(state, night, s, load);
    }
    loop {
        let left = budget.saturating_sub(clock.elapsed());
        if starting && let Some(why) = recent_failure(state, s) {
            return Err(format!("the model server could not start: {why}"));
        }
        if let Some(lock) = read_lock(state)
            && answers(&lock, s, load)
            && check_server(&lock, left) == Some(true)
            && healthy(lock.port, left.min(Duration::from_millis(300)))
        {
            return ask(budget.saturating_sub(clock.elapsed()));
        }
        if left.is_zero() {
            return Err("the model server is starting".into());
        }
        std::thread::sleep(Duration::from_millis(100).min(left));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eh_16_windows_command_lines_name_the_server() {
        let server = r"C:\Program Files\Llama\llama-server.exe";
        let line = r#""C:\PROGRAM FILES\LLAMA\llama-server.EXE" -m C:\m.gguf --host 127.0.0.1 --port 8123 --sleep-idle-seconds 30"#;
        assert!(names_server(line, server, 8123, true));
        assert!(!names_server(line, server, 812, true));
        let shim = r#"C:\Windows\system32\cmd.exe /e:ON /v:OFF /d /c ""C:\t\fake-llama-server.cmd" -m x --port 8123 --offline""#;
        assert!(names_server(shim, r"C:\t\fake-llama-server.cmd", 8123, true));
        // a POSIX line is compared as it stands
        assert!(!names_server("/opt/Llama-Server --port 8123 ", "/opt/llama-server", 8123, false));
    }

    #[cfg(unix)]
    #[test]
    fn eh_18_stop_never_signals_a_process_that_is_not_its_server() {
        let state = tempfile::tempdir().unwrap();
        let pid = os::spawn(Command::new("sleep").arg("30")).unwrap();
        let lock = Lock { pid, port: 9, load: "text".into(), model: "m".into(), server: "/nowhere/llama-server".into(), started: None };
        std::fs::write(state.path().join(LOCK), serde_json::to_vec(&lock).unwrap()).unwrap();
        let helper = Helper { pid, port: 9, model: "m".into(), state: state.path().to_path_buf(), server: lock.server, started: None };
        helper.stop();
        let survived = os::alive(pid);
        os::signal_group(pid, true);
        assert!(survived, "stop signalled a process that is not its server");
        assert!(!state.path().join(LOCK).exists());
    }

    #[test]
    fn eh_20_the_check_over_creation_time_and_command_line() {
        let server = "/opt/llama-server";
        let ours = || Some(format!("{server} -m x --port 8123 --offline"));
        let check = |recorded, now, line: &dyn Fn() -> Option<String>| is_server(recorded, now, line, server, 8123, false);
        // another process got the pid: its command line is never read
        assert_eq!(is_server(Some(5), Some(6), || panic!("the command line was read"), server, 8123, false), Some(false));
        for (recorded, now) in [(None, None), (None, Some(5)), (Some(5), None), (Some(5), Some(5))] {
            assert_eq!(check(recorded, now, &ours), Some(true), "{recorded:?} {now:?}");
            assert_eq!(check(recorded, now, &|| Some("/bin/sleep 30".into())), Some(false), "{recorded:?} {now:?}");
            assert_eq!(check(recorded, now, &|| None), None, "{recorded:?} {now:?}");
        }
        // an empty line: the recorded process keeps its lock, one that cannot be told apart from a reused pid does not
        assert_eq!(check(Some(5), Some(5), &|| Some(String::new())), None);
        assert_eq!(check(None, Some(5), &|| Some(String::new())), Some(false));
        assert_eq!(check(Some(5), None, &|| Some(String::new())), Some(false));
    }

    #[cfg(unix)]
    #[test]
    fn eh_22_the_second_signal_goes_only_to_the_recorded_server() {
        // its command line names the server and the port; told to end, it becomes another program at the same pid
        let (state, lock) = stand_in("trap 'exec sleep 20' TERM");
        assert_eq!(check_server(&lock, READ_WITHIN), Some(true));
        assert!(stop_leftover(state.path()));
        let survived = os::alive(lock.pid);
        os::signal_group(lock.pid, true);
        assert!(survived, "the second signal went to a process that is no longer the server");
    }

    /// A running shell whose command line names the server and port 9, with `trap` as its answer to SIGTERM, and its lock.
    #[cfg(unix)]
    fn stand_in(trap: &str) -> (tempfile::TempDir, Lock) {
        let state = tempfile::tempdir().unwrap();
        let server = state.path().join("llama-server").to_string_lossy().into_owned();
        let script = format!(r#"{trap}; : > "$0.ready"; while :; do sleep 0.1; done"#);
        let pid = os::spawn(Command::new("sh").args(["-c", &script, &server, "--port", "9", "x"])).unwrap();
        let ready = std::time::Instant::now();
        while !Path::new(&format!("{server}.ready")).exists() {
            assert!(ready.elapsed() < Duration::from_secs(10), "the stand-in did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        let lock = Lock { pid, port: 9, load: "text".into(), model: "m".into(), server, started: os::started(pid) };
        std::fs::write(state.path().join(LOCK), serde_json::to_vec(&lock).unwrap()).unwrap();
        (state, lock)
    }

    #[cfg(unix)]
    #[test]
    fn eh_24_a_server_that_stays_and_cannot_be_checked_keeps_its_lock() {
        // told to end, it stays; the check after the 5 seconds cannot be made
        let (state, lock) = stand_in("trap '' TERM");
        let asked = std::cell::Cell::new(0);
        let found = leftover(state.path(), &|_| {
            asked.set(asked.get() + 1);
            (asked.get() == 1).then_some(true)
        });
        let survived = os::alive(lock.pid);
        os::signal_group(lock.pid, true);
        assert_eq!((found, asked.get()), (Leftover::Kept, 1 + STOP_READS));
        assert!(survived, "a process that could not be checked got the second signal");
        assert!(state.path().join(LOCK).exists(), "the lock of a live server was removed");
    }

    #[cfg(unix)]
    #[test]
    fn eh_25_a_stop_checks_again_when_the_check_cannot_be_made() {
        // a slow machine: the first two checks cannot be made, the third can
        let (state, lock) = stand_in(":");
        let asked = std::cell::Cell::new(0);
        let found = leftover(state.path(), &|_| {
            asked.set(asked.get() + 1);
            (asked.get() > 2).then_some(true)
        });
        let survived = os::alive(lock.pid);
        os::signal_group(lock.pid, true);
        assert_eq!((found, survived), (Leftover::Cleared, false), "one check that could not be made left the server running");
        assert!(!state.path().join(LOCK).exists());
        // a check that can never be made: asked 5 times, never signalled, the lock kept
        let (state, lock) = stand_in(":");
        let asked = std::cell::Cell::new(0);
        let found = leftover(state.path(), &|_| {
            asked.set(asked.get() + 1);
            None
        });
        let survived = os::alive(lock.pid);
        os::signal_group(lock.pid, true);
        assert_eq!((found, asked.get(), survived), (Leftover::Kept, STOP_READS, true));
        assert!(state.path().join(LOCK).exists());
    }

    #[cfg(unix)]
    #[test]
    fn eh_23_a_read_never_waits_for_a_held_pipe() {
        let run = |script: &str| Command::new("sh").args(["-c", script]).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
        assert_eq!(read_within(run("echo hi"), Duration::from_secs(5)).as_deref(), Some("hi\n"));
        let clock = std::time::Instant::now();
        assert_eq!(read_within(run("sleep 5 & echo hi"), Duration::from_secs(1)), None);
        assert!(clock.elapsed() < Duration::from_secs(3), "{:?}", clock.elapsed());
    }
}
