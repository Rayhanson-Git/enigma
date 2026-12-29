//! File kinds and passages (18): pure functions of a path and a text.
use crate::text::strip;
use regex::Regex;
use std::sync::LazyLock;

/// Version of the passage rules; a change makes the night re-split every note (20 §2).
pub const RULES: &str = "4";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Chat,
    Entity,
    Session,
    Instruction,
    Derived,
    Media,
    Note,
    Transcript,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub anchor: String,
    pub date: Option<String>,
    pub text: String,
}

// shortcut: the derived rules are built in, move them to a per-vault setting when a second vault needs others
const DERIVED_NOTES: [&str; 4] = [crate::evals::LIVE_NOTE, crate::indexer::CARETAKER_NOTES[0], crate::indexer::CARETAKER_NOTES[1], crate::indexer::CARETAKER_NOTES[2]];
pub const DERIVED_FOLDERS: [&str; 3] = ["dreaming", "skills", "snapshots"];
const INSTRUCTION_NAMES: [&str; 3] = ["CLAUDE.md", "AGENTS.md", "SOUL.md"];

/// `### {n}. {role} - {YYYY-MM-DD HH:MM:SS}` (18 §2).
static TURN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^### (\d+)\. (.+?) - (\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}) *\r?$").expect("valid pattern"));

/// A line that is an export's pointer to a stored file and nothing else (18 §2.1).
static ASSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[asset: [a-z][a-z0-9+.-]*://[^\]]*\]$").expect("valid pattern"));
const FENCES: [&str; 2] = ["```", "~~~"];

/// A JSON object the export wrote into a turn: it names its own content type.
fn export_record(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text).is_ok_and(|v| v.as_object().is_some_and(|o| o.contains_key("content_type")))
}

/// What was said in a User or Assistant turn (18 §2.1): the body without the records an export wrote into it.
fn said(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    if lines.first().is_some_and(|first| first.starts_with("_Content type: ")) {
        return String::new();
    }
    let (mut kept, mut fence, mut i): (Vec<&str>, Option<&str>, usize) = (vec![], None, 0);
    while i < lines.len() {
        let line = strip(lines[i]);
        match fence {
            Some(mark) if lines[i].starts_with(mark) => fence = None,
            Some(_) => {}
            None => fence = FENCES.into_iter().find(|mark| lines[i].starts_with(mark)),
        }
        // the last line of a JSON object that starts here: this line, or the next line that is exactly "}"
        let end = match line {
            _ if fence.is_some() => None,
            // 18 §2.1: a block runs from a line that is exactly "{" to the next line that is exactly "}"
            _ if lines[i] == "{" => lines[i..].iter().position(|l| *l == "}").map(|n| i + n),
            _ if line.starts_with('{') && line.ends_with('}') => Some(i),
            _ => None,
        };
        match end.filter(|end| export_record(&lines[i..=*end].join("\n"))) {
            Some(end) => i = end + 1,
            None => {
                if fence.is_some() || !ASSET.is_match(line) {
                    kept.push(lines[i]);
                }
                i += 1;
            }
        }
    }
    strip(&kept.join("\n")).to_string()
}

/// kind(path, text) (18 §1).
pub fn kind(path: &str, text: Option<&str>) -> Kind {
    if !crate::vault::is_md(path) {
        return Kind::Media;
    }
    if crate::transcripts::chat_of(path).is_some() {
        return Kind::Transcript;
    }
    // 36 §1.5: a stray copy in the transcripts' folder holds heard words and has no chat to stand for
    if path.starts_with(crate::transcripts::FOLDER) {
        return Kind::Derived;
    }
    let parts: Vec<&str> = path.split('/').collect();
    let (name, folders) = parts.split_last().map_or(("", &[][..]), |(n, f)| (*n, f));
    let generated = name == "DREAMS.md" || name.starts_with("Attachment Inventory");
    if DERIVED_NOTES.contains(&path) || folders.iter().any(|f| DERIVED_FOLDERS.contains(f)) || generated {
        return Kind::Derived;
    }
    if path.starts_with("Claude/Graph/") {
        return Kind::Entity;
    }
    if INSTRUCTION_NAMES.contains(&name) || path == "Claude/README.md" {
        return Kind::Instruction;
    }
    if text.is_some_and(|t| TURN.find_iter(t).nth(1).is_some()) {
        return Kind::Chat;
    }
    if path.starts_with("Claude/Sessions/") || folders.contains(&"daily") {
        return Kind::Session;
    }
    Kind::Note
}

/// embedded(kind) (18 §1).
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Chat => "chat",
            Kind::Entity => "entity",
            Kind::Session => "session",
            Kind::Instruction => "instruction",
            Kind::Derived => "derived",
            Kind::Media => "media",
            Kind::Note => "note",
            Kind::Transcript => "transcript",
        }
    }
}

