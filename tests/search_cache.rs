//! acceptance/search_cache.yaml
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use common::{FnEmb, LIGHTHOUSE, keyword_vec, write_file};
use enigma_mcp::faults::{self, Fault};
use enigma_mcp::search::{self, Hints};
use enigma_mcp::store::{Store, window_hash};
use enigma_mcp::vault::Vault;
use enigma_mcp::{guards, note_cache, notes, recall};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// The cache and the switches of a call are one per process, so these tests take turns and start with nothing kept.
static ONE: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    note_cache::drop_idle(Duration::ZERO);
    one
}

/// Lets the notes written so far be left alone for long enough to be kept (04 §9 rule 3). Other tests take their
/// turn meanwhile, so this one starts again with nothing kept.
fn settle(one: MutexGuard<'static, ()>) -> MutexGuard<'static, ()> {
    drop(one);
    std::thread::sleep(note_cache::SETTLED + Duration::from_millis(100));
    turn()
}

/// Does the cache answer for this note's file as it is now? Asked with a read that finds nothing, so it keeps nothing.
fn answers(root: &Path, rel: &str) -> bool {
    let v = Vault::open(root).unwrap();
    note_cache::read(&v.root, &v.root.join(rel), rel, |_| Ok(None)).unwrap().is_some()
}

/// Was this note's file changed less than 2 seconds ago? Then no read up to now may have kept it (04 §9 rule 3).
fn fresh(root: &Path, rel: &str) -> bool {
    std::fs::metadata(root.join(rel)).unwrap().modified().unwrap().elapsed().is_ok_and(|age| age < note_cache::SETTLED)
}

/// Writes the switch file with the cache on or off, and reads it for this call.
fn set(state: &Path, mut sw: Value, cache: bool) {
    sw["search_cache"] = json!(if cache { "on" } else { "off" });
    std::fs::write(state.join("switches.json"), common::lite_with(sw).to_string()).unwrap();
    guards::refresh(state);
}

/// tags, folder, limit, scope, after, before; an Ask is a query with them.
type Narrow<'a> = (Option<&'a [&'a str]>, Option<&'a str>, i64, Option<&'a str>, Option<&'a str>, Option<&'a str>);
type Ask<'a> = (&'a str, Option<&'a [&'a str]>, Option<&'a str>, i64, Option<&'a str>, Option<&'a str>, Option<&'a str>);

/// One search as the server runs it, as one JSON text or its error.
fn ask(root: &Path, state: &Path, (query, tags, folder, limit, scope, after, before): Ask) -> String {
    let v = Vault::open(root).unwrap();
    let tags: Option<Vec<String>> = tags.map(|t| t.iter().map(|x| x.to_string()).collect());
    let hints = Hints { scope: scope.map(String::from), after: after.map(String::from), before: before.map(String::from) };
    guards::refresh(state);
    match search::hybrid_with(&v, state, &FnEmb(keyword_vec), query, tags.as_deref(), folder, limit, &hints) {
        Ok(hits) => serde_json::to_string(&guards::with_notice(hits)).unwrap(),
        Err(e) => format!("error: {}", e.msg),
    }
}

fn plain(query: &str) -> Ask<'_> {
    (query, None, None, 20, None, None, None)
}

/// The reply with the cache off, checked against the cache on, twice.
fn same(root: &Path, state: &Path, sw: &Value, a: Ask) -> String {
    set(state, sw.clone(), false);
    let off = ask(root, state, a);
    set(state, sw.clone(), true);
    for round in ["first", "second"] {
        assert_eq!(ask(root, state, a), off, "{round} search with the cache, {a:?}");
    }
    off
}

fn git(repo: &Path, args: &[&str]) {
    assert!(std::process::Command::new("git").arg("-C").arg(repo).args(args).output().unwrap().status.success(), "git {args:?}");
}

const PLAIN: &str = "# Plain\n\nA zebra crossing at the harbour.\nThe pilot was late.\n\n- [ ] paint the zebra crossing\n- [x] call the pilot\n\nSee [[Sea]] and [[Lighthouse Grid]].\n";

