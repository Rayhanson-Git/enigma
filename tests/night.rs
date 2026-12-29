//! acceptance/night_program.yaml
use enigma_mcp::night;
use serde_json::{Value, json};
use std::path::Path;
#[cfg(unix)]
use std::process::{Command, Stdio};

fn words(text: &str) -> String {
    night::outcome(text).map_or("unparsed".into(), |(processed, failed, errors)| format!("{processed} {failed} {}", u8::from(errors)))
}

fn put(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

/// Sweep outputs and what the night reads from them.
const OUTPUTS: [(&str, &str); 13] = [
    ("{\"steps\": {\"index\": {\"processed\": 3, \"failed\": 1}}, \"errors\": []}", "3 1 0"),
    ("a log line\nanother\n{\n  \"steps\": {\"index\": {\"processed\": 12, \"failed\": 0}},\n  \"errors\": [\"index: boom\"]\n}\n", "12 0 1"),
    ("first {\n{\n\"steps\": {\"index\": {\"failed\": 2}}\n}\ntrailing words", "0 2 0"),
    ("\u{1}{\"steps\": {\"index\": {\"processed\": 4, \"failed\": 0}}}\u{1f}", "4 0 0"),
    ("{\"steps\": {\"index\": null}, \"errors\": {}}", "0 0 0"),
    ("{\"steps\": {\"index\": {\"processed\": 2.9, \"failed\": \"7\"}}, \"errors\": \"x\"}", "2 7 1"),
    ("{\"steps\": {\"index\": {\"processed\": true, \"failed\": 0}}}", "1 0 0"),
    ("no object at all", "unparsed"),
    ("{\"errors\": []}", "unparsed"),
    ("{\"steps\": null}", "unparsed"),
    ("{\"steps\": {\"index\": 5}}", "unparsed"),
    ("{\"steps\": {\"index\": {\"processed\": null}}}", "unparsed"),
    ("[1, 2]", "unparsed"),
];

#[test]
fn night_np_01() {
    for (output, want) in OUTPUTS {
        assert_eq!(words(output), want, "{output:?}");
    }
}

#[test]
fn night_np_02() {
    let d = tempfile::tempdir().unwrap();
    let (manifest, pre) = (d.path().join("manifest.json"), d.path().join("pre.json"));
    night::save_failures(&manifest, &pre).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&read(d.path(), "pre.json")).unwrap(), json!({}));
    put(d.path(), "manifest.json", r#"{"hashes": {"a.md": "x"}}"#);
    night::save_failures(&manifest, &pre).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&read(d.path(), "pre.json")).unwrap(), json!({}));
    put(d.path(), "manifest.json", r#"{"failures": {"a.md": {"error": "x", "attempts": 2}}}"#);
    night::save_failures(&manifest, &pre).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&read(d.path(), "pre.json")).unwrap(), json!({"a.md": {"error": "x", "attempts": 2}}));
    std::fs::remove_file(&pre).unwrap();
    put(d.path(), "manifest.json", "{ cut short");
    assert!(night::save_failures(&manifest, &pre).is_err());
    assert!(!pre.exists(), "an unreadable manifest leaves no pre-run file");
}

const PRE: &str = r#"{"a.md": {"error": "timed out", "attempts": 1}}"#;
const OUTAGE: &str = r#"{
  "hashes": {"a.md": "1", "c.md": "3"},
  "failures": {
    "a.md": {"error": "timed out", "attempts": 2},
    "c.md": {"error": "IoError: unreadable", "attempts": 3},
    "b.md": {"error": "the agent gave no answer", "attempts": 1}
  }
}"#;

#[test]
fn night_np_03() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "pre.json", &PRE.replace("}}", r#"}, "c.md": {"error": "IoError: unreadable", "attempts": 3}}"#));
    put(d.path(), "manifest.json", OUTAGE);
    assert!(night::take_back(&d.path().join("manifest.json"), &d.path().join("pre.json")));
    let after: Value = serde_json::from_str(&read(d.path(), "manifest.json")).unwrap();
    assert_eq!(after["hashes"], json!({"a.md": "1", "c.md": "3"}));
    assert_eq!(after["failures"], json!({"c.md": {"error": "IoError: unreadable", "attempts": 3}, "a.md": {"error": "timed out", "attempts": 1}}));
    assert_eq!(names(d.path()), ["manifest.json", "pre.json"]);
}

