//! Exit test 8 of V3 (27 §4) on the vault copy: a question made from the words of a media file's exchange must
//! bring back that exact file in the top 10. Today's media search (own vectors) against the V3 one (own vector or
//! exchange). Prints counts only. Usage: media_check VAULT STATE (ENIGMA_EG2_* set).
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::lane::{is_media, snapshot};
use enigma_mcp::media_map::{self, MediaHit};
use enigma_mcp::passages::{Kind, kind, split};
use enigma_mcp::vault::Vault;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, st) = (Path::new(&a[0]), Path::new(&a[1]));
    let v = Vault::open(vault)?;
    let chats: Vec<(String, String)> = enigma_mcp::search::walk(&v, None)?
        .into_iter()
        .filter_map(|(abs, rel)| std::fs::read_to_string(abs).ok().map(|t| (rel, t)))
        .filter(|(rel, t)| kind(rel, Some(t)) == Kind::Chat)
        .collect();
    let rows = snapshot(st)?;
    let files: HashSet<String> = rows.iter().filter(|r| is_media(&r.kind)).map(|r| r.path.clone()).collect();
    let parents = media_map::parents(&chats, &files);
    let texts: HashMap<&str, &str> = chats.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(st, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    let mut tally: BTreeMap<String, [usize; 3]> = BTreeMap::new(); // kind → [questions, today top 10, V3 top 10]
    let none: HashMap<String, media_map::Parent> = HashMap::new();
    for (file, (chat, anchor)) in parents.iter().take(400) {
        let Some(text) = texts.get(chat.as_str()) else { continue };
        let Some(p) = split(chat, text, enigma_mcp::night_embed::MAX_CHARS).into_iter().find(|p| p.anchor == *anchor) else { continue };
        let said: String = p.text.lines().find(|l| l.starts_with("User: ")).unwrap_or(&p.text).trim_start_matches("User: ").split_whitespace().take(12).collect::<Vec<_>>().join(" ");
        if said.split_whitespace().count() < 4 {
            continue;
        }
        let Ok((model, q)) = helper::query_embedding(st, &said, Duration::from_secs(10)) else { continue };
        let kind = rows.iter().find(|r| &r.path == file && is_media(&r.kind)).map_or("?", |r| r.kind.as_str()).to_string();
        let top = |hits: Vec<MediaHit>| hits.iter().take(10).any(|x| &x.file == file);
        // today: own vectors only (every file its own parent, so no exchange score joins in)
        // the same files as V3 ranks (those with a parent), each scored by its own vector only
        let own_only: HashMap<String, media_map::Parent> = parents.keys().map(|f| (f.clone(), (String::new(), String::new()))).collect();
        let today = top(media_map::rank(&rows, &model, &q, if none.is_empty() { &own_only } else { &none }, |_| true));
        let v3 = top(media_map::rank(&rows, &model, &q, &parents, |r| r.kind != enigma_mcp::lane::KEY)); // search_keys off, its default
        let t = tally.entry(kind).or_default();
        t[0] += 1;
        t[1] += usize::from(today);
        t[2] += usize::from(v3);
    }
    h.stop();
    for (kind, [n, today, v3]) in tally {
        println!("{kind}: {n} questions; exact file in top 10: today {today} ({}%), V3 {v3} ({}%)", today * 100 / n.max(1), v3 * 100 / n.max(1));
    }
    Ok(())
}
