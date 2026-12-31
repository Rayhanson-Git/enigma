//! acceptance/models.yaml
mod common;
use common::bin;
use enigma_mcp::models::{Row, fetch};
use enigma_mcp::store::sha256_hex;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

/// A stand-in server: every request's head is kept, and `answer` gives the bytes sent back before the line closes.
struct Server {
    base: String,
    heads: Arc<Mutex<Vec<String>>>,
}

fn serve(answer: impl Fn(&str) -> Vec<u8> + Send + 'static) -> Server {
    serve_on(TcpListener::bind("127.0.0.1:0").unwrap(), answer)
}

fn serve_on(listener: TcpListener, answer: impl Fn(&str) -> Vec<u8> + Send + 'static) -> Server {
    let base = format!("http://{}", listener.local_addr().unwrap());
    let heads = Arc::new(Mutex::new(Vec::new()));
    let kept = heads.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream): std::io::Result<TcpStream> = stream else { continue };
            let (mut head, mut byte) = (Vec::new(), [0u8; 1]);
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).to_lowercase();
            kept.lock().unwrap().push(head.clone());
            let _ = stream.write_all(&answer(&head));
        }
    });
    Server { base, heads }
}

impl Server {
    fn requests(&self) -> usize {
        self.heads.lock().unwrap().len()
    }
}

/// A reply that says `length` bytes follow and sends `body`.
fn reply(status: &str, length: usize, extra: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{extra}\r\n").into_bytes();
    out.extend_from_slice(body);
    out
}

fn whole(body: &[u8]) -> Vec<u8> {
    reply("200 OK", body.len(), "", body)
}

/// Two small files in place of the table's, and their rows.
struct Files {
    e: Vec<u8>,
    m: Vec<u8>,
    sha: [String; 2],
}

impl Files {
    fn new() -> Files {
        let e: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let m = b"the media file".to_vec();
        let sha = [sha256_hex(&e), sha256_hex(&m)];
        Files { e, m, sha }
    }
    fn rows(&self) -> [Row<'_>; 2] {
        let row = |name, file, bytes: &Vec<u8>, sha, switch| Row { name, repo: "maker/models", commit: "c0ffee", folder: "", file, bytes: bytes.len() as u64, sha256: sha, switch };
        [row("embed", "E", &self.e, &self.sha[0], "eg2_model"), row("media", "M", &self.m, &self.sha[1], "eg2_mmproj")]
    }
    /// A server that serves both files whole, and the rest of E for a `Range`.
    fn server(&self) -> Server {
        let (e, m) = (self.e.clone(), self.m.clone());
        serve(move |head| {
            let from = head.lines().find_map(|l| l.strip_prefix("range: bytes=")).and_then(|r| r.trim().trim_end_matches('-').parse::<usize>().ok());
            match (head.starts_with("get /maker/models/resolve/c0ffee/e "), head.starts_with("get /maker/models/resolve/c0ffee/m "), from) {
                (true, _, Some(n)) => reply("206 Partial Content", e.len() - n, &format!("Content-Range: bytes {n}-{}/{}\r\n", e.len() - 1, e.len()), &e[n..]),
                (true, _, None) => whole(&e),
                (_, true, _) => whole(&m),
                _ => reply("404 Not Found", 0, "", b""),
            }
        })
    }
}

fn quoted(path: &Path) -> String {
    enigma_mcp::mcp_sync::quote_word(&path.display().to_string())
}

fn next(switch: &str, path: &Path, sha: &str) -> String {
    format!("next: enigma-mcp switch {switch} {}; enigma-mcp switch {switch}_sha256 {sha}", quoted(path))
}

