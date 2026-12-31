//! acceptance/switches.yaml
mod common;
use common::bin;
use enigma_mcp::switches::{Restore, Switches};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

fn put(state: &Path, v: &str) {
    fs::write(state.join("switches.json"), v).unwrap();
}

/// `enigma-mcp switch ARGS`: exit code, stdout, stderr.
fn run(state: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(bin()).arg("switch").args(args).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", state).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

fn switch(state: &Path, args: &[&str]) -> (i32, Value, String) {
    let (code, out, err) = run(state, args);
    (code, serde_json::from_str(&out).unwrap_or(Value::Null), err)
}

const GOOD: &str = "switches.good.json";
const RESTORED: &str = "switches.json was damaged; the last good copy was put back\n";
const NOT_DAMAGED: &str = "switches.json is not damaged; nothing was changed\n";
const NO_COPY: &str = "switches.json is damaged and there is no good copy to put back; the defaults are in use\n";
const NOT_PUT_BACK: &str = "switches.json is damaged and could not be put back; the last good copy is in use\n";

/// Every name in the state folder with its bytes (a folder has none): what "nothing was changed" compares. The empty
/// lock file of a writer's turn is no setting.
fn folder(state: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fs::read_dir(state).unwrap().flatten().filter(|e| e.file_name() != "switches.lock").map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).ok())).collect()
}

fn assert_mode_600(file: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o600, "{}", file.display());
    }
    #[cfg(not(unix))]
    let _ = file;
}

/// A switches.json that cannot be read at all: a folder of that name.
fn put_folder(state: &Path) {
    let _ = fs::remove_file(state.join("switches.json"));
    fs::create_dir(state.join("switches.json")).unwrap();
}

#[test]
fn switches_sw_01() {
    let d = tempfile::tempdir().unwrap();
    let s = Switches::load(d.path());
    assert_eq!(s.mode("search_lane"), "on");
    assert!(s.list("personal_entrypoints").is_empty());
    assert_eq!(s.path("night_home"), None);
    assert!(s.problems.is_empty());
}

#[test]
fn switches_sw_02() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"search_lane": "shadow", "pulse": "on", "personal_entrypoints": ["cli"], "night_home": "/n"}"#);
    let s = Switches::load(d.path());
    assert_eq!(s.mode("search_lane"), "shadow");
    assert!(s.on("pulse") && !s.on("personal") && s.on("seal"));
    assert_eq!(s.list("personal_entrypoints"), ["cli"]);
    assert_eq!(s.path("night_home").as_deref(), Some(Path::new("/n")));
}

#[test]
fn switches_sw_03() {
    let d = tempfile::tempdir().unwrap();
    for bad in ["not json", "[1]"] {
        put(d.path(), bad);
        let s = Switches::load(d.path());
        assert_eq!(s.mode("search_lane"), "on");
        assert!(!s.on("pulse"));
        assert_eq!(s.problems.len(), 1, "{bad}");
        assert!(s.problems[0].contains("switches.json"), "{:?}", s.problems);
    }
}

#[test]
fn switches_sw_04() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"search_lane": "maybe", "pulse": "on", "personal_entrypoints": [1], "night_home": ""}"#);
    let s = Switches::load(d.path());
    assert_eq!(s.mode("search_lane"), "on");
    assert!(s.list("personal_entrypoints").is_empty());
    assert_eq!(s.path("night_home"), None);
    assert!(s.on("pulse"));
    assert_eq!(s.problems.len(), 3, "{:?}", s.problems);
}

