//! acceptance/toolshed.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use enigma_mcp::search_check::Shape;
use std::collections::HashSet;
use serde_json::{Value, json};

fn set(f: &Fix, sw: Value) {
    std::fs::write(f.rig.state.join("switches.json"), common::lite_with(sw).to_string()).unwrap();
}

fn strip_why(hits: &[Value]) -> Vec<Value> {
    hits.iter().map(|h| h.as_object().unwrap().iter().filter(|(k, _)| *k != "why").map(|(k, v)| (k.clone(), v.clone())).collect()).collect()
}

fn whys(hits: &[Value]) -> Vec<Vec<String>> {
    hits.iter().map(|h| h["why"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()).collect()
}

/// A chat the night read and a note it never read, both about freight.
fn fix() -> Fix {
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates for the harbour pilot\n")]);
    f.serve();
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f
}

#[test]
fn toolshed_ts_01_and_02() {
    let f = fix();
    set(&f, json!({"search_lane": "on"}));
    let off = f.search("harbour pilot freight", None);
    assert!(off.iter().all(|h| h.get("why").is_none()), "{off:?}");
    set(&f, json!({"search_lane": "on", "router": "off"}));
    assert_eq!(f.search("harbour pilot freight", None), off);
    set(&f, json!({"search_lane": "on", "router": "shadow"}));
    let shadow = f.search("harbour pilot freight", None);
    assert_eq!(strip_why(&shadow), off, "shadow changes nothing but why");
    let why = whys(&shadow);
    assert!(why.iter().all(|w| !w.is_empty()), "{why:?}");
    assert!(why.iter().any(|w| w.contains(&"passages".to_string())), "{why:?}");
}

#[test]
fn toolshed_ts_03() {
    let f = fix();
    set(&f, json!({"search_lane": "on", "router": "on"}));
    let hits = f.search("harbour pilot freight", None);
    assert!(whys(&hits).iter().all(|w| !w.contains(&"meaning".to_string())), "{hits:?}");
    // "freights": no word of Freight.md, but its small-model vector matches; the night never read it
    let hits = f.search("freights", None);
    let note = hits.iter().find(|h| h["path"] == "Freight.md").expect("a note the night never read is still found");
    assert_eq!(note["why"], json!(["passages"]), "its small-model place rides in the passage lane: {hits:?}");
    // without the passage lane the router keeps the small model
    set(&f, json!({"router": "on"}));
    let hits = f.search("freight", None);
    assert!(whys(&hits).iter().any(|w| w.contains(&"meaning".to_string())), "{hits:?}");
}

/// A keyword embedder that counts its calls; `fail` makes every call an error, as a missing model does.
#[derive(Default)]
struct Asked {
    calls: std::sync::atomic::AtomicUsize,
    fail: bool,
}

impl enigma_mcp::embed::Embedder for Asked {
    fn embed(&self, texts: &[&str]) -> enigma_mcp::error::Result<Vec<Vec<f64>>> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.fail {
            return Err(enigma_mcp::error::Error::new(enigma_mcp::error::Kind::Internal, "no model"));
        }
        Ok(texts.iter().map(|t| common::keyword_vec(t)).collect())
    }
}

/// One search with its own embedder: the hits and how often the embedder was called.
fn asked(f: &Fix, query: &str, folder: Option<&str>, fail: bool) -> (Vec<Value>, usize) {
    let emb = Asked { fail, ..Default::default() };
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let hits = enigma_mcp::search::hybrid(&v, &f.rig.state, &emb, query, None, folder, 20).unwrap();
    (hits, emb.calls.into_inner())
}

