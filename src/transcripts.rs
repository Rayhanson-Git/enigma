//! Transcript notes (36): what was said in a conversation's voice clips, kept as one note beside the chat.

pub const FOLDER: &str = "Claude/Transcripts/";
const SUFFIX: &str = " (transcript).md";

/// chat_of(path) (36 §1.1): the chat a transcript note belongs to; nothing for any other path.
pub fn chat_of(path: &str) -> Option<String> {
    let chat = path.strip_prefix(FOLDER)?.strip_suffix(SUFFIX)?;
    (!chat.is_empty()).then(|| format!("{chat}.md"))
}

/// path_of(chat) (36 §1.1): the transcript note of a chat.
pub fn path_of(chat: &str) -> String {
    format!("{FOLDER}{}{SUFFIX}", chat.strip_suffix(".md").unwrap_or(chat))
}

/// A lane with every transcript standing as its conversation (36 §2.2): the conversation keeps the better place
/// and stands once; a transcript whose chat is no candidate is dropped.
pub fn folded(lane: Vec<String>, candidates: &std::collections::HashSet<&str>) -> Vec<String> {
    if !lane.iter().any(|path| path.starts_with(FOLDER)) {
        return lane;
    }
    let mut seen = std::collections::HashSet::new();
    lane.into_iter()
        .filter_map(|path| match chat_of(&path) {
            Some(chat) => candidates.contains(chat.as_str()).then_some(chat),
            None => Some(path),
        })
        .filter(|path| seen.insert(path.clone()))
        .collect()
}

// ------------------------------------------------------------------ the night step (36 §5)

use crate::error::{Error, Kind, Result};
use crate::speech::{self, Hear};
use crate::vault::Vault;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

/// What the step keeps in the state folder (36 §5.3).
pub const STATE: &str = "transcripts.json";
/// Version of the hearing rules; a change hears every clip again.
pub const RULES: &str = "2";

#[derive(Serialize, Deserialize, Clone)]
struct Clip {
    hash: String,
    seconds: u64,
    /// the empty text: the clip said nothing
    said: String,
}

#[derive(Serialize, Deserialize)]
struct Failed {
    hash: String,
    why: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Kept {
    rules: String,
    model: String,
    #[serde(default)]
    clips: BTreeMap<String, Clip>,
    #[serde(default)]
    failed: BTreeMap<String, Failed>,
}

impl Kept {
    /// What was kept under these rules and this model; nothing when either changed.
    fn load(state: &Path, model: &str) -> Result<Kept> {
        let file = state.join(STATE);
        let fresh = || Kept { rules: RULES.into(), model: model.into(), ..Default::default() };
        match std::fs::read(&file) {
            Ok(bytes) => {
                let kept: Kept = serde_json::from_slice(&bytes).map_err(|e| Error::new(Kind::InvalidData, format!("{STATE} cannot be read (line {}, column {}); nothing is changed and the file is left as it is", e.line(), e.column())))?;
                Ok(if kept.rules == RULES && kept.model == model { kept } else { fresh() })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(fresh()),
            Err(e) => Err(Error::io(&e, &file)),
        }
    }

    fn save(&self, state: &Path) -> Result<()> {
        let file = state.join(STATE);
        // it holds everything that was said: the owner's alone
        crate::vault::replace_file(&file, crate::json::indented(self).as_bytes()).and_then(|_| crate::config::owner_only(&file, 0o600)).map_err(|e| Error::io(&e, &file))
    }
}

pub struct Options<'a> {
    pub deadline: SystemTime,
    /// Is the machine's memory pressure critical (20 §4)?
    pub critical: &'a dyn Fn() -> bool,
    /// The converter for sound Enigma does not read itself (36 §4.1).
    pub tools: crate::media::Tools,
    /// What names the model in the kept file: another model hears every clip again.
    pub model: &'a str,
    /// Is a word that was spelled out written as one word in the notes (36 §6)?
    pub spelled: bool,
}

/// What a run did, in counts (36 §5.7).
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub heard: usize,
    pub silent: usize,
    pub left: usize,
    pub failed: BTreeMap<String, usize>,
    pub waiting: usize,
    pub no_chat: usize,
    pub unplaced: usize,
    pub written: usize,
    /// The spelled-out words written as one in the notes this run wrote (36 §6).
    pub spelled: usize,
    pub orphans: usize,
    pub stopped: Option<String>,
}

