//! acceptance/attachments.yaml
mod common;
use common::{now, write_file};
use enigma_mcp::attachments::{self, By, Class, Item};
use enigma_mcp::error::Kind;
use enigma_mcp::store::sha256_hex;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const B: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const DEAD: &str = "dddddddd-0000-4000-8000-000000000009";
const S: &str = "Exp/_source-export";
const ALPHA: &str = "Exp/Conversations/One/Alpha.md";
const BETA: &str = "Exp/Conversations/Two/Beta.md";
const INVENTORY: &str = "Exp/Attachment Inventory.md";
const CATALOG: &str = "Shared/catalog.json";

fn alpha_text() -> String {
    format!(
        "---\ntitle: Alpha\nconversation_id: {A}\n---\n# Alpha\n\n## Linked Attachments\n- [pic](../../_source-export/file_a1-pic.png) (png)\n- [doc](../../_source-export/user-U/h/mnt/data/file-b2-doc (1).pdf)\n- [both](../../_source-export/file_s1-both.png)\n- [voice](../../_source-export/{A}/audio/file_v1.wav)\n- [gone](../../_source-export/gone.png)\n- [web](https://example.com/x.png)\n- ![enc](../../_source-export/file_e1-my%20pic.png)\n\n## Conversation\n\nText.\r\nA line with another ending.\n"
    )
}

struct Ex {
    dir: TempDir,
    vault: PathBuf,
    state: PathBuf,
}

/// EX of the acceptance file.
fn ex() -> Ex {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let w = |rel: &str, text: &str| write_file(&vault, rel, text);
    w(ALPHA, &alpha_text());
    w(BETA, &format!("---\nconversation_id: {B}\n---\n# Beta\n\n- [both](../../_source-export/file_s1-both.png)\n"));
    w(INVENTORY, "# Attachment Inventory\n\n- [file_a1-pic.png](_source-export/file_a1-pic.png) (0.1 MB)\n- [file_o1-orphan.zip](_source-export/file_o1-orphan.zip)\n");
    w("Other.md", "# Other\n\n[p](Exp/_source-export/file_a1-pic.png) and [q](<Exp/_source-export/file_e1-my pic.png>)\n");
    for (rel, body) in [
        ("file_a1-pic.png", "A1"),
        ("file_s1-both.png", "S1"),
        ("file_e1-my pic.png", "E1"),
        ("file_d1-data.png", "D1"),
        ("file_x1-dead.png", "X1"),
        ("file_o1-orphan.zip", "O1"),
        ("user-U/h/mnt/data/file-b2-doc (1).pdf", "B2"),
        ("export_manifest.json", "{\"export_files\": [{\"path\": \"file_a1-pic.png\"}]}"),
    ] {
        w(&format!("{S}/{rel}"), body);
    }
    w(&format!("{S}/{A}/audio/file_v1.wav"), "V1");
    w(&format!("{S}/{A}/image/file_i1.png"), "I1");
    let data = json!([{"conversation_id": B, "mapping": {"m": {"parts": ["sediment://file_d1"]}}}, {"id": DEAD, "x": "file-service://file_x1"}]);
    w(&format!("{S}/conversations-000.json"), &data.to_string());
    let catalog = json!({"files": [{"path": format!("{S}/file_a1-pic.png"), "name": "file_a1-pic.png"}, {"path": format!("{S}/file_o1-orphan.zip")}, {"path": "Other.md"}]});
    w(CATALOG, &serde_json::to_string_pretty(&catalog).unwrap());
    // old, distinct times: a sort must give them back
    for (i, rel) in [ALPHA, BETA, INVENTORY, "Other.md", CATALOG].iter().enumerate() {
        let file = std::fs::OpenOptions::new().write(true).open(vault.join(rel)).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000 + i as u64, 123_000_000)).unwrap();
    }
    let hash = |rel: &str| sha256_hex(&std::fs::read(vault.join(rel)).unwrap());
    let manifest = json!({"hashes": {ALPHA: hash(ALPHA), BETA: hash(BETA), "Other.md": "an older hash"}, "failures": {}});
    std::fs::write(state.join("manifest.json"), manifest.to_string()).unwrap();
    Ex { dir, vault, state }
}

impl Ex {
    fn v(&self) -> Vault {
        Vault::open(&self.vault).unwrap()
    }

    fn states(&self) -> Vec<PathBuf> {
        vec![self.state.clone()]
    }

    fn sort(&self) -> enigma_mcp::error::Result<Vec<String>> {
        attachments::sort(&self.v(), "Exp", &[CATALOG.to_string()], &self.states(), &now())
    }

    fn undo(&self, apply: bool) -> Vec<String> {
        attachments::undo(&self.v(), &self.states(), apply).unwrap()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.vault.join(rel)).unwrap()
    }

    fn manifest(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.state.join("manifest.json")).unwrap()).unwrap()
    }

    fn journal(&self) -> Value {
        let run = std::fs::read_dir(self.state.join("attachment-sort")).unwrap().flatten().map(|e| e.path()).max().unwrap();
        serde_json::from_slice(&std::fs::read(run.join("journal.json")).unwrap()).unwrap()
    }
}

/// Every folder and every file of a tree: its bytes and its modification time.
fn tree(root: &Path) -> BTreeMap<String, Option<(Vec<u8>, SystemTime)>> {
    walkdir::WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .flatten()
        .map(|e| {
            let rel = e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            let file = e.file_type().is_file().then(|| (std::fs::read(e.path()).unwrap(), e.metadata().unwrap().modified().unwrap()));
            (rel, file)
        })
        .collect()
}

fn item<'a>(items: &'a [Item], name: &str) -> &'a Item {
    items.iter().find(|i| i.path.ends_with(name)).unwrap_or_else(|| panic!("no item {name}"))
}