#[test]
fn toolshed_ts_16() {
    for cache in ["off", "on"] {
        let sw = |router: &str| json!({"search_lane": "on", "router": router, "search_cache": cache});
        // every note is in the passage store as it is now
        let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Projects/Freight.md", "# Freight\n\nfreight rates for the harbour pilot\n")]);
        f.serve();
        f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
        f.store("Projects/Freight.md", &f.model(), &[("s1", &NEAR)]);
        if cache == "on" {
            std::thread::sleep(enigma_mcp::note_cache::SETTLED + std::time::Duration::from_millis(100)); // 04 §9 rule 3: now a note is kept
        }
        let vectors = f.rig.state.join("fallback_embeddings.json");
        set(&f, sw("on"));
        for round in ["first", "second"] {
            let (hits, calls) = asked(&f, "harbour pilot boards", None, false);
            let shown: Vec<Value> = hits.iter().map(|h| json!([h["path"], h["why"], h["anchors"]])).collect();
            let sea = json!(["Chats/Sea.md", ["words", "passages"], ["t5", "head", "t1"]]);
            assert_eq!(shown, [sea, json!(["Projects/Freight.md", ["words", "passages"], ["s1"]])], "{cache}, {round}: {hits:?}");
            assert_eq!(asked(&f, "harbour pilot boards", None, true).0, hits, "{cache}, {round}: the same hits and no notice without the small model");
            let (folder, in_folder) = asked(&f, "harbour pilot boards", Some("Chats"), false);
            assert_eq!(folder.iter().map(|h| &h["path"]).collect::<Vec<_>>(), ["Chats/Sea.md"], "{cache}, {round}");
            assert_eq!((calls, in_folder), (0, 0), "{cache}, {round}: every candidate is fresh, so the small model is never asked");
            assert!(!vectors.exists(), "{cache}, {round}: no vector cache is written");
        }
        // a note the night never read takes its small-model place, so the small model is asked
        common::write_file(f.vault.path(), "New.md", "# New\n\nfreight\n");
        let (hits, calls) = asked(&f, "freights", None, false);
        assert!(calls > 0, "{cache}: {hits:?}");
        assert_eq!(hits.iter().find(|h| h["path"] == "New.md").expect("found by its small-model place")["why"], json!(["passages"]), "{cache}");
        let (hits, calls) = asked(&f, "harbour pilot boards", None, true);
        assert!(calls > 0 && hits[0]["notice"].as_str().unwrap().starts_with("meaning search with the small model was not used: "), "{cache}: {hits:?}");
        std::fs::remove_file(f.vault.path().join("New.md")).unwrap();
        // every other mode, and a passage lane that was not used, ask as before
        for router in ["off", "shadow", "all"] {
            set(&f, sw(router));
            assert!(asked(&f, "harbour pilot boards", None, false).1 > 0, "{cache}, router {router}");
        }
        set(&f, sw("on"));
        assert_eq!(asked(&f, "harbour pilot boards", None, false).1, 0, "{cache}: fresh again");
        f.helper.take().unwrap().stop();
        let (hits, calls) = asked(&f, "harbour pilot boards", None, false);
        assert!(calls > 0 && hits[0]["notice"].as_str().unwrap().starts_with("meaning search over passages was not used: "), "{cache}: {hits:?}");
    }
}

#[test]
fn toolshed_ts_04() {
    let f = fix();
    set(&f, json!({"search_lane": "on", "router": "all"}));
    let hits = f.search("harbour pilot", None);
    let why = whys(&hits);
    assert!(why.iter().any(|w| w.contains(&"words".to_string())), "{why:?}");
    assert!(why.iter().any(|w| w.contains(&"phrase".to_string())), "{why:?}");
}

#[test]
fn toolshed_ts_05() {
    let f = fix();
    // t5 (the harbour pilot exchange) archived: listed, unticked
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Sea#t5]] 2026-11-18\n");
    for mode in ["off", "shadow", "on", "all"] {
        set(&f, json!({"search_lane": "on", "router": mode}));
        for h in f.search("harbour pilot breakwater", None) {
            let anchors: Vec<&str> = h["anchors"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            assert!(!anchors.contains(&"t5"), "{mode}: {h}");
            assert!(!h["excerpt"].as_str().unwrap_or("").contains("breakwater"), "{mode}: {h}");
        }
    }
}

#[test]
fn toolshed_ts_06() {
    let d = common::mini_vault();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("switches.json"), json!({"router": "on", "search_lane": "on", "code_memory": "on"}).to_string()).unwrap();
    let mut m = common::Mcp::vault(d.path(), state.path(), &[]);
    assert_eq!(
        m.tool_names(),
        [
            "search_brain", "context_bundle", "organize_vault", "librarian_status", "recall_bundle", "sheet_upsert",
            "sheet_query", "sheet_schema", "undo_move", "read_note", "log_session", "capture", "upsert_concept",
            "write_note", "add_task", "list_tasks", "query_notes", "get_backlinks", "list_recent", "onboard",
            "index_brain", "find_entity", "related_notes", "graph_stats", "consolidate_graph", "finish_task", "add_decision"
        ]
    );
    m.close();
}

