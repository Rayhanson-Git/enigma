//! A stand-in for the native claude.exe, for dev/ci/windows-proof.ps1 (built there with rustc, not a crate target).
//! Each call appends what it was given to calls.txt beside it: the arguments, PATH, and the names (not the values)
//! of its environment variables. One turn and no denied tool: it passes the safety check (27 §9). It reads the prompt to the end and answers the way `claude -p --output-format json` does.
use std::io::{Read, Write};

fn main() {
    let mut prompt = String::new();
    let _ = std::io::stdin().read_to_string(&mut prompt);
    let mut names: Vec<String> = std::env::vars_os().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
    names.sort();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = std::env::var("PATH").unwrap_or_default();
    let exe = std::env::current_exe().expect("own path");
    let record = exe.with_file_name("calls.txt");
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(record).expect("calls.txt");
    writeln!(f, "ARGS\t{}\nPATH\t{path}\nNAMES\t{}\nPROMPT\t{} bytes", args.join(" | "), names.join(","), prompt.len()).expect("write");
    println!(r#"{{"type":"result","is_error":false,"result":"{{\"entities\": [], \"relations\": []}}","num_turns":1,"permission_denials":[],"modelUsage":{{"stand-in":{{}}}}}}"#);
}
