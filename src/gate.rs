//! The upload gate (27 §7): a picture leaves the Mac only when its bytes are released; a picture that was not judged is held.
use crate::picture_text::words;
use crate::switches::Switches;
use crate::vault::Vault;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::LazyLock;

pub const DIR: &str = "gate";
pub const RELEASED: &str = "released.tsv";
/// The list of earlier versions, which named a released picture by its path: read by nothing (27 §7.3).
pub const OLD_LIST: &str = "cleared.txt";
pub const VERDICTS: &str = "verdicts.tsv";
/// What holds a picture whose bytes are not hashed (27 §7.2 steps 1 and 2).
pub const NOT_DOWNLOADED: &str = "not downloaded to this Mac";
pub const UNREADABLE: &str = "the file could not be read";
/// The number of the rules of 27 §7.1; any change to them raises it.
pub const RULES: &str = "2";

/// Why a picture is held (27 §7.1), in the order the rules are asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Secret,
    Code,
    PasswordField,
    IdentityOrPayment,
    CardNumber,
    TooFewWords,
    NotRead,
    Cut,
}

impl Reason {
    pub const ALL: [Reason; 8] =
        [Reason::Secret, Reason::Code, Reason::PasswordField, Reason::IdentityOrPayment, Reason::CardNumber, Reason::TooFewWords, Reason::NotRead, Reason::Cut];

    /// Does this reason hold a picture for good (27 §7.2)? The rules found something in it; the other reasons say
    /// that too little was read, and such a picture is judged again under another stamp.
    pub fn for_good(self) -> bool {
        match self {
            Reason::Secret | Reason::Code | Reason::PasswordField | Reason::IdentityOrPayment | Reason::CardNumber => true,
            Reason::TooFewWords | Reason::NotRead | Reason::Cut => false,
        }
    }

    /// The reason's fixed sentence: never a word of the text.
    pub fn sentence(self) -> &'static str {
        match self {
            Reason::Secret => "a secret",
            Reason::Code => "code",
            Reason::PasswordField => "a password field",
            Reason::IdentityOrPayment => "identity or payment words",
            Reason::CardNumber => "a card number",
            Reason::TooFewWords => "too few words",
            Reason::NotRead => "the reader could not read it",
            Reason::Cut => "more text than was read",
        }
    }
}

/// What the rules say of one picture's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Clear,
    Held(Reason),
}

impl Verdict {
    /// What the record holds for it (27 §7.2): `clear`, or the reason's fixed sentence.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Clear => "clear",
            Verdict::Held(why) => why.sentence(),
        }
    }

    fn from_word(word: &str) -> Option<Verdict> {
        if word == "clear" { Some(Verdict::Clear) } else { Reason::ALL.into_iter().find(|why| why.sentence() == word).map(Verdict::Held) }
    }
}

pub const HELD: &str = "held.tsv";
const HELD_HEAD: &str = "held 1";

/// The held list (27 §7.2): the pictures that are held for good, by the hash of their bytes, each with its reason.
pub fn held_text(held: &BTreeMap<String, Reason>) -> String {
    format!("{HELD_HEAD}\n{}", held.iter().map(|(hash, reason)| format!("{hash}\t{}\n", reason.sentence())).collect::<String>())
}

/// What a held list holds, or None for one that cannot be read: another first line, a line that is not a hash, a
/// tab and a reason that holds for good, or a hash that stands twice.
pub fn held_lines(text: &str) -> Option<BTreeMap<String, Reason>> {
    let mut lines = text.strip_suffix('\n').unwrap_or(text).split('\n');
    if lines.next() != Some(HELD_HEAD) {
        return None;
    }
    let lines: Vec<(String, Reason)> = lines.map(held_line).collect::<Option<_>>()?;
    let held: BTreeMap<String, Reason> = lines.iter().cloned().collect();
    (held.len() == lines.len()).then_some(held)
}

/// A line of the held list: a hash, a tab and a reason that holds for good.
fn held_line(line: &str) -> Option<(String, Reason)> {
    let (hash, word) = line.split_once('\t')?;
    let reason = Reason::ALL.into_iter().find(|reason| reason.for_good() && reason.sentence() == word)?;
    is_hash(hash).then(|| (hash.to_string(), reason))
}

