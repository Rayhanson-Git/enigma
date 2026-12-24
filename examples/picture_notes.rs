//! The pass that writes pictures into the transcript notes (36 §8.5), run on a vault copy with the state folder's
//! switches, kept words and gate files, without the rest of the night. It writes notes under Claude/Transcripts/ of
//! VAULT: run it on a copy. Prints the pass's lines and counts of the notes, never a path or a word.
//! Usage: picture_notes VAULT STATE
use enigma_mcp::picture_notes::{has_pictures, turns};
use enigma_mcp::vault::Vault;
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "usage: picture_notes VAULT STATE";

fn main() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let (vault, state) = (args.next().ok_or(USAGE)?, args.next().ok_or(USAGE)?);
    let (v, state) = (Vault::open(Path::new(&vault))?, Path::new(&state));
    match enigma_mcp::transcripts::picture_pass(&v, state, enigma_mcp::models::speech_id(), SystemTime::now() + Duration::from_secs(600))? {
        Some(passed) => passed.lines(true).iter().for_each(|line| println!("{line}")),
        None => println!("picture notes: not written: the transcribe step is running"),
    }
    let notes: Vec<String> = enigma_mcp::search::walk(&v, Some("Claude/Transcripts"))?.iter().filter_map(|(abs, _)| std::fs::read_to_string(abs).ok()).collect();
    let naming: Vec<&String> = notes.iter().filter(|note| has_pictures(note)).collect();
    let clips_alone: Vec<&String> = notes.iter().filter(|note| !has_pictures(note)).collect();
    let (quoted, characters): (usize, usize) = naming.iter().flat_map(|note| note.lines()).filter(|line| line.starts_with('>')).fold((0, 0), |(n, c), line| (n + 1, c + line.chars().count()));
    println!("notes under Claude/Transcripts: {} | naming a picture: {} | of those in the shape this program writes: {} | quoted lines: {quoted} ({characters} characters) | the longest note: {} characters", notes.len(), naming.len(), naming.iter().filter(|note| turns(note).is_some()).count(), notes.iter().map(|note| note.chars().count()).max().unwrap_or(0));
    println!("notes that name no picture: {} | of those in the shape this program writes: {}", clips_alone.len(), clips_alone.iter().filter(|note| turns(note).is_some()).count());
    Ok(())
}
