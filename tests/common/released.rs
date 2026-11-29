//! The released setup of acceptance/housekeeping.yaml HM-25 and lanes.yaml LN-19: one vault with its passage
//! store, the switches, and stand-in programs for the merge judge. Never a real LLM CLI.
#![allow(dead_code)]
use super::{make_executable, vault_with, write_file};
use enigma_mcp::store::{Row, Store, sha256_hex, window_hash};
use serde_json::{Value, json};
use std::path::Path;
use tempfile::TempDir;

const M: &str = "m:abc";

/// A file with one passage in the store for each vector.
fn seed(root: &Path, state: &Path, rel: &str, text: &str, vectors: &[&[f32]]) {
    write_file(root, rel, text);
    let mut s = Store::open(state).unwrap();
    let rows: Vec<Row> = (0..vectors.len()).map(|i| Row { anchor: format!("s{i}"), kind: "note".into(), date: None, hash: window_hash(M, &format!("{rel}#{i}")) }).collect();
    s.replace(rel, &sha256_hex(text.as_bytes()), &rows).unwrap();
    for (row, vector) in rows.iter().zip(vectors) {
        s.put_vector(&row.hash, M, vector).unwrap();
    }
    s.set_meta("stamp", &format!("{M}|1800|3")).unwrap();
}

fn person(name: &str, alias: &str) -> String {
    format!("---\nentity: person\naliases: {alias}\n---\n\n# {name}\n\nDunmerrow.\n")
}

pub const RELEASED: &str = r#"{"note_lane": "on", "extractor_lane": "claude",
    "organizer_model": "on", "organizer_model_min": "0.6", "organizer_model_neighbours": "1", "organizer_model_shape": "first",
    "organizer_model_k": "5", "organizer_model_centred": "no", "organizer_model_id": "m:abc",
    "merge_model": "on", "merge_model_min": "0.9", "merge_model_shape": "mean", "merge_model_k": "2", "merge_model_mutual": "yes",
    "merge_model_id": "m:abc"}"#;

/// HM-18's notes and HM-21's people, every one with one passage in the store, and two more people who show the
/// recorded rule (mean, top 2, mutual) in who reaches the judge → (vault, state).
pub fn released() -> (TempDir, TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    let (x, y, z): (&[f32], &[f32], &[f32]) = (&[1.0, 0.0, 0.0], &[0.0, 1.0, 0.0], &[0.0, 0.0, 1.0]);
    for (rel, v) in [
        ("02 - Orbit/Probe Ops.md", x),
        ("02 - Orbit/CubeSat.md", x),
        ("02 - Orbit/Relay.md", x),
        ("05 - Kitchen/Levain.md", y),
        ("05 - Kitchen/Bread.md", y),
        ("05 - Kitchen/Stray.md", x),
        ("Loose Orbit Note.md", &[0.9, 0.1, 0.0]),
    ] {
        seed(d.path(), st.path(), rel, &format!("# {rel}\n\nWords.\n"), &[v]);
    }
    for (i, v) in [x, y, z].into_iter().enumerate() {
        for (name, alias) in [(format!("Quillmarsh {i}"), format!("[Brambleton {i}]")), (format!("Brambleton {i}"), "[]".into())] {
            seed(d.path(), st.path(), &format!("Claude/Graph/People/{name}.md"), &person(&name, &alias), &[v]);
        }
    }
    // Vexcalibre's two passages have pair 2's vector as their mean, and the first is apart from everyone (cosine 0.8
    // at most): by means it and pair 2 choose each other. Thistlecomb is near them (0.95) and none of the three chooses it back
    let (first, second, near): (&[f32], &[f32], &[f32]) = (&[0.8, 0.0, 0.6], &[-0.8, 0.0, 0.6], &[0.0, 0.3, 0.9]);
    for (name, rows) in [("Vexcalibre", &[first, second][..]), ("Thistlecomb", &[near])] {
        seed(d.path(), st.path(), &format!("Claude/Graph/People/{name}.md"), &person(name, "[]"), rows);
    }
    std::fs::write(st.path().join("switches.json"), RELEASED).unwrap();
    (d, st)
}