#[test]
fn switches_sw_05() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"pulse": "on", "future_part": "x"}"#);
    let (code, out, err) = switch(d.path(), &["organizer_model", "propose"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out["organizer_model"], "propose");
    let file: Value = serde_json::from_str(&fs::read_to_string(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(file, json!({"pulse": "on", "future_part": "x", "organizer_model": "propose"}));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(d.path().join("switches.json")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let (code, out, _) = switch(d.path(), &[]);
    assert_eq!(code, 0);
    assert_eq!(out["pulse"], "on");
    assert_eq!(out["problems"], json!([]));
}

#[test]
fn switches_sw_06() {
    let d = tempfile::tempdir().unwrap();
    for args in [["pulse", "maybe"], ["no_such_part", "on"]] {
        let (code, _, err) = switch(d.path(), &args);
        assert_eq!(code, 2, "{args:?}");
        assert!(!err.is_empty());
        assert!(!d.path().join("switches.json").exists());
    }
}

#[test]
fn switches_sw_07() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"night_home": "/n", "personal_entrypoints": ["a"]}"#);
    assert_eq!(switch(d.path(), &["personal_entrypoints", "cli,claude-vscode"]).0, 0);
    assert_eq!(switch(d.path(), &["night_home", "unset"]).0, 0);
    let file: Value = serde_json::from_str(&fs::read_to_string(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(file, json!({"personal_entrypoints": ["cli", "claude-vscode"]}));
}

#[test]
fn switches_sw_08() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"pulse": "off"}"#);
    assert!(!Switches::load(d.path()).on("pulse"));
    put(d.path(), r#"{"pulse": "on"}"#);
    assert!(Switches::load(d.path()).on("pulse"));
}

#[test]
fn switches_sw_09() {
    let d = tempfile::tempdir().unwrap();
    assert!(Switches::load(d.path()).on("documents"));
    assert_eq!(switch(d.path(), &[]).1["documents"], "on");
    let (code, out, _) = switch(d.path(), &["documents", "off"]);
    assert_eq!((code, &out["documents"]), (0, &json!("off")));
    assert_eq!(switch(d.path(), &["documents", "maybe"]).0, 2);
    assert_eq!(Switches::load(d.path()).mode("documents"), "off");
}

#[test]
fn switches_sw_10() {
    let d = tempfile::tempdir().unwrap();
    for args in [["pulse", "on"], ["organizer_model", "propose"]] {
        assert_eq!(run(d.path(), &args).0, 0, "{args:?}");
        let now = folder(d.path());
        assert_eq!(now.keys().collect::<Vec<_>>(), [GOOD, "switches.json"], "no temporary file is left");
        assert_eq!(now[GOOD], now["switches.json"], "{args:?}");
        assert_mode_600(&d.path().join(GOOD));
    }
    assert_eq!(Switches::load(d.path()).mode("organizer_model"), "propose");
}

#[test]
fn switches_sw_11() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join(GOOD)).unwrap();
    let (code, out, err) = switch(d.path(), &["pulse", "on"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out["pulse"], "on");
    assert!(Switches::load(d.path()).on("pulse"));
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(err.contains(GOOD), "{err}");
    assert_eq!(folder(d.path()).keys().collect::<Vec<_>>(), [GOOD, "switches.json"], "no temporary file is left");
}

#[test]
fn switches_sw_12() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join(GOOD), r#"{"pulse": "on"}"#).unwrap();
    let before = folder(d.path());
    let s = Switches::load(d.path());
    assert!(!s.on("pulse") && s.problems.is_empty(), "{:?}", s.problems);
    assert_eq!(run(d.path(), &["--restore"]), (0, NOT_DAMAGED.into(), String::new()));
    assert_eq!(folder(d.path()), before, "a missing file is never put back");
}

#[test]
fn switches_sw_13() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join(GOOD), r#"{"pulse": "on", "search_lane": "maybe"}"#).unwrap();
    let line = format!("{}: damaged; the last good copy (switches.good.json) is in use", d.path().join("switches.json").display());
    for bad in ["not json", "[1]", "a folder"] {
        if bad == "a folder" { put_folder(d.path()) } else { put(d.path(), bad) }
        let before = folder(d.path());
        let s = Switches::load(d.path());
        assert!(s.on("pulse"), "{bad}: {:?}", s.problems);
        assert_eq!(s.mode("search_lane"), "on", "{bad}");
        assert_eq!(s.problems.len(), 2, "{bad}: {:?}", s.problems);
        assert_eq!(s.problems[0], line, "{bad}");
        assert!(s.problems[1].starts_with("switch search_lane:"), "{bad}: {:?}", s.problems);
        let (code, out, err) = switch(d.path(), &[]);
        assert_eq!(code, 0, "{err}");
        assert_eq!((&out["pulse"], &out["search_lane"], &out["problems"][0]), (&json!("on"), &json!("on"), &json!(line)), "{bad}");
        assert_eq!(folder(d.path()), before, "a read writes nothing: {bad}");
    }
}

