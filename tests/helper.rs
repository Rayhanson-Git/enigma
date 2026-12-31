//! acceptance/helper.yaml
mod common;
use common::fake_server::{Rig, alive, eventually, gone};
use enigma_mcp::helper::{self, Fault, Load, Settings};
use serde_json::{Value, json};
use std::time::{Duration, Instant, SystemTime};

fn soon(secs: u64) -> SystemTime {
    SystemTime::now() + Duration::from_secs(secs)
}

fn lock(rig: &Rig) -> Value {
    serde_json::from_slice(&std::fs::read(rig.state.join("helper.lock")).unwrap()).unwrap()
}

#[test]
fn helper_eh_01() {
    let rig = Rig::new();
    let wrong = Settings { model_sha256: "0".repeat(64), ..rig.settings.clone() };
    let e = helper::start(&rig.state, &wrong, Load::Text, soon(30)).err().expect("pin must fail");
    assert_eq!(e.fault, Fault::Pin);
    assert!(e.msg.contains("model.gguf"), "{}", e.msg);
    let gone = Settings { model: rig.dir.path().join("absent.gguf"), ..rig.settings.clone() };
    assert_eq!(helper::start(&rig.state, &gone, Load::Text, soon(30)).err().unwrap().fault, Fault::Pin);
    let no_media = Settings { mmproj: None, mmproj_sha256: None, ..rig.settings.clone() };
    assert_eq!(helper::start(&rig.state, &no_media, Load::Full, soon(30)).err().unwrap().fault, Fault::Pin);
    assert!(!rig.state.join("helper.lock").exists());
    assert!(rig.starts().is_empty(), "the server must not be started");
}

#[test]
fn helper_eh_02() {
    let rig = Rig::new();
    let h = helper::start(&rig.state, &rig.settings, Load::Full, soon(30)).unwrap();
    let port = h.port.to_string();
    let (model, media) = (rig.settings.model.to_string_lossy().into_owned(), rig.settings.mmproj.clone().unwrap().to_string_lossy().into_owned());
    let want: Vec<&str> = vec![
        "-m", &model, "--mmproj", &media, "--embedding", "-c", "8192", "-b", "8192", "-ub", "8192", "-np", "1", "--video-fps", "1", "--host",
        "127.0.0.1", "--port", &port, "--sleep-idle-seconds", "30", "--offline", "--no-webui",
    ];
    assert_eq!(rig.starts(), [want]);
    let l = lock(&rig);
    assert_eq!((l["pid"].as_u64(), l["port"].as_u64(), l["load"].as_str()), (Some(u64::from(h.pid)), Some(u64::from(h.port)), Some("full")));
    assert_eq!(l["model"], json!(helper::model_id(&rig.settings)));
    assert_eq!(l["server"], json!(rig.settings.server.to_string_lossy()));
    assert_eq!(l["started"].is_u64(), cfg!(any(windows, target_os = "macos", target_os = "linux")), "{l}");
    let (vectors, tokens) = h.embed(&[json!(helper::document("Note", "one")), json!(helper::document("Note", "two"))], soon(30)).unwrap();
    assert_eq!((vectors.len(), vectors[0].len(), tokens), (2, 4, 14));
    assert_ne!(vectors[0], vectors[1]);
    h.stop();
}

#[test]
fn helper_eh_03() {
    let rig = Rig::new();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    let pid = h.pid;
    assert!(alive(pid));
    h.stop();
    // on Windows the recorded pid is cmd.exe and the stand-in is its child Python: both end
    assert!(gone(pid) && gone(rig.server_pid()));
    assert!(!rig.state.join("helper.lock").exists());
}

#[test]
fn helper_eh_04() {
    let rig = Rig::new();
    let first = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    let again = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    assert_eq!((again.pid, again.port), (first.pid, first.port));
    assert_eq!(rig.starts().len(), 1);
    let full = helper::start(&rig.state, &rig.settings, Load::Full, soon(30)).unwrap();
    assert_ne!(full.pid, first.pid);
    assert!(gone(first.pid));
    let starts = rig.starts();
    assert_eq!(starts.len(), 2);
    assert!(starts[1].contains(&"--mmproj".to_string()) && !starts[0].contains(&"--mmproj".to_string()));
    full.stop();
}

