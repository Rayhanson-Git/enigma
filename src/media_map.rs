//! Media found by meaning and by their exchange (27 §4).
use crate::gate::Released;
use crate::lane::{Vec32, is_media};
use crate::vault::Vault;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static ASSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[asset: [a-z][a-z0-9+.-]*://([^\]\s]+)\]").expect("static regex"));
/// A line that is one JSON object holding `"asset_pointer": "{scheme}://{id}"`: the export's record of a recorded turn (36 §5.2).
static RECORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^\{.*"asset_pointer"\s*:\s*"[a-z][a-z0-9+.-]*://([^"\s]+)".*\}[ \t]*\r?$"#).expect("static regex"));
const MIN_ID: usize = 8;

/// A media file's parent: (chat, anchor) (27 §4 step 1).
pub type Parent = (String, String);
/// A parent with the byte place in the chat of the pointer or link that names the file.
pub type Place = (Parent, usize);

/// Parents of the given media files among the chats: an asset pointer first, else the first markdown link.
pub fn parents<'c>(chats: impl IntoIterator<Item = &'c (String, String)>, files: &HashSet<String>) -> HashMap<String, Parent> {
    found(chats, files, false).into_iter().map(|(file, (parent, _))| (file, parent)).collect()
}

/// Where each file is named for the transcript step (36 §5.2): as its parent, with the byte place in the chat, and
/// with the export's record of a recorded turn counted after an asset pointer and before a link.
pub fn places<'c>(chats: impl IntoIterator<Item = &'c (String, String)>, files: &HashSet<String>) -> HashMap<String, Place> {
    found(chats, files, true)
}

fn found<'c>(chats: impl IntoIterator<Item = &'c (String, String)>, files: &HashSet<String>, records: bool) -> HashMap<String, Place> {
    let names: Vec<(&str, &String)> = files.iter().map(|f| (f.rsplit('/').next().unwrap_or(f), f)).collect();
    let (mut by_pointer, mut by_record, mut by_link): (HashMap<String, Place>, HashMap<String, Place>, HashMap<String, Place>) = Default::default();
    // 36 §2.5: a transcript links its clips and is no clip's conversation
    for (rel, text) in chats.into_iter().filter(|(rel, _)| crate::transcripts::chat_of(rel).is_none()) {
        let units = crate::passages::raw_units(rel, text, crate::night_embed::MAX_CHARS);
        let unit_at = |at: usize| units.iter().rev().find(|u| u.1 <= at).map(|u| u.0.clone());
        let pointers = ASSET.captures_iter(text).map(|c| (c, false));
        let records = RECORD.captures_iter(text).filter(|_| records).map(|c| (c, true));
        for (c, record) in pointers.chain(records) {
            let id = &c[1];
            let id = id.rsplit('/').next().unwrap_or(id);
            if id.len() < MIN_ID {
                continue;
            }
            let at = c.get(0).map_or(0, |m| m.start());
            for (name, file) in names.iter().filter(|(n, _)| n.starts_with(id)) {
                let _ = name;
                if let Some(anchor) = unit_at(at) {
                    if record { &mut by_record } else { &mut by_pointer }.entry((*file).clone()).or_insert(((rel.clone(), anchor), at));
                }
            }
        }
        for (at, file) in crate::attachments::links_in(rel, text, files) {
            if let Some(anchor) = unit_at(at) {
                by_link.entry(file).or_insert(((rel.clone(), anchor), at));
            }
        }
    }
    by_link.extend(by_record);
    by_link.extend(by_pointer); // a pointer names the exact exchange: it wins
    by_link
}

/// A ranked media file.
#[derive(Debug, Clone)]
pub struct MediaHit {
    pub file: String,
    pub kind: String,
    pub score: f32,
    /// The file's own vector score: orders files that share an exchange (27 §4 step 2).
    pub own: f32,
    pub parent: Parent,
}

fn base(anchor: &str) -> &str {
    anchor.split('.').next().unwrap_or(anchor)
}

