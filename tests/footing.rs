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
