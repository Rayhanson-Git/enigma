//! A profile that keeps itself current (28): the nightly focus, proposals that wait seven nights, second ratings.
use crate::error::{Error, Kind, Result};
use crate::extractor::Complete;
use crate::switches::Switches;
use crate::vault::Vault;
use jiff::ToSpan;
use jiff::civil::{Date, DateTime};
use serde_json::{Value, json};
use std::path::Path;

const HEADING: &str = "## Current focus";
const FOCUS_CAP: usize = 1200;
const SHRINK: f64 = 0.20;
const WAIT_DAYS: i64 = 7;
const PROPOSALS: &str = "proposals.json";
const DEFAULT_TIMEBOUND: [&str; 2] = ["What he is building", "Current focus"];

/// 31 §5: at most this many checked edits a night, each new line at most this long.
const EDITS: usize = 3;
const LINE_CAP: usize = 240;
const REFERENCE: &str = "reference.md";

pub const EDITS_PROMPT: &str = "From the notes below, propose at most 3 small edits to the owner's current focus (the section '## Current focus' of the profile). If a note shows that another line of the profile is out of date, propose its replacement. Reply with ONLY a JSON object: {\"edits\": [{\"op\": \"add\" or \"remove\" or \"replace\", \"old\": \"<a whole line of the current focus, for remove and replace>\", \"new\": \"<one short line, for add and replace>\", \"source\": \"<the vault path that shows it>\"}], \"proposals\": [{\"old\": \"<a whole line of the profile>\", \"new\": \"<its replacement>\", \"source\": \"<the vault path that shows it>\"}]}.\n";

pub const PROMPT: &str = "From the notes below, write the owner's current focus as at most 5 short lines. If a note shows that a line of the profile is out of date, propose its replacement. Reply with ONLY a JSON object: {\"focus\": [\"<line>\"], \"proposals\": [{\"old\": \"<a whole line of the profile>\", \"new\": \"<its replacement>\", \"source\": \"<the vault path that shows it>\"}]}.\n";

fn dir(state: &Path) -> std::path::PathBuf {
    state.join("profile")
}

fn keep_history(state: &Path, old: &str, now: &DateTime) -> Result<()> {
    let h = dir(state).join("history");
    std::fs::create_dir_all(&h).map_err(|e| Error::io(&e, &h))?;
    let stamp = now.strftime("%Y%m%d-%H%M%S");
    let mut f = h.join(format!("personal-{stamp}.md"));
    // 28 §1: a refresh and an apply on the same night share `now`; each keeps its own build
    for n in 2.. {
        if !f.exists() {
            break;
        }
        f = h.join(format!("personal-{stamp}-{n}.md"));
    }
    std::fs::write(&f, old).map_err(|e| Error::io(&e, &f))
}

/// Does the text end with a line break (00 §3.2)?
fn ended(s: &str) -> bool {
    crate::text::without_end(s).len() < s.len()
}

/// Does the text hold a line break of 00 §3.2? The section is read in those lines, so an item is checked by them too.
fn breaks(s: &str) -> bool {
    s.chars().any(crate::text::is_line_break)
}

/// The Current focus section (28 §1) → where its heading starts, where its body starts and where it ends. The
/// heading is a line that reads `## Current focus`, never that text inside another line; the section ends at the
/// next line that starts `## `. Lines are those of 00 §3.2, so a heading after a lone carriage return is one too.
fn section(profile: &str) -> Option<(usize, usize, usize)> {
    let (mut at, mut found) = (0, None);
    for l in crate::text::split_keep_ends(profile) {
        match found {
            None if crate::text::without_end(l).trim_end() == HEADING => found = Some((at, at + l.len())),
            Some((heading, body)) if l.starts_with("## ") => return Some((heading, body, at)),
            _ => {}
        }
        at += l.len();
    }
    found.map(|(heading, body)| (heading, body, profile.len()))
}

