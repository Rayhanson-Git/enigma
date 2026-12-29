//! The shape of a transcript note (36 §1.3, §8): its turns, with the clips that were heard and the pictures that
//! are linked in them, and the pure functions that write that shape, read it back and take the pictures out.
use regex::Regex;
use std::sync::LazyLock;

/// What a note holds before its first turn.
pub const HEAD: &str = "---\ntype: transcript\n---\n\n";
/// The most characters of one picture's judged text that a note holds (36 §8.3), in whole lines.
pub const PICTURE_CHARS: usize = 6_000;
/// The most characters of judged text, of all its pictures together, that one note holds (36 §8.3).
pub const NOTE_CHARS: usize = 100_000;

/// One thing a turn of the note names in its heading.
#[derive(Clone, PartialEq)]
pub enum Item {
    /// `[clip]({link}), {seconds} s`, and the one line that was heard in it.
    Clip { name: String, said: String },
    /// A picture's link, the quoted lines written for it, and how many lines its judged text has (0: no words).
    Picture { link: String, lines: Vec<String>, of: usize },
}

impl Item {
    fn name(&self) -> String {
        match self {
            Item::Clip { name, .. } => name.clone(),
            Item::Picture { link, lines, of } if lines.is_empty() && *of == 0 => format!("[picture]({link})"),
            Item::Picture { link, lines, of } if lines.len() == *of => format!("[picture]({link}), {of} lines"),
            Item::Picture { link, lines, of } => format!("[picture]({link}), {} lines of {of}", lines.len()),
        }
    }

    /// The item's block in the turn's body: a clip's line, a picture's quoted lines, nothing for a picture without.
    fn block(&self) -> Option<String> {
        match self {
            Item::Clip { said, .. } => Some(said.clone()),
            Item::Picture { lines, .. } => (!lines.is_empty()).then(|| lines.join("\n")),
        }
    }
}

/// A turn of the note under the chat's own heading: no item for a turn that only opens its exchange.
#[derive(Clone, PartialEq)]
pub struct Turn {
    pub n: String,
    pub role: String,
    pub date: String,
    pub items: Vec<Item>,
}

/// text(turns) (36 §1.3): the note of these turns.
pub fn text(turns: &[Turn]) -> String {
    let block = |turn: &Turn| {
        let Turn { n, role, date, items } = turn;
        if items.is_empty() {
            return format!("### {n}. {role} - {date}\n");
        }
        let named: Vec<String> = items.iter().map(Item::name).collect();
        let blocks: Vec<String> = items.iter().filter_map(Item::block).collect();
        let body = if blocks.is_empty() { String::new() } else { format!("\n{}\n", blocks.join("\n\n")) };
        format!("### {n}. {role} ({}) - {date}\n{body}", named.join("; "))
    };
    format!("{HEAD}{}", turns.iter().map(block).collect::<Vec<_>>().join("\n"))
}

/// Is this text a note the transcribe step wrote (36 §1.6)? Its head and its first heading, whatever its path.
pub fn written(note: &str) -> bool {
    let note = note.strip_prefix('\u{FEFF}').unwrap_or(note);
    if !note.starts_with("---") {
        return false;
    }
    let note = crate::text::normalize_newlines(note);
    let mut lines = note.lines();
    HEAD.lines().all(|head| lines.next() == Some(head)) && lines.next().is_some_and(|line| HEADING.is_match(line))
}

static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^### (\d+)\. (.+?)(?: \((\[(?:clip|picture)\]\(.*)\))? - (\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})$").expect("valid pattern"));
// a link is taken as it stands: another program may have written a path into it that is not encoded (a sorter that
// moved the file). Whether the items were read as they were written is settled by writing the turns again.
static CLIP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[clip\]\(.*\), \d+ s$").expect("valid pattern"));
static PICTURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[picture\]\((.*)\)(?:, (\d+) lines(?: of (\d+))?)?$").expect("valid pattern"));

