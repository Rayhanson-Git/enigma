//! Transcript notes (36): what was said in a conversation's voice clips, kept as one note beside the chat.

pub const FOLDER: &str = "Claude/Transcripts/";
const MARK: &str = " (transcript)";

/// A note's path and its ending, which on Windows may be `.MD`.
fn ending(path: &str) -> Option<(&str, &str)> {
    crate::vault::is_md(path).then(|| path.split_at(path.len() - 3))
}

/// The chat of a transcript note's path, without its ending, and that ending.
fn parts(path: &str) -> Option<(&str, &str)> {
    let (note, end) = ending(path.strip_prefix(FOLDER)?)?;
    Some((note.strip_suffix(MARK)?, end)).filter(|(chat, _)| !chat.is_empty())
}

/// chat_of(path) (36 §1.1): the chat a transcript note belongs to; nothing for any other path.
pub fn chat_of(path: &str) -> Option<String> {
    parts(path).map(|(chat, end)| format!("{chat}{end}"))
}

/// Is this the path of a transcript note (36 §1.1)? chat_of without making the chat's path.
pub fn is_note(path: &str) -> bool {
    parts(path).is_some()
}

/// path_of(chat) (36 §1.1): the transcript note of a chat.
pub fn path_of(chat: &str) -> String {
    let (chat, end) = ending(chat).unwrap_or((chat, ".md"));
    format!("{FOLDER}{chat}{MARK}{end}")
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
use crate::picture_notes::{self, Item, Turn};
use crate::speech::{self, Hear};
use crate::switches::Switches;
use crate::vault::Vault;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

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
    /// What the pass over the notes did with the pictures (36 §8.5).
    pub pictures: Passed,
}

/// The lock of whoever writes the notes: the transcribe step for its whole run, the stages for their pass (36 §8.5).
pub const LOCK: &str = "transcripts.lock";

/// What a note's pictures came to (36 §8.5): linked, with at least one line of words, with fewer lines than the text has.
#[derive(Debug, Default, PartialEq, Clone, Copy)]
pub struct Pictures {
    pub linked: usize,
    pub worded: usize,
    pub cut: usize,
}

/// What a pass over the notes did, in counts (36 §8.5).
#[derive(Debug, Default, PartialEq, Clone)]
pub struct Passed {
    pub written: usize,
    /// The spelled-out words written as one in the notes this pass wrote (36 §6).
    pub spelled: usize,
    /// The pictures of the notes that stand as this pass renders them.
    pub pictures: Pictures,
    /// Notes whose pictures were taken out.
    pub taken_out: usize,
    /// Notes that name a clip the kept hearings do not hold: they get their pictures when the clips are heard again.
    pub waiting: usize,
    /// Notes that are not in the shape this program writes: left as they are.
    pub odd: usize,
    pub unwritten: usize,
}

impl Passed {
    /// The pass's lines (36 §8.5): counts only. `written` is said by the stages; the transcribe step counts the
    /// notes in its own line.
    pub fn lines(&self, written: bool) -> Vec<String> {
        let Pictures { linked, worded, cut } = self.pictures;
        let mut out = vec![];
        if linked > 0 {
            out.push(format!("picture notes: {linked} picture(s) linked, {worded} with words, {cut} cut short"));
        }
        let counted = [
            (if written { self.written } else { 0 }, format!("{} note(s) written", self.written)),
            (self.taken_out, format!("the pictures were taken out of {} note(s)", self.taken_out)),
            (self.waiting, format!("{} note(s) get their pictures when their clips are heard again", self.waiting)),
            (self.odd, format!("{} note(s) left as they are: not in the shape this program writes", self.odd)),
            (self.unwritten, format!("{} note(s) could not be written", self.unwritten)),
        ];
        out.extend(counted.into_iter().filter(|(n, _)| *n > 0).map(|(_, what)| format!("picture notes: {what}")));
        out
    }
}

impl Report {
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!("transcripts: {} heard ({} silent), {} left", self.heard, self.silent, self.left)];
        out.extend(self.failed.iter().map(|(why, n)| format!("transcripts: not read: {n} {why}")));
        let counted = [(self.waiting, "waiting in iCloud"), (self.no_chat, "in no conversation"), (self.unplaced, "outside a numbered turn"), (self.written, "note(s) written"), (self.spelled, "spelled word(s) written as one"), (self.orphans, "note(s) whose conversation is gone")];
        out.extend(counted.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("transcripts: {n} {what}")));
        out.extend(self.stopped.iter().map(|why| format!("transcripts: stopped: {why}")));
        out.extend(self.pictures.lines(false));
        out
    }
}