/// PAIRS of acceptance/lanes.yaml: `n` pairs of people, one named with the other's name as alias, each with one
/// passage in the store. A pair shares its vector and is apart from every other pair, so the judge gets `n` pairs:
/// 50 make three batches (20, 20 and 10 pairs). No switch file → (vault, state).
pub fn pairs(n: usize) -> (TempDir, TempDir) {
    let (d, st) = (vault_with(&[]), tempfile::tempdir().unwrap());
    for i in 0..n {
        let v: Vec<f32> = (0..n).map(|j| if j == i { 1.0 } else { 0.0 }).collect();
        for (name, alias) in [(format!("Quillmarsh {i}"), format!("[Brambleton {i}]")), (format!("Brambleton {i}"), "[]".into())] {
            seed(d.path(), st.path(), &format!("Claude/Graph/People/{name}.md"), &person(&name, &alias), &[&v]);
        }
    }
    (d, st)
}

/// The merge the claude stand-in proposes: the first pair of `released` and of `pairs`.
pub fn merge() -> Value {
    json!([{"type": "person", "canonical": "Quillmarsh 0", "duplicates": ["Brambleton 0"]}])
}

/// A folder holding stand-in `claude` and `codex` programs. Each adds a line to its own `.runs` file. claude
/// keeps its arguments in `claude.args` and answers only the judge's prompt, with `merge` (inside its JSON
/// reply when the command is the sealed one); codex answers that nothing is the same. `mode` changes a reply.
pub fn judges() -> TempDir {
    let d = tempfile::tempdir().unwrap();
    let o = d.path().canonicalize().unwrap();
    let plain = json!({"merges": merge()}).to_string();
    let wrap = |text: &str| json!({"type": "result", "is_error": false, "result": text, "modelUsage": {"m": {}}});
    let (sealed, sealed_prose) = (wrap(&plain), wrap(PROSE));
    // `limitN`: from its Nth start the program fails as a CLI does at its usage limit
    let limit = |name: &str| {
        format!("m=\"$(cat \"{o}/{name}.mode\" 2>/dev/null)\"\ncase \"$m\" in limit*) if [ $(wc -l < \"{o}/{name}.runs\") -ge \"${{m#limit}}\" ]; then echo \"Error: You have hit your usage limit\" >&2; exit 1; fi ;; esac\n", o = o.display())
    };
    let claude = format!(
        "#!/bin/bash\necho run >> \"{o}/claude.runs\"\nprintf '%s\\n' \"$@\" > \"{o}/claude.args\"\ncase \"$(cat)\" in *\"duplicate entries\"*) ;; *) echo \"not the judge's prompt\" >&2; exit 1 ;; esac\n{limit}case \"$m $* \" in \"prose \"*\" --output-format json \"*) printf '%s' '{sealed_prose}' ;; \"prose \"*) printf '%s' '{PROSE}' ;; *\" --output-format json \"*) printf '%s' '{sealed}' ;; *) printf '%s' '{plain}' ;; esac\n",
        o = o.display(),
        limit = limit("claude")
    );
    let codex = format!("#!/bin/bash\necho run >> \"{o}/codex.runs\"\ncat > /dev/null\n{limit}echo '{{\"merges\": []}}'\n", o = o.display(), limit = limit("codex"));
    for (name, script) in [("claude", claude), ("codex", codex)] {
        std::fs::write(o.join(name), script).unwrap();
        make_executable(&o.join(name));
    }
    d
}

/// A reply of the claude stand-in that holds no JSON object.
const PROSE: &str = "no json here";

/// Puts a stand-in of `judges` in a mode: `limitN` fails at a usage limit from its Nth start, `prose` (claude)
/// replies text that is not JSON, the empty mode is the plain stand-in.
pub fn mode(dir: &Path, name: &str, mode: &str) {
    std::fs::write(dir.join(format!("{name}.mode")), mode).unwrap();
}

/// How often a stand-in of `judges` was started.
pub fn runs(dir: &Path, name: &str) -> usize {
    std::fs::read_to_string(dir.join(format!("{name}.runs"))).map_or(0, |t| t.lines().count())
}

/// The JSON object a command printed last: `librarian --dry-run` prints its report before it.
pub fn printed(stdout: &[u8]) -> Value {
    let text = String::from_utf8_lossy(stdout);
    let from = if text.starts_with('{') { 0 } else { text.find("\n{").map_or(0, |i| i + 1) };
    serde_json::from_str(&text[from..]).unwrap_or_else(|e| panic!("{e}: {text}"))
}