/// The held list in the state folder: no hash for no file, None for a file that cannot be read.
pub fn held(state: &Path) -> Option<BTreeMap<String, Reason>> {
    match std::fs::read(state.join(DIR).join(HELD)) {
        Ok(bytes) => held_lines(std::str::from_utf8(&bytes).ok()?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(BTreeMap::new()),
        Err(_) => None,
    }
}

/// What the record says the rules found, under whatever stamp it was written (27 §7.2): the hashes whose line
/// gives a reason that holds for good. A record of another stamp holds no verdict, and still says this.
pub fn found_in_record(state: &Path) -> BTreeMap<String, Reason> {
    found_in(&record_text(state))
}

/// The same of a record's text.
pub fn found_in(record: &str) -> BTreeMap<String, Reason> {
    record.lines().skip(1).filter_map(held_line).collect()
}

/// The record's text: empty for no record and for one that is no text.
pub fn record_text(state: &Path) -> String {
    std::fs::read_to_string(state.join(DIR).join(VERDICTS)).unwrap_or_default()
}

/// The rules line (27 §7.3): the part of the stamp that is compiled into the program.
pub fn rules() -> String {
    format!("{RULES}|{}|{}|{}", crate::redact::RULES, crate::picture_text::RULES, crate::picture_text::CAP)
}

/// The record's stamp (27 §7.2): everything a verdict depends on.
pub fn stamp(reader: &crate::picture_text::Reader, version: &str) -> String {
    format!("{}|{}|{version}", rules(), reader.langs)
}

/// The hash of a picture's bytes as they are now, or the fixed sentence that holds it (27 §7.2 steps 1 and 2).
pub fn picture_hash(abs: &Path) -> Result<String, &'static str> {
    // hashing a file that is not downloaded would fetch it (24 §2)
    if crate::guards::dataless(abs) {
        return Err(NOT_DOWNLOADED);
    }
    // a pipe or a device named like a picture would be read for ever
    if !std::fs::metadata(abs).is_ok_and(|m| m.is_file()) {
        return Err(UNREADABLE);
    }
    crate::store::file_sha256(abs).map_err(|_| UNREADABLE)
}