#[test]
fn attachments_as_01() {
    let d = tempfile::tempdir().unwrap();
    for file in ["N/a.png", "N/b c.png", "N/d (1).png", "top.png"] {
        write_file(d.path(), file, "x");
    }
    let good = ["a.png", "./a.png", "../N/a.png", "/top.png", "b c.png", "b%20c.png", "<b c.png>", "d (1).png", "a.png \"title\"", "a.png#part"];
    let external = ["https://x/a.png", "mailto:a@b.c", "#heading", "sandbox:/mnt/a.png"];
    let bad = ["missing.png", "../../outside.png"];
    let links: String = good.iter().chain(&external).chain(&bad).map(|t| format!("- [x]({t})\n")).collect();
    write_file(d.path(), "N/n.md", &format!("# N\n\n{links}\n[x](a.png without its end\n"));
    let (table, broken) = attachments::link_table(&Vault::open(d.path()).unwrap()).unwrap();
    assert_eq!(table.len(), good.len(), "{table:?}");
    assert!(table.iter().all(|(note, _)| note == "N/n.md"));
    let files: Vec<&str> = table.iter().map(|(_, file)| file.as_str()).collect();
    assert_eq!(files.iter().filter(|f| **f == "N/a.png").count(), 5);
    assert!(files.contains(&"top.png") && files.contains(&"N/d (1).png"));
    assert_eq!(files.iter().filter(|f| **f == "N/b c.png").count(), 3);
    let targets: Vec<&str> = broken.iter().map(|(_, target)| target.as_str()).collect();
    assert_eq!(targets, bad);
}

