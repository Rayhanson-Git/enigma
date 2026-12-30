//! Bounded reads (22 §4): a note's unit at an anchor, or any note from an offset, at most 8,000 characters.
use crate::error::Result;
use crate::vault::Vault;

pub const LIMIT: usize = 8000;

/// (letter, number) of an anchor's unit name: `t12` → ('t', 12); `head` → none.
fn numbered(anchor: &str) -> Option<(char, u64)> {
    let mut c = anchor.chars();
    let letter = c.next()?;
    c.as_str().split('~').next()?.parse().ok().map(|n| (letter, n))
}

/// A unit: its anchor and its byte range in the note.
type Unit = (String, usize, usize);

/// The unit an anchor names, or the nearest earlier one with a note saying so (22 §4).
fn resolve<'a>(units: &'a [Unit], asked: &str) -> Option<(&'a Unit, Option<String>)> {
    let base = asked.split('.').next().unwrap_or(asked);
    if let Some(u) = units.iter().find(|u| u.0 == base) {
        return Some((u, None));
    }
    let earlier = numbered(base).and_then(|(letter, n)| {
        units.iter().filter(|u| numbered(&u.0).is_some_and(|(l, m)| l == letter && m < n)).max_by_key(|u| numbered(&u.0).map(|x| x.1))
    });
    let shown = earlier.or_else(|| units.first())?;
    Some((shown, Some(format!("[anchor {asked} is not in this note; showing {}]", shown.0))))
}

/// At most LIMIT characters of `text` from `offset`, with the truncation line when more follows.
fn window(text: &str, offset: usize) -> String {
    let rest: Vec<char> = text.chars().skip(offset).collect();
    if rest.len() <= LIMIT {
        return rest.into_iter().collect();
    }
    let head: String = rest[..LIMIT].iter().collect();
    let keep = match head.rfind('\n') {
        Some(i) if head[..i + 1].chars().count() >= LIMIT / 2 => head[..i + 1].chars().count(),
        _ => LIMIT,
    };
    let shown: String = rest[..keep].iter().collect();
    // the text is everything before the last line, so a cut at a line end keeps that line end
    format!("{shown}\n[truncated: {} more characters; next offset {}]", rest.len() - keep, offset + keep)
}

/// read_note(path, anchor, offset) (22 §4).
pub fn read(v: &Vault, path: &str, anchor: Option<&str>, offset: Option<i64>) -> Result<String> {
    read_in(v, None, path, anchor, offset)
}

/// read_note where the state folder is known: a document's unit comes from the passage store (32 §7).
pub fn read_in(v: &Vault, state: Option<&std::path::Path>, path: &str, anchor: Option<&str>, offset: Option<i64>) -> Result<String> {
    let (path, anchor) = match (anchor, path.rsplit_once('#')) {
        (None, Some((p, a))) if !v.resolve(path).is_ok_and(|f| f.is_file()) => (p, Some(a)),
        _ => (path, anchor.filter(|a| !a.is_empty())),
    };
    let offset = offset.map(|o| o.max(0) as usize);
    if let (Some(state), Some(asked)) = (state, anchor)
        && let Some(unit) = crate::lane::document_read(&v.root, state, path, asked)
    {
        return Ok(window(&unit, offset.unwrap_or(0)));
    }
    let text = v.read(path)?;
    let Some(asked) = anchor else {
        return Ok(match offset {
            None => text,
            Some(o) => window(&text, o),
        });
    };
    let units = crate::passages::raw_units(path, &text, crate::night_embed::MAX_CHARS);
    let Some(((_, a, b), note)) = resolve(&units, asked) else {
        return Ok(format!("[anchor {asked} is not in this note; showing the whole note]\n{}", window(&text, offset.unwrap_or(0))));
    };
    let unit = text[*a..*b].trim_end();
    let body = window(unit, offset.unwrap_or(0));
    Ok(match note {
        Some(n) => format!("{n}\n{body}"),
        None => body,
    })
}
