//! acceptance/night_program.yaml: the snapshot (NP-10 to NP-14)
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

const ENTRIES: [&str; 7] = [".claude/settings.json", ".codex/config.toml", ".codex/auth.json", ".claude/.credentials.json", "tokens/x.json", "dir", "missing.json"];

fn put(root: &Path, rel: &str, text: &str) {
    let file = root.join(rel);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// The sandbox of the scripts' self-test: a vault, a state folder, a home; `models` adds the fetched models' folder.
fn sandbox(models: bool) -> TempDir {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "vault/Note.md", "note one\n");
    put(d.path(), "vault/Folder/In.md", "inner\n");
    put(d.path(), "state/manifest.json", "{\"hashes\": {\"Note.md\": \"h1\"}, \"failures\": {}}\n");
    std::fs::create_dir_all(d.path().join("state/caretaker.lock")).unwrap();
    if models {
        put(d.path(), "state/models/embed.gguf", "gigabytes");
    }
    for f in [".claude/settings.json", ".codex/config.toml", ".codex/auth.json", ".claude/.credentials.json", "tokens/x.json"] {
        put(d.path(), &format!("home/{f}"), f);
    }
    std::fs::create_dir_all(d.path().join("home/dir")).unwrap();
    d
}

struct Ran {
    code: i32,
    out: String,
    err: Vec<String>,
}

fn ran(o: std::process::Output) -> Ran {
    let mut err: Vec<String> = String::from_utf8_lossy(&o.stderr).lines().map(String::from).collect();
    err.sort();
    Ran { code: o.status.code().unwrap_or(-1), out: String::from_utf8_lossy(&o.stdout).trim_end().to_string(), err }
}

fn program(args: &[&str]) -> Ran {
    ran(Command::new(env!("CARGO_BIN_EXE_enigma-night")).arg("snapshot").args(args).env_remove("ENIGMA_STATE_DIR").env_remove("ENIGMA_VAULT_PATH").output().unwrap())
}

fn take(d: &TempDir, keep: &str) -> Ran {
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    let mut args = vec!["take".to_string(), p("vault"), "--state-dir".into(), p("state"), "--root".into(), p("snaps"), "--home".into(), p("home"), "--keep".into(), keep.into()];
    args.extend(ENTRIES.iter().flat_map(|e| ["--file".to_string(), e.to_string()]));
    program(&args.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Every file under `root` with its bytes, a link as its target; folders that hold nothing as themselves.
fn tree(root: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>) {
        let mut any = false;
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            any = true;
            let (path, rel) = (e.path(), e.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
            let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_symlink() {
                out.insert(rel, format!("link to {}", std::fs::read_link(&path).unwrap().display()));
            } else if kind.is_dir() {
                walk(&path, base, out);
            } else {
                out.insert(rel, String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned());
            }
        }
        if !any && dir != base {
            out.insert(format!("{}/", dir.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/")), String::new());
        }
    }
    let mut out = BTreeMap::new();
    if root.is_dir() {
        walk(root, root, &mut out);
    }
    out
}

fn dated(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 17 && b.iter().enumerate().all(|(i, c)| match i {
        4 | 7 => *c == b'-',
        10 => *c == b'_',
        _ => c.is_ascii_digit(),
    })
}

fn old_days(root: &Path) {
    for day in 1..=16 {
        std::fs::create_dir_all(root.join(format!("2026-01-{day:02}_000000"))).unwrap();
    }
}

fn entries(root: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(root).map(|d| d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    all.sort();
    all
}

#[test]
fn snapshot_np_10() {
    let d = sandbox(true);
    let r = take(&d, "14");
    assert_eq!(r.code, 0, "{:?}", r.err);
    let snap = PathBuf::from(&r.out);
    assert!(snap.parent() == Some(&d.path().join("snaps")) && dated(&snap.file_name().unwrap().to_string_lossy()), "{}", r.out);
    assert_eq!(tree(&snap.join("vault")), tree(&d.path().join("vault")));
    assert_eq!(tree(&snap.join("state")).keys().collect::<Vec<_>>(), ["manifest.json"]);
    assert_eq!(tree(&snap.join("harness")).keys().collect::<Vec<_>>(), [".claude/settings.json", ".codex/config.toml"]);
    assert_eq!(r.err, [".claude/.credentials.json", ".codex/auth.json", "dir", "tokens/x.json"].map(|e| format!("snapshot: skipped {e} (credential file or folder)")));
    assert_eq!(entries(&d.path().join("snaps")), [snap.file_name().unwrap().to_string_lossy().into_owned()], "no .partial is left");
    // written with the separator of Windows, it is the same file there
    assert_eq!(enigma_mcp::snapshot::is_credential(r".codex\auth.json"), cfg!(windows));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(d.path().join("snaps")).unwrap().permissions().mode() & 0o777, 0o700);
    }
}

#[test]
fn snapshot_np_11() {
    let d = sandbox(false);
    let root = d.path().join("snaps");
    old_days(&root);
    std::fs::write(root.join("2026-01-01_000000/PINNED"), "").unwrap();
    for other in ["replaced/keep", "other", "2026-01-16_000001.partial/vault"] {
        std::fs::create_dir_all(root.join(other)).unwrap();
    }
    put(d.path(), "outside/precious.txt", "keep me");
    #[cfg(unix)]
    {
        std::fs::remove_dir(root.join("2026-01-02_000000")).unwrap();
        std::os::unix::fs::symlink(d.path().join("outside"), root.join("2026-01-02_000000")).unwrap();
    }
    let r = take(&d, "14");
    assert_eq!(r.code, 0, "{:?}", r.err);
    let left = entries(&root);
    let days: Vec<&String> = left.iter().filter(|n| dated(n)).collect();
    // 2026-01-04 to 2026-01-16 and today's are the newest 14 dates; the pinned first day outlives them
    assert_eq!(days.len(), 15, "{left:?}");
    assert!(left.contains(&"2026-01-01_000000".to_string()) && !left.contains(&"2026-01-02_000000".to_string()) && !left.contains(&"2026-01-03_000000".to_string()) && left.contains(&"2026-01-04_000000".to_string()));
    assert!(!left.iter().any(|n| n.ends_with(".partial")) && root.join("replaced/keep").is_dir() && root.join("other").is_dir(), "{left:?}");
    assert_eq!(std::fs::read_to_string(d.path().join("outside/precious.txt")).unwrap(), "keep me");
}

#[test]
fn snapshot_np_12() {
    let d = sandbox(false);
    let root = d.path().join("snaps");
    old_days(&root);
    for keep in ["0", "00"] {
        let r = take(&d, keep);
        assert_eq!((r.code, r.err.as_slice()), (2, ["snapshot: --keep must be a whole number above 0".to_string()].as_slice()), "{keep}");
        assert_eq!(entries(&root).len(), 16, "nothing is made or removed");
    }
    assert_eq!(take(&d, "014").code, 0);
    assert_eq!(entries(&root).len(), 14, "014 is fourteen");
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    let refused = "snapshot: the snapshot folder must lie outside the vault and the state folder".to_string();
    for bad in [p("vault/snaps"), p("state/snaps"), p("")] {
        let before = tree(d.path());
        let r = program(&["take", &p("vault"), "--state-dir", &p("state"), "--root", &bad, "--home", &p("home")]);
        assert_eq!((r.code, r.err.as_slice(), r.out.as_str()), (2, [refused.clone()].as_slice(), ""), "{bad}");
        assert_eq!(tree(d.path()), before, "{bad}");
    }
    let gone = sandbox(false);
    std::fs::rename(gone.path().join("vault"), gone.path().join("vault.gone")).unwrap();
    let r = take(&gone, "14");
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains(&"snapshot: cannot copy the vault".to_string()), "{:?}", r.err);
    assert!(entries(&gone.path().join("snaps")).is_empty());
}

#[test]
fn snapshot_np_13() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("snaps");
    for name in ["2026-02-02_000000", "2026-02-01_000000", "2026-02-03_000000.partial"] {
        std::fs::create_dir_all(root.join(name)).unwrap();
    }
    let root_arg = root.to_string_lossy().into_owned();
    let r = program(&["list", "--root", &root_arg]);
    assert_eq!((r.code, r.out.as_str()), (0, "2026-02-01_000000\n2026-02-02_000000"));
    let r = program(&["pin", "2026-02-01_000000", "--root", &root_arg]);
    assert_eq!((r.code, r.out.as_str()), (0, "pinned 2026-02-01_000000"));
    assert_eq!(std::fs::read(root.join("2026-02-01_000000/PINNED")).unwrap(), b"");
    let r = program(&["pin", "latest", "--root", &root_arg]);
    assert_eq!((r.code, r.out.as_str()), (0, "pinned 2026-02-02_000000"));
    let r = program(&["pin", "nope", "--root", &root_arg]);
    assert_eq!((r.code, r.err.as_slice()), (2, ["pin: no snapshot nope".to_string()].as_slice()));
}

