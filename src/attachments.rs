//! Attachment inventory and sort (21): every export file gets its conversation, loose ones move, links follow.
use crate::error::{Error, Kind, Result};
use crate::indexer::Manifest;
use crate::store::{file_sha256, sha256_hex};
use crate::vault::Vault;
use jiff::civil::DateTime;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

pub const SOURCE: &str = "_source-export";
pub const SHARED: &str = "_shared";
pub const ORPHANS: &str = "_no-live-conversation";
const FILES: &str = "files";
const JOURNALS: &str = "attachment-sort";

static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]*:").expect("valid pattern"));
static FILE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"file[-_][A-Za-z0-9]+").expect("valid pattern"));
static WIKILINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]|#\n]+)").expect("valid pattern"));

fn refuse<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::vault(msg))
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |e| Error::io(&e, path)
}

// ------------------------------------------------------------------ links (21 §2)

/// Where the link target that starts at `start` ends: at its closing bracket, on the same line; nothing for one with none.
pub(crate) fn target_end(text: &str, start: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, b) in text.as_bytes()[start..].iter().enumerate() {
        match b {
            b'\n' => return None,
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(start + i),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The byte spans of the link targets in a note: the text between `](` and its matching `)`.
fn target_spans(text: &str) -> Vec<(usize, usize)> {
    let (mut out, mut at) = (vec![], 0);
    while let Some(found) = text[at..].find("](") {
        let start = at + found + 2;
        let end = target_end(text, start);
        at = end.map_or(start, |e| e + 1);
        out.extend(end.map(|e| (start, e)));
    }
    out
}

fn percent_decode(s: &str) -> Option<String> {
    let (bytes, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < bytes.len() {
        let digits = s.get(i + 1..i + 3).filter(|h| bytes[i] == b'%' && h.bytes().all(|b| b.is_ascii_hexdigit()));
        let hex = digits.and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok()
}

pub(crate) fn percent_encode(s: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~/".contains(&b);
    s.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// A target as a vault-relative path: relative to the note's folder, or to the root when it starts with `/`.
fn vault_path(note: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = if target.starts_with('/') { vec![] } else { dir_of(note).split('/').filter(|p| !p.is_empty()).collect() };
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

/// A target without the `<` `>` it may be wrapped in.
fn unwrapped(target: &str) -> &str {
    let inner = target.trim();
    inner.strip_prefix('<').and_then(|t| t.strip_suffix('>')).unwrap_or(inner)
}

/// A target that names nothing in the vault: a heading of the same note, or anything with a scheme.
fn external(target: &str) -> bool {
    let inner = unwrapped(target);
    inner.starts_with('#') || SCHEME.is_match(inner)
}

/// The files a target may name, best reading first: as written, percent-decoded, then without a title or a fragment.
/// The flag says the reading is the whole target (the first two). Empty for an external target and for one that
/// leaves the vault.
fn readings(note: &str, target: &str) -> Vec<(String, bool)> {
    let inner = unwrapped(target);
    if external(target) {
        return vec![];
    }
    let untitled = inner.rfind(" \"").filter(|_| inner.ends_with('"')).map_or(inner, |i| &inner[..i]);
    let bare = untitled.rfind('#').map_or(untitled, |i| &untitled[..i]);
    let forms = [(Some(inner.to_string()), true), (percent_decode(inner), true), (percent_decode(untitled), false), (percent_decode(bare), false)];
    forms.into_iter().filter_map(|(form, whole)| Some((vault_path(note, &form?)?, whole))).collect()
}

/// The path from a note's folder to a file, both vault-relative.
pub(crate) fn relative(note: &str, to: &str) -> String {
    let from: Vec<&str> = dir_of(note).split('/').filter(|p| !p.is_empty()).collect();
    let dest: Vec<&str> = to.split('/').collect();
    let shared = from.iter().zip(&dest).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("..", from.len() - shared);
    up.chain(dest[shared..].iter().copied()).collect::<Vec<_>>().join("/")
}

/// (target span, file, read as written or decoded) of the links that resolve.
type Found = Vec<((usize, usize), String, bool)>;
/// (note, file or target) pairs.
pub type Pairs = Vec<(String, String)>;

/// The links of a note that resolve to a file of the vault, and the targets that do not.
fn resolved_links(note: &str, text: &str, files: &HashSet<String>) -> (Found, Vec<String>) {
    let (mut found, mut broken) = (vec![], vec![]);
    for (start, end) in target_spans(text) {
        let target = &text[start..end];
        match readings(note, target).into_iter().find(|(path, _)| files.contains(path)) {
            Some((path, whole)) => found.push(((start, end), path, whole)),
            None if !external(target) => broken.push(target.to_string()),
            None => {}
        }
    }
    (found, broken)
}

/// (byte position, file) of every link of a note to one of `files` (22 §5 step 3).
pub fn links_in(note: &str, text: &str, files: &HashSet<String>) -> Vec<(usize, String)> {
    resolved_links(note, text, files).0.into_iter().map(|((start, _), file, _)| (start, file)).collect()
}

/// The note with every link to a key of `map` pointed at the value instead (21 §4) → (new text, links changed).
fn repoint(note: &str, text: &str, map: &HashMap<String, String>) -> (String, usize) {
    let (mut out, mut last, mut count) = (String::with_capacity(text.len()), 0, 0);
    for (start, end) in target_spans(text) {
        let old = &text[start..end];
        // only a reading of the whole target: one with a title or a fragment is not rewritten (the plan refuses it)
        let Some(to) = readings(note, old).iter().find_map(|(path, whole)| map.get(path).filter(|_| *whole)) else { continue };
        let inner = old.trim();
        let wrapped = inner.starts_with('<') && inner.ends_with('>');
        let inner = if wrapped { &inner[1..inner.len() - 1] } else { inner };
        let path = if inner.starts_with('/') { format!("/{to}") } else { relative(note, to) };
        let path = if percent_decode(inner).is_some_and(|d| d != inner) { percent_encode(&path) } else { path };
        out.push_str(&text[last..start]);
        out.push_str(&if wrapped { format!("<{path}>") } else { path });
        last = end;
        count += 1;
    }
    out.push_str(&text[last..]);
    (out, count)
}

fn all_files(v: &Vault) -> Result<Vec<(PathBuf, String)>> {
    let mut all = crate::search::walk(v, None)?;
    all.extend(crate::search::walk_files(v, None, false)?);
    Ok(all)
}

/// The link table (21 §2): every (note, resolved file) pair, sorted, and the links that do not resolve.
pub fn link_table(v: &Vault) -> Result<(Pairs, Pairs)> {
    let files: HashSet<String> = all_files(v)?.into_iter().map(|(_, rel)| rel).collect();
    let (mut table, mut broken) = (vec![], vec![]);
    for (abs, rel) in crate::search::walk(v, None)? {
        let text = String::from_utf8_lossy(&std::fs::read(&abs).map_err(io(&abs))?).into_owned();
        let (found, bad) = resolved_links(&rel, &text, &files);
        table.extend(found.into_iter().map(|(_, file, _)| (rel.clone(), file)));
        broken.extend(bad.into_iter().map(|target| (rel.clone(), target)));
    }
    table.sort();
    Ok((table, broken))
}

// ------------------------------------------------------------------ inventory and plan (21 §3, §4)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Data,
    Voice,
    Sorted,
    Loose,
}

/// Where a file's parents are known from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Link,
    Folder,
    Data,
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub path: String,
    pub class: Class,
    pub parents: Vec<String>,
    pub by: By,
    pub to: Option<String>,
}

pub struct Rewrite {
    pub path: String,
    /// SHA-256 of the file the new bytes were made from
    pub before: String,
    pub bytes: Vec<u8>,
    pub count: usize,
}

pub struct Plan {
    pub items: Vec<Item>,
    /// (from, to), vault-relative, in path order
    pub moves: Vec<(String, String)>,
    pub rewrites: Vec<Rewrite>,
    pub resolved: usize,
    pub unresolved: usize,
}

fn conversation_id(text: &str) -> Option<String> {
    let meta = crate::vault::parse(text).ok()?;
    let id = crate::text::display(crate::vault::get(&meta, "conversation_id")?);
    // the id becomes a folder name
    let safe = |id: &String| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    Some(crate::text::strip(&id).to_string()).filter(safe)
}

/// The conversations of the export data that mention each wanted file id (21 §3 step 3).
fn data_parents(v: &Vault, source: &str, wanted: &HashSet<String>) -> Result<HashMap<String, BTreeSet<String>>> {
    let mut out: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (abs, rel) in crate::search::walk_files(v, Some(source), false)? {
        let name = rel.rsplit('/').next().unwrap_or_default();
        if dir_of(&rel) != source || !name.starts_with("conversations") || !name.ends_with(".json") {
            continue;
        }
        let data: Value = serde_json::from_slice(&std::fs::read(&abs).map_err(io(&abs))?)
            .map_err(|e| Error::new(Kind::InvalidData, format!("unreadable export data {rel}: {e}")))?;
        for conversation in data.as_array().into_iter().flatten() {
            let Some(id) = conversation["conversation_id"].as_str().or_else(|| conversation["id"].as_str()) else { continue };
            let text = conversation.to_string();
            for found in FILE_ID.find_iter(&text).filter(|m| wanted.contains(m.as_str())) {
                out.entry(found.as_str().to_string()).or_default().insert(id.to_string());
            }
        }
    }
    Ok(out)
}

/// A free destination: ` (2)`, ` (3)` … before the extension while the name is taken.
fn free(folder: &str, name: &str, taken: &mut HashSet<String>) -> String {
    let (stem, ext) = name.rfind('.').filter(|i| *i > 0).map_or((name, ""), |i| name.split_at(i));
    let mut n = 1;
    loop {
        let candidate = if n == 1 { format!("{folder}/{name}") } else { format!("{folder}/{stem} ({n}){ext}") };
        // compared without case: most disks here would call Photo.PNG and photo.png one file
        if taken.insert(candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

/// The plan (21 §4). Reads only.
pub fn plan(v: &Vault, export: &str, catalogs: &[String]) -> Result<Plan> {
    let export = export.trim_matches('/');
    let source = format!("{export}/{SOURCE}");
    if !v.resolve(&source)?.is_dir() {
        return refuse(format!("no export here: {source} is not a folder"));
    }
    let files = all_files(v)?;
    let mut taken: HashSet<String> = files.iter().map(|(_, rel)| rel.to_lowercase()).collect();
    let known: HashSet<String> = files.iter().map(|(_, rel)| rel.clone()).collect();
    // notes: their text, their links, and which of them are conversation notes
    let mut notes: Vec<(PathBuf, String, Vec<u8>)> = vec![];
    let (mut ids, mut linked_by): (HashMap<String, String>, HashMap<String, BTreeSet<String>>) = Default::default();
    let mut id_of: HashMap<String, String> = HashMap::new(); // two notes may claim one conversation
    let (mut resolved, mut unresolved) = (0, 0);
    let mut linking: HashSet<String> = HashSet::new();
    for (abs, rel) in files.iter().filter(|(_, rel)| crate::vault::is_md(rel)) {
        let bytes = std::fs::read(abs).map_err(io(abs))?;
        let text = String::from_utf8_lossy(&bytes);
        let (found, broken) = resolved_links(rel, &text, &known);
        if !found.is_empty() {
            linking.insert(rel.clone());
        }
        resolved += found.len();
        unresolved += broken.len();
        if rel.starts_with(&format!("{export}/"))
            && let Some(id) = conversation_id(&text)
        {
            for (_, file, _) in &found {
                linked_by.entry(file.clone()).or_default().insert(rel.clone());
            }
            id_of.insert(rel.clone(), id.clone());
            ids.entry(id).or_insert_with(|| rel.clone());
        }
        notes.push((abs.clone(), rel.clone(), bytes));
    }
    // classes, and the parents a link or a folder gives
    let mut items: Vec<Item> = vec![];
    for (abs, rel) in files.iter().filter(|(_, rel)| rel.starts_with(&format!("{source}/"))) {
        let inside = &rel[source.len() + 1..];
        let first = inside.split('/').next().unwrap_or_default();
        let folder_note = ids.get(first).filter(|_| inside.contains('/'));
        // moving a link would move the file it leads to (21 §3)
        if abs.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return refuse(format!("{rel}: a link stands in the export, and moving it would move the file it leads to; take it out first"));
        }
        let class = if !inside.contains('/') && inside.ends_with(".json") {
            Class::Data
        } else if folder_note.is_some() && inside.split('/').nth(1) == Some("audio") {
            Class::Voice
        } else if folder_note.is_some() || first == SHARED || first == ORPHANS {
            Class::Sorted
        } else {
            Class::Loose
        };
        let (parents, by) = match (linked_by.get(rel), folder_note) {
            (Some(notes), _) => (notes.iter().cloned().collect(), By::Link),
            (None, Some(note)) => (vec![note.clone()], By::Folder),
            (None, None) => (vec![], By::Nothing),
        };
        items.push(Item { path: rel.clone(), class, parents, by, to: None });
    }
    // the export data, for loose files nothing else placed
    let file_id = |path: &str| FILE_ID.find(path.rsplit('/').next().unwrap_or_default()).filter(|m| m.start() == 0).map(|m| m.as_str().to_string());
    let wanted: HashSet<String> = items.iter().filter(|i| i.class == Class::Loose && i.by == By::Nothing).filter_map(|i| file_id(&i.path)).collect();
    let from_data = if wanted.is_empty() { HashMap::new() } else { data_parents(v, &source, &wanted)? };
    let mut moves = vec![];
    for item in items.iter_mut().filter(|i| i.class == Class::Loose) {
        if item.by == By::Nothing
            && let Some(conversations) = file_id(&item.path).and_then(|id| from_data.get(&id))
        {
            item.parents = conversations.iter().filter_map(|id| ids.get(id).cloned()).collect();
            item.parents.sort();
            item.by = if item.parents.is_empty() { By::Nothing } else { By::Data };
        }
        let folder = match item.parents.as_slice() {
            [] => format!("{source}/{ORPHANS}"),
            [one] => format!("{source}/{}/{FILES}", id_of[one]),
            _ => format!("{source}/{SHARED}"),
        };
        let to = free(&folder, item.path.rsplit('/').next().unwrap_or_default(), &mut taken);
        moves.push((item.path.clone(), to.clone()));
        item.to = Some(to);
    }
    // a note in SOURCE is loose like any file, but its own links would point elsewhere once it moved
    if let Some((from, _)) = moves.iter().find(|(from, _)| linking.contains(from)) {
        return refuse(format!("{from}: a note with links would move with the attachments; this sort moves attachments only"));
    }
    // rewrites
    let map: HashMap<String, String> = moves.iter().cloned().collect();
    let mut rewrites = vec![];
    for (_, rel, bytes) in &notes {
        let lossy = String::from_utf8_lossy(bytes);
        let (found, _) = resolved_links(rel, &lossy, &known);
        let touching: Vec<_> = found.iter().filter(|(_, file, _)| map.contains_key(file)).collect();
        let by_path = WIKILINK.captures_iter(&lossy).filter(|c| [c[1].to_string(), vault_path(rel, &c[1]).unwrap_or_default()].iter().any(|p| map.contains_key(p))).count();
        if by_path > 0 {
            return refuse(format!("{rel}: {by_path} wikilinks name a file that would move by its path; this sort rewrites Markdown links only"));
        }
        if touching.is_empty() {
            continue;
        }
        let Ok(text) = std::str::from_utf8(bytes) else { return refuse(format!("{rel} links files that would move but is not valid UTF-8")) };
        if touching.iter().any(|(_, _, plain)| !plain) {
            return refuse(format!("{rel}: a link with a title or a fragment names a file that would move; this sort does not rewrite those"));
        }
        let (new, count) = repoint(rel, text, &map);
        if count != touching.len() {
            return refuse(format!("{rel}: {} links name files that would move but {count} could be rewritten", touching.len()));
        }
        rewrites.push(Rewrite { path: rel.clone(), before: sha256_hex(bytes), bytes: new.into_bytes(), count });
    }
    let mut named: Vec<String> = vec![];
    for catalog in catalogs {
        if Path::new(catalog).is_absolute() {
            return refuse(format!("a catalog is named by its path inside the vault, not {catalog}"));
        }
        let abs = v.resolve(catalog)?;
        // A catalog is planned under the name its folders list it by: typed in another case on a volume that takes
        // the two spellings for one file, it is that one entry, and the check below reads the rewrite under the
        // listed name. Named twice it is one rewrite: a second would find the first one's bytes and stop the sort.
        // A second hard-linked name is another entry and another rewrite, since a rewrite replaces one name only.
        let catalog = &listed_as(&v.resolve("")?, catalog);
        if named.contains(catalog) {
            continue;
        }
        named.push(catalog.clone());
        let old = std::fs::read(&abs).map_err(io(&abs))?;
        let (bytes, count) = catalog_rewrite(&old, &map, catalog)?;
        if count > 0 {
            rewrites.push(Rewrite { path: catalog.clone(), before: sha256_hex(&old), bytes, count });
        }
    }
    left_behind(&source, &files, &moves, &rewrites)?;
    Ok(Plan { items, moves, rewrites, resolved, unresolved })
}

fn strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(s) => out.push(s),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        // a plugin may keep a file's path as the key
        Value::Object(fields) => fields.iter().for_each(|(key, field)| {
            out.push(key);
            strings(field, out);
        }),
        _ => {}
    }
}

/// A catalog with every JSON string that is a key of `map` replaced by its value → (new bytes, strings replaced).
fn catalog_rewrite(bytes: &[u8], map: &HashMap<String, String>, name: &str) -> Result<(Vec<u8>, usize)> {
    let bad = |e: String| Error::new(Kind::InvalidData, format!("catalog {name}: {e}"));
    let mut text = String::from_utf8(bytes.to_vec()).map_err(|e| bad(e.to_string()))?;
    let count = |text: &str| -> Result<usize> {
        let value: Value = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
        let mut all = vec![];
        strings(&value, &mut all);
        // a whole string, or one item of a comma-separated list such as a plugin's exclusions; a name may hold commas
        Ok(all.iter().map(|s| map.keys().map(|path| as_item(s, path)).sum::<usize>()).sum())
    };
    let expected = count(&text)?;
    if expected == 0 {
        return Ok((bytes.to_vec(), 0));
    }
    let escaped = |s: &str| {
        let quoted = serde_json::to_string(s).unwrap_or_default();
        quoted[1..quoted.len() - 1].to_string()
    };
    // the longest first: a name with a comma in it may begin with another file's whole path
    let mut paths: Vec<_> = map.iter().collect();
    paths.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
    for (old, new) in paths {
        text = replace_bounded(&text, &escaped(old), &escaped(new));
    }
    // two keys of one object that became the same would leave a reader with one of the two values
    let total = |text: &str| -> Result<usize> {
        let value: Value = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
        let mut all = vec![];
        strings(&value, &mut all);
        Ok(all.len())
    };
    if total(&text)? != total(&String::from_utf8_lossy(bytes))? {
        return refuse(format!("catalog {name}: it already has an entry under a path the sort would give another file"));
    }
    // shortcut: paths are matched as plain UTF-8 JSON strings, add the \u-escaped form when an export has such names
    match count(&text)? {
        0 => Ok((text.into_bytes(), expected)),
        left => refuse(format!("catalog {name}: {left} of {expected} paths are written in a form this sort cannot rewrite")),
    }
}

/// How often `path` is the whole of `s` or one item of it as a comma-separated list.
fn as_item(s: &str, path: &str) -> usize {
    let bytes = s.as_bytes();
    let edge = |i: Option<usize>| i.is_none_or(|i| bytes.get(i).is_none_or(|b| *b == b','));
    s.match_indices(path).filter(|(at, _)| edge(at.checked_sub(1)) && edge(Some(at + path.len()))).count()
}

/// `old` replaced by `new` wherever it stands between quotes or commas in raw JSON text.
fn replace_bounded(text: &str, old: &str, new: &str) -> String {
    let (bytes, mut out, mut last) = (text.as_bytes(), String::with_capacity(text.len()), 0);
    let bounded = |b: Option<&u8>| matches!(b, Some(b'"' | b','));
    for (at, _) in text.match_indices(old) {
        let end = at + old.len();
        if bounded(at.checked_sub(1).and_then(|i| bytes.get(i))) && bounded(bytes.get(end)) {
            out.push_str(&text[last..at]);
            out.push_str(new);
            last = end;
        }
    }
    out.push_str(&text[last..]);
    out
}

const TEXT_FILES: [&str; 9] = ["md", "json", "canvas", "base", "txt", "yaml", "yml", "html", "htm"];

/// Nothing left behind (21 §4): once the rewrites are made, no text file may still name a moved file's old place.
fn left_behind(source: &str, files: &[(PathBuf, String)], moves: &[(String, String)], rewrites: &[Rewrite]) -> Result<()> {
    if moves.is_empty() {
        return Ok(());
    }
    let forms: BTreeSet<String> = moves
        .iter()
        .flat_map(|(from, _)| {
            let inner = &from[source.len() + 1..];
            [format!("{SOURCE}/{inner}"), format!("{SOURCE}/{}", percent_encode(inner))]
        })
        .collect();
    let pattern = forms.iter().map(|form| regex::escape(form)).collect::<Vec<_>>().join("|");
    let finder = regex::RegexBuilder::new(&pattern).size_limit(256 << 20).build().map_err(|e| Error::new(Kind::Internal, e.to_string()))?;
    let after: HashMap<&str, &[u8]> = rewrites.iter().map(|r| (r.path.as_str(), r.bytes.as_slice())).collect();
    let mut named = vec![];
    for (abs, rel) in files {
        let ext = rel.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default();
        // the export's own data keeps the old layout: it is the record of the export, not a link
        if !TEXT_FILES.contains(&ext.as_str()) || (dir_of(rel) == source && ext == "json") {
            continue;
        }
        let bytes = match after.get(rel.as_str()) {
            Some(new) => new.to_vec(),
            None => std::fs::read(abs).map_err(io(abs))?,
        };
        if finder.is_match(&String::from_utf8_lossy(&bytes)) {
            named.push(rel.as_str());
        }
    }
    if named.is_empty() {
        return Ok(());
    }
    refuse(format!(
        "{} files would still name the old place of a file that moves, in a form this sort does not rewrite (fix them first, or pass a JSON one as --catalog): {}",
        named.len(),
        named.join(", ")
    ))
}

/// The lines of a plan (21 §4).
pub fn describe(plan: &Plan) -> Vec<String> {
    let class = |c: Class| plan.items.iter().filter(|i| i.class == c).count();
    let by = |b: By| plan.items.iter().filter(|i| i.class == Class::Loose && i.by == b).count();
    let dest = |n: fn(usize) -> bool| plan.items.iter().filter(|i| i.class == Class::Loose && n(i.parents.len())).count();
    let folders: HashSet<&str> = plan.moves.iter().filter(|(_, to)| to.contains(&format!("/{FILES}/"))).map(|(_, to)| dir_of(to)).collect();
    let mut out = vec![
        format!("attachments: {} files in the export", plan.items.len()),
        format!("  stay: {} export data files, {} voice clips, {} already in a conversation's folder", class(Class::Data), class(Class::Voice), class(Class::Sorted)),
        format!("  move: {} loose files", class(Class::Loose)),
        format!("    {} into their conversation's folder ({} folders)", dest(|n| n == 1), folders.len()),
        format!("    {} shared by several conversations, into {SHARED}", dest(|n| n > 1)),
        format!("    {} with no live conversation, into {ORPHANS}", dest(|n| n == 0)),
        format!("  conversation known from: links {}, export data {}, nothing {}", by(By::Link), by(By::Data), by(By::Nothing)),
        format!("  rewrite: {} links and catalog paths in {} files", plan.rewrites.iter().map(|r| r.count).sum::<usize>(), plan.rewrites.len()),
        format!("  links today: {} resolve, {} do not", plan.resolved, plan.unresolved),
    ];
    let orphans: Vec<&Item> = plan.items.iter().filter(|i| i.class == Class::Loose && i.parents.is_empty()).collect();
    if !orphans.is_empty() {
        out.push("files with no live conversation:".into());
        out.extend(orphans.iter().map(|i| format!("  {}", i.path.rsplit('/').next().unwrap_or_default())));
    }
    out
}

// ------------------------------------------------------------------ sort and undo (21 §5, §6)

#[derive(Serialize, Deserialize)]
struct Written {
    path: String,
    before: String,
    after: String,
    /// modification time before the sort: seconds and nanoseconds since the epoch
    mtime: (u64, u32),
}

#[derive(Serialize, Deserialize)]
struct Journal {
    status: String,
    moves: Vec<(String, String)>,
    /// SHA-256 of each moved file, in the order of `moves`
    hashes: Vec<String>,
    rewrites: Vec<Written>,
    /// folders the sort creates, shallowest first
    created: Vec<String>,
}

fn save(journal: &Journal, run: &Path) -> Result<()> {
    let file = run.join("journal.json");
    crate::vault::replace_file(&file, &serde_json::to_vec_pretty(journal).unwrap_or_default()).map_err(io(&file))
}

/// A move that never lands on a file: a rename would replace it without a word.
fn rename(from: &Path, to: &Path) -> Result<()> {
    if to.symlink_metadata().is_ok() {
        return refuse(format!("will not move onto an existing file: {}", to.display()));
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(io(dir))?;
    }
    move_new(from, to).map_err(io(to))
}

/// Moves a file only if nothing is at `to` at that moment: a file made there since the check above (a sync client,
/// an editor) makes it fail instead of being replaced.
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(target_vendor = "apple")]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput));
        let (f, t) = (c(from)?, c(to)?);
        // SAFETY: two NUL-terminated paths that outlive the call
        if unsafe { libc::renamex_np(f.as_ptr(), t.as_ptr(), libc::RENAME_EXCL) } == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        // a file system without the exclusive rename falls through to the link below
        if !matches!(e.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL)) {
            return Err(e);
        }
    }
    // a hard link fails when `to` exists
    std::fs::hard_link(from, to)?;
    drop_old_name(from, to)
}

