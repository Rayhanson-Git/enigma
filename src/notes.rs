//! Agent notes (03 §7) and tasks (03 §8).
use crate::error::{Error, Kind, Result};
use crate::text::{casefold, clock, collapse_ws, day, minute_stamp, quote_str, split_lines, strip};
use crate::vault::Vault;
use crate::yaml::{Y, dump_block};
use jiff::civil::{Date, DateTime};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub fn safe_filename(title: &str) -> String {
    let kept: String = title.chars().filter(|c| !"\\/:*?\"<>|[]#^".contains(*c)).collect();
    let s = collapse_ws(&kept);
    if s.is_empty() { "untitled".into() } else { s }
}

/// Agent frontmatter block (03 §7.2), fences and blank line included.
pub fn frontmatter(project: &str, tags: &[String], created: &DateTime, agent: &str) -> String {
    let s = |v: &str| Y::Str(v.to_string());
    let yaml = dump_block(&[
        (s("created"), s(&minute_stamp(created))),
        (s("agent"), s(agent)),
        (s("project"), s(project)),
        (s("tags"), Y::Seq(tags.iter().map(|t| s(t)).collect())),
    ]);
    format!("---\n{yaml}---\n\n")
}

/// may_write(path, overwrite) (02 §5.14): what write_note refuses before 03 §5.2.
pub fn may_write(v: &Vault, rel: &str, overwrite: bool) -> Result<()> {
    let target = v.resolve(rel)?;
    // the file itself, however its name was typed: a disk may not tell upper from lower case
    let same = |a: &std::path::Path, b: &std::path::Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if overwrite && same(&target, &v.resolve(DECISIONS)?) {
        return Err(Error::vault(format!("'{DECISIONS}' is only ever appended to. Use add_decision.")));
    }
    // on Windows a colon names a hidden stream of the file before it: the note would be written and never seen
    let missing = target.ancestors().take_while(|p| !p.exists()).filter_map(|p| p.file_name());
    if missing.map(|name| name.to_string_lossy()).any(|name| name.contains(':')) {
        return Err(Error::vault(format!("'{rel}' has a colon in a new name, which Windows and Obsidian cannot hold. Choose a name without it.")));
    }
    Ok(())
}

/// Appends one line that starts on a line of its own (03 §8): a file whose last line has no line break gets one first.
pub(crate) fn append_line(v: &Vault, rel: &str, line: &str) -> Result<()> {
    let open = std::fs::read(v.resolve(rel)?).is_ok_and(|bytes| bytes.last().is_some_and(|last| *last != b'\n'));
    v.append(rel, &format!("{}{line}\n", if open { "\n" } else { "" }), false).map(drop)
}

pub fn log_session(v: &Vault, title: &str, content: &str, project: &str, tags: &[String], now: &DateTime, agent: &str) -> Result<String> {
    let base = format!("{} {}", day(now), safe_filename(title));
    let text = format!("{}{content}\n", frontmatter(project, tags, now, agent));
    let (mut stem, mut n) = (base.clone(), 2);
    let rel = loop {
        let rel = format!("Claude/Sessions/{stem}.md");
        match v.write(&rel, &text, false, false) {
            Ok(_) => break rel,
            Err(e) if e.kind == Kind::NoteExists => {
                stem = format!("{base} {n}");
                n += 1;
            }
            Err(e) => return Err(e),
        }
    };
    append_line(v, "Claude/Index.md", &format!("- [[{stem}]] \u{2014} {project}: {title}"))?;
    Ok(rel)
}

pub fn capture(v: &Vault, content: &str, now: &DateTime) -> Result<String> {
    let rel = format!("Claude/Inbox/{}.md", day(now));
    append_line(v, &rel, &format!("- {} {content}", clock(now)))?;
    Ok(rel)
}