/// dev/night/snapshot.sh on a sandbox, with a night.conf that names its folders.
#[cfg(unix)]
fn script(d: &TempDir, args: &[&str]) -> Ran {
    script_of(d, "vault", "state", &ENTRIES, args)
}

#[cfg(unix)]
fn script_of(d: &TempDir, vault: &str, state: &str, files: &[&str], args: &[&str]) -> Ran {
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    let conf = format!(
        "ENIGMA_BIN=/bin/false\nENIGMA_VAULT_PATH=\"{}\"\nENIGMA_STATE_DIR=\"{}\"\nNIGHT_HOME=\"{}\"\nSNAPSHOT_ROOT=\"{}\"\nSNAPSHOT_HOME=\"{}\"\nSNAPSHOT_FILES=({})\n",
        p(vault), p(state), p("night"), p("snaps"), p("home"), files.join(" ")
    );
    std::fs::write(d.path().join("night.conf"), conf).unwrap();
    ran(Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/night/snapshot.sh")).args(args).env("ENIGMA_NIGHT_CONF", d.path().join("night.conf")).env("LC_ALL", "C").output().unwrap())
}

#[cfg(unix)]
#[test]
fn snapshot_np_14() {
    // side by side with dev/night/snapshot.sh, where bash is installed
    if Command::new("bash").arg("--version").output().is_err() {
        return;
    }
    // the sandbox's own path differs between the two runs; a line of `cp` itself is not the script's own
    let plain = |d: &TempDir, lines: &[String]| -> Vec<String> { lines.iter().filter(|l| l.starts_with("snapshot:")).map(|l| l.replace(&*d.path().to_string_lossy(), "N")).collect() };
    let snaps = |d: &TempDir| -> BTreeMap<String, String> {
        tree(&d.path().join("snaps")).into_iter().map(|(path, bytes)| (if path.starts_with("2026-01-") { path } else { path.split_once('/').map_or("NEW".into(), |(_, rest)| format!("NEW/{rest}")) }, bytes)).collect()
    };
    type Step = fn(&TempDir);
    let prepare: [(&str, Step); 3] = [
        ("a plain take", |_| {}),
        ("sixteen earlier days, one pinned", |d| {
            old_days(&d.path().join("snaps"));
            std::fs::write(d.path().join("snaps/2026-01-01_000000/PINNED"), "").unwrap();
            std::fs::create_dir_all(d.path().join("snaps/2026-01-16_000001.partial")).unwrap();
        }),
        ("the vault is gone", |d| std::fs::rename(d.path().join("vault"), d.path().join("vault.gone")).unwrap()),
    ];
    for (what, step) in prepare {
        let (ours, theirs) = (sandbox(false), sandbox(false));
        step(&ours);
        step(&theirs);
        let (a, b) = (take(&ours, "14"), script(&theirs, &["take"]));
        assert_eq!((a.code, plain(&ours, &a.err)), (b.code, plain(&theirs, &b.err)), "{what}");
        assert_eq!(snaps(&ours), snaps(&theirs), "{what}");
    }
    let (ours, theirs) = (sandbox(false), sandbox(false));
    for d in [&ours, &theirs] {
        old_days(&d.path().join("snaps"));
    }
    let root = ours.path().join("snaps").to_string_lossy().into_owned();
    for args in [&["list"][..], &["pin", "2026-01-05_000000"], &["pin", "latest"], &["pin", "nope"]] {
        let mut mine: Vec<&str> = args.to_vec();
        mine.extend(["--root", &root]);
        let (a, b) = (program(&mine), script(&theirs, args));
        assert_eq!((a.code, &a.out, &a.err), (b.code, &b.out, &b.err), "{args:?}");
    }
    assert_eq!(snaps(&ours), snaps(&theirs));
}

/// A path under `base`, part by part: joined as one piece it would keep its forward slashes on Windows, where the
/// program prints the system's own.
fn under(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |path, part| path.join(part))
}

fn restore(d: &TempDir, args: &[&str]) -> Ran {
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    let (vault, state, snaps, home) = (p("vault"), p("state"), p("snaps"), p("home"));
    let mut all = vec!["restore", &vault];
    all.extend(args);
    all.extend(["--state-dir", &state, "--root", &snaps, "--home", &home]);
    program(&all)
}