/// SEA of search_cache.yaml, with the listed repository's folder.
fn sea() -> (Fix, tempfile::TempDir) {
    let sea = chat(&[
        "How do lighthouses work",
        "They rotate a lens. See the photo ![pic](../files/pic.png)",
        "What about the zebra buoys",
        "Buoys float near the harbour.",
        "Tell me about the harbour pilot",
        "The pilot boards ships near the breakwater.",
    ]);
    let tie = "# Tie\n\nequal words about the pilot\n";
    let mut f = Fix::new(&[
        ("Chats/Sea.md", &sea),
        ("Chats/Gone.md", &chat(&["zebra freight question", "freight answer"])),
        ("Plain.md", PLAIN),
        ("Old.md", "---\ncreated: 2025-05-05\nproject: Harbour\n---\n# Old\n\nzebra budget\n"),
        ("Projects/Lighthouse Grid.md", LIGHTHOUSE),
        ("Projects/Tagged.md", "---\ntags: [grid]\nproject: harbour\n---\n\n# Tagged\n\nThe zebra grid, baking.\n"),
        ("Claude/Graph/topic/Zebra.md", "# Zebra\n\nzebra zebra entity\n"),
        ("Claude/Sessions/2026-01-02 Hull.md", "---\nproject: Harbour\ncreated: 2026-01-02 09:00\n---\n# Hull fix\n\nIn shipyard the hull check lives at src/lib.rs:2-3. freight budget\n"),
        ("Tie A.md", tie),
        ("Tie B.md", tie),
        ("Unicode.md", "# Ünïcödé\n\nCAFÉ au lait, ΣΟΦΟΣ, İstanbul, 日本語 text\u{2028}zebraKelvin \u{212a}9 harbour\u{85}pilot\n"),
        ("files/pic.png", "png"),
    ]);
    std::fs::write(f.vault.path().join("Latin.md"), b"# Latin\r\n\r\nzebra \xff\xfe caf\xe9\r\nthe harbour pilot\rold line\r\n").unwrap();
    f.serve();
    let model = f.model();
    f.store("Chats/Sea.md", &model, &[("t5", &Q), ("t3", &NEAR)]);
    f.store_or("Chats/Gone.md", &model, &[], &NEAR);
    f.media_row("files/pic.png", "image", &Q);
    let key = window_hash(&model, "key: harbour pilot boarding");
    let mut store = Store::open(&f.rig.state).unwrap();
    store.put_keys("Chats/Sea.md", "t3", &[("question".into(), "harbour pilot boarding".into(), key.clone())]).unwrap();
    store.put_vector(&key, &model, &Q).unwrap();
    for (anchor, claim) in [("t1", "2026-01-01: The harbour pilot is Ana."), ("t5", "2026-01-03: the HARBOUR pilot is Ana")] {
        store.put_keys("Chats/Sea.md", anchor, &[("claim".into(), claim.into(), format!("h-{anchor}"))]).unwrap();
    }
    let v = Vault::open(f.vault.path()).unwrap();
    enigma_mcp::facts::build(&v, &f.rig.state, "2026-11-19").unwrap();
    let parent = tempfile::tempdir().unwrap();
    let repo = parent.path().join("shipyard");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/lib.rs"), (1..=10).map(|i| format!("line {i}\n")).collect::<String>()).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    set(&f.rig.state, json!({"code_memory": "on", "repos": [repo.display().to_string()]}), false);
    enigma_mcp::code::build(&v, &f.rig.state).unwrap();
    (f, parent)
}

const QUERIES: [&str; 16] = [
    "zebra",
    "harbour pilot",
    "the harbour pilot boards ships",
    "zebra crossing at",
    "ZEBRA Buoys",
    "ilot",
    "e",
    "",
    "café",
    "日本語",
    "freight budget baking",
    "zebra zebra",
    "xyzzy-nothing",
    "tie pilot",
    "k9",
    "a zebra crossing at the harbour.",
];

