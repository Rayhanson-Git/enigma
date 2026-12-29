//! The words of a clear picture (27 §7.5): the exact text that a clear verdict judged, kept by the hash of the
//! picture's bytes for its conversation's transcript note. No word of a held picture is ever in it.
use crate::gate::{self, Reason, Verdict};
use crate::look::{self, Looks};
use crate::switches::Switches;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The kept words, in the state folder and not in `gate/`.
pub const FILE: &str = "picture_words.json";
pub const SWITCH: &str = "picture_notes";

/// The kept file: the stamp of the record its verdicts are in, and the judged text of each clear hash.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub stamp: String,
    pub words: BTreeMap<String, String>,
}

/// No word of a picture is printed: the stamp, and each hash with the length of its text.
impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let lengths: BTreeMap<&String, usize> = self.words.iter().map(|(hash, text)| (hash, text.len())).collect();
        f.debug_struct("Kept").field("stamp", &self.stamp).field("words", &lengths).finish()
    }
}

impl Kept {
    /// What a kept file's text holds, or None for a text that is no such file.
    pub fn read(text: &str) -> Option<Kept> {
        let kept: Kept = serde_json::from_str(text).ok()?;
        kept.words.keys().all(|hash| gate::is_hash(hash)).then_some(kept)
    }

    pub fn text(&self) -> String {
        crate::json::indented(self)
    }
}

/// Words are kept and shown only with all three on: the stage runs with `captions`, and it reads with `ocr`.
/// Never under `lite`, where no stage runs to judge them again.
pub fn on(switches: &Switches) -> bool {
    switches.mode("mode") != "lite" && ["captions", "ocr", SWITCH].iter().all(|name| switches.on(name))
}

/// Is there a kept file, or what a write that did not finish left beside it? Then words may stand in a note.
pub fn kept_any(state: &Path) -> bool {
    let file = state.join(FILE);
    file.exists() || file.with_extension("tmp").exists()
}

/// Switched off, nothing is kept (27 §7.5): removes the kept file and what a write that did not finish left
/// beside it. True when there was something to remove.
pub fn forget(state: &Path) -> bool {
    let file = state.join(FILE);
    // both are tried, whatever the first gives
    let removed = [std::fs::remove_file(file.with_extension("tmp")).is_ok(), std::fs::remove_file(&file).is_ok()];
    removed.contains(&true)
}

/// The kept file, or None for one that is missing or cannot be read.
pub fn load(state: &Path) -> Option<Kept> {
    Kept::read(&std::fs::read_to_string(state.join(FILE)).ok()?)
}

/// Writes the kept file whole and owner-only.
pub fn keep(state: &Path, kept: &Kept) -> std::io::Result<()> {
    gate::write_whole(&state.join(FILE), kept.text().as_bytes())
}

/// Which kept words stand (27 §7.5), given the record's text, the held list and the owner's answers (None: could
/// not be read): those of a hash that the record of the kept stamp gives `clear`, that nothing holds for good and
/// that the owner did not keep back.
pub fn standing(kept: &Kept, record: &str, held: Option<&BTreeMap<String, Reason>>, answers: Option<&Looks>) -> BTreeMap<String, String> {
    let (Some(held), Some(answers)) = (held, answers) else {
        return BTreeMap::new();
    };
    // words judged by other rules than this program's do not stand, whatever the record's stamp
    if !kept.stamp.starts_with(&format!("{}|", gate::rules())) {
        return BTreeMap::new();
    }
    let (verdicts, found) = (gate::verdicts_in(record, &kept.stamp), gate::found_in(record));
    let stands = |hash: &String| verdicts.get(hash) == Some(&Verdict::Clear) && !held.contains_key(hash) && !found.contains_key(hash) && answers.answer(hash) != Some(false);
    kept.words.iter().filter(|(hash, _)| stands(hash)).map(|(hash, text)| (hash.clone(), text.clone())).collect()
}

/// The one answer for whatever writes a picture's words anywhere (27 §7.5). It hashes no picture: the writer
/// checks that the file at a path has the hash now.
pub fn current(state: &Path, switches: &Switches) -> BTreeMap<String, String> {
    match load(state).filter(|_| on(switches)) {
        Some(kept) => standing(&kept, &gate::record_text(state), gate::held(state).as_ref(), look::looks(state).as_ref()),
        None => BTreeMap::new(),
    }
}