/// Is this a hash as the gate's files hold one: 64 characters, digits and the small letters a to f?
pub fn is_hash(line: &str) -> bool {
    line.len() == 64 && line.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The released pictures, by the hash of their bytes (27 §7.3).
#[derive(Debug, Default)]
pub struct Released(BTreeSet<String>);

impl Released {
    /// What a `released.tsv` holds: nothing, unless its first line is this program's rules line and every other line is a hash.
    pub fn read(text: &str) -> Released {
        // a line ends with a line feed alone: a carriage return before it makes the line no hash
        let mut lines = text.strip_suffix('\n').unwrap_or(text).split('\n');
        if lines.next() != Some(rules().as_str()) {
            return Released::default();
        }
        let hashes: Vec<&str> = lines.collect();
        if hashes.iter().all(|line| is_hash(line)) { Released(hashes.into_iter().map(String::from).collect()) } else { Released::default() }
    }

    pub fn hashes(&self) -> impl Iterator<Item = &String> {
        self.0.iter()
    }

    /// May bytes with this hash leave?
    pub fn allows(&self, hash: &str) -> bool {
        self.0.contains(hash)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What is released now (27 §7.3): nothing with `captions` or `ocr` off, when the stage that keeps the list does not
/// run or reads nothing. A no holds from the moment it stands in the answers, whatever the list still says (27 §7.4).
pub fn released(state: &Path, switches: &Switches) -> Released {
    if !(switches.on("captions") && switches.on("ocr")) {
        return Released::default();
    }
    let listed = std::fs::read_to_string(state.join(DIR).join(RELEASED)).map(|text| Released::read(&text)).unwrap_or_default();
    if listed.is_empty() {
        return listed;
    }
    // answers that cannot be read may hold a no
    crate::look::looks(state).map_or_else(Released::default, |looks| Released(listed.0.into_iter().filter(|hash| looks.answer(hash) != Some(false)).collect()))
}

/// May this picture leave: are its bytes, as they are now, released (27 §7.3)? A set that holds nothing touches no file.
pub fn leaves(released: &Released, v: &Vault, rel: &str) -> bool {
    !released.is_empty() && v.resolve(rel).ok().and_then(|abs| picture_hash(&abs).ok()).is_some_and(|hash| released.allows(&hash))
}

/// The record (27 §7.2): the verdict of each picture judged under this stamp, by the hash of its bytes. A record
/// with another stamp, one that cannot be read and a line that is no verdict hold nothing.
pub fn verdicts(state: &Path, stamp: &str) -> HashMap<String, Verdict> {
    verdicts_in(&record_text(state), stamp)
}

/// The same of a record's text.
pub fn verdicts_in(record: &str, stamp: &str) -> HashMap<String, Verdict> {
    let mut lines = record.lines();
    if lines.next() != Some(stamp) {
        return HashMap::new();
    }
    lines.filter_map(|line| line.split_once('\t')).filter_map(|(hash, word)| Some((hash.to_string(), Verdict::from_word(word)?))).collect()
}

/// Writes the record whole and owner-only (27 §7.2): the stamp, then a line for each hash.
pub fn keep_verdicts(state: &Path, stamp: &str, verdicts: &HashMap<String, Verdict>) -> std::io::Result<()> {
    let mut lines: Vec<String> = verdicts.iter().map(|(hash, verdict)| format!("{hash}\t{}\n", verdict.word())).collect();
    lines.sort();
    write_whole(&state.join(DIR).join(VERDICTS), format!("{stamp}\n{}", lines.concat()).as_bytes())
}

/// Writes a file of the gate whole (27 §7.2, §7.5): through a file beside it that is owner-only before it holds a byte.
pub fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = file.with_extension("tmp");
    // emptied first: one left by a crash keeps the mode it had
    std::fs::write(&tmp, b"").and_then(|_| crate::config::owner_only(&tmp, 0o600)).and_then(|_| crate::vault::write_synced(&tmp, bytes)).and_then(|_| crate::vault::retry("state_replace", || std::fs::rename(&tmp, file)))
}

const PASSWORD_TERMS: &[&str] = &[
    "password", "passwd", "passcode", "passphrase", "passkey", "pwd", "pw", "pin", "mpin", "tpin", "puk", "cvv", "cvc", "otp", "totp", "2fa", "two factor",
    "two step", "authenticator", "one time code", "verification code", "security code", "authentication code", "confirmation code", "login code",
    "sign in code", "access code", "digit code", "recovery code", "backup code", "recovery key", "setup key", "security key", "network key", "wireless key",
    "wifi key", "wi fi key", "wpa key", "recovery phrase", "seed phrase", "secret phrase", "backup phrase", "mnemonic", "secret key", "private key",
    "client secret", "app secret", "signing secret", "webhook secret", "shared secret", "api key", "access key", "ssh key", "encryption key", "signing key",
    "master key", "license key", "licence key", "product key", "activation key", "api token", "auth token", "bot token", "access token", "refresh token",
    "session token", "bearer token", "security question", "security answer",
];
const IDENTITY_TERMS: &[&str] = &[
    "passport", "driving licence", "driver licence", "drivers licence", "driver's licence", "operator licence", "operator's licence", "driving license",
    "driver license", "drivers license", "driver's license", "operator license", "operator's license", "identity card", "identity document",
    "identity number", "identification card", "identification number", "id card", "national id", "national identity", "national insurance",
    "social security", "social insurance", "ssn", "of birth", "birth date", "birthdate", "dob", "d.o.b", "nationality", "citizenship", "surname",
    "family name", "maiden name", "given name", "residence permit", "residence card", "resident card", "birth certificate", "tax id",
    "tax identification", "iban", "swift code", "ifsc", "sort code", "member id", "cardholder", "card holder", "valid thru", "valid through", "good thru",
    "good through", "expiry date", "expiration date", "date of expiry", "date of issue", "boarding pass", "booking ref", "booking reference",
    "frequent flyer", "pay to the order", "cheque", "payslip", "pay slip", "paystub", "pay stub",
];
/// What a number label names: `account number`, `Card No. 12`, `account # 12`.
const NUMBER_LABELS: &[&str] = &[
    "account", "acct", "a/c", "card", "check", "document", "employee", "id", "insurance", "licence", "license", "lic", "medicare", "member", "nhs", "payroll",
    "personal", "policy", "registration", "routing", "tax", "ni",
];
const CODE_STARTS: &[&str] = &[
    "def ", "class ", "data class ", "struct ", "enum ", "interface ", "function ", "fn ", "func ", "fun ", "import ", "package ", "namespace ", "impl ",
    "#include", "#!/", "const ", "let ", "var ", "val ", "pub ", "public ", "private ", "static ", "return ", "if (", "for (", "while (", "SELECT ", "INSERT ",
    "UPDATE ", "DELETE ", "CREATE ", "FROM ", "WHERE ", "JOIN ", "ORDER BY ", "GROUP BY ", "select ", "insert into ", "delete from ", "create table ",
    "order by ", "group by ", "RUN ", "COPY ", "WORKDIR ", "CMD ", "ENTRYPOINT ", "EXPOSE ", "ENV ", "sudo ", "git ", "npm ", "pip ", "cargo ", "curl ", "ssh ",
    "docker ", "kubectl ", "brew ", "apt ", "python ", "python3 ", "node ", "cd ", "ls ", "mkdir ", "rm ", "echo ", "export ",
];
/// First words of a line that ends with `:` (a block in Python).
const BLOCK_STARTS: &[&str] = &["if ", "elif ", "else", "for ", "while ", "try", "except", "finally", "with ", "match ", "case "];
const CODE_MARKS: &[&str] = &["=>", "->", "::", ":=", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", " = ", "()", "{}", "</", "/>", "${", "#[", "\":"];
const PROMPTS: &[&str] = &["$ ", "% ", "# ", ">"];
/// The characters of a rule printed across a page: a line made of them is no code.
const RULE_MARKS: &str = "=-_*~#. ";
/// The fewest words a text needs, the letters of a to z a real word needs, and the fewest real words.
pub const FEW_WORDS: usize = 4;
const REAL_LETTERS: usize = 3;
pub const REAL_WORDS: usize = 4;
/// The fewest and the most digits of a card number, the fewest digits of one of its groups, the fewest
/// characters of a machine-readable line, and the same letters in a row that stand for a filled-in field.
const CARD_DIGITS: std::ops::RangeInclusive<usize> = 13..=19;
const CARD_GROUP: usize = 3;
const MACHINE_LINE: usize = 20;
const SAME_LETTERS: usize = 6;
/// The ligatures a reader prints, and the letters they stand for.
const LIGATURES: [(char, &str); 5] = [('ﬀ', "ff"), ('ﬁ', "fi"), ('ﬂ', "fl"), ('ﬃ', "ffi"), ('ﬄ', "ffl")];

/// No letter and no digit directly before a term or a label.
const BEFORE: &str = r"(?:^|[^\p{L}0-9])";

/// One pattern for a list of terms: none of a letter or a digit before a term, no letter after it, a plural `s`
/// aside; a term's words parted by white space, `-` or `_`; any of the marks a reader prints for an apostrophe.
fn terms(list: &[&str]) -> Regex {
    let any: Vec<String> =
        list.iter().map(|term| term.split(' ').map(|word| regex::escape(word).replace('\'', "['’‘´`]")).collect::<Vec<_>>().join(r"[\s_-]+")).collect();
    Regex::new(&format!(r"(?i){BEFORE}(?:{})s?(?:$|[^\p{{L}}])", any.join("|"))).expect("static regex")
}

static PASSWORD: LazyLock<Regex> = LazyLock::new(|| terms(PASSWORD_TERMS));
static IDENTITY: LazyLock<Regex> = LazyLock::new(|| terms(IDENTITY_TERMS));
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| {
    let labels: Vec<String> = NUMBER_LABELS.iter().map(|label| regex::escape(label)).collect();
    let digit = r"\s*(?:[.:]|[0-9])";
    Regex::new(&format!(r"(?i){BEFORE}(?:{})(?:[.\s_-]+(?:numbers?(?:$|[^\p{{L}}])|no{digit})|[.\s_-]*#{digit})", labels.join("|"))).expect("static regex")
});
static MASKED: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?:[*•●·∙○◦] ?){4,}").expect("static regex"));
static SECRET_SHAPES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)[a-z][a-z0-9+.-]*://[^\s/:@]*:\S+@",
        r"|(?:^|[^\p{L}0-9])(?:authorization|cookie)\s*:\s*\S",
        r"|(?:^|[^\p{L}])(?:pass|pw)\s*[:=]\s*\S{6,}",
    ))
    .expect("static regex")
});
static CALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_][A-Za-z0-9_]*\(.*\)").expect("static regex"));
static DIGIT_GROUPS: LazyLock<Regex> = LazyLock::new(|| Regex::new("[0-9]+(?:[ \n–-][0-9]+)*").expect("static regex"));

