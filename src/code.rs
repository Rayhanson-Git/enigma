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

/// A citation's key across nights: repository, file, note, lines.
type Cited = (String, String, String, Option<[usize; 2]>);

fn cited(m: &Mention) -> Cited {
    (m.repo.clone(), m.file.clone(), m.note.clone(), m.lines)
}

/// A listed repository this night: its folder, its name as a whole word, what git tracks, and every file known.
struct Repo {
    root: PathBuf,
    id: String,
    named: Regex,
    tracked: HashSet<String>,
    known: HashSet<String>,
}

fn name(repo: &Path) -> String {
    repo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn tracked(repo: &Path) -> std::result::Result<HashSet<String>, String> {
    let o = std::process::Command::new("git").arg("-C").arg(repo).args(["ls-files", "-z"]).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!("git ls-files failed ({})", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("").trim()));
    }
    Ok(o.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()).map(|f| String::from_utf8_lossy(f).into_owned()).collect())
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
fn mentions(rel: &str, text: &str, repo: &Repo) -> Vec<Mention> {
    if !repo.named.is_match(text) {
        return vec![];
    }
    let n = name(&repo.root);
    let (abs, short, inner) = (format!("{}/", repo.id.trim_end_matches('/')), format!("{n}/"), format!("/{n}/"));
    let units = raw_units(rel, text, crate::night_embed::MAX_CHARS);
    let mut out: Vec<Mention> = vec![];
    for c in PATHLIKE.captures_iter(text) {
        let whole = c.get(0).expect("group 0 always matches");
        let word = whole.as_str().split(':').next().unwrap_or_default();
        let after_inner = word.rfind(&inner).map(|i| &word[i + inner.len()..]);
        let tries = [word.strip_prefix(abs.as_str()), after_inner, word.strip_prefix(short.as_str()), Some(word)];
        let Some(file) = tries.into_iter().flatten().map(|f| f.trim_start_matches("./")).find(|f| repo.known.contains(*f)) else { continue };
        let anchor = units.iter().rev().find(|u| u.1 <= whole.start()).map_or_else(|| "head".to_string(), |u| u.0.clone());
        let num = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<usize>().ok());
        let lines = num(1).map(|a| [a, num(2).unwrap_or(a)]);
        let m = Mention { repo: repo.id.clone(), file: file.to_string(), note: rel.to_string(), anchor, lines, hash: None, stale: false };
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

/// build(vault, state) (30 §5): writes `code/links.json` → (how many mentions, problems for the stage line).
/// Off unless `code_memory` is on.
pub fn build(v: &Vault, state: &Path) -> crate::error::Result<(usize, Vec<String>)> {
    let sw = Switches::load(state);
    if !sw.on("code_memory") {
        return Ok((0, vec![]));
    }
    // taken for none, links that cannot be read would make every stale lesson fresh again
    let previous: Vec<Mention> = match std::fs::read(state.join(FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        links => links.ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or_else(|| crate::error::Error::invalid(format!("refused: {FILE} cannot be read; nothing changed. Move it away and the next night builds it anew")))?,
    };
    let first: HashMap<Cited, Option<String>> = previous.iter().map(|m| (cited(m), m.hash.clone())).collect();
    let (mut repos, mut problems, mut kept): (Vec<Repo>, Vec<String>, Vec<Mention>) = Default::default();
    for root in sw.list("repos").into_iter().map(PathBuf::from) {
        let id = root.display().to_string();
        let earlier = previous.iter().filter(|m| m.repo == id);
        match tracked(&root) {
            Ok(files) => {
                let known = files.iter().cloned().chain(earlier.map(|m| m.file.clone())).collect();
                let named = Regex::new(&format!(r"(?i)(?:^|[^A-Za-z0-9_.-]){}(?:$|[^A-Za-z0-9_-])", regex::escape(&name(&root)))).expect("escaped name");
                repos.push(Repo { root, id, named, tracked: files, known });
            }
            Err(e) => {
                problems.push(format!("{id}: {e}; its earlier links are kept"));
                kept.extend(earlier.cloned()); // a bad night loses nothing
            }
        }
    }
    let mut all: Vec<Mention> = vec![];
    for (abs, rel) in crate::search::walk(v, None)? {
        let Ok(Some(text)) = crate::guards::read(&abs) else {
            // unreadable or not downloaded tonight: its earlier mentions stay, and the stage goes on
            kept.extend(previous.iter().filter(|m| m.note == rel && repos.iter().any(|r| r.id == m.repo)).cloned());
            continue;
        };
        if !matches!(kind(&rel, Some(&text)), Kind::Chat | Kind::Session | Kind::Note) {
            continue;
        }
        for repo in &repos {
            for mut m in mentions(&rel, &text, repo) {
                let gone = !repo.tracked.contains(&m.file);
                match m.lines {
                    Some(lines) => {
                        let now = if gone { None } else { lines_hash(&repo.root.join(&m.file), lines) };
                        // the first night that sees a citation records its lines; a later night compares
                        let f = first.get(&cited(&m)).cloned().flatten();
                        m.stale = match &f {
                            Some(h) => now.as_ref() != Some(h),
                            None => now.is_none(),
                        };
                        m.hash = f.or(now);
                    }
                    None => m.stale = gone,
                }
                all.push(m);
            }
        }
    }
    all.extend(kept);
    let file = state.join(FILE);
    let dir = file.parent().unwrap_or(state);
    std::fs::create_dir_all(dir).map_err(|e| crate::error::Error::io(&e, dir))?;
    let tmp = dir.join(format!("links.json.{}.tmp", std::process::id()));
    let res = crate::vault::write_synced(&tmp, serde_json::to_vec(&all).unwrap_or_default())
        .and_then(|_| crate::config::owner_only(&tmp, 0o600))
        .and_then(|_| crate::vault::retry("state_replace", || std::fs::rename(&tmp, &file)));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(crate::error::Error::io(&e, &file));
    }
    Ok((all.len(), problems))
}

/// The mentions of each note without repeats, stale lessons first, then lessons, then plain mentions; archived
/// exchanges left out at read time (29 §1).
pub fn by_note(state: &Path, archived: &HashSet<(String, String)>) -> HashMap<String, Vec<Mention>> {
    let mut out: HashMap<String, Vec<Mention>> = HashMap::new();
    for m in load(state).into_iter().filter(|m| !archived.contains(&(m.note.clone(), m.anchor.clone()))) {
        out.entry(m.note.clone()).or_default().push(m);
    }
    for list in out.values_mut() {
        let mut seen = HashSet::new();
        list.retain(|m| seen.insert((m.repo.clone(), m.file.clone(), m.lines)));
        list.sort_by_key(|m| (!m.stale, m.lines.is_none()));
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