/// turns(note) (36 §8.4): the turns of a note that `text` wrote, or None for any other text: a note that was
/// changed by hand is read as nothing, never guessed at.
pub fn turns(note: &str) -> Option<Vec<Turn>> {
    let mut lines = note.strip_prefix(HEAD)?.split('\n');
    let mut turns = vec![];
    while let Some(line) = lines.next() {
        // where the empty lines stand is settled below, by writing the turns again
        if line.is_empty() {
            continue;
        }
        let heading = HEADING.captures(line)?;
        let mut items = vec![];
        for item in heading.get(3).map_or("", |m| m.as_str()).split("; ").filter(|item| !item.is_empty()) {
            if CLIP.is_match(item) {
                let said = lines.next().filter(|empty| empty.is_empty()).and_then(|_| lines.next())?;
                items.push(Item::Clip { name: item.to_string(), said: said.to_string() });
            } else {
                let picture = PICTURE.captures(item)?;
                let number = |at: usize| picture.get(at).map(|m| m.as_str().parse::<usize>().ok());
                let written = number(2).unwrap_or(Some(0))?;
                let of = number(3).unwrap_or(Some(written))?;
                let mut quoted = vec![];
                if written > 0 {
                    lines.next().filter(|empty| empty.is_empty())?;
                    for _ in 0..written {
                        // a line that is not quoted is the owner's: the note is not guessed at
            quoted.push(lines.next().filter(|line| *line == ">" || line.starts_with("> "))?.to_string());
                    }
                }
                items.push(Item::Picture { link: picture[1].to_string(), lines: quoted, of });
            }
        }
        turns.push(Turn { n: heading[1].to_string(), role: heading[2].to_string(), date: heading[4].to_string(), items });
    }
    (text(&turns) == note).then_some(turns)
}

/// Does a heading of this note name a picture?
pub fn has_pictures(note: &str) -> bool {
    note.lines().any(|line| line.starts_with("### ") && line.contains("[picture]("))
}

/// without_pictures(note) (36 §8.4): the note with every picture and its words taken out, and with the turns
/// that are left written as a note of its clips alone is. The same text for a note that names no picture; None
/// for a note that names one and is not in the shape `text` writes.
pub fn without_pictures(note: &str) -> Option<String> {
    if !has_pictures(note) {
        return Some(note.to_string());
    }
    let mut kept: Vec<Turn> = vec![];
    // an exchange's first turn that holds no clip: written only before a later turn of its exchange that holds one
    let mut opener: Option<Turn> = None;
    for (at, mut turn) in turns(note)?.into_iter().enumerate() {
        // an exchange opens at the note's first turn and at each turn of the user (36 §1.3): a turn with no item
        // is always one of the two
        let opens = at == 0 || turn.role == "User";
        turn.items.retain(|item| matches!(item, Item::Clip { .. }));
        if opens {
            opener = None;
        }
        if turn.items.is_empty() {
            if opens {
                opener = Some(turn);
            }
            continue;
        }
        kept.extend(opener.take());
        kept.push(turn);
    }
    Some(text(&kept))
}

/// quoted(words, room) (36 §8.2, §8.3): the lines of a judged text that are written into the note, each as a quoted
/// line, whole lines only and only while they fit in `room` characters; how many lines the text has; and how many
/// characters of it were written.
pub fn quoted(words: &str, room: usize) -> (Vec<String>, usize, usize) {
    let all: Vec<&str> = words.split('\n').collect();
    let (mut lines, mut used) = (vec![], 0);
    for line in &all {
        let length = line.chars().count();
        if used + length > room {
            break;
        }
        used += length;
        lines.push(quote(line));
    }
    (lines, all.len(), used)
}

/// One line of a picture's text as a line of the note that no reader of the note takes for anything but words.
fn quote(line: &str) -> String {
    let mut out = String::from(if line.is_empty() { ">" } else { "> " });
    let mut before = ' ';
    for c in line.chars() {
        // a character that ends a line for some reader, or that sets or turns the direction of the text
        let c = if c.is_control() || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') { ' ' } else { c };
        // no link, embed, wikilink, asset pointer, HTML, tag, code fence or code span, comment or formula of the
        // text is one in the note: a viewer of the note runs, fetches and hides nothing for a picture's words
        if matches!(c, '\\' | '[' | ']' | '<' | '#' | '`' | '~' | '$' | '%') || (c == '(' && before == ']') {
            out.push('\\');
        }
        out.push(c);
        before = c;
    }
    out
}
