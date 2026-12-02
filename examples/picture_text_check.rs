//! The picture text check (33 §7) on a vault copy: what the reader gives for every picture, what the night
//! embedded of it, and bars P1 and P2 of 33 §6. Prints counts only; never a text, a question, a name or a path.
//! A state copy it cannot use, or a model server it cannot start, is said only as a fixed sentence.
//! The P2 questions are made here from the stored text and exist only in memory.
//! It reads the vault; of the state copy it opens the passage store and, for the questions, writes
//! switches.json, which it puts back as it was. Its model server and its searches leave in the copy what they
//! leave in any state folder (33 §7): the copy is one to throw away.
//! Usage: picture_text_check VAULT STATE [MEDIA_SET KNOWN_ITEMS...]
//! (ENIGMA_TESSERACT and ENIGMA_TESSERACT_LANGS as the night has them. MEDIA_SET is the file
//! `examples/media_gate.rs` wrote; each KNOWN_ITEMS file holds one JSON object a line with `query` and `path`.
//! With them, also the ENIGMA_EG2_* variables of 19 §3.1, and a state copy whose night ran with `picture_text` on.)
use enigma_mcp::embed::Bge;
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::media::{Type, media_type};
use enigma_mcp::passages::{Kind, kind};
use enigma_mcp::picture_text::{self, Reader};
use enigma_mcp::search::{Hints, hybrid_with};
use enigma_mcp::store::Store;
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TOP: usize = 10;
const TYPES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// Below every score: the lane open with the threshold off.
const NO_THRESHOLD: f32 = -1.0;
/// The grid a threshold is taken from: hundredths, and one step past 1.00, where no picture counts.
const STEPS: usize = 101;

/// Calibration half (0) or report half (1), exactly as `examples/media_gate.rs` splits the media set (30 §1).
fn half(id: &str) -> usize {
    enigma_mcp::store::sha256_hex(id.as_bytes()).as_bytes()[0] as usize % 2
}

/// Per picture type: files, read by the reader, of those with text, failed, not downloaded.
#[derive(Default)]
struct Tally {
    files: usize,
    read: usize,
    with_text: usize,
    failed: usize,
    waiting: usize,
}

/// The reader over every picture of the vault → the tallies by type, the seconds spent in it, whether it could not be started.
fn read_all(v: &Vault, reader: &Reader) -> Res<([Tally; 5], f64, bool)> {
    let (mut tally, mut seconds, mut no_program): ([Tally; 5], f64, bool) = Default::default();
    for (abs, rel) in enigma_mcp::search::walk_files(v, None, false)? {
        if media_type(&rel) != Some(Type::Image) {
            continue;
        }
        let ext = rel.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        let Some(t) = TYPES.iter().position(|known| *known == ext).map(|at| &mut tally[at]) else { continue };
        t.files += 1;
        if enigma_mcp::guards::dataless(&abs) {
            t.waiting += 1; // reading it would fetch it
            continue;
        }
        let clock = Instant::now();
        match picture_text::read(&abs, reader, enigma_mcp::documents::LIMIT) {
            Ok(text) => {
                t.read += 1;
                t.with_text += usize::from(!text.is_empty());
            }
            Err(failure) => {
                t.failed += 1;
                no_program |= matches!(failure, enigma_mcp::documents::Failure::NoProgram(..));
            }
        }
        seconds += clock.elapsed().as_secs_f64();
    }
    Ok((tally, seconds, no_program))
}

struct Question {
    query: String,
    path: String,
    half: usize,
}

fn questions(file: &str, set: Option<&str>) -> Res<Vec<Question>> {
    let mut out = vec![];
    for line in std::fs::read_to_string(file)?.lines().filter(|l| !l.trim().is_empty()) {
        let q: Value = serde_json::from_str(line)?;
        let text = |key: &str| q[key].as_str().unwrap_or_default().to_string();
        if set.is_none_or(|set| q["set"] == set) {
            out.push(Question { half: half(q["id"].as_str().unwrap_or(q["query"].as_str().unwrap_or_default())), query: text("query"), path: text("path") });
        }
    }
    Ok(out)
}

/// The P2 questions (33 §6): six words of each picture's stored text, expecting its parent's conversation.
/// → the questions, the pictures with text, and how many of those have no parent exchange.
fn text_questions(v: &Vault, state: &Path) -> Res<(Vec<Question>, usize, usize)> {
    let store = Store::open(state)?;
    let with_text: HashSet<String> = store.pictures_read()?.into_iter().filter(|(_, units, _)| *units > 0).map(|(path, ..)| path).collect();
    let chats: Vec<(String, String)> = enigma_mcp::search::walk(v, None)?
        .into_iter()
        .filter_map(|(abs, rel)| std::fs::read_to_string(abs).ok().map(|t| (rel, t)))
        .filter(|(rel, t)| kind(rel, Some(t)) == Kind::Chat)
        .collect();
    let parents = enigma_mcp::media_map::parents(&chats, &with_text);
    let mut out = vec![];
    for (picture, (chat, _)) in &parents {
        let text: Vec<String> = store.document_texts(picture)?.into_iter().map(|(_, unit)| unit).collect();
        let hash = store.picture_read(picture)?.unwrap_or_default();
        if let Some(query) = picture_text::question(&text.join("\n\n"), &hash) {
            out.push(Question { query, path: chat.clone(), half: half(picture) });
        }
    }
    Ok((out, with_text.len(), with_text.len() - parents.len()))
}

