//! Documents (32): which files are documents, and the text a converter or the file itself gives.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

/// Characters of text taken from one document (32 §2 step 3).
pub const CAP: usize = 500_000;
/// Bytes read for them: a character is at most four.
const BYTES: usize = CAP * 4;
/// Version of the document rules; a change makes the night convert every document again (32 §5).
pub const RULES: &str = "1";
/// The kind of a document's rows in the passage store.
pub const KIND: &str = "document";
/// The time one file's converter may take.
pub const LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Pdf,
    Rich,
    Text,
}

impl Type {
    pub fn name(self) -> &'static str {
        match self {
            Type::Pdf => "pdf",
            Type::Rich => "rich",
            Type::Text => "text",
        }
    }
}

/// doc_type(path) (32 §1).
pub fn doc_type(path: &str) -> Option<Type> {
    // a dot folder or a dot file is a program's data, not something the owner kept
    if path.split('/').any(|part| part.starts_with('.')) {
        return None;
    }
    let mut folders: Vec<&str> = path.split('/').collect();
    let ext = folders.pop()?.rsplit_once('.')?.1.to_ascii_lowercase();
    // what a program wrote from the notes (18 §1 rule 2), and an export's data, which holds every chat again (21 §1)
    if folders.iter().any(|f| crate::passages::DERIVED_FOLDERS.contains(f)) || (ext == "json" && folders.last() == Some(&crate::attachments::SOURCE)) {
        return None;
    }
    match ext.as_str() {
        "pdf" => Some(Type::Pdf),
        "doc" | "docx" | "rtf" | "odt" | "htm" | "html" | "webarchive" if cfg!(target_os = "macos") => Some(Type::Rich),
        "txt" | "csv" | "tsv" | "json" | "yaml" | "yml" | "toml" | "xml" | "canvas" | "base" | "log" | "js" | "ts" | "py" | "rs" | "sh" | "css" => Some(Type::Text),
        _ => None,
    }
}

/// A document's title for the model: its file name without its last extension.
pub fn title(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The units of a document's text (32 §3): (anchor, text).
pub fn units(text: &str, max_chars: usize) -> Vec<(String, String)> {
    crate::passages::windows(text, max_chars).into_iter().enumerate().map(|(i, unit)| (format!("d{}", i + 1), unit)).collect()
}

/// The converters (32 §1).
#[derive(Debug, Clone)]
pub struct Tools {
    pub pdftotext: PathBuf,
    pub textutil: PathBuf,
}

impl Tools {
    pub fn from_env() -> Tools {
        let tool = |var: &str, default: &str| crate::config::var(var).unwrap_or_else(|| default.into()).into();
        Tools { pdftotext: tool("ENIGMA_PDFTOTEXT", "pdftotext"), textutil: tool("ENIGMA_TEXTUTIL", "/usr/bin/textutil") }
    }
}

/// A document's text, at most CAP characters; `cut` when the file held more. Empty for a file without text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub cut: bool,
}

/// Why a file gave no text this run (32 §2 step 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The converter could not be started: the program and the system's message.
    NoProgram(String, String),
    Failed(String),
}

/// The process group of the converter that runs now, 0 for none: the night converts one file at a time.
static RUNNING: AtomicI32 = AtomicI32::new(0);