/// The second half of a move by hard link: the old name goes only while it still names the file now at `to`. A file
/// a sync client or an editor put there since is someone else's and stays; the moved file is at `to` either way.
/// When the old name cannot go, the new one does, so one name is left.
fn drop_old_name(from: &Path, to: &Path) -> std::io::Result<()> {
    // shortcut: Windows has no file identity in the standard library, so there the old name goes unchecked; add one if sorts run there
    if cfg!(unix) && !same_file(from, to) {
        return Ok(());
    }
    std::fs::remove_file(from).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

/// Are two names the same file (device and inode)? False when either cannot be read, and where there is no identity.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |p: &Path| std::fs::symlink_metadata(p).ok().map(|m| (m.dev(), m.ino()));
        matches!((id(a), id(b)), (Some(x), Some(y)) if x == y)
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        false
    }
}

/// A path inside the vault as its folders list it, part by part, the way a walk spells it. A part typed in another
/// case is the entry of its folder that is the same file; a `.` part goes. A part no folder lists that way stays
/// as typed, as does every part where there is no file identity, and so does a path with any other kind of part.
fn listed_as(root: &Path, typed: &str) -> String {
    use std::path::Component;
    let mut parts = vec![];
    for part in Path::new(typed).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            _ => return typed.to_string(),
        }
    }
    let mut dir = root.to_path_buf();
    for part in &mut parts {
        let names: Vec<String> = std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        if !names.contains(part)
            && let Some(name) = names.into_iter().find(|name| name.to_lowercase() == part.to_lowercase() && same_file(&dir.join(name), &dir.join(&*part)))
        {
            *part = name;
        }
        dir.push(&*part);
    }
    parts.join("/")
}

