//! What redaction (27 §1) makes of made-up texts: a JSON list of strings on standard input, a JSON list of
//! `{out, n}` on standard output. Reads no file. Usage: redact_text < texts.json
use enigma_mcp::redact::redact;
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let texts: Vec<String> = serde_json::from_reader(std::io::stdin())?;
    let rows: Vec<_> = texts.iter().map(|text| redact(text)).map(|(out, n)| json!({"out": out, "n": n})).collect();
    println!("{}", serde_json::to_string_pretty(&rows)?);
    Ok(())
}