/// The profile with its Current focus section replaced (or appended) → (it, the lines written).
/// 28 §1: an empty entry or one with a line break is skipped, so the reply can never add a section.
pub fn with_focus(profile: &str, lines: &[String]) -> (String, usize) {
    let mut focus = String::new();
    let mut n = 0;
    for l in lines.iter().map(|l| l.trim().trim_start_matches("- ")).filter(|l| !l.trim().is_empty() && !breaks(l)).take(5) {
        if focus.chars().count() + l.chars().count() + 3 > FOCUS_CAP {
            break;
        }
        focus.push_str(&format!("- {l}\n"));
        n += 1;
    }
    let focus = format!("{HEADING}\n{focus}");
    let built = match section(profile) {
        Some((at, _, end)) => format!("{}{focus}{}", &profile[..at], &profile[end..]),
        None => format!("{}\n\n{focus}", profile.trim_end()),
    };
    (built, n)
}

/// A focus line compared without surrounding spaces and a leading list mark (31 §5).
fn plain(line: &str) -> &str {
    let t = line.trim();
    t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).unwrap_or(t).trim()
}

/// The Current focus section's body as raw lines, and where it starts and ends in the profile.
fn focus_body(profile: &str) -> Option<(usize, usize, Vec<String>)> {
    let (_, start, end) = section(profile)?;
    Some((start, end, crate::text::split_keep_ends(&profile[start..end]).into_iter().map(String::from).collect()))
}

/// The owner published `text` (31 §5): pinned as the reference while checked edits are on, else no reference.
pub fn owner_published(state: &Path, text: &str) -> Result<()> {
    if Switches::load(state).on("focus_edits") {
        return pin_reference(state, text);
    }
    match std::fs::remove_file(dir(state).join(REFERENCE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&e, &dir(state).join(REFERENCE))),
        _ => Ok(()),
    }
}

/// pin_reference(state, text) (31 §5): the profile as the owner published it; checked edits never shrink below 80% of it.
pub fn pin_reference(state: &Path, text: &str) -> Result<()> {
    std::fs::create_dir_all(dir(state)).map_err(|e| Error::io(&e, &dir(state)))?;
    let f = dir(state).join(REFERENCE);
    std::fs::write(&f, text).and_then(|_| crate::config::owner_only(&f, 0o600)).map_err(|e| Error::io(&e, &f))
}

/// The pinned reference (31 §5); None when there is none. One that cannot be read is an error, never taken for none.
fn reference(state: &Path) -> Result<Option<String>> {
    let f = dir(state).join(REFERENCE);
    match std::fs::read_to_string(&f) {
        Ok(r) => Ok(Some(r)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(&e, &f)),
    }
}