fn code_line(line: &str) -> bool {
    let line = line.trim();
    if line.chars().all(|c| RULE_MARKS.contains(c)) {
        return false;
    }
    // `@State private var open` begins with `private `, read from after the words that begin with `@`
    let mut named = line;
    while let Some((_, rest)) = named.strip_prefix('@').and_then(|word| word.split_once(' ')) {
        named = rest.trim_start();
    }
    let after_prompt = PROMPTS.iter().filter_map(|prompt| line.find(prompt).map(|at| (at, &line[at + prompt.len()..]))).min_by_key(|found| found.0);
    let starts = |from: &str| CODE_STARTS.iter().any(|start| from.starts_with(start));
    let typed = |prompt: &str| line.strip_prefix(prompt).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()));
    line.strip_suffix(',').unwrap_or(line).ends_with([';', '{', '}'])
        || line.starts_with('}')
        || line == "end"
        || starts(named)
        || after_prompt.is_some_and(|(_, rest)| starts(rest.trim_start()))
        || typed("$ ")
        || typed("% ")
        || (line.ends_with(':') && BLOCK_STARTS.iter().any(|start| line.starts_with(start)))
        || (line.starts_with("at ") && line.ends_with(')'))
        || CODE_MARKS.iter().any(|mark| line.contains(mark))
        || CALL.is_match(&line.replace("(s)", ""))
}