fn command(args: &[&str], state: &Path, base: &str) -> (i32, String, String) {
    // the small model's cache is this test's own: the machine's real one may hold the model already
    let o = Command::new(bin()).args(args).env("ENIGMA_STATE_DIR", state).env("ENIGMA_VAULT_PATH", state).env("ENIGMA_MODELS_BASE", base).env("HF_HUB_CACHE", state.join("hub")).env_remove("HF_HOME").output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().map(|x| x.unwrap().file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

#[test]
fn models_mf_01_and_02() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, server) = (state.path().join("models"), f.server());
    let (lines, ok) = fetch(&f.rows(), &dir, &server.base, false);
    let (e, m) = (dir.join("E"), dir.join("M"));
    let nexts = [next("eg2_model", &e, &f.sha[0]), next("eg2_mmproj", &m, &f.sha[1])];
    assert!(ok, "{lines:?}");
    assert_eq!(lines, [format!("embed: fetched {}", e.display()), format!("media: fetched {}", m.display()), nexts[0].clone(), nexts[1].clone()]);
    assert_eq!((std::fs::read(&e).unwrap(), std::fs::read(&m).unwrap()), (f.e.clone(), f.m.clone()));
    assert_eq!(names(&dir), ["E", "M"], "no .part is left");
    assert_eq!(names(state.path()), ["models"], "no switch file is written");
    let heads = server.heads.lock().unwrap().clone();
    assert_eq!(heads.len(), 2);
    assert!(heads[0].starts_with("get /maker/models/resolve/c0ffee/e http/1.1") && heads[1].starts_with("get /maker/models/resolve/c0ffee/m http/1.1"), "{heads:?}");
    assert!(heads.iter().all(|h| h.contains("user-agent: enigma-mcp-fetch\r\n") && !h.contains("range:")), "{heads:?}");
    // MF-02: a second run asks for nothing and changes nothing
    let (lines, ok) = fetch(&f.rows(), &dir, &server.base, false);
    assert!(ok);
    assert_eq!(lines, [format!("embed: ok {}", e.display()), format!("media: ok {}", m.display()), nexts[0].clone(), nexts[1].clone()]);
    let stamp = |p: &Path| (std::fs::read(p).unwrap(), std::fs::metadata(p).unwrap().modified().unwrap());
    let before = (stamp(&e), stamp(&m));
    let (checked, ok) = fetch(&f.rows(), &dir, &server.base, true);
    assert!(ok && checked == lines, "--check says the same of files that are there: {checked:?}");
    assert_eq!((stamp(&e), stamp(&m)), before, "no file changed");
    assert_eq!((server.requests(), names(&dir)), (2, vec!["E".to_string(), "M".to_string()]));
}

#[test]
fn models_mf_03() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, server) = (state.path().join("models"), f.server());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("E"), b"another file").unwrap();
    for check in [false, true] {
        let (lines, ok) = fetch(&f.rows()[..1], &dir, &server.base, check);
        assert!(!ok);
        assert_eq!(lines, [format!("embed: {} is another file; move it away first", dir.join("E").display())]);
    }
    assert_eq!(std::fs::read(dir.join("E")).unwrap(), b"another file");
    assert_eq!(server.requests(), 0);
}

#[test]
fn models_mf_04() {
    let state = tempfile::tempdir().unwrap();
    let server = serve(|_| whole(b"x"));
    let (code, out, _) = command(&["fetch", "--check"], state.path(), &server.base);
    assert_eq!((code, out.as_str()), (1, "embed: missing\nmedia: missing\nspeech model.safetensors: missing\nspeech config.json: missing\nspeech tokenizer.json: missing\nsmall config.json: missing\nsmall tokenizer.json: missing\nsmall model.safetensors: missing\n"));
    assert!(!state.path().join("models").exists() && !state.path().join("hub").exists());
    let other = state.path().join("elsewhere");
    let (code, out, _) = command(&["fetch", "--check", "--to", other.to_str().unwrap(), "media"], state.path(), &server.base);
    assert_eq!((code, out.as_str()), (1, "media: missing\n"), "one named row, another folder");
    assert!(!other.exists());
    assert_eq!(server.requests(), 0);
}

