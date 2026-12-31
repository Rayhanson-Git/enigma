//! The switch file (22 §1): a value the file holds wins; an unset key takes its default from the column `mode` selects.
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub const FILE: &str = "switches.json";
/// The bytes of the last file `set` wrote: what a damaged file is read from and put back from (22 §1).
pub const GOOD: &str = "switches.good.json";

enum Shape {
    Mode(&'static [&'static str]),
    List,
    Path,
    /// A whole number written as a string (27 §2): a cap that does not parse must never read as "no cap".
    Number,
}

const ON_OFF: &[&str] = &["off", "on"];
/// A part of the released behaviour: on unless switched off.
const ON_FIRST: &[&str] = &["on", "off"];
/// A housekeeping job on the Google model (34 §1, §7): propose and on in the new space, or off.
const HOUSEKEEPING: &[&str] = &["propose", "off", "on"];

/// Every key, in the order of 22 §1; the first value of a mode is its default under `full`.
const KEYS: [(&str, Shape); 80] = [
    ("mode", Shape::Mode(&["full", "lite"])),
    ("search_lane", Shape::Mode(&["on", "off", "shadow"])),
    ("query_server", Shape::Mode(ON_FIRST)),
    ("pulse", Shape::Mode(ON_OFF)),
    ("personal", Shape::Mode(ON_OFF)),
    ("personal_entrypoints", Shape::List),
    ("personal_require", Shape::List),
    ("personal_deny", Shape::List),
    ("personal_deny_ancestors", Shape::List),
    ("seal", Shape::Mode(ON_FIRST)),
    ("guards", Shape::Mode(ON_FIRST)),
    ("drawers", Shape::Mode(ON_FIRST)),
    ("delegation", Shape::Mode(ON_OFF)),
    ("codex", Shape::Mode(ON_OFF)),
    ("canary", Shape::Mode(ON_OFF)),
    ("agent_check", Shape::Mode(ON_OFF)),
    ("eg2_server", Shape::Path),
    ("eg2_model", Shape::Path),
    ("eg2_model_sha256", Shape::Path),
    ("eg2_mmproj", Shape::Path),
    ("eg2_mmproj_sha256", Shape::Path),
    ("claude_bin", Shape::Path),
    ("codex_bin", Shape::Path),
    ("codex_home", Shape::Path),
    ("call_timeout", Shape::Path),
    ("extractor_lane", Shape::Path),
    ("daily_calls", Shape::Number),
    ("codex_week_calls", Shape::Number),
    ("search_keys", Shape::Mode(ON_OFF)),
    ("reread", Shape::Mode(ON_OFF)),
    ("reread_snapshot", Shape::Path),
    ("keys_stage", Shape::Mode(ON_OFF)),
    ("captions", Shape::Mode(ON_OFF)),
    ("embed_minutes", Shape::Path),
    ("claude_models", Shape::List),
    ("codex_models", Shape::List),
    ("ocr", Shape::Mode(ON_OFF)),
    ("media_files", Shape::Mode(ON_OFF)),
    ("profile_refresh", Shape::Mode(ON_FIRST)),
    ("second_rating", Shape::Mode(ON_OFF)),
    ("timebound_sections", Shape::List),
    ("onboard_personal", Shape::Mode(ON_OFF)),
    ("onboard_agents", Shape::List),
    ("repo_briefs", Shape::Mode(ON_OFF)),
    ("repos", Shape::List),
    ("router", Shape::Mode(&["on", "off", "shadow", "all"])),
    ("code_memory", Shape::Mode(ON_OFF)),
    ("facts", Shape::Mode(ON_FIRST)),
    ("similar_on_write", Shape::Mode(ON_OFF)),
    ("focus_edits", Shape::Mode(ON_FIRST)),
    ("self_test", Shape::Mode(ON_FIRST)),
    ("night_home", Shape::Path),
    ("night_bin", Shape::Path),
    ("search_cache", Shape::Mode(ON_FIRST)),
    ("documents", Shape::Mode(ON_FIRST)),
    ("picture_text", Shape::Mode(ON_OFF)),
    ("picture_notes", Shape::Mode(ON_OFF)),
    ("spelled_words", Shape::Mode(ON_FIRST)),
    ("transcripts", Shape::Mode(ON_OFF)),
    ("time_search", Shape::Mode(&["on", "off", "boosts"])),
    ("rerank", Shape::Mode(ON_OFF)),
    ("rerank_model", Shape::Path),
    ("rerank_model_sha256", Shape::Path),
    ("speech_model", Shape::Path),
    ("picture_text_min", Shape::Path),
    ("picture_text_model", Shape::Path),
    ("organizer_model", Shape::Mode(HOUSEKEEPING)),
    ("organizer_model_min", Shape::Path),
    ("organizer_model_neighbours", Shape::Path),
    ("organizer_model_shape", Shape::Path),
    ("organizer_model_k", Shape::Path),
    ("organizer_model_centred", Shape::Path),
    ("organizer_model_id", Shape::Path),
    ("merge_model", Shape::Mode(HOUSEKEEPING)),
    ("merge_model_min", Shape::Path),
    ("merge_model_shape", Shape::Path),
    ("merge_model_k", Shape::Path),
    ("merge_model_mutual", Shape::Path),
    ("merge_model_id", Shape::Path),
    ("note_lane", Shape::Mode(ON_FIRST)),
];

