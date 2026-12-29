//! The time a question names (39 §1): one window of whole days, or nothing. Pure: it reads no clock.
use jiff::{ToSpan, civil::Date};
use regex::Regex;
use std::sync::LazyLock;

/// The days a question names, both ends inside, and the words they were read from (small letters, single spaces).
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub first: Date,
    pub last: Date,
    pub words: String,
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const NUMBERS: [&str; 12] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

fn pattern(text: &str) -> Regex {
    let text = text.replace("{months}", &MONTHS.join("|")).replace("{numbers}", &NUMBERS.join("|"));
    Regex::new(&format!("(?i){text}")).expect("valid pattern")
}

/// Every form of rule 1. A month's bare name matches too, so that the rules around it can be seen; it gives nothing.
static PHRASE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"\b(?:(?<day>today|yesterday)|(?<which>this|last)\s+(?<period>week|month|year)|(?<weekend>last\s+weekend)|(?<n>[1-9][0-9]?|{numbers}|an?(?:\s+couple(?:\s+of)?|\s+few)?)\s+(?<unit>day|week|month)s?\s+ago|(?<monday>since\s+monday)|(?<within>in\s+(?:mid-)?)?(?<month>{months})(?:(?:\s*,\s*|\s+of\s+|\s+)(?<year>[1-9][0-9]{3}))?)\b",
    )
});

const PLACING: &str = r"(?:(?:the|very|about|around|roughly|exactly|just|back|some\s?time|early|late|(?:start|beginning|middle|end)\s+of)\s+|mid(?:-|\s+))*$";
/// Rule 3: the words that open an end, before a phrase; those that do it for `ago` only; and those after a phrase.
static OPEN: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\b(?:before|after|since|until|till|up\s+to|prior\s+to)\s+{PLACING}")));
static BOUND: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\b(?:(?:more|less|longer|fewer)\s+than|over|under|at\s+least|at\s+most)\s+{PLACING}")));
static ONWARD: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+onwards?\b"));
/// Rule 4: what makes a phrase part of something else. First the ends of a range, for every phrase.
static ENDS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:from\b[^.?!;]*\b(?:to|through)|between\b[^.?!;]*\band)\s+(?:the\s+)?$"));
static STARTS: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\b(?:from|between)\s+{PLACING}")));
static GOES_ON: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?:(?:to|through|and)\b|-|–|—)"));
static YEARS_BEFORE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\byears?\s+ago\s*,?\s*$"));
static YEARS_AFTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*,?\s*(?:[0-9]+|{numbers}|an?(?:\s+couple(?:\s+of)?|\s+few)?)\s+years?\s+ago\b"));
/// Then a unit, a number, and a month or a Monday.
static OWNED: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:the|my|your|his|her|its|our|their)\s+(?:very\s+)?$"));
static OF: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+of\b"));
static COUNTED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?:\b(?:half|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand)\s+(?:and\s+)?|\b(?:[0-9]+|{numbers}|an?|couple|few)(?:\s+(?:of\s+)?(?:day|week|month|year)s?)?\s*(?:\b(?:or|to|and)|-|–)\s*|[0-9][.,])$")
});
static DAY_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\b(?:[0-9]{1,2}(?:st|nd|rd|th)?|(?:(?:twenty|thirty)[-\s])?(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|(?:thir|four|fif|six|seven|eigh|nine)teenth|twentieth|thirtieth))\s+(?:of\s+)?$")
});
static DAY_AFTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+(?:of\s+)?(?:the\s+)?['’]?[0-9]"));
static NEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*,?\s*(?:of\s+)?next\b"));
const JOINED: &str = r"\s*(?:\b(?:or|and|to|through|until|till)\b|[,&\-–—])\s*(?:(?:or|and)\s+)?(?:in\s+)?";
static MONTH_BEFORE: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"\b(?:{{months}})(?:(?:\s*,\s*|\s+of\s+|\s+)[0-9]{{4}})?{JOINED}$")));
static MONTH_AFTER: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^{JOINED}(?:{{months}}|[1-9][0-9]{{3}})\b")));

/// How far around a phrase the rules look: more than any of their words need, and never the whole question.
const AROUND: usize = 80;

/// The text with what stands inside quotation marks put out, every run of white space one space, and the old long s an s.
fn plain(text: &str) -> String {
    let chars: Vec<char> = text.chars().map(|c| if c.is_whitespace() { ' ' } else if c == 'ſ' { 's' } else { c }).collect();
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    let mut out = String::with_capacity(text.len());
    let mut unclosed: Vec<char> = vec![]; // opening marks with no closing one after them: not looked for twice
    let mut next = 0;
    while let Some(&c) = chars.get(next) {
        let closing: &[char] = match c {
            '"' | '`' => &chars[next..=next],
            '“' => &['”'],
            '„' => &['“', '”'],
            '«' => &['»'],
            '»' => &['«'],
            // an apostrophe: not after a letter (it's) and not before a number (the '90s)
            '‘' | '\'' if !word(next.checked_sub(1).and_then(|i| chars.get(i))) && !chars.get(next + 1).is_some_and(char::is_ascii_digit) => {
                if c == '‘' { &['’'] } else { &['\''] }
            }
            _ => &[],
        };
        let mut end = None;
        if !closing.is_empty() && !unclosed.contains(&c) {
            // one inside a word closes nothing
            end = (next + 1..chars.len()).find(|i| closing.contains(&chars[*i]) && !(matches!(chars[*i], '\'' | '’') && word(chars.get(i + 1))));
            if end.is_none() {
                unclosed.push(c);
            }
        }
        if let Some(end) = end {
            out.push('\0');
            next = end + 1;
        } else {
            if c != ' ' || !out.ends_with(' ') {
                out.push(c);
            }
            next += 1;
        }
    }
    out
}

