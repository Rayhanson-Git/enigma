//! acceptance/footing.yaml: the cases are shell (spec/17-footing.md), run by dev/selftest.sh.
#![cfg(unix)]
use std::process::Command;

#[test]
fn footing_scripts() {
    let out = Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/selftest.sh")).output().unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
fn footing_no_temp_folder() {
    // the self-test removes its temporary folder at the end; when none could be made it must remove nothing,
    // above all not the folder it was started in
    let d = tempfile::tempdir().unwrap();
    let here = d.path().canonicalize().unwrap();
    std::fs::create_dir(here.join("stubs")).unwrap();
    std::fs::create_dir(here.join("work")).unwrap();
    std::fs::write(here.join("work/keep.txt"), "kept").unwrap();
    let stub = here.join("stubs/mktemp");
    std::fs::write(&stub, "#!/bin/bash\nexit 1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", here.join("stubs").display(), std::env::var("PATH").unwrap_or_default());
    let out = Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/selftest.sh")).current_dir(here.join("work")).env("PATH", path).output().unwrap();
    assert!(!out.status.success(), "a self-test with no temporary folder must fail");
    assert_eq!(std::fs::read_to_string(here.join("work/keep.txt")).unwrap_or_default(), "kept", "the folder it was started in was removed");
}

#[test]
fn footing_nw_30() {
    // NW-30: with no ENIGMA_STATE_DIR the night names the folder the servers derive (01 §4 step 2); the temporary
    // folder sits behind a symbolic link on macOS, and the link below adds one, so both must resolve the same way
    let d = tempfile::tempdir().unwrap();
    let vault = d.path().join("the vault");
    std::fs::create_dir(&vault).unwrap();
    let link = d.path().join("link");
    std::os::unix::fs::symlink(&vault, &link).unwrap();
    let conf = d.path().join("night.conf");
    let night = d.path().join("night");
    std::fs::write(&conf, format!("ENIGMA_BIN=/bin/true\nENIGMA_VAULT_PATH='{}'\nNIGHT_HOME='{}'\nSNAPSHOT_ROOT='{}'\n", link.display(), night.display(), d.path().join("snaps").display())).unwrap();
    let lib = concat!(env!("CARGO_MANIFEST_DIR"), "/dev/night/lib.sh");
    let home = d.path().join("home");
    let out = Command::new("bash").args(["-c", ". \"$1\" && printf %s \"$ENIGMA_STATE_DIR\"", "bash", lib]).env("ENIGMA_NIGHT_CONF", &conf).env_remove("ENIGMA_STATE_DIR").env("HOME", &home).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let derived = enigma_mcp::config::derived_state_dir(&link).unwrap();
    // the servers' HOME is this process's; only the folder named after the vault is compared
    assert_eq!(std::path::PathBuf::from(String::from_utf8(out.stdout).unwrap()), home.join(".enigma-mcp").join(derived.file_name().unwrap()));
}