/// The checked edits of one night applied to the focus (31 §5) → (the new profile, one notice per applied edit).
/// Untouched lines keep their bytes; an added or replacing line is written `- {new}`.
fn checked_edits(v: &Vault, profile: &str, edits: &[Value], today: Date) -> (String, Vec<String>) {
    let Some((start, end, mut lines)) = focus_body(profile) else { return (profile.to_string(), vec![]) };
    let mut notices = vec![];
    let size = |l: &[String]| {
        let content: Vec<&str> = l.iter().map(|x| plain(x)).filter(|x| !x.is_empty()).collect();
        (content.len(), content.iter().map(|x| x.chars().count() + 3).sum::<usize>())
    };
    // 31 §5: only growth past a limit is refused, so a focus published over one can still shrink
    let past = |got: usize, was: usize, cap: usize| got > cap && got > was;
    for e in edits.iter().take(EDITS) {
        let text = |k: &str| e[k].as_str().map(str::trim).filter(|s| !s.is_empty() && !breaks(s));
        let (old, new, source) = (text("old").map(plain), text("new").map(plain).filter(|n| !n.is_empty() && n.chars().count() <= LINE_CAP), text("source"));
        let Some(source) = source.filter(|s| approved(v, s)) else { continue };
        let mut next = lines.clone();
        let find = |l: &[String], o: &str| l.iter().position(|x| !plain(x).is_empty() && plain(x) == o);
        let done = match (e["op"].as_str(), old, new) {
            (Some("add"), _, Some(n)) => {
                // after the last non-empty line, so the section's blank lines stay where they are
                let after = next.iter().rposition(|x| !plain(x).is_empty()).map_or(0, |i| i + 1);
                // the profile's last line may lack its line break: the new item goes on a line of its own
                if let Some(last) = after.checked_sub(1).map(|i| &mut next[i]).filter(|l| !ended(l)) {
                    last.push('\n');
                }
                next.insert(after, format!("- {n}\n"));
                true
            }
            (Some("remove"), Some(o), _) => find(&next, o).map(|i| next.remove(i)).is_some(),
            (Some("replace"), Some(o), Some(n)) => find(&next, o).map(|i| next[i] = format!("- {n}\n")).is_some(),
            _ => false,
        };
        let (was, got) = (size(&lines), size(&next));
        if done && !past(got.0, was.0, 5) && !past(got.1, was.1, FOCUS_CAP) {
            notices.push(format!("{today} focus {}: \"{}\" (source {source})", e["op"].as_str().unwrap_or(""), new.or(old).unwrap_or("")));
            lines = next;
        }
    }
    if notices.is_empty() {
        return (profile.to_string(), notices);
    }
    // the heading itself may end the profile with no line break: the focus still starts on a line of its own
    let gap = if lines.is_empty() || ended(&profile[..start]) { "" } else { "\n" };
    (format!("{}{gap}{}{}", &profile[..start], lines.concat(), &profile[end..]), notices)
}

/// The sources of the focus (28 §1): this fortnight's sessions, open tasks, this fortnight's decisions.
pub fn sources(v: &Vault, today: Date) -> String {
    let since = today - 14.days();
    let mut out = String::new();
    for (abs, rel) in crate::search::walk(v, Some("Claude/Sessions")).unwrap_or_default() {
        // judged by where the note really is: a link in the folder may name an inbox or a derived note
        let real = v.resolve(&rel).map(|p| v.rel_of(&p)).unwrap_or_default();
        if !real.starts_with("Claude/Sessions/") || crate::passages::kind(&real, None) == crate::passages::Kind::Derived {
            continue;
        }
        let fresh = std::fs::metadata(&abs).and_then(|m| m.modified()).is_ok_and(|t| jiff::Timestamp::try_from(t).is_ok_and(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).date() >= since));
        if fresh && let Ok(t) = crate::vault::read_lenient(&abs) {
            out.push_str(&format!("\n--- {rel} ---\n{}\n", t.chars().take(1500).collect::<String>()));
        }
    }
    // these two only where they stand themselves: a link may lead to an inbox, a derived note or a private one
    let own = |rel: &str| {
        let real = v.resolve(rel).ok()?.canonicalize().map(crate::config::plain).ok()?;
        if v.rel_of(&real).eq_ignore_ascii_case(rel) { v.read(rel).ok() } else { None }
    };
    if let Some(t) = own("Claude/Tasks.md") {
        let open: Vec<&str> = t.lines().filter(|l| l.trim_start().starts_with("- [ ]")).collect();
        out.push_str(&format!("\n--- open tasks ---\n{}\n", open.join("\n")));
    }
    if let Some(t) = own("Claude/Decisions.md") {
        let recent: Vec<&str> = t.lines().filter(|l| l.get(2..12).and_then(crate::text::parse_day).is_some_and(|d| d >= since)).collect();
        out.push_str(&format!("\n--- recent decisions ---\n{}\n", recent.join("\n")));
    }
    out
}

/// A proposal's `old` or `new` (28 §2): one non-empty line that is not a heading, so no section is added, renamed or moved.
fn one_line(s: &str) -> bool {
    !s.trim().is_empty() && !breaks(s) && !s.trim_start().starts_with('#')
}