/// How many staged names a run has for one file. Each stop before a rename can leave one behind.
const STAGED_NAMES: usize = 16;

/// Where a run stages the new bytes of a file: beside it, under a name made of the run's id and a short digest of
/// the file's own name, so that it fits wherever the file's name fits. `n` counts the run's names for that file.
fn staged(run: &Path, path: &Path, n: usize) -> PathBuf {
    let part = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let nth = if n == 0 { String::new() } else { format!("-{n}") };
    path.with_file_name(format!(".enigma-sort-{}-{}{nth}", part(run), &sha256_hex(part(path).as_bytes())[..16]))
}

/// Takes away what stands at a staged name when `ours` knows its bytes as the run's. Anything else there, and a
/// file that cannot be read, is not known as the run's and stays.
fn clear_staged(tmp: &Path, ours: impl Fn(&[u8]) -> bool) {
    if std::fs::read(tmp).is_ok_and(|left| ours(&left)) {
        let _ = std::fs::remove_file(tmp);
    }
}

/// Replaces a file's bytes and gives it the given modification time; its permissions stay. Only a file that still
/// has the SHA-256 `unchanged` is replaced. The new bytes are staged beside it under a name of the run's that is
/// free: what stands at a taken one (a stop's leftover, or somebody's file) is never written through.
fn write_keeping_time(run: &Path, path: &Path, unchanged: &str, bytes: &[u8], mtime: (u64, u32)) -> Result<()> {
    use std::io::Write;
    let mut n = 0;
    let (tmp, mut file) = loop {
        let tmp = staged(run, path, n);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n + 1 < STAGED_NAMES => n += 1,
            Err(e) => return Err(Error::io(&e, &tmp)),
        }
    };
    let written = (|| {
        file.write_all(bytes)?;
        file.set_permissions(std::fs::metadata(path)?.permissions())?;
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::new(mtime.0, mtime.1))?;
        file.sync_all()?; // on the disk before it takes the note's place
        crate::faults::at("sort_staged");
        // looked at last: the caller's look is older than every move, and an editor or a sync client may have saved since
        // shortcut: a save between this look and the rename is still replaced; swap the two files in one call and check what came out if that is ever seen
        if file_sha256(path)? != unchanged {
            return Err(std::io::Error::other("changed after it was read, so it was not replaced"));
        }
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = written {
        // this call made the file at that name, so it is this call's to take away
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::io(&e, path));
    }
    // What earlier stops of this run left at its names goes now that the file is in place: these same bytes,
    // whole or cut short. The name is no proof and neither is an empty file, so anything else there stays.
    for earlier in 0..n {
        clear_staged(&staged(run, path, earlier), |left| !left.is_empty() && bytes.starts_with(left));
    }
    Ok(())
}

