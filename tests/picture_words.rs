//! acceptance/gate.yaml, GT-35 and GT-36: which kept words of a clear picture stand (27 §7.5); GT-39: switched off,
//! none is kept. Made-up hashes and texts: no picture is read and nothing is sent.
use enigma_mcp::gate::{self, Reason};
use enigma_mcp::look::Looks;
use enigma_mcp::picture_words::{self, Kept, current, standing};
use enigma_mcp::switches::Switches;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

const FIRST: &str = "MARKWORD notes from the front desk\non a quiet day";
const SECOND: &str = "The second picture's words";

fn hash(letter: char) -> String {
    letter.to_string().repeat(64)
}

fn stamp() -> String {
    format!("{}|eng|reader 9.9", gate::rules())
}

fn kept(stamp: &str) -> Kept {
    Kept { stamp: stamp.into(), words: BTreeMap::from([(hash('a'), FIRST.to_string()), (hash('b'), SECOND.to_string())]) }
}

fn record(stamp: &str, lines: &[(char, &str)]) -> String {
    format!("{stamp}\n{}", lines.iter().map(|(letter, word)| format!("{}\t{word}\n", hash(*letter))).collect::<String>())
}

fn only(letter: char, text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(hash(letter), text.to_string())])
}

fn no_for(letter: char) -> Looks {
    Looks::read(&format!("looks 1\n{}\tno\n", hash(letter))).unwrap()
}

