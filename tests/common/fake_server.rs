//! A stand-in for `llama-server` (acceptance/helper.yaml, FAKE): takes the real flags, answers on loopback.
use enigma_mcp::helper::Settings;
use enigma_mcp::nightly::windows_command;
use enigma_mcp::store::sha256_hex;
use serde_json::Value;
use std::path::PathBuf;
use tempfile::TempDir;

const SCRIPT: &str = r#"#!/usr/bin/env python3
import hashlib, json, os, socketserver, sys, time
from http.server import BaseHTTPRequestHandler, HTTPServer

here = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]


def behave():
    try:
        with open(os.path.join(here, "behave.json")) as f:
            return json.load(f)
    except FileNotFoundError:
        return {}


def started():
    """Records this start. A start that loses its port to another program is not recorded: the helper repeats it."""
    log = os.path.join(here, "argv.json")
    runs = json.load(open(log)) if os.path.exists(log) else []
    json.dump(runs + [args], open(log, "w"))
    open(os.path.join(here, "pid"), "w").write(str(os.getpid()))


crash, crashed = behave().get("crash"), os.path.join(here, "crashed")
if crash == "always" or (crash == "once" and not os.path.exists(crashed)):
    started()
    open(crashed, "w").close()
    sys.exit("fake crash at start")
if behave().get("ready") is False:
    started()
    time.sleep(600)
time.sleep(behave().get("load", 0))  # loading the model: the port is not bound yet


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def reply(self, code, obj):
        body = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.reply(200, {"status": "ok"})

    def rerank(self, asked):
        with open(os.path.join(here, "reranked.json"), "w") as f:
            json.dump(asked, f)
        b = behave()
        time.sleep(b.get("rerank_delay", 0))
        if b.get("rerank_fail"):
            return self.reply(500, {"error": {"message": "fake failure"}})
        scores = [None if b.get("rerank_null") else float(b.get("prefer", "?") in d) for d in asked["documents"]]
        results = [{"index": i, "relevance_score": s} for i, s in enumerate(scores)]
        if b.get("rerank_twice"):
            results.append({"index": 0, "relevance_score": 9.0})
        self.reply(200, {"results": results})

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path == "/v1/rerank":
            return self.rerank(asked)
        inputs = asked["input"]
        with open(os.path.join(here, "requests.log"), "a") as f:
            for item in inputs:
                f.write(json.dumps(item)[:300] + "\n")
        b = behave()
        time.sleep(b.get("delay", 0))
        if b.get("fail") or any(b.get("fail_on") and b["fail_on"] in json.dumps(i) for i in inputs):
            return self.reply(500, {"error": {"message": "fake failure"}})
        data = []
        if b.get("fixed") is not None:
            return self.reply(200, {"data": [{"embedding": b["fixed"]} for _ in inputs], "usage": {"prompt_tokens": 7 * len(inputs)}})
        for item in inputs:
            digest = hashlib.sha256((b.get("salt", "") + json.dumps(item, sort_keys=True)).encode()).digest()
            data.append({"embedding": [(x + 1) / 256 for x in digest[:4]]})
        self.reply(200, {"data": data, "usage": {"prompt_tokens": 7 * len(inputs)}})


class Server(HTTPServer):
    allow_reuse_address = os.name != "nt"  # on Windows it lets a second server bind a port that is in use

    def server_bind(self):
        # HTTPServer looks up 127.0.0.1's name before it listens; on GitHub's macOS machines that can hang
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = "127.0.0.1", self.server_address[1]


server = Server(("127.0.0.1", int(args[args.index("--port") + 1])), Handler)
started()
server.serve_forever()
"#;

pub struct Rig {
    pub dir: TempDir,
    pub state: PathBuf,
    pub settings: Settings,
}

