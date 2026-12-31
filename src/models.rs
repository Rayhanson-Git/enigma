//! Model files (15 §11): one table, and a fetch that streams, goes on from where it was cut off, and puts a file
//! under its name only when its size and SHA-256 are the table's.
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

/// One row of the table.
pub struct Row<'a> {
    pub name: &'a str,
    pub repo: &'a str,
    pub commit: &'a str,
    /// The folder under the fetch folder that holds the file; empty for a file that lies in it directly.
    pub folder: &'a str,
    pub file: &'a str,
    pub bytes: u64,
    pub sha256: &'a str,
    /// The switch that names the file, with `{switch}_sha256` to pin it; for a file in a folder, the switch that
    /// names the folder (the table pins such files itself); empty for a file no switch names.
    pub switch: &'a str,
}

const GEMMA: (&str, &str) = ("ggml-org/embeddinggemma-2-GGUF", "6ea3e3a309d12a4779cfda98b8c19800d2d5da71");

/// Whisper large-v3-turbo as its publisher holds it (36 §4.5).
const WHISPER: (&str, &str, &str) = ("openai/whisper-large-v3-turbo", "41f01f3fe87f28c78e2fbf8b568835947dd65ed9", "whisper-large-v3-turbo");
/// The name of the speech model's rows.
pub const SPEECH: &str = "speech";

/// The small model of `lite` (01 §8) as its publisher holds it, and its folder under the Hugging Face cache.
const BGE: (&str, &str, &str) = ("TaylorAI/bge-micro-v2", "3edf6d7de0faa426b09780416fe61009f26ae589", "models--TaylorAI--bge-micro-v2/snapshots/3edf6d7de0faa426b09780416fe61009f26ae589");
/// The name of the small model's rows.
pub const SMALL: &str = "small";

pub const TABLE: [Row<'static>; 8] = [
    Row {
        name: "embed",
        repo: GEMMA.0,
        commit: GEMMA.1,
        folder: "",
        file: "embeddinggemma-2-BF16.gguf",
        bytes: 557_950_176,
        sha256: "68bae29d62fb8c7d23e98d21fd4662753ddd636e6b62b8a70dfe059a9844f216",
        switch: "eg2_model",
    },
    Row {
        name: "media",
        repo: GEMMA.0,
        commit: GEMMA.1,
        folder: "",
        file: "mmproj-embeddinggemma-2-BF16.gguf",
        bytes: 982_074_816,
        sha256: "cc8d7eb30a9984c5128d6b1ccdec7510bfce213dc92a840be0d20e2a62b26bcd",
        switch: "eg2_mmproj",
    },
    Row {
        name: SPEECH,
        repo: WHISPER.0,
        commit: WHISPER.1,
        folder: WHISPER.2,
        file: "model.safetensors",
        bytes: 1_617_824_864,
        sha256: "542566a422ae4f3fd23f1ba11add198fca01bbf82e66e6a2857b3f608b1eb9d1",
        switch: "speech_model",
    },
    Row {
        name: SPEECH,
        repo: WHISPER.0,
        commit: WHISPER.1,
        folder: WHISPER.2,
        file: "config.json",
        bytes: 1_256,
        sha256: "c5b526b3e3cd64cd8940dabb45e8ba726629e22d8ed389c29b552f9140daf04a",
        switch: "",
    },
    Row {
        name: SPEECH,
        repo: WHISPER.0,
        commit: WHISPER.1,
        folder: WHISPER.2,
        file: "tokenizer.json",
        bytes: 2_710_337,
        sha256: "297b13372ac43916285644fb9687add3cc62ee2a1adb60da3dc25cc94c1871fd",
        switch: "",
    },
    Row { name: SMALL, repo: BGE.0, commit: BGE.1, folder: BGE.2, file: "config.json", bytes: 745, sha256: "86d7047bf568a9263c7020fb4950741b19b1df3de3539385d83d9e3df1e56c5b", switch: "" },
    Row { name: SMALL, repo: BGE.0, commit: BGE.1, folder: BGE.2, file: "tokenizer.json", bytes: 711_661, sha256: "cb374d6bc042c22455946f4e09a89d29882a199fdaf8fb25be00dc8b8857a448", switch: "" },
    Row { name: SMALL, repo: BGE.0, commit: BGE.1, folder: BGE.2, file: "model.safetensors", bytes: 34_785_664, sha256: "792472b64c3ca1c725e55f6a9d2a58143d4ce6b3ffde05bf55bc8427cb3733c8", switch: "" },
];

/// Where the files are published; `ENIGMA_MODELS_BASE` names another place (a mirror, a test's stand-in).
pub const BASE: &str = "https://huggingface.co";

/// The table's names as a sentence lists them: `embed, media, speech, small`.
pub fn names() -> String {
    let mut names: Vec<&str> = TABLE.iter().map(|r| r.name).collect();
    names.dedup();
    names.join(", ")
}

