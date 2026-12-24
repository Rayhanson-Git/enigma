//! Redaction (27 §1): secrets are stripped before text leaves for Codex; a note that had any is sensitive.
use regex::{Captures, Regex};
use std::sync::LazyLock;

/// The number of the rules of 27 §1; any change to them raises it. The upload gate's record is stamped with it.
pub const RULES: &str = "3";
const MARK: &str = "[redacted]";

static WHOLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----",
        r"|\bAKIA[0-9A-Z]{16}\b",
        r"|\bgh[pousr]_\w{30,}",
        r"|\bsk-(?:ant-)?[\w-]{20,}",
        r"|\bxox[abprs]-[\w-]{10,}",
        r"|\bAIza[\w-]{35}",
        r"|\beyJ[\w-]{10,}\.[\w-]{10,}\.[\w-]{10,}",
        r"|\bBearer\s+[\w.~+/-]{20,}=*",
    ))
    .expect("static regex")
});

// white space on a line: every white space but CR and LF, which alone end a line
macro_rules! h {
    () => {
        r"[^\S\r\n]"
    };
}
// a run that ends in `:` or `=` and has more after it on its line is a name: its value goes with it, to the line's end
macro_rules! glued {
    () => {
        concat!(r"(?:[^\s,;]*[:=]", h!(), r"+[^\r\n]+|[^\s,;]*)")
    };
}
// a value in quotes is taken whole with what is glued to it, so it never keeps less than the unquoted run would,
// and quotes too short for that reading fall to the unquoted run, quotes counted: over-redacting is the safe side
macro_rules! quoted {
    () => {
        concat!(r#""[^"\n]{6,}""#, glued!(), r"|'[^'\n]{6,}'", glued!())
    };
}
macro_rules! value {
    () => {
        concat!(quoted!(), r"|[^\s,;]{5,}[:=]", h!(), r"+[^\r\n]+|[^\s,;]{6,}")
    };
}

// no word boundary before the label: `_` is a word character (DB_PASSWORD), and names run together (clientSecret)
macro_rules! label {
    () => {
        r#"(?i)((?:password|passwd|pwd|secret|token|api[ _-]?key)(?:[_-][a-z0-9]+)*["']?\s*[:=]\s*)("#
    };
}
static LABELLED: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(label!(), value!(), ")")).expect("static regex"));

// the label rule in its first form, the value being the first run only. It is read beside `LABELLED`: a name's
// line can take a second label with it, and that label's value on the next line still has to go
static FIRST_FORM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(label!(), r#""[^"\n]{6,}"[^\s,;]*|'[^'\n]{6,}'[^\s,;]*|[^\s,;]{6,})"#)).expect("static regex")
});

// `pass` alone is an everyday word (`First pass: outline`): it is a label after `_`, or before a value in quotes
static SHORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(r#"(?i)((?:(?:^|[^\p{L}])pw|_pass)["']?"#, h!(), "*[:=]", h!(), "*)(", value!(), ")")).expect("static regex")
});

static SHORT_QUOTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(concat!(r#"(?i)((?:pass|pw)["']?"#, h!(), "*[:=]", h!(), "*)(", quoted!(), ")")).expect("static regex"));

// the first branch has no group 2: digits and then `/`, `?` or `#` after the colon are a port, and the link stays
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[a-z][a-z0-9+.-]*://[^\s/:@]*:[0-9]{1,5}[/?#]|([a-z][a-z0-9+.-]*://[^\s/:@]*:)(\S+)(@)").expect("static regex")
});

// no `<`, `$` or `{` at the start: a placeholder is no value
static AUTHORIZATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)(authorization["']?"#,
        h!(),
        "*[:=]",
        h!(),
        r#"*["']?(?:basic|bearer|negotiate|ntlm|token)"#,
        h!(),
        r#"+)([^\s"',;<${][^\s"',;]{5,})"#,
    ))
    .expect("static regex")
});

static COOKIE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(r#"(?i)(cookie["']?"#, h!(), "*[:=]", h!(), r#"*["']?)([\w.-]+=[^\r\n]*)"#)).expect("static regex")
});

const QUOTES: [char; 2] = ['"', '\''];
// far above what text needs: every replacement leaves one unmarked value fewer, and two or three passes settle it
const PASSES: usize = 16;

/// redact(text) → (text, how many secrets were replaced).
pub fn redact(text: &str) -> (String, usize) {
    // a mark can complete a shape that an earlier rule reads (`https://token:[redacted]@host`), so the rules run
    // on their own output until a pass replaces nothing: redacting a redacted text changes nothing
    let (mut text, mut n) = (text.to_string(), 0);
    for _ in 0..PASSES {
        let (next, replaced) = pass(&text);
        if replaced == 0 {
            break;
        }
        (text, n) = (next, n + replaced);
    }
    (text, n)
}

fn pass(text: &str) -> (String, usize) {
    let mut n = 0;
    let whole = WHOLE
        .replace_all(text, |_: &Captures| {
            n += 1;
            MARK.to_string()
        })
        .into_owned();
    // what either form of the label rule takes is replaced, as one mark where the two overlap
    let mut spans: Vec<_> = [&*LABELLED, &*FIRST_FORM]
        .iter()
        .flat_map(|rule| rule.captures_iter(&whole).filter_map(|c| c.get(2)))
        .filter(|value| value.as_str().trim_matches(QUOTES) != MARK)
        .map(|value| value.range())
        .collect();
    spans.sort_by_key(|span| span.start);
    let (mut labelled, mut at) = (String::new(), 0);
    for span in spans {
        if span.start >= at {
            labelled.push_str(&whole[at..span.start]);
            labelled.push_str(MARK);
            n += 1;
        }
        at = at.max(span.end);
    }
    labelled.push_str(&whole[at..]);
    // each rule keeps group 1, replaces group 2 and keeps group 3; a value that is the mark already is not counted again
    let rules: [&Regex; 5] = [&SHORT, &SHORT_QUOTED, &LINK, &AUTHORIZATION, &COOKIE];
    let out = rules.iter().fold(labelled, |text, rule| {
        rule.replace_all(&text, |c: &Captures| match c.get(2).map(|value| value.as_str()) {
            // after `Basic` or `Token` a word in small letters is a word (`Basic coverage`), not a value
            Some(value) if std::ptr::eq(*rule, &*AUTHORIZATION) && value.chars().all(|c| c.is_ascii_lowercase()) => c[0].to_string(),
            Some(value) if value.trim_matches(QUOTES) != MARK => {
                n += 1;
                format!("{}{MARK}{}", &c[1], c.get(3).map_or("", |m| m.as_str()))
            }
            _ => c[0].to_string(),
        })
        .into_owned()
    });
    (out, n)
}

pub fn sensitive(text: &str) -> bool {
    redact(text).1 > 0
}