fn patch_manifests(states: &[PathBuf], rewrites: &[Written], back: bool) -> Result<()> {
    for state in states {
        let mut manifest = Manifest::load(state)?;
        let mut changed = false;
        for w in rewrites {
            let (from, to) = if back { (&w.after, &w.before) } else { (&w.before, &w.after) };
            if manifest.hashes.get(&w.path) == Some(from) {
                manifest.hashes.insert(w.path.clone(), to.clone());
                changed = true;
            }
        }
        if changed {
            manifest.save(state)?;
        }
    }
    Ok(())
}

fn runs(state: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(state.join(JOURNALS)).into_iter().flatten().flatten().map(|e| e.path()).collect();
    all.sort();
    all
}

/// The newest run that is not undone, with its journal.
fn open_run(state: &Path) -> Result<Option<(PathBuf, Journal)>> {
    for run in runs(state).into_iter().rev() {
        let file = run.join("journal.json");
        if !file.exists() {
            continue; // the sort stopped before it wrote its journal: nothing had moved
        }
        let journal: Journal = serde_json::from_slice(&std::fs::read(&file).map_err(io(&file))?)
            .map_err(|e| Error::new(Kind::InvalidData, format!("unreadable journal {}: {e}", file.display())))?;
        if journal.status != "undone" {
            return Ok(Some((run, journal)));
        }
    }
    Ok(None)
}