#[test]
fn models_mf_05() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, half) = (state.path().join("models"), f.e.len() / 2);
    let e = f.e.clone();
    let cut = serve(move |_| reply("200 OK", e.len(), "", &e[..half]));
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &cut.base, false);
    assert!(!ok);
    assert_eq!(lines, [format!("embed: cut off at {half} of {} bytes; run fetch again to go on", f.e.len())]);
    assert_eq!(std::fs::read(dir.join("E.part")).unwrap(), &f.e[..half]);
    assert!(!dir.join("E").exists(), "a half file is never under the name in use");
    let server = f.server();
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &server.base, false);
    assert!(ok, "{lines:?}");
    assert!(server.heads.lock().unwrap()[0].contains(&format!("range: bytes={half}-\r\n")));
    assert_eq!(std::fs::read(dir.join("E")).unwrap(), f.e);
    assert!(!dir.join("E.part").exists());
}

#[test]
fn models_mf_06() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let dir = state.path().join("models");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("E.part"), &f.e[..f.e.len() / 2]).unwrap();
    let e = f.e.clone();
    let deaf = serve(move |_| whole(&e));
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &deaf.base, false);
    assert!(ok, "{lines:?}");
    assert_eq!(std::fs::read(dir.join("E")).unwrap(), f.e, "a reply 200 starts the file again: once, not one and a half times");
    // a part longer than the file proves nothing: a plain request, from nothing
    let (other, server) = (tempfile::tempdir().unwrap(), f.server());
    std::fs::write(other.path().join("E.part"), [&f.e[..], b"more"].concat()).unwrap();
    let (lines, ok) = fetch(&f.rows()[..1], other.path(), &server.base, false);
    assert!(ok, "{lines:?}");
    assert!(!server.heads.lock().unwrap()[0].contains("range:"));
    assert_eq!(std::fs::read(other.path().join("E")).unwrap(), f.e);
}

#[test]
fn models_mf_07_and_08() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let dir = state.path().join("models");
    let other: Vec<u8> = f.e.iter().map(|b| b ^ 1).collect();
    let wrong_sha = sha256_hex(&other);
    let wrong = serve(move |_| whole(&other));
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &wrong.base, false);
    assert!(!ok);
    assert_eq!(lines, [format!("embed: sha256 {wrong_sha} does not match {} \u{2014} refusing", f.sha[0])]);
    assert!(!dir.join("E").exists() && !dir.join("E.part").exists());
    // MF-08: one byte too many
    let mut long = f.e.clone();
    long.push(7);
    let long = serve(move |_| whole(&long));
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &long.base, false);
    assert!(!ok);
    assert_eq!(lines, [format!("embed: more than {} bytes came \u{2014} refusing", f.e.len())]);
    assert!(!dir.join("E").exists() && !dir.join("E.part").exists());
    // the same when the surplus comes while going on from a part
    let half = f.e.len() / 2;
    std::fs::write(dir.join("E.part"), &f.e[..half]).unwrap();
    let (rest, total) = ([&f.e[half..], b"x"].concat(), f.e.len());
    let over = serve(move |_| reply("206 Partial Content", rest.len(), &format!("Content-Range: bytes {half}-{total}/{}\r\n", total + 1), &rest));
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &over.base, false);
    assert!(!ok);
    assert_eq!(lines, [format!("embed: more than {} bytes came \u{2014} refusing", f.e.len())]);
    assert!(!dir.join("E").exists() && !dir.join("E.part").exists());
}

#[test]
fn models_mf_09() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let dir = state.path().join("models");
    let m = f.m.clone();
    let server = serve(move |head| if head.starts_with("get /maker/models/resolve/c0ffee/m ") { whole(&m) } else { reply("404 Not Found", 0, "", b"") });
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("E.part"), &f.e[..1000]).unwrap();
    let (lines, ok) = fetch(&f.rows(), &dir, &server.base, false);
    assert!(!ok);
    assert_eq!(lines, ["embed: download failed: HTTP 404".to_string(), format!("media: fetched {}", dir.join("M").display()), next("eg2_mmproj", &dir.join("M"), &f.sha[1])]);
    assert_eq!(std::fs::read(dir.join("E.part")).unwrap(), &f.e[..1000], "a part that was there stays as it was");
    // no server at the address: the port of a listener that is gone
    let gone = format!("http://{}", TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap());
    let empty = tempfile::tempdir().unwrap();
    let (lines, ok) = fetch(&f.rows(), &empty.path().join("models"), &gone, false);
    assert!(!ok && lines.len() == 2, "{lines:?}");
    assert!(lines[0].starts_with("embed: download failed: ") && lines[1].starts_with("media: download failed: "), "{lines:?}");
    assert!(!empty.path().join("models").exists(), "no file and no folder is made");
}