#[test]
fn helper_eh_05() {
    let rig = Rig::new();
    std::fs::create_dir_all(&rig.state).unwrap();
    let model = helper::model_id(&rig.settings);
    let dead = json!({"pid": 2_000_000_000u32, "port": 9, "load": "text", "model": model, "server": rig.settings.server.to_string_lossy()});
    std::fs::write(rig.state.join("helper.lock"), dead.to_string()).unwrap();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    assert_eq!(lock(&rig)["pid"].as_u64(), Some(u64::from(h.pid)));
    h.stop();
    let other = json!({"pid": std::process::id(), "port": 9, "load": "text", "model": model, "server": "/no/such/llama-server"});
    std::fs::write(rig.state.join("helper.lock"), other.to_string()).unwrap();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    assert_ne!(h.pid, std::process::id());
    h.stop();
}

#[test]
fn helper_eh_06() {
    let rig = Rig::new();
    rig.behave(json!({"ready": false}));
    let clock = Instant::now();
    let e = helper::start(&rig.state, &rig.settings, Load::Text, soon(2)).err().expect("must not become ready");
    assert_eq!(e.fault, Fault::Start);
    assert!(clock.elapsed() < Duration::from_secs(9), "{:?}", clock.elapsed());
    assert!(eventually(|| !rig.server_running()));
    assert!(!rig.state.join("helper.lock").exists());
}

#[test]
fn helper_eh_11() {
    let rig = Rig::new();
    rig.behave(json!({"crash": "once"}));
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    let starts = rig.starts();
    let port = |args: &Vec<String>| args[args.iter().position(|a| a == "--port").unwrap() + 1].clone();
    assert_eq!(starts.len(), 2);
    assert_ne!(port(&starts[0]), port(&starts[1]));
    h.stop();
    let always = Rig::new();
    always.behave(json!({"crash": "always"}));
    let e = helper::start(&always.state, &always.settings, Load::Text, soon(30)).err().expect("must not start");
    assert_eq!((e.fault, always.starts().len()), (Fault::Start, 2));
    assert!(!always.state.join("helper.lock").exists());
}

#[test]
fn helper_eh_07() {
    let rig = Rig::new();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    let past = SystemTime::now() - Duration::from_secs(1);
    assert_eq!(h.embed(&[json!("x")], past).err().unwrap().fault, Fault::Deadline);
    assert_eq!(rig.requests(), 0);
    rig.behave(json!({"fail": true}));
    let e = h.embed(&[json!("x")], soon(30)).err().unwrap();
    assert_eq!(e.fault, Fault::Server);
    assert!(e.msg.contains("fake failure"), "{}", e.msg);
    h.stop();
}

#[test]
fn helper_eh_08() {
    assert_eq!(helper::document("Note", "x"), "title: Note | text: x");
    assert_eq!(helper::query("q"), "task: search result | query: q");
    assert_eq!(helper::image(b"abc", "a.PNG"), json!({"content": [{"type": "image_url", "image_url": {"url": "data:image/png;base64,YWJj"}}]}));
    assert_eq!(helper::image(b"abc", "b.jpg")["content"][0]["image_url"]["url"], json!("data:image/jpeg;base64,YWJj"));
    assert_eq!(helper::audio(b"abc"), json!({"content": [{"type": "input_audio", "input_audio": {"data": "YWJj", "format": "wav"}}]}));
    assert_eq!(helper::video(b"ab"), json!({"content": [{"type": "input_video", "input_video": {"data": "YWI="}}]}));
}

#[test]
fn helper_eh_09() {
    let rig = Rig::new();
    let budget = Duration::from_millis(300);
    assert_eq!(helper::query_vector(&rig.state, "q", budget), None);
    std::fs::create_dir_all(&rig.state).unwrap();
    let closed = json!({"pid": std::process::id(), "port": 1, "load": "text", "model": "m", "server": "/no/such/llama-server"});
    std::fs::write(rig.state.join("helper.lock"), closed.to_string()).unwrap();
    assert_eq!(helper::query_vector(&rig.state, "q", budget), None);
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    assert_eq!(helper::query_vector(&rig.state, "q", Duration::from_secs(5)).map(|v| v.len()), Some(4));
    rig.behave(json!({"delay": 3}));
    let clock = Instant::now();
    assert_eq!(helper::query_vector(&rig.state, "q", budget), None);
    assert!(clock.elapsed() < Duration::from_millis(1500), "{:?}", clock.elapsed());
    h.stop();
}