fn concept_lookup(v: &Vault, filename: &str) -> Option<String> {
    if crate::faults::hit("concept_lookup").is_some() {
        return None;
    }
    let dir = v.resolve("Claude/Concepts").ok().filter(|d| d.is_dir())?;
    let want = casefold(filename);
    let mut names: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names.into_iter().find(|n| casefold(n) == want).map(|n| format!("Claude/Concepts/{n}"))
}

pub fn upsert_concept(v: &Vault, name: &str, content: &str, now: &DateTime, agent: &str) -> Result<String> {
    let filename = format!("{}.md", safe_filename(name));
    let existing = match concept_lookup(v, &filename) {
        Some(e) => e,
        None => {
            let rel = format!("Claude/Concepts/{filename}");
            let text = format!("{}# {name}\n\n{content}\n", frontmatter("", &["concept".into()], now, agent));
            match v.write(&rel, &text, false, false) {
                Ok(_) => return Ok(rel),
                Err(e) if e.kind == Kind::NoteExists => concept_lookup(v, &filename).unwrap_or(rel),
                Err(e) => return Err(e),
            }
        }
    };
    let mut heading = format!("## Update {}", day(now));
    if agent != "claude" {
        heading.push_str(&format!(" ({agent})"));
    }
    v.append(&existing, &format!("\n{heading}\n\n{content}\n"), false)?;
    Ok(existing)
}

// ------------------------------------------------------------------ tasks

pub const TASKS: &str = "Claude/Tasks.md";
pub const SEED: &str = "---\nagent: claude\ntags: [tasks]\n---\n\n# Tasks\n\n## Live view (all open tasks, vault-wide)\n\n\u{60}\u{60}\u{60}tasks\nnot done\ngroup by filename\n\u{60}\u{60}\u{60}\n\n## Open\n\n";

static DUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]{4})-(1[0-2]|0[1-9]|[1-9])-(3[01]|[12][0-9]|0[1-9]|[1-9]| [1-9])").expect("static regex"));

/// Due date validation (03 §8).
pub fn validate_due(due: &str) -> Result<()> {
    let c = DUE.captures(due).ok_or_else(|| {
        Error::invalid(format!("{} is not a date in the form YYYY-MM-DD", quote_str(due)))
    })?;
    let end = c.get(0).map_or(0, |m| m.end());
    if end != due.len() {
        return Err(Error::invalid(format!("unexpected text after the date: {}", &due[end..])));
    }
    let n = |i: usize| c[i].trim().parse::<u32>().unwrap_or(0);
    if n(1) == 0 {
        return Err(Error::invalid("the year must be 1 or later"));
    }
    Date::new(n(1) as i16, n(2) as i8, n(3) as i8).map_err(|_| Error::invalid("that day does not exist in that month"))?;
    Ok(())
}

pub fn add_task(v: &Vault, content: &str, due: Option<&str>) -> Result<String> {
    if !v.resolve(TASKS)?.exists() {
        match v.write(TASKS, SEED, false, false) {
            Err(e) if e.kind != Kind::NoteExists => return Err(e),
            _ => {}
        }
    }
    let mut line = format!("- [ ] {}", collapse_ws(content));
    if let Some(d) = due.filter(|d| !d.is_empty()) {
        validate_due(d)?;
        line.push_str(&format!(" \u{1F4C5} {d}"));
    }
    append_line(v, TASKS, &line)?;
    Ok(TASKS.into())
}

static TASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\s\x1c-\x1f]*[-*] \[([ xX])\] (.+)$").expect("static regex"));

pub const DECISIONS: &str = "Claude/Decisions.md";

/// The tasks lock (03 §8): one writer of the tasks file at a time among this version's servers, waited for and
/// given up on drop. None without a state folder.
pub fn tasks_lock(state: Option<&std::path::Path>) -> Result<Option<crate::lock::Held>> {
    let Some(state) = state else { return Ok(None) };
    let path = state.join("tasks.lock");
    let file = std::fs::OpenOptions::new().read(true).append(true).create(true).open(&path).map_err(|e| Error::io(&e, &path))?;
    let held = crate::lock::Held(file);
    held.0.lock().map_err(|e| Error::io(&e, &path))?;
    Ok(Some(held))
}

