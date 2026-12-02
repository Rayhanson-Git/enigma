//! acceptance/query_server.yaml
#![cfg(unix)]
mod common;
use common::fake_server::Rig;
use enigma_mcp::helper::{self, Load, Settings};
use serde_json::json;
use std::time::{Duration, Instant, SystemTime};

const BUDGET: Duration = Duration::from_secs(3);

fn ask(rig: &Rig, s: Option<&Settings>) -> Result<(String, Vec<f32>), String> {
    helper::query_or_start(&rig.state, s, "q", BUDGET)
}

fn done(rig: &Rig) -> bool {
    helper::stop_leftover(&rig.state)
}

#[test]
fn query_server_qs_01() {
    let rig = Rig::new();
    let e = ask(&rig, None).unwrap_err();
    assert!(e.contains("no model server is running"), "{e}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.starts().is_empty());
}

#[test]
fn query_server_qs_02() {
    let rig = Rig::new();
    let (model, v) = ask(&rig, Some(&rig.settings)).unwrap();
    assert_eq!(model, helper::model_id(&rig.settings));
    assert_eq!(v.len(), 4);
    let lock: serde_json::Value = serde_json::from_slice(&std::fs::read(rig.state.join("helper.lock")).unwrap()).unwrap();
    assert_eq!(lock["load"], "text");
    assert_eq!(rig.starts().len(), 1);
    assert!(!rig.starts()[0].contains(&"--mmproj".to_string()));
    done(&rig);
}

#[test]
fn query_server_qs_03() {
    let rig = Rig::new();
    std::thread::scope(|sc| {
        let hs: Vec<_> = (0..4).map(|_| sc.spawn(|| ask(&rig, Some(&rig.settings)))).collect();
        for h in hs {
            let _ = h.join().unwrap();
        }
    });
    assert_eq!(rig.starts().len(), 1);
    done(&rig);
}

#[test]
fn query_server_qs_04() {
    let rig = Rig::new();
    std::fs::create_dir_all(&rig.state).unwrap();
    let night = std::fs::File::create(rig.state.join("embed.lock")).unwrap();
    night.lock().unwrap();
    let e = ask(&rig, Some(&rig.settings)).unwrap_err();
    assert!(e.contains("night"), "{e}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(rig.starts().is_empty());
}

#[test]
fn query_server_qs_05() {
    let rig = Rig::new();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, SystemTime::now() + Duration::from_secs(30)).unwrap();
    rig.behave(json!({"delay": 6}));
    let clock = Instant::now();
    let e = ask(&rig, Some(&rig.settings)).unwrap_err();
    assert!(e.contains("did not answer within"), "{e}");
    assert!(clock.elapsed() < BUDGET + Duration::from_millis(1500), "{:?}", clock.elapsed());
    assert!(common::fake_server::alive(h.pid));
    assert_eq!(rig.starts().len(), 1);
    h.stop();
}

#[test]
fn query_server_qs_06() {
    let rig = Rig::new();
    let wrong = Settings { model_sha256: "0".repeat(64), ..rig.settings.clone() };
    let e = ask(&rig, Some(&wrong)).unwrap_err();
    assert!(e.contains("pin"), "{e}");
    let clock = Instant::now();
    let again = ask(&rig, Some(&wrong)).unwrap_err();
    assert!(again.contains("pin"), "{again}");
    assert!(clock.elapsed() < Duration::from_secs(1));
    assert!(rig.starts().is_empty());
}

#[test]
fn query_server_qs_07() {
    let rig = Rig::new();
    rig.behave(json!({"ready": false}));
    let clock = Instant::now();
    let e = ask(&rig, Some(&rig.settings)).unwrap_err();
    assert!(e.contains("starting"), "{e}");
    assert!(clock.elapsed() < BUDGET + Duration::from_millis(1500));
    assert_eq!(rig.starts().len(), 1);
    done(&rig);
}

/// Waits until no start holds helper.start.lock, so a test never stops a server a start is still waiting for.
fn settled(rig: &Rig) {
    let f = std::fs::File::open(rig.state.join(helper::START_LOCK)).unwrap();
    let clock = Instant::now();
    while f.try_lock().is_err() {
        assert!(clock.elapsed() < Duration::from_secs(10), "a start still holds the lock");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn query_server_qs_08() {
    let rig = Rig::new();
    let wrong = Settings { model_sha256: "0".repeat(64), ..rig.settings.clone() };
    assert!(ask(&rig, Some(&wrong)).unwrap_err().contains("pin"));
    rig.behave(json!({"load": 1.5}));
    let e = helper::query_or_start(&rig.state, Some(&rig.settings), "q", Duration::from_millis(300)).unwrap_err();
    assert!(e.contains("starting"), "{e}");
    // the start goes on in its own thread: wait until it has recorded a live server, or the wrong pin finds none
    let recorded = || {
        let lock = std::fs::read(rig.state.join(helper::LOCK)).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        lock.and_then(|l| l["pid"].as_u64()).is_some_and(|pid| common::fake_server::alive(pid as u32))
    };
    let clock = Instant::now();
    while !recorded() {
        assert!(clock.elapsed() < Duration::from_secs(10), "no live server was recorded");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (model, v) = ask(&rig, Some(&wrong)).expect("the recorded server is waited for while it loads");
    assert_eq!((model, v.len()), (helper::model_id(&rig.settings), 4));
    assert_eq!(rig.starts().len(), 1);
    settled(&rig);
    done(&rig);
}

#[test]
fn query_server_qs_09() {
    let rig = Rig::new();
    std::fs::create_dir_all(&rig.state).unwrap();
    let held = std::fs::File::create(rig.state.join(helper::START_LOCK)).unwrap();
    held.lock().unwrap();
    let clock = Instant::now();
    match helper::start(&rig.state, &rig.settings, Load::Full, SystemTime::now() + Duration::from_millis(500)) {
        Ok(h) => {
            h.stop();
            panic!("the night started a server while a query's start held the lock");
        }
        Err(e) => assert_eq!(e.fault, helper::Fault::Start, "{e}"),
    }
    assert!(clock.elapsed() < Duration::from_millis(1500), "{:?}", clock.elapsed());
    assert!(rig.starts().is_empty());
    std::thread::scope(|sc| {
        let night = sc.spawn(|| helper::start(&rig.state, &rig.settings, Load::Full, SystemTime::now() + Duration::from_secs(30)));
        std::thread::sleep(Duration::from_secs(1));
        let waited = rig.starts().is_empty() && !rig.state.join("helper.lock").exists();
        held.unlock().unwrap();
        let h = night.join().unwrap().unwrap();
        assert_eq!(rig.starts().len(), 1);
        h.stop();
        assert!(waited, "nothing starts while a query's start holds the lock");
    });
}

#[test]
fn query_server_qs_10() {
    let rig = Rig::new();
    let night = helper::start(&rig.state, &rig.settings, Load::Text, SystemTime::now() + Duration::from_secs(30)).unwrap();
    std::process::Command::new("/bin/kill").args(["-9", &night.pid.to_string()]).status().unwrap();
    assert!(ask(&rig, Some(&rig.settings)).is_ok(), "the query starts its own server");
    let ours = rig.server_pid();
    settled(&rig);
    night.stop();
    let lock = std::fs::read(rig.state.join("helper.lock")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let running = common::fake_server::alive(ours);
    if !done(&rig) {
        let _ = std::process::Command::new("/bin/kill").arg(ours.to_string()).status(); // the lock was lost: stop it all the same
    }
    assert_eq!(lock.map(|l| l["pid"].clone()), Some(json!(ours)), "helper.lock still names the query's server");
    assert!(running);
}
