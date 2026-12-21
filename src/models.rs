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
    pub file: &'a str,
    pub bytes: u64,
    pub sha256: &'a str,
    /// The switch that names the file; `{switch}_sha256` pins it.
    pub switch: &'a str,
}

const GEMMA: (&str, &str) = ("ggml-org/embeddinggemma-2-GGUF", "6ea3e3a309d12a4779cfda98b8c19800d2d5da71");

pub const TABLE: [Row<'static>; 2] = [
    Row {
        name: "embed",
        repo: GEMMA.0,
        commit: GEMMA.1,
        file: "embeddinggemma-2-BF16.gguf",
        bytes: 557_950_176,
        sha256: "68bae29d62fb8c7d23e98d21fd4662753ddd636e6b62b8a70dfe059a9844f216",
        switch: "eg2_model",
    },
    Row {
        name: "media",
        repo: GEMMA.0,
        commit: GEMMA.1,
        file: "mmproj-embeddinggemma-2-BF16.gguf",
        bytes: 982_074_816,
        sha256: "cc8d7eb30a9984c5128d6b1ccdec7510bfce213dc92a840be0d20e2a62b26bcd",
        switch: "eg2_mmproj",
    },
];

/// Where the files are published; `ENIGMA_MODELS_BASE` names another place (a mirror, a test's stand-in).
pub const BASE: &str = "https://huggingface.co";

/// The table's names as a sentence lists them: `embed, media`.
pub fn names() -> String {
    TABLE.iter().map(|r| r.name).collect::<Vec<_>>().join(", ")
}

/// One row → its line, and whether the file is there and checked (steps 1 to 3 and 7).
fn one(row: &Row, dir: &Path, base: &str, check: bool) -> (String, bool) {
    let (name, path, part) = (row.name, dir.join(row.file), dir.join(format!("{}.part", row.file)));
    let other = || (format!("{name}: {} is another file; move it away first", path.display()), false);
    // anything under the name counts, a link that leads nowhere included
    if fs::symlink_metadata(&path).is_ok() {
        let same = fs::metadata(&path).is_ok_and(|m| m.len() == row.bytes) && crate::store::file_sha256(&path).is_ok_and(|h| h == row.sha256);
        return if same { (format!("{name}: ok {}", path.display()), true) } else { other() };
    }
    if check {
        return (format!("{name}: missing"), false);
    }
    // shortcut: no lock on the part, so two runs at once spoil each other's part and the check below refuses it (never a wrong file); lock it when something schedules fetches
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
        // the name may have been taken while the file came: it is still never replaced
        Ok(actual) if actual == row.sha256 && fs::symlink_metadata(&path).is_ok() => other(),
        Ok(actual) if actual == row.sha256 => match fs::rename(&part, &path) {
            Ok(()) => (format!("{name}: fetched {}", path.display()), true),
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
    let name = row.name;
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
    for row in rows {
        let (line, there) = one(row, dir, base, check);
        if there {
            nexts.push(format!("next: enigma-mcp switch {s} {}; enigma-mcp switch {s}_sha256 {}", dir.join(row.file).display(), row.sha256, s = row.switch));
        }
        all &= there;
        lines.push(line);
    }
    lines.extend(nexts);
    (lines, all)
}