/// The speech model's rows, and what names the model where a record is kept of it: the SHA-256 of its weights.
fn speech() -> impl Iterator<Item = &'static Row<'static>> {
    TABLE.iter().filter(|r| r.name == SPEECH)
}

pub fn speech_id() -> &'static str {
    speech().next().map_or("", |r| r.sha256)
}

/// Are the speech model's files in `dir` the table's, by size and SHA-256 (36 §4.5)? Else which is not.
pub fn speech_checked(dir: &Path) -> Result<(), String> {
    for row in speech() {
        let file = dir.join(row.file);
        if fs::symlink_metadata(&file).is_err() {
            return Err(format!("{} is missing", row.file));
        }
        if !(fs::metadata(&file).is_ok_and(|m| m.len() == row.bytes) && crate::store::file_sha256(&file).is_ok_and(|h| h == row.sha256)) {
            return Err(format!("{} is not the fetch table's file", row.file));
        }
    }
    Ok(())
}

/// A row's folder under `dir`, joined part by part, so that a folder of several parts is written with the
/// system's own separator.
fn in_folder(dir: &Path, folder: &str) -> std::path::PathBuf {
    folder.split('/').filter(|part| !part.is_empty()).fold(dir.to_path_buf(), |path, part| path.join(part))
}

/// What a row's line starts with: its name, and its file too where a name has several.
fn label(row: &Row) -> String {
    if row.folder.is_empty() { row.name.to_string() } else { format!("{} {}", row.name, row.file) }
}

/// One row → its line, and whether the file is there and checked (steps 1 to 3 and 7).
fn one(row: &Row, dir: &Path, base: &str, check: bool) -> (String, bool) {
    let dir = &in_folder(dir, row.folder);
    let (name, path, part) = (label(row), dir.join(row.file), dir.join(format!("{}.part", row.file)));
    let foreign = |file: &Path| (format!("{name}: {} is another file; move it away first", file.display()), false);
    let other = || foreign(&path);
    // anything under the name counts, a link that leads nowhere included
    if fs::symlink_metadata(&path).is_ok() {
        let same = fs::metadata(&path).is_ok_and(|m| m.len() == row.bytes) && crate::store::file_sha256(&path).is_ok_and(|h| h == row.sha256);
        return if same { (format!("{name}: ok {}", path.display()), true) } else { other() };
    }
    if check {
        return (format!("{name}: missing"), false);
    }
    if fs::symlink_metadata(&part).is_ok_and(|m| !m.is_file()) {
        return foreign(&part);
    }
    // shortcut: no lock on the part, so two runs at once can spoil each other's part, even one just checked; the next fetch then calls the file another one. Lock it when something schedules fetches
    let had = fs::metadata(&part).map_or(0, |m| m.len());
    // a part that is whole needs no request: it is checked as one that just arrived
    let length = match if had == row.bytes { Ok(had) } else { transfer(row, dir, &part, base, had) } {
        Ok(length) => length,
        Err(line) => return (line, false),
    };
    if length < row.bytes {
        return (format!("{name}: cut off at {length} of {} bytes; run fetch again to go on", row.bytes), false);
    }
    match crate::store::file_sha256(&part) {
        // the name may have been taken while the file came, or while a rename waits: it is still never replaced
        Ok(actual) if actual == row.sha256 => match crate::vault::retry("state_replace", || if fs::symlink_metadata(&path).is_ok() { Err(std::io::ErrorKind::AlreadyExists.into()) } else { fs::rename(&part, &path) }) {
            Ok(()) => (format!("{name}: fetched {}", path.display()), true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => other(),
            Err(e) => (format!("{name}: cannot write {}: {e}", path.display()), false),
        },
        Ok(actual) => {
            let _ = fs::remove_file(&part);
            (format!("{name}: sha256 {actual} does not match {} \u{2014} refusing", row.sha256), false)
        }
        Err(e) => (format!("{name}: cannot write {}: {e}", part.display()), false),
    }
}

/// The request and the body into the part (steps 4 to 6, 8 and 9) → the part's length, or the row's line.
fn transfer(row: &Row, dir: &Path, part: &Path, base: &str, had: u64) -> Result<u64, String> {
    let name = label(row);
    let cannot = |e: std::io::Error| format!("{name}: cannot write {}: {e}", part.display());
    // a part longer than the file proves nothing and is started again
    let mut from = if had < row.bytes { had } else { 0 };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_resolve(Some(Duration::from_secs(30)))
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .max_redirects(5)
        .http_status_as_error(false)
        .build()
        .into();
    let (mut reply, append) = loop {
        let mut request = agent.get(format!("{base}/{}/resolve/{}/{}", row.repo, row.commit, row.file)).header("User-Agent", "enigma-mcp-fetch");
        if from > 0 {
            request = request.header("Range", format!("bytes={from}-"));
        }
        let reply = request.call().map_err(|e| format!("{name}: download failed: {e}"))?;
        let goes_on = reply.headers().get("content-range").and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with(&format!("bytes {from}-")));
        match reply.status().as_u16() {
            206 if from > 0 && goes_on => break (reply, true),
            // a range that starts elsewhere, or none to give: one plain request, from nothing
            206 | 416 if from > 0 => from = 0,
            200 => break (reply, false),
            code => return Err(format!("{name}: download failed: HTTP {code}")),
        }
    };
    fs::create_dir_all(dir).map_err(cannot)?;
    let mut out = if append { OpenOptions::new().append(true).open(part) } else { File::create(part) }.map_err(cannot)?;
    let (mut length, mut buf, mut body) = (if append { from } else { 0 }, vec![0u8; 1 << 16], reply.body_mut().as_reader());
    // a read that fails is a transfer cut off: what came stays for the next run (step 6)
    while let Ok(n @ 1..) = body.read(&mut buf) {
        length += n as u64;
        if length > row.bytes {
            drop(out);
            let _ = fs::remove_file(part);
            return Err(format!("{name}: more than {} bytes came \u{2014} refusing", row.bytes));
        }
        out.write_all(&buf[..n]).map_err(cannot)?;
    }
    out.sync_all().map_err(cannot)?;
    Ok(length)
}

