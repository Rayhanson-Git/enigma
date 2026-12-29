//! Scores the reader of 39 §1 on lists of questions with known windows, and times it. Prints counts, and for a miss
//! its id, rule and category only: never a question.
//! usage: time_phrases LIST.jsonl...   a row with `asked_on`, `query`, `first_day`, `last_day` is scored; a row with
//! `query` alone is counted and timed, asked today.
use enigma_mcp::time_phrase::read;
use serde_json::Value;

fn main() {
    let today = enigma_mcp::text::now().date();
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).expect("a list that can be read");
        let rows: Vec<Value> = text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).expect("a JSON row")).collect();
        let (mut right, mut scored, mut named, mut slowest) = (0, 0, 0, std::time::Duration::ZERO);
        let field = |row: &Value, name: &str| row[name].as_str().unwrap_or("none").to_string();
        for row in &rows {
            let day = row["asked_on"].as_str().or(row["today"].as_str()).map_or(today, |d| d.parse().expect("a day"));
            let clock = std::time::Instant::now();
            let got = read(row["query"].as_str().expect("a query"), day);
            slowest = slowest.max(clock.elapsed());
            named += usize::from(got.is_some());
            if row.get("first_day").is_none() {
                continue;
            }
            scored += 1;
            let got = got.map_or(("none".into(), "none".into()), |w| (w.first.to_string(), w.last.to_string()));
            if got == (field(row, "first_day"), field(row, "last_day")) {
                right += 1;
            } else {
                let kind = if got.0 == "none" { "no window read" } else if row["first_day"].is_null() { "a window where none belongs" } else { "another window" };
                println!("miss {}: rule {}, category {}: {kind}", field(row, "id"), row["rule"], row["category"]);
            }
        }
        let name = std::path::Path::new(&path).file_name().unwrap().to_string_lossy().into_owned();
        println!("{name}: {} rows, {named} with a window, {right} of {scored} right; the slowest read took {:.3} ms", rows.len(), slowest.as_secs_f64() * 1000.0);
    }
}