fn locks(states: &[PathBuf]) -> Result<Vec<crate::lock::CaretakerLock>> {
    states.iter().map(|state| crate::lock::acquire(state)).collect()
}

/// The sort (21 §5) → the lines of its summary.
pub fn sort(v: &Vault, export: &str, catalogs: &[String], states: &[PathBuf], now: &DateTime) -> Result<Vec<String>> {
    let Some(first) = states.first() else { return refuse("no state folder") };
    let _held = locks(states)?;
    if let Some((run, journal)) = open_run(first)?
        && journal.status == "applying"
    {
        return refuse(format!("an earlier sort or its undo stopped half way ({}); undo it first", run.display()));
    }
    let plan = plan(v, export, catalogs)?;
    let mut lines = describe(&plan);
    if plan.moves.is_empty() {
        lines.push("nothing to sort".into());
        return Ok(lines);
    }
    let (table, broken) = link_table(v)?;
    let source = format!("{}/{SOURCE}", export.trim_matches('/'));
    let abs = |rel: &str| v.resolve(rel);
    // the journal and the copies exist before anything moves
    let run = first.join(JOURNALS).join(now.strftime("%Y%m%d-%H%M%S").to_string());
    if run.join("journal.json").exists() {
        return refuse(format!("a sort already ran this second ({}); try again", run.display()));
    }
    std::fs::create_dir_all(run.join("before")).map_err(io(&run))?;
    let mut created = BTreeSet::new();
    for (_, to) in &plan.moves {
        let mut dir = dir_of(to);
        while !dir.is_empty() && !abs(dir)?.exists() {
            created.insert(dir.to_string());
            dir = dir_of(dir);
        }
    }
    let mut journal = Journal { status: "applying".into(), moves: plan.moves.clone(), hashes: vec![], rewrites: vec![], created: created.into_iter().collect() };
    for (from, _) in &plan.moves {
        let file = abs(from)?;
        journal.hashes.push(file_sha256(&file).map_err(io(&file))?);
    }
    for rewrite in &plan.rewrites {
        let file = abs(&rewrite.path)?;
        let old = std::fs::read(&file).map_err(io(&file))?;
        if sha256_hex(&old) != rewrite.before {
            return refuse(format!("{} changed while the sort was being planned; nothing was moved, run it again", rewrite.path));
        }
        let since = std::fs::metadata(&file).and_then(|m| m.modified()).map_err(io(&file))?.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        let copy = run.join("before").join(&rewrite.path);
        std::fs::create_dir_all(copy.parent().unwrap_or(&run)).map_err(io(&copy))?;
        std::fs::write(&copy, &old).map_err(io(&copy))?;
        journal.rewrites.push(Written { path: rewrite.path.clone(), before: sha256_hex(&old), after: sha256_hex(&rewrite.bytes), mtime: (since.as_secs(), since.subsec_nanos()) });
    }
    save(&journal, &run)?;
    let done = (|| {
        for (from, to) in &plan.moves {
            rename(&abs(from)?, &abs(to)?)?;
        }
        for (rewrite, written) in plan.rewrites.iter().zip(&journal.rewrites) {
            write_keeping_time(&run, &abs(&rewrite.path)?, &written.before, &rewrite.bytes, written.mtime)?;
        }
        // folders the moves left empty; anything still in one keeps it
        for (from, _) in &plan.moves {
            let mut dir = dir_of(from);
            while dir.len() > source.len() && std::fs::remove_dir(abs(dir)?).is_ok() {
                dir = dir_of(dir);
            }
        }
        patch_manifests(states, &journal.rewrites, false)?;
        // the check: the same links, each moved file where the plan put it and still the same bytes
        let map: HashMap<&String, &String> = plan.moves.iter().map(|(from, to)| (from, to)).collect();
        let mut expected: Vec<(String, String)> = table.iter().map(|(note, file)| (note.clone(), map.get(file).map_or(file, |to| *to).clone())).collect();
        expected.sort();
        let (after, broken_after) = link_table(v)?;
        if after != expected || broken_after.len() != broken.len() {
            return refuse(format!("the links after the sort are not the links before it ({} resolved before, {} after; {} broken before, {} after)", table.len(), after.len(), broken.len(), broken_after.len()));
        }
        for ((_, to), hash) in plan.moves.iter().zip(&journal.hashes) {
            let file = abs(to)?;
            if &file_sha256(&file).map_err(io(&file))? != hash {
                return refuse(format!("{to} changed while it was moved"));
            }
        }
        Ok(())
    })();
    if let Err(e) = done {
        let undone = undo_run(v, states, &run, &mut journal);
        return refuse(format!("the sort failed and was put back ({}): {e}", if undone.is_ok() { "undo complete" } else { "UNDO INCOMPLETE, run --undo --apply" }));
    }
    journal.status = "applied".into();
    save(&journal, &run)?;
    lines.push(format!("sorted: {} files moved, {} files rewritten, {} links checked; undo with --undo --apply", plan.moves.len(), plan.rewrites.len(), table.len()));
    Ok(lines)
}

