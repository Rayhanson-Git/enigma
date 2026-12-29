//! Counts, on a vault, the notes that redaction (27 §1) calls sensitive. Prints counts only; never text or a path.
//! Usage: sensitive_count VAULT [OUT]. OUT (outside the repository) gets one line per note, the hash of its path
//! and its count, so that two runs can be compared note by note.
use enigma_mcp::redact::redact;
use enigma_mcp::store::sha256_hex;
use enigma_mcp::vault::{Vault, read_lenient};
use std::path::Path;

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v = Vault::open(Path::new(a.first().ok_or("usage: sensitive_count VAULT [OUT]")?))?;
    let notes = enigma_mcp::search::walk(&v, None)?;
    let rows: Vec<(String, usize)> =
        notes.iter().filter_map(|(abs, rel)| read_lenient(abs).ok().map(|text| (sha256_hex(rel.as_bytes()), redact(&text).1))).collect();
    if let Some(out) = a.get(1) {
        std::fs::write(out, rows.iter().map(|(id, n)| format!("{id} {n}\n")).collect::<String>())?;
    }
    let (sensitive, replaced) = (rows.iter().filter(|(_, n)| *n > 0).count(), rows.iter().map(|(_, n)| n).sum::<usize>());
    println!("notes {}  not read {}  sensitive {sensitive}  replaced {replaced}", rows.len(), notes.len() - rows.len());
    Ok(())
}
