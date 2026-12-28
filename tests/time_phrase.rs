//! acceptance/time.yaml: the reader of 39 §1, a pure function of a question and a day.
use enigma_mcp::time_phrase::read;
use yaml_rust2::YamlLoader;

#[test]
fn time_ts_01_to_10() {
    let yaml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/spec/acceptance/time.yaml")).unwrap();
    let doc = &YamlLoader::load_from_str(&yaml).unwrap()[0];
    let (mut rows_read, mut wrong) = (0, vec![]);
    for case in doc["cases"].as_vec().unwrap() {
        let (Some(rows), Some(today)) = (case["read"].as_vec(), case["today"].as_str()) else { continue };
        for row in rows {
            let (question, want) = (row["question"].as_str().unwrap(), row["window"].as_str().unwrap());
            let got = read(question, today.parse().unwrap()).map_or("none".into(), |w| format!("{} {}", w.first, w.last));
            rows_read += 1;
            if got != want {
                wrong.push(format!("{} on {today}: {question:?} gives {got}, not {want}", case["id"].as_str().unwrap()));
            }
        }
    }
    assert!(rows_read > 100, "{rows_read}");
    assert!(wrong.is_empty(), "{} of {rows_read} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// The words a window was read from, in small letters with single spaces: the first of two that mean the same.
#[test]
fn time_ts_words() {
    let words = |q: &str| read(q, "2026-12-16".parse().unwrap()).map(|w| w.words);
    assert_eq!(words("What did I do LAST  week, on it?").as_deref(), Some("last week"));
    assert_eq!(words("in March of 2026").as_deref(), Some("in march of 2026"));
    assert_eq!(words("1 week ago, last week").as_deref(), Some("1 week ago"));
}

#[test]
fn time_ts_11() {
    let long = "what I did today, and then more words. ".repeat(5_000);
    let clock = std::time::Instant::now();
    assert!(read(&long, "2026-12-16".parse().unwrap()).is_some());
    let marks = format!("{}{}", "“".repeat(100_000), "«".repeat(100_000));
    assert!(read(&marks, "2026-12-16".parse().unwrap()).is_none());
    assert!(clock.elapsed() < std::time::Duration::from_secs(1), "{:?}", clock.elapsed());
}