fn machine_readable(line: &str) -> bool {
    let line = line.trim();
    line.len() >= MACHINE_LINE && line.contains("<<") && line.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '<' || c == ' ')
}

/// Six or more of one same letter in a row: what a reader prints for the dots of a filled-in field.
fn same_letters(text: &str) -> bool {
    text.as_bytes().windows(SAME_LETTERS).any(|run| run[0].is_ascii_alphabetic() && run.iter().all(|&byte| byte == run[0]))
}

fn luhn(digits: &[u32]) -> bool {
    let doubled = |digit: u32| if digit > 4 { digit * 2 - 9 } else { digit * 2 };
    digits.iter().rev().enumerate().map(|(place, &digit)| if place % 2 == 1 { doubled(digit) } else { digit }).sum::<u32>() % 10 == 0
}

/// 13 to 19 digits that pass the Luhn check: whole groups of three or more digits, one after another.
fn card_number(text: &str) -> bool {
    DIGIT_GROUPS.find_iter(text).any(|run| {
        let groups: Vec<&str> = run.as_str().split([' ', '\n', '–', '-']).collect();
        (0..groups.len()).any(|first| {
            let mut digits: Vec<u32> = Vec::new();
            for group in &groups[first..] {
                digits.extend(group.chars().filter_map(|c| c.to_digit(10)));
                if group.len() < CARD_GROUP || digits.len() > *CARD_DIGITS.end() {
                    break;
                }
                if CARD_DIGITS.contains(&digits.len()) && luhn(&digits) {
                    return true;
                }
            }
            false
        })
    })
}

/// How many words a text has and how many of them are real words (27 §7.1).
pub fn word_counts(text: &str) -> (usize, usize) {
    let all = words(text);
    let real = all.iter().filter(|word| word.chars().filter(char::is_ascii_alphabetic).count() >= REAL_LETTERS).count();
    (all.len(), real)
}

/// Rules 6 and 7 of 27 §7.1: the reason a text holds too little that was really read, if it does.
pub fn unread(text: &str) -> Option<Reason> {
    let (all, real) = word_counts(text);
    if all < FEW_WORDS {
        Some(Reason::TooFewWords)
    } else if real < REAL_WORDS || real * 2 < all {
        Some(Reason::NotRead)
    } else {
        None
    }
}

/// verdict(text, cut) (27 §7.1): clear, or held with the first reason that holds. The text is one that 33 §1
/// shaped: its line ends are `\n`.
pub fn verdict(text: &str, cut: bool) -> Verdict {
    // shortcut: the lists of terms are English, so a text in another language is cleared by lists that do not know its words; add that language's lists once the reader is told to read it
    // a reader prints `fi` and its kin as one character, which no list knows
    let text = &LIGATURES.iter().fold(text.to_string(), |text, (one, letters)| text.replace(*one, letters));
    // a word a line end broke in two (`pass-` and `word`) is one word to the lists of terms
    let joined: String = text.lines().map(|line| line.trim_end().strip_suffix('-').map_or_else(|| format!("{line}\n"), str::to_string)).collect();
    let term = |list: &Regex| list.is_match(text) || list.is_match(&joined);
    let held = if crate::redact::sensitive(text) || SECRET_SHAPES.is_match(text) {
        Some(Reason::Secret)
    } else if text.lines().filter(|line| code_line(line)).count() >= 2 {
        Some(Reason::Code)
    } else if term(&PASSWORD) || MASKED.is_match(text) || same_letters(text) {
        Some(Reason::PasswordField)
    } else if term(&IDENTITY) || term(&NUMBERED) || text.lines().any(machine_readable) {
        Some(Reason::IdentityOrPayment)
    } else if card_number(text) {
        Some(Reason::CardNumber)
    } else {
        unread(text).or(cut.then_some(Reason::Cut))
    };
    held.map_or(Verdict::Clear, Verdict::Held)
}
