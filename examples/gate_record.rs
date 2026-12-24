//! The gate's reading and record run on a vault copy (27 §7.2): `stages::gate_lists` over every picture of the
//! vault, into `STATE/gate/`, without the rest of the night. Prints counts and the record's stamp, never a path
//! or a word of a picture. With `captions`, `ocr` and `picture_notes` on in STATE it also writes
//! STATE/picture_words.json, the words of the clear pictures (27 §7.5). With STORE_STATE, also how many pictures that folder's passage store names: the set
//! the night's captions stage is given.
//! Usage: gate_record VAULT STATE [STORE_STATE] (STATE holds the switches: `ocr` on, or nothing is read)
use enigma_mcp::media::{Type, media_type};
use enigma_mcp::picture_text::Reader;
use enigma_mcp::vault::Vault;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "usage: gate_record VAULT STATE [STORE_STATE]";

fn main() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let (vault, state, store) = (args.next().ok_or(USAGE)?, args.next().ok_or(USAGE)?, args.next());
    let v = Vault::open(Path::new(&vault))?;
    let pictures: Vec<String> =
        enigma_mcp::search::walk_files(&v, None, false)?.into_iter().map(|(_, rel)| rel).filter(|rel| media_type(rel) == Some(Type::Image)).collect();
    enigma_mcp::documents::stop_on_signals();
    let line = enigma_mcp::stages::gate_lists(&v, Path::new(&state), &pictures, &Reader::from_env(), SystemTime::now() + Duration::from_secs(3600))?;
    println!("pictures in the vault: {} | {line}", pictures.len());
    let gate = Path::new(&state).join(enigma_mcp::gate::DIR);
    let read = |name: &str| std::fs::read_to_string(gate.join(name));
    let (send, skip, record) = (read("send.txt")?, read("skip.txt")?, read(enigma_mcp::gate::VERDICTS).unwrap_or_default());
    println!("send.txt: {} | skip.txt: {} | record: {} verdicts under the stamp {:?}", send.lines().count(), skip.lines().count(), record.lines().count().saturating_sub(1), record.lines().next().unwrap_or_default());
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for line in skip.lines() {
        *reasons.entry(line.rsplit('\t').next().unwrap_or_default()).or_default() += 1;
    }
    for (reason, count) in reasons {
        println!("  held, {reason}: {count}");
    }
    if let Some(store) = store {
        let rows = enigma_mcp::lane::snapshot(Path::new(&store))?;
        let named: BTreeSet<&str> = rows.iter().filter(|row| row.kind == "image").map(|row| row.path.as_str()).collect();
        let (known, sent): (BTreeSet<&str>, BTreeSet<&str>) = (pictures.iter().map(String::as_str).collect(), send.lines().collect());
        println!("the passage store names {} pictures: {} of them are in the vault, {} of them have a clear verdict", named.len(), named.intersection(&known).count(), named.intersection(&sent).count());
    }
    Ok(())
}