impl Report {
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!("transcripts: {} heard ({} silent), {} left", self.heard, self.silent, self.left)];
        out.extend(self.failed.iter().map(|(why, n)| format!("transcripts: not read: {n} {why}")));
        let counted = [(self.waiting, "waiting in iCloud"), (self.no_chat, "in no conversation"), (self.unplaced, "outside a numbered turn"), (self.written, "note(s) written"), (self.spelled, "spelled word(s) written as one"), (self.orphans, "note(s) whose conversation is gone")];
        out.extend(counted.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("transcripts: {n} {what}")));
        out.extend(self.stopped.iter().map(|why| format!("transcripts: stopped: {why}")));
        out
    }
}

/// Loads the model at the first window that needs it.
pub type Loader<'a> = &'a mut dyn FnMut() -> std::result::Result<Box<dyn Hear>, String>;

fn stop(o: &Options) -> Option<&'static str> {
    if SystemTime::now() >= o.deadline {
        Some("the deadline has passed")
    } else if (o.critical)() {
        Some("memory pressure is critical")
    } else {
        None
    }
}

enum Outcome {
    Said(u64, String),
    /// cut off between two windows: nothing of the clip is kept
    Cut(&'static str),
    Failed(&'static str),
    NoModel(String),
}

/// One clip heard window by window (36 §4.1 to §4.3).
fn hear(bytes: &[u8], file: &Path, model: &mut Option<Box<dyn Hear>>, load: &mut dyn FnMut() -> std::result::Result<Box<dyn Hear>, String>, o: &Options) -> Outcome {
    let pcm = match crate::media::pcm_wav(bytes) {
        // a rate below the telephone's is no recording of speech, and would be stretched without bound
        Some((rate, channels, samples)) if rate >= 8_000 => speech::mono16k(&samples, rate, channels),
        _ => match crate::media::convert(file, &o.tools) {
            Ok(samples) => speech::mono16k(&samples, 16_000, 1),
            Err(_) => return Outcome::Failed("unreadable"),
        },
    };
    if pcm.is_empty() {
        return Outcome::Failed("no sound");
    }
    let mut words: Vec<String> = vec![];
    // shortcut: the whole clip is in memory, one window at a time is heard; read it in pieces when hour-long recordings arrive
    for window in pcm.chunks(speech::WINDOW) {
        if let Some(why) = stop(o) {
            return Outcome::Cut(why);
        }
        if speech::quiet(window) {
            continue;
        }
        if model.is_none() {
            match load() {
                Ok(loaded) => *model = Some(loaded),
                Err(why) => return Outcome::NoModel(why),
            }
        }
        match model.as_mut().expect("loaded above").hear(window) {
            // one line whatever the model wrote: a heard text is never a heading of the note
            Ok(text) => words.extend(Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty())),
            Err(_) => return Outcome::Failed("hearing failed"),
        }
    }
    Outcome::Said(((pcm.len() as f64 / 16_000.0).round() as u64).max(1), words.join(" "))
}

/// spelled(said) (36 §6): the line with every spelled-out word written as one, and how many were.
pub fn spelled(said: &str) -> (String, usize) {
    // shortcut: A to Z only, widen when a clip in another script shows a spelled word
    static RUN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"\b[A-Z](?:-[A-Z]){2,}\b").expect("a fixed pattern"));
    // what a pause left of a spelling: single capitals with a hyphen left hanging, two with a hyphen, or one that is no word
    let left_over = |piece: &str| {
        let core = piece.trim_matches(|c: char| !(c.is_alphanumeric() || c == '-'));
        let letters = core.split('-').filter(|part| !part.is_empty()).count();
        let capitals = letters >= 1 && core.split('-').all(|part| part.is_empty() || (part.len() == 1 && part.as_bytes()[0].is_ascii_uppercase()));
        let hanging = core.starts_with('-') || core.ends_with('-');
        capitals && (hanging || (letters == 2 && core.contains('-')) || (letters == 1 && !matches!(core, "I" | "A")))
    };
    let pieces: Vec<&str> = said.split(' ').collect();
    let mut joined = 0;
    let written: Vec<String> = pieces
        .iter()
        .enumerate()
        .map(|(at, piece)| {
            // a spelling that was cut is left whole: half a word joined is worse than what was heard
            // the left-over may stand in the run's own piece, parted from the run by a dash or dots
            let beside = RUN.split(piece).flat_map(|rest| rest.split(|c: char| !(c.is_alphanumeric() || c == '-'))).any(left_over);
            if beside || (at > 0 && left_over(pieces[at - 1])) || pieces.get(at + 1).is_some_and(|next| left_over(next)) {
                return piece.to_string();
            }
            RUN.replace_all(piece, |found: &regex::Captures| {
                let run = found.get(0).expect("the whole match");
                let letters: Vec<u8> = run.as_str().bytes().filter(u8::is_ascii_uppercase).collect();
                let touched = piece[..run.start()].ends_with('-') || piece[run.end()..].starts_with('-');
                let stutter = letters.iter().all(|letter| *letter == letters[0]);
                let alphabet = letters.windows(2).all(|pair| pair[1] == pair[0] + 1);
                if touched || stutter || alphabet {
                    return run.as_str().to_string();
                }
                joined += 1;
                String::from_utf8_lossy(&letters).into_owned()
            })
            .into_owned()
        })
        .collect();
    (written.join(" "), joined)
}

