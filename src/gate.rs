//! The upload gate (27 §7): a picture leaves the Mac only when cleared; a picture that was not judged is held.
use crate::picture_text::words;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

pub const DIR: &str = "gate";
pub const CLEARED: &str = "cleared.txt";
/// The number of the rules of 27 §7.1; any change to them raises it.
pub const RULES: &str = "1";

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
/// Common words that English has and other languages written in these letters mostly do not: a text that was
/// really read, and that the English lists can judge, holds some of them.
const COMMON_WORDS: &[&str] = &[
    "the", "and", "you", "your", "with", "this", "that", "from", "are", "not", "our", "can", "they", "their", "there", "what", "when", "which", "been", "were",
    "would", "about", "its", "it", "to", "if", "my", "be", "up", "one", "who", "how", "why", "out", "new", "get", "off", "now", "any", "may", "she", "him",
    "them", "then", "than", "these", "those", "some", "only", "other", "each", "into", "after", "before", "because", "should", "could", "where", "here", "more",
    "most", "just", "like",
];
/// The fewest words a text needs, the letters of a to z a real word needs, the fewest real words, and one common
/// word in how many words.
pub const FEW_WORDS: usize = 4;
const REAL_LETTERS: usize = 3;
pub const REAL_WORDS: usize = 4;
pub const COMMON_ONE_IN: usize = 15;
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

/// How many words a text has, how many of them are real words, and how many are common words (27 §7.1).
pub fn word_counts(text: &str) -> (usize, usize, usize) {
    let all = words(text);
    // shortcut: real and common words are English, so a text in another language is held, not judged; add that language's lists once the reader is told to read it
    let real = all.iter().filter(|word| word.chars().filter(char::is_ascii_alphabetic).count() >= REAL_LETTERS).count();
    let common = all.iter().filter(|word| COMMON_WORDS.contains(&word.trim_matches(|c: char| !c.is_alphanumeric()).to_ascii_lowercase().as_str())).count();
    (all.len(), real, common)
}

/// Rules 6 and 7 of 27 §7.1: the reason a text holds too little that was really read, if it does.
pub fn unread(text: &str) -> Option<Reason> {
    let (all, real, common) = word_counts(text);
    if all < FEW_WORDS {
        Some(Reason::TooFewWords)
    } else if real < REAL_WORDS || real * 2 < all || common * COMMON_ONE_IN < all {
        Some(Reason::NotRead)
    } else {
        None
    }
}

/// verdict(text, cut) (27 §7.1): clear, or held with the first reason that holds. The text is one that 33 §1
/// shaped: its line ends are `\n`.
pub fn verdict(text: &str, cut: bool) -> Verdict {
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

/// Has the gate cleared this picture? Read from `gate/cleared.txt` in the state folder, one vault path a line.
pub fn cleared(state: &Path, file: &str) -> bool {
    std::fs::read_to_string(state.join(DIR).join(CLEARED)).is_ok_and(|t| t.lines().any(|l| l.trim() == file))
}
