//! Exit tests of release V2 that run on a clone of the vault copy (2, 3, 4, 9, 11, 12). Prints counts and yes/no
//! only, never note text or a question. Usage: v2_rehearsal VAULT STATE QUESTIONS (ENIGMA_EG2_* set, 19 §3.1).
//! VAULT and STATE must be a disposable clone: test 9 and 11 change them and put them back.
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::search::{Hints, hybrid_with};
use enigma_mcp::vault::Vault;
use enigma_mcp::{cleanup, guards, notes, reader, shed};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn switches(state: &Path, v: Value) -> Res<()> {
    std::fs::write(state.join("switches.json"), v.to_string())?;
    guards::refresh(state);
    Ok(())
}

fn search(v: &Vault, st: &Path, emb: &Bge, q: &str, hints: &Hints) -> Res<Vec<Value>> {
    Ok(guards::with_notice(hybrid_with(v, st, emb, q, None, None, 10, hints)?))
}

fn report(name: &str, pass: bool, detail: String) {
    println!("{} {name}: {detail}", if pass { "PASS" } else { "FAIL" });
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, st, questions) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]));
    let v = Vault::open(vault)?;
    let emb = Bge::load()?;
    let qs: Vec<Value> = std::fs::read_to_string(questions)?.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>()?;
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(st, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    switches(st, json!({"search_lane": "on"}))?;
    let none = Hints::default();

    // 2: a deep chat question comes back with an anchor; the anchor reads short with a next offset; a 30 KB note reads whole
    let (mut anchored, mut tried, mut read_ok, mut longest) = (0, 0, 0, 0usize);
    for q in qs.iter().filter(|q| q["set"] == "known-chat").take(40) {
        tried += 1;
        let hits = search(&v, st, &emb, q["query"].as_str().unwrap_or(""), &none)?;
        if let Some(hit) = hits.iter().find(|h| h["path"] == q["path"] && h.get("anchors").is_some()) {
            anchored += 1;
            let anchor = hit["anchors"][0].as_str().unwrap_or("");
            let text = reader::read(&v, hit["path"].as_str().unwrap_or(""), Some(anchor), None)?;
            let body = text.rsplit_once("\n[truncated").map_or(text.as_str(), |(b, _)| b);
            longest = longest.max(body.chars().count());
            if body.chars().count() <= reader::LIMIT {
                read_ok += 1;
            }
        }
    }
    // a check that ran on nothing is not a pass
    report("2a deep chat hits carry anchors", tried > 0 && anchored * 2 >= tried, format!("{anchored} of {tried} known-chat questions found the right chat with an anchor"));
    report("2b anchor reads are bounded", anchored > 0 && read_ok == anchored, format!("{read_ok} of {anchored} reads at most 8,000 characters (longest {longest}; under 10,000 tokens)"));
    let big = enigma_mcp::search::walk(&v, None)?.into_iter().find(|(abs, rel)| {
        std::fs::metadata(abs).is_ok_and(|m| m.len() >= 30_000 && m.len() < 60_000) && enigma_mcp::passages::kind(rel, None) == enigma_mcp::passages::Kind::Note
    });
    if let Some((abs, rel)) = big {
        let whole = reader::read(&v, &rel, None, None)?;
        report("2c a 30 KB note reads whole by path", whole == v.read(&rel)?, format!("{} bytes", std::fs::metadata(abs)?.len()));
    }

    // 3: a note written now is found by keyword and by meaning; a deleted one is gone
    let rel = "Claude/Inbox/zz-v2-rehearsal-note.md";
    std::fs::write(vault.join(rel), "# Rehearsal\n\nThe quartermaster counted seventeen brass lanterns in the lighthouse storeroom.\n")?;
    let by_word = search(&v, st, &emb, "quartermaster lanterns", &none)?.iter().any(|h| h["path"] == rel);
    let by_meaning = search(&v, st, &emb, "how many lamps were stored at the lighthouse", &none)?.iter().any(|h| h["path"] == rel);
    std::fs::remove_file(vault.join(rel))?;
    let gone = !search(&v, st, &emb, "quartermaster lanterns", &none)?.iter().any(|h| h["path"] == rel);
    report("3 fresh and deleted notes", by_word && by_meaning && gone, format!("keyword {by_word}, meaning {by_meaning}, deleted absent {gone}"));

    // 12: scope=media gives conversations and anchors, never a file path
    let media = search(&v, st, &emb, "a photo of a building at night", &Hints { scope: Some("media".into()), ..Default::default() })?;
    let paths_ok = media.iter().all(|h| h["path"].as_str().is_some_and(|p| p.ends_with(".md")) && h.get("anchors").is_some());
    let no_file = !serde_json::to_string(&media)?.contains("\"path\":\"") || paths_ok;
    report("12 scope=media", !media.is_empty() && paths_ok && no_file, format!("{} conversation(s), all with anchors and note paths", media.len()));

    // 4: with the model server stopped, search still answers and says it fell back
    h.stop();
    let hits = search(&v, st, &emb, "lighthouse", &none)?;
    let said = hits.first().and_then(|f| f["notice"].as_str()).is_some_and(|n| n.contains("not used"));
    report("4 fallback without the model server", !hits.is_empty() && said, format!("{} hits, notice {said}", hits.len()));

    // 9: one unreadable note and one not-downloaded note
    switches(st, json!({"search_lane": "off", "guards": "on"}))?;
    let walked = enigma_mcp::search::walk(&v, Some("Claude/Sessions"))?;
    let (lock_abs, _) = walked.first().ok_or("no session note")?.clone();
    let m = enigma_mcp::indexer::Manifest::load(st)?;
    let tracked = m.hashes.keys().find(|p| p.starts_with("Claude/Inbox/") && vault.join(p).is_file()).ok_or("no tracked inbox note")?.clone();
    let tracked_abs = vault.join(&tracked);
    let parked = vault.join(format!("{tracked}.parked-by-rehearsal"));
    let holder = tracked_abs.with_file_name(format!(".{}.icloud", tracked_abs.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::rename(&tracked_abs, &parked)?;
    std::fs::write(&holder, "placeholder")?;
    #[cfg(unix)]
    let mode = |m: u32| std::fs::set_permissions(&lock_abs, std::os::unix::fs::PermissionsExt::from_mode(m));
    // shortcut: Windows has no mode bits, so the unreadable-note case is not rehearsed there; it is a Mac rehearsal tool
    #[cfg(not(unix))]
    let mode = |_: u32| -> std::io::Result<()> {
        let _ = &lock_abs;
        Ok(())
    };
    mode(0o000)?;
    let s_hits = search(&v, st, &emb, "lighthouse", &none);
    let tasks = notes::list_tasks(&v, false, None).map(guards::with_notice_item);
    let deleted = cleanup::deleted_notes(&v, st).map(|d| d.0.len());
    mode(0o600)?;
    std::fs::remove_file(&holder)?;
    std::fs::rename(&parked, &tracked_abs)?;
    let ok9 = s_hits.as_ref().is_ok_and(|h| !h.is_empty()) && tasks.as_ref().is_ok_and(|t| t.last().is_some_and(|l| l.get("notice").is_some())) && deleted.as_ref().is_ok_and(|d| *d == 0);
    report("9 guards", ok9, format!("search answered {}, tasks notice {}, deleted {:?}", s_hits.is_ok(), tasks.as_ref().is_ok_and(|t| t.last().is_some_and(|l| l.get("notice").is_some())), deleted.ok()));

    // 11: drawers, the attended retraction and its undo
    switches(st, json!({"drawers": "on"}))?;
    let counts = shed::drawers(&v, st)?;
    let total: u64 = counts["drawers"].as_object().map(|o| o.values().filter_map(Value::as_u64).sum()).unwrap_or(0);
    let list: Vec<String> = counts["reclassified"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    let expect = st.join("rehearsal-expect.txt");
    std::fs::write(&expect, list.join("\n"))?;
    let before: Vec<Vec<u8>> = ["manifest.json", "graph.db"].iter().map(|f| std::fs::read(st.join(f)).unwrap_or_default()).collect();
    let r = shed::retract(&v, st, &expect, true)?;
    let after_deleted = cleanup::deleted_notes(&v, st)?.0.len();
    shed::undo(&v, st, true)?;
    let restored = ["manifest.json", "graph.db"].iter().map(|f| std::fs::read(st.join(f)).unwrap_or_default()).collect::<Vec<_>>() == before;
    report(
        "11 drawers and retraction",
        total == counts["files"].as_u64().unwrap_or(0) && after_deleted == 0 && restored,
        format!("{} files in drawers {}, {} reclassified, {} mentions retracted, next night deleted {after_deleted}, undo restored {restored}", total, counts["drawers"], list.len(), r["removed_mentions"]),
    );
    let _ = std::fs::remove_file(st.join("switches.json"));
    Ok(())
}