impl Rig {
    pub fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        // the real path: the helper finds its server again by the path in the process list. Not on Windows, where
        // it begins with \\?\, which cmd.exe refuses
        let root = if cfg!(windows) { dir.path().to_path_buf() } else { dir.path().canonicalize().unwrap() };
        // a folder with a space: the server's path is quoted on its command line
        let bin = root.join("llama server");
        std::fs::create_dir_all(&bin).unwrap();
        let server = if cfg!(windows) {
            std::fs::write(bin.join("fake-llama-server.py"), SCRIPT).unwrap();
            std::fs::write(bin.join("fake-llama-server.cmd"), "@python \"%~dp0fake-llama-server.py\" %*\r\n").unwrap();
            bin.join("fake-llama-server.cmd")
        } else {
            super::write_program(&bin.join("fake-llama-server"), SCRIPT);
            bin.join("fake-llama-server")
        };
        let file = |name: &str, body: &str| {
            std::fs::write(bin.join(name), body).unwrap();
            (bin.join(name), sha256_hex(body.as_bytes()))
        };
        let (model, model_sha256) = file("model.gguf", "text weights");
        let (mmproj, mmproj_sha256) = file("mmproj.gguf", "media weights");
        let settings = Settings { server, model, model_sha256, mmproj: Some(mmproj), mmproj_sha256: Some(mmproj_sha256), idle_seconds: 30 };
        Rig { state: root.join("state"), dir, settings }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.settings.server.with_file_name(name)
    }

    /// The argument list of every start so far.
    pub fn starts(&self) -> Vec<Vec<String>> {
        std::fs::read(self.file("argv.json")).map(|b| serde_json::from_slice(&b).unwrap()).unwrap_or_default()
    }

    pub fn behave(&self, how: Value) {
        std::fs::write(self.file("behave.json"), how.to_string()).unwrap();
    }

    /// The inputs the server was asked to embed so far, one JSON text each (cut at 300 characters).
    pub fn inputs(&self) -> Vec<String> {
        std::fs::read_to_string(self.file("requests.log")).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
    }

    /// The reranker's server (acceptance/rerank.yaml), up before a search; the media file stands in for its model.
    /// Attached once more, which reads its command line (Windows), as lane_rig's `serve` does.
    pub fn serve_reranker(&self) {
        let (model, model_sha256) = (self.settings.mmproj.clone().unwrap(), self.settings.mmproj_sha256.clone().unwrap());
        let s = Settings { model, model_sha256, mmproj: None, mmproj_sha256: None, ..self.settings.clone() };
        for _ in 0..2 {
            let by = std::time::SystemTime::now() + std::time::Duration::from_secs(30);
            enigma_mcp::helper::start(&self.state.join(enigma_mcp::helper::RERANK_DIR), &s, enigma_mcp::helper::Load::Rerank, by).unwrap();
        }
    }

    /// The switches that turn it on.
    pub fn rerank_on(&self, mut sw: Value) -> Value {
        let s = &self.settings;
        let own = serde_json::json!({"rerank": "on", "eg2_server": s.server, "eg2_model": s.model, "eg2_model_sha256": s.model_sha256, "rerank_model": s.mmproj, "rerank_model_sha256": s.mmproj_sha256});
        sw.as_object_mut().unwrap().extend(own.as_object().unwrap().clone());
        sw
    }

    /// The last question and texts the server was asked to rerank.
    pub fn reranked(&self) -> Option<Value> {
        std::fs::read(self.file("reranked.json")).ok().map(|b| serde_json::from_slice(&b).unwrap())
    }

    pub fn requests(&self) -> usize {
        self.inputs().len()
    }

    /// Is any process running this rig's server right now? On Windows: cmd.exe running the .cmd, or Python
    /// running the .py beside it.
    pub fn server_running(&self) -> bool {
        if cfg!(windows) {
            // the path is matched here, not in the query, or the query's own process would match
            let all = "Get-CimInstance Win32_Process | ForEach-Object { $_.CommandLine }";
            let out = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", all]).output().unwrap();
            let stem = self.settings.server.with_extension("");
            return windows_command(&String::from_utf8_lossy(&out.stdout)).contains(&windows_command(&stem.to_string_lossy()));
        }
        let out = std::process::Command::new("/bin/ps").args(["-Ao", "command="]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).contains(self.settings.server.to_string_lossy().as_ref())
    }

    /// The pid of the stand-in itself: on Windows the Python process, a child of the recorded cmd.exe.
    pub fn server_pid(&self) -> u32 {
        std::fs::read_to_string(self.file("pid")).unwrap().trim().parse().unwrap()
    }

    /// The variables that make a child process use this rig (19 §3.1).
    pub fn env(&self) -> Vec<(&'static str, String)> {
        let s = &self.settings;
        vec![
            ("ENIGMA_EG2_SERVER", s.server.to_string_lossy().into_owned()),
            ("ENIGMA_EG2_MODEL", s.model.to_string_lossy().into_owned()),
            ("ENIGMA_EG2_MODEL_SHA256", s.model_sha256.clone()),
            ("ENIGMA_EG2_MMPROJ", s.mmproj.clone().unwrap().to_string_lossy().into_owned()),
            ("ENIGMA_EG2_MMPROJ_SHA256", s.mmproj_sha256.clone().unwrap()),
        ]
    }
}

pub fn alive(pid: u32) -> bool {
    if cfg!(windows) {
        let filter = format!("PID eq {pid}");
        let out = std::process::Command::new("tasklist").args(["/FI", &filter, "/FO", "CSV", "/NH"]).output().unwrap();
        return String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""));
    }
    // a child that has exited but was not collected still answers signal 0, so ask for its state
    let out = std::process::Command::new("/bin/ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim_start().starts_with('Z')
}

/// Does `what` hold within 10 seconds? A process ended with its tree on Windows can be listed a moment longer.
pub fn eventually(what: impl Fn() -> bool) -> bool {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !what() {
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    true
}

/// Has the process ended (within 10 seconds)?
pub fn gone(pid: u32) -> bool {
    eventually(|| !alive(pid))
}

/// Kills a process at once, on Windows with every process it started.
pub fn kill(pid: u32) {
    let pid = pid.to_string();
    let _ = if cfg!(windows) {
        std::process::Command::new("taskkill").args(["/PID", &pid, "/T", "/F"]).output()
    } else {
        std::process::Command::new("/bin/kill").args(["-9", &pid]).output()
    };
}
