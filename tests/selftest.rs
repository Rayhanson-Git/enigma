//! acceptance/slow_brain.yaml: the self-test's queue (31 §7)
#![cfg(unix)]
mod common;
use common::lane_rig::*;
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, SystemTime};

/// Ten chats whose rows match every probe and Z, whose rows match none: a run queues Z's exchanges.
fn fix() -> Fix {
    let decoys: Vec<(String, String)> = (0..10).map(|i| (format!("Chats/D{i}.md"), chat(&[&format!("decoy question {i} about tides"), "answer"]))).collect();
    let z = three_chat();
    let mut notes: Vec<(&str, &str)> = decoys.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    notes.push(("Chats/Z.md", &z));
    let mut f = Fix::new(&notes);
    f.serve();
    for (p, _) in &decoys {
        f.store_or(p, &f.model(), &[], &Q);
    }
    f.store("Chats/Z.md", &f.model(), &[]);
    std::fs::create_dir_all(f.rig.state.join("selftest")).unwrap();
    f
}

fn run(f: &Fix) -> enigma_mcp::error::Result<String> {
    let v = enigma_mcp::vault::Vault::open(f.vault.path()).unwrap();
    enigma_mcp::selftest::run(&v, &f.rig.state, f.helper.as_ref().unwrap(), SystemTime::now() + Duration::from_secs(60), "2026-11-19")
}

#[test]
fn slow_brain_sb_30() {
    // CR027: the queue is replaced whole (a new file renamed over it), never rewritten in place
    let f = fix();
    let queue = f.rig.state.join(enigma_mcp::selftest::QUEUE);
    let old = r#"[{"at":"Chats/Old.md#t1","date":"2026-11-01"}]"#;
    std::fs::write(&queue, old).unwrap();
    let link = f.rig.state.join("q.link");
    std::fs::hard_link(&queue, &link).unwrap();
    let modes = common::modes_before_rename(&f.rig.state.join("selftest"));
    run(&f).unwrap();
    assert_eq!(*modes.borrow(), [0o600], "owner-only before it takes the queue's place");
    assert_eq!(std::fs::read_to_string(&link).unwrap(), old, "the old file was not written over");
    assert_ne!(std::fs::metadata(&queue).unwrap().ino(), std::fs::metadata(&link).unwrap().ino());
    let q = enigma_mcp::selftest::queue(&f.rig.state);
    assert_eq!(q, ["Chats/Old.md#t1", "Chats/Z.md#t1", "Chats/Z.md#t3", "Chats/Z.md#t5"]);
    // a queue cut short stops the self-test and is left byte for byte
    let cut = r#"[{"at":"#;
    std::fs::write(&queue, cut).unwrap();
    let e = run(&f).unwrap_err();
    assert!(e.msg.contains("queue.json"), "{}", e.msg);
    assert_eq!(std::fs::read_to_string(&queue).unwrap(), cut);
}