/// The sandbox with one snapshot, then changed: the note, and in the folder one file changed, one added, one gone.
fn changed() -> (TempDir, String) {
    let d = sandbox(false);
    put(d.path(), "vault/Folder/Gone.md", "gone\n");
    put(d.path(), "vault/Folder/Kept.md", "kept\n");
    let taken = take(&d, "14");
    assert_eq!(taken.code, 0, "{:?}", taken.err);
    let name = Path::new(&taken.out).file_name().unwrap().to_string_lossy().into_owned();
    put(d.path(), "vault/Note.md", "note changed\n");
    put(d.path(), "vault/Folder/In.md", "inner changed\n");
    put(d.path(), "vault/Folder/New.md", "new\n");
    std::fs::remove_file(d.path().join("vault/Folder/Gone.md")).unwrap();
    put(d.path(), "state/manifest.json", "{}\n");
    put(d.path(), "home/.claude/settings.json", "changed settings");
    (d, name)
}

/// What every refusal is asked with, and its line (NAME stands for the snapshot's name).
const REFUSALS: [(&[&str], &str); 9] = [
    (&["latest", "vault", ""], "restore: bad path"),
    (&["latest", "vault", "/abs/Note.md"], "restore: bad path"),
    (&["latest", "vault", "../x"], "restore: bad path"),
    (&["latest", "vault", "a/../b"], "restore: bad path"),
    (&["latest", "other", "Note.md"], "restore: KIND is vault, state or harness"),
    (&["latest", "harness", ".codex/auth.json"], "restore: refusing credential file .codex/auth.json"),
    (&["2020-01-01_000000", "vault", "Note.md"], "restore: no snapshot 2020-01-01_000000"),
    (&["latest", "vault", "nope.md"], "restore: nope.md is not in NAME/vault"),
    (&["latest", "harness", ".claude"], "restore: harness files are restored one at a time"),
];

#[test]
fn snapshot_np_15() {
    let (d, name) = changed();
    let before = tree(d.path());
    for (args, line) in REFUSALS {
        for apply in [&[][..], &["--apply"]] {
            let r = restore(&d, &[args, apply].concat());
            assert_eq!((r.code, r.err, r.out.as_str()), (2, vec![line.replace("NAME", &name)], ""), "{args:?}");
        }
    }
    assert_eq!(tree(d.path()), before, "a refusal changes nothing");
    // the vault is gone and no state folder is named: there is no folder to put a state file under
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    std::fs::rename(d.path().join("vault"), d.path().join("vault.gone")).unwrap();
    let r = program(&["restore", &p("vault"), "latest", "state", "manifest.json", "--root", &p("snaps"), "--apply"]);
    assert_eq!((r.code, r.err), (2, vec!["restore: the state folder is not known; name it with --state-dir".to_string()]));
}

#[test]
fn snapshot_np_16() {
    let (d, name) = changed();
    let before = tree(d.path());
    let p = |rel: &str| under(d.path(), rel).display().to_string();
    let snap = |rel: &str| under(&d.path().join("snaps").join(&name), rel).display().to_string();
    let lines = |r: &Ran| -> Vec<String> { r.out.lines().map(String::from).collect() };
    let r = restore(&d, &["latest", "vault", "Note.md"]);
    assert_eq!((r.code, lines(&r)), (0, vec![format!("differs: {}", p("vault/Note.md")), format!("snapshot copy: {}", snap("vault/Note.md"))]), "{:?}", r.err);
    let r = restore(&d, &[&name, "vault", "Folder/Gone.md"]);
    assert_eq!((r.code, lines(&r)), (0, vec![format!("absent: {}", p("vault/Folder/Gone.md")), format!("snapshot copy: {}", snap("vault/Folder/Gone.md"))]));
    assert_eq!(restore(&d, &["latest", "vault", "Folder/Kept.md"]).out, "same");
    let r = restore(&d, &["latest", "vault", "Folder"]);
    let (theirs, ours) = (Path::new(&snap("vault")).join("Folder"), d.path().join("vault").join("Folder"));
    assert_eq!(
        (r.code, lines(&r)),
        (0, vec![
            format!("Only in {}: Gone.md", theirs.display()),
            format!("Files {} and {} differ", theirs.join("In.md").display(), ours.join("In.md").display()),
            format!("Only in {}: New.md", ours.display()),
        ])
    );
    assert_eq!(tree(d.path()), before, "a preview changes nothing");
    // the folder as it was when the snapshot was taken
    put(d.path(), "vault/Folder/In.md", "inner\n");
    std::fs::remove_file(d.path().join("vault/Folder/New.md")).unwrap();
    put(d.path(), "vault/Folder/Gone.md", "gone\n");
    assert_eq!(restore(&d, &["latest", "vault", "Folder"]).out, "same");
}

/// What lies under ROOT/replaced, without the folder named for the moment and the process.
fn replaced(d: &TempDir) -> BTreeMap<String, String> {
    tree(&d.path().join("snaps/replaced")).into_iter().map(|(path, bytes)| (path.split_once('/').map_or(path.clone(), |(_, rest)| rest.to_string()), bytes)).collect()
}

fn hidden(dir: &Path) -> Vec<String> {
    entries(dir).into_iter().filter(|n| n.contains(".enigma-restore.")).collect()
}

#[test]
fn snapshot_np_17() {
    let (d, _) = changed();
    let p = |rel: &str| under(d.path(), rel).display().to_string();
    let read = |rel: &str| std::fs::read_to_string(d.path().join(rel)).unwrap_or_default();
    let r = restore(&d, &["latest", "vault", "Note.md", "--apply"]);
    assert_eq!((r.code, r.out.as_str()), (0, format!("restored {}", p("vault/Note.md")).as_str()), "{:?}", r.err);
    assert_eq!((read("vault/Note.md").as_str(), hidden(&d.path().join("vault"))), ("note one\n", vec![]));
    assert_eq!(replaced(&d), BTreeMap::from([("vault/Note.md".to_string(), "note changed\n".to_string())]));
    // the folder is put back whole; the present one is kept with what was added to it
    let r = restore(&d, &["latest", "vault", "Folder", "--apply"]);
    assert_eq!((r.code, r.out.as_str()), (0, format!("restored {}", p("vault/Folder")).as_str()), "{:?}", r.err);
    assert_eq!(tree(&d.path().join("vault/Folder")), BTreeMap::from([("Gone.md".into(), "gone\n".into()), ("In.md".into(), "inner\n".into()), ("Kept.md".into(), "kept\n".into())]));
    let kept = replaced(&d);
    assert_eq!((kept.get("vault/Folder/New.md").map(String::as_str), kept.get("vault/Folder/In.md").map(String::as_str)), (Some("new\n"), Some("inner changed\n")));
    // a file that was gone: put back, and nothing to keep
    std::fs::remove_file(d.path().join("vault/Folder/Gone.md")).unwrap();
    let before = replaced(&d).len();
    assert_eq!(restore(&d, &["latest", "vault", "Folder/Gone.md", "--apply"]).code, 0);
    assert_eq!((read("vault/Folder/Gone.md").as_str(), replaced(&d).len()), ("gone\n", before));
    // the state folder and the agent settings
    assert_eq!(restore(&d, &["latest", "state", "manifest.json", "--apply"]).code, 0);
    assert_eq!(restore(&d, &["latest", "harness", ".claude/settings.json", "--apply"]).code, 0);
    assert!(read("state/manifest.json").contains("\"Note.md\"") && read("home/.claude/settings.json") == ".claude/settings.json");
    assert_eq!(replaced(&d).get("harness/.claude/settings.json").map(String::as_str), Some("changed settings"));
}