#[test]
fn models_mf_10() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, server) = (state.path().join("models"), f.server());
    let to = format!("Location: {}/maker/models/resolve/c0ffee/E\r\n", server.base);
    let hop = serve(move |_| reply("302 Found", 0, &to, b""));
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &hop.base, false);
    assert!(ok, "{lines:?}");
    assert_eq!(std::fs::read(dir.join("E")).unwrap(), f.e);
    // five redirects in a row are followed, a sixth is not
    for (hops, works) in [(5, true), (6, false)] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let again = format!("Location: http://{}/maker/models/resolve/c0ffee/E\r\n", listener.local_addr().unwrap());
        let (e, seen) = (f.e.clone(), std::sync::atomic::AtomicUsize::new(0));
        let round = serve_on(listener, move |_| if seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < hops { reply("302 Found", 0, &again, b"") } else { whole(&e) });
        let empty = tempfile::tempdir().unwrap();
        let (lines, ok) = fetch(&f.rows()[..1], &empty.path().join("models"), &round.base, false);
        assert_eq!(ok, works, "{hops} redirects: {lines:?}");
        assert!(works || lines[0].starts_with("embed: download failed: "), "{lines:?}");
    }
}

#[test]
fn models_mf_11() {
    let state = tempfile::tempdir().unwrap();
    let server = serve(|_| whole(b"x"));
    for (args, name) in [(&["fetch", "voice"][..], "voice"), (&["fetch", "embed", "nothing"][..], "nothing")] {
        let (code, out, err) = command(args, state.path(), &server.base);
        assert_eq!((code, out.as_str(), err.as_str()), (2, "", format!("fetch: unknown model {name}; known: embed, media, speech, small\n").as_str()));
    }
    assert_eq!(server.requests(), 0);
    assert!(!state.path().join("models").exists());
}

#[test]
fn models_mf_12() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, server) = (state.path().join("models"), f.server());
    std::fs::write(&dir, b"a file where the folder should be").unwrap();
    let (lines, ok) = fetch(&f.rows()[..1], &dir, &server.base, false);
    assert!(!ok && lines.len() == 1 && lines[0].starts_with("embed: cannot write "), "{lines:?}");
}

#[test]
fn models_mf_13() {
    let (f, half) = (Files::new(), 100_000);
    // a reply 206 that starts somewhere else, and a reply 416: each is answered by one plain request from nothing
    for status in ["206 Partial Content", "416 Range Not Satisfiable"] {
        let state = tempfile::tempdir().unwrap();
        std::fs::write(state.path().join("E.part"), &f.e[..half]).unwrap();
        let e = f.e.clone();
        let odd = serve(move |head| match head.contains("range:") {
            true if status.starts_with("206") => reply(status, e.len(), &format!("Content-Range: bytes 0-{}/{}\r\n", e.len() - 1, e.len()), &e),
            true => reply(status, 0, "", b""),
            false => whole(&e),
        });
        let (lines, ok) = fetch(&f.rows()[..1], state.path(), &odd.base, false);
        assert!(ok, "{status}: {lines:?}");
        assert_eq!((std::fs::read(state.path().join("E")).unwrap() == f.e, odd.requests()), (true, 2), "{status}");
    }
    // a part that is whole and checks out is put under its name with no request at all
    let (state, server) = (tempfile::tempdir().unwrap(), f.server());
    std::fs::write(state.path().join("E.part"), &f.e).unwrap();
    let (lines, ok) = fetch(&f.rows()[..1], state.path(), &server.base, false);
    assert!(ok, "{lines:?}");
    assert_eq!((lines[0].as_str(), server.requests(), names(state.path())), (format!("embed: fetched {}", state.path().join("E").display()).as_str(), 0, vec!["E".to_string()]));
    // a base that ends with a slash names the same address
    let state = tempfile::tempdir().unwrap();
    let (lines, ok) = fetch(&f.rows()[..1], state.path(), &format!("{}/", server.base), false);
    assert!(ok, "{lines:?}");
    assert!(server.heads.lock().unwrap()[0].starts_with("get /maker/models/resolve/c0ffee/e "));
}