/// Keys the mode sets (22 §1 "Retired keys"): `switch` refuses them, and setting `mode` removes them from the file.
const RETIRED: [&str; 7] = ["search_lane", "note_lane", "router", "seal", "guards", "drawers", "search_cache"];

/// Keys whose default under `lite` differs from `full`'s (22 §1): the old engine's values.
const LITE: [&str; 14] = [
    "search_lane", "note_lane", "router", "seal", "query_server", "documents", "facts", "self_test", "profile_refresh", "focus_edits", "organizer_model", "merge_model",
    "spelled_words", "time_search",
];

/// Built-in values under `full` of keys read with `path` (22 §1): the daily cap (27 §2) and the housekeeping settings
/// measured on the released model (34 §5).
const MEASURED_ON: &str = "embeddinggemma-2-BF16:68bae29d62fb8c7d";
const DEFAULTS: [(&str, &str); 12] = [
    ("daily_calls", "60"),
    ("organizer_model_min", "0.70"),
    ("organizer_model_neighbours", "3"),
    ("organizer_model_shape", "first"),
    ("organizer_model_k", "5"),
    ("organizer_model_centred", "yes"),
    ("organizer_model_id", MEASURED_ON),
    ("merge_model_min", "0.75"),
    ("merge_model_shape", "mean"),
    ("merge_model_k", "2"),
    ("merge_model_mutual", "yes"),
    ("merge_model_id", MEASURED_ON),
];

fn shape(name: &str) -> Option<&'static Shape> {
    KEYS.iter().find(|(k, _)| *k == name).map(|(_, s)| s)
}

fn valid(s: &Shape, v: &Value) -> bool {
    match s {
        Shape::Mode(values) => v.as_str().is_some_and(|x| values.contains(&x)),
        Shape::List => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
        Shape::Path => v.as_str().is_some_and(|x| !x.is_empty()),
        Shape::Number => v.as_str().is_some_and(|x| x.bytes().all(|b| b.is_ascii_digit()) && x.parse::<u64>().is_ok()),
    }
}

/// The effective switches of one read. Never fails: a bad file means defaults plus a problem line.
#[derive(Debug, Default)]
pub struct Switches {
    values: Map<String, Value>,
    pub problems: Vec<String>,
    /// Names in the file that this build does not know: kept and ignored, told only by `enigma-mcp switch` (22 §1).
    pub unknown: Vec<String>,
    /// `extractor_lane` stands in the file with a value that is no lane at all (a number, a list): it is read as
    /// the owner's no, because under `lite` "no lane" would send notes to the default agent (27 §2).
    lane_unreadable: bool,
}