#[cfg(unix)]
#[test]
fn snapshot_np_18() {
    if Command::new("bash").arg("--version").output().is_err() {
        return;
    }
    let ((ours, name), (theirs, their_name)) = (changed(), changed());
    let plain = |d: &TempDir, snapshot: &str, text: &str| text.replace(&*d.path().to_string_lossy(), "N").replace(snapshot, "NAME");
    for (args, _) in REFUSALS {
        let (a, b) = (restore(&ours, args), script(&theirs, &[&["restore"][..], args].concat()));
        assert_eq!((a.code, plain(&ours, &name, &a.err.join("\n")), &a.out), (b.code, plain(&theirs, &their_name, &b.err.join("\n")), &b.out), "{args:?}");
    }
    for rel in ["Folder/Kept.md", "Folder"] {
        let (a, b) = (restore(&ours, &["latest", "vault", rel]), script(&theirs, &["restore", "latest", "vault", rel]));
        assert_eq!((a.code, plain(&ours, &name, &a.out)), (b.code, plain(&theirs, &their_name, &b.out)), "{rel}");
    }
    for (kind, rel) in [("vault", "Note.md"), ("vault", "Folder"), ("state", "manifest.json"), ("harness", ".claude/settings.json")] {
        let (a, b) = (restore(&ours, &["latest", kind, rel, "--apply"]), script(&theirs, &["restore", "latest", kind, rel, "--apply"]));
        assert_eq!((a.code, plain(&ours, &name, &a.out), a.err), (b.code, plain(&theirs, &their_name, &b.out), b.err), "{kind} {rel}");
    }
    for part in ["vault", "state", "home"] {
        assert_eq!(tree(&ours.path().join(part)), tree(&theirs.path().join(part)), "{part}");
    }
    assert_eq!(replaced(&ours), replaced(&theirs));
}


/// The commands' own library calls, where a test needs a step to fail.
mod in_process {
    use super::*;
    use enigma_mcp::faults::{self, Fault};
    use enigma_mcp::snapshot::{Restore, Settings, restore, take};

    fn settings(d: &TempDir, files: &[&str]) -> Settings {
        let p = |rel: &str| d.path().join(rel);
        Settings { vault: p("vault"), state: p("state"), root: p("snaps"), keep: 14, home: p("home"), files: files.iter().map(|f| f.to_string()).collect() }
    }

    fn back(s: &Settings, rel: &str) -> (u8, String) {
        let done = restore(s, &Restore { name: "latest", kind: "vault", rel, apply: true }, &enigma_mcp::text::now());
        (done.code, done.out.unwrap_or_default() + &done.err.join("\n"))
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_np_48() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 {
            return; // no mode stops root
        }
        let d = sandbox(false);
        put(d.path(), "vault/Locked/sub/y.md", "as snapshotted\n");
        let s = settings(&d, &[]);
        assert_eq!(take(&s, &enigma_mcp::text::now()).code, 0);
        put(d.path(), "vault/Locked/sub/y.md", "written after the snapshot\n");
        let locked = d.path().join("vault/Locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let (code, line) = back(&s, "Locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!((code, line.as_str()), (1, "restore: cannot keep the present Locked; nothing was changed"));
        assert_eq!(std::fs::read_to_string(locked.join("sub/y.md")).unwrap(), "written after the snapshot\n");
        // across volumes the copy is whole before the removal fails half-way: the line says where the whole of it is
        faults::reset();
        faults::arm("restore_move", Fault::Os(18), 1);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let (code, line) = back(&s, "Locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        let kept = line.strip_prefix("restore: cannot keep the present Locked; part or all of the present Locked is missing there; the whole of it is ").unwrap_or_else(|| panic!("{line}"));
        assert_eq!((code, std::fs::read_to_string(PathBuf::from(kept).join("sub/y.md")).unwrap().as_str()), (1, "written after the snapshot\n"));
        std::fs::set_permissions(kept, std::fs::Permissions::from_mode(0o755)).unwrap(); // or the sandbox stays behind
    }

    #[test]
    fn snapshot_np_52() {
        faults::reset();
        let d = sandbox(false);
        let s = settings(&d, &[]);
        faults::arm("snapshot_name", Fault::Os(if cfg!(windows) { 32 } else { 13 }), 1); // a lock error: tried again
        assert_eq!(take(&s, &enigma_mcp::text::now()).code, 0);
        let whole = std::fs::read_dir(d.path().join("snaps")).unwrap().count();
        faults::arm("snapshot_name", Fault::Os(if cfg!(windows) { 1117 } else { 5 }), 1);
        assert_eq!(take(&s, &(enigma_mcp::text::now() + jiff::Span::new().seconds(5))).code, 1);
        assert_eq!(std::fs::read_dir(d.path().join("snaps")).unwrap().count(), whole, "the copy without a name stayed behind");
    }

    #[test]
    fn snapshot_np_49() {
        const OTHER_VOLUME: i32 = if cfg!(windows) { 17 } else { 18 };
        const IO: i32 = if cfg!(windows) { 1117 } else { 5 };
        faults::reset();
        let made = || {
            let d = sandbox(false);
            let s = settings(&d, &[]);
            assert_eq!(take(&s, &enigma_mcp::text::now()).code, 0);
            put(d.path(), "vault/Folder/In.md", "inner changed\n");
            (d, s)
        };
        let present = |d: &TempDir| std::fs::read_to_string(d.path().join("vault/Folder/In.md")).ok();

        let (d, s) = made();
        faults::arm("restore_move", Fault::Os(OTHER_VOLUME), 1);
        assert_eq!(back(&s, "Folder").0, 0);
        assert_eq!(present(&d).as_deref(), Some("inner\n"));
        assert!(replaced(&d).iter().any(|(path, text)| path.ends_with("vault/Folder/In.md") && text == "inner changed\n"), "{:?}", replaced(&d));

        let (d, s) = made();
        faults::arm("restore_place", Fault::Os(IO), 1);
        assert_eq!(back(&s, "Folder"), (1, "restore: cannot put Folder in place; nothing was changed".into()));
        assert_eq!(present(&d).as_deref(), Some("inner changed\n"));

        let (d, s) = made();
        faults::arm("restore_move", Fault::Short(0), 1); // the way there goes through
        faults::arm("restore_move", Fault::Os(IO), 1); // the way back does not
        faults::arm("restore_place", Fault::Os(IO), 1);
        let (code, line) = back(&s, "Folder");
        assert_eq!(code, 1);
        let kept = line.strip_prefix("restore: cannot put Folder in place; part or all of the present Folder is missing there; the whole of it is ").unwrap_or_else(|| panic!("{line}"));
        assert_eq!(std::fs::read_to_string(Path::new(kept).join("In.md")).unwrap(), "inner changed\n");
        assert_eq!(present(&d), None);
    }
}

#[test]
fn snapshot_np_47() {
    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    let file = p("home/.claude/settings.json");
    for entry in [file.as_str(), "../x", ""] {
        let line = format!("--file must be a path under the home folder, such as .claude/settings.json: {entry}");
        let o = program(&["take", &p("vault"), "--state-dir", &p("state"), "--root", &p("snaps"), "--home", &p("home"), "--file", entry]);
        assert_eq!((o.code, o.err), (2, vec![format!("snapshot: {line}")]));
        #[cfg(unix)]
        {
            let o = Command::new(env!("CARGO_BIN_EXE_enigma-mcp"))
                .args(["schedule", "print", "--job", "night", &p("vault"), "--", "--file", entry])
                .env("HOME", p("home"))
                .env("ENIGMA_SCHEDULE_AS", "linux")
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(2));
            assert!(String::from_utf8_lossy(&o.stderr).contains(&line), "{}", String::from_utf8_lossy(&o.stderr));
        }
    }
    #[cfg(unix)]
    for entry in [file.as_str(), "../x", "''"] {
        let o = script_of(&d, "vault", "state", &[entry], &["take"]);
        assert_eq!(o.code, 2, "{:?}", o.err);
        assert!(o.err[0].starts_with("snapshot: SNAPSHOT_FILES must be paths under the home folder"), "{:?}", o.err);
    }
    assert!(!d.path().join("snaps").exists());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), ".claude/settings.json");
}

