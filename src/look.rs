//! The owner's look (27 §7.4): the pictures that wait, the answers, the page, and what the answers release.
use crate::gate::{self, Released};
use crate::vault::Vault;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const WAIT: &str = "wait.tsv";
pub const LOOKS: &str = "looks.tsv";
pub const PAGE_FILE: &str = "look.html";
/// How many pictures one page shows: few enough to look at each.
pub const PAGE: usize = 24;
/// The page's content policy: nothing runs and nothing is fetched but the pictures' own files.
pub const POLICY: &str = "default-src 'none'; img-src file:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'";
const HEAD: &str = "looks 1";

pub const NO_TERMINAL: &str = "look: this is run by the owner in a terminal; nothing is recorded";
pub const NO_PAGE: &str = "look: there is no page yet; the night writes it";
pub const NONE_WAIT: &str = "look: no picture waits";
pub const UNREADABLE: &str = "look: gate/looks.tsv cannot be read; nothing is recorded";
pub const OTHER_PAGE: &str = "look: this is not the code of the page as it is now; open the page again";
pub const BAD_NUMBERS: &str = "look: an answer may hold only numbers of pictures on the page, with spaces between; nothing is recorded";
pub const BUSY: &str = "look: a night or another run is working; nothing is recorded";
pub const NO_HELD_LIST: &str = "look: gate/held.tsv cannot be read; nothing is recorded";
pub const NOT_WRITTEN: &str = "look: a file in gate/ could not be written; nothing is recorded";
pub const PAGE_NOT_WRITTEN: &str = "look: the answers are recorded; the page could not be written, and the next night writes it";

/// A line of `wait.tsv`: the hash of a picture's bytes and the first path that holds them.
pub type Line = (String, String);

/// A file's lines, each ended by a line feed alone.
fn lines_of(text: &str) -> std::str::Split<'_, char> {
    text.strip_suffix('\n').unwrap_or(text).split('\n')
}

fn line_text(lines: &[&Line]) -> String {
    lines.iter().map(|(hash, path)| format!("{hash}\t{path}\n")).collect()
}

pub fn wait_text(stamp: &str, lines: &[Line]) -> String {
    format!("{stamp}\n{}", line_text(&lines.iter().collect::<Vec<_>>()))
}

/// The lines of a `wait.tsv`, or None for one that holds nothing: its first line is no stamp of this program's
/// rules line, or another line is not a hash, a tab and a path.
pub fn wait_lines(text: &str) -> Option<Vec<Line>> {
    let (stamp, rest) = text.split_once('\n')?;
    if !stamp.strip_prefix(gate::rules().as_str()).is_some_and(|rest| rest.starts_with('|')) {
        return None;
    }
    let line = |line: &str| line.split_once('\t').filter(|(hash, path)| gate::is_hash(hash) && !path.is_empty() && !path.contains('\t')).map(|(hash, path)| (hash.to_string(), path.to_string()));
    if rest.is_empty() { Some(vec![]) } else { lines_of(rest).map(line).collect() }
}

/// The owner's answers, by the hash of a picture's bytes.
#[derive(Debug, Default)]
pub struct Looks {
    yes: BTreeSet<String>,
    no: BTreeSet<String>,
}

impl Looks {
    /// What a `looks.tsv` holds, or None for one that cannot be read.
    pub fn read(text: &str) -> Option<Looks> {
        let mut lines = lines_of(text);
        if lines.next() != Some(HEAD) {
            return None;
        }
        let mut looks = Looks::default();
        for line in lines {
            match line.split_once('\t') {
                Some((hash, "yes")) if gate::is_hash(hash) => looks.yes.insert(hash.to_string()),
                Some((hash, "no")) if gate::is_hash(hash) => looks.no.insert(hash.to_string()),
                _ => return None,
            };
        }
        Some(looks)
    }

    /// Yes or no, or None for a picture with no answer. A no stands, whatever else was answered.
    pub fn answer(&self, hash: &str) -> Option<bool> {
        if self.no.contains(hash) { Some(false) } else { self.yes.contains(hash).then_some(true) }
    }
}