fn tail(text: &str) -> &str {
    &text[text.char_indices().rev().take(AROUND).last().map_or(text.len(), |(i, _)| i)..]
}

fn head(text: &str) -> &str {
    &text[..text.char_indices().nth(AROUND).map_or(text.len(), |(i, _)| i)]
}

/// Does the phrase stand as words of its own (rule 2): not in a path, a file name, an address or a longer word?
fn apart(before: &str, after: &str, month: bool) -> bool {
    let joins = |c: char| matches!(c, '-' | '_' | '/' | '\\' | '@' | '#' | '\'' | '’' | '+' | '=') || c == '.' && !before.ends_with("..");
    let mid = month && before.to_lowercase().ends_with("mid-");
    let mut rest = after.chars();
    let follows = match rest.next() {
        Some('.') => rest.next().is_some_and(char::is_alphanumeric),
        Some('-' | '_' | '/' | '\\' | '@' | '=') => true,
        _ => false,
    };
    (mid || !before.chars().next_back().is_some_and(joins)) && !follows
}

fn month_of(day: Date, back: i32) -> Option<(Date, Date)> {
    let first = day.first_of_month().checked_sub(back.months()).ok()?;
    Some((first, first.last_of_month()))
}

/// read(question, today) (39 §1).
pub fn read(question: &str, today: Date) -> Option<Window> {
    let text = plain(question);
    let monday = today.checked_sub(i32::from(today.weekday().to_monday_zero_offset()).days()).ok()?;
    let week = |back: i32| Some((monday.checked_sub((7 * back).days()).ok()?, monday.checked_sub((7 * back - 6).days()).ok()?));
    let mut found: Option<Window> = None;
    for m in PHRASE.captures_iter(&text) {
        let whole = m.get(0).expect("the whole match");
        let (before, after) = (tail(&text[..whole.start()]), head(&text[whole.end()..]));
        let has = |name: &str| m.name(name).map(|g| g.as_str().to_lowercase());
        let month = has("month");
        if month.is_some() && m.name("within").is_none() && m.name("year").is_none() || !apart(before, after, month.is_some()) {
            continue;
        }
        let ago = m.name("n").is_some();
        if OPEN.is_match(before) || ONWARD.is_match(after) || ago && BOUND.is_match(before) {
            return None; // rule 3
        }
        if ENDS.is_match(before) || STARTS.is_match(before) && GOES_ON.is_match(after) || YEARS_BEFORE.is_match(before) || YEARS_AFTER.is_match(after) {
            continue;
        }
        let days = if let Some(day) = has("day") {
            let day = if day == "today" { today } else { today.yesterday().ok()? };
            Some((day, day))
        } else if m.name("monday").is_some() {
            if DAY_AFTER.is_match(after) {
                continue;
            }
            Some((if today == monday { week(1)?.0 } else { monday }, today))
        } else if m.name("weekend").is_some() {
            if OF.is_match(after) || OWNED.is_match(before) {
                continue;
            }
            let (_, sunday) = week(1)?;
            Some((sunday.yesterday().ok()?, sunday))
        } else if let (Some(which), Some(period)) = (has("which"), has("period")) {
            if OF.is_match(after) || which == "last" && OWNED.is_match(before) {
                continue;
            }
            let back = i32::from(which == "last");
            match period.as_str() {
                "week" => week(back),
                "month" => month_of(today, back),
                _ => today.first_of_year().checked_sub(back.years()).ok().map(|first| (first, first.last_of_year())),
            }
        } else if let (Some(n), Some(unit)) = (has("n"), has("unit")) {
            if COUNTED.is_match(before) {
                continue;
            }
            let n = match n.as_str() {
                a if a.contains("couple") => 2,
                a if a.contains("few") => 3,
                "a" | "an" => 1,
                digits if digits.starts_with(|c: char| c.is_ascii_digit()) => digits.parse().ok()?,
                word => 1 + NUMBERS.iter().position(|w| *w == word)? as i32,
            };
            match unit.as_str() {
                "day" => today.checked_sub(n.days()).ok().map(|day| (day, day)),
                "week" => week(n),
                _ => month_of(today, n),
            }
        } else {
            let number = 1 + MONTHS.iter().position(|name| Some(*name) == month.as_deref())? as i8;
            let dated = m.name("within").is_none() && DAY_BEFORE.is_match(before) || m.name("year").is_none() && DAY_AFTER.is_match(after);
            if dated || NEXT.is_match(after) || MONTH_BEFORE.is_match(before) || MONTH_AFTER.is_match(after) {
                continue;
            }
            let year = match has("year") {
                Some(year) => year.parse().ok()?,
                None => today.year() - i16::from(number > today.month()),
            };
            Date::new(year, number, 1).ok().filter(|first| *first <= today).map(|first| (first, first.last_of_month()))
        };
        let Some((first, last)) = days else { continue };
        let last = last.min(today); // a memory holds nothing from the future
        match &found {
            Some(one) if (one.first, one.last) != (first, last) => return None, // rule 5
            Some(_) => {}
            None => {
                let words = whole.as_str().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
                found = Some(Window { first, last, words });
            }
        }
    }
    found
}
