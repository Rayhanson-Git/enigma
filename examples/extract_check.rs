//! The measuring run for the extraction instructions (06 §5.3, 27 §6), on a vault COPY: re-read packs go through
//! an instructions file by the sealed Claude lane, each reply is applied to the copy's graph as the night would,
//! and what that added is written down. The terminal gets counts and hashes only; OUT holds names and is private.
//! Usage: extract_check list VAULT
//!        extract_check run VAULT STATE INSTRUCTIONS OUT PACK...     (PACK: the 16 hex characters `list` prints)
//!        extract_check replay VAULT SAVED OUT PACK...     (no call: applies the replies a `run` saved in SAVED)
use enigma_mcp::extractor::{Cli, Complete, ENTITY_TYPES, coerce};
use enigma_mcp::passages::kind;
use enigma_mcp::store::sha256_hex;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn short(text: &str) -> String {
    sha256_hex(text.as_bytes())[..16].to_string()
}

/// The entity notes of the copy, as paths below the vault.
fn graph(root: &Path) -> BTreeSet<String> {
    walkdir::WalkDir::new(root.join("Claude/Graph"))
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file() && e.file_name().to_string_lossy().ends_with(".md"))
        .filter_map(|e| e.path().strip_prefix(root).ok().map(|p| p.to_string_lossy().into_owned()))
        .collect()
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v = Vault::open(Path::new(a.get(1).ok_or("usage: extract_check list VAULT | run VAULT STATE INSTRUCTIONS OUT PACK... | replay VAULT SAVED OUT PACK...")?))?;
    let packs = enigma_mcp::stages::packs(&v)?;
    let text_of = |rel: &str| std::fs::read_to_string(v.root.join(rel)).ok();
    if a[0] == "list" {
        for (id, note, body) in &packs {
            println!("{} {} {} {}", short(id), kind(note, text_of(note).as_deref()).name(), body.len(), short(body));
        }
        return Ok(());
    }
    let replay = a[0] == "replay";
    if a.len() < if replay { 4 } else { 5 } {
        return Err("usage: extract_check list VAULT | run VAULT STATE INSTRUCTIONS OUT PACK... | replay VAULT SAVED OUT PACK...".into());
    }
    let (out, first) = if replay { (Path::new(&a[3]), 4) } else { (Path::new(&a[4]), 5) };
    // a replay builds no lane, so it cannot make a call
    let template = if replay { String::new() } else { std::fs::read_to_string(&a[3])? };
    let lane = if replay {
        None
    } else {
        let (head, rest) = template.split_once("{path}").ok_or("the instructions have no {path}")?;
        let (mid, tail) = rest.split_once("{content}").ok_or("the instructions have no {content}")?;
        // the owner's recorded no closes this door too (27 §2)
        if enigma_mcp::switches::Switches::load(Path::new(&a[2])).no_cloud() {
            return Err(enigma_mcp::extractor::REFUSED.into());
        }
        let cli = Cli::for_lane("claude", Path::new(&a[2]))?;
        if !cli.sealed() {
            return Err("the seal is off: no unsealed call reads a note".into());
        }
        Some((cli, head, mid, tail))
    };
    std::fs::create_dir_all(out)?;
    let (mut entities, mut added, mut off_list, mut failed) = (0, 0, 0, 0);
    for want in &a[first..] {
        let Some((_, note, body)) = packs.iter().find(|(id, _, _)| short(id) == *want) else { return Err(format!("no pack {want}").into()) };
        let reply = match &lane {
            None => {
                let saved: Value = serde_json::from_str(&std::fs::read_to_string(Path::new(&a[2]).join(format!("{want}.json")))?)?;
                json!({"entities": saved["entities"], "relations": saved.get("relations").cloned().unwrap_or_else(|| json!([]))})
            }
            Some((cli, head, mid, tail)) => match cli.complete_json(&[head, note.as_str(), mid, body, tail].concat()) {
                Ok(reply) => reply,
                Err(e) => {
                    failed += 1;
                    println!("{want} failed: {:?}", e.kind);
                    continue;
                }
            },
        };
        // the types as the model wrote them: one outside the list is left out (06 §5.2)
        let raw_types: Vec<String> = reply["entities"].as_array().into_iter().flatten().map(|e| e["type"].as_str().unwrap_or("").trim().to_lowercase()).collect();
        let x = coerce(&reply);
        let before = graph(&v.root);
        enigma_mcp::graph::apply(&v, note, &x, &enigma_mcp::text::now())?;
        let new: Vec<String> = graph(&v.root).difference(&before).cloned().collect();
        // a mention line links the note by its path without `.md` (05 §2.8)
        let link = format!("[[{}|", note.strip_suffix(".md").unwrap_or(note));
        let links: Vec<bool> = new.iter().map(|rel| text_of(rel).is_some_and(|t| t.contains(&link))).collect();
        let off = raw_types.iter().filter(|t| !ENTITY_TYPES.contains(&t.as_str())).count();
        entities += x.entities.len();
        added += new.len();
        off_list += off;
        println!("{want} entities {} new {} off-list types {off}", x.entities.len(), new.len());
        let record: Value = json!({"pack": want, "kind": kind(note, text_of(note).as_deref()).name(), "chars": body.len(), "raw_types": raw_types,
            "entities": x.entities.iter().map(|e| json!({"name": e.name, "type": e.ty, "aliases": e.aliases, "summary": e.summary})).collect::<Vec<_>>(),
            "relations": x.relations.iter().map(|r| json!({"from": r.from, "from_type": r.from_type, "rel": r.rel, "to": r.to, "to_type": r.to_type})).collect::<Vec<_>>(),
            "new": new, "links_source": links});
        std::fs::write(out.join(format!("{want}.json")), enigma_mcp::json::indented(&record))?;
        std::fs::write(out.join(format!("{want}.txt")), body)?;
    }
    println!("packs {} failed {failed} entities {entities} new entity notes {added} off-list types {off_list}", a.len() - first);
    Ok(())
}
