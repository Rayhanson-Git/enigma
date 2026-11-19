//! Code memory (30 §5): links from listed repositories' files to the notes that discuss them, and lessons hashed
//! to the lines they cite. Kept in the state folder only, never in the vault or a repository.
use crate::passages::{Kind, kind, raw_units};
use crate::switches::Switches;
use crate::vault::Vault;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const FILE: &str = "code/links.json";
/// A hit carries at most this many mentions.
pub const SHOWN: usize = 5;

/// A path-like word, with an optional `:{a}` or `:{a}-{b}` line citation.
static PATHLIKE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9_./~-]+\.[A-Za-z0-9]+(?::(\d+)(?:-(\d+))?)?").expect("static regex"));

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mention {
    pub repo: String,
    pub file: String,
    pub note: String,
    pub anchor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<[usize; 2]>,
    /// SHA-256 of the cited lines the first night saw them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default)]
    pub stale: bool,
}

fn name(repo: &Path) -> String {
    repo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn tracked(repo: &Path) -> HashSet<String> {
    let out = std::process::Command::new("git").arg("-C").arg(repo).args(["ls-files", "-z"]).output();
    out.map(|o| o.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()).map(|f| String::from_utf8_lossy(f).into_owned()).collect()).unwrap_or_default()
}

/// The SHA-256 of lines a..=b (1-based) of a file now; None when the file or the lines are gone.
fn lines_hash(file: &Path, [a, b]: [usize; 2]) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    (a >= 1 && a <= b && b <= lines.len()).then(|| crate::store::sha256_hex(lines[a - 1..b].join("\n").as_bytes()))
}

pub fn load(state: &Path) -> Vec<Mention> {
    std::fs::read(state.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The mentions of one note in one repository, in text order.
fn mentions(rel: &str, text: &str, repo: &Path, files: &HashSet<String>, archived: &HashSet<(String, String)>) -> Vec<Mention> {
    let (abs, short) = (format!("{}/", repo.display()), format!("{}/", name(repo)));
    if !text.contains(&name(repo)) {
        return vec![];
    }
    let units = raw_units(rel, text, crate::night_embed::MAX_CHARS);
    let mut out: Vec<Mention> = vec![];
    for c in PATHLIKE.captures_iter(text) {
        let whole = c.get(0).expect("group 0 always matches");
        let word = whole.as_str().split(':').next().unwrap_or_default();
        let file = word.strip_prefix(abs.as_str()).or_else(|| word.strip_prefix(short.as_str())).unwrap_or(word).trim_start_matches("./");
        if !files.contains(file) {
            continue;
        }
        let anchor = units.iter().rev().find(|u| u.1 <= whole.start()).map_or_else(|| "head".to_string(), |u| u.0.clone());
        if archived.contains(&(rel.to_string(), anchor.clone())) {
            continue; // 29 §1: an archived exchange is never searched
        }
        let num = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<usize>().ok());
        let lines = num(1).map(|a| [a, num(2).unwrap_or(a)]);
        let m = Mention { repo: repo.display().to_string(), file: file.to_string(), note: rel.to_string(), anchor, lines, hash: None, stale: false };
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// A citation's key across nights: repository, file, note, lines.
type Cited = (String, String, String, Option<[usize; 2]>);

/// build(vault, state) (30 §5): writes `code/links.json` → how many mentions. Off unless `code_memory` is on.
pub fn build(v: &Vault, state: &Path) -> crate::error::Result<usize> {
    let sw = Switches::load(state);
    if !sw.on("code_memory") {
        return Ok(0);
    }
    let repos: Vec<(PathBuf, HashSet<String>)> = sw.list("repos").into_iter().map(PathBuf::from).filter(|r| r.is_dir()).map(|r| (r.clone(), tracked(&r))).collect();
    let before: HashMap<Cited, Option<String>> = load(state).into_iter().map(|m| ((m.repo, m.file, m.note, m.lines), m.hash)).collect();
    let archived = crate::archive::archived(v);
    let mut all: Vec<Mention> = vec![];
    for (abs, rel) in crate::search::walk(v, None)? {
        let Some(text) = crate::guards::read(&abs)? else { continue };
        if !matches!(kind(&rel, Some(&text)), Kind::Chat | Kind::Session | Kind::Note) {
            continue;
        }
        for (repo, files) in &repos {
            for mut m in mentions(&rel, &text, repo, files, &archived) {
                if let Some(lines) = m.lines {
                    let now = lines_hash(&repo.join(&m.file), lines);
                    // the first night that sees a citation records its lines; a later night compares
                    let first = before.get(&(m.repo.clone(), m.file.clone(), m.note.clone(), m.lines)).cloned().flatten();
                    m.stale = match &first {
                        Some(h) => now.as_ref() != Some(h),
                        None => now.is_none(),
                    };
                    m.hash = first.or(now);
                }
                all.push(m);
            }
        }
    }
    let file = state.join(FILE);
    let dir = file.parent().unwrap_or(state);
    std::fs::create_dir_all(dir).map_err(|e| crate::error::Error::io(&e, dir))?;
    let tmp = dir.join(format!("links.json.{}.tmp", std::process::id()));
    let res = std::fs::write(&tmp, serde_json::to_vec(&all).unwrap_or_default())
        .and_then(|_| crate::config::owner_only(&tmp, 0o600))
        .and_then(|_| std::fs::rename(&tmp, &file));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(crate::error::Error::io(&e, &file));
    }
    Ok(all.len())
}

/// The mentions of each note, archived exchanges left out at read time too (an exchange archived since the night).
pub fn by_note(state: &Path, archived: &HashSet<(String, String)>) -> HashMap<String, Vec<Mention>> {
    let mut out: HashMap<String, Vec<Mention>> = HashMap::new();
    for m in load(state).into_iter().filter(|m| !archived.contains(&(m.note.clone(), m.anchor.clone()))) {
        out.entry(m.note.clone()).or_default().push(m);
    }
    out
}

/// A mention as a hit shows it: `{repo, file, lines?, stale?}`.
pub fn shown(m: &Mention) -> serde_json::Value {
    let mut v = serde_json::json!({"repo": m.repo, "file": m.file});
    if let Some(l) = m.lines {
        v["lines"] = serde_json::json!(l);
    }
    if m.stale {
        v["stale"] = serde_json::json!(true);
    }
    v
}