/// Turn → the clips of that turn, in the chat's order.
type Turns<'a> = BTreeMap<usize, Vec<(&'a str, &'a Clip)>>;

/// The transcript note of a chat (36 §1.3) from its kept clips, each with its byte place in the chat, and how many
/// spelled-out words were written as one in it (36 §6; none unless `spell`).
fn note(chat: &str, text: &str, clips: &[(usize, &str, &Clip)], spell: bool) -> (String, usize) {
    let heads = crate::passages::turn_heads(text);
    // exchange (its first turn) → turn → the clips of that turn, all in the chat's order
    let mut exchanges: BTreeMap<usize, Turns> = BTreeMap::new();
    for (at, file, clip) in clips {
        let Some(turn) = heads.iter().rposition(|head| head.0 <= *at) else { continue };
        let opens = heads[..=turn].iter().rposition(|head| head.2 == "User").unwrap_or(0);
        exchanges.entry(opens).or_default().entry(turn).or_default().push((file, clip));
    }
    let own = path_of(chat);
    let mut joined = 0;
    let mut blocks: Vec<String> = vec![];
    for (opens, turns) in exchanges {
        if !turns.contains_key(&opens) {
            let (_, n, role, date) = heads[opens];
            blocks.push(format!("### {n}. {role} - {date}\n"));
        }
        for (turn, clips) in turns {
            let (_, n, role, date) = heads[turn];
            let named: Vec<String> = clips.iter().map(|(file, clip)| format!("[clip]({}), {} s", crate::attachments::percent_encode(&crate::attachments::relative(&own, file)), clip.seconds)).collect();
            let heard: Vec<String> = clips
                .iter()
                .map(|(_, clip)| {
                    let said = if spell {
                        let (said, n) = spelled(&clip.said);
                        joined += n;
                        said
                    } else {
                        clip.said.clone()
                    };
                    match said.as_str() {
                        "" => format!("(silence, {} s)", clip.seconds),
                        // what was heard is one line of the body, never a heading: a leading # is written as text
                        said if said.starts_with('#') => format!("\\{said}"),
                        _ => said,
                    }
                })
                .collect();
            blocks.push(format!("### {n}. {role} ({}) - {date}\n\n{}\n", named.join("; "), heard.join("\n\n")));
        }
    }
    (format!("---\ntype: transcript\n---\n\n{}", blocks.join("\n")), joined)
}