#[cfg(unix)]
#[test]
fn snapshot_np_46() {
    use std::os::unix::fs::symlink;
    let linked = [".claude/settings.json", ".codex/config.toml", ".claude/gone.json"];
    for by_script in [false, true] {
        let d = sandbox(false);
        let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
        symlink(p("vault"), p("vault-link")).unwrap();
        symlink(p("state"), p("state-link")).unwrap();
        put(d.path(), "home/dotfiles/claude.json", "from the dotfiles");
        for (link, to) in [(linked[0], "home/dotfiles/claude.json"), (linked[1], "home/.codex/auth.json"), (linked[2], "home/nothing")] {
            let _ = std::fs::remove_file(p(&format!("home/{link}")));
            symlink(p(to), p(&format!("home/{link}"))).unwrap();
        }
        let taken = if by_script {
            script_of(&d, "vault-link", "state-link", &linked, &["take"])
        } else {
            program(&["take", &p("vault-link"), "--state-dir", &p("state-link"), "--root", &p("snaps"), "--home", &p("home"), "--file", linked[0], "--file", linked[1], "--file", linked[2]])
        };
        assert_eq!((taken.code, taken.err), (0, vec!["snapshot: skipped .codex/config.toml (credential file or folder)".to_string()]));
        let snap = PathBuf::from(&taken.out);
        let held = tree(&snap);
        for (path, text) in [("vault/Note.md", "note one\n"), ("vault/Folder/In.md", "inner\n"), ("harness/.claude/settings.json", "from the dotfiles")] {
            assert_eq!(held.get(path).map(String::as_str), Some(text), "{path} (script: {by_script}): {held:?}");
        }
        assert!(held.contains_key("state/manifest.json") && !held.values().any(|v| v.starts_with("link to ")), "{held:?}");
        put(d.path(), "home/dotfiles/claude.json", "changed since");
        assert_eq!(restore(&d, &["latest", "harness", linked[0], "--apply"]).code, 0);
        assert!(std::fs::symlink_metadata(p("home/.claude/settings.json")).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(p("home/dotfiles/claude.json")).unwrap(), "from the dotfiles");
        // a snapshot from before 2.1 holds the link alone
        std::fs::remove_file(snap.join("harness/.claude/settings.json")).unwrap();
        symlink(p("home/dotfiles/claude.json"), snap.join("harness/.claude/settings.json")).unwrap();
        let o = restore(&d, &["latest", "harness", linked[0], "--apply"]);
        assert_eq!(o.code, 2);
        assert!(o.err[0].contains("is only a link in"), "{:?}", o.err);
        assert_eq!(std::fs::read_to_string(p("home/dotfiles/claude.json")).unwrap(), "from the dotfiles");
    }
}