#[test]
fn search_cache_sc_01() {
    let one = turn();
    let (f, parent) = sea();
    let _one = settle(one);
    let repos = json!([parent.path().join("shipyard").display().to_string()]);
    let (root, state) = (f.vault.path(), f.rig.state.as_path());
    let none = "";
    let one = "- [ ] [[Chats/Sea#t5]] 2026-11-19\n";
    let whole = "- [ ] [[Chats/Sea#t5]] 2026-11-19\n- [ ] [[Chats/Gone#t1]] 2026-11-19\n- [x] [[Chats/Sea#t3]] 2026-11-19\n";
    let worlds = [
        (json!({}), none),
        (json!({"router": "on"}), one),
        (json!({"router": "all"}), whole),
        (json!({"router": "shadow", "search_lane": "shadow"}), none),
        (json!({"search_lane": "on", "search_keys": "on", "facts": "on", "media_files": "on"}), one),
        (json!({"search_lane": "on", "router": "on", "facts": "on", "code_memory": "on", "repos": repos}), whole),
        (json!({"search_lane": "on", "router": "all", "search_keys": "on", "code_memory": "on", "repos": repos}), one),
        (json!({"facts": "on", "code_memory": "on", "repos": repos}), whole),
    ];
    let grid: &[&str] = &["grid"];
    let both: &[&str] = &["GRID", "project"];
    let filters: [Narrow; 16] = [
        (None, None, 20, None, None, None),
        (Some(grid), None, 20, None, None, None),
        (Some(both), Some("Projects"), 20, None, None, None),
        (None, Some("Chats"), 20, None, None, None),
        (Some(&[]), Some(""), 3, None, None, None),
        (None, None, -1, Some("chats"), None, None),
        (None, None, 20, Some("chats"), Some("2026-01-02"), None),
        (None, None, 20, None, None, Some("2025-12-31")),
        (None, Some("Chats"), 20, None, Some("2026-01-02"), Some("2026-01-02")),
        (None, None, 20, Some("media"), None, None),
        (None, None, 20, Some("media"), Some("2026-01-03"), None),
        (None, None, 20, Some("archive"), None, None),
        (None, None, 20, Some("code"), None, None),
        (None, None, 0, None, None, None),
        (None, Some("Nope"), 20, None, None, None),
        (None, None, 20, Some("pictures"), None, None),
    ];
    let mut replies = std::collections::HashSet::new();
    for (sw, archive) in &worlds {
        match archive.is_empty() {
            true => drop(std::fs::remove_file(root.join("Claude/Archive.md"))),
            false => write_file(root, "Claude/Archive.md", archive),
        }
        let asks: Vec<Ask> = QUERIES.iter().flat_map(|q| filters.iter().map(move |(t, f, l, s, a, b)| (*q, *t, *f, *l, *s, *a, *b))).collect();
        set(state, sw.clone(), false);
        let off: Vec<String> = asks.iter().map(|a| ask(root, state, *a)).collect();
        note_cache::drop_idle(Duration::ZERO); // each set of switches starts with nothing kept
        set(state, sw.clone(), true);
        for round in ["first", "second"] {
            for (a, off) in asks.iter().zip(&off) {
                assert_eq!(&ask(root, state, *a), off, "{round} search with the cache, {sw} {a:?}");
            }
        }
        replies.extend(off);
    }
    // the cases are worth something only if the searches differ and find things
    assert!(replies.len() > 150, "{} different replies", replies.len());
    for part in ["\"anchors\"", "\"why\"", "\"facts\"", "\"code\"", "\"media\"", "\"archived\"", "\"notice\"", "(title match)", "error: scope"] {
        assert!(replies.iter().any(|r| r.contains(part)), "no reply holds {part}");
    }
    assert!(answers(root, "Plain.md") && answers(root, "Chats/Sea.md") && answers(root, "Latin.md"));
}