/// Ends the converter that runs now and whatever it started (32 §2 step 6): for a night that is ending.
/// An atomic read and one signal, so it may be called from a signal handler.
pub fn stop_running() {
    #[cfg(unix)]
    {
        let group = RUNNING.load(Ordering::SeqCst);
        if group > 0 {
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
}

#[cfg(unix)]
extern "C" fn on_signal(sig: libc::c_int) {
    stop_running();
    // then the end this signal would have brought without the handler
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

/// From here on an interrupt, a hang-up or a termination ends the running converter before it ends this process.
pub fn stop_on_signals() {
    #[cfg(unix)]
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // a signal this night was started to ignore (nohup) would not have ended it: it stays ignored
        let mut was: libc::sigaction = unsafe { std::mem::zeroed() };
        if unsafe { libc::sigaction(sig, std::ptr::null(), &mut was) } == 0 && was.sa_sigaction == libc::SIG_IGN {
            continue;
        }
        unsafe { libc::signal(sig, on_signal as *const () as libc::sighandler_t) };
    }
}

/// Has the converter ended? On POSIX asked without collecting it: until then its number names its group and nothing else.
fn ended(child: &mut Child) -> bool {
    #[cfg(unix)]
    {
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let asked = unsafe { libc::waitid(libc::P_PID, child.id() as libc::id_t, &mut info, libc::WEXITED | libc::WNOHANG | libc::WNOWAIT) };
        asked != 0 || info.si_signo != 0
    }
    #[cfg(not(unix))]
    !matches!(child.try_wait(), Ok(None))
}

/// Ends a converter and whatever it started, then collects it: on POSIX it leads its own process group, and
/// it is not collected before this, so the group's number cannot be another program's.
fn stop(child: &mut Child) -> std::io::Result<ExitStatus> {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = RUNNING.compare_exchange(child.id() as i32, 0, Ordering::SeqCst, Ordering::SeqCst);
    let _ = child.kill();
    child.wait()
}

/// What the converter printed, at most `max` + 1 bytes of it (32 §2 steps 1 to 3 and 6).
pub(crate) fn convert(program: &Path, before: &[&str], file: &Path, after: &[&str], limit: Duration, max: usize) -> Result<Vec<u8>, Failure> {
    let name = program.display().to_string();
    let mut cmd = Command::new(program);
    cmd.args(before).arg(file).args(after).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn().map_err(|e| Failure::NoProgram(name.clone(), e.to_string()))?;
    RUNNING.store(child.id() as i32, Ordering::SeqCst);
    let out = child.stdout.take();
    let mut reader = Some(std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(out) = out {
            let _ = out.take(max as u64 + 1).read_to_end(&mut bytes);
        }
        bytes
    }));
    let (mut bytes, clock) = (None, Instant::now());
    // until it has ended, or has written more than is taken: stopped there, and what was read is the text
    while !ended(&mut child) && bytes.as_ref().is_none_or(|b: &Vec<u8>| b.len() <= max) {
        if clock.elapsed() >= limit {
            let _ = stop(&mut child);
            return Err(Failure::Failed(format!("{name} was still running after {} s", limit.as_secs())));
        }
        std::thread::sleep(Duration::from_millis(10));
        if reader.as_ref().is_some_and(|r| r.is_finished()) {
            bytes = reader.take().and_then(|r| r.join().ok());
        }
    }
    // a program it started may still hold the pipe: it is waited for within the limit, never for ever
    while reader.as_ref().is_some_and(|r| !r.is_finished()) && clock.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(10));
    }
    // taken before the stop: what the reader gets once the holder is killed is never the whole text
    let timed_out = reader.as_ref().is_some_and(|r| !r.is_finished());
    // whatever it left running ends with the conversion
    let status = stop(&mut child).map_err(|e| Failure::Failed(format!("{name}: {e}")))?;
    let Some(bytes) = bytes.or_else(|| reader.filter(|_| !timed_out).and_then(|r| r.join().ok())) else {
        return Err(Failure::Failed(format!("{name} left its output open after {} s", limit.as_secs())));
    };
    // stopped at the cap, its exit says nothing: the closed pipe or this code ended it
    if !status.success() && bytes.len() <= max {
        return Err(Failure::Failed(format!("{name} failed: {status}")));
    }
    Ok(bytes)
}

/// The first BYTES + 1 bytes of a text file; a zero byte among them means it is not text.
fn read(file: &Path) -> Result<Vec<u8>, Failure> {
    let failed = |e: std::io::Error| Failure::Failed(format!("{e}: {}", file.display()));
    let mut bytes = Vec::new();
    std::fs::File::open(file).map_err(failed)?.take(BYTES as u64 + 1).read_to_end(&mut bytes).map_err(failed)?;
    if bytes.contains(&0) {
        return Err(Failure::Failed(format!("{} is not text", file.display())));
    }
    Ok(bytes)
}

/// text(file, type, tools, limit) (32 §2).
pub fn text(file: &Path, kind: Type, tools: &Tools, limit: Duration) -> Result<Text, Failure> {
    let bytes = match kind {
        Type::Pdf => convert(&tools.pdftotext, &["-enc", "UTF-8", "-q"], file, &["-"], limit, BYTES)?,
        Type::Rich => convert(&tools.textutil, &["-convert", "txt", "-stdout", "-noload", "-nostore"], file, &[], limit, BYTES)?,
        Type::Text => read(file)?,
    };
    Ok(shaped(&bytes, CAP))
}

/// The text of what was read (32 §2 step 5), at most `cap` characters; `cut` when there was more.
pub(crate) fn shaped(bytes: &[u8], cap: usize) -> Text {
    let taken = &bytes[..bytes.len().min(cap * 4)];
    let text = crate::text::normalize_newlines(&crate::text::decode_lenient(taken)).replace('\u{c}', "\n\n");
    let text = crate::text::strip(&text);
    match text.char_indices().nth(cap) {
        Some((end, _)) => Text { text: text[..end].to_string(), cut: true },
        None => Text { text: text.to_string(), cut: bytes.len() > cap * 4 },
    }
}