// ------------------------------------------------------------- code memory

fn git(repo: &std::path::Path, args: &[&str]) {
    let ok = std::process::Command::new("git").arg("-C").arg(repo).args(args).output().unwrap().status.success();
    assert!(ok, "git {args:?}");
}

/// A listed repository `shipyard` with src/lib.rs (10 lines), a session that cites lines 2-3, a note that does not name it.
fn code_fix() -> (Fix, tempfile::TempDir) {
    let parent = tempfile::tempdir().unwrap();
    let repo = parent.path().join("shipyard");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/lib.rs"), (1..=10).map(|i| format!("line {i}\n")).collect::<String>()).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    let session = "# Hull fix\n\nIn shipyard the hull check lives at src/lib.rs:2-3 and the keel test in src/lib.rs.\n";
    let f = Fix::new(&[
        ("Claude/Sessions/2026-11-18 Hull.md", session),
        ("Other.md", "# Other\n\nsee src/lib.rs for the hull\n"),
        ("Longer.md", "# Longer\n\nthe shipyards keep src/lib.rs\n"),
    ]);
    set(&f, json!({"code_memory": "on", "repos": [repo.display().to_string()]}));
    (f, parent)
}

fn build(f: &Fix) -> usize {
    build_with(f).0
}

fn build_with(f: &Fix) -> (usize, Vec<String>) {
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    enigma_mcp::code::build(&v, &f.rig.state).unwrap()
}

fn code_hint() -> enigma_mcp::search::Hints {
    enigma_mcp::search::Hints { scope: Some("code".into()), ..Default::default() }
}

#[test]
fn toolshed_ts_08() {
    let f = Fix::new(&[("Other.md", "# Other\n\nhull\n")]);
    let unknown = f.search_with("hull", &enigma_mcp::search::Hints { scope: Some("tools".into()), ..Default::default() }).unwrap_err().msg;
    let code = f.search_with("hull", &code_hint()).unwrap_err().msg;
    assert_eq!(code.replace("\"code\"", "X").replace("'code'", "X"), unknown.replace("\"tools\"", "X").replace("'tools'", "X"));
}

#[test]
fn toolshed_ts_09_and_10() {
    let (f, parent) = code_fix();
    let repo = parent.path().join("shipyard");
    let before = std::fs::read(f.vault.path().join("Other.md")).unwrap();
    assert_eq!(build(&f), 2, "two mentions in the session, none in the other notes");
    let links = enigma_mcp::code::load(&f.rig.state);
    assert!(links.iter().all(|m| m.note == "Claude/Sessions/2026-11-18 Hull.md" && m.file == "src/lib.rs"), "{links:?}");
    let lesson = links.iter().find(|m| m.lines == Some([2, 3])).expect("the cited lines");
    let first = lesson.hash.clone().expect("hashed");
    assert!(!lesson.stale);
    let hits = f.search_with("hull check", &code_hint()).unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0]["code"][0], json!({"repo": repo.display().to_string(), "file": "src/lib.rs", "lines": [2, 3]}));
    assert_eq!(std::fs::read(f.vault.path().join("Other.md")).unwrap(), before);
    assert!(!repo.join(".enigma").exists() && !f.vault.path().join("code").exists(), "kept in the state only");
    // an edit elsewhere leaves the lesson fresh; an edit to a cited line makes it stale and keeps the first hash
    std::fs::write(repo.join("src/lib.rs"), (1..=10).map(|i| if i == 8 { "changed\n".into() } else { format!("line {i}\n") }).collect::<String>()).unwrap();
    build(&f);
    assert!(!enigma_mcp::code::load(&f.rig.state).iter().any(|m| m.stale));
    std::fs::write(repo.join("src/lib.rs"), (1..=10).map(|i| if i == 2 { "changed\n".into() } else { format!("line {i}\n") }).collect::<String>()).unwrap();
    build(&f);
    let lesson = enigma_mcp::code::load(&f.rig.state).into_iter().find(|m| m.lines == Some([2, 3])).unwrap();
    assert!(lesson.stale && lesson.hash.as_deref() == Some(first.as_str()), "{lesson:?}");
    assert_eq!(f.search_with("hull check", &code_hint()).unwrap()[0]["code"][0]["stale"], true);
}