#[test]
fn search_cache_sc_02() {
    let one = turn();
    let (f, _parent) = sea();
    let _one = settle(one);
    let v = Vault::open(f.vault.path()).unwrap();
    set(&f.rig.state, json!({}), true);
    ask(f.vault.path(), &f.rig.state, plain("zebra"));
    assert!(answers(f.vault.path(), "Plain.md") && note_cache::size().3 > 50, "the notes are kept and counted");
    let whole = search::candidates(&v, None, None).unwrap();
    let mut changed = whole.clone();
    changed[3].1.push_str("\nzebra pilot harbour zebra\n");
    let half: Vec<(String, String)> = whole.iter().step_by(2).cloned().collect();
    let bits = |ranked: Vec<(String, f64)>| ranked.into_iter().map(|(rel, score)| (rel, score.to_bits())).collect::<Vec<_>>();
    // long queries too: a count per different word, found by name once there are many (04 §4)
    let have = ["zebra", "pilot", "harbour", "the", "freight", "budget", "grid", "tie", "crossing", "buoys"];
    let long = [15, 16, 17, 400].map(|n| common::long_query(&have, n));
    let (mut scored, mut held) = (0, 0);
    for corpus in [&whole, &changed, &half] {
        for q in QUERIES.iter().copied().chain(long.iter().map(String::as_str)) {
            for limit in [50, 2] {
                let plain = bits(search::rank(corpus, q, limit));
                assert_eq!(bits(search::rank_kept(&v.root, corpus, q, limit)), plain, "{q:?}");
                scored += plain.len();
            }
            // a count is held only for a query word the note has, from a kept note as from a text (04 §4)
            let (kept, room) = search::rank_counts(Some(&v.root), corpus, q);
            assert_eq!(kept, search::rank_counts(None, corpus, q).0, "{q:?}");
            held = held.max(kept);
            assert!(room <= 2 * kept.max(8), "room for {room} counts, {kept} held, {q:?}");
        }
    }
    assert!(scored > 200, "{scored} scores compared");
    assert!(held > 20 && held < whole.len() * 10, "{held} counts held at most: the query words the notes have");
}

#[test]
fn search_cache_sc_03() {
    let mut one = turn();
    let d = common::vault_with(&[("A.md", "# A\n\nzebra one\n"), ("B.md", "# B\n\nzebra two\n")]);
    let st = tempfile::tempdir().unwrap();
    let (root, state, a) = (d.path(), st.path(), d.path().join("A.md"));
    let sw = json!({"router": "all"});
    // before each change the cache answers for the note as it is: left alone for a while, then searched
    let kept = |one, rel: &str| {
        let one = settle(one);
        set(state, sw.clone(), true);
        ask(root, state, plain("zebra"));
        assert!(answers(root, rel), "{rel} is kept before the change");
        one
    };
    assert!(same(root, state, &sw, plain("zebra")).contains("zebra one"));
    one = kept(one, "A.md");
    std::fs::write(&a, "# A\n\nzebra one and more\n").unwrap();
    assert!(same(root, state, &sw, plain("zebra")).contains("zebra one and more"), "an edit");
    one = kept(one, "A.md");
    let before = std::fs::metadata(&a).unwrap().modified().unwrap();
    std::fs::write(&a, "# A\n\nzebra six and more\n").unwrap();
    std::fs::File::options().write(true).open(&a).unwrap().set_modified(before + Duration::from_secs(1)).unwrap();
    assert!(same(root, state, &sw, plain("zebra")).contains("zebra six and more"), "an edit of the same length");
    one = kept(one, "A.md");
    let before = std::fs::metadata(&a).unwrap().modified().unwrap();
    std::fs::write(&a, "# A\n\nzebra ten and more\n").unwrap();
    std::fs::File::options().write(true).open(&a).unwrap().set_modified(before).unwrap();
    assert!(same(root, state, &sw, plain("zebra")).contains("zebra ten and more"), "the same length and the old modified time");
    one = kept(one, "A.md");
    std::fs::remove_file(&a).unwrap();
    assert!(!same(root, state, &sw, plain("zebra")).contains("A.md"), "a deleted note");
    write_file(root, "New/C.md", "# C\n\nzebra three\n");
    assert!(same(root, state, &sw, plain("zebra")).contains("New/C.md"), "a new note");
    let _one = kept(one, "B.md");
    std::fs::rename(root.join("B.md"), root.join("New/Moved.md")).unwrap();
    let renamed = same(root, state, &sw, plain("zebra two"));
    assert!(renamed.contains("New/Moved.md") && !renamed.contains("\"B.md\""), "a renamed note: {renamed}");
}

