//! Graph deletion and orphan cleanup (12).
use crate::error::{Error, Kind, Result};
use crate::graph::{self, Graph, MENTIONS, RELATIONS, RELATION_RE, section_lines, stem, strip_md, truthy};
use crate::indexer::{Manifest, scan_notes};
use crate::text::{display, minute_stamp, split_keep_ends, strip};
use crate::vault::{Vault, get, parse, read_lenient, unreadable};
use crate::yaml::{Y, dump_flow_leaf};
use jiff::civil::DateTime;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

pub const MAX_RETRACTIONS: usize = 100;
pub const MAX_RELATION_FIXES: i64 = 200;
pub const MAX_PENDING_RETIREMENTS: usize = 200;
const MASS_DELETION_MIN: usize = 20;
const MASS_DELETION_MAX_FRACTION: f64 = 0.10;
pub const RETIRE_ORPHAN: &str = "orphaned \u{2014} no mentions or relations";
pub const RETIRE_DEAD_STUB: &str = "merge redirect target gone";
const ORPHAN_REASON: &str = "orphaned: no mentions or relations";

fn tracked(m: &Manifest) -> BTreeSet<String> {
    m.hashes.keys().chain(m.failures.keys()).cloned().collect()
}

/// deleted_notes (12 §2) → (sorted deleted paths, tracked count).
pub fn deleted_notes(v: &Vault, state_dir: &Path) -> Result<(Vec<String>, usize)> {
    let t = tracked(&Manifest::load(state_dir)?);
    if crate::guards::active() {
        crate::guards::refuse_blind(&crate::guards::blind_spots(v).0)?;
    }
    let mut present: BTreeSet<String> = scan_notes(v)?.into_keys().collect();
    if crate::switches::call_on("drawers") {
        // 24 §4 rule 2: a note that exists is present, scanned or not
        present.extend(crate::search::walk(v, None)?.into_iter().map(|(_, rel)| rel));
    }
    Ok((t.iter().filter(|p| !present.contains(*p)).cloned().collect(), t.len()))
}

pub fn suspect(deleted: usize, tracked: usize) -> bool {
    deleted >= MASS_DELETION_MIN && deleted as f64 > MASS_DELETION_MAX_FRACTION * tracked as f64
}

fn graph_notes(v: &Vault) -> Result<Vec<(std::path::PathBuf, String)>> {
    if !v.resolve("Claude/Graph")?.is_dir() {
        return Ok(vec![]);
    }
    crate::search::walk(v, Some("Claude/Graph"))
}

/// retract_deleted(limit, force) (12 §3).
pub fn retract_deleted(v: &Vault, state_dir: &Path, limit: usize, force: bool) -> Result<Value> {
    let (deleted, n_tracked) = deleted_notes(v, state_dir)?;
    if !force && suspect(deleted.len(), n_tracked) {
        return Ok(json!({"retracted_notes": 0, "removed_mentions": 0, "remaining": deleted.len(), "suspect_mass_deletion": true}));
    }
    let todo: Vec<String> = deleted.iter().take(limit).cloned().collect();
    let removed = retract_notes(v, state_dir, &todo)?;
    Ok(json!({"retracted_notes": todo.len(), "removed_mentions": removed, "remaining": deleted.len() - todo.len()}))
}

/// Removes every mention of the given notes from the entity notes and lets the manifest forget them → mentions removed.
pub fn retract_notes(v: &Vault, state_dir: &Path, todo: &[String]) -> Result<usize> {
    let db = state_dir.join("graph.db");
    let g = if db.exists() { Some(Graph::load(&db)?) } else { None };
    let mut m = Manifest::load(state_dir)?;
    let mut removed = 0;
    for note in todo {
        let entities: Vec<String> = match &g {
            Some(g) => g.note_entity_paths(note),
            None => {
                let marker = format!("[[{}|", strip_md(note));
                let mut found = Vec::new();
                for (abs, rel) in graph_notes(v)? {
                    if read_lenient(&abs)?.contains(&marker) {
                        found.push(strip_md(&rel).to_string());
                    }
                }
                found.sort();
                found
            }
        };
        for e in entities {
            match graph::remove_mention(v, &format!("{e}.md"), note) {
                Ok(true) => removed += 1,
                Ok(false) => {}
                Err(err) if err.is(Kind::VaultError) => {}
                Err(err) => return Err(err),
            }
        }
        m.hashes.shift_remove(note);
        m.failures.shift_remove(note);
    }
    if !todo.is_empty() {
        m.save(state_dir)?;
    }
    Ok(removed)
}

#[derive(Clone, PartialEq)]
enum Target {
    Gone,
    /// It is there, but it, or a note its redirect leads through, cannot be read now: nothing is known of it.
    Unread,
    Stub(Option<String>),
    Live,
}