fn night(args: &[&str]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_enigma-night"));
    for (k, _) in std::env::vars() {
        if k.starts_with("ENIGMA_") {
            cmd.env_remove(k);
        }
    }
    let out = cmd.args(args).output().unwrap();
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn attachments_as_02() {
    let d = tempfile::tempdir().unwrap();
    for file in ["N/a.png", "top.png"] {
        write_file(d.path(), file, "x");
    }
    write_file(d.path(), "N/n.md", "[a](a.png) [b](/top.png) [c](missing.png) [d](../../outside.png) [e](https://x/y)\n");
    let vault = d.path().to_str().unwrap();
    assert_eq!(night(&["links", vault]), (0, "links: 2 resolve, 2 do not\n".to_string()));
    let (_, listed) = night(&["links", vault, "--list"]);
    assert_eq!(listed, "links: 2 resolve, 2 do not\nN/n.md: missing.png\nN/n.md: ../../outside.png\n");
}

#[test]
fn attachments_as_03() {
    let ex = ex();
    let plan = attachments::plan(&ex.v(), "Exp", &[CATALOG.to_string()]).unwrap();
    let class = |name: &str| item(&plan.items, name).class;
    assert_eq!((class("conversations-000.json"), class("export_manifest.json")), (Class::Data, Class::Data));
    let voice = item(&plan.items, "file_v1.wav");
    assert_eq!((voice.class, voice.parents.as_slice(), voice.by, voice.to.as_ref()), (Class::Voice, &[ALPHA.to_string()][..], By::Link, None));
    let image = item(&plan.items, "file_i1.png");
    assert_eq!((image.class, image.parents.as_slice(), image.by, image.to.as_ref()), (Class::Sorted, &[ALPHA.to_string()][..], By::Folder, None));
    for (name, parents, by, folder) in [
        ("file_a1-pic.png", vec![ALPHA], By::Link, format!("{A}/files")),
        ("file_e1-my pic.png", vec![ALPHA], By::Link, format!("{A}/files")),
        ("file-b2-doc (1).pdf", vec![ALPHA], By::Link, format!("{A}/files")),
        ("file_s1-both.png", vec![ALPHA, BETA], By::Link, "_shared".to_string()),
        ("file_d1-data.png", vec![BETA], By::Data, format!("{B}/files")),
        ("file_x1-dead.png", vec![], By::Nothing, "_no-live-conversation".to_string()),
        ("file_o1-orphan.zip", vec![], By::Nothing, "_no-live-conversation".to_string()),
    ] {
        let it = item(&plan.items, name);
        assert_eq!((it.class, it.by), (Class::Loose, by), "{name}");
        assert_eq!(it.parents, parents, "{name}");
        assert_eq!(it.to.as_deref(), Some(format!("{S}/{folder}/{name}").as_str()), "{name}");
    }
    assert_eq!((plan.items.len(), plan.moves.len()), (11, 7));
}

#[test]
fn attachments_as_04() {
    let ex = ex();
    let before = tree(&ex.vault);
    let (code, said) = night(&["attachments", ex.vault.to_str().unwrap(), "--export", "Exp", "--catalog", CATALOG, "--state-dir", ex.state.to_str().unwrap()]);
    assert_eq!(code, 0, "{said}");
    let want = "attachments: 11 files in the export
  stay: 2 export data files, 1 voice clips, 1 already in a conversation's folder
  move: 7 loose files
    4 into their conversation's folder (2 folders)
    1 shared by several conversations, into _shared
    2 with no live conversation, into _no-live-conversation
  conversation known from: links 4, export data 1, nothing 2
  rewrite: 11 links and catalog paths in 5 files
  links today: 10 resolve, 1 do not
files with no live conversation:
  file_o1-orphan.zip
  file_x1-dead.png
dry run: nothing was changed; add --apply to sort
";
    assert_eq!(said, want);
    assert_eq!(tree(&ex.vault), before);
    assert!(!ex.state.join("attachment-sort").exists());
}

#[test]
fn attachments_as_05() {
    let taken = ex();
    write_file(&taken.vault, &format!("{S}/{A}/files/file_a1-pic.png"), "already here");
    let plan = attachments::plan(&taken.v(), "Exp", &[CATALOG.to_string()]).unwrap();
    assert_eq!(item(&plan.items, "_source-export/file_a1-pic.png").to.as_deref(), Some(format!("{S}/{A}/files/file_a1-pic (2).png").as_str()));

    let case = ex();
    write_file(&case.vault, &format!("{S}/{A}/files/FILE_A1-PIC.PNG"), "another file, another case");
    let plan = attachments::plan(&case.v(), "Exp", &[CATALOG.to_string()]).unwrap();
    assert_eq!(item(&plan.items, "_source-export/file_a1-pic.png").to.as_deref(), Some(format!("{S}/{A}/files/file_a1-pic (2).png").as_str()));

    let twice = ex();
    write_file(&twice.vault, "Exp/Conversations/One/Gamma.md", &format!("---\nconversation_id: {A}\n---\n[o](../../_source-export/file_o1-orphan.zip)\n"));
    let plan = attachments::plan(&twice.v(), "Exp", &[CATALOG.to_string()]).unwrap();
    assert_eq!(item(&plan.items, "file_o1-orphan.zip").to.as_deref(), Some(format!("{S}/{A}/files/file_o1-orphan.zip").as_str()));

    let titled = ex();
    write_file(&titled.vault, "Other.md", "[p](Exp/_source-export/file_a1-pic.png \"a title\")\n");
    let e = attachments::plan(&titled.v(), "Exp", &[]).err().expect("a link with a title must refuse the plan");
    assert!(e.msg.contains("title or a fragment"), "{e}");

    let wiki = ex();
    write_file(&wiki.vault, "Other.md", "See [[Exp/_source-export/file_a1-pic.png]].\n");
    let e = attachments::plan(&wiki.v(), "Exp", &[]).err().expect("a wikilink by path must refuse the plan");
    assert!(e.msg.contains("wikilinks"), "{e}");

    let escaped = ex();
    write_file(&escaped.vault, &format!("{S}/file_u1-é.png"), "U1");
    write_file(&escaped.vault, CATALOG, "{\"files\": [{\"path\": \"Exp/_source-export/file_u1-\\u00e9.png\"}]}");
    let e = attachments::plan(&escaped.v(), "Exp", &[CATALOG.to_string()]).err().expect("an escaped catalog path must refuse the plan");
    assert!(e.msg.contains("cannot rewrite"), "{e}");
}

#[test]
fn attachments_as_06() {
    let ex = ex();
    let (table, broken) = attachments::link_table(&ex.v()).unwrap();
    let lines = ex.sort().unwrap();
    assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 5 files rewritten, 10 links checked"), "{lines:?}");
    for (to, body) in [
        (format!("{A}/files/file_a1-pic.png"), "A1"),
        (format!("{A}/files/file_e1-my pic.png"), "E1"),
        (format!("{A}/files/file-b2-doc (1).pdf"), "B2"),
        ("_shared/file_s1-both.png".to_string(), "S1"),
        (format!("{B}/files/file_d1-data.png"), "D1"),
        ("_no-live-conversation/file_x1-dead.png".to_string(), "X1"),
        ("_no-live-conversation/file_o1-orphan.zip".to_string(), "O1"),
    ] {
        assert_eq!(ex.read(&format!("{S}/{to}")), body, "{to}");
    }
    assert!(!ex.vault.join(S).join("file_a1-pic.png").exists());
    let want = alpha_text()
        .replace("(../../_source-export/file_a1-pic.png)", &format!("(../../_source-export/{A}/files/file_a1-pic.png)"))
        .replace("(../../_source-export/user-U/h/mnt/data/file-b2-doc (1).pdf)", &format!("(../../_source-export/{A}/files/file-b2-doc (1).pdf)"))
        .replace("(../../_source-export/file_s1-both.png)", "(../../_source-export/_shared/file_s1-both.png)")
        .replace("(../../_source-export/file_e1-my%20pic.png)", &format!("(../../_source-export/{A}/files/file_e1-my%20pic.png)"));
    assert_eq!(ex.read(ALPHA), want);
    assert!(ex.read(INVENTORY).contains(&format!("](_source-export/{A}/files/file_a1-pic.png) (0.1 MB)")));
    assert!(ex.read(INVENTORY).contains("](_source-export/_no-live-conversation/file_o1-orphan.zip)"));
    assert_eq!(ex.read("Other.md"), format!("# Other\n\n[p](Exp/_source-export/{A}/files/file_a1-pic.png) and [q](<Exp/_source-export/{A}/files/file_e1-my pic.png>)\n"));
    let catalog: Value = serde_json::from_str(&ex.read(CATALOG)).unwrap();
    let paths: Vec<&str> = catalog["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(paths, [format!("{S}/{A}/files/file_a1-pic.png").as_str(), &format!("{S}/_no-live-conversation/file_o1-orphan.zip"), "Other.md"]);
    assert_eq!(catalog["files"][0]["name"], json!("file_a1-pic.png"));
    let (after, broken_after) = attachments::link_table(&ex.v()).unwrap();
    assert_eq!((after.len(), broken_after), (table.len(), broken));
    assert!(after.iter().all(|(_, file)| ex.vault.join(file).is_file()));
}

#[test]
fn attachments_as_07() {
    let ex = ex();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(ex.vault.join(ALPHA), std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let before = tree(&ex.vault);
    ex.sort().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(ex.vault.join(ALPHA)).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let hash = |rel: &str| sha256_hex(&std::fs::read(ex.vault.join(rel)).unwrap());
    assert_eq!(ex.manifest()["hashes"], json!({ALPHA: hash(ALPHA), BETA: hash(BETA), "Other.md": "an older hash"}));
    let after = tree(&ex.vault);
    for rel in [ALPHA, BETA, INVENTORY, "Other.md", CATALOG] {
        let (old, new) = (before[rel].as_ref().unwrap(), after[rel].as_ref().unwrap());
        assert_ne!(old.0, new.0, "{rel} must be rewritten");
        assert_eq!(old.1, new.1, "{rel} must keep its time");
    }
    assert!(!ex.vault.join(S).join("user-U").exists());
    for data in ["conversations-000.json", "export_manifest.json"] {
        assert_eq!(after[&format!("{S}/{data}")], before[&format!("{S}/{data}")]);
    }
    let journal = ex.journal();
    assert_eq!((journal["status"].as_str(), journal["moves"].as_array().map(Vec::len)), (Some("applied"), Some(7)));
    let run = std::fs::read_dir(ex.state.join("attachment-sort")).unwrap().flatten().next().unwrap().path();
    assert_eq!(std::fs::read_to_string(run.join("before").join(ALPHA)).unwrap(), alpha_text());
    let again = ex.sort().unwrap();
    assert_eq!(again.last().map(String::as_str), Some("nothing to sort"));
    assert_eq!(tree(&ex.vault), after);
}

#[test]
fn attachments_as_08() {
    let ex = ex();
    let before = tree(&ex.vault);
    let held = enigma_mcp::lock::acquire(&ex.state).unwrap();
    let e = ex.sort().expect_err("a held lock must stop the sort");
    assert!(e.is(Kind::LockBusy), "{e}");
    drop(held);
    assert_eq!(tree(&ex.vault), before);
}

#[test]
fn attachments_as_09() {
    let ex = ex();
    write_file(&ex.vault, &format!("{S}/_shared"), "a file where a folder is needed");
    let before = tree(&ex.vault);
    let manifest = ex.manifest();
    let e = ex.sort().expect_err("the move into _shared cannot be made");
    assert!(e.msg.contains("was put back (undo complete)"), "{e}");
    assert_eq!(tree(&ex.vault), before);
    assert_eq!(ex.manifest(), manifest);
    assert_eq!(ex.journal()["status"], json!("undone"));
}

#[cfg(unix)]
#[test]
fn attachments_as_19() {
    // 21 §5 step 4: a file that changed after the sort's first look at it is not rewritten
    use std::os::unix::fs::PermissionsExt;
    let ex = ex();
    std::fs::set_permissions(ex.vault.join(ALPHA), std::fs::Permissions::from_mode(0o600)).unwrap();
    let before = tree(&ex.vault);
    // the change: Alpha.md is a second name of the file the sort copies the catalog to, after its look at every note
    let copy = ex.state.join("attachment-sort").join(common::compact(&now())).join("before").join(CATALOG);
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::hard_link(ex.vault.join(ALPHA), &copy).unwrap();
    let e = ex.sort().expect_err("a note changed during the sort must stop it");
    assert!(e.msg.contains("was put back (undo complete)") && e.msg.contains("Alpha.md"), "{e}");
    assert_eq!(ex.read(ALPHA), ex.read(CATALOG));
    assert_eq!(std::fs::metadata(ex.vault.join(ALPHA)).unwrap().permissions().mode() & 0o777, 0o600);
    let after = tree(&ex.vault);
    for (path, was) in &before {
        if path != ALPHA {
            assert_eq!(&after[path], was, "{path}");
        }
    }
    assert_eq!(after.len(), before.len());
    assert_eq!(ex.journal()["status"], json!("undone"));
    // a catalog named twice is one rewrite: a second one would find the first one's bytes and stop the sort
    let twice = self::ex();
    let lines = attachments::sort(&twice.v(), "Exp", &[CATALOG.to_string(), CATALOG.to_string()], &twice.states(), &now()).unwrap();
    assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 5 files rewritten"), "{lines:?}");
}

#[test]
fn attachments_as_10() {
    let ex = ex();
    let (before, manifest) = (tree(&ex.vault), ex.manifest());
    ex.sort().unwrap();
    assert_ne!(tree(&ex.vault), before);
    let lines = ex.undo(true);
    assert_eq!(lines, ["undone: 7 files moved back, 5 files restored byte for byte"]);
    assert_eq!(tree(&ex.vault), before);
    assert_eq!(ex.manifest(), manifest);
    assert_eq!(ex.journal()["status"], json!("undone"));
    assert_eq!(ex.undo(true), ["nothing to undo"]);
}

#[test]
fn attachments_as_11() {
    let ex = ex();
    ex.sort().unwrap();
    let sorted = tree(&ex.vault);
    let lines = ex.undo(false);
    assert!(lines[0].starts_with("undo would move 7 files back and restore 5 rewritten files"), "{lines:?}");
    assert_eq!(tree(&ex.vault), sorted);
}

#[test]
fn attachments_as_12() {
    let ex = ex();
    let before = tree(&ex.vault);
    ex.sort().unwrap();
    let edited = format!("{}\nA line added after the sort.\n", ex.read(ALPHA));
    std::fs::write(ex.vault.join(ALPHA), edited).unwrap();
    let lines = ex.undo(true);
    assert_eq!(ex.read(ALPHA), format!("{}\nA line added after the sort.\n", alpha_text()));
    assert!(lines.iter().any(|l| l.contains("changed after the sort")) && lines.iter().any(|l| l.trim() == ALPHA), "{lines:?}");
    let after = tree(&ex.vault);
    for (path, was) in &before {
        if path != ALPHA {
            assert_eq!(&after[path], was, "{path}");
        }
    }
    assert_eq!(after.len(), before.len());
}

#[test]
fn attachments_as_13() {
    let ex = ex();
    let before = tree(&ex.vault);
    let beta = ex.read(BETA);
    ex.sort().unwrap();
    // as if the sort had stopped half way: one file not moved yet, one note not rewritten yet
    std::fs::rename(ex.vault.join(S).join("_shared/file_s1-both.png"), ex.vault.join(S).join("file_s1-both.png")).unwrap();
    std::fs::write(ex.vault.join(BETA), beta).unwrap();
    let run = std::fs::read_dir(ex.state.join("attachment-sort")).unwrap().flatten().next().unwrap().path();
    let mut journal = ex.journal();
    journal["status"] = json!("applying");
    std::fs::write(run.join("journal.json"), journal.to_string()).unwrap();
    let e = ex.sort().expect_err("a half-done sort must be undone first");
    assert!(e.msg.contains("stopped half way"), "{e}");
    // a newer run folder without a journal is a sort that never started: it is in nobody's way
    std::fs::create_dir_all(ex.state.join("attachment-sort/99991231-235959/before")).unwrap();
    ex.undo(true);
    let after = tree(&ex.vault);
    for (path, was) in &before {
        // Beta.md was put back by hand, so only its time differs
        assert_eq!(after[path].as_ref().map(|f| &f.0), was.as_ref().map(|f| &f.0), "{path}");
    }
    assert_eq!(after.len(), before.len());
    let _ = &ex.dir;
}

#[cfg(unix)]
#[test]
fn attachments_as_18() {
    // 21 §6: a move that stopped between its hard link and the old name's removal is undone
    let (ex, ex2) = (ex(), ex());
    let before = tree(&ex.vault);
    ex.sort().unwrap();
    let (old, new) = (ex.vault.join(S).join("file_s1-both.png"), ex.vault.join(S).join("_shared/file_s1-both.png"));
    std::fs::hard_link(&new, &old).unwrap();
    ex.undo(true);
    let after = tree(&ex.vault);
    for (path, was) in &before {
        assert_eq!(after[path].as_ref().map(|f| &f.0), was.as_ref().map(|f| &f.0), "{path}");
    }
    assert_eq!(after.len(), before.len());
    // two different files at both places stop the undo, and both stay
    ex2.sort().unwrap();
    let (old, new) = (ex2.vault.join(S).join("file_s1-both.png"), ex2.vault.join(S).join("_shared/file_s1-both.png"));
    std::fs::write(&old, "someone else's").unwrap();
    let sorted = tree(&ex2.vault);
    let e = attachments::undo(&ex2.v(), &ex2.states(), true).expect_err("two files must stop the undo");
    assert!(e.msg.contains("both"), "{e}");
    assert_eq!(std::fs::read(&old).unwrap(), b"someone else's");
    assert!(new.exists());
    // it stopped before it put anything back: no note restored, no other file moved
    assert!(tree(&ex2.vault) == sorted, "the refused undo changed the vault");
    assert_eq!(ex2.journal()["status"], json!("applied"));
    let _ = (&ex.dir, &ex2.dir);
}

#[cfg(unix)]
#[test]
fn attachments_as_20() {
    // 21 §6: a rewritten note that cannot be read stops the undo; it is not passed over
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("running as root, which reads past file modes: AS-20 not run");
        return;
    }
    let ex = ex();
    let (before, manifest) = (tree(&ex.vault), ex.manifest());
    ex.sort().unwrap();
    let beta = ex.vault.join(BETA);
    let mode = std::fs::metadata(&beta).unwrap().permissions();
    std::fs::set_permissions(&beta, std::fs::Permissions::from_mode(0o000)).unwrap();
    let e = attachments::undo(&ex.v(), &ex.states(), true).expect_err("an unreadable note must stop the undo");
    std::fs::set_permissions(&beta, mode).unwrap();
    assert!(e.msg.contains("Beta.md"), "{e}");
    // no file was moved back, and no sort is built on the half-undone run
    let journal = ex.journal();
    for pair in journal["moves"].as_array().unwrap() {
        assert!(!ex.vault.join(pair[0].as_str().unwrap()).exists() && ex.vault.join(pair[1].as_str().unwrap()).exists(), "{pair}");
    }
    assert_eq!(journal["status"], json!("applying"));
    assert!(ex.sort().expect_err("a half-undone run must stop a sort").msg.contains("stopped half way"));
    // readable again: the same command finishes it
    ex.undo(true);
    assert_eq!(tree(&ex.vault), before);
    assert_eq!(ex.manifest(), manifest);
    assert_eq!(ex.journal()["status"], json!("undone"));
    assert_eq!(ex.undo(true), ["nothing to undo"]);
}

#[test]
fn attachments_as_21() {
    // 21 §6: a note changed after the sort keeps its change and only its links go back. A save that lands while
    // the undo works on that note was replaced by the bytes made from the older read.
    let ex = ex();
    ex.sort().unwrap();
    let beta = ex.vault.join(BETA);
    let first = format!("{}\nA line added after the sort.\n", ex.read(BETA));
    std::fs::write(&beta, &first).unwrap();
    let second = format!("{first}A save made during the undo.\n");
    let (path, text) = (beta.clone(), second.clone());
    enigma_mcp::faults::act("undo_look", move || std::fs::write(&path, &text).unwrap());
    let e = attachments::undo(&ex.v(), &ex.states(), true).expect_err("a save made during the undo must stop it");
    enigma_mcp::faults::reset();
    assert!(e.msg.contains("Beta.md") && e.msg.contains("changed after it was read"), "{e}");
    assert_eq!(ex.read(BETA), second, "the save stays");
    let journal = ex.journal();
    for pair in journal["moves"].as_array().unwrap() {
        assert!(!ex.vault.join(pair[0].as_str().unwrap()).exists() && ex.vault.join(pair[1].as_str().unwrap()).exists(), "{pair}");
    }
    assert_eq!(journal["status"], json!("applying"));
    // the same command finishes it: the save is kept and its links point back
    let lines = ex.undo(true);
    assert!(lines.iter().any(|l| l.contains(BETA)), "{lines:?}");
    let now = ex.read(BETA);
    assert!(now.contains("A save made during the undo.") && now.contains("A line added after the sort.") && !now.contains("_shared/"), "{now}");
    assert_eq!(ex.journal()["status"], json!("undone"));
}

#[cfg(unix)] // elsewhere two names are never known to be one file (21 §4), so there the catalog is planned twice
#[test]
fn attachments_as_22() {
    // 21 §5: a catalog named twice is one rewrite, also when the two names differ only in case on a volume that
    // takes them for one file. The second rewrite found the first one's bytes and the whole sort was put back.
    let ex = ex();
    let shouted = "Shared/CATALOG.JSON";
    if !ex.vault.join(shouted).exists() {
        eprintln!("this volume tells names apart by case: AS-22 not run");
        return;
    }
    let lines = attachments::sort(&ex.v(), "Exp", &[CATALOG.to_string(), shouted.to_string()], &ex.states(), &now()).unwrap();
    assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 5 files rewritten"), "{lines:?}");
}

#[cfg(unix)]
#[test]
fn attachments_as_23() {
    // 21 §4: two hard-linked names of a catalog are two directory entries, and a rewrite replaces one name. On a
    // volume that tells names apart by case, two such names spelled alike apart from case were taken for one.
    let ex = ex();
    let shouted = "Shared/CATALOG.JSON";
    if ex.vault.join(shouted).exists() {
        eprintln!("this volume takes names differing only in case for one file: AS-23 not run");
        return;
    }
    let before = ex.read(CATALOG);
    std::fs::hard_link(ex.vault.join(CATALOG), ex.vault.join(shouted)).unwrap();
    let lines = attachments::sort(&ex.v(), "Exp", &[CATALOG.to_string(), shouted.to_string()], &ex.states(), &now()).unwrap();
    assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 6 files rewritten"), "{lines:?}");
    assert!(ex.read(CATALOG) != before && ex.read(shouted) == ex.read(CATALOG), "both names hold the rewritten catalog");
}

#[cfg(unix)]
#[test]
fn attachments_as_24() {
    // 21 §4: on a volume that takes names differing only in case for one file, two such spellings are one directory
    // entry however many other names the file has. A catalog with a hard link elsewhere was planned twice, and the
    // second rewrite found the first one's bytes and the whole sort was put back.
    let ex = ex();
    let shouted = "SHARED/CATALOG.JSON";
    if !ex.vault.join(shouted).exists() {
        eprintln!("this volume tells names apart by case: AS-24 not run");
        return;
    }
    let elsewhere = ex.dir.path().join("catalog-elsewhere.json");
    std::fs::hard_link(ex.vault.join(CATALOG), &elsewhere).unwrap();
    let before = ex.read(CATALOG);
    let lines = attachments::sort(&ex.v(), "Exp", &[CATALOG.to_string(), shouted.to_string()], &ex.states(), &now()).unwrap();
    assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 5 files rewritten"), "{lines:?}");
    assert!(ex.read(CATALOG) != before && std::fs::read_to_string(&elsewhere).unwrap() == before, "one name is replaced; the other name keeps the old bytes");
}

#[test]
fn attachments_as_25() {
    // 21 §5: a stop between the staging of a rewrite and its rename leaves the staged file. The same command then
    // took its own leftover for somebody's file and refused every retry, and the open run stopped the next sort too.
    let ex = ex();
    ex.sort().unwrap();
    let changed = format!("{}\nA line added after the sort.\n", ex.read(BETA));
    std::fs::write(ex.vault.join(BETA), &changed).unwrap();
    let staged = || tree(&ex.vault).keys().filter(|rel| rel.contains(".enigma-sort")).count();
    enigma_mcp::faults::act("sort_staged", || panic!("the process stops here (AS-25)"));
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| attachments::undo(&ex.v(), &ex.states(), true)));
    enigma_mcp::faults::reset();
    assert!(stopped.is_err(), "the undo was to stop at its first staged file");
    assert_eq!(staged(), 1, "the stop leaves the staged file");
    assert_eq!(ex.journal()["status"], json!("applying"));
    // the same command finishes it and takes its own leftover away
    let lines = ex.undo(true);
    assert!(lines.iter().any(|l| l.contains(BETA)), "{lines:?}");
    assert_eq!(staged(), 0);
    let now = ex.read(BETA);
    assert!(now.contains("A line added after the sort.") && !now.contains("_shared/"), "{now}");
    assert_eq!(ex.journal()["status"], json!("undone"));
    // the sort itself stopped there: its note is unchanged, so the undo has nothing to restore in it, and the
    // staged file beside it goes all the same
    let ex = self::ex();
    let before = tree(&ex.vault);
    enigma_mcp::faults::act("sort_staged", || panic!("the process stops here (AS-25, the sort)"));
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ex.sort()));
    enigma_mcp::faults::reset();
    assert!(stopped.is_err(), "the sort was to stop at its first staged file");
    ex.undo(true);
    assert_eq!(tree(&ex.vault), before);
}

