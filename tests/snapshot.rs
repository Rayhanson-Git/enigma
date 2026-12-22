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

#[cfg(unix)]
#[test]
fn snapshot_np_14() {
    // side by side with dev/night/snapshot.sh, where bash is installed
    if Command::new("bash").arg("--version").output().is_err() {
        return;
    }
    let script = |d: &TempDir, args: &[&str]| {
        let p = |rel: &str| d.path().join(rel).to_string_lossy().into_owned();
        let conf = format!(
            "ENIGMA_BIN=/bin/false\nENIGMA_VAULT_PATH=\"{}\"\nENIGMA_STATE_DIR=\"{}\"\nNIGHT_HOME=\"{}\"\nSNAPSHOT_ROOT=\"{}\"\nSNAPSHOT_HOME=\"{}\"\nSNAPSHOT_FILES=({})\n",
            p("vault"), p("state"), p("night"), p("snaps"), p("home"), ENTRIES.join(" ")
        );
        std::fs::write(d.path().join("night.conf"), conf).unwrap();
        ran(Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/night/snapshot.sh")).args(args).env("ENIGMA_NIGHT_CONF", d.path().join("night.conf")).output().unwrap())
    };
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