pub fn embedded(kind: Kind) -> bool {
    kind != Kind::Derived
}

/// A passage before it is cut into windows.
type Unit = (String, Option<String>, String);

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// The head and the exchanges of a chat (18 §2, §4 step 2).
fn chat_units(text: &str) -> Vec<Unit> {
    let turns: Vec<regex::Captures> = TURN.captures_iter(text).collect();
    let first = turns.first().and_then(|c| c.get(0)).map_or(text.len(), |m| m.start());
    let mut units: Vec<Unit> = vec![("head".into(), None, strip(crate::vault::body(&text[..first])).to_string())];
    let mut open: Option<(String, String, Vec<String>)> = None;
    let close = |open: Option<(String, String, Vec<String>)>| open.map(|(anchor, date, said)| (anchor, Some(date), said.join("\n\n")));
    for (i, turn) in turns.iter().enumerate() {
        let whole = turn.get(0).expect("group 0 always matches");
        let end = turns.get(i + 1).and_then(|next| next.get(0)).map_or(text.len(), |m| m.start());
        let role = turn[2].split(" (").next().unwrap_or_default();
        if role == "User" || open.is_none() {
            units.extend(close(open.take()));
            open = Some((format!("t{}", &turn[1]), turn[3].to_string(), vec![]));
        }
        if role == "User" || role == "Assistant" {
            let body = said(strip(&text[whole.end()..end]));
            if !body.is_empty() {
                open.as_mut().expect("opened above").2.push(format!("{role}: {body}"));
            }
        }
    }
    units.extend(close(open));
    units
}

/// The sections of a note body (18 §3), stripped, empty ones dropped.
fn sections(body: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut fence: Option<&str> = None;
    for line in body.split_inclusive('\n') {
        match fence {
            Some(mark) if line.starts_with(mark) => fence = None,
            Some(_) => {}
            None => fence = FENCES.into_iter().find(|mark| line.starts_with(mark)),
        }
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        if fence.is_none() && (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            out.push(String::new());
        }
        out.last_mut().expect("starts with one section").push_str(line);
    }
    out.iter().map(|s| strip(s).to_string()).filter(|s| !s.is_empty()).collect()
}

/// Sections packed in order into units of at most `max` characters (18 §4 step 2).
fn section_units(body: &str, max: usize) -> Vec<Unit> {
    let mut units: Vec<Unit> = vec![];
    let mut open = 0; // characters in the last unit, kept so a long note is not recounted for every section
    for (i, section) in sections(body).into_iter().enumerate() {
        let size = chars(&section);
        match units.last_mut() {
            Some((_, _, text)) if open + 2 + size <= max => {
                text.push_str("\n\n");
                text.push_str(&section);
                open += 2 + size;
            }
            _ => {
                units.push((format!("s{}", i + 1), None, section));
                open = size;
            }
        }
    }
    units
}