#[cfg(unix)]
#[test]
fn attachments_as_26() {
    // 21 §4: a catalog named in another case than its folder lists it by is that entry, on a volume that takes the
    // two spellings for one file. The rewrite was kept under the name as typed, the check of what is left behind
    // read the old bytes under the listed name, and the plan was refused, alone or named first of two spellings.
    let shouted = "SHARED/CATALOG.JSON";
    for named in [vec![shouted], vec![shouted, CATALOG]] {
        let ex = ex();
        if !ex.vault.join(shouted).exists() {
            eprintln!("this volume tells names apart by case: AS-26 not run");
            return;
        }
        let before = tree(&ex.vault);
        let named: Vec<String> = named.iter().map(|n| n.to_string()).collect();
        let lines = attachments::sort(&ex.v(), "Exp", &named, &ex.states(), &now()).unwrap();
        assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 5 files rewritten"), "{lines:?}");
        assert!(ex.journal()["rewrites"].as_array().unwrap().iter().any(|w| w["path"] == CATALOG), "the journal holds the listed name");
        ex.undo(true);
        assert_eq!(tree(&ex.vault), before);
    }
}

#[test]
fn attachments_as_27() {
    // 21 §5: the staged name fits where the note's own name fits. It held the whole name of the note, so a note
    // whose name fills most of the 255 bytes a folder allows could not be staged, and the sort was put back.
    let ex = ex();
    let long = format!("{}.md", "n".repeat(236));
    write_file(&ex.vault, &long, "# Long\n\n[p](Exp/_source-export/file_a1-pic.png)\n");
    let before = tree(&ex.vault);
    let lines = ex.sort().unwrap();
    assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 6 files rewritten"), "{lines:?}");
    assert!(ex.read(&long).contains(&format!("{S}/{A}/files/file_a1-pic.png")), "{}", ex.read(&long));
    ex.undo(true);
    assert_eq!(tree(&ex.vault), before);
}