fn read_file(state: &Path) -> std::result::Result<Map<String, Value>, String> {
    let file = state.join(FILE);
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Err(format!("{}: not a JSON object; the defaults are in use", file.display())),
        Err(e) => Err(format!("{}: {e}; the defaults are in use", file.display())),
    }
}

/// The good copy's bytes and keys, when it is there and is a JSON object.
fn good_copy(state: &Path) -> Option<(Vec<u8>, Map<String, Value>)> {
    let bytes = std::fs::read(state.join(GOOD)).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(Value::Object(m)) => Some((bytes, m)),
        _ => None,
    }
}

/// Writes one file of the state folder whole: a temporary file beside it, mode 600, then a rename.
fn put(state: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = state.join(format!("{name}.{}.tmp", std::process::id()));
    let res = crate::vault::write_synced(&tmp, bytes).and_then(|_| crate::config::owner_only(&tmp, 0o600)).and_then(|_| crate::vault::retry("state_replace", || std::fs::rename(&tmp, state.join(name))));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// The value of `extractor_lane` that is the owner's no to every cloud call (27 §2).
pub const NO_CLOUD: &str = "none";

impl Switches {
    /// load(state) (22 §1): read now, nothing cached, nothing written.
    pub fn load(state: &Path) -> Switches {
        let p = match read_file(state) {
            Ok(m) => return Switches::of(&m),
            Err(p) => p,
        };
        // the owner may have written his no into the file that cannot be read: no copy speaks for the lane (27 §2)
        let Some((_, m)) = good_copy(state) else {
            return Switches { problems: vec![p], lane_unreadable: true, ..Default::default() };
        };
        let mut out = Switches::of(&m);
        out.problems.insert(0, format!("{}: damaged; the last good copy ({GOOD}) is in use", state.join(FILE).display()));
        out.values.remove("extractor_lane");
        out.lane_unreadable = true;
        out
    }

    /// The switches of a file's keys, each checked.
    fn of(raw: &Map<String, Value>) -> Switches {
        let mut out = Switches { unknown: raw.keys().filter(|k| shape(k).is_none()).cloned().collect(), ..Default::default() };
        for (name, s) in &KEYS {
            match raw.get(*name) {
                None => {}
                // a cap typed into the file as a JSON number means that number: it must not be dropped as "not a string"
                Some(v) if matches!(s, Shape::Number) && v.is_u64() => {
                    out.values.insert((*name).into(), Value::String(v.to_string()));
                }
                Some(v) if valid(s, v) => {
                    out.values.insert((*name).into(), v.clone());
                }
                Some(v) if *name == "extractor_lane" => {
                    out.lane_unreadable = true;
                    out.problems.push(format!("switch {name}: {v} is not allowed; no cloud call is made until it is set again"));
                }
                Some(v) => out.problems.push(format!("switch {name}: {v} is not allowed; it stays at its default")),
            }
        }
        out
    }

    fn lite(&self) -> bool {
        self.values.get("mode").and_then(Value::as_str) == Some("lite")
    }

    /// A mode key's value; when unset, its default in the column `mode` selects.
    pub fn mode(&self, name: &str) -> &str {
        match (self.values.get(name).and_then(Value::as_str), shape(name)) {
            (Some(v), _) => v,
            (None, _) if self.lite() && LITE.contains(&name) => "off",
            (None, Some(Shape::Mode(values))) => values[0],
            _ => "",
        }
    }

    pub fn on(&self, name: &str) -> bool {
        self.mode(name) == "on"
    }

    pub fn list(&self, name: &str) -> Vec<String> {
        self.values.get(name).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
    }

    /// A path, string or number key's value; when unset, its built-in default under `full`.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        let built_in = || DEFAULTS.iter().find(|(k, _)| *k == name && !self.lite()).map(|(_, v)| *v);
        self.values.get(name).and_then(Value::as_str).or_else(built_in).map(PathBuf::from)
    }

    /// The recorded cloud lane (27 §2): nothing while none is recorded, and nothing after the owner's recorded no.
    pub fn lane(&self) -> Option<String> {
        self.path("extractor_lane").map(|p| p.to_string_lossy().into_owned()).filter(|_| !self.no_cloud())
    }

    /// The owner's recorded no (27 §2): `extractor_lane none`. No cloud call is made, under either mode. A near
    /// miss written into the file by hand (`None`, ` none`) and a value that is no lane at all are read as the no.
    pub fn no_cloud(&self) -> bool {
        self.lane_unreadable || self.values.get("extractor_lane").and_then(Value::as_str).is_some_and(|lane| lane.trim().eq_ignore_ascii_case(NO_CLOUD))
    }

    /// The effective switches as one object (22 §1, `enigma-mcp switch`).
    pub fn report(&self) -> Value {
        let mut m = Map::new();
        for (name, s) in &KEYS {
            let v = match s {
                Shape::Mode(_) => Value::String(self.mode(name).into()),
                Shape::List => Value::from(self.list(name)),
                Shape::Path | Shape::Number => self.path(name).map_or(Value::Null, |p| Value::String(p.to_string_lossy().into_owned())),
            };
            m.insert((*name).into(), v);
        }
        m.insert("problems".into(), Value::from(self.problems.clone()));
        Value::Object(m)
    }
}