#[test]
fn switches_sw_14() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "not json");
    let alone = Switches::load(d.path()).problems;
    assert_eq!(alone.len(), 1, "{alone:?}");
    assert!(alone[0].contains("switches.json") && alone[0].ends_with("; the defaults are in use"), "{alone:?}");
    for bad in ["x", "[1]"] {
        fs::write(d.path().join(GOOD), bad).unwrap();
        let s = Switches::load(d.path());
        assert!(!s.on("pulse"), "{bad}");
        assert_eq!(s.problems, alone, "{bad}");
    }
    // the same damaged file beside a usable copy: only now is the copy read
    fs::write(d.path().join(GOOD), r#"{"pulse": "on"}"#).unwrap();
    assert!(Switches::load(d.path()).on("pulse"));
}

#[test]
fn switches_sw_15() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"search_lane": "maybe", "pulse": "on"}"#);
    fs::write(d.path().join(GOOD), r#"{"search_lane": "shadow"}"#).unwrap();
    let before = folder(d.path());
    let s = Switches::load(d.path());
    assert_eq!(s.mode("search_lane"), "on", "the good copy is never read for a value that is not allowed");
    assert!(s.on("pulse"));
    assert_eq!(s.problems.len(), 1, "{:?}", s.problems);
    assert!(s.problems[0].starts_with("switch search_lane:"), "{:?}", s.problems);
    assert_eq!(run(d.path(), &["--restore"]), (0, format!("{NOT_DAMAGED}settings not allowed: 1\n"), String::new()));
    assert_eq!(folder(d.path()), before);
}

#[test]
fn switches_sw_16() {
    let d = tempfile::tempdir().unwrap();
    let cut = "{\"pulse\": \"on\", ";
    // a layout no writer of Enigma makes, and no line end: the bytes are put back, never written anew
    let good = "{\"future_part\":\"x\",\n\n   \"pulse\" : \"on\"}";
    put(d.path(), cut);
    fs::write(d.path().join(GOOD), good).unwrap();
    assert_eq!(run(d.path(), &["--restore"]), (0, RESTORED.into(), String::new()));
    let now = folder(d.path());
    assert_eq!(now["switches.json"].as_deref(), Some(good.as_bytes()));
    assert_eq!(now[GOOD].as_deref(), Some(good.as_bytes()));
    let kept: Vec<&String> = now.keys().filter(|n| n.starts_with("switches.damaged-")).collect();
    assert_eq!((kept.len(), now.len()), (1, 3), "one kept file and no temporary file: {:?}", now.keys());
    let stamp = kept[0].strip_prefix("switches.damaged-").and_then(|n| n.strip_suffix(".json")).unwrap();
    assert!(stamp.len() == 15 && stamp.bytes().enumerate().all(|(i, b)| if i == 8 { b == b'-' } else { b.is_ascii_digit() }), "{stamp}");
    assert_eq!(now[kept[0]].as_deref(), Some(cut.as_bytes()));
    assert_mode_600(&d.path().join("switches.json"));
    assert_mode_600(&d.path().join(kept[0]));
    let s = Switches::load(d.path());
    assert!(s.on("pulse") && s.problems.is_empty(), "{:?}", s.problems);
    assert_eq!(run(d.path(), &["--restore"]), (0, NOT_DAMAGED.into(), String::new()));
    assert_eq!(folder(d.path()), now, "a second restore changes nothing");
}

#[test]
fn switches_sw_17() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "not json");
    for good in [None, Some("[1]")] {
        if let Some(g) = good {
            fs::write(d.path().join(GOOD), g).unwrap();
        }
        let before = folder(d.path());
        assert_eq!(run(d.path(), &["--restore"]), (1, NO_COPY.into(), String::new()), "{good:?}");
        assert_eq!(folder(d.path()), before, "{good:?}");
    }
}