#[test]
fn attachments_as_28() {
    // 21 §5: nothing is taken away at a staged name on the name alone. A retry stages under the run's next free
    // name and afterwards takes away only its own bytes; a file somebody else put there, an empty one and one
    // that cannot be read stay. The retry and the undo removed whatever stood at the name.
    let stop_undo = |somebody: &dyn Fn(&Path)| {
        let ex = ex();
        ex.sort().unwrap();
        std::fs::write(ex.vault.join(BETA), format!("{}\nA line added after the sort.\n", ex.read(BETA))).unwrap();
        enigma_mcp::faults::act("sort_staged", || panic!("the process stops here (AS-28)"));
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| attachments::undo(&ex.v(), &ex.states(), true)));
        enigma_mcp::faults::reset();
        let staged: Vec<String> = tree(&ex.vault).keys().filter(|rel| rel.contains(".enigma-sort")).cloned().collect();
        assert!(stopped.is_err() && staged.len() == 1);
        let name = ex.vault.join(&staged[0]);
        somebody(&name);
        // the same command finishes beside it
        ex.undo(true);
        assert_eq!(ex.journal()["status"], json!("undone"));
        let now = ex.read(BETA);
        assert!(now.contains("A line added after the sort.") && !now.contains("_shared/"), "{now}");
        (ex, name)
    };
    // the run's own leftover goes once the file is in place
    let (ex, name) = stop_undo(&|_| {});
    assert!(!name.exists() && !tree(&ex.vault).keys().any(|rel| rel.contains(".enigma-sort")));
    // somebody's file, and an empty file, stay
    let (_ex, name) = stop_undo(&|name| std::fs::write(name, "somebody's file").unwrap());
    assert_eq!(std::fs::read_to_string(&name).unwrap(), "somebody's file");
    let (_ex, name) = stop_undo(&|name| std::fs::write(name, "").unwrap());
    assert_eq!(std::fs::read(&name).unwrap(), b"");
    #[cfg(unix)]
    {
        // a file that cannot be read is not known as the run's: it stays
        use std::os::unix::fs::PermissionsExt;
        let (_ex, name) = stop_undo(&|name| std::fs::set_permissions(name, std::fs::Permissions::from_mode(0o000)).unwrap());
        assert!(name.exists());
        std::fs::set_permissions(&name, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    // the sort stopped at its staged file, and somebody's file there instead: the undo leaves it
    let ex = self::ex();
    enigma_mcp::faults::act("sort_staged", || panic!("the process stops here (AS-28, the sort)"));
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ex.sort()));
    enigma_mcp::faults::reset();
    assert!(stopped.is_err());
    let left = tree(&ex.vault).keys().find(|rel| rel.contains(".enigma-sort")).cloned().unwrap();
    std::fs::write(ex.vault.join(&left), "somebody's file").unwrap();
    ex.undo(true);
    assert_eq!(std::fs::read_to_string(ex.vault.join(&left)).unwrap(), "somebody's file");
    assert_eq!(ex.journal()["status"], json!("undone"));
}