/// The text of `looks.tsv` and the answers it holds: an empty text and no answer for no file, None for a file
/// that cannot be read.
fn answered(state: &Path) -> Option<(String, Looks)> {
    match std::fs::read(state.join(gate::DIR).join(LOOKS)) {
        Ok(bytes) => String::from_utf8(bytes).ok().and_then(|text| Looks::read(&text).map(|looks| (text, looks))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some((String::new(), Looks::default())),
        Err(_) => None,
    }
}

/// The answers in the state folder: none for no file, None for a file that cannot be read.
pub fn looks(state: &Path) -> Option<Looks> {
    answered(state).map(|(_, looks)| looks)
}

/// The lines that wait: those with no answer.
fn waiting<'a>(wait: &'a [Line], looks: &'a Looks) -> impl Iterator<Item = &'a Line> {
    wait.iter().filter(|(hash, _)| looks.answer(hash).is_none())
}

/// The pictures a page shows: the first `PAGE` that wait, in the file's order.
pub fn shown<'a>(wait: &'a [Line], looks: &'a Looks) -> Vec<&'a Line> {
    waiting(wait, looks).take(PAGE).collect()
}

pub fn waits(wait: &[Line], looks: &Looks) -> usize {
    waiting(wait, looks).count()
}

/// The page's code: it names the shown lines and nothing else.
pub fn code(shown: &[&Line]) -> String {
    crate::store::sha256_hex(line_text(shown).as_bytes())[..16].to_string()
}

/// The pictures to keep back, as typed: whole numbers from 1 to `shown` with spaces between, or a refusal.
pub fn kept_back(typed: &str, shown: usize) -> Result<BTreeSet<usize>, &'static str> {
    let number = |word: &str| word.bytes().all(|b| b.is_ascii_digit()).then(|| word.parse::<usize>().ok()).flatten().filter(|n| (1..=shown).contains(n));
    typed.split_whitespace().map(|word| number(word).ok_or(BAD_NUMBERS)).collect()
}

/// What one look answers: a no for each numbered picture; a yes for each other one that is `unchanged`, and
/// nothing for one that is not.
pub fn answers(shown: &[&Line], kept: &BTreeSet<usize>, unchanged: impl Fn(&Line) -> bool) -> Vec<(String, bool)> {
    let answer = |(place, line): (usize, &&Line)| if kept.contains(&(place + 1)) { Some((line.0.clone(), false)) } else { unchanged(line).then(|| (line.0.clone(), true)) };
    shown.iter().enumerate().filter_map(answer).collect()
}

/// Is this the owner's yes? The word alone, in small letters.
pub fn said_yes(typed: &str) -> bool {
    typed.trim() == "yes"
}

/// `looks.tsv` with the new answers after the old.
pub fn looks_text(old: &str, new: &[(String, bool)]) -> String {
    let mut text = if old.is_empty() { format!("{HEAD}\n") } else { old.to_string() };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    new.iter().for_each(|(hash, yes)| text.push_str(&format!("{hash}\t{}\n", if *yes { "yes" } else { "no" })));
    text
}

/// What the answers release: the clear hashes with a yes and no no.
pub fn release(clear: &BTreeSet<String>, looks: &Looks) -> BTreeSet<String> {
    clear.iter().filter(|hash| looks.answer(hash) == Some(true)).cloned().collect()
}

pub fn released_text(hashes: &BTreeSet<String>) -> String {
    format!("{}\n{}", gate::rules(), hashes.iter().map(|hash| format!("{hash}\n")).collect::<String>())
}

fn html(text: &str) -> String {
    let escaped = |c: char| match c {
        '&' => "&amp;".to_string(),
        '<' => "&lt;".to_string(),
        '>' => "&gt;".to_string(),
        '"' => "&quot;".to_string(),
        '\'' => "&#39;".to_string(),
        // a character that turns the direction of the text around could make a name read as another
        c if c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') => "?".to_string(),
        c => c.to_string(),
    };
    text.chars().map(escaped).collect()
}

/// A picture named on the page: its path, and the address of its file (None for a path that is not in the vault).
pub struct Named<'a> {
    pub path: &'a str,
    pub link: Option<String>,
}