/// Something under the file's name that is not the file is never replaced, a link that leads nowhere included.
#[cfg(unix)]
#[test]
fn models_mf_14() {
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let server = f.server();
    std::os::unix::fs::symlink(state.path().join("nowhere"), state.path().join("E")).unwrap();
    let (lines, ok) = fetch(&f.rows()[..1], state.path(), &server.base, false);
    assert!(!ok);
    assert_eq!(lines, [format!("embed: {} is another file; move it away first", state.path().join("E").display())]);
    assert!(std::fs::symlink_metadata(state.path().join("E")).unwrap().file_type().is_symlink() && server.requests() == 0);
}

#[test]
fn models_mf_15() {
    // rows of one name in a folder: each has its own line, the files lie in the folder, one next line names the folder
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, server) = (state.path().join("models"), f.server());
    let row = |file, bytes: &Vec<u8>, sha, switch| Row { name: "speech", repo: "maker/models", commit: "c0ffee", folder: "voice", file, bytes: bytes.len() as u64, sha256: sha, switch };
    let rows = [row("E", &f.e, &f.sha[0], "speech_model"), row("M", &f.m, &f.sha[1], "")];
    let (lines, ok) = fetch(&rows, &dir, &server.base, false);
    let folder = dir.join("voice");
    assert!(ok, "{lines:?}");
    assert_eq!(lines, [format!("speech E: fetched {}", folder.join("E").display()), format!("speech M: fetched {}", folder.join("M").display()), format!("next: enigma-mcp switch speech_model {}", quoted(&folder))]);
    assert_eq!((names(&dir), names(&folder)), (vec!["voice".to_string()], vec!["E".to_string(), "M".to_string()]));
    let heads = server.heads.lock().unwrap().clone();
    assert!(heads[0].starts_with("get /maker/models/resolve/c0ffee/e http/1.1") && heads[1].starts_with("get /maker/models/resolve/c0ffee/m http/1.1"), "{heads:?}");
    let (again, ok) = fetch(&rows, &dir, &server.base, true);
    assert!(ok && again[0] == format!("speech E: ok {}", folder.join("E").display()), "{again:?}");
    // a folder is put to use only when every file of it is there
    std::fs::remove_file(folder.join("M")).unwrap();
    let (partly, ok) = fetch(&rows, &dir, &server.base, true);
    assert_eq!((ok, partly), (false, vec![format!("speech E: ok {}", folder.join("E").display()), "speech M: missing".to_string()]));
}

#[test]
fn models_mf_16() {
    // 36 §4.5: the speech model's folder is checked against the real table before a load
    use enigma_mcp::models::{SPEECH, TABLE, speech_checked, speech_id};
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(speech_checked(dir.path()), Err("model.safetensors is missing".into()));
    std::fs::write(dir.path().join("model.safetensors"), b"not the model").unwrap();
    assert_eq!(speech_checked(dir.path()), Err("model.safetensors is not the fetch table's file".into()));
    let rows: Vec<&Row> = TABLE.iter().filter(|r| r.name == SPEECH).collect();
    assert_eq!(rows.iter().map(|r| (r.folder, r.file, r.switch)).collect::<Vec<_>>(), [("whisper-large-v3-turbo", "model.safetensors", "speech_model"), ("whisper-large-v3-turbo", "config.json", ""), ("whisper-large-v3-turbo", "tokenizer.json", "")]);
    assert!(rows.iter().all(|r| r.commit.len() == 40 && r.sha256.len() == 64 && r.bytes > 0));
    assert_eq!(speech_id(), rows[0].sha256);
    assert_eq!(enigma_mcp::models::names(), "embed, media, speech, small");
}