#[test]
fn gate_gt_35() {
    let stamp = stamp();
    let kept = kept(&stamp);
    // the file's text and back
    assert_eq!(Kept::read(&kept.text()), Some(kept.clone()));
    assert!(kept.text().contains("MARKWORD"));
    let no_hash = json!({"stamp": stamp, "words": {"abc": "x"}}).to_string();
    let capitals = json!({"stamp": stamp, "words": {"A".repeat(64): "x"}}).to_string();
    for bad in ["", "[]", "{}", r#"{"words":{}}"#, r#"{"stamp":1,"words":{}}"#, r#"{"stamp":"s","words":[]}"#, r#"{"stamp":"s","words":{},"more":1}"#, no_hash.as_str(), capitals.as_str()] {
        assert_eq!(Kept::read(bad), None, "{bad}");
    }
    assert_eq!(Kept::read(r#"{"stamp":"s","words":{}}"#), Some(Kept { stamp: "s".into(), words: BTreeMap::new() }));

    let (none_held, no_answers) = (BTreeMap::new(), Looks::default());
    let stand = |kept: &Kept, record: &str| standing(kept, record, Some(&none_held), Some(&no_answers));
    let both = record(&stamp, &[('a', "clear"), ('b', "clear")]);
    assert_eq!(stand(&kept, &both), kept.words);
    // the record is of another stamp, or has none
    assert!(stand(&kept, &record(&format!("{}|eng+deu|reader 9.9", gate::rules()), &[('a', "clear"), ('b', "clear")])).is_empty());
    assert!(stand(&kept, "").is_empty());
    // a stamp of other rules, though the record shares it: one more digit, and no rules line at all
    for other in [format!("{}0|eng|reader 9.9", gate::rules()), "eng|reader 9.9".to_string(), gate::rules()] {
        assert!(stand(&self::kept(&other), &record(&other, &[('a', "clear"), ('b', "clear")])).is_empty(), "{other}");
    }
    // the record holds the second, or does not name it
    assert_eq!(stand(&kept, &record(&stamp, &[('a', "clear"), ('b', "too few words")])), only('a', FIRST));
    assert_eq!(stand(&kept, &record(&stamp, &[('a', "clear"), ('b', "probably fine")])), only('a', FIRST));
    assert_eq!(stand(&kept, &record(&stamp, &[('a', "clear")])), only('a', FIRST));
    // a line of the record gives it a reason that holds for good, before or after its clear line
    assert_eq!(stand(&kept, &record(&stamp, &[('a', "clear"), ('b', "clear"), ('b', "a password field")])), only('a', FIRST));
    assert_eq!(stand(&kept, &record(&stamp, &[('b', "a password field"), ('a', "clear"), ('b', "clear")])), only('a', FIRST));
    // the held list names the first
    let held = BTreeMap::from([(hash('a'), Reason::Code)]);
    assert_eq!(standing(&kept, &both, Some(&held), Some(&no_answers)), only('b', SECOND));
    // the owner's no for the first; his yes changes nothing
    assert_eq!(standing(&kept, &both, Some(&none_held), Some(&no_for('a'))), only('b', SECOND));
    let yes = Looks::read(&format!("looks 1\n{}\tyes\n", hash('a'))).unwrap();
    assert_eq!(standing(&kept, &both, Some(&none_held), Some(&yes)), kept.words);
    // a held list or answers that could not be read
    assert!(standing(&kept, &both, None, Some(&no_answers)).is_empty());
    assert!(standing(&kept, &both, Some(&none_held), None).is_empty());
    // the record's clear for a hash with no kept words gives nothing
    assert_eq!(stand(&Kept { stamp: stamp.clone(), words: only('a', FIRST) }, &both), only('a', FIRST));
}

fn switches(state: &Path, off: Option<&str>) {
    let mut all = json!({"captions": "on", "ocr": "on", "picture_notes": "on"});
    if let Some(name) = off {
        all[name] = json!("off");
    }
    std::fs::write(state.join("switches.json"), all.to_string()).unwrap();
}

#[test]
fn gate_gt_36() {
    let d = tempfile::tempdir().unwrap();
    let state = d.path();
    let gate_file = |name: &str| state.join("gate").join(name);
    std::fs::create_dir_all(state.join("gate")).unwrap();
    let stamp = stamp();
    let kept = kept(&stamp);
    let both = record(&stamp, &[('a', "clear"), ('b', "clear")]);
    let now = || current(state, &Switches::load(state));
    switches(state, None);
    picture_words::keep(state, &kept).unwrap();
    std::fs::write(gate_file("verdicts.tsv"), &both).unwrap();
    let file = state.join(picture_words::FILE);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), kept.text());
    assert_eq!(picture_words::load(state), Some(kept.clone()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert_eq!(now(), kept.words);
    // any one of the three switches off, or no switch file
    for name in ["captions", "ocr", "picture_notes"] {
        switches(state, Some(name));
        assert!(now().is_empty(), "{name} off");
    }
    std::fs::remove_file(state.join("switches.json")).unwrap();
    assert!(now().is_empty());
    switches(state, None);
    assert_eq!(now(), kept.words);
    // no kept file, and one that is no such text
    std::fs::remove_file(&file).unwrap();
    assert!(now().is_empty() && picture_words::load(state).is_none());
    for bad in [&[0xff, 0xfe, b'\n'][..], b"{}", b""] {
        std::fs::write(&file, bad).unwrap();
        assert!(now().is_empty() && picture_words::load(state).is_none(), "{bad:?}");
    }
    picture_words::keep(state, &kept).unwrap();
    assert_eq!(now(), kept.words);
    // a record under another stamp, and none
    std::fs::write(gate_file("verdicts.tsv"), record("another stamp", &[('a', "clear"), ('b', "clear")])).unwrap();
    assert!(now().is_empty());
    std::fs::remove_file(gate_file("verdicts.tsv")).unwrap();
    assert!(now().is_empty());
    std::fs::write(gate_file("verdicts.tsv"), &both).unwrap();
    // the held list: one that cannot be read, one that names the first
    std::fs::write(gate_file("held.tsv"), "no list\n").unwrap();
    assert!(now().is_empty());
    std::fs::write(gate_file("held.tsv"), gate::held_text(&BTreeMap::from([(hash('a'), Reason::Secret)]))).unwrap();
    assert_eq!(now(), only('b', SECOND));
    std::fs::remove_file(gate_file("held.tsv")).unwrap();
    // the owner's answers: unreadable, and a no for the first
    std::fs::write(gate_file("looks.tsv"), "no answers\n").unwrap();
    assert!(now().is_empty());
    std::fs::write(gate_file("looks.tsv"), format!("looks 1\n{}\tno\n", hash('a'))).unwrap();
    assert_eq!(now(), only('b', SECOND));
    std::fs::remove_file(gate_file("looks.tsv")).unwrap();
    assert_eq!(now(), kept.words);
}

#[test]
fn gate_gt_39() {
    const REMOVED: &str = "picture words: the kept words were removed (they are switched off)";
    let (vault, st) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let state = st.path();
    let (file, tmp) = (state.join(picture_words::FILE), state.join("picture_words.tmp"));
    let kept = kept(&stamp());
    // every stage off but the one in question, and a reader that cannot be started: nothing is judged
    let quiet = |more: serde_json::Value| {
        let mut all = json!({"profile_refresh": "off", "reread": "off", "keys_stage": "off", "self_test": "off", "facts": "off", "second_rating": "off", "repo_briefs": "off", "code_memory": "off", "captions": "on", "ocr": "on", "picture_notes": "on"});
        for (name, value) in more.as_object().unwrap() {
            all[name] = value.clone();
        }
        std::fs::write(state.join("switches.json"), all.to_string()).unwrap();
    };
    let stages = || {
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night"));
        for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("ENIGMA_")) {
            cmd.env_remove(name);
        }
        let o = cmd.args(["stages", vault.path().to_str().unwrap(), "--state-dir", state.to_str().unwrap(), "--attended"]).env("ENIGMA_TESSERACT", state.join("no reader here")).stdin(std::process::Stdio::null()).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let put = || {
        picture_words::keep(state, &kept).unwrap();
        std::fs::write(&tmp, "MARKWORD left by a write that did not finish").unwrap();
    };
    // all three on: the file is left
    quiet(json!({}));
    put();
    assert!(!stages().contains(REMOVED));
    assert_eq!(picture_words::load(state), Some(kept.clone()));
    // any one of them off, or lite: the file and what a write left beside it are removed, and it is said once
    for off in [json!({"picture_notes": "off"}), json!({"captions": "off"}), json!({"ocr": "off"}), json!({"mode": "lite"})] {
        quiet(off.clone());
        put();
        let out = stages();
        assert_eq!(out.matches(REMOVED).count(), 1, "{off}: {out}");
        assert!(!file.exists() && !tmp.exists(), "{off}");
        assert!(!stages().contains(REMOVED), "{off}");
        assert!(!out.contains("MARKWORD"));
    }
    // under lite the words that are kept do not stand either
    quiet(json!({"mode": "lite"}));
    put();
    std::fs::create_dir_all(state.join("gate")).unwrap();
    std::fs::write(state.join("gate/verdicts.tsv"), record(&kept.stamp, &[('a', "clear"), ('b', "clear")])).unwrap();
    assert!(current(state, &Switches::load(state)).is_empty());
    quiet(json!({}));
    assert_eq!(current(state, &Switches::load(state)), kept.words);
}
