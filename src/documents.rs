//! Documents (32): which files are documents, and the text a converter or the file itself gives.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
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

/// Ends a converter and whatever it started: on POSIX it leads its own process group. Called only while the
/// converter, or something it started, is still there, so the group's number cannot be another program's.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// What the converter printed, at most BYTES + 1 bytes of it (32 §2 steps 1 to 3).
fn convert(program: &Path, before: &[&str], file: &Path, after: &[&str], limit: Duration) -> Result<Vec<u8>, Failure> {
    let name = program.display().to_string();
    let mut cmd = Command::new(program);
    cmd.args(before).arg(file).args(after).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn().map_err(|e| Failure::NoProgram(name.clone(), e.to_string()))?;
    let out = child.stdout.take();
    let mut reader = Some(std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(out) = out {
            let _ = out.take(BYTES as u64 + 1).read_to_end(&mut bytes);
        }
        bytes
    }));
    let (mut bytes, clock) = (None, Instant::now());
    let status = loop {
        if reader.as_ref().is_some_and(|r| r.is_finished()) {
            bytes = reader.take().and_then(|r| r.join().ok());
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            // it wrote more than is taken: stopped there, and what was read is the text
            Ok(None) if bytes.as_ref().is_some_and(|b| b.len() > BYTES) => break None,
            Ok(None) if clock.elapsed() >= limit => {
                stop(&mut child);
                return Err(Failure::Failed(format!("{name} was still running after {} s", limit.as_secs())));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                stop(&mut child);
                return Err(Failure::Failed(format!("{name}: {e}")));
            }
        }
    };
    if status.is_none() {
        stop(&mut child);
    }
    // a program it started may still hold the pipe: it is waited for within the limit, never for ever
    while reader.as_ref().is_some_and(|r| !r.is_finished()) && clock.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(10));
    }
    let Some(bytes) = bytes.or_else(|| reader.filter(|r| r.is_finished()).and_then(|r| r.join().ok())) else {
        stop(&mut child);
        return Err(Failure::Failed(format!("{name} left its output open after {} s", limit.as_secs())));
    };
    // stopped at the cap, its exit says nothing: the closed pipe ended it
    match status.filter(|s| !s.success() && bytes.len() <= BYTES) {
        Some(status) => Err(Failure::Failed(format!("{name} failed: {status}"))),
        None => Ok(bytes),
    }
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
        Type::Pdf => convert(&tools.pdftotext, &["-enc", "UTF-8", "-q"], file, &["-"], limit)?,
        Type::Rich => convert(&tools.textutil, &["-convert", "txt", "-stdout", "-noload", "-nostore"], file, &[], limit)?,
        Type::Text => read(file)?,
    };
    let taken = &bytes[..bytes.len().min(BYTES)];
    let text = crate::text::normalize_newlines(&crate::text::decode_lenient(taken)).replace('\u{c}', "\n\n");
    let text = crate::text::strip(&text);
    Ok(match text.char_indices().nth(CAP) {
        Some((end, _)) => Text { text: text[..end].to_string(), cut: true },
        None => Text { text: text.to_string(), cut: bytes.len() > BYTES },
    })
}