#[test]
fn models_mf_17() {
    // 15 §11: the small model lies where its loader reads it, in the Hugging Face cache's layout, and refs/main names it
    use enigma_mcp::models::{SMALL, TABLE, fetch_all};
    let f = Files::new();
    let folder = "models--maker--small/snapshots/c0ffee";
    let row = |name, file, bytes: &Vec<u8>, sha, folder, switch| Row { name, repo: "maker/models", commit: "c0ffee", folder, file, bytes: bytes.len() as u64, sha256: sha, switch };
    let rows = [row("embed", "E", &f.e, &f.sha[0], "", "eg2_model"), row(SMALL, "E", &f.e, &f.sha[0], folder, ""), row(SMALL, "M", &f.m, &f.sha[1], folder, "")];
    let rows: Vec<&Row> = rows.iter().collect();
    let (state, cache, server) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), f.server());
    let (dir, hub) = (state.path().join("models"), cache.path().join("hub"));
    let snapshot = hub.join("models--maker--small").join("snapshots").join("c0ffee");
    let refs = hub.join("models--maker--small").join("refs").join("main");
    // --check asks for nothing and writes nothing
    let (lines, ok) = fetch_all(&rows, &dir, &hub, &server.base, true);
    assert_eq!((ok, lines), (false, vec!["embed: missing".to_string(), "small E: missing".into(), "small M: missing".into()]));
    assert!(!hub.exists() && !dir.exists() && server.requests() == 0);
    // every row's line first, the small model's among them, then how to put a file to use
    let (lines, ok) = fetch_all(&rows, &dir, &hub, &server.base, false);
    assert!(ok, "{lines:?}");
    assert_eq!(lines, [format!("embed: fetched {}", dir.join("E").display()), format!("small E: fetched {}", snapshot.join("E").display()), format!("small M: fetched {}", snapshot.join("M").display()), next("eg2_model", &dir.join("E"), &f.sha[0])]);
    assert_eq!(std::fs::read_to_string(&refs).unwrap().trim(), "c0ffee");
    // again: nothing is asked for
    let asked = server.requests();
    let (lines, ok) = fetch_all(&rows, &dir, &hub, &server.base, false);
    assert!(ok && lines[1].starts_with("small E: ok ") && server.requests() == asked, "{lines:?}");
    // a cache that already names another snapshot is left as it is, and the line says so
    std::fs::write(&refs, "0ther\n").unwrap();
    let (lines, ok) = fetch_all(&rows, &dir, &hub, &server.base, false);
    assert!(ok && lines.contains(&format!("small: {} names another snapshot; it was left as it is", refs.display())), "{lines:?}");
    assert_eq!(std::fs::read_to_string(&refs).unwrap(), "0ther\n");
    // one file missing: the cache is not pointed at a snapshot that is not whole
    let (cache, server) = (tempfile::tempdir().unwrap(), serve(|head| if head.contains("/e ") { whole(&Files::new().e) } else { reply("404 Not Found", 0, "", b"") }));
    let hub = cache.path().join("hub");
    let (lines, ok) = fetch_all(&rows[1..], &dir, &hub, &server.base, false);
    assert!(!ok && lines[1] == "small M: download failed: HTTP 404" && !hub.join("models--maker--small").join("refs").exists(), "{lines:?}");
    // the real table: three files of the small model at one commit, none named by a switch
    let small: Vec<&Row> = TABLE.iter().filter(|r| r.name == SMALL).collect();
    assert_eq!(small.iter().map(|r| (r.file, r.bytes, r.switch)).collect::<Vec<_>>(), [("config.json", 745, ""), ("tokenizer.json", 711_661, ""), ("model.safetensors", 34_785_664, "")]);
    assert!(small.iter().all(|r| r.repo == "TaylorAI/bge-micro-v2" && r.commit.len() == 40 && r.sha256.len() == 64 && r.folder == format!("models--TaylorAI--bge-micro-v2/snapshots/{}", r.commit)));
}