/// One arm over one half.
#[derive(Default, Clone, Copy)]
struct Counts {
    image: (usize, usize),
    text: (usize, usize),
    negative: (usize, usize),
    lost: (usize, usize),
}

impl Counts {
    /// The two conditions both bars share: at most 5% of the negatives get a media hit, no known item is lost.
    fn clean(&self) -> bool {
        self.negative.0 * 20 <= self.negative.1 && self.lost.0 == 0
    }
}

struct Check<'a> {
    v: &'a Vault,
    state: &'a Path,
    emb: Bge,
    switches: Value,
    model: String,
    image: Vec<Question>,
    text: Vec<Question>,
    negative: Vec<Question>,
    known: Vec<Question>,
    /// which known items have their note in the top 10 with picture text off
    kept: Vec<bool>,
}

impl Check<'_> {
    /// The copy's switches with the passage lane on and picture text at this lowest score; none: picture text off.
    fn set(&self, min: Option<f32>) -> Res<()> {
        let mut sw = self.switches.clone();
        sw["search_lane"] = json!("on");
        sw["picture_text"] = json!(if min.is_some() { "on" } else { "off" });
        if let Some(min) = min {
            (sw["picture_text_min"], sw["picture_text_model"]) = (json!(format!("{min:.2}")), json!(self.model));
        }
        Ok(std::fs::write(self.state.join("switches.json"), sw.to_string())?)
    }

    fn hits(&self, q: &Question) -> Res<Vec<Value>> {
        Ok(hybrid_with(self.v, self.state, &self.emb, &q.query, None, None, TOP as i64, &Hints::default())?)
    }

    /// How many of these questions get their conversation back with `media`, of how many.
    fn right(&self, qs: &[Question], half: usize) -> Res<(usize, usize)> {
        let (mut right, mut n) = (0, 0);
        for q in qs.iter().filter(|q| q.half == half) {
            n += 1;
            right += usize::from(self.hits(q)?.iter().any(|h| h["path"] == q.path.as_str() && h.get("media").is_some()));
        }
        Ok((right, n))
    }

    /// The negatives that get any `media` hit, and the known items that leave the top 10, each of how many.
    fn harm(&self, half: usize) -> Res<((usize, usize), (usize, usize))> {
        let (mut negative, mut lost) = ((0, 0), (0, 0));
        for q in self.negative.iter().filter(|q| q.half == half) {
            negative.1 += 1;
            negative.0 += usize::from(self.hits(q)?.iter().any(|h| h.get("media").is_some()));
        }
        for (q, _) in self.known.iter().zip(&self.kept).filter(|(q, kept)| q.half == half && **kept) {
            lost.1 += 1;
            lost.0 += usize::from(!self.hits(q)?.iter().any(|h| h["path"] == q.path.as_str()));
        }
        Ok((negative, lost))
    }

    fn arm(&self, min: f32, half: usize) -> Res<Counts> {
        self.set(Some(min))?;
        let (negative, lost) = self.harm(half)?;
        Ok(Counts { image: self.right(&self.image, half)?, text: self.right(&self.text, half)?, negative, lost })
    }

    /// The lowest step of the grid that is clean on the calibration half, by halving: a higher threshold lets fewer
    /// pictures count, so it is taken that what is clean at one step is clean above it. None: only "no picture counts" is.
    fn calibrate(&self) -> Res<Option<f32>> {
        let (mut low, mut high) = (0, STEPS); // every step from `high` on is clean; the last one counts no picture
        while low < high {
            let middle = (low + high) / 2;
            self.set(Some(middle as f32 / 100.0))?;
            let (negative, lost) = self.harm(0)?;
            if (Counts { negative, lost, ..Default::default() }).clean() {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        Ok((high < STEPS).then_some(high as f32 / 100.0))
    }
}

fn share((part, of): (usize, usize)) -> String {
    format!("{part} of {of} ({}%)", part * 100 / of.max(1))
}

fn report(name: &str, c: &Counts) {
    println!("report half, {name}: P1 {}; P2 {}; negatives with a media hit {}; known items lost {}", share(c.image), share(c.text), share(c.negative), share(c.lost));
}

fn measure(v: &Vault, state: &Path, files: &[String], text: Vec<Question>) -> Res<()> {
    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let file = state.join("switches.json");
    let before = std::fs::read(&file).ok();
    let switches: Value = before.as_deref().and_then(|b| serde_json::from_slice(b).ok()).filter(Value::is_object).unwrap_or(json!({}));
    let mut known = vec![];
    for file in &files[1..] {
        known.extend(questions(file, None)?);
    }
    let mut check = Check {
        v,
        state,
        emb: Bge::load()?,
        switches,
        model: helper::model_id(&s),
        image: questions(&files[0], Some("media-image"))?,
        text,
        negative: questions(&files[0], Some("media-negative"))?,
        known,
        kept: vec![],
    };
    let started = helper::start(state, &s, Load::Text, SystemTime::now() + Duration::from_secs(120));
    let result = match &started {
        Err(fault) => Err(picture_text::start_failure(fault).into()),
        Ok(_) => (|| -> Res<()> {
            check.set(None)?;
            let mut kept = vec![];
            for q in &check.known {
                kept.push(check.hits(q)?.iter().any(|h| h["path"] == q.path.as_str()));
            }
            check.kept = kept;
            let count = |qs: &[Question]| format!("{} + {}", qs.iter().filter(|q| q.half == 0).count(), qs.iter().filter(|q| q.half == 1).count());
            println!("questions, calibration half + report half: P1 image {}; P2 picture text {}; negative {}; known items {}", count(&check.image), count(&check.text), count(&check.negative), count(&check.known));
            report("threshold off", &check.arm(NO_THRESHOLD, 1)?);
            let Some(min) = check.calibrate()? else {
                println!("calibration half: no lowest score keeps the negatives at 5% and the known items whole");
                println!("what ships (33 §6): neither bar is met; picture text is not opened in a plain search");
                return Ok(());
            };
            println!("calibration half: picture_text_min {min:.2}, measured on the model of this run (picture_text_model is its id, 19 §3.1)");
            let c = check.arm(min, 1)?;
            report(&format!("picture_text_min {min:.2}"), &c);
            let (p1, p2) = (picture_text::bar(c.image, 44, c.negative.1, c.clean()), picture_text::bar(c.text, 80, c.negative.1, c.clean()));
            let said = |bar: Option<bool>| match bar {
                Some(true) => "met",
                Some(false) => "missed",
                None => "not measured",
            };
            println!("bars: P1 {}, P2 {}", said(p1), said(p2));
            let ships = match (p1 == Some(true), p2 == Some(true)) {
                (true, _) => "P1 is met: the switch ships with the claim that a plain question finds pictures",
                (false, true) => "only P2 is met: the switch ships with the narrower claim, a picture that contains words is found by those words",
                (false, false) => "neither bar is met; picture text is not opened in a plain search",
            };
            println!("what ships (33 §6): {ships}");
            Ok(())
        })(),
    };
    if let Ok(h) = started {
        h.stop();
    }
    // the copy's switches are left as they were found; the run's own failure is reported before that of putting them back
    let put_back = picture_text::put_back(&file, before.as_deref());
    result?;
    Ok(put_back?)
}

fn main() -> Res<()> {
    enigma_mcp::documents::stop_on_signals(); // an interrupted check leaves no reader behind (32 §2 step 6)
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        return Err("usage: picture_text_check VAULT STATE [MEDIA_SET KNOWN_ITEMS...]".into());
    }
    let (vault, state) = (Path::new(&a[0]), Path::new(&a[1]));
    if enigma_mcp::config::refuse_live_tree(state).is_err() {
        println!("the state folder is refused as a live path"); // and never its path (33 §7)
        return Ok(());
    }
    let v = Vault::open(vault)?;
    let (tally, seconds, no_program) = read_all(&v, &Reader::from_env())?;
    println!("{:6} {:>7} {:>7} {:>10} {:>13} {:>7} {:>15}", "type", "files", "read", "with text", "without text", "failed", "not downloaded");
    for (name, t) in TYPES.iter().zip(&tally) {
        println!("{name:6} {:>7} {:>7} {:>10} {:>13} {:>7} {:>15}", t.files, t.read, t.with_text, t.read - t.with_text, t.failed, t.waiting);
    }
    println!("reading: {seconds:.0} s in the reader");
    if no_program {
        println!("the reader could not be started (ENIGMA_TESSERACT)");
    }
    println!("{}", picture_text::store_line(state));
    if !state.join(enigma_mcp::store::FILE).is_file() {
        return Ok(()); // no night ran on this copy: nothing more to count
    }
    // the store's own error holds its path
    let (text, with_text, orphans) = text_questions(&v, state).map_err(|_| "the passage store cannot be read")?;
    println!("store: {with_text} pictures with text, {orphans} of them with no parent exchange");
    if a.len() > 2 {
        measure(&v, state, &a[2..], text)?;
    }
    Ok(())
}