/// A restore that cannot be done: the fixed line on stdout, a reason on stderr, exit 1, nothing changed.
fn assert_not_put_back(state: &Path) {
    let before = folder(state);
    let (code, out, err) = run(state, &["--restore"]);
    assert_eq!((code, out.as_str()), (1, NOT_PUT_BACK), "{err}");
    assert!(err.contains("switches.json") && err.trim_end().lines().count() == 1, "{err}");
    assert_eq!(folder(state), before);
    assert!(Switches::load(state).on("pulse"), "the copy stays in use");
}

#[test]
fn switches_sw_20() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join(GOOD), r#"{"pulse": "on"}"#).unwrap();
    // a damaged file that cannot be read cannot be kept, so it is not replaced
    put_folder(d.path());
    assert_not_put_back(d.path());
    // a damaged file that can be kept nowhere: the state folder takes no new file
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::remove_dir(d.path().join("switches.json")).unwrap();
        put(d.path(), "not json");
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let held = std::panic::catch_unwind(|| assert_not_put_back(d.path()));
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o700)).unwrap();
        held.unwrap();
    }
}

#[test]
fn switches_sw_18() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), "not json");
    fs::write(d.path().join(GOOD), r#"{"pulse": "on"}"#).unwrap();
    let before = folder(d.path());
    let (code, out, err) = run(d.path(), &["pulse", "off"]);
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    assert!(err.contains("--restore"), "{err}");
    let (code, out, err) = run(d.path(), &["--restore", "pulse", "off"]);
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    assert_eq!(folder(d.path()), before);
}

#[test]
fn switches_sw_19() {
    // the night reads these lines whole (17 §3.2 step 6), so its script must hold each as the binary prints it
    let night = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("dev/night/librarian-nightly.sh")).unwrap();
    for found in [Restore::Restored, Restore::NotDamaged, Restore::NoGoodCopy] {
        assert!(night.contains(&format!("\"{}\"", found.line())), "{found:?}");
    }
    assert!(night.contains(&format!("\"{}\"", enigma_mcp::switches::NOT_PUT_BACK)));
    assert!(night.contains("\"settings not allowed: \""));
}