#[test]
fn helper_eh_10() {
    let rig = Rig::new();
    let s = Settings { model: "dir/embeddinggemma-2-BF16.gguf".into(), model_sha256: format!("ABCDEF0123456789{}", "A".repeat(48)), ..rig.settings.clone() };
    assert_eq!(helper::model_id(&s), "embeddinggemma-2-BF16:abcdef0123456789");
    let vars = |name: &str| match name {
        "ENIGMA_EG2_MODEL" => Some("/m/model.gguf".to_string()),
        "ENIGMA_EG2_MODEL_SHA256" => Some("ab".repeat(32)),
        _ => None,
    };
    let s = Settings::from(vars).unwrap();
    assert_eq!((s.server.to_string_lossy().as_ref(), s.idle_seconds, s.mmproj.is_none()), ("llama-server", 300, true));
    let e = Settings::from(|name: &str| (name == "ENIGMA_EG2_MODEL").then(|| "/m/model.gguf".to_string())).err().unwrap();
    assert_eq!((e.fault, e.msg.as_str()), (Fault::Pin, "eg2_model_sha256 is not set (the switch eg2_model_sha256, or the variable ENIGMA_EG2_MODEL_SHA256)"));
}

#[test]
fn helper_eh_12() {
    let rig = Rig::new();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    // attached once more, so its command line is read (Windows: once per process) before the lock is changed
    helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    let wrong = json!({"pid": h.pid, "port": h.port ^ 1, "load": "text", "model": helper::model_id(&rig.settings), "server": rig.settings.server.to_string_lossy()});
    std::fs::write(rig.state.join("helper.lock"), wrong.to_string()).unwrap();
    assert_eq!(helper::query_vector(&rig.state, "q", Duration::from_secs(2)), None);
    assert!(helper::stop_leftover(&rig.state));
    assert!(!rig.state.join("helper.lock").exists());
    assert!(alive(h.pid), "a process that is not the recorded server on its port is never signalled");
    h.stop();
}

#[test]
fn helper_eh_21() {
    let rig = Rig::new();
    let first = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    let mut l = lock(&rig);
    // as an older build wrote it: checked by the command line alone
    let started = l.as_object_mut().unwrap().remove("started").and_then(|t| t.as_u64());
    std::fs::write(rig.state.join("helper.lock"), l.to_string()).unwrap();
    let again = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    assert_eq!((again.pid, rig.starts().len()), (first.pid, 1));
    if cfg!(any(windows, target_os = "macos", target_os = "linux")) {
        // another creation time: the pid went to another program, which is never signalled
        l["started"] = json!(started.expect("this system reports creation times") + 1);
        std::fs::write(rig.state.join("helper.lock"), l.to_string()).unwrap();
        let new = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
        assert_ne!(new.pid, first.pid);
        assert_eq!(lock(&rig)["pid"].as_u64(), Some(u64::from(new.pid)));
        assert!(alive(first.pid), "a process with another creation time was signalled");
        common::fake_server::kill(first.pid);
        new.stop();
    } else {
        again.stop();
    }
}

#[test]
fn helper_eh_14() {
    let rig = Rig::new();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    // llama-server sends a NaN coordinate as null
    rig.behave(json!({"fixed": [1, null, 2]}));
    assert_eq!(h.embed(&[json!("x")], soon(30)).err().map(|e| e.fault), Some(Fault::Server));
    h.stop();
}

/// A test's child that is killed with its process group, and reaped, when the test fails before its own cleanup.
#[cfg(unix)]
struct Reap(Option<std::process::Child>);

#[cfg(unix)]
impl Drop for Reap {
    fn drop(&mut self) {
        if let Some(c) = self.0.as_mut() {
            unsafe { libc::kill(-(c.id() as i32), libc::SIGKILL) };
            let _ = c.wait();
        }
    }
}