/// One writer of the switch file at a time, from its first read to its last write: two commands at once would each
/// write back the other's old value, a recorded no included (22 §1).
fn turn(state: &Path) -> std::result::Result<crate::lock::Held, String> {
    std::fs::create_dir_all(state).map_err(|e| format!("{}: {e}", state.display()))?;
    crate::lock::turn(state, "switches.lock").map_err(|e| e.msg)
}

/// set(state, name, value) (22 §1): checks, then writes the file with every other key as it was.
pub fn set(state: &Path, name: &str, value: &str) -> std::result::Result<(), String> {
    let s = shape(name).ok_or_else(|| format!("unknown switch {name}"))?;
    if RETIRED.contains(&name) {
        return Err(format!("switch {name} is set by the mode (enigma-mcp mode full|lite)"));
    }
    let v = match s {
        Shape::List => Value::from(value.split(',').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>()),
        Shape::Path | Shape::Number if value == "unset" => Value::Null,
        // a lane is one of a few words: a slip of the hand must not be taken for a lane, or for no answer (27 §2)
        _ if name == "extractor_lane" => {
            let lane = value.trim().to_ascii_lowercase();
            if lane != NO_CLOUD && lane != "both" && crate::agents::get(&lane).is_none() {
                return Err(format!("switch {name}: {value} is not allowed; it is {}, both or {NO_CLOUD}", crate::agents::names().replace(" or ", ", ")));
            }
            Value::String(lane)
        }
        _ => Value::String(value.into()),
    };
    if !v.is_null() && !valid(s, &v) {
        return Err(format!("switch {name}: {value} is not allowed"));
    }
    let _turn = turn(state)?;
    let mut raw = match read_file(state) {
        Ok(m) => m,
        // the line a read gives, so the refusal says whether the good copy is in use
        Err(p) => {
            let line = Switches::load(state).problems.into_iter().next().unwrap_or(p);
            return Err(format!("{line}; nothing was set (`enigma-mcp switch --restore` puts back the last good copy)"));
        }
    };
    if v.is_null() {
        raw.remove(name);
    } else {
        raw.insert(name.into(), v);
    }
    if name == "mode" {
        raw.retain(|k, _| !RETIRED.contains(&k.as_str()));
    }
    let text = crate::json::indented(&Value::Object(raw)) + "\n";
    put(state, FILE, text.as_bytes()).map_err(|e| format!("{}: {e}", state.join(FILE).display()))?;
    // the set stands without its copy: the file is the owner's choice, the copy only a net under it
    if let Err(e) = put(state, GOOD, text.as_bytes()) {
        eprintln!("enigma-mcp switch: {}: {e}; the switch is set, the last good copy was not written", state.join(GOOD).display());
    }
    Ok(())
}