#[test]
fn attachments_as_29() {
    // 21 §4: a catalog typed with a `./` in its path is the file its folders list. Its rewrite was kept under the
    // typed path, so the check of what is left behind refused the plan, and typed beside its plain path the catalog
    // was planned twice and the sort was put back.
    let dotted = "./Shared/./catalog.json";
    for named in [vec![dotted], vec![CATALOG, dotted]] {
        let ex = ex();
        let before = tree(&ex.vault);
        let named: Vec<String> = named.iter().map(|n| n.to_string()).collect();
        let lines = attachments::sort(&ex.v(), "Exp", &named, &ex.states(), &now()).unwrap();
        assert!(lines.last().unwrap().starts_with("sorted: 7 files moved, 5 files rewritten"), "{lines:?}");
        assert!(ex.journal()["rewrites"].as_array().unwrap().iter().any(|w| w["path"] == CATALOG), "the journal holds the listed name");
        ex.undo(true);
        assert_eq!(tree(&ex.vault), before);
    }
}

#[test]
fn attachments_as_14() {
    let ex = ex();
    let settings = "Settings/plugin.json";
    let body = format!("{{\"x\": {{\"file_exclusions\": \"Untitled,{S}/file_x1-dead.png,Other.md,{S}/file_c1-one, two.png\"}}}}");
    write_file(&ex.vault, settings, &body);
    write_file(&ex.vault, &format!("{S}/file_c1-one, two.png"), "C1");
    let plan = attachments::plan(&ex.v(), "Exp", &[CATALOG.to_string(), settings.to_string()]).unwrap();
    let counted = plan.rewrites.iter().find(|r| r.path == settings).map(|r| r.count);
    assert_eq!(counted, Some(2), "a name with commas in a comma list is still one path");
    let e = attachments::plan(&ex.v(), "Exp", &[CATALOG.to_string()]).err().expect("an old place left in a settings file must refuse the plan");
    assert!(e.msg.contains(settings), "{e}");
    let before = tree(&ex.vault);
    attachments::sort(&ex.v(), "Exp", &[CATALOG.to_string(), settings.to_string()], &ex.states(), &now()).unwrap();
    let moved = format!("{S}/_no-live-conversation");
    assert_eq!(ex.read(settings), format!("{{\"x\": {{\"file_exclusions\": \"Untitled,{moved}/file_x1-dead.png,Other.md,{moved}/file_c1-one, two.png\"}}}}"));
    ex.undo(true);
    assert_eq!(tree(&ex.vault), before);
}

