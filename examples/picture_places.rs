//! Where the vault's pictures stand in its chats, by the same function the hearing step places a clip with
//! (36 §5.2): the count that says how many pictures a picture note could ever hold. Prints counts only.
//! Usage: picture_places VAULT [LIST]. LIST is a file of vault paths, one a line: the same counts for those alone.
use enigma_mcp::media::{Type, media_type};
use enigma_mcp::media_map::places;
use enigma_mcp::passages::{Kind, kind};
use enigma_mcp::vault::Vault;
use std::collections::{HashMap, HashSet};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Res<()> {
    let vault = std::env::args().nth(1).ok_or("usage: picture_places VAULT")?;
    let v = Vault::open(std::path::Path::new(&vault))?;
    let chats: Vec<(String, String)> = enigma_mcp::search::walk(&v, None)?
        .into_iter()
        .filter_map(|(abs, rel)| enigma_mcp::vault::read_lenient(&abs).ok().map(|text| (rel, text)))
        .filter(|(rel, text)| kind(rel, Some(text)) == Kind::Chat)
        .collect();
    let listed: Option<HashSet<String>> = std::env::args().nth(2).map(std::fs::read_to_string).transpose()?.map(|list| list.lines().map(str::to_string).collect());
    let pictures: HashSet<String> = enigma_mcp::search::walk_files(&v, None, false)?
        .into_iter()
        .map(|(_, rel)| rel)
        .filter(|rel| media_type(rel) == Some(Type::Image) && listed.as_ref().is_none_or(|list| list.contains(rel)))
        .collect();
    let placed = places(&chats, &pictures);
    // a picture is written under its exchange's own number, so only a plain anchor can hold one
    let plain = |anchor: &str| anchor.strip_prefix('t').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let texts: HashMap<&str, &str> = chats.iter().map(|(rel, text)| (rel.as_str(), text.as_str())).collect();
    let (mut numbered, mut head, mut other) = (0, 0, 0);
    let mut by_role: HashMap<&str, usize> = HashMap::new();
    let mut per_chat: HashMap<&str, usize> = HashMap::new();
    for ((chat, anchor), at) in placed.values() {
        if anchor == "head" {
            head += 1;
            continue;
        }
        if !plain(anchor) {
            other += 1;
            continue;
        }
        numbered += 1;
        *per_chat.entry(chat.as_str()).or_default() += 1;
        // the role of the turn the picture stands in: the last turn heading at or before its place
        let text = texts[chat.as_str()];
        let before = text.get(..*at).unwrap_or(text);
        let role = before
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("### ").and_then(|rest| rest.split_once(". ")).map(|(_, rest)| rest))
            .map_or("no heading", |rest| if rest.starts_with("User") { "User" } else if rest.starts_with("Assistant") { "Assistant" } else { "another role" });
        *by_role.entry(role).or_default() += 1;
    }
    // how many pictures more than one chat names: each chat asked by itself
    let mut named_by: HashMap<String, usize> = HashMap::new();
    for chat in &chats {
        for file in places(std::iter::once(chat), &pictures).into_keys() {
            *named_by.entry(file).or_default() += 1;
        }
    }
    let mut roles: Vec<(&str, usize)> = by_role.into_iter().collect();
    roles.sort();
    println!("chats: {} | pictures: {}", chats.len(), pictures.len());
    println!("named in no chat: {}", pictures.len() - placed.len());
    println!("in a chat's head: {head} | at an anchor that is no plain number: {other} | in a numbered turn: {numbered}");
    println!("in a numbered turn, by the role of the turn: {roles:?}");
    println!("chats with a picture in a numbered turn: {} | the most in one chat: {}", per_chat.len(), per_chat.values().max().copied().unwrap_or(0));
    println!("pictures that more than one chat names: {}", named_by.values().filter(|n| **n > 1).count());
    Ok(())
}