#[test]
fn switches_sw_21() {
    // 22 §1, 27 §2: a cap is a whole number. Anything else must never read as "no cap" without a word.
    let d = tempfile::tempdir().unwrap();
    for (name, bad) in [("daily_calls", "ten"), ("daily_calls", "+5"), ("daily_calls", "6 0"), ("codex_week_calls", "1.5")] {
        let (code, _, err) = switch(d.path(), &[name, bad]);
        assert_eq!(code, 2, "{name} {bad}");
        assert!(err.contains(&format!("switch {name}: {bad} is not allowed")), "{err}");
        assert!(!d.path().join("switches.json").exists(), "a refused set writes nothing");
    }
    let (code, v, _) = switch(d.path(), &["daily_calls", "45"]);
    assert_eq!((code, &v["daily_calls"]), (0, &json!("45")));
    // unset: the built-in 60 of full (27 §2)
    let (code, v, _) = switch(d.path(), &["daily_calls", "unset"]);
    assert_eq!((code, &v["daily_calls"]), (0, &json!("60")));
    // written by hand: the key has its default, the problem is named, and the night's check counts it
    put(d.path(), r#"{"daily_calls": "ten", "seal": "on"}"#);
    let s = Switches::load(d.path());
    assert_eq!(s.path("daily_calls"), Some("60".into()));
    assert!(s.on("seal"));
    assert_eq!(s.problems, [r#"switch daily_calls: "ten" is not allowed; it stays at its default"#]);
    let (code, out, _) = run(d.path(), &["--restore"]);
    assert_eq!((code, out.as_str()), (0, "switches.json is not damaged; nothing was changed\nsettings not allowed: 1\n"));
}

#[test]
fn switches_sw_22() {
    // 22 §1: a cap written into the file by hand as a JSON number is that whole number, not a cap that is dropped
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"daily_calls": 60, "codex_week_calls": 0}"#);
    let s = Switches::load(d.path());
    assert_eq!((s.path("daily_calls"), s.path("codex_week_calls")), (Some("60".into()), Some("0".into())));
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    assert_eq!(s.report()["daily_calls"], json!("60"));
    for bad in ["1.5", "-3", "true"] {
        put(d.path(), &format!(r#"{{"daily_calls": {bad}}}"#));
        let s = Switches::load(d.path());
        assert_eq!(s.path("daily_calls"), Some("60".into()), "{bad}: full's built-in cap");
        assert_eq!(s.problems, [format!("switch daily_calls: {bad} is not allowed; it stays at its default")]);
    }
}

#[test]
fn switches_sw_23() {
    // 22 §1: with no file every key has its built-in default, and the defaults are the released behaviour
    let d = tempfile::tempdir().unwrap();
    let r = Switches::load(d.path()).report();
    let m = r.as_object().unwrap();
    assert_eq!(m.len(), 81, "80 keys and problems");
    let id = "embeddinggemma-2-BF16:68bae29d62fb8c7d";
    let built_in = json!({
        "mode": "full",
        "query_server": "on", "documents": "on", "facts": "on", "self_test": "on", "profile_refresh": "on", "focus_edits": "on",
        "search_lane": "on", "note_lane": "on", "router": "on", "seal": "on", "guards": "on", "drawers": "on", "search_cache": "on",
        "spelled_words": "on", "time_search": "on",
        "organizer_model": "propose", "merge_model": "propose", "daily_calls": "60",
        "organizer_model_min": "0.70", "organizer_model_neighbours": "3", "organizer_model_shape": "first", "organizer_model_k": "5",
        "organizer_model_centred": "yes", "organizer_model_id": id,
        "merge_model_min": "0.75", "merge_model_shape": "mean", "merge_model_k": "2", "merge_model_mutual": "yes", "merge_model_id": id,
    });
    for (k, v) in m {
        match built_in.get(k) {
            Some(want) => assert_eq!(v, want, "{k}"),
            None => assert!(v == &json!("off") || v == &json!([]) || v.is_null(), "{k} is {v} with no switch file"),
        }
    }
    assert!(!d.path().join("switches.json").exists() && !d.path().join("switches.good.json").exists(), "a read writes nothing");
}

#[test]
fn switches_sw_26() {
    // 22 §1: a value the file holds wins; an unset key takes its default from the column `mode` selects
    let d = tempfile::tempdir().unwrap();
    let seven = ["search_lane", "note_lane", "router", "seal", "guards", "drawers", "search_cache"];
    let lite_off = ["search_lane", "note_lane", "router", "seal", "query_server", "documents", "facts", "self_test", "profile_refresh", "focus_edits", "organizer_model", "merge_model",
        "spelled_words", "time_search"];
    let owner = r#"{"pulse": "on", "search_lane": "on", "note_lane": "on", "router": "on", "seal": "on", "guards": "on", "drawers": "on", "search_cache": "on""#;
    // the owner's file: his seven equal full's values, so nothing changes
    put(d.path(), &format!("{owner}}}"));
    let mine = effective(d.path());
    fs::remove_file(d.path().join("switches.json")).unwrap();
    let mut none = effective(d.path());
    assert_eq!(none["mode"], "full");
    none["pulse"] = json!("on");
    assert_eq!(mine, none, "the owner's file is full with pulse on");
    // {"mode": "lite"}: lite's defaults; the three rails stay on, the measured settings are unset
    put(d.path(), r#"{"mode": "lite"}"#);
    let s = Switches::load(d.path());
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    assert_eq!(s.mode("mode"), "lite");
    for k in lite_off {
        assert_eq!(s.mode(k), "off", "{k} under lite");
    }
    for k in ["guards", "drawers", "search_cache"] {
        assert!(s.on(k), "{k} is on in both modes");
    }
    assert_eq!((s.path("organizer_model_min"), s.path("merge_model_id")), (None, None), "the measured settings are full's");
    assert_eq!(s.path("daily_calls"), None, "the built-in cap is full's");
    // the owner's file with mode lite: lite's defaults, his seven still read as on
    put(d.path(), &format!(r#"{owner}, "mode": "lite"}}"#));
    let s = Switches::load(d.path());
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    for k in seven {
        assert!(s.on(k), "{k} as written");
    }
    for k in ["query_server", "documents", "facts", "self_test", "profile_refresh", "focus_edits", "organizer_model", "merge_model"] {
        assert_eq!(s.mode(k), "off", "{k} under lite");
    }
    assert_eq!(s.path("organizer_model_k"), None);
}

/// The effective values of one read, without its problems.
fn effective(state: &Path) -> Value {
    let mut r = Switches::load(state).report();
    r.as_object_mut().unwrap().remove("problems");
    r
}

#[test]
fn switches_sw_24() {
    // 22 §1: no file, a damaged file without a copy and a file of unknown keys are the same released behaviour
    let d = tempfile::tempdir().unwrap();
    let none = effective(d.path());
    put(d.path(), "not json");
    assert_eq!(effective(d.path()), none, "a damaged file without a good copy");
    put(d.path(), r#"{"future_part": "x", "other": [1]}"#);
    assert_eq!(effective(d.path()), none, "a file of unknown keys");
}

#[test]
fn switches_sw_25() {
    // 22 §1: a recorded measured setting wins; unset returns it to its built-in value
    let d = tempfile::tempdir().unwrap();
    let (code, out, err) = switch(d.path(), &["organizer_model_min", "0.8"]);
    assert_eq!((code, &out["organizer_model_min"]), (0, &json!("0.8")), "{err}");
    let (code, out, _) = switch(d.path(), &["organizer_model_min", "unset"]);
    assert_eq!((code, &out["organizer_model_min"]), (0, &json!("0.70")));
    let file: Value = serde_json::from_str(&fs::read_to_string(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(file, json!({}));
    assert_eq!(Switches::load(d.path()).path("organizer_model_min").as_deref(), Some(Path::new("0.70")));
}

/// The seven keys the mode sets (22 §1 "Retired keys").
const RETIRED: [&str; 7] = ["search_lane", "note_lane", "router", "seal", "guards", "drawers", "search_cache"];

#[test]
fn switches_sw_27() {
    // 22 §1: a key the mode sets is refused by `switch`, whatever the value, and nothing is written
    let d = tempfile::tempdir().unwrap();
    for name in RETIRED {
        let (code, _, err) = run(d.path(), &[name, "on"]);
        assert_eq!(code, 2, "{name}");
        assert!(err.contains(&format!("switch {name} is set by the mode")), "{name}: {err}");
        assert!(!d.path().join("switches.json").exists() && !d.path().join(GOOD).exists(), "{name}");
    }
}

#[test]
fn switches_sw_28() {
    // 22 §1: setting mode removes the seven from the file and keeps every other key
    let d = tempfile::tempdir().unwrap();
    let mut file = json!({"pulse": "on", "future_part": "x"});
    for name in RETIRED {
        file[name] = json!("on");
    }
    put(d.path(), &file.to_string());
    let (code, out, err) = switch(d.path(), &["mode", "lite"]);
    assert_eq!((code, &out["mode"]), (0, &json!("lite")), "{err}");
    // the printed report is lite's: the twelve off, the three rails and pulse on, every other key off, empty or unset
    let lite_off = ["search_lane", "note_lane", "router", "seal", "query_server", "documents", "facts", "self_test", "profile_refresh", "focus_edits", "organizer_model", "merge_model"];
    for (k, v) in out.as_object().unwrap() {
        match k.as_str() {
            "mode" | "problems" => {}
            "pulse" | "guards" | "drawers" | "search_cache" => assert_eq!(v, "on", "{k}"),
            _ if lite_off.contains(&k.as_str()) => assert_eq!(v, "off", "{k}"),
            _ => assert!(v == &json!("off") || v == &json!([]) || v.is_null(), "{k} is {v} under lite"),
        }
    }
    assert_eq!(out["problems"], json!([]));
    let written: Value = serde_json::from_str(&fs::read_to_string(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!(written, json!({"pulse": "on", "future_part": "x", "mode": "lite"}));
    assert_eq!(fs::read(d.path().join(GOOD)).unwrap(), fs::read(d.path().join("switches.json")).unwrap());
    assert_eq!(switch(d.path(), &["mode", "maybe"]).0, 2);
}

#[test]
fn switches_sw_29() {
    // 22 §1: the seven written by hand are still read, beside mode, with no problem line
    let d = tempfile::tempdir().unwrap();
    let mut file = json!({"mode": "lite", "search_lane": "shadow", "router": "all"});
    for name in ["note_lane", "seal", "guards", "drawers", "search_cache"] {
        file[name] = json!("on");
    }
    put(d.path(), &file.to_string());
    let s = Switches::load(d.path());
    assert!(s.problems.is_empty(), "{:?}", s.problems);
    assert_eq!((s.mode("mode"), s.mode("search_lane"), s.mode("router")), ("lite", "shadow", "all"));
    assert!(["note_lane", "seal", "guards", "drawers", "search_cache"].iter().all(|k| s.on(k)));
    assert_eq!(run(d.path(), &["--restore"]).1, NOT_DAMAGED);
}

/// `enigma-mcp mode ARGS`: exit code, stdout, stderr.
fn mode(state: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(bin()).arg("mode").args(args).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", state).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// What `enigma-mcp mode lite` prints (14 §2 mode), without and with its cloud lines.
const LITE_HEAD: &str = "mode: lite (was full)
search: words and the small model; the passage store is kept and not used
night: enigma-night embed and stages do nothing in lite
organizer and merge: the small model's vote and candidates; the Librarian's applying run moves notes, as before there were modes
";
const LITE_CLOUD: &str = "cloud: with no lane or cap, waiting notes go to codex (or ENIGMA_EXTRACTOR) unsealed with no daily limit;
  enigma-mcp switch extractor_lane claude and daily_calls N limit it
";
const LITE_NEXT: &str = "next: the small model (34 MB), fetched and checked into the Hugging Face cache: enigma-mcp fetch small\n";
const FULL_HEAD: &str = "mode: full (was lite)
search: words, passages and meaning from the store; until the store is built each search says why meaning was not used
next: enigma-mcp switch eg2_model PATH; enigma-mcp switch eg2_model_sha256 HEX; then enigma-night embed VAULT --attended
";
const FULL_CLOUD: &str = "cloud: sealed; no lane is recorded: notes wait (enigma-mcp switch extractor_lane claude); at most 60 calls a day\n";

#[test]
fn switches_mo_01() {
    // 14 §2 mode: with no value it prints the mode in effect and writes nothing
    let d = tempfile::tempdir().unwrap();
    let (code, out, err) = mode(d.path(), &[]);
    assert_eq!((code, out.as_str()), (0, "full\n"), "{err}");
    assert!(folder(d.path()).is_empty(), "a read writes nothing");
    put(d.path(), r#"{"mode": "lite"}"#);
    assert_eq!(mode(d.path(), &[]).1, "lite\n");
}

#[test]
fn switches_mo_02() {
    // 14 §2 mode: setting it clears the seven, keeps every other key and prints what changed
    let d = tempfile::tempdir().unwrap();
    let mut file = json!({"pulse": "on"});
    for name in RETIRED {
        file[name] = json!("on");
    }
    put(d.path(), &file.to_string());
    let (code, out, err) = mode(d.path(), &["lite"]);
    assert_eq!((code, out), (0, format!("{LITE_HEAD}{LITE_CLOUD}{LITE_NEXT}")), "{err}");
    let written = |state: &Path| -> Value { serde_json::from_str(&fs::read_to_string(state.join("switches.json")).unwrap()).unwrap() };
    assert_eq!(written(d.path()), json!({"pulse": "on", "mode": "lite"}));
    assert_eq!(fs::read(d.path().join(GOOD)).unwrap(), fs::read(d.path().join("switches.json")).unwrap());
    assert_eq!(mode(d.path(), &[]).1, "lite\n");
    let (code, out, err) = mode(d.path(), &["full"]);
    assert_eq!((code, out), (0, format!("{FULL_HEAD}{FULL_CLOUD}")), "{err}");
    assert_eq!(written(d.path()), json!({"pulse": "on", "mode": "full"}));
}

#[test]
fn switches_mo_03() {
    // 14 §2 mode: a value other than full or lite is a usage error; a damaged file is refused as `switch` refuses it
    let d = tempfile::tempdir().unwrap();
    let (code, out, err) = mode(d.path(), &["maybe"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.trim_end().lines().last().unwrap().starts_with("enigma-mcp mode: error: "), "{err}");
    assert!(folder(d.path()).is_empty(), "nothing is written");
    put(d.path(), "not json");
    let before = folder(d.path());
    let (code, out, err) = mode(d.path(), &["lite"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("enigma-mcp mode: ") && err.contains("nothing was set"), "{err}");
    assert_eq!(folder(d.path()), before, "nothing is written");
}

#[test]
fn switches_mo_04() {
    // 14 §2 mode: with a lane recorded neither mode prints its cloud lines
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"extractor_lane": "claude"}"#);
    let (code, out, err) = mode(d.path(), &["lite"]);
    assert_eq!((code, out), (0, format!("{LITE_HEAD}{LITE_NEXT}")), "{err}");
    let (code, out, err) = mode(d.path(), &["full"]);
    assert_eq!((code, out), (0, FULL_HEAD.to_string()), "{err}");
}

#[test]
fn switches_sw_30() {
    // 22 §1: a command waits for the one that is writing, so neither writes back the other's old value
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"mode": "lite", "extractor_lane": "claude"}"#);
    let held = common::hold(d.path(), "switches.lock");
    let mut second = Command::new(bin()).args(["switch", "pulse", "on"]).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", d.path()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(second.try_wait().unwrap().is_none(), "the second command did not wait");
    put(d.path(), r#"{"mode": "lite", "extractor_lane": "none"}"#);
    drop(held);
    assert!(second.wait().unwrap().success());
    let now: Value = serde_json::from_slice(&fs::read(d.path().join("switches.json")).unwrap()).unwrap();
    assert_eq!((&now["extractor_lane"], &now["pulse"]), (&json!("none"), &json!("on")), "{now}");
}

#[test]
fn switches_sw_31() {
    // 22 §1: a name this build does not know is told on stderr, and is no problem: a newer build may have added it
    let d = tempfile::tempdir().unwrap();
    put(d.path(), r#"{"pulse": "on", "trancripts": "on"}"#);
    let (code, out, err) = switch(d.path(), &[]);
    assert_eq!((code, &out["pulse"], &out["problems"]), (0, &json!("on"), &json!([])), "{err}");
    assert_eq!(err, "enigma-mcp switch: \"trancripts\" is no switch of this build; it is kept in the file and ignored\n");
    assert_eq!(run(d.path(), &["--restore"]).1, NOT_DAMAGED);
}

#[test]
fn switches_mo_05() {
    // 14 §2 mode: a printed command names the vault that was given, so that a pasted line writes to its settings
    let (d, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let vault = d.path().join("my vault");
    fs::create_dir(&vault).unwrap();
    let at = format!("enigma-mcp switch --vault {} ", enigma_mcp::mcp_sync::quote_word(&vault.display().to_string()));
    for lane in [json!({}), json!({"extractor_lane": "none"})] {
        put(state.path(), &lane.to_string());
        for value in ["lite", "full"] {
            let (code, out, err) = mode(state.path(), &["--vault", vault.to_str().unwrap(), value]);
            let commands = out.matches("enigma-mcp switch").count();
            assert!(code == 0 && commands > 0, "{out}{err}");
            assert_eq!(out.matches(&at).count(), commands, "{value}: {out}");
        }
    }
    // one given as a relative path is printed whole
    let o = Command::new(bin()).args(["mode", "--vault", "my vault", "full"]).current_dir(d.path()).env_remove("ENIGMA_VAULT_PATH").env("ENIGMA_STATE_DIR", state.path()).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains(" --vault ") && !out.contains(&format!("--vault {}", enigma_mcp::mcp_sync::quote_word("my vault"))), "{out}");
}