/// Loads the model at the first window that needs it.
pub type Loader<'a> = &'a mut dyn FnMut() -> std::result::Result<Box<dyn Hear>, String>;

/// `longest`: the longest window heard in this run; one more like it must still end before the deadline (36 §5 step 4).
fn stop(o: &Options, longest: Duration) -> Option<&'static str> {
    if SystemTime::now() + longest >= o.deadline {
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
fn hear(bytes: &[u8], file: &Path, model: &mut Option<Box<dyn Hear>>, load: &mut dyn FnMut() -> std::result::Result<Box<dyn Hear>, String>, o: &Options, longest: &mut Duration) -> Outcome {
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
        if let Some(why) = stop(o, *longest) {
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
        let began = Instant::now();
        let heard = model.as_mut().expect("loaded above").hear(window);
        *longest = began.elapsed().max(*longest);
        match heard {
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

/// A picture of a chat for its note (36 §8.1): its byte place in the chat, its file, and the words that stand for it.
type Shown<'a> = (usize, &'a str, Option<&'a str>);

/// The transcript note of a chat (36 §1.3, §8.2) from its kept clips and its pictures, each with its byte place in
/// the chat; how many spelled-out words were written as one in it (36 §6; none unless `spell`); and what its
/// pictures came to.
fn note(chat: &str, text: &str, clips: &[(usize, &str, &Clip)], pictures: &[Shown], spell: bool) -> (String, usize, Pictures) {
    enum Named<'a> {
        Clip(&'a Clip),
        Picture(Option<&'a str>),
    }
    let heads = crate::passages::turn_heads(text);
    let own = path_of(chat);
    let link = |file: &str| crate::attachments::percent_encode(&crate::attachments::relative(&own, file));
    let (mut joined, mut counts, mut room) = (0, Pictures::default(), picture_notes::NOTE_CHARS);
    // every clip and every picture in the chat's order, which is the note's
    let mut named: Vec<(usize, &str, Named)> = clips.iter().map(|(at, file, clip)| (*at, *file, Named::Clip(clip))).collect();
    named.extend(pictures.iter().map(|(at, file, words)| (*at, *file, Named::Picture(*words))));
    named.sort_by_key(|(at, file, _)| (*at, *file));
    // exchange (its first turn) → turn → what the turn names
    let mut exchanges: BTreeMap<usize, BTreeMap<usize, Vec<Item>>> = BTreeMap::new();
    for (at, file, what) in named {
        let Some(turn) = heads.iter().rposition(|head| head.0 <= at) else { continue };
        let opens = heads[..=turn].iter().rposition(|head| head.2 == "User").unwrap_or(0);
        let item = match what {
            Named::Clip(clip) => {
                let said = if spell {
                    let (said, n) = spelled(&clip.said);
                    joined += n;
                    said
                } else {
                    clip.said.clone()
                };
                let said = match said.as_str() {
                    "" => format!("(silence, {} s)", clip.seconds),
                    // what was heard is one line of the body, never a heading: a leading # is written as text
                    said if said.starts_with('#') => format!("\\{said}"),
                    _ => said,
                };
                Item::Clip { name: format!("[clip]({}), {} s", link(file), clip.seconds), said }
            }
            Named::Picture(words) => {
                // 36 §8.3: whole lines within the picture's cap and within what the note has left
                let (lines, of, used) = words.map_or((vec![], 0, 0), |words| picture_notes::quoted(words, room.min(picture_notes::PICTURE_CHARS)));
                room -= used;
                counts = Pictures { linked: counts.linked + 1, worded: counts.worded + usize::from(!lines.is_empty()), cut: counts.cut + usize::from(lines.len() < of) };
                Item::Picture { link: link(file), lines, of }
            }
        };
        exchanges.entry(opens).or_default().entry(turn).or_default().push(item);
    }
    let mut turns: Vec<Turn> = vec![];
    for (opens, held) in exchanges {
        let turn = |at: usize, items: Vec<Item>| Turn { n: heads[at].1.to_string(), role: heads[at].2.to_string(), date: heads[at].3.to_string(), items };
        if !held.contains_key(&opens) {
            turns.push(turn(opens, vec![]));
        }
        turns.extend(held.into_iter().map(|(at, items)| turn(at, items)));
    }
    (picture_notes::text(&turns), joined, counts)
}

/// The vault's notes and, of them, its chats with their text (36 §5.1).
struct Survey {
    notes: Vec<(std::path::PathBuf, String)>,
    chats: Vec<(String, String)>,
}

/// Is `path` the walked note (abs, rel) in other letters, on a disk that takes both for one file?
fn same_note(v: &Vault, path: &str, abs: &Path, rel: &str) -> bool {
    // the real path is given in the letters of the disk, on Windows too, where a folder may tell letters apart
    let real = |p: &Path| p.canonicalize().ok();
    path.to_lowercase() == rel.to_lowercase() && real(abs).is_some_and(|abs| real(&v.root.join(path)) == Some(abs))
}

fn survey(v: &Vault) -> Result<Survey> {
    let notes = crate::search::walk(v, None)?;
    let chats = notes
        .iter()
        .filter_map(|(abs, rel)| Some((rel.clone(), crate::vault::read_lenient(abs).ok()?)))
        .filter(|(rel, text)| crate::passages::kind(rel, Some(text)) == crate::passages::Kind::Chat)
        .collect();
    Ok(Survey { notes, chats })
}

/// The vault's files of one media type.
fn files_of(v: &Vault, wanted: crate::media::Type) -> Result<HashSet<String>> {
    Ok(crate::search::walk_files(v, None, false)?.into_iter().map(|(_, rel)| rel).filter(|rel| crate::media::media_type(rel) == Some(wanted)).collect())
}

/// 36 §5.2: a clip or a picture is written under its exchange's own number, so only a plain anchor can hold one.
fn plain(anchor: &str) -> bool {
    anchor.strip_prefix('t').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The files that are placed in a numbered turn, as (chat, byte place, file) in the chats' order.
fn placed(places: &HashMap<String, crate::media_map::Place>) -> Vec<(&str, usize, &str)> {
    let mut placed: Vec<(&str, usize, &str)> = places.iter().filter(|(_, ((_, anchor), _))| plain(anchor)).map(|(file, ((chat, _), at))| (chat.as_str(), *at, file.as_str())).collect();
    placed.sort();
    placed
}

/// The clips that stand in a numbered turn, and what was heard in them.
struct Clips<'a> {
    placed: &'a [(&'a str, usize, &'a str)],
    kept: &'a Kept,
}

/// A note as it stands in the vault: its bytes, and its text with the line ends of 00 §3.1 and no byte-order mark.
struct Standing {
    bytes: Vec<u8>,
    text: String,
}

/// The note at a path for the pass (36 §8.5): nothing for no file, and an error for a file that is not on this
/// machine (it is not fetched), that cannot be read or whose bytes are no text. Such a note is no missing note: it
/// is never written over.
fn standing(abs: &Path) -> std::result::Result<Option<Standing>, ()> {
    if crate::guards::dataless(abs) {
        return Err(());
    }
    match std::fs::read(abs) {
        Ok(bytes) => {
            let text = std::str::from_utf8(&bytes).map_err(|_| ())?.replace("\r\n", "\n");
            Ok(Some(Standing { text: text.strip_prefix('\u{FEFF}').unwrap_or(&text).to_string(), bytes }))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// write_notes (36 §5.5, §8.5): the one pass that writes the notes, for the transcribe step (`hears`) and for the
/// stages. The transcribe step writes the note of each chat with a kept clip from what is kept, as it always did,
/// and now with the chat's pictures: it alone writes what was heard. The stages write the pictures of a note
/// whose heard part is, byte for byte, what the kept hearings give, and take the pictures out of every other.
fn write_notes(v: &Vault, state: &Path, sw: &Switches, survey: &Survey, clips: &Clips, hears: bool, spell: bool) -> Result<Passed> {
    let mut passed = Passed::default();
    // 36 §8.1: the pictures of the numbered turns, and the words that stand for each now (27 §7.5)
    let words = crate::picture_words::current(state, sw);
    let places = if crate::picture_words::on(sw) { crate::media_map::places(&survey.chats, &files_of(v, crate::media::Type::Image)?) } else { HashMap::new() };
    let pictured = placed(&places);
    // a picture's words are written only for the bytes they were read in; a file that is not downloaded is not
    // fetched for it. A picture is hashed only when its chat's note is worked out
    let read_in = |file: &str| words.get(&crate::gate::picture_hash(&v.resolve(file).ok()?).ok()?).map(String::as_str);
    let shown = |chat: &str| -> Vec<Shown> { pictured.iter().filter(|(of, _, _)| *of == chat).map(|(_, at, file)| (*at, *file, if words.is_empty() { None } else { read_in(file) })).collect() };
    let pictures_in = |chat: &str| pictured.iter().any(|(of, _, _)| *of == chat);
    // a note that cannot be read is counted where something hangs on it: words that may stand in it, or a picture
    // its chat has tonight
    let hangs = crate::picture_words::kept_any(state);
    let count = |passed: &mut Passed, counts: Pictures| {
        let Pictures { linked, worded, cut } = passed.pictures;
        passed.pictures = Pictures { linked: linked + counts.linked, worded: worded + counts.worded, cut: cut + counts.cut };
    };
    // the chats with no picture first: their notes are the transcribe step's own, and nothing of a picture is read
    // before they are written
    let mut chats: Vec<&(String, String)> = survey.chats.iter().collect();
    chats.sort_by_key(|(chat, _)| pictures_in(chat));
    let mut own: HashSet<String> = HashSet::new();
    for (chat, text) in chats {
        let path = path_of(chat);
        let kept: Vec<(usize, &str, &Clip)> = clips.placed.iter().filter(|(of, _, _)| of == chat).filter_map(|(_, at, file)| Some((*at, *file, clips.kept.clips.get(*file)?))).collect();
        own.insert(path.clone());
        if hears {
            // a chat with no kept clip is not the transcribe step's: its note, if it has one, is left to the stages
            if kept.is_empty() {
                continue;
            }
            let (new, joined, counts) = note(chat, text, &kept, &shown(chat), spell);
            let old = std::fs::read(v.root.join(&path)).ok();
            if old.as_deref() != Some(new.as_bytes()) {
                v.write(&path, &new, true, false)?;
                passed.written += 1;
                passed.spelled += joined;
                let named = old.is_some_and(|old| picture_notes::has_pictures(&String::from_utf8_lossy(&old)));
                passed.taken_out += usize::from(named && !picture_notes::has_pictures(&new));
            }
            count(&mut passed, counts);
            continue;
        }
        let Ok(old) = standing(&v.root.join(&path)) else {
            // it may name a picture, and it is not written over
            passed.unwritten += usize::from(hangs || pictures_in(chat));
            continue;
        };
        let names = old.as_ref().is_some_and(|old| picture_notes::has_pictures(&old.text));
        if !pictures_in(chat) && !names {
            continue;
        }
        // what the kept hearings give for the chat, and the note's heard part as it stands: no note holds nothing
        // that was heard, so it is written; a note that names a picture and is not in the shape is left whole
        let alone = note(chat, text, &kept, &[], spell).0;
        let Some(heard) = old.as_ref().map_or(Some(alone.clone()), |old| picture_notes::without_pictures(&old.text)) else {
            passed.odd += 1;
            continue;
        };
        if heard != alone {
            // not what the kept hearings give (another model, a clip heard again or gone, a kept file that cannot
            // be read, a note typed by hand): nothing that was heard is written anew. The pictures are taken out,
            // and the note gets them when the transcribe step has written it
            passed.waiting += usize::from(pictures_in(chat));
            if old.is_some_and(|old| old.text != heard) {
                match v.write(&path, &heard, true, false) {
                    Ok(_) => (passed.written, passed.taken_out) = (passed.written + 1, passed.taken_out + 1),
                    Err(_) => passed.unwritten += 1,
                }
            }
            continue;
        }
        let (new, _, counts) = note(chat, text, &kept, &shown(chat), spell);
        if old.is_none_or(|old| old.bytes != new.as_bytes()) {
            if v.write(&path, &new, true, false).is_err() {
                passed.unwritten += 1;
                continue;
            }
            passed.written += 1;
            passed.taken_out += usize::from(names && !picture_notes::has_pictures(&new));
        }
        count(&mut passed, counts);
    }
    if hears {
        return Ok(passed);
    }
    // 36 §8.5: every other note of the folder that names a picture: a stray copy, the note of a chat that is gone
    // a chat renamed in letter case alone still has its note, which the walk lists in the old letters
    let is_own = |abs: &Path, rel: &str| own.contains(rel) || own.iter().any(|path| same_note(v, path, abs, rel));
    for (abs, rel) in survey.notes.iter().filter(|(abs, rel)| rel.starts_with(FOLDER) && !is_own(abs, rel)) {
        match standing(abs) {
            Err(()) => passed.unwritten += usize::from(hangs),
            Ok(Some(old)) if picture_notes::has_pictures(&old.text) => match picture_notes::without_pictures(&old.text).map(|new| v.write(rel, &new, true, false)) {
                None => passed.odd += 1,
                Some(Err(_)) => passed.unwritten += 1,
                Some(Ok(_)) => (passed.written, passed.taken_out) = (passed.written + 1, passed.taken_out + 1),
            },
            Ok(_) => {}
        }
    }
    Ok(passed)
}

/// picture_pass(vault, state, model, stop) (36 §8.5): the stages' run of the pass, under the transcribe step's
/// lock. Nothing when that step holds the lock past `stop`. `model` names the kept hearings' model.
pub fn picture_pass(v: &Vault, state: &Path, model: &str, stop: SystemTime) -> Result<Option<Passed>> {
    // the folder's notes, and whether every folder of it could be listed: one that could not may hide a note
    let folder = FOLDER.trim_end_matches('/');
    let (notes, complete) = if v.root.join(folder).exists() { crate::search::walk_checked(v, Some(folder), true)? } else { (vec![], true) };
    // switched off, and no note names a picture: the notes of the folder are read and nothing else. A note that
    // cannot be read, or a folder that cannot be listed, may hold one only where words were ever kept
    let read: Vec<_> = notes.iter().map(|(abs, _)| standing(abs)).collect();
    let names = read.iter().any(|old| matches!(old, Ok(Some(old)) if picture_notes::has_pictures(&old.text)));
    let unsure = !complete || read.iter().any(|old| old.is_err());
    let hangs = crate::picture_words::kept_any(state);
    if !crate::picture_words::on(&Switches::load(state)) && !names && !(unsure && hangs) {
        return Ok(Some(Passed::default()));
    }
    let file = state.join(LOCK);
    let lock = crate::lock::Held(std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&file).map_err(|e| Error::io(&e, &file))?);
    loop {
        match lock.0.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if SystemTime::now() >= stop => return Ok(None),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(200)),
            // no run holds it: an error, so that the pass is seen to need attention instead of looking held
            Err(std::fs::TryLockError::Error(e)) => return Err(Error::io(&e, &file)),
        }
    }
    // the switches as they stand under the lock: a night that began with the words on takes them out when they were
    // switched off meanwhile
    let sw = Switches::load(state);
    let survey = survey(v)?;
    let places = crate::media_map::places(&survey.chats, &files_of(v, crate::media::Type::Audio)?);
    // hearings of another model, and a kept file that is missing or cannot be read, are none: then no note with a
    // heard part is what they give
    let kept = Kept::load(state, model).unwrap_or_default();
    let mut passed = write_notes(v, state, &sw, &survey, &Clips { placed: &placed(&places), kept: &kept }, false, sw.on("spelled_words"))?;
    passed.unwritten += usize::from(!complete && hangs);
    Ok(Some(passed))
}

/// run(vault, state, load, options) (36 §5): hears the clips that have no transcript yet and writes the notes.
pub fn run(v: &Vault, state: &Path, load: Loader, o: &Options) -> Result<Report> {
    let mut kept = Kept::load(state, o.model)?;
    let mut rep = Report::default();
    let survey = survey(v)?;
    let has_chat = |abs: &Path, rel: &str, chat: &str| survey.chats.iter().any(|(own, _)| own == chat || same_note(v, &path_of(own), abs, rel));
    rep.orphans = survey.notes.iter().filter(|(abs, rel)| chat_of(rel).is_some_and(|chat| !has_chat(abs, rel, &chat))).count();
    let audio = files_of(v, crate::media::Type::Audio)?;
    let places = crate::media_map::places(&survey.chats, &audio);
    rep.no_chat = audio.len() - places.len();
    let placed = placed(&places);
    rep.unplaced = places.len() - placed.len();
    let (mut model, mut dirty): (Option<Box<dyn Hear>>, bool) = (None, false);
    let mut longest = Duration::ZERO;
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
            rep.stopped = stop(o, longest).map(String::from);
        }
        if rep.stopped.is_some() {
            rep.left += 1;
            continue;
        }
        match hear(&bytes, &abs, &mut model, load, o, &mut longest) {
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
    // 36 §5.5, §8.5: the notes, from what is kept and from the pictures as they stand now; written only when their bytes differ
    rep.pictures = write_notes(v, state, &Switches::load(state), &survey, &Clips { placed: &placed, kept: &kept }, true, o.spelled)?;
    (rep.written, rep.spelled) = (rep.pictures.written, rep.pictures.spelled);
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// acceptance/transcripts.yaml TR-48: taking the pictures out of a note gives the note of its clips alone.
    #[test]
    fn tr_48_without_its_pictures_a_note_is_the_note_of_its_clips() {
        // a small fixed generator: the same 300 chats on every run
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % below
        };
        const SAID: [&str; 6] = ["words that were heard", "", "#a heading it is not", "> heard, and it begins like a quote", ">", "### 2. User - 2026-01-01 10:00:02"];
        const READ: [Option<&str>; 5] = [None, Some("one line"), Some("two lines\n> the second"), Some("### 1. User - 2026-01-01 10:00:01\n\n[a](b.png) and [[c]]\n---"), Some("")];
        let (mut with_pictures, mut with_clips) = (0, 0);
        for case in 0..300 {
            let roles: Vec<&str> = (0..1 + next(9)).map(|_| ["User", "Assistant"][next(2)]).collect();
            let (mut chat, mut starts) = (String::from("# A chat\n\n"), vec![]);
            for (n, role) in roles.iter().enumerate() {
                starts.push(chat.len());
                chat.push_str(&format!("### {}. {role} - 2026-01-01 10:00:0{}\n\nbody\n\n", n + 1, n + 1));
            }
            let kept: Vec<Clip> = (0..next(5)).map(|_| Clip { hash: String::new(), seconds: 1 + next(9) as u64, said: SAID[next(SAID.len())].to_string() }).collect();
            let names: Vec<String> = (0..kept.len() + 6).map(|i| format!("Media/file {i}.bin")).collect();
            let at = |next: &mut dyn FnMut(usize) -> usize| starts[next(starts.len())] + next(4);
            let clips: Vec<(usize, &str, &Clip)> = kept.iter().enumerate().map(|(i, clip)| (at(&mut next), names[i].as_str(), clip)).collect();
            let pictures: Vec<Shown> = (0..next(6)).map(|i| (at(&mut next), names[kept.len() + i].as_str(), READ[next(READ.len())])).collect();
            let (full, _, counts) = note("Chats/A.md", &chat, &clips, &pictures, false);
            let (alone, _, none) = note("Chats/A.md", &chat, &clips, &[], false);
            assert_eq!((counts.linked, none), (pictures.len(), Pictures::default()), "case {case}");
            assert!(picture_notes::turns(&full).is_some(), "case {case}: the note is read back\n{full}");
            assert_eq!(picture_notes::without_pictures(&full).as_deref(), Some(alone.as_str()), "case {case}\n{full}");
            assert_eq!(picture_notes::has_pictures(&full), !pictures.is_empty(), "case {case}");
            if pictures.is_empty() {
                assert_eq!(full, alone, "case {case}");
            }
            with_pictures += usize::from(!pictures.is_empty());
            with_clips += usize::from(!clips.is_empty() && !pictures.is_empty());
        }
        assert!(with_pictures > 200 && with_clips > 150, "the cases cover notes of both: {with_pictures}, {with_clips}");
    }

    /// 36 §8.3: a picture past a cap keeps its link, with the count of the lines that were written.
    #[test]
    fn tr_48_caps_cut_whole_lines() {
        let chat = "# A chat\n\n### 1. User - 2026-01-01 10:00:01\n\nbody\n";
        let line = "x".repeat(999);
        let long = [line.as_str(); 8].join("\n");
        let files: Vec<String> = (0..20).map(|i| format!("Pics/{i:02}.png")).collect();
        let pictures: Vec<Shown> = files.iter().enumerate().map(|(i, file)| (12 + i, file.as_str(), Some(long.as_str()))).collect();
        let (full, _, counts) = note("Chats/A.md", chat, &[], &pictures, false);
        // six whole lines of 999 fit in a picture's 6,000; a note's 100,000 hold sixteen such pictures and four lines more
        assert_eq!(counts, Pictures { linked: 20, worded: 17, cut: 20 });
        assert_eq!((full.matches(", 6 lines of 8").count(), full.matches(", 4 lines of 8").count(), full.matches(", 0 lines of 8").count()), (16, 1, 3));
        assert_eq!(full.matches("\n> ").count(), 16 * 6 + 4);
        assert!(picture_notes::turns(&full).is_some());
    }
}