#[test]
fn models_mf_18() {
    // the command: the small model goes to the Hugging Face cache the loader reads (HF_HUB_CACHE here), or under --to
    let (state, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let server = serve(|_| reply("404 Not Found", 0, "", b""));
    let run = |args: &[&str]| {
        let o = Command::new(bin()).args(args).env("ENIGMA_STATE_DIR", state.path()).env("ENIGMA_VAULT_PATH", state.path()).env("ENIGMA_MODELS_BASE", &server.base).env("HF_HUB_CACHE", cache.path()).env_remove("HF_HOME").output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
    };
    assert_eq!(run(&["fetch", "--check", "small"]), (1, "small config.json: missing\nsmall tokenizer.json: missing\nsmall model.safetensors: missing\n".to_string()));
    let (code, out) = run(&["fetch", "small"]);
    assert!(code == 1 && out.starts_with("small config.json: download failed: HTTP 404\n"), "{out}");
    assert_eq!(server.requests(), 3);
    // the request names the publisher's own file at the pinned commit
    let heads = server.heads.lock().unwrap();
    assert!(heads.iter().any(|h| h.starts_with("get /taylorai/bge-micro-v2/resolve/3edf6d7de0faa426b09780416fe61009f26ae589/config.json ")), "{heads:?}");
}


#[cfg(unix)]
#[test]
fn models_mf_19() {
    // 15 §11 step 2: a part that is a link is not written through
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (server, other) = (f.server(), state.path().join("other"));
    std::fs::write(&other, "precious").unwrap();
    std::os::unix::fs::symlink(&other, state.path().join("E.part")).unwrap();
    let (lines, ok) = fetch(&f.rows()[..1], state.path(), &server.base, false);
    assert!(!ok);
    assert_eq!(lines, [format!("embed: {} is another file; move it away first", state.path().join("E.part").display())]);
    assert_eq!((std::fs::read_to_string(&other).unwrap().as_str(), server.requests()), ("precious", 0));
}

#[test]
fn models_mf_20() {
    // 15 §11: the small model goes to the Hugging Face cache, so asking for it alone needs no vault and makes no state folder
    let (home, cache) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let run = |args: &[&str]| {
        let o = Command::new(bin()).args(args).env_remove("ENIGMA_STATE_DIR").env_remove("ENIGMA_VAULT_PATH").env("HOME", home.path()).env("USERPROFILE", home.path()).env("HF_HUB_CACHE", cache.path()).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let (code, out, err) = run(&["fetch", "--check", "small"]);
    assert_eq!((code, out.lines().count()), (1, 3), "{err}");
    assert!(out.starts_with("small config.json: missing\n") && !home.path().join(".enigma-mcp").exists(), "{out}{err}");
    let (code, out, err) = run(&["fetch", "--check", "small", "embed"]);
    assert!(code == 1 && out.is_empty() && err.contains("Cannot determine state directory"), "{out}{err}");
}

#[test]
fn models_mf_21() {
    // 15 §11: a printed path is one shell word, so that a line pasted from a folder with a space in its name works
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, server) = (state.path().join("my models"), f.server());
    let [embed, media] = f.rows();
    let (lines, ok) = fetch(&[embed, Row { name: "speech", folder: "voice", switch: "speech_model", ..media }], &dir, &server.base, false);
    assert!(ok, "{lines:?}");
    assert_ne!(quoted(&dir), dir.display().to_string());
    assert_eq!(lines[2..], [next("eg2_model", &dir.join("E"), &f.sha[0]), format!("next: enigma-mcp switch speech_model {}", quoted(&dir.join("voice")))]);
}

#[test]
fn models_mf_22() {
    // 15 §11: the length alone proves nothing; one byte that differs makes it another file
    let (f, state) = (Files::new(), tempfile::tempdir().unwrap());
    let (dir, server) = (state.path().join("models"), f.server());
    std::fs::create_dir_all(&dir).unwrap();
    let mut bytes = f.e.clone();
    bytes[0] ^= 1;
    std::fs::write(dir.join("E"), &bytes).unwrap();
    for check in [false, true] {
        let (lines, ok) = fetch(&f.rows()[..1], &dir, &server.base, check);
        assert!(!ok);
        assert_eq!(lines, [format!("embed: {} is another file; move it away first", dir.join("E").display())]);
    }
    assert_eq!((std::fs::read(dir.join("E")).unwrap() == bytes, server.requests()), (true, 0));
}
