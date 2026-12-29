//! Picture text (33): the words inside a picture, read on this Mac by a program, and the units made of them.
use crate::documents::{Failure, Text, convert, shaped};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The kind of a picture's text rows in the passage store.
pub const KIND: &str = "picture_text";
/// Version of the picture text rules; a change makes the night read every picture again (33 §4).
pub const RULES: &str = "2";
/// Characters of text taken from one picture (33 §1).
pub const CAP: usize = 20_000;
/// A picture whose text has fewer words has no text (33 §1).
pub const MIN_WORDS: usize = 4;
/// What the model is given as the title of every unit: a picture's file name says nothing (33 §3).
pub const TITLE: &str = "text in a picture";
/// The words of a P2 question, and the fewest words a picture needs to get one (33 §6).
pub const QUESTION_WORDS: usize = 6;
pub const QUESTION_FROM: usize = 8;

/// The reader (33 §1): the program and the languages it is told to read.
#[derive(Debug, Clone)]
pub struct Reader {
    pub program: PathBuf,
    pub langs: String,
}

impl Reader {
    pub fn from_env() -> Reader {
        let var = |name: &str, default: &str| crate::config::var(name).unwrap_or_else(|| default.into());
        Reader { program: var("ENIGMA_TESSERACT", "tesseract").into(), langs: var("ENIGMA_TESSERACT_LANGS", "eng") }
    }

    /// The reader's version (27 §7.2): the first line of what it prints for `--version`. One that prints none cannot be used.
    pub fn version(&self, limit: Duration) -> Result<String, Failure> {
        // the flag stands where a conversion has its file
        let said = convert(&self.program, &[], Path::new("--version"), &[], limit, 4096)?;
        match String::from_utf8_lossy(&said).lines().next().map(str::trim) {
            Some(line) if !line.is_empty() => Ok(line.to_string()),
            _ => Err(Failure::Failed(format!("{} printed no version", self.program.display()))),
        }
    }
}

/// The threshold of a plain search (33 §6): the lowest score that counts and the model id it was measured on.
/// None while the switch is off or either setting is missing: picture text is then not opened in a plain search.
pub fn threshold(sw: &crate::switches::Switches) -> Option<(f32, String)> {
    let min: f32 = sw.path("picture_text_min")?.to_str()?.trim().parse().ok().filter(|min: &f32| min.is_finite())?;
    let model = sw.path("picture_text_model")?.to_str()?.to_string();
    sw.on("picture_text").then_some((min, model))
}

/// The words of a text (33 §1): runs between white space that hold a letter or a digit.
pub fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().filter(|run| run.chars().any(char::is_alphanumeric)).collect()
}

/// Whether these first bytes are a picture's signature (33 §1): PNG, JPEG, GIF or WebP.
fn is_picture(head: &[u8]) -> bool {
    head.starts_with(b"\x89PNG\r\n\x1a\n") || head.starts_with(b"\xff\xd8\xff") || head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a")
        || (head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice()))
}

/// The first bytes the reader knows a file's type by (33 §1): a shorter file is a list to it, whatever it begins with.
const HEAD: usize = 12;

/// read(file, reader, limit) (33 §1): the picture's text; the empty text for a picture that has none.
pub fn read(file: &Path, reader: &Reader, limit: Duration) -> Result<String, Failure> {
    let text = read_all(file, reader, limit)?.text;
    Ok(if words(&text).len() < MIN_WORDS { String::new() } else { text })
}

/// read_all(file, reader, limit) (33 §1): the shaped text as it was read and whether it was cut at the cap.
pub fn read_all(file: &Path, reader: &Reader, limit: Duration) -> Result<Text, Failure> {
    let mut head = Vec::new();
    std::fs::File::open(file).and_then(|f| f.take(HEAD as u64).read_to_end(&mut head)).map_err(|e| Failure::Failed(format!("{e}: {}", file.display())))?;
    if head.len() < HEAD || !is_picture(&head) {
        // the reader takes a file it does not recognise as a list of files to read, any of them outside the vault
        return Err(Failure::Failed(format!("{} is not a picture", file.display())));
    }
    let bytes = convert(&reader.program, &[], file, &["stdout", "-l", &reader.langs], limit, CAP * 4)?;
    Ok(shaped(&bytes, CAP))
}

/// The units of a picture's text (33 §3): (anchor, text).
pub fn units(text: &str, max_chars: usize) -> Vec<(String, String)> {
    crate::passages::windows(text, max_chars).into_iter().enumerate().map(|(i, unit)| (format!("x{}", i + 1), unit)).collect()
}

/// The P2 question of a picture (33 §6): six consecutive words of its text, from a place its bytes fix.
/// `file_hash` is the SHA-256 of the picture's bytes in hex. None for a text of fewer than eight words.
pub fn question(text: &str, file_hash: &str) -> Option<String> {
    let words = words(text);
    let first_byte = usize::from_str_radix(file_hash.get(..2)?, 16).ok()?;
    (words.len() >= QUESTION_FROM).then(|| {
        let start = first_byte % (words.len() - QUESTION_WORDS + 1);
        words[start..start + QUESTION_WORDS].join(" ")
    })
}

/// A bar of 33 §6 judged on the report half: `right` of how many questions came back, at least `percent` of them,
/// with `negatives` negative questions and `clean` the two shared conditions. None: not measured, so not met.
pub fn bar(right: (usize, usize), percent: usize, negatives: usize, clean: bool) -> Option<bool> {
    // with no question to measure on, 0 of 0 would pass every percent
    (right.1 > 0 && negatives > 0).then_some(clean && right.0 * 100 >= right.1 * percent)
}

/// The check's line on what the store holds (33 §7): its picture text units and their pictures, or why not as a
/// fixed sentence. Never the error's own words: they hold the store's path.
pub fn store_line(state: &Path) -> String {
    match crate::lane::snapshot(state) {
        Err(_) if state.join(crate::store::FILE).is_file() => "store: the passage store cannot be read".into(),
        Err(_) => "store: there is no passage store yet".into(),
        Ok(rows) => {
            let units: Vec<&str> = rows.iter().filter(|r| r.kind == KIND).map(|r| r.path.as_str()).collect();
            format!("store: {} units embedded in {} pictures", units.len(), units.iter().collect::<std::collections::HashSet<_>>().len())
        }
    }
}

/// The check's sentence for a model server it could not start (33 §7): the fault's kind. Never its words: they
/// hold a path of the state copy, of the model file or of the server program.
pub fn start_failure(fault: &crate::helper::Failure) -> String {
    format!("the model server cannot be started: {} fault", format!("{:?}", fault.fault).to_lowercase())
}

/// Puts the copy's switch file back as the check found it (33 §7): its bytes, or no file.
pub fn put_back(file: &Path, before: Option<&[u8]>) -> std::io::Result<()> {
    match before {
        Some(bytes) => std::fs::write(file, bytes),
        None => match std::fs::remove_file(file) {
            // a run that failed before its first arm wrote none: it is as it was found
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}