#[test]
fn attachments_as_15() {
    let ex = ex();
    write_file(&ex.vault, "Other.md", &format!("{}\n[r]: Exp/_source-export/file_a1-pic.png\n", ex.read("Other.md")));
    write_file(&ex.vault, "Notes/page.html", "<img src=\"../Exp/_source-export/file_s1-both.png\">\n");
    let before = tree(&ex.vault);
    let e = attachments::plan(&ex.v(), "Exp", &[CATALOG.to_string()]).err().expect("a reference-style link and an HTML src must refuse the plan");
    assert!(e.msg.contains("Other.md") && e.msg.contains("Notes/page.html"), "{e}");
    assert!(ex.sort().is_err());
    assert_eq!(tree(&ex.vault), before);
    // what does not move may be named anywhere
    let fine = self::ex();
    write_file(&fine.vault, "Notes/page.html", &format!("<audio src=\"../{S}/{A}/audio/file_v1.wav\"></audio> <img src=\"../{S}/gone.png\">\n"));
    attachments::plan(&fine.v(), "Exp", &[CATALOG.to_string()]).unwrap();
}

#[test]
fn attachments_as_16() {
    let ex = ex();
    write_file(&ex.vault, "Exp/Conversations/Bad.md", "---\nconversation_id: ../escape\n---\n[o](../_source-export/file_o1-orphan.zip)\n");
    let plan = attachments::plan(&ex.v(), "Exp", &[CATALOG.to_string()]).unwrap();
    assert_eq!(item(&plan.items, "file_o1-orphan.zip").to.as_deref(), Some(format!("{S}/_no-live-conversation/file_o1-orphan.zip").as_str()));
    assert!(plan.moves.iter().all(|(_, to)| to.starts_with(&format!("{S}/")) && !to.contains("..")), "{:?}", plan.moves);
}