/// Cuts a text into pieces of at most `max` characters at the first separator that works, else anywhere (18 §4 step 4).
fn cut(text: &str, max: usize, separators: &[&str]) -> Vec<String> {
    if chars(text) <= max {
        return vec![text.to_string()];
    }
    let Some((sep, finer)) = separators.split_first() else {
        let all: Vec<char> = text.chars().collect();
        return all.chunks(max).map(|c| c.iter().collect()).collect();
    };
    let mut out = vec![];
    let mut cur = String::new();
    for part in text.split(sep) {
        if !cur.is_empty() && chars(&cur) + chars(sep) + chars(part) <= max {
            cur.push_str(sep);
            cur.push_str(part);
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if chars(part) <= max {
            cur = part.to_string();
        } else {
            out.extend(cut(part, max, finer));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The windows of a unit's text (18 §4 step 4): at most `max` characters each, stripped, empty ones dropped.
pub fn windows(text: &str, max: usize) -> Vec<String> {
    cut(strip(text), max.max(1), &["\n\n", "\n"]).iter().map(|p| strip(p).to_string()).filter(|p| !p.is_empty()).collect()
}

/// A chat's turn headings (18 §2), in order: (byte start, number, base role, date).
pub fn turn_heads(text: &str) -> Vec<(usize, &str, &str, &str)> {
    TURN.captures_iter(text)
        .filter_map(|c| Some((c.get(0)?.start(), c.get(1)?.as_str(), c.get(2)?.as_str().split(" (").next().unwrap_or_default(), c.get(3)?.as_str())))
        .collect()
}

/// The line a clip that said nothing has in a transcript note (36 §5.5).
static SILENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\(silence, [0-9]+ s\)$").expect("valid pattern"));

/// The lines a transcript note's turns hold (36 §2 rule 7): not its frontmatter, not a turn heading, not the line
/// of a clip that said nothing. A chat's own turns never reach this: only a transcript note is asked.
fn held_lines(text: &str) -> impl Iterator<Item = &str> {
    crate::vault::body(text).lines().filter(|line| !TURN.is_match(line) && !SILENCE.is_match(line))
}

/// Do a transcript note's turns hold nothing (36 §2 rule 7)? Decided at the first line that holds something.
pub fn holds_nothing(text: &str) -> bool {
    held_lines(text).all(|line| strip(line).is_empty())
}

/// The dates of a chat's turn headings (18 §2), in order.
pub fn turn_dates(text: &str) -> Vec<&str> {
    TURN.captures_iter(text).filter_map(|c| c.get(3).map(|m| m.as_str())).collect()
}

/// The raw text of every passage's unit (22 §4): (anchor without a window suffix, byte start, byte end) in the note.
pub fn raw_units(path: &str, text: &str, max_chars: usize) -> Vec<(String, usize, usize)> {
    let k = kind(path, Some(text));
    if !embedded(k) || k == Kind::Media {
        return vec![];
    }
    let body = crate::vault::body(text);
    let base = body.as_ptr() as usize - text.as_ptr() as usize;
    let mut units: Vec<(String, usize, usize)> = vec![];
    if matches!(k, Kind::Chat | Kind::Transcript) {
        let turns: Vec<regex::Captures> = TURN.captures_iter(text).collect();
        let first = turns.first().and_then(|c| c.get(0)).map_or(text.len(), |m| m.start());
        if base < first && !strip(&text[base..first]).is_empty() {
            units.push(("head".into(), base, first));
        }
        for (i, turn) in turns.iter().enumerate() {
            let role = turn[2].split(" (").next().unwrap_or_default();
            let start = turn.get(0).expect("group 0 always matches").start();
            if role == "User" || i == 0 {
                if let Some(last) = units.last_mut().filter(|u| u.0 != "head") {
                    last.2 = start;
                }
                units.push((format!("t{}", &turn[1]), start, text.len()));
            }
        }
        if let Some(last) = units.last_mut().filter(|u| u.0 != "head") {
            last.2 = text.len();
        }
    } else {
        let max = max_chars.max(1);
        let mut sections: Vec<(usize, usize)> = vec![];
        let (mut fence, mut at, mut open) = (None::<&str>, 0usize, 0usize);
        for line in body.split_inclusive('\n') {
            match fence {
                Some(mark) if line.starts_with(mark) => fence = None,
                Some(_) => {}
                None => fence = FENCES.into_iter().find(|mark| line.starts_with(mark)),
            }
            let hashes = line.bytes().take_while(|b| *b == b'#').count();
            if fence.is_none() && (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') && at > open {
                sections.push((open, at));
                open = at;
            }
            at += line.len();
        }
        sections.push((open, body.len()));
        let mut size = 0;
        for (i, (a, b)) in sections.into_iter().filter(|(a, b)| !strip(&body[*a..*b]).is_empty()).enumerate() {
            let n = chars(strip(&body[a..b]));
            match units.last_mut() {
                Some(last) if size + 2 + n <= max => {
                    last.2 = base + b;
                    size += 2 + n;
                }
                _ => {
                    units.push((format!("s{}", i + 1), base + a, base + b));
                    size = n;
                }
            }
        }
    }
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for u in &mut units {
        let times = seen.entry(u.0.clone()).or_default();
        *times += 1;
        if *times > 1 {
            u.0 = format!("{}~{times}", u.0);
        }
    }
    units
}

/// split(path, text, max_chars) (18 §4).
pub fn split(path: &str, text: &str, max_chars: usize) -> Vec<Passage> {
    let k = kind(path, Some(text));
    if !embedded(k) || k == Kind::Media {
        return vec![];
    }
    let max = max_chars.max(1);
    let units = if matches!(k, Kind::Chat | Kind::Transcript) { chat_units(text) } else { section_units(crate::vault::body(text), max) };
    let mut out: Vec<Passage> = vec![];
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (anchor, date, text) in units {
        // a chat that repeats a turn number would repeat an anchor
        let times = seen.entry(anchor.clone()).or_default();
        *times += 1;
        let anchor = if *times == 1 { anchor } else { format!("{anchor}~{times}") };
        for (k, window) in windows(&text, max).into_iter().enumerate() {
            let anchor = if k == 0 { anchor.clone() } else { format!("{anchor}.{}", k + 1) };
            out.push(Passage { anchor, date: date.clone(), text: window });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::said;

    #[test]
    fn only_an_exact_block_is_a_record() {
        // an indented opening line, or a closing line with spaces after it, is not exactly "{" or "}"
        for example in ["Here is the shape:\n  {\n  \"content_type\": \"text\"\n}\nThat is all.", "Here:\n{\n\"content_type\": \"text\"\n}  \nThat is all."] {
            assert_eq!(said(example), example);
        }
        assert_eq!(said("Before.\n{\n  \"content_type\": \"text\"\n}\nAfter."), "Before.\nAfter.");
    }
}