fn undo_run(v: &Vault, states: &[PathBuf], run: &Path, journal: &mut Journal) -> Result<Vec<String>> {
    let back: HashMap<String, String> = journal.moves.iter().map(|(from, to)| (to.clone(), from.clone())).collect();
    let (mut restored, mut kept, mut moved) = (0, vec![], 0);
    // a finished sort only: in the sort's own put-back a taken destination is two files at one pair, and the moves before it still go back
    if journal.status == "applied" {
        for (from, to) in &journal.moves {
            let (old, new) = (v.resolve(from)?, v.resolve(to)?);
            // every pair is looked at before anything is put back; the test of rename(), so a dangling link at an old place stops it here too
            if old.symlink_metadata().is_ok() && new.exists() && !same_file(&old, &new) {
                return refuse(format!("cannot undo: both {from} and {to} exist"));
            }
        }
        // a stop from here on leaves a run the next sort refuses
        journal.status = "applying".into();
        save(journal, run)?;
    }
    for w in &journal.rewrites {
        let file = v.resolve(&w.path)?;
        // what the sort's own stop left staged beside it goes also where nothing is rewritten again: the sort's
        // bytes, known by the hash in the journal. A staged file cut short, or somebody's file, stays
        for n in 0..STAGED_NAMES {
            clear_staged(&staged(run, &file, n), |left| sha256_hex(left) == w.after);
        }
        let now = match std::fs::read(&file) {
            Ok(now) => now,
            // gone since the sort: nothing of it to put back
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(Error::io(&e, &file)),
        };
        let hash = sha256_hex(&now);
        if hash == w.before {
            continue;
        }
        if hash == w.after {
            let copy = run.join("before").join(&w.path);
            write_keeping_time(run, &file, &w.after, &std::fs::read(&copy).map_err(io(&copy))?, w.mtime)?;
            restored += 1;
            continue;
        }
        // changed since the sort: the change stays, only the links go back
        let new = if crate::vault::is_md(&w.path) {
            match (repoint(&w.path, &String::from_utf8_lossy(&now), &back), std::str::from_utf8(&now)) {
                ((_, 0), _) => now.clone(),
                (_, Err(_)) => return refuse(format!("{} is not valid UTF-8, so its links cannot be pointed back; save it as UTF-8 and run the undo again", w.path)),
                ((text, _), Ok(_)) => text.into_bytes(),
            }
        } else {
            catalog_rewrite(&now, &back, &w.path)?.0
        };
        // no link to point back (the sort never rewrote it): the file is somebody's save and is not written again
        if new != now {
            crate::faults::at("undo_look");
            // replaced as a restore is (21 §5 step 4): the new bytes are staged first and the file is looked at last,
            // so a save made since the read above stays, and the undo stops where the same command can take it up again
            let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
            write_keeping_time(run, &file, &hash, &new, (at.as_secs(), at.subsec_nanos()))?;
        }
        kept.push(w.path.clone());
    }
    for (from, to) in &journal.moves {
        let (old, new) = (v.resolve(from)?, v.resolve(to)?);
        match (old.exists(), new.exists()) {
            (false, true) => {
                rename(&new, &old)?;
                moved += 1;
            }
            // a move stopped between its hard link and the old name's removal: two names of one file
            (true, true) if same_file(&old, &new) => {
                // set the name aside first and check what was set aside: a file put there meanwhile is never removed
                let aside = new.with_file_name(format!(".{}.undo-aside", new.file_name().unwrap_or_default().to_string_lossy()));
                rename(&new, &aside)?;
                if !same_file(&old, &aside) {
                    rename(&aside, &new)?;
                    return refuse(format!("cannot undo: {to} changed during the undo"));
                }
                std::fs::remove_file(&aside).map_err(io(&aside))?;
                moved += 1;
            }
            (true, true) => return refuse(format!("cannot undo: both {from} and {to} exist")),
            _ => {}
        }
    }
    for dir in journal.created.iter().rev() {
        let _ = std::fs::remove_dir(v.resolve(dir)?); // only when empty
    }
    patch_manifests(states, &journal.rewrites, true)?;
    journal.status = "undone".into();
    save(journal, run)?;
    let mut lines = vec![format!("undone: {moved} files moved back, {restored} files restored byte for byte")];
    if !kept.is_empty() {
        lines.push(format!("{} files were changed after the sort; their changes are kept and only their links were pointed back:", kept.len()));
        lines.extend(kept.iter().map(|path| format!("  {path}")));
    }
    Ok(lines)
}