/// The page (27 §7.4): the shown pictures drawn and numbered, the code and the command, then the held ones by reason.
pub fn page(shown: &[Named], waits: usize, held: &[(&str, Named)], code: &str, command: &str) -> String {
    let mut body = format!(
        "<h1>Pictures that wait for your look</h1>\n<p>This page shows {} of {waits} pictures that wait. Each one passed the check of the text that was read in it, and the check does not catch everything. A yes lets Enigma name the picture&#39;s file to an agent that searches for it; an agent that opens it sends it to the company behind its model. Later a yes also lets Enigma send the picture to an agent to be described. Look at each one. Keep back a picture that does not appear here or that you cannot read.</p>\n",
        shown.len()
    );
    for (place, named) in shown.iter().enumerate() {
        let number = place + 1;
        body.push_str(&format!("<h2>Picture {number}</h2>\n<p>{}</p>\n", html(named.path)));
        body.push_str(&match &named.link {
            Some(link) => format!("<p><img alt=\"picture {number}\" src=\"{}\"></p>\n", html(link)),
            None => format!("<p>Picture {number} is not drawn: its file was not found in the vault. Keep it back.</p>\n"),
        });
    }
    body.push_str(&if shown.is_empty() {
        "<h2>Your answer</h2>\n<p>No picture waits for your look.</p>\n".to_string()
    } else {
        format!(
            "<h2>Your answer</h2>\n<p>The code of this page is <code>{}</code>. In a terminal, run:</p>\n<p><code>{}</code></p>\n<p>It asks for the numbers of the pictures you keep back, and then for a yes to the others. A no is for good.</p>\n",
            html(code),
            html(command)
        )
    });
    let mut by_reason: BTreeMap<&str, Vec<&Named>> = BTreeMap::new();
    held.iter().for_each(|(reason, named)| by_reason.entry(reason).or_default().push(named));
    if !by_reason.is_empty() {
        body.push_str("<h2>Held on this Mac</h2>\n");
    }
    for (reason, all) in by_reason {
        body.push_str(&format!("<details><summary>{}: {}</summary>\n<ul>\n", html(reason), all.len()));
        for named in all {
            body.push_str(&match &named.link {
                Some(link) => format!("<li><a href=\"{}\">{}</a></li>\n", html(link), html(named.path)),
                None => format!("<li>{}</li>\n", html(named.path)),
            });
        }
        body.push_str("</ul>\n</details>\n");
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\">\n<title>Pictures that wait for your look</title>\n<style>body{{font:16px/1.5 system-ui,sans-serif;max-width:48rem;margin:1rem auto;padding:0 1rem}}img{{max-width:100%;border:1px solid #888}}code{{word-break:break-all;white-space:pre-wrap}}</style>\n</head>\n<body>\n{body}</body>\n</html>\n"
    )
}

/// The address of a picture's file for the page, None for a path that leaves the vault.
// shortcut: a Windows path is written with forward slashes and not tried in a browser there; check the page on Windows before the look is offered on it
pub fn link(v: &Vault, rel: &str) -> Option<String> {
    let abs = v.resolve(rel).ok()?.to_string_lossy().replace('\\', "/");
    Some(format!("file://{}{}", if abs.starts_with('/') { "" } else { "/" }, crate::attachments::percent_encode(&abs)))
}

/// The waiting list, the answers and the answers' text as the files give them now, or the sentence that refuses a look.
fn files_now(state: &Path) -> Result<(Vec<Line>, Looks, String), &'static str> {
    let wait = wait_lines(&std::fs::read_to_string(state.join(gate::DIR).join(WAIT)).unwrap_or_default()).ok_or(NO_PAGE)?;
    let (text, looks) = answered(state).ok_or(UNREADABLE)?;
    // held for good (27 §7.2): a picture the held list names is on no page, also when an older waiting list names it
    let held = gate::held(state).ok_or(NO_HELD_LIST)?;
    Ok((wait.into_iter().filter(|(hash, _)| !held.contains_key(hash)).collect(), looks, text))
}

/// `wait.tsv` and the answers as the files give them now, or the sentence that refuses a look.
pub fn page_now(state: &Path) -> Result<(Vec<Line>, Looks), &'static str> {
    files_now(state).map(|(wait, looks, _)| (wait, looks))
}