fn status(v: &Vault, path: &str) -> Target {
    let Ok(abs) = v.resolve(&format!("{path}.md")) else { return Target::Gone };
    if !abs.is_file() {
        return if graph::away(&abs) { Target::Unread } else { Target::Gone };
    }
    let Ok(meta) = read_lenient(&abs).and_then(|t| parse(&t)) else { return Target::Unread };
    if truthy(get(&meta, "retired")) {
        Target::Gone
    } else if truthy(get(&meta, "merged_into")) {
        graph::redirect(v, path).map_or(Target::Unread, Target::Stub)
    } else {
        Target::Live
    }
}

/// How many entity notes the graph cache holds a row for (08 §4).
pub fn live_notes(v: &Vault) -> Result<usize> {
    let mut n = 0;
    for (abs, _) in graph_notes(v)? {
        n += usize::from(!frozen(&parse(&read_lenient(&abs)?)?));
    }
    Ok(n)
}

/// The entity notes whose properties cannot be read, so that they take no alias and no merge (08 §4). A note whose
/// bytes cannot be read is passed over, so that it hides no other one.
pub fn unreadable_notes(v: &Vault) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for (abs, rel) in graph_notes(v)? {
        let Ok(text) = read_lenient(&abs) else { continue };
        if unreadable(&text).unwrap_or(true) {
            out.push(rel);
        }
    }
    Ok(out)
}

/// The text of a note that is written back afterwards; None when it is not valid UTF-8, since a lenient reading drops bytes.
fn exact(abs: &Path) -> Result<Option<String>> {
    let bytes = std::fs::read(abs).map_err(|e| Error::io(&e, abs))?;
    Ok(std::str::from_utf8(&bytes).is_ok().then(|| crate::vault::lenient(bytes)))
}

fn frozen(meta: &[(Y, Y)]) -> bool {
    truthy(get(meta, "merged_into")) || truthy(get(meta, "retired"))
}

fn last_segment(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

/// repair_relations(limit, dry) (12 §4.1) → (fixed, removed).
pub fn repair_relations(v: &Vault, limit: i64, dry: bool) -> Result<(i64, i64)> {
    let (mut fixed, mut removed) = (0i64, 0i64);
    let mut memo: HashMap<String, Target> = HashMap::new();
    for (abs, rel) in graph_notes(v)? {
        if fixed + removed >= limit {
            break;
        }
        let Some(text) = exact(&abs)? else { continue };
        if frozen(&parse(&text)?) {
            continue;
        }
        let lines = split_keep_ends(&text);
        let mut out: Vec<String> = Vec::new();
        let mut changed = false;
        for line in &lines {
            let caps = RELATION_RE.captures(strip(line));
            let Some(c) = caps.filter(|_| fixed + removed < limit) else {
                out.push(line.to_string());
                continue;
            };
            let target = strip(&c[2]).to_string();
            let st = memo.entry(target.clone()).or_insert_with(|| status(v, &target)).clone();
            match st {
                Target::Live | Target::Unread => out.push(line.to_string()),
                Target::Stub(Some(canon)) => {
                    let new = format!("- {} [[{canon}|{}]]\n", &c[1], last_segment(&canon));
                    if out.contains(&new) || lines.contains(&new.as_str()) {
                        removed += 1;
                    } else {
                        out.push(new);
                        fixed += 1;
                    }
                    changed = true;
                }
                Target::Stub(None) | Target::Gone => {
                    removed += 1;
                    changed = true;
                }
            }
        }
        if changed && !dry {
            v.write(&rel, &out.concat(), true, false)?;
        }
    }
    Ok((fixed, removed))
}

/// retire_note(rel, now, reason) (12 §5).
pub fn retire_note(v: &Vault, rel: &str, now: &DateTime, reason: &str) -> Result<()> {
    let text = v.read(rel)?;
    let mut meta = parse(&text)?;
    graph::set_key(&mut meta, "retired", Y::Str(minute_stamp(now)));
    let summary = graph::entity_summary(&text);
    let mut out = format!("---\n{}---\n\n# {}\n\n", dump_flow_leaf(&meta), stem(rel));
    if !summary.is_empty() {
        out.push_str(&format!("{summary}\n\n"));
    }
    out.push_str(&format!("Retired: {reason}.\n"));
    v.write(rel, &out, true, false)?;
    Ok(())
}

/// flatten_stubs(now, dry) (12 §4.2) → (flattened, retired_stubs).
pub fn flatten_stubs(v: &Vault, now: &DateTime, dry: bool) -> Result<(i64, i64)> {
    let (mut flattened, mut retired) = (0, 0);
    for (abs, rel) in graph_notes(v)? {
        let Some(text) = exact(&abs)? else { continue };
        let mut meta = parse(&text)?;
        if !truthy(get(&meta, "merged_into")) || truthy(get(&meta, "retired")) {
            continue;
        }
        let target = get(&meta, "merged_into").map(display).unwrap_or_default();
        let fin = match status(v, &target) {
            Target::Live | Target::Unread => continue,
            Target::Stub(end) => end,
            Target::Gone => None,
        };
        match (fin, dry) {
            (Some(_), true) => flattened += 1,
            (None, true) => retired += 1,
            (Some(f), false) => {
                graph::set_key(&mut meta, "merged_into", Y::Str(f.clone()));
                let out = format!("---\n{}---\n\n# {}\n\nMerged into [[{}]].\n", dump_flow_leaf(&meta), stem(&rel), last_segment(&f));
                v.write(&rel, &out, true, false)?;
                flattened += 1;
            }
            (None, false) => {
                retire_note(v, &rel, now, RETIRE_DEAD_STUB)?;
                retired += 1;
            }
        }
    }
    Ok((flattened, retired))
}

/// find_orphans (12 §6).
pub fn find_orphans(v: &Vault) -> Result<Vec<Value>> {
    let mut inbound: BTreeSet<String> = BTreeSet::new();
    let mut cands: Vec<(String, String, String, bool)> = Vec::new();
    for (abs, rel) in graph_notes(v)? {
        let text = read_lenient(&abs)?;
        for line in section_lines(&text, RELATIONS) {
            if let Some(c) = RELATION_RE.captures(strip(line)) {
                inbound.insert(strip(&c[2]).to_string());
            }
        }
        let meta = parse(&text)?;
        // retiring writes the frontmatter anew
        if frozen(&meta) || unreadable(&text)? {
            continue;
        }
        let ty = match get(&meta, "entity") {
            t if truthy(t) => display(t.unwrap_or(&Y::Null)),
            _ => "topic".into(),
        };
        let supported = !section_lines(&text, MENTIONS).is_empty() || !section_lines(&text, RELATIONS).is_empty();
        cands.push((strip_md(&rel).to_string(), stem(&rel).to_string(), ty, supported));
    }
    Ok(cands
        .into_iter()
        .filter(|(p, _, _, supported)| !supported && !inbound.contains(p))
        .map(|(path, name, ty, _)| json!({"path": path, "name": name, "type": ty, "reason": ORPHAN_REASON}))
        .collect())
}

/// update_retirement_proposals(block, orphans, limit) (12 §6).
pub fn update_retirement_proposals(block: &mut Map<String, Value>, orphans: &[Value], limit: usize) -> Vec<Value> {
    let live: BTreeSet<&str> = orphans.iter().filter_map(|o| o["path"].as_str()).collect();
    let mut pending: Vec<Value> = block
        .get("pending_retirements")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter(|p| p["path"].as_str().is_some_and(|x| live.contains(x))).cloned().collect())
        .unwrap_or_default();
    for o in orphans {
        if pending.len() >= limit {
            break;
        }
        if !pending.iter().any(|p| p["path"] == o["path"]) {
            pending.push(o.clone());
        }
    }
    block.insert("pending_retirements".into(), Value::Array(pending.clone()));
    pending
}