#[test]
fn night_np_04() {
    let none = |pre: Option<&str>, manifest: &str, why: &str| {
        let d = tempfile::tempdir().unwrap();
        if let Some(pre) = pre {
            put(d.path(), "pre.json", pre);
        }
        put(d.path(), "manifest.json", manifest);
        assert!(!night::take_back(&d.path().join("manifest.json"), &d.path().join("pre.json")), "{why}");
        assert_eq!(read(d.path(), "manifest.json"), manifest, "{why}");
    };
    none(None, OUTAGE, "no pre-run file");
    none(Some(PRE), r#"{"failures": {"a.md": {"error": "timed out", "attempts": 2}}}"#, "one tried note");
    none(Some(PRE), &OUTAGE.replace("the agent gave no answer", "IoError: cannot read"), "a tried note's own fault");
    none(Some("{ cut"), OUTAGE, "a pre-run file that is no JSON");
    none(Some("{}"), r#"{"failures": {"a.md": "DecodeError: bad bytes", "b.md": "timed out"}}"#, "a record that is a text is its own error");
    // two records that are texts with no kind: each is one try, and that is an outage
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "pre.json", "{}");
    put(d.path(), "manifest.json", r#"{"failures": {"a.md": "timed out", "b.md": "timed out"}}"#);
    assert!(night::take_back(&d.path().join("manifest.json"), &d.path().join("pre.json")));
    assert_eq!(serde_json::from_str::<Value>(&read(d.path(), "manifest.json")).unwrap(), json!({"failures": {}}));
}

const NOW: u64 = 1_800_000_000;

#[test]
fn night_np_05() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path();
    put(home, "manifest.json", r#"{"failures": {"a.md": {"error": "x", "attempts": 3}, "b.md": {"error": "x", "attempts": 2}, "c.md": {"error": "x"}, "d.md": "x", "e.md": {"attempts": 5}}}"#);
    night::stamp(home, &home.join("manifest.json"), 0, 7, 2, false, NOW).unwrap();
    let line = format!("{{\"finished\": {NOW}, \"exit\": 0, \"processed\": 7, \"failed\": 2, \"benched\": 2, \"outage\": false}}\n");
    assert_eq!((read(home, "night-finished.stamp"), read(home, "night-history.jsonl")), (line.clone(), line.clone()));
    night::stamp(home, &home.join("manifest.json"), 4, 0, 9, true, NOW + 5).unwrap();
    assert!(read(home, "night-history.jsonl").starts_with(&line) && read(home, "night-history.jsonl").ends_with("\"exit\": 4, \"processed\": 0, \"failed\": 9, \"benched\": 2, \"outage\": true}\n"));
    assert_eq!(names(home), ["manifest.json", "night-finished.stamp", "night-history.jsonl"]);

    // the morning check
    let fresh = |benched: u64| format!("{{\"finished\": {}, \"exit\": 0, \"processed\": 1, \"failed\": 0, \"benched\": {benched}, \"outage\": false}}\n", NOW - 60);
    let check = |files: &[(&str, &str)]| {
        let d = tempfile::tempdir().unwrap();
        for (name, text) in files {
            put(d.path(), name, text);
        }
        (night::morning(d.path(), NOW), d)
    };
    let started = (NOW - 3600).to_string();
    assert!(check(&[("night-started.stamp", &started), ("night-finished.stamp", &fresh(0))]).0.is_empty());
    for (stamp, why) in [(None, "no stamp"), (Some(""), "empty"), (Some("{\"finished\": 17"), "cut short"), (Some("[1]"), "a list")] {
        let files: Vec<(&str, &str)> = [("night-started.stamp", started.as_str())].into_iter().chain(stamp.map(|s| ("night-finished.stamp", s))).collect();
        assert_eq!(check(&files).0, ["night did not finish"], "{why}");
    }
    let later = (NOW - 30).to_string();
    assert_eq!(check(&[("night-started.stamp", &later), ("night-finished.stamp", &fresh(0))]).0, ["night did not finish"]);
    let old = |age: u64| format!("{{\"finished\": {}, \"benched\": 0}}", NOW - age);
    assert_eq!(check(&[("night-finished.stamp", &old(20 * 3600 + 1))]).0, ["night did not finish"]);
    assert!(check(&[("night-finished.stamp", &old(20 * 3600))]).0.is_empty());
    // a note set aside alerts once
    let (reasons, d) = check(&[("night-finished.stamp", &fresh(2)), ("benched.seen", "1\n")]);
    assert_eq!((reasons, read(d.path(), "benched.seen")), (vec!["1 note(s) set aside after three failed tries".to_string()], "2\n".to_string()));
    assert!(night::morning(d.path(), NOW).is_empty());
    put(d.path(), "night-finished.stamp", &fresh(0));
    assert!(night::morning(d.path(), NOW).is_empty());
    assert_eq!(read(d.path(), "benched.seen"), "0\n");
    // three nights with failures
    let nights = |failed: [i64; 3]| failed.map(|f| format!("{{\"failed\": {f}}}\n")).concat();
    assert_eq!(check(&[("night-finished.stamp", &fresh(0)), ("night-history.jsonl", &format!("{{\"failed\": 0}}\n{}", nights([1, 2, 3])))]).0, ["notes failed three nights running"]);
    assert!(check(&[("night-finished.stamp", &fresh(0)), ("night-history.jsonl", &nights([0, 2, 3]))]).0.is_empty());
    assert!(check(&[("night-finished.stamp", &fresh(0)), ("night-history.jsonl", "{\"failed\": 2}\n{\"failed\": 3}\n")]).0.is_empty());
    assert!(check(&[("night-finished.stamp", &fresh(0)), ("night-history.jsonl", "{\"failed\": 2}\n{ broken\n{\"failed\": 3}\n")]).0.is_empty());
    // both reasons, in their order
    assert_eq!(check(&[("night-history.jsonl", &nights([1, 1, 1]))]).0, ["night did not finish", "notes failed three nights running"]);
}

/// The helper's answer for these arguments and this input: (exit code, stdout).
#[cfg(unix)]
fn helper(args: &[&str], input: &str) -> Option<(i32, String)> {
    use std::io::Write;
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/dev/night/night.py");
    let mut child = Command::new("python3").arg("-I").arg(script).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().ok()?;
    Some((out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned()))
}

// unix only: the helper belongs to the bash scripts, and on Windows Python writes its files with other line ends
#[cfg(unix)]
#[test]
fn night_np_06() {
    // side by side with the helper the scripts use, where python3 is installed
    if helper(&["outcome"], "").is_none() {
        return;
    }
    for (output, _) in OUTPUTS {
        assert_eq!(helper(&["outcome"], output).unwrap().1.trim_end(), words(output), "{output:?}");
    }
    let path = |d: &tempfile::TempDir, name: &str| d.path().join(name).to_string_lossy().into_owned();
    // the outage rule: the same answer and the same manifest bytes
    let cases: [(Option<&str>, String); 5] = [
        (Some(PRE), OUTAGE.to_string()),
        (None, OUTAGE.to_string()),
        (Some(PRE), OUTAGE.replace("the agent gave no answer", "IoError: cannot read")),
        (Some("{}"), r#"{"failures": {"a.md": "timed out", "b.md": "timed out"}, "kept": ["ü", 1.5]}"#.to_string()),
        (Some(PRE), r#"{"failures": {"a.md": {"error": "timed out", "attempts": 2}}}"#.to_string()),
    ];
    for (pre, manifest) in cases {
        let (ours, theirs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for d in [&ours, &theirs] {
            put(d.path(), "manifest.json", &manifest);
            if let Some(pre) = pre {
                put(d.path(), "pre.json", pre);
            }
        }
        let answer = helper(&["take-back", &path(&theirs, "manifest.json"), &path(&theirs, "pre.json")], "").unwrap().1;
        let outage = night::take_back(&ours.path().join("manifest.json"), &ours.path().join("pre.json"));
        assert_eq!((if outage { "outage" } else { "none" }, read(ours.path(), "manifest.json")), (answer.trim_end(), read(theirs.path(), "manifest.json")), "{manifest}");
    }
    // the stamp: the same line but for the time
    let (ours, theirs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for d in [&ours, &theirs] {
        put(d.path(), "manifest.json", r#"{"failures": {"a.md": {"error": "x", "attempts": 3}, "d.md": "x", "e.md": {"attempts": 5}}}"#);
    }
    helper(&["stamp", &path(&theirs, ""), &path(&theirs, "manifest.json"), "4", "0", "9", "true"], "").unwrap();
    night::stamp(ours.path(), &ours.path().join("manifest.json"), 4, 0, 9, true, NOW).unwrap();
    let timeless = |line: String| line.split_once(", ").map(|(_, rest)| rest.to_string()).unwrap();
    for name in ["night-finished.stamp", "night-history.jsonl"] {
        assert_eq!(timeless(read(ours.path(), name)), timeless(read(theirs.path(), name)), "{name}");
    }
    // the morning check: the same reasons and the same benched.seen
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let stamp = |age: u64, benched: u64| format!("{{\"finished\": {}, \"benched\": {benched}}}", now - age);
    let folders: [Vec<(&str, String)>; 6] = [
        vec![("night-finished.stamp", stamp(60, 0)), ("night-started.stamp", (now - 3600).to_string())],
        vec![("night-started.stamp", (now - 3600).to_string())],
        vec![("night-finished.stamp", stamp(21 * 3600, 4)), ("benched.seen", "1\n".to_string())],
        vec![("night-finished.stamp", "[1]".to_string()), ("night-history.jsonl", "{\"failed\": 1}\n{\"failed\": 1}\n{\"failed\": 1}\n".to_string())],
        vec![("night-finished.stamp", stamp(60, 1)), ("benched.seen", "3\n".to_string()), ("night-history.jsonl", "{\"failed\": 1}\n{ broken\n{\"failed\": 1}\n".to_string())],
        vec![("night-finished.stamp", String::new())],
    ];
    for files in folders {
        let (ours, theirs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for d in [&ours, &theirs] {
            for (name, text) in &files {
                put(d.path(), name, text);
            }
        }
        let (code, said) = helper(&["morning", &path(&theirs, "")], "").unwrap();
        let reasons = night::morning(ours.path(), now);
        assert_eq!((i32::from(!reasons.is_empty()), reasons.join("\n")), (code, said), "{files:?}");
        let seen = |d: &tempfile::TempDir| std::fs::read_to_string(d.path().join("benched.seen")).ok();
        assert_eq!(seen(&ours), seen(&theirs), "{files:?}");
    }
}