/// The first whole line of `profile` equal to `line` (28 §2) → its byte offset and its section (the nearest `## ` heading above).
fn line_at(profile: &str, line: &str) -> Option<(usize, Option<String>)> {
    let mut at = 0;
    for l in profile.split_inclusive('\n') {
        if l.trim_end_matches(['\n', '\r']) == line {
            let section = profile[..at].lines().rev().find(|l| l.starts_with("## ")).map(|h| h.trim_start_matches("## ").trim().to_string());
            return Some((at, section));
        }
        at += l.len();
    }
    None
}

fn approved(v: &Vault, source: &str) -> bool {
    // judged by the file it names, however the reply spelled its path
    let Some(real) = v.resolve(source).ok().and_then(|p| p.canonicalize().ok()).filter(|p| p.is_file()).map(crate::config::plain) else { return false };
    if !real.starts_with(&v.root) {
        return false; // its place in the vault cannot be told
    }
    // the inbox by its place too: it may be a link, or stand on the disk in other letters
    let inbox = v.root.join("Claude/Inbox").canonicalize().map(crate::config::plain);
    !inbox.is_ok_and(|inbox| real.starts_with(inbox)) && crate::passages::kind(&v.rel_of(&real), None) != crate::passages::Kind::Derived
}

/// The ledger before it is rewritten: only a missing file is empty; one that cannot be read would drop every proposal, tick and untick.
fn load(state: &Path) -> Result<Vec<Value>> {
    let f = dir(state).join(PROPOSALS);
    match std::fs::read(&f) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| Error::new(Kind::InvalidData, format!("{} cannot be read ({e}); nothing is changed and the file is left as it is", f.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(Error::io(&e, &f)),
    }
}

/// One writer of the ledger at a time (28 §2): the night's reading and saving and the owner's tick or untick take
/// turns, so neither saves an older reading over the other's change. Waited for, and held for a read and its
/// save only, never across the model's call. The owner's publishing and withdrawing of the profile take it too.
/// A file of its own, since the ledger is replaced by a rename.
pub fn turn(state: &Path) -> Result<std::fs::File> {
    let d = dir(state);
    std::fs::create_dir_all(&d).map_err(|e| Error::io(&e, &d))?;
    let f = d.join("proposals.lock");
    let file = std::fs::OpenOptions::new().read(true).append(true).create(true).open(&f).map_err(|e| Error::io(&e, &f))?;
    crate::faults::at("focus_turn");
    file.lock().map_err(|e| Error::io(&e, &f))?;
    Ok(file)
}

fn save(state: &Path, all: &[Value]) -> Result<()> {
    let f = dir(state).join(PROPOSALS);
    // whole or not at all: a full disk or a kill never leaves half a ledger (temporary file, rename)
    crate::vault::replace_file(&f, crate::json::indented(&all).as_bytes()).and_then(|_| crate::config::owner_only(&f, 0o600)).map_err(|e| Error::io(&e, &f))
}

/// refresh(v, state, complete, now) (28 §1-2): one sealed call; the focus replaced; proposals kept → its line.
pub fn refresh(v: &Vault, state: &Path, complete: &dyn Complete, now: &DateTime) -> Result<String> {
    let sw = Switches::load(state);
    // the backend's own seal, fixed when it was built: the switch may have changed since (24 §1)
    if !sw.on("seal") || !complete.sealed() {
        return Err(Error::vault("the profile refresh needs the seal on"));
    }
    let Some(profile) = crate::profile::published(state) else { return Ok("focus: no profile is published".into()) };
    // a ledger that cannot be read stops the night here, before a call is counted or made
    load(state)?;
    let edits_on = sw.on("focus_edits");
    if edits_on {
        reference(state)?; // the pinned reference likewise
    }
    let prompt = if edits_on { EDITS_PROMPT } else { PROMPT };
    let text = format!("{prompt}\n--- the profile ---\n{profile}\n{}", sources(v, now.date()));
    // 27 §9 step 7: an agent that gets no sensitive note gets no sensitive profile either
    let lane = complete.lane();
    if crate::agents::get(lane).is_some_and(|a| a.redacted) && crate::redact::sensitive(&text) {
        return Ok(format!("focus: not sent to {lane}: the text is sensitive"));
    }
    crate::lanes::reserve(state, lane)?;
    let reply = complete.complete_json(&text).inspect_err(|e| crate::lanes::halt_on_limit(state, lane, e))?;
    // the owner's publishing and withdrawing take the same turn: what is seen here holds until this is written
    let _turn = turn(state)?;
    // the owner may have withdrawn the profile, or published another, while the model answered: his act stands,
    // and nothing of this reply is kept: no proposal, no pinned reference, no profile (28 §1)
    if crate::profile::published(state).as_deref() != Some(profile.as_str()) {
        return Ok("focus: the profile changed during the call; nothing was written".into());
    }
    let (built, edited, against, count) = if edits_on {
        // 31 §5: small checked edits, measured against the pinned reference so nightly shrinks cannot compound
        let reference = match reference(state)? {
            Some(r) => r,
            None => {
                pin_reference(state, &profile)?;
                profile.clone()
            }
        };
        let edits: Vec<Value> = reply["edits"].as_array().cloned().unwrap_or_default();
        let (built, notices) = checked_edits(v, &profile, &edits, now.date());
        (built, Some(notices), reference, 0)
    } else {
        let lines: Vec<String> = reply["focus"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)).collect();
        // 28 §1: a reply with no line to write leaves the section as it is
        let (built, count) = with_focus(&profile, &lines);
        (if count == 0 { profile.clone() } else { built }, None, profile.clone(), count)
    };
    let (old_n, new_n) = (against.chars().count() as f64, built.chars().count() as f64);
    // 31 §5: a night that changes nothing is never refused
    if built != profile && new_n < old_n * (1.0 - SHRINK) {
        return Ok(format!("profile refresh refused: it would shrink by {:.0}%", (1.0 - new_n / old_n) * 100.0));
    }
    // 28 §1: a profile over the cap is no longer shown anywhere
    if built != profile && built.chars().count() > crate::profile::CAP {
        return Ok(format!("profile refresh refused: it would exceed {} characters", crate::profile::CAP));
    }
    // read again, not kept from before the call: a tick made while the model answered stands
    let mut all = load(state)?;
    crate::faults::at("focus_ledger");
    let mut kept = 0;
    for p in reply["proposals"].as_array().into_iter().flatten() {
        let (Some(old), Some(new), Some(source)) = (p["old"].as_str(), p["new"].as_str(), p["source"].as_str()) else { continue };
        if !approved(v, source) || !one_line(old) || !one_line(new) {
            continue;
        }
        let Some((_, section)) = line_at(&built, old) else { continue };
        let id = crate::store::sha256_hex(format!("{old}\n{new}").as_bytes())[..8].to_string();
        if !all.iter().any(|x| x["id"] == json!(id)) {
            all.push(json!({"id": id, "section": section, "old": old, "new": new, "source": source, "created": now.date().to_string(), "status": "pending"}));
            kept += 1;
        }
    }
    save(state, &all)?;
    if built != profile {
        keep_history(state, &profile, now)?;
        crate::profile::publish(state, &built).map_err(|e| Error::io(&e, state))?;
    }
    if let Some(notices) = edited {
        if !notices.is_empty() {
            let log = dir(state).join("notices.log");
            let mut text = std::fs::read_to_string(&log).unwrap_or_default();
            text.push_str(&notices.iter().map(|n| format!("{n}\n")).collect::<String>());
            std::fs::write(&log, text).map_err(|e| Error::io(&e, &log))?;
        }
        return Ok(format!("focus: {} checked edit(s) applied; {kept} new proposal(s)", notices.len()));
    }
    if count == 0 {
        return Ok(format!("focus: the reply held no focus; {kept} new proposal(s)"));
    }
    Ok(format!("focus: refreshed ({count} lines); {kept} new proposal(s)"))
}

