//! acceptance/footing.yaml: the cases are shell (spec/17-footing.md), run by dev/selftest.sh.
#![cfg(unix)]
use std::process::Command;

#[test]
fn footing_scripts() {
    let out = Command::new("bash").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/dev/selftest.sh")).output().unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