/// Undo (21 §6) → the lines of its summary.
pub fn undo(v: &Vault, states: &[PathBuf], apply: bool) -> Result<Vec<String>> {
    let Some(first) = states.first() else { return refuse("no state folder") };
    let _held = if apply { locks(states)? } else { vec![] };
    let Some((run, mut journal)) = open_run(first)? else { return Ok(vec!["nothing to undo".into()]) };
    if !apply {
        return Ok(vec![format!(
            "undo would move {} files back and restore {} rewritten files (run {}, status {}); add --apply",
            journal.moves.len(),
            journal.rewrites.len(),
            run.file_name().unwrap_or_default().to_string_lossy(),
            journal.status
        )]);
    }
    undo_run(v, states, &run, &mut journal)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_move_never_replaces_a_file() {
        let d = tempfile::tempdir().unwrap();
        let (a, b, c) = (d.path().join("a"), d.path().join("b"), d.path().join("c"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        assert!(super::move_new(&a, &b).is_err());
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap()), ("a".into(), "b".into()));
        super::move_new(&a, &c).unwrap();
        assert!(!a.exists());
        assert_eq!(std::fs::read_to_string(&c).unwrap(), "a");
    }

    #[cfg(unix)]
    #[test]
    fn a_move_by_link_never_removes_a_replaced_source() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::write(&a, "old").unwrap();
        std::fs::hard_link(&a, &b).unwrap();
        // the source name is replaced between the link and the removal
        std::fs::remove_file(&a).unwrap();
        std::fs::write(&a, "new").unwrap();
        super::drop_old_name(&a, &b).unwrap();
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap()), ("new".into(), "old".into()));
        // still the linked file: its old name goes
        std::fs::remove_file(&a).unwrap();
        std::fs::hard_link(&b, &a).unwrap();
        super::drop_old_name(&a, &b).unwrap();
        assert!(!a.exists());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "old");
    }
}