/// finish_task(content) (03 §8): the one open task `content` names gets its tick and today's date; nothing is removed.
pub fn finish_task(v: &Vault, content: &str, now: &DateTime) -> Result<String> {
    let want = collapse_ws(content);
    if want.is_empty() {
        return Err(Error::invalid("a task's text is needed to finish it"));
    }
    let file = v.resolve(TASKS)?;
    // the bytes as they are: the vault's own read would turn every CRLF into LF, and the write would keep that
    let read = || if file.is_file() { std::fs::read_to_string(&file).map_err(|e| Error::io(&e, &file)) } else { Ok(String::new()) };
    for _ in 0..3 {
        let old = read()?;
        let lines: Vec<&str> = old.split_inclusive('\n').collect();
        // each open task: its line, where its box stands in that line, its text
        let open: Vec<(usize, usize, String)> = lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let c = TASK.captures(line.trim_end_matches(['\r', '\n']))?;
                (&c[1] == " ").then(|| (i, c.get(1).map_or(0, |m| m.start()), collapse_ws(&c[2])))
            })
            .collect();
        let name = |text: &str| text.split_once(" \u{1F4C5} ").map_or(text, |(name, _)| name) == want;
        let exact: Vec<_> = open.iter().filter(|(_, _, text)| *text == want || name(text)).collect();
        let found = if exact.is_empty() { open.iter().filter(|(_, _, text)| text.contains(&want)).collect() } else { exact };
        let (at, tick) = match found.as_slice() {
            [(at, tick, _)] => (*at, *tick),
            [] => return Err(Error::new(Kind::NotFound, format!("no open task in {TASKS} matches {}", quote_str(content)))),
            many => return Err(Error::invalid(format!("{} open tasks match {}: give more of the task's text", many.len(), quote_str(content)))),
        };
        let body = lines[at].trim_end_matches(['\r', '\n']);
        let done = format!("{}x{} \u{2705} {}", &body[..tick], &body[tick + 1..], day(now));
        let new: String = lines.iter().enumerate().map(|(i, line)| if i == at { format!("{done}{}", &line[body.len()..]) } else { line.to_string() }).collect();
        // the server holds the tasks lock; this second read is for a writer that takes none (a 2.0 server, an editor)
        if read()? == old {
            v.write(TASKS, &new, true, false)?;
            return Ok(done);
        }
    }
    Err(Error::vault(format!("{TASKS} kept changing; nothing was written")))
}

/// add_decision(content) (03 §8): one dated line at the end of the decision log; the file is only ever added to.
pub fn add_decision(v: &Vault, content: &str, now: &DateTime) -> Result<String> {
    let text = collapse_ws(content);
    if text.is_empty() {
        return Err(Error::invalid("a decision's text is needed to record it"));
    }
    let file = v.resolve(DECISIONS)?;
    if !file.exists() {
        match v.write(DECISIONS, crate::conventions::DECISIONS_SEED, false, false) {
            Err(e) if e.kind != Kind::NoteExists => return Err(e),
            _ => {}
        }
    }
    let line = format!("- {} \u{2014} {text}", day(now));
    append_line(v, DECISIONS, &line)?;
    Ok(line)
}

pub fn list_tasks(v: &Vault, include_done: bool, folder: Option<&str>) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for (abs, rel) in crate::search::walk(v, folder)? {
        let Some(text) = crate::guards::read_walked(&v.root, &abs, &rel)? else { continue };
        out.extend(tasks_of(&rel, &text, include_done));
    }
    Ok(out)
}

/// The checkbox tasks of one note's text.
pub fn tasks_of(rel: &str, text: &str, include_done: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for line in split_lines(text) {
        let Some(c) = TASK.captures(line) else { continue };
        let done = &c[1] != " ";
        if done && !include_done {
            continue;
        }
        out.push(json!({"path": rel, "text": strip(&c[2]), "done": done}));
    }
    out
}
