//! The switch file (22 §1): every part of release V2 is off until `switches.json` turns it on.
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub const FILE: &str = "switches.json";

enum Shape {
    Mode(&'static [&'static str]),
    List,
    Path,
}

const ON_OFF: &[&str] = &["off", "on"];
/// A housekeeping job on the Google model (34 §1, §7): off, or propose and on in the new space.
const HOUSEKEEPING: &[&str] = &["off", "propose", "on"];

/// Every key, in the order of 22 §1; the first value of a mode is its default.
const KEYS: [(&str, Shape); 68] = [
    ("search_lane", Shape::Mode(&["off", "shadow", "on"])),
    ("query_server", Shape::Mode(ON_OFF)),
    ("pulse", Shape::Mode(ON_OFF)),
    ("personal", Shape::Mode(ON_OFF)),
    ("personal_entrypoints", Shape::List),
    ("personal_require", Shape::List),
    ("personal_deny", Shape::List),
    ("personal_deny_ancestors", Shape::List),
    ("seal", Shape::Mode(ON_OFF)),
    ("guards", Shape::Mode(ON_OFF)),
    ("drawers", Shape::Mode(ON_OFF)),
    ("delegation", Shape::Mode(ON_OFF)),
    ("codex", Shape::Mode(ON_OFF)),
    ("canary", Shape::Mode(ON_OFF)),
    ("eg2_server", Shape::Path),
    ("eg2_model", Shape::Path),
    ("eg2_model_sha256", Shape::Path),
    ("claude_bin", Shape::Path),
    ("codex_bin", Shape::Path),
    ("codex_home", Shape::Path),
    ("call_timeout", Shape::Path),
    ("extractor_lane", Shape::Path),
    ("daily_calls", Shape::Path),
    ("codex_week_calls", Shape::Path),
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
    ("profile_refresh", Shape::Mode(ON_OFF)),
    ("second_rating", Shape::Mode(ON_OFF)),
    ("timebound_sections", Shape::List),
    ("onboard_personal", Shape::Mode(ON_OFF)),
    ("onboard_agents", Shape::List),
    ("repo_briefs", Shape::Mode(ON_OFF)),
    ("repos", Shape::List),
    ("router", Shape::Mode(&["off", "shadow", "on", "all"])),
    ("code_memory", Shape::Mode(ON_OFF)),
    ("facts", Shape::Mode(ON_OFF)),
    ("similar_on_write", Shape::Mode(ON_OFF)),
    ("focus_edits", Shape::Mode(ON_OFF)),
    ("self_test", Shape::Mode(ON_OFF)),
    ("night_home", Shape::Path),
    ("night_bin", Shape::Path),
    ("search_cache", Shape::Mode(ON_OFF)),
    ("documents", Shape::Mode(ON_OFF)),
    ("picture_text", Shape::Mode(ON_OFF)),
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
    ("note_lane", Shape::Mode(ON_OFF)),
];

fn shape(name: &str) -> Option<&'static Shape> {
    KEYS.iter().find(|(k, _)| *k == name).map(|(_, s)| s)
}

fn valid(s: &Shape, v: &Value) -> bool {
    match s {
        Shape::Mode(values) => v.as_str().is_some_and(|x| values.contains(&x)),
        Shape::List => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
        Shape::Path => v.as_str().is_some_and(|x| !x.is_empty()),
    }
}

/// The effective switches of one read. Never fails: a bad file means defaults plus a problem line.
#[derive(Debug, Default)]
pub struct Switches {
    values: Map<String, Value>,
    pub problems: Vec<String>,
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
        Ok(_) => Err(format!("{}: not a JSON object; every part is off", file.display())),
        Err(e) => Err(format!("{}: {e}; every part is off", file.display())),
    }
}

impl Switches {
    /// load(state) (22 §1): read now, nothing cached.
    pub fn load(state: &Path) -> Switches {
        let raw = match read_file(state) {
            Ok(m) => m,
            Err(p) => return Switches { values: Map::new(), problems: vec![p] },
        };
        let mut out = Switches::default();
        for (name, s) in &KEYS {
            match raw.get(*name) {
                None => {}
                Some(v) if valid(s, v) => {
                    out.values.insert((*name).into(), v.clone());
                }
                Some(v) => out.problems.push(format!("switch {name}: {v} is not allowed; it stays at its default")),
            }
        }
        out
    }

    /// A mode key's value; its default when unset.
    pub fn mode(&self, name: &str) -> &str {
        match (self.values.get(name).and_then(Value::as_str), shape(name)) {
            (Some(v), _) => v,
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

    pub fn path(&self, name: &str) -> Option<PathBuf> {
        self.values.get(name).and_then(Value::as_str).map(PathBuf::from)
    }

    /// The effective switches as one object (22 §1, `enigma-mcp switch`).
    pub fn report(&self) -> Value {
        let mut m = Map::new();
        for (name, s) in &KEYS {
            let v = match s {
                Shape::Mode(_) => Value::String(self.mode(name).into()),
                Shape::List => Value::from(self.list(name)),
                Shape::Path => self.path(name).map_or(Value::Null, |p| Value::String(p.to_string_lossy().into_owned())),
            };
            m.insert((*name).into(), v);
        }
        m.insert("problems".into(), Value::from(self.problems.clone()));
        Value::Object(m)
    }
}

/// set(state, name, value) (22 §1): checks, then writes the file with every other key as it was.
pub fn set(state: &Path, name: &str, value: &str) -> std::result::Result<(), String> {
    let s = shape(name).ok_or_else(|| format!("unknown switch {name}"))?;
    let v = match s {
        Shape::List => Value::from(value.split(',').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>()),
        Shape::Path if value == "unset" => Value::Null,
        _ => Value::String(value.into()),
    };
    if !v.is_null() && !valid(s, &v) {
        return Err(format!("switch {name}: {value} is not allowed"));
    }
    let mut raw = read_file(state)?;
    if v.is_null() {
        raw.remove(name);
    } else {
        raw.insert(name.into(), v);
    }
    let file = state.join(FILE);
    let tmp = state.join(format!("{FILE}.{}.tmp", std::process::id()));
    let res = std::fs::write(&tmp, crate::json::indented(&Value::Object(raw)) + "\n")
        .and_then(|_| crate::config::owner_only(&tmp, 0o600))
        .and_then(|_| std::fs::rename(&tmp, &file));
    res.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", file.display())
    })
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