#[test]
fn search_cache_sc_04() {
    let one = turn();
    let d = common::vault_with(&[("Locked.md", "# Locked\n\nzebra secret\n"), ("Open.md", "# Open\n\nzebra\n")]);
    let _one = settle(one);
    let st = tempfile::tempdir().unwrap();
    let (root, state, locked) = (d.path(), st.path(), d.path().join("Locked.md"));
    assert!(same(root, state, &json!({"guards": "on"}), plain("zebra")).contains("Locked.md"));
    assert!(answers(root, "Locked.md"), "kept before it is locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let guarded = same(root, state, &json!({"guards": "on"}), plain("zebra"));
    let failed = same(root, state, &json!({"guards": "off"}), plain("zebra"));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(guarded.contains("1 note(s) could not be read") && !guarded.contains("Locked.md"), "{guarded}");
    assert!(failed.starts_with("error: ") && failed.contains("Locked.md"), "{failed}");
    assert!(same(root, state, &json!({"guards": "on"}), plain("zebra")).contains("Locked.md"), "readable again");
    set(state, json!({}), false);
}

#[test]
fn search_cache_sc_05() {
    let one = turn();
    let d = common::vault_with(&[("Bad.md", "---\ncreated: 2026-02-31\ntags: [grid]\n---\n# Bad\n\nzebra\n"), ("Open.md", "# Open\n\nzebra\n")]);
    let _one = settle(one);
    let st = tempfile::tempdir().unwrap();
    let grid: &[&str] = &["grid"];
    assert!(same(d.path(), st.path(), &json!({}), plain("zebra")).contains("Bad.md"));
    assert!(answers(d.path(), "Bad.md"), "kept before the search that fails");
    let failed = same(d.path(), st.path(), &json!({}), ("zebra", Some(grid), None, 20, None, None, None));
    assert!(failed.starts_with("error: ") && failed.contains("that day does not exist"), "{failed}");
}

#[test]
fn search_cache_sc_06() {
    let one = turn();
    let (f, _parent) = sea();
    let _one = settle(one);
    let (root, state) = (f.vault.path(), f.rig.state.as_path());
    let sw = json!({"router": "all"});
    set(state, sw.clone(), false);
    let v = Vault::open(root).unwrap();
    let run = |q: &str| serde_json::to_string(&search::hybrid(&v, state, &FnEmb(keyword_vec), q, None, None, 20).unwrap()).unwrap();
    let off: Vec<String> = QUERIES.iter().map(|q| run(q)).collect();
    set(state, sw, true);
    std::thread::scope(|s| {
        for worker in 0..4 {
            let (run, off) = (&run, &off);
            s.spawn(move || {
                for round in 0..3 {
                    for (i, q) in QUERIES.iter().enumerate().skip(worker) {
                        assert_eq!(&run(q), &off[i], "thread {worker}, round {round}, {q:?}");
                    }
                }
            });
        }
    });
    assert!(answers(root, "Plain.md") && note_cache::size().3 > 50, "the threads searched kept notes");
}

#[test]
fn search_cache_sc_07_08_09() {
    let one = turn();
    let d = common::vault_with(&[("A.md", "# A\n\nzebra one\n"), ("C.md", "# C\n\nzebra six\n"), ("Dir/B.md", "# B\n\nzebra two\n")]);
    let _one = settle(one);
    let st = tempfile::tempdir().unwrap();
    let (root, state) = (d.path(), st.path());
    let v = Vault::open(root).unwrap();
    set(state, json!({}), false);
    ask(root, state, plain("zebra"));
    assert_eq!(note_cache::size(), (0, 0, 0, 0), "the switch off keeps nothing");
    set(state, json!({}), true);
    ask(root, state, plain("zebra"));
    let (notes, text, words, counts) = note_cache::size();
    assert_eq!((notes, text), (3, 45));
    assert!(words >= 5 && counts >= 9, "{words} words, {counts} counts");
    assert!(note_cache::holds(&v.root, "A.md"));
    // a search narrowed to a folder that no note is left of walks that folder only; one with notes left walks the vault
    std::fs::remove_file(root.join("C.md")).unwrap();
    let nope: &[&str] = &["nope"];
    assert_eq!(ask(root, state, ("zebra", Some(nope), Some("Dir"), 20, None, None, None)), "[]");
    assert!(note_cache::holds(&v.root, "C.md") && note_cache::size().0 == 3, "a walk of one folder drops nothing");
    assert!(ask(root, state, ("zebra", None, Some("Dir"), 20, None, None, None)).contains("Dir/B.md"));
    assert!(!note_cache::holds(&v.root, "C.md") && note_cache::holds(&v.root, "A.md") && note_cache::holds(&v.root, "Dir/B.md"), "a folder search's walk of the whole vault drops the note that left");
    std::fs::remove_file(root.join("A.md")).unwrap();
    ask(root, state, plain("zebra"));
    assert!(!note_cache::holds(&v.root, "A.md") && note_cache::holds(&v.root, "Dir/B.md"), "a walk of the whole vault drops the note that left");
    note_cache::drop_idle(Duration::from_secs(3600));
    assert!(note_cache::holds(&v.root, "Dir/B.md"), "used a moment ago");
    note_cache::drop_idle(Duration::ZERO);
    assert_eq!(note_cache::size(), (0, 0, 0, 0), "idle for long enough");
    assert!(same(root, state, &json!({}), plain("zebra")).contains("Dir/B.md"));
}

#[test]
fn search_cache_sc_10() {
    let one = turn();
    let (f, _parent) = sea();
    let _one = settle(one);
    let (root, state) = (f.vault.path(), f.rig.state.as_path());
    let v = Vault::open(root).unwrap();
    let tools = || {
        let vectors = search::note_vectors(&v, state, &FnEmb(keyword_vec), None, false).unwrap();
        json!({
            "tasks": notes::list_tasks(&v, true, None).unwrap(),
            "open": notes::list_tasks(&v, false, Some("Projects")).unwrap(),
            "query": search::query_notes(&v, Some("harbour"), None, None, 50).unwrap(),
            "tagged": search::query_notes(&v, None, Some(&["grid".to_string()]), None, 50).unwrap(),
            "links": search::backlinks(&v, "Chats/Sea.md").unwrap(),
            "resume": recall::resume(&v, state, "harbour", 10),
            "vectors": vectors,
        })
        .to_string()
    };
    set(state, json!({}), true);
    tools();
    assert_eq!(note_cache::size(), (0, 0, 0, 0), "a process that has not searched keeps nothing for the other tools");
    ask(root, state, plain("zebra"));
    assert!(answers(root, "Plain.md") && answers(root, "Projects/Tagged.md"), "the tools have kept notes to take");
    write_file(root, "Plain.md", &PLAIN.replace("paint the zebra crossing", "repaint it [[Sea]]"));
    // asked before a tool reads the note again: true however long the run takes from here
    assert!(note_cache::holds(&v.root, "Plain.md") && !answers(root, "Plain.md"), "the edited note is kept as it was, and not given out");
    let on = [tools(), tools()];
    set(state, json!({}), false);
    let off = tools();
    assert!(off.contains("repaint it") && off.contains("Plain.md") && off.contains("2026-01-02 Hull"), "{off}");
    assert_eq!(on, [off.clone(), off]);
}

#[test]
fn search_cache_sc_12() {
    let one = turn();
    let d = common::vault_with(&[("X.md", "# X\n\nzebra\n")]);
    let _one = settle(one);
    let v = Vault::open(d.path()).unwrap();
    for trial in 0..10 {
        note_cache::drop_idle(Duration::ZERO);
        // kept by a walk, its words not yet counted and in no list
        let text = note_cache::read(&v.root, &v.root.join("X.md"), "X.md", guards::read).unwrap().unwrap();
        assert!(note_cache::holds(&v.root, "X.md"));
        let one = vec![("X.md".to_string(), text)];
        let many: Vec<(String, String)> = one.iter().cycle().take(200_000).cloned().collect();
        std::thread::scope(|s| {
            // another search counts the note's words while the phrase lane of this one decides
            s.spawn(|| note_cache::counted(&v.root, &one, &[]));
            let may = note_cache::may_hold(&v.root, &many, "zebra");
            assert_eq!(may.iter().filter(|m| !**m).count(), 0, "trial {trial}: a note that holds the phrase is ruled out");
        });
    }
}

#[test]
fn search_cache_sc_14() {
    let one = turn();
    let (d, st) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (root, state) = (d.path(), st.path());
    let sw = json!({});
    // where file times are coarse, a note changed again in the tick it was read in would look the same
    for run in 1.. {
        write_file(root, "A.md", "# A\n\nzebra one\n");
        write_file(root, "B.md", "# B\n\nzebra two\n");
        assert!(same(root, state, &sw, plain("zebra")).contains("zebra one"));
        let kept = answers(root, "A.md") || note_cache::size().0 != 0;
        // the clock is asked after the searches: if the notes are still fresh now, every search read them fresh
        if fresh(root, "A.md") && fresh(root, "B.md") {
            assert!(!kept, "a note read just after it was written is not kept");
            break;
        }
        // a run that took 2 seconds or more proves nothing either way: again, with the notes written anew
        assert!(run < 5, "five runs in a row took 2 seconds or more");
        note_cache::drop_idle(Duration::ZERO);
    }
    let _one = settle(one);
    assert!(same(root, state, &sw, plain("zebra")).contains("zebra one"));
    assert!(answers(root, "A.md") && answers(root, "B.md"), "left alone for long enough, it is kept");
    // a modified time ahead of the clock says nothing about how long the file was left alone
    let ahead = std::time::SystemTime::now() + Duration::from_secs(3600);
    std::fs::File::options().write(true).open(root.join("A.md")).unwrap().set_modified(ahead).unwrap();
    std::thread::sleep(note_cache::SETTLED + Duration::from_millis(100));
    assert!(same(root, state, &sw, plain("zebra")).contains("zebra one"));
    assert!(!answers(root, "A.md") && answers(root, "B.md"), "a file dated ahead of the clock is read each time");
}

#[test]
fn search_cache_sc_15() {
    let one = turn();
    let d = common::vault_with(&[("A.md", "# A\n\nzebra one\n")]);
    let _one = settle(one);
    let st = tempfile::tempdir().unwrap();
    let (root, state) = (d.path(), st.path());
    let guarded = json!({"guards": "on"});
    assert!(same(root, state, &guarded, plain("zebra")).contains("A.md"));
    assert!(answers(root, "A.md"), "kept while its bytes are here");
    // no test can take a file's bytes off this machine: the fault hook says it of every file asked about
    faults::arm("dataless", Fault::Os(0), 10_000);
    let answered = answers(root, "A.md");
    let search = |sw: &Value, cache: bool| {
        set(state, sw.clone(), cache);
        (ask(root, state, plain("zebra")), guards::skipped())
    };
    let (off, on) = (search(&guarded, false), [search(&guarded, true), search(&guarded, true)]);
    let unguarded = json!({"guards": "off"});
    let (plain_off, plain_on) = (search(&unguarded, false), search(&unguarded, true));
    faults::reset();
    assert!(!answered, "a note whose bytes are not here is not answered from the cache");
    // 22 §2 step 7: with no hit the guards' notice is the result's one item
    let notice = r#"[{"notice":"1 note(s) could not be read and were skipped; nothing was counted as deleted"}]"#;
    assert_eq!(off, (notice.to_string(), 1), "with the guards it is skipped and counted");
    assert_eq!(on, [off.clone(), off], "and so it is with the cache, on every search");
    assert!(plain_off.0.contains("A.md") && plain_on == plain_off, "without the guards the plain read: {plain_on:?}");
    assert!(answers(root, "A.md"), "its bytes here again, the kept note answers");
}

#[test]
fn search_cache_sc_16() {
    let one = turn();
    let mut f = Fix::new(&[("Out.md", "# Out\n\nzebra one\n"), ("Dir/In.md", "# In\n\nzebra two\n")]);
    f.serve();
    f.store_or("Dir/In.md", &f.model(), &[], &Q); // as the night read it: fresh
    let _one = settle(one);
    let (root, state) = (f.vault.path(), f.rig.state.as_path());
    let v = Vault::open(root).unwrap();
    let in_dir: Ask = ("zebra", None, Some("Dir"), 20, None, None, None);
    set(state, json!({"search_lane": "on", "router": "on"}), true);
    ask(root, state, plain("zebra"));
    assert!(note_cache::holds(&v.root, "Out.md") && note_cache::holds(&v.root, "Dir/In.md"));
    std::fs::remove_file(root.join("Out.md")).unwrap();
    assert!(ask(root, state, in_dir).contains("Dir/In.md"));
    assert!(note_cache::holds(&v.root, "Out.md"), "no vectors were asked for: the folder alone was walked and nothing is dropped");
    set(state, json!({"search_lane": "on"}), true);
    assert!(ask(root, state, in_dir).contains("Dir/In.md"));
    assert!(!note_cache::holds(&v.root, "Out.md") && note_cache::holds(&v.root, "Dir/In.md"), "the walk of the whole vault drops the note that left");
}