#[test]
#[cfg(unix)] // A is a shell script that copies a lock in its SIGTERM trap; Windows ends a process at once (19 §3.4)
fn helper_eh_15() {
    let rig = Rig::new();
    std::fs::create_dir_all(&rig.state).unwrap();
    let root = rig.dir.path().canonicalize().unwrap();
    // A: a recorded server that, as it dies, leaves the lock of a query's new server B behind (22 §3)
    let a = root.join("a-server");
    std::fs::write(&a, "trap 'cp \"$1\" \"$2\"; exit 0' TERM\n: > \"$3\"\nwhile :; do sleep 0.1; done\n").unwrap();
    let b = json!({"pid": std::process::id(), "port": 7, "load": "text", "model": "m", "server": "/no/such/llama-server"});
    std::fs::write(root.join("b.lock"), b.to_string()).unwrap();
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.arg(&a).arg(root.join("b.lock")).arg(rig.state.join("helper.lock")).arg(root.join("trapped")).args(["--port", "5", "x"]);
    let mut a_run = Reap(Some(std::os::unix::process::CommandExt::process_group(&mut cmd, 0).spawn().unwrap()));
    let pid = a_run.0.as_ref().unwrap().id();
    let mine = json!({"pid": pid, "port": 5, "load": "text", "model": "m", "server": a.to_string_lossy()});
    std::fs::write(rig.state.join("helper.lock"), mine.to_string()).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while !root.join("trapped").exists() {
        assert!(Instant::now() < until, "A did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(helper::stop_leftover(&rig.state));
    assert!(!alive(pid));
    // A has ended: the guard is disarmed before its pid can be reused
    let _ = a_run.0.take().unwrap().wait(); // most likely collected already by stop_leftover
    assert_eq!(lock(&rig), b, "the lock of the server recorded after A died stays");
}

#[test]
fn helper_eh_17() {
    // plan R4: how long a first query after a start takes, where Windows reads the command line through PowerShell
    use std::io::Write;
    let rig = Rig::new();
    let h = helper::start(&rig.state, &rig.settings, Load::Text, soon(30)).unwrap();
    let mut took = vec![];
    for _ in 0..2 {
        let clock = Instant::now();
        assert_eq!(helper::query_vector(&rig.state, "q", Duration::from_secs(5)).map(|v| v.len()), Some(4), "after {took:?}");
        took.push(clock.elapsed());
    }
    // straight to stderr: the test harness does not hold it back as it does eprintln!
    let _ = writeln!(std::io::stderr(), "EH-17: first query after a start {:?}, second {:?}", took[0], took[1]);
    h.stop();
}

#[test]
fn helper_eh_19() {
    // a client reads the MCP server's output to its end: a model server its search started must not hold it open
    use std::io::{Read, Write};
    let rig = Rig::new();
    let vault = tempfile::tempdir().unwrap();
    std::fs::write(vault.path().join("Note.md"), "# Note\n\nOne note about the garden.\n").unwrap();
    let mut env = rig.env();
    env.extend([("ENIGMA_VAULT_PATH", vault.path().to_string_lossy().into_owned()), ("ENIGMA_STATE_DIR", rig.state.to_string_lossy().into_owned())]);
    let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut child = common::spawn(&pairs);
    let mut input = child.stdin.take().unwrap();
    for line in [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "probe", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "search_brain", "arguments": {"query": "garden"}}}),
    ] {
        writeln!(input, "{line}").unwrap();
    }
    drop(input);
    let (tx, rx) = std::sync::mpsc::channel();
    let pipes: [Box<dyn Read + Send>; 2] = [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    for mut pipe in pipes {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            let _ = tx.send(text);
        });
    }
    let status = child.wait().unwrap();
    let started = eventually(|| rig.state.join("helper.lock").exists());
    let ends: Vec<bool> = (0..2).map(|_| rx.recv_timeout(Duration::from_secs(10)).is_ok()).collect();
    let running = rig.server_running();
    helper::stop_leftover(&rig.state);
    assert!(status.success() && started && running, "the search started no server that ran on");
    assert_eq!(ends, [true, true], "the output stayed open while the model server ran");
}

#[cfg(unix)]
#[test]
fn helper_eh_26() {
    // 20 §4: a server that could not be checked was left running, and the line says so
    let d = tempfile::tempdir().unwrap();
    for dir in ["vault", "state", "empty"] {
        std::fs::create_dir(d.path().join(dir)).unwrap();
    }
    let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
    let file = d.path().join("state/helper.lock");
    std::fs::write(&file, json!({"pid": child.id(), "port": 9, "load": "text", "model": "m", "server": "/nowhere/llama-server"}).to_string()).unwrap();
    // with no ps to be found, no command line can be read
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"))
        .arg("stop")
        .arg(d.path().join("vault"))
        .arg("--state-dir")
        .arg(d.path().join("state"))
        .env("PATH", d.path().join("empty"))
        .output()
        .unwrap();
    let running = child.try_wait().unwrap().is_none();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!((o.status.code(), String::from_utf8_lossy(&o.stdout).as_ref()), (Some(0), "a model server could not be checked and was left running\n"));
    assert!(running && file.exists());
}