/// apply_retirements(paths, now) (12 §6).
pub fn apply_retirements(v: &Vault, state_dir: &Path, paths: Option<&[String]>, now: &DateTime) -> Result<Value> {
    let mut retired: Vec<String> = Vec::new();
    for o in find_orphans(v)? {
        let p = o["path"].as_str().unwrap_or_default().to_string();
        if paths.is_some_and(|keep| !keep.contains(&p)) {
            continue;
        }
        retire_note(v, &format!("{p}.md"), now, RETIRE_ORPHAN)?;
        retired.push(p);
    }
    if !retired.is_empty() {
        graph::rebuild(v, &state_dir.join("graph.db"))?;
    }
    retired.sort();
    Ok(json!({"retired": retired}))
}

/// apply_repairs(now, force) (12 §7).
pub fn apply_repairs(v: &Vault, state_dir: &Path, now: &DateTime, force: bool) -> Result<Value> {
    let ret = retract_deleted(v, state_dir, MAX_RETRACTIONS, force)?;
    let (fixed, removed) = repair_relations(v, MAX_RELATION_FIXES, false)?;
    let (flattened, retired_stubs) = flatten_stubs(v, now, false)?;
    let n = |k: &str| ret[k].as_i64().unwrap_or(0);
    if n("removed_mentions") + n("retracted_notes") + fixed + removed + flattened + retired_stubs > 0 {
        graph::rebuild(v, &state_dir.join("graph.db"))?;
    }
    Ok(json!({
        "retract": ret,
        "relations": {"fixed": fixed, "removed": removed},
        "stubs": {"flattened": flattened, "retired_stubs": retired_stubs},
    }))
}

/// prune_checked_hash(block, live) (12 §8).
pub fn prune_checked_hash(block: &mut Map<String, Value>, live: &BTreeSet<String>) -> usize {
    let Some(Value::Object(checked)) = block.get_mut("checked_hash") else { return 0 };
    let before = checked.len();
    checked.retain(|k, _| live.contains(k));
    before - checked.len()
}

/// The report-only CLI view: {deleted_notes, orphans}.
pub fn report(v: &Vault, state_dir: &Path) -> Result<Value> {
    Ok(json!({"deleted_notes": deleted_notes(v, state_dir)?.0, "orphans": find_orphans(v)?}))
}