/// apply(state, now) (28 §2): time-bound proposals after 7 nights, ticked ones at once → notice lines.
pub fn apply(v: &Vault, state: &Path, now: &DateTime) -> Result<Vec<String>> {
    let _turn = turn(state)?;
    let Some(mut profile) = crate::profile::published(state) else { return Ok(vec![]) };
    let sw = Switches::load(state);
    let listed = sw.list("timebound_sections");
    let timebound: Vec<String> = if listed.is_empty() { DEFAULT_TIMEBOUND.iter().map(|s| s.to_string()).collect() } else { listed };
    let mut all = load(state)?;
    crate::faults::at("focus_ledger");
    let (mut notices, mut held) = (vec![], vec![]);
    let before = profile.clone();
    for p in all.iter_mut().filter(|p| matches!(p["status"].as_str(), Some("pending" | "ticked"))) {
        let text = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let (old, new, source) = (text("old"), text("new"), text("source"));
        // 28 §2: the line and its section are found again tonight; a stored proposal that breaks the line rule never applies
        let Some((at, section)) = line_at(&profile, &old).filter(|_| one_line(&old) && one_line(&new)) else { continue };
        let created = p["created"].as_str().and_then(crate::text::parse_day).unwrap_or(now.date());
        let timed = section.is_some_and(|s| timebound.contains(&s));
        let due = p["status"] == "ticked" || (timed && created.checked_add(WAIT_DAYS.days()).is_ok_and(|due| now.date() >= due));
        if !due || !approved(v, &source) {
            continue;
        }
        let next = format!("{}{new}{}", &profile[..at], &profile[at + old.len()..]);
        if next.chars().count() > crate::profile::CAP {
            held.push(format!("proposal {} held: it would take the profile over {} characters", p["id"].as_str().unwrap_or(""), crate::profile::CAP));
            continue;
        }
        profile = next;
        p["status"] = json!("applied");
        notices.push(format!("{} updated \"{new}\" (source {source})", now.date()));
    }
    // 31 §5: with checked edits on, proposals that would leave the profile under 80% of the reference wait
    if sw.on("focus_edits")
        && profile != before
        && let Some(reference) = reference(state)?
        && (profile.chars().count() as f64) < reference.chars().count() as f64 * (1.0 - SHRINK)
    {
        return Ok(vec![format!("proposals held: they would leave the profile more than {}% under the reference", (SHRINK * 100.0) as u32)]);
    }
    if profile != before {
        keep_history(state, &before, now)?;
        crate::profile::publish(state, &profile).map_err(|e| Error::io(&e, state))?;
        let log = dir(state).join("notices.log");
        let mut text = std::fs::read_to_string(&log).unwrap_or_default();
        text.push_str(&notices.iter().map(|n| format!("{n}\n")).collect::<String>());
        std::fs::write(&log, text).map_err(|e| Error::io(&e, &log))?;
    }
    save(state, &all)?;
    notices.extend(held);
    Ok(notices)
}

/// tick or untick a proposal (28 §2).
pub fn mark(state: &Path, id: &str, ticked: bool) -> Result<()> {
    let _turn = turn(state)?;
    let mut all = load(state)?;
    let p = all.iter_mut().find(|p| p["id"] == json!(id)).ok_or_else(|| Error::invalid(format!("no proposal {id}")))?;
    p["status"] = json!(if ticked { "ticked" } else { "unticked" });
    save(state, &all)
}

pub fn proposals(state: &Path) -> Result<Vec<Value>> {
    load(state)
}

/// Second ratings (28 §3): the bottom 15% of the first family's values; without the Codex lane they wait.
pub fn second_ratings(state: &Path) -> Result<String> {
    let store = crate::store::Store::open(state)?;
    let n = store.values()?.len();
    let bottom = (n * 15).div_ceil(100);
    if !crate::lanes::preflight_passed(state) {
        return Ok(format!("second ratings: {bottom} wait (the Codex lane is off)"));
    }
    Ok(format!("second ratings: {bottom} to rate by the second family; the rating call is not built yet"))
}
