//! The upload gate's rules counted on a vault copy (27 §7.1): what the program's own reader, shaping and rules
//! say of every picture. Prints counts only; writes two lists of vault paths into OUT_DIR, never a text:
//! `enough.txt` (enough real words by the two real-word conditions alone) and `clear.txt` (the rules clear it).
//! Each list can be given to `picture_places VAULT LIST`.
//! Usage: gate_counts VAULT OUT_DIR (ENIGMA_TESSERACT and ENIGMA_TESSERACT_LANGS as the night has them)
use enigma_mcp::documents::{Failure, LIMIT};
use enigma_mcp::gate::{self, Reason, Verdict};
use enigma_mcp::media::{Type, media_type};
use enigma_mcp::picture_text::{self, Reader};
use enigma_mcp::vault::Vault;
use std::path::Path;

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "usage: gate_counts VAULT OUT_DIR";

fn main() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let (vault, out) = (args.next().ok_or(USAGE)?, args.next().ok_or(USAGE)?);
    let v = Vault::open(Path::new(&vault))?;
    let reader = Reader::from_env();
    let pictures: Vec<_> = enigma_mcp::search::walk_files(&v, None, false)?.into_iter().filter(|(_, rel)| media_type(rel) == Some(Type::Image)).collect();
    let (mut no_program, mut no_picture, mut failed, mut cut) = (0, 0, 0, 0);
    let (mut few, mut junk, mut uncommon) = (0, 0, 0);
    let mut held = [0usize; Reason::ALL.len()];
    let (mut enough, mut clear) = (Vec::new(), Vec::new());
    for (n, (abs, rel)) in pictures.iter().enumerate() {
        if n % 100 == 99 {
            eprintln!("  read {} of {}", n + 1, pictures.len());
        }
        let whole = match picture_text::read_all(abs, &reader, LIMIT) {
            Ok(whole) => whole,
            Err(Failure::NoProgram(..)) => {
                no_program += 1;
                continue;
            }
            Err(Failure::Failed(why)) => {
                if why.ends_with("is not a picture") { no_picture += 1 } else { failed += 1 }
                continue;
            }
        };
        cut += usize::from(whole.cut);
        // the count of 3G.1: the two real-word conditions alone, then what the common-word condition adds
        let (all, real, common) = gate::word_counts(&whole.text);
        if all < gate::FEW_WORDS {
            few += 1;
        } else if real < gate::REAL_WORDS || real * 2 < all {
            junk += 1;
        } else {
            enough.push(rel.as_str());
            uncommon += usize::from(common * gate::COMMON_ONE_IN < all);
        }
        match gate::verdict(&whole.text, whole.cut) {
            Verdict::Clear => clear.push(rel.as_str()),
            Verdict::Held(why) => held[Reason::ALL.iter().position(|reason| *reason == why).expect("a listed reason")] += 1,
        }
    }
    std::fs::create_dir_all(&out)?;
    std::fs::write(Path::new(&out).join("enough.txt"), enough.iter().map(|rel| format!("{rel}\n")).collect::<String>())?;
    std::fs::write(Path::new(&out).join("clear.txt"), clear.iter().map(|rel| format!("{rel}\n")).collect::<String>())?;
    println!("rules {} | reader languages {} | pictures: {}", gate::RULES, reader.langs, pictures.len());
    println!("the reader could not be started: {no_program} | no picture by its first bytes: {no_picture} | failed or timed out: {failed} | cut at the cap: {cut}");
    println!("by the two real-word conditions alone: fewer than {} words: {few} | mostly not words: {junk} | enough real words: {}", gate::FEW_WORDS, enough.len());
    println!("of those with enough real words, fewer than one common word in {}: {uncommon}", gate::COMMON_ONE_IN);
    println!("the rules clear: {} | held: {}", clear.len(), held.iter().sum::<usize>());
    for (reason, count) in Reason::ALL.iter().zip(held) {
        println!("  held, {}: {count}", reason.sentence());
    }
    Ok(())
}