/// The stages' lock, or None while a night or another run holds it.
fn locked(state: &Path) -> std::io::Result<Option<crate::lock::Held>> {
    let lock = crate::lock::Held(std::fs::OpenOptions::new().read(true).append(true).create(true).open(state.join("stages.lock"))?);
    match lock.0.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// Takes every hash with a no out of the released list. A list that cannot be written is removed: fewer are
/// released then, never more.
fn take_out(dir: &Path, looks: &Looks) -> std::io::Result<()> {
    let released = Released::read(&std::fs::read_to_string(dir.join(gate::RELEASED)).unwrap_or_default());
    let stay: BTreeSet<String> = released.hashes().filter(|hash| looks.answer(hash) != Some(false)).cloned().collect();
    if stay.len() == released.hashes().count() {
        return Ok(());
    }
    gate::write_whole(&dir.join(gate::RELEASED), released_text(&stay).as_bytes()).inspect_err(|_| drop(std::fs::remove_file(dir.join(gate::RELEASED))))
}

/// A no holds at once (27 §7.4): the answers as they stand now, a hand-written no too, are applied to the released
/// list. Nothing is done while a night holds the lock: its run applies them.
pub fn hold(state: &Path) -> std::io::Result<()> {
    let Some(_lock) = locked(state)? else { return Ok(()) };
    let dir = state.join(gate::DIR);
    match looks(state) {
        Some(looks) => take_out(&dir, &looks),
        // answers that cannot be read may hold a no: nothing stays released
        None => std::fs::remove_file(dir.join(gate::RELEASED)).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
    }
}

/// Writes the page for the pictures that wait now; the held ones are read from the skip list.
pub fn write_page(v: &Vault, state: &Path, wait: &[Line], looks: &Looks) -> std::io::Result<()> {
    let dir = state.join(gate::DIR);
    let named = |path| Named { path, link: link(v, path) };
    let shown = shown(wait, looks);
    let skip = std::fs::read_to_string(dir.join("skip.txt")).unwrap_or_default();
    let held: Vec<(&str, Named)> = skip.lines().filter_map(|line| line.split_once('\t')).map(|(path, reason)| (reason, named(path))).collect();
    // whole paths: the command is pasted into a terminal that stands in another folder
    let whole = |path: &Path| crate::mcp_sync::quote_word(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()).to_string_lossy());
    let command = format!("enigma-night look {} {} --state-dir {}", whole(&v.root), code(&shown), whole(state));
    let drawn: Vec<Named> = shown.iter().map(|(_, path)| named(path)).collect();
    gate::write_whole(&dir.join(PAGE_FILE), page(&drawn, waits(wait, looks), &held, &code(&shown), &command).as_bytes())
}

/// What a look recorded.
pub struct Recorded {
    pub yes: usize,
    pub no: usize,
    pub changed: usize,
    pub waits: usize,
}

/// Records one look, after the owner's yes (27 §7.4): the answers, a no taken out of the released list at once,
/// and the next page. A refusal is its sentence and the exit code.
pub fn record(v: &Vault, state: &Path, code_typed: &str, typed: &str) -> Result<Recorded, (&'static str, i32)> {
    let dir = state.join(gate::DIR);
    let io = |_: std::io::Error| (NOT_WRITTEN, 1);
    // the stages' lock: a night at work may be writing these files
    let _lock = locked(state).map_err(io)?.ok_or((BUSY, 3))?;
    let (wait, looks, old) = files_now(state).map_err(|why| (why, 2))?;
    let shown = shown(&wait, &looks);
    if shown.is_empty() {
        return Err((NONE_WAIT, 2));
    }
    if code(&shown) != code_typed.trim().to_ascii_lowercase() {
        return Err((OTHER_PAGE, 2));
    }
    let kept = kept_back(typed, shown.len()).map_err(|why| (why, 2))?;
    // a yes is for the bytes the page stood for: a file that changed since the stage ran waits for a later page
    let unchanged = |line: &Line| v.resolve(&line.1).ok().and_then(|abs| gate::picture_hash(&abs).ok()).as_deref() == Some(line.0.as_str());
    let new = answers(&shown, &kept, unchanged);
    let text = looks_text(&old, &new);
    let looks = Looks::read(&text).ok_or((UNREADABLE, 2))?;
    // the released list first: when a write fails, fewer pictures are released and no answer says otherwise
    take_out(&dir, &looks).map_err(io)?;
    gate::write_whole(&dir.join(LOOKS), text.as_bytes()).map_err(io)?;
    write_page(v, state, &wait, &looks).map_err(|_| (PAGE_NOT_WRITTEN, 1))?;
    let (yes, no) = (new.iter().filter(|(_, yes)| *yes).count(), new.iter().filter(|(_, yes)| !*yes).count());
    Ok(Recorded { yes, no, changed: shown.len() - new.len(), waits: waits(&wait, &looks) })
}