/// What `restore` found (22 §1).
#[derive(Debug, PartialEq)]
pub enum Restore {
    Restored,
    NotDamaged,
    NoGoodCopy,
}

impl Restore {
    /// The one line `enigma-mcp switch --restore` prints; the night reads it (17 §3.2).
    pub fn line(&self) -> &'static str {
        match self {
            Restore::Restored => "switches.json was damaged; the last good copy was put back",
            Restore::NotDamaged => "switches.json is not damaged; nothing was changed",
            Restore::NoGoodCopy => "switches.json is damaged and there is no good copy to put back; the defaults are in use",
        }
    }
}

/// The line `enigma-mcp switch --restore` prints when `restore` fails; the night reads it too (17 §3.2).
/// Every failure of `restore` leaves a damaged file that is read from its copy.
pub const NOT_PUT_BACK: &str = "switches.json is damaged and could not be put back; the last good copy is in use";

/// restore(state) (22 §1): a damaged file is kept beside itself, then the good copy takes its place.
pub fn restore(state: &Path) -> std::result::Result<Restore, String> {
    if read_file(state).is_ok() {
        return Ok(Restore::NotDamaged);
    }
    let _turn = turn(state)?;
    // another command may have repaired it while this one waited
    if read_file(state).is_ok() {
        return Ok(Restore::NotDamaged);
    }
    let Some((mut good, mut keys)) = good_copy(state) else {
        return Ok(Restore::NoGoodCopy);
    };
    // the damaged file may have held the owner's no: a copy under which notes would be sent comes back with the no
    // (under lite that is also a copy that names no lane), and the lane is his to record again
    let sw = Switches::of(&keys);
    let held = !sw.no_cloud() && (sw.lane().is_some() || sw.lite());
    if held {
        keys.insert("extractor_lane".into(), NO_CLOUD.into());
        good = (crate::json::indented(&Value::Object(keys)) + "\n").into_bytes();
    }
    let file = state.join(FILE);
    // read before anything is written: what cannot be kept is never replaced
    let damaged = std::fs::read(&file).map_err(|e| format!("{}: {e}; it cannot be kept, so nothing was changed", file.display()))?;
    // shortcut: two restores in one second share a name and the later copy wins, upgrade if restores ever run in a loop
    let kept = format!("switches.damaged-{}.json", crate::text::now().strftime("%Y%m%d-%H%M%S"));
    put(state, &kept, &damaged).and_then(|_| put(state, FILE, &good)).map_err(|e| format!("{}: {e}", file.display()))?;
    if held {
        eprintln!("enigma-mcp switch: extractor_lane is none now: the damaged file may have said so, and no note is sent until you set it again (enigma-mcp switch extractor_lane claude, codex or both)");
    }
    Ok(Restore::Restored)
}

// ---------------------------------------------------------------- this call

static CALL: std::sync::RwLock<Vec<&'static str>> = std::sync::RwLock::new(Vec::new());

/// Reads the switch file once for a tool call or a command, for the code that has no state folder at hand.
pub fn refresh_call(state: &Path) {
    let sw = Switches::load(state);
    let on: Vec<&'static str> = KEYS.iter().filter(|(k, s)| matches!(s, Shape::Mode(_)) && sw.on(k)).map(|(k, _)| *k).collect();
    *CALL.write().unwrap_or_else(|e| e.into_inner()) = on;
}

/// Was this part on when the call began?
pub fn call_on(name: &str) -> bool {
    CALL.read().unwrap_or_else(|e| e.into_inner()).contains(&name)
}