/// rank(rows, model, query, parents, keep) (27 §4 step 2): each file by the best of its own vector and its exchange; `keep` picks the rows that may score.
pub fn rank(rows: &[Vec32], model: &str, q: &[f32], parents: &HashMap<String, Parent>, keep: impl Fn(&Vec32) -> bool) -> Vec<MediaHit> {
    let n = q.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
    let q: Vec<f32> = q.iter().map(|x| x / n).collect();
    let dot = |v: &[f32]| v.iter().zip(&q).map(|(a, b)| a * b).sum::<f32>();
    let wanted: HashSet<(&str, &str)> = parents.values().map(|(c, a)| (c.as_str(), a.as_str())).collect();
    // every media file with a row of any model: one whose own vector is of another model still scores by its exchange
    let mut kinds: HashMap<&str, &str> = HashMap::new();
    let mut own: HashMap<&str, (f32, &str)> = HashMap::new();
    let mut exchange: HashMap<(&str, &str), f32> = HashMap::new();
    for r in rows.iter().filter(|r| keep(r)) {
        if is_media(&r.kind) {
            kinds.entry(r.path.as_str()).or_insert(r.kind.as_str());
        }
        if r.model != model || r.vector.len() != q.len() {
            continue;
        }
        let s = dot(&r.vector);
        if is_media(&r.kind) {
            let e = own.entry(r.path.as_str()).or_insert((s, r.kind.as_str()));
            if s > e.0 {
                *e = (s, r.kind.as_str());
            }
        } else if wanted.contains(&(r.path.as_str(), base(&r.anchor))) {
            let e = exchange.entry((r.path.as_str(), base(&r.anchor))).or_insert(s);
            *e = e.max(s);
        }
    }
    let mut hits: Vec<MediaHit> = kinds
        .into_iter()
        .filter_map(|(file, kind)| {
            let parent = parents.get(file)?.clone();
            let mine = own.get(file).copied();
            let around = exchange.get(&(parent.0.as_str(), parent.1.as_str())).copied();
            if mine.is_none() && around.is_none() {
                return None;
            }
            let (own, kind) = mine.unwrap_or((f32::MIN, kind));
            Some(MediaHit { file: file.into(), kind: kind.into(), score: own.max(around.unwrap_or(f32::MIN)), own, parent })
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| b.own.total_cmp(&a.own)).then_with(|| a.file.cmp(&b.file)));
    hits
}

/// Is a file flagged (27 §4 step 3)? A picture is, unless the upload gate has released its bytes (27 §7.3).
/// `released` is None for a hit the search will not return: its picture is not asked.
pub fn flagged(v: &Vault, released: Option<&Released>, hit: &MediaHit) -> bool {
    hit.kind == "image" && !released.is_some_and(|set| crate::gate::leaves(set, v, &hit.file))
}

/// Is it a sound file of the vault (27 §4 step 3)? A film found by its sound track has kind audio and is none; a link is
/// judged by what it leads to.
fn is_sound(v: &Vault, rel: &str) -> bool {
    use crate::media::{Type, media_type};
    v.resolve(rel).is_ok_and(|real| real.is_file() && media_type(&real.to_string_lossy()) == Some(Type::Audio))
}

/// A media hit as search returns it: the conversation, its anchor, the kind, and the file unless flagged, a picture's
/// or a sound file's with its whole path too (27 §4 step 3).
pub fn render(v: &Vault, released: Option<&Released>, hit: &MediaHit, excerpt: String) -> Value {
    let mut hit_json = json!({"path": hit.parent.0, "excerpt": excerpt, "anchors": [hit.parent.1], "media": hit.kind});
    if !flagged(v, released, hit) {
        hit_json["file"] = json!(hit.file);
        if hit.kind == "image" || is_sound(v, &hit.file) {
            hit_json["open"] = json!(v.root.join(&hit.file).to_string_lossy()); // whole: an agent need not know the vault's folder
        }
    }
    hit_json
}
