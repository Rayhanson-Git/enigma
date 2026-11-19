//! Redaction (27 §1): secrets are stripped before text leaves for Codex; a note that had any is sensitive.
use regex::{Captures, Regex};
use std::sync::LazyLock;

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

// `_` is a word character, so a label inside DB_PASSWORD has no \b before it; a quoted value is taken whole
static LABELLED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)((?:\b|_)(?:password|passwd|pwd|secret|token|api[ _-]?key)(?:[_-][a-z0-9]+)*)(["']?\s*[:=]\s*)("[^"\n]{6,}"|'[^'\n]{6,}'|[^\s,;]{6,})"#)
        .expect("static regex")
});

/// redact(text) → (text, how many secrets were replaced).
pub fn redact(text: &str) -> (String, usize) {
    let mut n = 0;
    let first = WHOLE.replace_all(text, |_: &Captures| {
        n += 1;
        MARK.to_string()
    });
    let out = LABELLED
        .replace_all(&first, |c: &Captures| {
            if c[3].trim_matches(['"', '\'']) == MARK {
                return c[0].to_string();
            }
            n += 1;
            format!("{}{}{MARK}", &c[1], &c[2])
        })
        .into_owned();
    (out, n)
}

pub fn sensitive(text: &str) -> bool {
    redact(text).1 > 0
}
