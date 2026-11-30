//! acceptance/helper.yaml, EH-13. A test file of its own: it sets proxy variables for its whole process.
#![cfg(unix)]
mod common;
use common::fake_server::Rig;
use enigma_mcp::helper::{self, Load};
use serde_json::json;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

#[test]
fn helper_eh_13() {
    // 19 §3: the helper is reached directly on loopback. A proxy named in the environment never sees a request,
    // or the text to embed would leave for another host.
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", proxy.local_addr().unwrap());
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    std::thread::spawn(move || {
        for _ in proxy.incoming() {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    for name in ["ALL_PROXY", "HTTP_PROXY", "HTTPS_PROXY", "http_proxy"] {
        // the only test of this process, set before anything reads the environment
        unsafe { std::env::set_var(name, &addr) };
    }
    unsafe { std::env::remove_var("NO_PROXY") };
    unsafe { std::env::remove_var("no_proxy") };
    let rig = Rig::new();
    let soon = SystemTime::now() + Duration::from_secs(30);
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon).expect("the helper starts whatever proxy the environment names");
    let (vectors, _) = h.embed(&[json!(helper::document("Note", "one"))], soon).unwrap();
    assert_eq!(vectors.len(), 1);
    assert!(helper::query_vector(&rig.state, "one", Duration::from_secs(5)).is_some());
    h.stop();
    assert_eq!(seen.load(Ordering::SeqCst), 0, "a request went to the proxy");
}