/// run(vault, state, load, options) (36 §5): hears the clips that have no transcript yet and writes the notes.
pub fn run(v: &Vault, state: &Path, load: Loader, o: &Options) -> Result<Report> {
    let mut kept = Kept::load(state, o.model)?;
    let mut rep = Report::default();
    let notes = crate::search::walk(v, None)?;
    let chats: Vec<(String, String)> = notes
        .iter()
        .filter_map(|(abs, rel)| Some((rel.clone(), crate::vault::read_lenient(abs).ok()?)))
        .filter(|(rel, text)| crate::passages::kind(rel, Some(text)) == crate::passages::Kind::Chat)
        .collect();
    rep.orphans = notes.iter().filter_map(|(_, rel)| chat_of(rel)).filter(|chat| !chats.iter().any(|(rel, _)| rel == chat)).count();
    let audio: HashSet<String> =
        crate::search::walk_files(v, None, false)?.into_iter().map(|(_, rel)| rel).filter(|rel| crate::media::media_type(rel) == Some(crate::media::Type::Audio)).collect();
    let places = crate::media_map::places(&chats, &audio);
    rep.no_chat = audio.len() - places.len();
    // 36 §5.2: a clip is written under its exchange's own number, so only a plain anchor can hold one
    let plain = |anchor: &str| anchor.strip_prefix('t').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let mut placed: Vec<(&str, usize, &str)> = places.iter().filter(|(_, ((_, anchor), _))| plain(anchor)).map(|(file, ((chat, _), at))| (chat.as_str(), *at, file.as_str())).collect();
    rep.unplaced = places.len() - placed.len();
    placed.sort();
    let (mut model, mut dirty): (Option<Box<dyn Hear>>, bool) = (None, false);
    for (_, _, file) in &placed {
        let abs = v.root.join(file);
        if crate::guards::dataless(&abs) {
            rep.waiting += 1; // what it said before stays kept
            continue;
        }
        let Ok(bytes) = std::fs::read(&abs) else {
            *rep.failed.entry("unreadable".into()).or_default() += 1;
            continue;
        };
        let hash = crate::store::sha256_hex(&bytes);
        if kept.clips.get(*file).is_some_and(|clip| clip.hash == hash) {
            continue;
        }
        // other bytes than those that were heard: their words are no longer this clip's
        dirty |= kept.clips.remove(*file).is_some();
        // the same bytes under another path (a clip that was moved, or a copy) were heard already
        if let Some(heard) = kept.clips.values().find(|clip| clip.hash == hash).cloned() {
            kept.clips.insert(file.to_string(), heard);
            dirty = true;
            continue;
        }
        if let Some(failed) = kept.failed.get(*file).filter(|failed| failed.hash == hash) {
            *rep.failed.entry(failed.why.clone()).or_default() += 1;
            continue;
        }
        if rep.stopped.is_none() {
            rep.stopped = stop(o).map(String::from);
        }
        if rep.stopped.is_some() {
            rep.left += 1;
            continue;
        }
        match hear(&bytes, &abs, &mut model, load, o) {
            Outcome::Said(seconds, said) => {
                rep.heard += 1;
                rep.silent += usize::from(said.is_empty());
                kept.failed.remove(*file);
                kept.clips.insert(file.to_string(), Clip { hash, seconds, said });
                kept.save(state)?;
                dirty = false;
            }
            Outcome::Failed(why) => {
                *rep.failed.entry(why.into()).or_default() += 1;
                // what a converter could not read is tried again: one may be installed by then
                if why != "unreadable" {
                    kept.failed.insert(file.to_string(), Failed { hash, why: why.into() });
                    kept.save(state)?;
                    dirty = false;
                }
            }
            Outcome::Cut(why) => {
                rep.stopped = Some(why.into());
                rep.left += 1;
            }
            Outcome::NoModel(why) => {
                rep.stopped = Some(format!("the speech model cannot be loaded: {why}"));
                rep.left += 1;
            }
        }
    }
    if dirty {
        kept.save(state)?;
    }
    // 36 §5.5: the notes, from what is kept; written only when their bytes differ
    for (chat, text) in &chats {
        let clips: Vec<(usize, &str, &Clip)> = placed.iter().filter(|(of, _, _)| of == chat).filter_map(|(_, at, file)| Some((*at, *file, kept.clips.get(*file)?))).collect();
        if clips.is_empty() {
            continue;
        }
        let (path, (new, joined)) = (path_of(chat), note(chat, text, &clips, o.spelled));
        if std::fs::read_to_string(v.root.join(&path)).ok().as_deref() != Some(new.as_str()) {
            v.write(&path, &new, true, false)?;
            rep.written += 1;
            rep.spelled += joined;
        }
    }
    Ok(rep)
}