/// fetch(rows, dir, base, check) → the lines, and whether every row is there and checked (15 §11).
pub fn fetch<'a>(rows: impl IntoIterator<Item = &'a Row<'a>>, dir: &Path, base: &str, check: bool) -> (Vec<String>, bool) {
    let (mut lines, mut nexts, mut all) = (Vec::new(), Vec::new(), true);
    // a base written with a closing slash names the same address
    let base = base.trim_end_matches('/');
    let mut missing: Vec<&str> = Vec::new();
    let word = |path: std::path::PathBuf| crate::mcp_sync::quote_word(&path.display().to_string());
    for row in rows {
        let (line, there) = one(row, dir, base, check);
        if !there {
            missing.push(row.folder);
        } else if !row.folder.is_empty() && !row.switch.is_empty() {
            nexts.push((row.folder, format!("next: enigma-mcp switch {} {}", row.switch, word(in_folder(dir, row.folder)))));
        } else if !row.switch.is_empty() {
            nexts.push(("", format!("next: enigma-mcp switch {s} {}; enigma-mcp switch {s}_sha256 {}", word(dir.join(row.file)), row.sha256, s = row.switch)));
        }
        all &= there;
        lines.push(line);
    }
    // a folder is put to use only when every file of it is there
    lines.extend(nexts.into_iter().filter(|(folder, _)| folder.is_empty() || !missing.contains(folder)).map(|(_, line)| line));
    (lines, all)
}

/// fetch_all(rows, dir, hub, base, check) (15 §11): the rows into DIR, and the small model's rows into the Hugging
/// Face cache `hub`, where its loader reads them. Every row's line first, then how to put a file to use.
pub fn fetch_all<'a>(rows: &[&'a Row<'a>], dir: &Path, hub: &Path, base: &str, check: bool) -> (Vec<String>, bool) {
    let (small, rest): (Vec<&Row>, Vec<&Row>) = rows.iter().copied().partition(|r| r.name == SMALL);
    let (lines, all) = fetch(rest, dir, base, check);
    let (mut lines, nexts): (Vec<String>, Vec<String>) = lines.into_iter().partition(|line| !line.starts_with("next: "));
    let (more, whole) = fetch(small.iter().copied(), hub, base, check);
    lines.extend(more);
    let mut pointed = true;
    // the loader reads the snapshot that refs/main names: it is written only for a snapshot that is whole
    if let Some(row) = small.first().filter(|_| whole && !check)
        && let Some(refs) = Path::new(row.folder).parent().and_then(Path::parent).map(|repo| hub.join(repo).join("refs").join("main"))
    {
        // absent, or left empty by a write that was cut off: written whole, by a rename. Anything else is left
        let named = match fs::read(&refs) {
            Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).trim().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(e),
        };
        match named {
            Ok(named) if named == row.commit => {}
            Ok(named) if named.is_empty() => {
                if let Err(e) = refs.parent().map(fs::create_dir_all).transpose().map_err(|e| e.to_string()).and_then(|_| crate::vault::replace_file(&refs, row.commit.as_bytes()).map_err(|e| e.to_string())) {
                    lines.push(format!("{SMALL}: cannot write {}: {e}", refs.display()));
                    pointed = false;
                }
            }
            Ok(_) => lines.push(format!("{SMALL}: {} names another snapshot; it was left as it is", refs.display())),
            Err(e) => {
                lines.push(format!("{SMALL}: cannot read {}: {e}", refs.display()));
                pointed = false;
            }
        }
    }
    lines.extend(nexts);
    (lines, all && whole && pointed)
}