#[cfg(unix)]
#[test]
fn snapshot_np_54() {
    use std::os::unix::fs::PermissionsExt;
    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
    put(d.path(), "home/shut/AGENTS.md", "x");
    std::fs::set_permissions(p("home/shut"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let o = program(&["take", &p("vault"), "--state-dir", &p("state"), "--root", &p("snaps"), "--home", &p("home"), "--file", ".claude/settings.json/AGENTS.md", "--file", "shut/AGENTS.md", "--file", ".codex/config.toml"]);
    std::fs::set_permissions(p("home/shut"), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(o.code, 0, "{:?}", o.err);
    assert!(o.err.len() == 1 && o.err[0].starts_with("snapshot: skipped shut/AGENTS.md ("), "{:?}", o.err);
    let held = tree(&PathBuf::from(&o.out));
    assert!(held.contains_key("vault/Note.md") && held.contains_key("harness/.codex/config.toml"), "{held:?}");
    // the script asks `readlink -f` of a link only: a macOS before 12.3 has none
    let d = sandbox(false);
    put(d.path(), "bin/readlink", "#!/bin/sh\nexit 1\n");
    std::fs::set_permissions(d.path().join("bin/readlink"), std::fs::Permissions::from_mode(0o755)).unwrap();
    script_of(&d, "vault", "state", &[".claude/settings.json"], &["list"]);
    let path = format!("{}:{}", d.path().join("bin").display(), std::env::var("PATH").unwrap());
    let o = ran(Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/night/snapshot.sh")).arg("take").env("ENIGMA_NIGHT_CONF", d.path().join("night.conf")).env("PATH", path).output().unwrap());
    assert_eq!((o.code, &o.err), (0, &vec![]));
    assert!(tree(&PathBuf::from(&o.out)).contains_key("harness/.claude/settings.json"));
}

#[test]
fn snapshot_np_50() {
    let d = sandbox(false);
    let state = d.path().join("state");
    let o = Command::new(env!("CARGO_BIN_EXE_enigma-night")).current_dir(d.path().join("vault")).args(["snapshot", "take", ".", "--root", "snaps", "--state-dir"]).arg(&state).output().unwrap();
    let o = ran(o);
    assert_eq!((o.code, o.err), (2, vec!["snapshot: the snapshot folder must lie outside the vault and the state folder".to_string()]));
    assert!(!d.path().join("vault/snaps").exists());
    #[cfg(unix)]
    {
        let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
        std::os::unix::fs::symlink(p("vault"), p("linked")).unwrap();
        let o = program(&["take", &p("linked"), "--state-dir", &p("state"), "--root", &p("vault/snaps"), "--home", &p("home")]);
        assert_eq!(o.code, 2, "{:?}", o.err);
        assert!(!d.path().join("vault/snaps").exists());
        // the same folder typed in other letters, where the disk takes them for the same
        if d.path().join("VAULT").exists() {
            let o = program(&["take", &p("VAULT"), "--state-dir", &p("state"), "--root", &p("VAULT/snaps"), "--home", &p("home")]);
            assert_eq!(o.code, 2, "{:?}", o.err);
            assert!(!d.path().join("vault/snaps").exists());
        }
    }
}

#[cfg(unix)]
#[test]
fn snapshot_np_55() {
    // 37 §2 point 4: a folder the owner closed to others stays closed, in the snapshot and when it is put back
    use std::os::unix::fs::PermissionsExt;
    let d = sandbox(false);
    let private = d.path().join("vault/Private");
    put(d.path(), "vault/Private/a.md", "a\n");
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let snap = PathBuf::from(take(&d, "14").out);
    assert_eq!(mode(&snap.join("vault/Private")), 0o700);
    std::fs::remove_dir_all(&private).unwrap();
    assert_eq!(restore(&d, &["latest", "vault", "Private", "--apply"]).code, 0);
    assert_eq!((mode(&private), std::fs::read_to_string(private.join("a.md")).unwrap().as_str()), (0o700, "a\n"));
    // one note put back alone, its folder gone
    std::fs::remove_dir_all(&private).unwrap();
    assert_eq!(restore(&d, &["latest", "vault", "Private/a.md", "--apply"]).code, 0);
    assert_eq!(mode(&private), 0o700);
    // a folder shared with a group, which the umask would close; the state folder itself; a settings folder of the home
    let of = |rel: &str, bits: u32| std::fs::set_permissions(d.path().join(rel), std::fs::Permissions::from_mode(bits)).unwrap();
    let at = |rel: &str| mode(&d.path().join(rel));
    of("vault/Folder", 0o775);
    of("state", 0o700);
    of("home/.codex", 0o700);
    std::thread::sleep(std::time::Duration::from_secs(1)); // a snapshot's name has the second in it
    let snap = PathBuf::from(take(&d, "14").out);
    assert_eq!((mode(&snap.join("vault/Folder")), mode(&snap.join("state")), mode(&snap.join("harness/.codex"))), (0o775, 0o700, 0o700));
    for (gone, kind, rel, bits) in [("vault/Folder", "vault", "Folder", 0o775), ("vault/Folder", "vault", "Folder/In.md", 0o775), ("state", "state", "manifest.json", 0o700), ("home/.codex", "harness", ".codex/config.toml", 0o700)] {
        std::fs::remove_dir_all(d.path().join(gone)).unwrap();
        let o = restore(&d, &["latest", kind, rel, "--apply"]);
        assert_eq!((o.code, at(gone)), (0, bits), "{kind} {rel} {:?}", o.err);
    }
}

#[cfg(unix)]
#[test]
fn snapshot_np_56() {
    // 37 §2.1: nothing is read or written through a link on the way to the entry
    use std::os::unix::fs::symlink;
    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel);
    let text = |rel: &str| std::fs::read_to_string(p(rel)).unwrap();
    // the snapshot holds a linked folder as a link, so its files are the live ones and were never copied
    put(d.path(), "work/A.md", "old");
    symlink(p("work"), p("vault/Linked")).unwrap();
    assert_eq!(take(&d, "14").code, 0);
    put(d.path(), "work/A.md", "new");
    for apply in [&["latest", "vault", "Linked/A.md"][..], &["latest", "vault", "Linked/A.md", "--apply"]] {
        let o = restore(&d, apply);
        assert_eq!(o.code, 2, "{} {:?}", o.out, o.err);
        assert!(o.err[0].starts_with("restore: Linked/A.md is not in "), "{:?}", o.err);
    }
    assert_eq!(text("work/A.md"), "new");
    // the link itself is still put back
    std::fs::remove_file(p("vault/Linked")).unwrap();
    assert_eq!(restore(&d, &["latest", "vault", "Linked", "--apply"]).code, 0);
    assert!(std::fs::symlink_metadata(p("vault/Linked")).unwrap().file_type().is_symlink());
    // a folder that is a link to somewhere else by now
    std::fs::rename(p("vault/Folder"), p("outside")).unwrap();
    symlink(p("outside"), p("vault/Folder")).unwrap();
    // the entry itself: a link is no folder, whatever it leads to
    let o = restore(&d, &["latest", "vault", "Folder"]);
    assert!(o.code == 0 && o.out.starts_with("differs: "), "{}", o.out);
    put(d.path(), "outside/In.md", "changed outside\n");
    let o = restore(&d, &["latest", "vault", "Folder/In.md", "--apply"]);
    assert_eq!((o.code, o.err), (2, vec!["restore: Folder/In.md lies behind a link in the vault folder; nothing was changed".to_string()]));
    assert_eq!(text("outside/In.md"), "changed outside\n");
}

#[cfg(unix)]
#[test]
fn snapshot_np_57() {
    // 37 §2.1: a settings file that is a link to a credential file by now
    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel);
    assert_eq!(take(&d, "14").code, 0);
    std::fs::remove_file(p("home/.claude/settings.json")).unwrap();
    std::os::unix::fs::symlink(p("home/.codex/auth.json"), p("home/.claude/settings.json")).unwrap();
    let o = restore(&d, &["latest", "harness", ".claude/settings.json", "--apply"]);
    assert_eq!((o.code, o.err), (2, vec!["restore: refusing credential file .claude/settings.json".to_string()]));
    assert_eq!(std::fs::read_to_string(p("home/.codex/auth.json")).unwrap(), ".codex/auth.json");
}

#[test]
fn snapshot_np_62() {
    let today = enigma_mcp::text::now().date();
    let fresh = [today.yesterday().unwrap(), today].map(|day| format!("{}_000000.partial", day.strftime("%Y-%m-%d")));
    let takes: &[fn(&TempDir) -> Ran] = &[
        |d| take(d, "14"),
        #[cfg(unix)]
        |d| script(d, &["take"]),
    ];
    for (i, run) in takes.iter().enumerate() {
        let d = sandbox(false);
        for name in [fresh[0].as_str(), fresh[1].as_str(), "2026-01-16_000001.partial"] {
            put(d.path(), &format!("snaps/{name}/vault/x"), "half");
        }
        let r = run(&d);
        assert_eq!(r.code, 0, "{:?}", r.err);
        let left: Vec<String> = entries(&d.path().join("snaps")).into_iter().filter(|n| n.ends_with(".partial")).collect();
        assert_eq!(left, fresh, "script: {}", i == 1);
        assert!(fresh.iter().all(|name| d.path().join("snaps").join(name).join("vault/x").is_file()));
    }
    // a snapshot that began before midnight and ends after it: the day counts at the end
    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel);
    put(d.path(), &format!("snaps/{}/vault/x", fresh[1]), "half");
    let s = enigma_mcp::snapshot::Settings { vault: p("vault"), state: p("state"), root: p("snaps"), keep: 14, home: p("home"), files: vec![] };
    assert_eq!(enigma_mcp::snapshot::take(&s, &enigma_mcp::text::now().yesterday().unwrap()).code, 0);
    assert!(p("snaps").join(&fresh[1]).join("vault/x").is_file());
}

#[cfg(unix)]
#[test]
fn snapshot_np_68() {
    use std::os::unix::fs::symlink;
    let refused = vec!["restore: refusing credential file .claude/settings.json".to_string()];
    for by_script in [false, true] {
        let d = sandbox(false);
        let p = |rel: &str| d.path().join(rel);
        // the home folder's own name counts for nothing, also when HOME names it through a link
        std::fs::rename(p("home"), p("secret-home")).unwrap();
        symlink(p("secret-home"), p("home")).unwrap();
        put(d.path(), "home/secrets/claude.json", "from secrets");
        put(d.path(), "home/dotfiles/config.toml", "from the dotfiles");
        let link = |to: &str, entry: &str| {
            std::fs::remove_file(p(entry)).unwrap();
            symlink(p(to), p(entry)).unwrap();
        };
        link("home/dotfiles/config.toml", "home/.codex/config.toml");
        let run = || if by_script { script(&d, &["take"]) } else { take(&d, "14") };
        let taken = run();
        assert_eq!(tree(&PathBuf::from(&taken.out).join("harness")), BTreeMap::from([(".claude/settings.json".into(), ".claude/settings.json".into()), (".codex/config.toml".into(), "from the dotfiles".into())]), "{:?}", taken.err);
        link("home/secrets/claude.json", "home/.claude/settings.json");
        let args = ["latest", "harness", ".claude/settings.json", "--apply"];
        let o = if by_script { script(&d, &[&["restore"][..], &args].concat()) } else { restore(&d, &args) };
        assert_eq!((o.code, &o.err), (2, &refused), "script: {by_script}");
        assert_eq!(std::fs::read_to_string(p("home/secrets/claude.json")).unwrap(), "from secrets");
        // a folder stands there by now: it is never set aside for one file
        link("home/dotfiles", "home/.claude/settings.json");
        let o = if by_script { script(&d, &[&["restore"][..], &args].concat()) } else { restore(&d, &args) };
        assert_eq!((o.code, o.err), (2, vec!["restore: .claude/settings.json is a folder now; nothing was changed".to_string()]), "script: {by_script}");
        assert!(p("home/dotfiles/config.toml").is_file());
        link("home/secrets/claude.json", "home/.claude/settings.json");
        std::fs::remove_dir_all(p("snaps")).unwrap();
        let taken = run();
        assert!(taken.code == 0 && taken.err.contains(&"snapshot: skipped .claude/settings.json (credential file or folder)".to_string()), "script: {by_script} {:?}", taken.err);
        assert_eq!(tree(&PathBuf::from(&taken.out).join("harness")).keys().collect::<Vec<_>>(), [".codex/config.toml"]);
        // a plain file in a linked folder is no link: it is backed up as before
        let d = sandbox(false);
        std::fs::rename(d.path().join("home/.claude"), d.path().join("home/secret-dotfiles")).unwrap();
        symlink(d.path().join("home/secret-dotfiles"), d.path().join("home/.claude")).unwrap();
        let taken = if by_script { script(&d, &["take"]) } else { take(&d, "14") };
        assert!(PathBuf::from(&taken.out).join("harness/.claude/settings.json").is_file(), "script: {by_script} {:?}", taken.err);
    }
}

#[test]
fn snapshot_np_69() {
    let d = sandbox(false);
    let (old, new) = ("looks 1\n".to_string(), format!("looks 1\n{}\tno\n", "a".repeat(64)));
    put(d.path(), "state/gate/looks.tsv", &old);
    let taken = take(&d, "14");
    let name = Path::new(&taken.out).file_name().unwrap().to_string_lossy().into_owned();
    let said = |rel: &str| vec![format!("restore: {rel} holds your answers about pictures: with the ones of {name}, a no given since no longer holds; what is replaced is kept in {}", d.path().join("snaps").join("replaced").display())];
    // the same answers on both sides: nothing is lost, whatever else of the folder differs
    put(d.path(), "state/gate/released.tsv", "x\n");
    for rel in ["gate", "gate/looks.tsv"] {
        assert_eq!(restore(&d, &["latest", "state", rel]).err, Vec::<String>::new(), "{rel}");
    }
    for rel in ["gate", "gate/looks.tsv"] {
        put(d.path(), "state/gate/looks.tsv", &new);
        let o = restore(&d, &["latest", "state", rel]);
        assert_eq!((o.code, o.err), (0, said(rel)));
        assert!(!o.out.is_empty() && o.out != "same", "{}", o.out);
        let o = restore(&d, &["latest", "state", rel, "--apply"]);
        assert_eq!((o.code, o.err), (0, said(rel)));
        assert_eq!(o.out, format!("restored {}", under(&d.path().join("state"), rel).display()));
        assert_eq!(std::fs::read_to_string(d.path().join("state/gate/looks.tsv")).unwrap(), old);
        assert_eq!(replaced(&d).get("state/gate/looks.tsv"), Some(&new));
        std::fs::remove_dir_all(d.path().join("snaps/replaced")).unwrap();
        let o = restore(&d, &["latest", "state", rel]);
        assert_eq!((o.out.as_str(), o.err), ("same", vec![]));
    }
    // the folder typed in other letters, where the disk takes them for the same
    if d.path().join("state/GATE").exists() {
        put(d.path(), "state/gate/looks.tsv", &new);
        assert_eq!(restore(&d, &["latest", "state", "GATE"]).err, said("GATE"));
    }
    put(d.path(), "state/manifest.json", "{}\n");
    assert_eq!(restore(&d, &["latest", "state", "manifest.json", "--apply"]).err, Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn snapshot_sn_13() {
    use std::os::unix::fs::symlink;
    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel);
    let text = |rel: &str| std::fs::read_to_string(p(rel)).unwrap();
    put(d.path(), "work/A.md", "old");
    symlink(p("work"), p("vault/Linked")).unwrap();
    let taken = script(&d, &["take"]);
    let name = Path::new(&taken.out).file_name().unwrap().to_string_lossy().into_owned();
    put(d.path(), "work/A.md", "new");
    let o = script(&d, &["restore", "latest", "vault", "Linked/A.md", "--apply"]);
    assert_eq!((o.code, o.err), (2, vec![format!("restore: Linked/A.md is not in {name}/vault")]), "{}", o.out);
    assert_eq!(text("work/A.md"), "new");
    // the link itself is still put back
    std::fs::remove_file(p("vault/Linked")).unwrap();
    assert_eq!(script(&d, &["restore", "latest", "vault", "Linked", "--apply"]).code, 0);
    assert!(p("vault/Linked").is_symlink());
    std::fs::rename(p("vault/Folder"), p("outside")).unwrap();
    symlink(p("outside"), p("vault/Folder")).unwrap();
    put(d.path(), "outside/In.md", "changed outside\n");
    let o = script(&d, &["restore", "latest", "vault", "Folder/In.md", "--apply"]);
    assert_eq!((o.code, o.err), (2, vec!["restore: Folder/In.md lies behind a link in the vault folder; nothing was changed".to_string()]));
    assert_eq!(text("outside/In.md"), "changed outside\n");

    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel);
    symlink(p("vault"), p("linked")).unwrap();
    let take_to = |state: &str, root: &Path| {
        script_of(&d, "vault", state, &[], &["list"]); // writes the night.conf
        let conf = std::fs::read_to_string(p("night.conf")).unwrap() + &format!("SNAPSHOT_ROOT=\"{}\"\n", root.display());
        std::fs::write(p("night.conf"), conf).unwrap();
        ran(Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/night/snapshot.sh")).arg("take").current_dir(d.path()).env("ENIGMA_NIGHT_CONF", p("night.conf")).output().unwrap())
    };
    let mut bad = vec![("state", p("vault/snaps")), ("state", p("state/snaps")), ("state", d.path().to_path_buf()), ("state", p("linked/snaps")), ("state", PathBuf::from("vault/snaps")), ("later", p("later/snaps"))];
    if p("VAULT").exists() {
        bad.push(("state", p("VAULT/snaps")));
    }
    bad.push(("state", p("nowhere/../vault/snaps"))); // mkdir makes `nowhere`, and then the way leads into the vault
    for (state, root) in bad {
        let o = take_to(state, &root);
        assert_eq!((o.code, o.err, o.out.as_str()), (2, vec!["snapshot: the snapshot folder must lie outside the vault and the state folder".to_string()], ""), "{}", root.display());
        assert!(!p("vault/snaps").exists() && !p("state/snaps").exists() && !p("later").exists() && !entries(d.path()).iter().any(|n| n.starts_with("20")));
    }
    assert_eq!(take_to("state", &p("vault-snaps")).code, 0, "a name that only begins like the vault's");
}

#[cfg(unix)]
#[test]
fn snapshot_sn_14() {
    use std::os::unix::fs::symlink;
    let d = sandbox(false);
    let p = |rel: &str| d.path().join(rel);
    let text = |rel: &str| std::fs::read_to_string(p(rel)).unwrap();
    let settings = p("home/.claude/settings.json");
    let link = |to: &str| {
        std::fs::remove_file(&settings).unwrap();
        symlink(p(to), &settings).unwrap();
    };
    put(d.path(), "home/dotfiles/claude.json", "from the dotfiles");
    link("home/dotfiles/claude.json");
    let snap = PathBuf::from(script(&d, &["take"]).out);
    put(d.path(), "home/dotfiles/claude.json", "changed since");
    let back = || script(&d, &["restore", "latest", "harness", ".claude/settings.json", "--apply"]);
    let o = back();
    assert_eq!(o.code, 0, "{:?}", o.err);
    assert!(settings.is_symlink(), "the link was replaced by a file");
    assert_eq!(text("home/dotfiles/claude.json"), "from the dotfiles");
    assert_eq!(replaced(&d).get("harness/.claude/settings.json").map(String::as_str), Some("changed since"));
    link("home/.codex/auth.json");
    let o = back();
    assert_eq!((o.code, o.err), (2, vec!["restore: refusing credential file .claude/settings.json".to_string()]));
    assert_eq!(text("home/.codex/auth.json"), ".codex/auth.json");
    // a link that leads nowhere gives way to the copy, and is kept like anything that is replaced
    link("home/dotfiles/gone.json");
    assert_eq!(back().code, 0);
    assert!(!settings.is_symlink() && std::fs::read_dir(p("snaps/replaced")).unwrap().flatten().any(|e| e.path().join("harness/.claude/settings.json").is_symlink()));
    // a snapshot from before 2.1 holds the link alone
    link("home/dotfiles/claude.json");
    let held = snap.join("harness/.claude/settings.json");
    std::fs::remove_file(&held).unwrap();
    symlink(p("home/dotfiles/claude.json"), &held).unwrap();
    let o = back();
    assert_eq!((o.code, o.err), (2, vec![format!("restore: .claude/settings.json is only a link in {}; there is no copy to put back", snap.file_name().unwrap().to_string_lossy())]));
    assert!(settings.is_symlink());
}