#[test]
fn attachments_as_17() {
    // 21 §4: a loose note's own links would break when it moved, and the check after the sort would undo it
    let ex = ex();
    write_file(&ex.vault, &format!("{S}/notes.md"), "# Notes\n\n[pic](file_a1-pic.png)\n");
    let Err(e) = attachments::plan(&ex.v(), "Exp", &[CATALOG.to_string()]) else { panic!("a loose note with links was planned") };
    assert!(e.msg.contains(&format!("{S}/notes.md: a note with links would move")), "{e}");
    write_file(&ex.vault, &format!("{S}/notes.md"), "# Notes\n");
    let plan = attachments::plan(&ex.v(), "Exp", &[CATALOG.to_string()]).unwrap();
    assert!(plan.moves.iter().any(|(from, _)| from == &format!("{S}/notes.md")));
}

#[test]
fn attachments_as_30() {
    // 21 §6: a note changed since the sort that is no longer valid UTF-8 is never written back with other bytes
    let ex = ex();
    ex.sort().unwrap();
    let beta = ex.vault.join(BETA);
    let latin = [std::fs::read(&beta).unwrap(), b"caf\xe9\n".to_vec()].concat();
    std::fs::write(&beta, &latin).unwrap();
    let e = attachments::undo(&ex.v(), &ex.states(), true).expect_err("its links cannot be pointed back");
    assert!(e.msg.contains("Beta.md") && e.msg.contains("not valid UTF-8"), "{e}");
    assert_eq!(std::fs::read(&beta).unwrap(), latin);
    // with no link to point back there is nothing to write, and the undo goes on
    std::fs::write(&beta, b"caf\xe9\n").unwrap();
    ex.undo(true);
    assert_eq!(std::fs::read(&beta).unwrap(), b"caf\xe9\n");
    assert_eq!(ex.journal()["status"], json!("undone"));
}

#[test]
fn attachments_as_31() {
    // 21 §3: moving a link would move the file it leads to, so the plan refuses it by name
    let ex = ex();
    write_file(&ex.vault, "Mine/own.png", "OWN");
    // relative: a full path that goes through a short 8.3 name on Windows counts as one out of the vault
    common::symlink("../../Mine/own.png", &ex.vault.join(S).join("file_l1-link.png"));
    let e = ex.sort().unwrap_err();
    assert!(e.msg.contains("file_l1-link.png: a link stands in the export"), "{}", e.msg);
    assert_eq!(ex.read("Mine/own.png"), "OWN");
}

#[test]
fn attachments_as_32() {
    // 21 §4: a catalog may name a file as a key as well as in a value
    let ex = ex();
    let old = format!("{S}/file_a1-pic.png");
    write_file(&ex.vault, CATALOG, &json!({"seen": {(old.as_str()): {"at": 1}}, "last": old.as_str()}).to_string());
    ex.sort().unwrap();
    let new = format!("{S}/{A}/files/file_a1-pic.png");
    assert_eq!(serde_json::from_str::<Value>(&ex.read(CATALOG)).unwrap(), json!({"seen": {(new.as_str()): {"at": 1}}, "last": new.as_str()}));
    // and in keys alone
    let ex = self::ex();
    write_file(&ex.vault, CATALOG, &json!({(old.as_str()): 1}).to_string());
    ex.sort().unwrap();
    assert_eq!(serde_json::from_str::<Value>(&ex.read(CATALOG)).unwrap(), json!({(new.as_str()): 1}));
}

#[test]
fn attachments_as_33() {
    // 21 §4: an entry of the catalog that already stands under the new path is not lost to the moved one
    let ex = ex();
    let (old, new) = (format!("{S}/file_a1-pic.png"), format!("{S}/{A}/files/file_a1-pic.png"));
    let text = json!({(old.as_str()): 1, (new.as_str()): 2}).to_string();
    write_file(&ex.vault, CATALOG, &text);
    let e = ex.sort().unwrap_err();
    assert!(e.msg.contains("already has an entry"), "{}", e.msg);
    assert_eq!(ex.read(CATALOG), text);
}

#[test]
fn attachments_as_34() {
    // 21 §4: a path that begins with another file's path and a comma gets its own new place, not the other's
    let ex = ex();
    let (mut links, mut catalog) = (ex.read(BETA), serde_json::Map::new());
    for i in 0..8 {
        for name in [format!("p{i}.png"), format!("p{i}.png,x.png")] {
            write_file(&ex.vault, &format!("{S}/{name}"), &name);
            catalog.insert(format!("{S}/{name}"), json!(name));
        }
        links += &format!("- [x](../../_source-export/p{i}.png,x.png)\n");
    }
    write_file(&ex.vault, BETA, &links);
    write_file(&ex.vault, CATALOG, &serde_json::Value::Object(catalog).to_string());
    ex.sort().unwrap();
    let after: serde_json::Value = serde_json::from_str(&ex.read(CATALOG)).unwrap();
    for (path, name) in after.as_object().unwrap() {
        assert!(ex.vault.join(path).is_file() && path.ends_with(&format!("/{}", name.as_str().unwrap())), "{path} for {name}");
    }
}