#[test]
fn toolshed_ts_11() {
    let parent = tempfile::tempdir().unwrap();
    let repo = parent.path().join("shipyard");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/lib.rs"), "a\nb\nc\n").unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    let text = chat(&["fix shipyard src/lib.rs:2 please", "done", "unrelated hull talk", "ok"]);
    let f = Fix::new(&[("Chats/Yard.md", &text)]);
    set(&f, json!({"code_memory": "on", "repos": [repo.display().to_string()]}));
    assert_eq!(build(&f), 1);
    let first = enigma_mcp::code::load(&f.rig.state)[0].hash.clone();
    // archived after the night: left out at read time
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [ ] [[Chats/Yard#t1]] 2026-11-18\n");
    assert!(f.search_with("hull", &code_hint()).unwrap().is_empty());
    // the next night keeps it in the file (hidden), so a tick restores it with its first hash
    assert_eq!(build(&f), 1);
    assert!(f.search_with("hull", &code_hint()).unwrap().is_empty());
    common::write_file(f.vault.path(), "Claude/Archive.md", "- [x] [[Chats/Yard#t1]] 2026-11-18\n");
    assert_eq!(enigma_mcp::code::load(&f.rig.state)[0].hash, first);
    assert_eq!(f.search_with("shipyard", &code_hint()).unwrap().len(), 1);
}

#[test]
fn toolshed_ts_14() {
    let (f, parent) = code_fix();
    let repo = parent.path().join("shipyard");
    build(&f);
    let first = enigma_mcp::code::load(&f.rig.state).into_iter().find(|m| m.lines == Some([2, 3])).unwrap().hash;
    // a night when git fails: earlier links kept, the stage line names the repository
    std::fs::rename(repo.join(".git"), repo.join("git-away")).unwrap();
    let (n, problems) = build_with(&f);
    assert_eq!((n, problems.len()), (2, 1), "{problems:?}");
    std::fs::rename(repo.join("git-away"), repo.join(".git")).unwrap();
    // an unreadable note keeps its mentions and never stops the stage
    let note = f.vault.path().join("Claude/Sessions/2026-11-18 Hull.md");
    std::fs::set_permissions(&note, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    assert_eq!(build(&f), 2);
    std::fs::set_permissions(&note, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
    // the cited file deleted through git: the lesson stays, stale, with its first hash
    git(&repo, &["rm", "-q", "-f", "src/lib.rs"]);
    assert_eq!(build(&f), 2);
    let links = enigma_mcp::code::load(&f.rig.state);
    let lesson = links.iter().find(|m| m.lines == Some([2, 3])).unwrap();
    assert!(lesson.stale && lesson.hash == first, "{lesson:?}");
    assert!(links.iter().all(|m| m.stale), "a plain mention of a gone file is stale too: {links:?}");
}

#[test]
fn toolshed_ts_15() {
    let (f, _parent) = code_fix();
    let path = f.vault.path().join("Claude/Sessions/2026-11-18 Hull.md");
    let text = std::fs::read_to_string(&path).unwrap() + "Again src/lib.rs:2-3 and shipyard/src/lib.rs.\n";
    std::fs::write(&path, text).unwrap();
    build(&f);
    let hits = f.search_with("hull check", &code_hint()).unwrap();
    let code = hits[0]["code"].as_array().unwrap();
    assert_eq!(code.len(), 2, "no repeats: {code:?}");
    assert_eq!(code[0]["lines"], json!([2, 3]), "lessons before plain mentions: {code:?}");
}

#[test]
fn toolshed_ts_12() {
    let state = tempfile::tempdir().unwrap();
    common::lite(state.path());
    assert!(enigma_mcp::guards::status(state.path()).unwrap().get("lanes").is_none(), "router off: no lanes line");
    std::fs::write(state.path().join("switches.json"), json!({"mode": "lite", "search_lane": "on", "router": "on", "code_memory": "on", "documents": "off"}).to_string()).unwrap();
    assert_eq!(enigma_mcp::guards::status(state.path()).unwrap()["lanes"], "words, meaning, passages; router on; scopes chats, media, archive, code");
    std::fs::write(state.path().join("switches.json"), json!({"mode": "lite", "router": "all", "search_keys": "on"}).to_string()).unwrap();
    assert_eq!(enigma_mcp::guards::status(state.path()).unwrap()["lanes"], "words, meaning, phrase; router all; scopes chats, media, archive", "keys only inside a passage lane that is on");
    std::fs::write(state.path().join("switches.json"), json!({"mode": "lite", "router": "on", "search_lane": "on", "search_keys": "on", "documents": "off"}).to_string()).unwrap();
    assert_eq!(enigma_mcp::guards::status(state.path()).unwrap()["lanes"], "words, meaning, passages, keys; router on; scopes chats, media, archive");
}

#[test]
fn toolshed_ts_13() {
    let notes: Vec<(String, String)> = (0..6).map(|i| (format!("N{i}.md"), format!("# N{i}\n\nthe tide table {i}\n"))).collect();
    let mut all: Vec<(&str, &str)> = notes.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    all.push(("Rare.md", "# Rare\n\nthe gannet nests on the far stack\n"));
    let f = Fix::new(&all);
    set(&f, json!({"router": "on"}));
    assert!(whys(&f.search("tide", None)).iter().all(|w| !w.contains(&"phrase".to_string())), "six notes: not selective");
    let hits = f.search("gannet nests on the far", None);
    let rare = hits.iter().find(|h| h["path"] == "Rare.md").expect("found");
    assert!(rare["why"].as_array().unwrap().iter().any(|x| x == "phrase"), "{rare}");
}

/// Every file under a folder: (relative path, length, modification time).
fn tree(dir: &std::path::Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut out = vec![];
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if e.path().is_dir() {
                todo.push(e.path());
            } else {
                let m = std::fs::metadata(e.path()).unwrap();
                out.push((e.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned(), m.len(), m.modified().unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// The checks run one at a time: each looks for its own private copy by this process's id.
static CHECKS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn toolshed_ts_17() {
    let _one = CHECKS.lock().unwrap_or_else(|e| e.into_inner());
    // a chat the night read, and a note it never read that only its small-model place finds
    let f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Projects/Freight.md", "# Freight\n\nfreight rates for the harbour pilot\n"), ("New.md", "# New\n\nfreight\n")]);
    f.rig.behave(json!({"fixed": Q}));
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    f.store("Projects/Freight.md", &f.model(), &[("s1", &NEAR)]);
    let qs = [json!({"set": "alpha", "query": "harbour pilot boards", "path": "Chats/Sea.md"}), json!({"set": "beta", "query": "freights", "path": "New.md"})];
    let (vault_before, state_before) = (tree(f.vault.path()), tree(&f.rig.state));
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let lines = enigma_mcp::search_check::check(&v, &f.rig.state, &f.rig.settings, &common::FnEmb(common::keyword_vec), &qs).unwrap();
    assert_eq!((tree(f.vault.path()), tree(&f.rig.state)), (vault_before, state_before), "nothing is written into the vault or the state");
    assert!(!f.rig.server_running(), "the model server is stopped");
    let own = format!("enigma-housekeeping-{}-search-", std::process::id());
    assert!(std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(&own)), "the private copy is removed");
    let counted: Vec<&String> = lines.iter().filter(|l| !l.contains("ms a query")).collect();
    assert_eq!(
        counted,
        [
            "set alpha: 1 questions | V5 top 10 1, first 1 | all lanes top 10 1, first 1 | router top 10 1, first 1 | router without the small model top 10 1, first 1",
            "set alpha: against the router arm, without the small model the target left the top 10 for 0, lost first place for 0",
            "set beta: 1 questions | V5 top 10 1, first 1 | all lanes top 10 1, first 1 | router top 10 1, first 0 | router without the small model top 10 0, first 0",
            "set beta: against the router arm, without the small model the target left the top 10 for 1, lost first place for 0",
            "searches failed: V5 0 | all lanes 0 | router 0 | router without the small model 0",
            "router without the small model: 2 of 2 searches carry the notice that the small model was not used; the stand-in was asked 4 times, warm-up searches included",
            "set alpha: router with a note lane from the store | best passage top 10 1, first 1 | first passage top 10 1, first 1 | mean of passages top 10 1, first 1",
            "set alpha: against the router arm, with a note lane from the store the target left the top 10 for best passage 0, first passage 0, mean of passages 0; lost first place for best passage 0, first passage 0, mean of passages 0",
            "set beta: router with a note lane from the store | best passage top 10 0, first 0 | first passage top 10 0, first 0 | mean of passages top 10 0, first 0",
            "set beta: against the router arm, with a note lane from the store the target left the top 10 for best passage 1, first passage 1, mean of passages 1; lost first place for best passage 0, first passage 0, mean of passages 0",
            "router with a note lane from the store, searches failed: best passage 0 | first passage 0 | mean of passages 0",
            "router with a note lane from the store: searches carrying the notice that the small model was not used: best passage 0 | first passage 0 | mean of passages 0 (of 2 each); the stand-in was asked 0 times",
            "router with a note lane from the store: candidate notes given no place for want of a usable stored row: best passage 1 | first passage 1 | mean of passages 1; searches whose lane had no query vector, warm-up searches included: best passage 0 | first passage 0 | mean of passages 0",
        ]
    );
    for l in &lines {
        for word in ["Sea", "Freight", "New", "harbour", "freight", "Chats", "Projects"] {
            assert!(!l.contains(word), "a line names {word}: {l}");
        }
        assert!(!l.contains('/') && !l.contains(".md"), "a line holds a path: {l}");
    }
    // a state with its own switch set is not used
    std::fs::write(f.rig.state.join("switches.json"), "{}").unwrap();
    assert!(enigma_mcp::search_check::check(&v, &f.rig.state, &f.rig.settings, &common::FnEmb(common::keyword_vec), &qs).is_err());
}

/// Rows for a note's present split, one vector per passage in order.
fn store_seq(f: &Fix, rel: &str, model: &str, vectors: &[[f32; 4]]) {
    let text = std::fs::read_to_string(f.vault.path().join(rel)).unwrap();
    let anchors: Vec<String> = enigma_mcp::passages::split(rel, &text, enigma_mcp::night_embed::MAX_CHARS).into_iter().map(|p| p.anchor).collect();
    assert_eq!(anchors.len(), vectors.len(), "{anchors:?}");
    let pairs: Vec<(&str, &[f32])> = anchors.iter().map(String::as_str).zip(vectors.iter().map(|v| &v[..])).collect();
    f.store(rel, model, &pairs);
}

const HALF: [f32; 4] = [0.5, 0.866, 0.0, 0.0];
const LOW: [f32; 4] = [0.4, 0.9165, 0.0, 0.0];

#[test]
fn toolshed_ts_18_store_lane_shapes() {
    let turns = chat(&["one", "two", "three"]);
    let mut f = Fix::new(&[("Chats/a.md", &turns), ("Chats/b.md", &turns), ("Chats/stale.md", &turns), ("Chats/other.md", &turns), ("Plain.md", "# Plain\n\nplain\n")]);
    f.serve();
    let model = f.model();
    store_seq(&f, "Chats/a.md", &model, &[AWAY, Q, AWAY]);
    store_seq(&f, "Chats/b.md", &model, &[NEAR, NEAR, NEAR]);
    store_seq(&f, "Chats/stale.md", &model, &[Q, Q, Q]);
    store_seq(&f, "Chats/other.md", "another-model", &[Q, Q, Q]);
    std::fs::write(f.vault.path().join("Chats/stale.md"), chat(&["one", "two", "changed"])).unwrap();
    let corpus: HashSet<&str> = ["Chats/a.md", "Chats/b.md", "Chats/stale.md", "Chats/other.md", "Plain.md"].into();
    let lane = |shape| enigma_mcp::search_check::store_lane(f.vault.path(), &f.rig.state, &HashSet::new(), &model, &Q, &corpus, shape);
    let without = vec!["Chats/other.md".to_string(), "Chats/stale.md".into(), "Plain.md".into()];
    assert_eq!(lane(Shape::Best), (vec!["Chats/a.md".to_string(), "Chats/b.md".into()], without.clone()), "best: one passage at the query");
    assert_eq!(lane(Shape::First), (vec!["Chats/b.md".to_string()], without.clone()), "first: a's first passage scores nothing and takes no place");
    assert_eq!(lane(Shape::Mean), (vec!["Chats/b.md".to_string(), "Chats/a.md".into()], without), "mean");
    // an archived exchange never scores (the passages are head, t1 and t3)
    let archived: HashSet<(String, String)> = [("Chats/a.md".to_string(), "t1".to_string())].into();
    let only = enigma_mcp::search_check::store_lane(f.vault.path(), &f.rig.state, &archived, &model, &Q, &corpus, Shape::Best);
    assert_eq!(only.0, ["Chats/b.md"], "{only:?}");

}

#[test]
fn toolshed_ts_18_store_arms_beyond_the_fifty() {
    let _one = CHECKS.lock().unwrap_or_else(|e| e.into_inner());
    // 52 chats whose best passage beats the target's, and a target whose first passage is the best first passage
    let turns = chat(&["tide one", "tide two", "tide three"]);
    let names: Vec<String> = (0..52).map(|i| format!("Chats/c{i:02}.md")).collect();
    let mut notes: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), turns.as_str())).collect();
    notes.extend([("Chats/target.md", turns.as_str()), ("Chats/stale.md", turns.as_str()), ("Unread.md", "# Unread\n\ntide\n")]);
    let f = Fix::new(&notes);
    f.rig.behave(json!({"fixed": Q}));
    let model = f.model();
    for n in &names {
        store_seq(&f, n, &model, &[AWAY, HALF, HALF]);
    }
    store_seq(&f, "Chats/target.md", &model, &[LOW, AWAY, AWAY]);
    store_seq(&f, "Chats/stale.md", &model, &[AWAY, AWAY, AWAY]);
    std::fs::write(f.vault.path().join("Chats/stale.md"), chat(&["tide one", "tide two", "changed"])).unwrap();
    let qs = [json!({"set": "deep", "query": "zzz", "path": "Chats/target.md"}), json!({"set": "near", "query": "zzz qqq", "path": "Chats/c00.md"})];
    let (vault_before, state_before) = (tree(f.vault.path()), tree(&f.rig.state));
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let lines = enigma_mcp::search_check::check(&v, &f.rig.state, &f.rig.settings, &common::FnEmb(common::keyword_vec), &qs).unwrap();
    assert_eq!((tree(f.vault.path()), tree(&f.rig.state)), (vault_before, state_before), "nothing is written into the vault or the state");
    assert!(!f.rig.server_running(), "the model server is stopped");
    let counted: Vec<&String> = lines.iter().filter(|l| !l.contains("ms a query")).collect();
    assert_eq!(counted, [
            "set deep: 1 questions | V5 top 10 0, first 0 | all lanes top 10 0, first 0 | router top 10 0, first 0 | router without the small model top 10 0, first 0",
            "set deep: against the router arm, without the small model the target left the top 10 for 0, lost first place for 0",
            "set near: 1 questions | V5 top 10 1, first 1 | all lanes top 10 1, first 1 | router top 10 1, first 1 | router without the small model top 10 1, first 1",
            "set near: against the router arm, without the small model the target left the top 10 for 0, lost first place for 0",
            "searches failed: V5 0 | all lanes 0 | router 0 | router without the small model 0",
            "router without the small model: 2 of 2 searches carry the notice that the small model was not used; the stand-in was asked 4 times, warm-up searches included",
            // only the first-passage shape places the target, beyond the passage lane's 50, at the second place
            "set deep: router with a note lane from the store | best passage top 10 0, first 0 | first passage top 10 1, first 0 | mean of passages top 10 0, first 0",
            "set deep: against the router arm, with a note lane from the store the target left the top 10 for best passage 0, first passage 0, mean of passages 0; lost first place for best passage 0, first passage 0, mean of passages 0",
            "set near: router with a note lane from the store | best passage top 10 1, first 1 | first passage top 10 1, first 1 | mean of passages top 10 1, first 1",
            "set near: against the router arm, with a note lane from the store the target left the top 10 for best passage 0, first passage 0, mean of passages 0; lost first place for best passage 0, first passage 0, mean of passages 0",
            "router with a note lane from the store, searches failed: best passage 0 | first passage 0 | mean of passages 0",
            "router with a note lane from the store: searches carrying the notice that the small model was not used: best passage 0 | first passage 0 | mean of passages 0 (of 2 each); the stand-in was asked 0 times",
            // the changed chat and the note the night never read
            "router with a note lane from the store: candidate notes given no place for want of a usable stored row: best passage 2 | first passage 2 | mean of passages 2; searches whose lane had no query vector, warm-up searches included: best passage 0 | first passage 0 | mean of passages 0",
        ]);
    for l in &lines {
        assert!(!l.contains('/') && !l.contains(".md") && !l.contains("tide") && !l.contains("Unread") && !l.contains("c00"), "a line holds a path or a word: {l}");
    }
}

#[test]
fn toolshed_ts_18_seam() {
    // a chat the night read; two notes it never read, one holding the small model's word; the query's words find neither
    let mut f = Fix::new(&[("Chats/Sea.md", &three_chat()), ("Freight.md", "# Freight\n\nfreight rates\n"), ("Other.md", "# Other\n\nrates\n")]);
    f.serve();
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let emb = common::FnEmb(common::keyword_vec);
    let got = std::cell::RefCell::new(vec![]);
    // what the small model gives here: the one note holding its word
    let given = |q: Option<(&str, &[f32])>, corpus: &HashSet<&str>| {
        got.borrow_mut().push(q.map(|(m, q)| (m.to_string(), q.to_vec())));
        ["Freight.md"].iter().filter(|p| corpus.contains(**p)).map(|p| p.to_string()).collect::<Vec<_>>()
    };
    let search = |meaning: Option<enigma_mcp::search::Meaning>| enigma_mcp::search::hybrid_meaning(&v, &f.rig.state, &emb, "freights", None, None, 20, meaning).unwrap();
    let paths = |hits: &[Value]| hits.iter().map(|h| h["path"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    // no store yet: the passage lane has the query vector but is not used, so the router opens the meaning lane
    set(&f, json!({"search_lane": "on", "router": "on"}));
    let plain = enigma_mcp::search::hybrid(&v, &f.rig.state, &emb, "freights", None, None, 20).unwrap();
    assert_eq!(search(Some(&given)), plain, "the meaning lane");
    assert_eq!(got.take(), [Some((f.model(), Q.to_vec()))], "handed the vector the passage lane had");
    // a store: the places of the notes the night never read
    f.store("Chats/Sea.md", &f.model(), &[("t5", &Q)]);
    let plain = enigma_mcp::search::hybrid(&v, &f.rig.state, &emb, "freights", None, None, 20).unwrap();
    assert!(paths(&plain).contains(&"Freight.md".to_string()), "{plain:?}");
    assert_eq!(search(Some(&given)), plain, "the places of the unread notes");
    assert_eq!(got.take(), [Some((f.model(), Q.to_vec()))]);
    let nothing = |_: Option<(&str, &[f32])>, _: &HashSet<&str>| Vec::<String>::new();
    assert_ne!(paths(&search(Some(&nothing))), paths(&plain), "the lane given decides those places");
    // the router off: the meaning lane always
    set(&f, json!({"search_lane": "on", "router": "off"}));
    let plain = enigma_mcp::search::hybrid(&v, &f.rig.state, &emb, "freights", None, None, 20).unwrap();
    assert_eq!(search(Some(&given)), plain);
    assert_eq!(search(None), plain, "given no lane, search is hybrid");
}

#[test]
fn toolshed_ts_19() {
    // 30 §5: links that cannot be read are never taken for none, or a stale lesson would be fresh again
    let (f, _parent) = code_fix();
    let n = build(&f);
    assert!(n > 0);
    let links = f.rig.state.join("code/links.json");
    std::fs::write(&links, "{").unwrap();
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    let e = enigma_mcp::code::build(&v, &f.rig.state).unwrap_err();
    assert_eq!(e.msg, "refused: code/links.json cannot be read; nothing changed. Move it away and the next night builds it anew");
    assert_eq!(std::fs::read_to_string(&links).unwrap(), "{");
    std::fs::remove_file(&links).unwrap();
    assert_eq!(build(&f), n);
}
