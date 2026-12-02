//! V6 gate for the media lane (30 §1): builds the media question set with negatives and sweeps the admission
//! threshold on a picture's own text-to-image score. Writes the set outside the repository; prints counts only.
//! Usage: media_gate VAULT STATE QUESTIONS OUT (ENIGMA_EG2_* set). QUESTIONS are the text questions (negatives).
use enigma_mcp::helper::{self, Load, Settings};
use enigma_mcp::lane::{is_media, snapshot};
use enigma_mcp::media_map;
use enigma_mcp::passages::{Kind, kind, split};
use enigma_mcp::vault::Vault;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const TOP: usize = 10;
const PER_KIND: usize = 200;

/// Calibration half or report half, stable across runs.
fn half(id: &str) -> usize {
    enigma_mcp::store::sha256_hex(id.as_bytes()).as_bytes()[0] as usize % 2
}

fn unit(v: &[f32]) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
    v.iter().map(|x| x / n).collect()
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (vault, st, text_qs, out) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]), Path::new(&a[3]));
    let v = Vault::open(vault)?;
    if st.join("switches.json").exists() {
        return Err("the state already has a switches.json; run on a clone without one".into());
    }
    let chats: Vec<(String, String)> = enigma_mcp::search::walk(&v, None)?
        .into_iter()
        .filter_map(|(abs, rel)| std::fs::read_to_string(abs).ok().map(|t| (rel, t)))
        .filter(|(rel, t)| kind(rel, Some(t)) == Kind::Chat)
        .collect();
    let rows = snapshot(st)?;
    let files: HashSet<String> = rows.iter().filter(|r| is_media(&r.kind)).map(|r| r.path.clone()).collect();
    let parents = media_map::parents(&chats, &files);
    let parented: HashSet<(String, String)> = parents.values().cloned().collect();
    let texts: HashMap<&str, &str> = chats.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    let file_kind: HashMap<&str, &str> = rows.iter().filter(|r| is_media(&r.kind)).map(|r| (r.path.as_str(), r.kind.as_str())).collect();

    // the set: positives from each file's exchange (what the user said), negatives from the text questions
    let mut set: Vec<Value> = vec![];
    let mut per: HashMap<&str, usize> = HashMap::new();
    let mut sorted: Vec<(&String, &(String, String))> = parents.iter().collect();
    sorted.sort();
    for (file, (chat, anchor)) in sorted {
        let k = file_kind.get(file.as_str()).copied().unwrap_or("image");
        if k == "video" || per.get(k).copied().unwrap_or(0) >= PER_KIND {
            continue;
        }
        let Some(text) = texts.get(chat.as_str()) else { continue };
        let Some(p) = split(chat, text, enigma_mcp::night_embed::MAX_CHARS).into_iter().find(|p| p.anchor == *anchor) else { continue };
        let said: String = p.text.lines().find(|l| l.starts_with("User: ")).unwrap_or(&p.text).trim_start_matches("User: ").split_whitespace().take(12).collect::<Vec<_>>().join(" ");
        if said.split_whitespace().count() < 4 {
            continue;
        }
        *per.entry(k).or_default() += 1;
        set.push(json!({"id": file, "set": format!("media-{k}"), "query": said, "path": chat, "anchor": anchor, "file": file}));
    }
    for l in std::fs::read_to_string(text_qs)?.lines().filter(|l| !l.trim().is_empty()) {
        let mut q: Value = serde_json::from_str(l)?;
        let target = (q["path"].as_str().unwrap_or_default().to_string(), q["anchor"].as_str().unwrap_or_default().to_string());
        if parented.contains(&target) {
            continue; // its own exchange holds a file: not a negative
        }
        q["set"] = json!("media-negative");
        set.push(q);
    }
    std::fs::write(out, set.iter().map(|q| q.to_string() + "\n").collect::<String>())?;

    let s = Settings::from_env().map_err(|e| e.to_string())?;
    let h = helper::start(st, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    // per question: (set, half, own score of the right file, its own rank among all files, best own score of any image)
    let mut obs: Vec<(String, usize, f32, usize, f32)> = vec![];
    let images: Vec<&enigma_mcp::lane::Vec32> = rows.iter().filter(|r| is_media(&r.kind)).collect();
    for q in &set {
        let Ok((model, qv)) = helper::query_embedding(st, q["query"].as_str().unwrap_or_default(), Duration::from_secs(10)) else { continue };
        let qv = unit(&qv);
        let mut own: HashMap<&str, f32> = HashMap::new();
        for r in images.iter().filter(|r| r.model == model && r.vector.len() == qv.len()) {
            let s: f32 = r.vector.iter().zip(&qv).map(|(a, b)| a * b).sum();
            let e = own.entry(r.path.as_str()).or_insert(s);
            *e = e.max(s);
        }
        let best_image = own.iter().filter(|(f, _)| file_kind.get(*f) == Some(&"image")).map(|(_, s)| *s).fold(f32::MIN, f32::max);
        let (right, rank) = match q["file"].as_str() {
            // a file with no vector of the query's model is a miss, never ranked among the files that have one
            Some(f) => match own.get(f).copied() {
                Some(s) => {
                    let k = file_kind.get(f).copied().unwrap_or("image");
                    (s, own.iter().filter(|(g, x)| file_kind.get(*g) == Some(&k) && **x > s).count())
                }
                None => (f32::MIN, usize::MAX),
            },
            None => (f32::MIN, usize::MAX),
        };
        obs.push((q["set"].as_str().unwrap_or("?").into(), half(q["id"].as_str().unwrap_or_default()), right, rank, best_image));
    }
    h.stop();

    for (name, n) in ["media-image", "media-audio", "media-negative"].iter().map(|s| (*s, obs.iter().filter(|o| o.0 == *s).count())) {
        println!("{name}: {n} questions");
    }
    // a picture is returned when its own score clears T and it is among the TOP best files that clear it
    println!("threshold sweep on the calibration half (images): T, right picture returned, negatives with any picture");
    let pos = |h: usize| obs.iter().filter(move |o| o.0 == "media-image" && o.1 == h);
    let neg = |h: usize| obs.iter().filter(move |o| o.0 == "media-negative" && o.1 == h);
    let rate = |t: f32, h: usize| {
        let (p, pn) = (pos(h).filter(|o| o.2 >= t && o.3 < TOP).count(), pos(h).count().max(1));
        let (n, nn) = (neg(h).filter(|o| o.4 >= t).count(), neg(h).count().max(1));
        (p * 100 / pn, n * 100 / nn, p, pn, n, nn)
    };
    let quantiles = |mut xs: Vec<f32>| -> String {
        xs.sort_by(f32::total_cmp);
        [0, 25, 50, 75, 95, 100].iter().map(|p| format!("p{p} {:.3}", xs.get((xs.len().max(1) - 1) * p / 100).copied().unwrap_or(f32::NAN))).collect::<Vec<_>>().join(", ")
    };
    println!("right picture's own score: {}", quantiles(pos(0).map(|o| o.2).collect()));
    println!("negatives' best picture score: {}", quantiles(neg(0).map(|o| o.4).collect()));
    let lo = neg(0).map(|o| o.4).chain(pos(0).map(|o| o.2)).fold(f32::MAX, f32::min);
    let hi = neg(0).map(|o| o.4).fold(f32::MIN, f32::max) + 0.001;
    let mut pick = None;
    for i in 0..=40 {
        let t = lo + (hi - lo) * i as f32 / 40.0;
        let (p, n, _, _, nc, nn) = rate(t, 0);
        println!("  {t:.3}  {p:>3}%  {n:>3}%");
        // the counts, not the rounded-down percentage: 1 of 19 is 5.26%, over the bar
        if pick.is_none() && nc * 100 <= 5 * nn {
            pick = Some(t);
        }
    }
    match pick {
        Some(t) => {
            let (p, n, pc, pn, nc, nn) = rate(t, 1);
            println!("picked T={t:.2} (lowest with negatives <= 5% on the calibration half)");
            println!("report half: right picture returned {pc}/{pn} ({p}%), negatives with a picture {nc}/{nn} ({n}%)");
        }
        None => println!("no threshold keeps negatives at 5% or less"),
    }
    let own_top = |k: &str| obs.iter().filter(|o| o.0 == k && o.3 < TOP).count();
    println!("own vector alone, top 10 among its kind: image {}, audio {}", own_top("media-image"), own_top("media-audio"));

    // second arm: plain search as built; a picture comes back when a found exchange (an anchor of the first k hits) is its parent
    std::fs::write(st.join("switches.json"), json!({"search_lane": "on"}).to_string())?;
    let h = helper::start(st, &s, Load::Text, SystemTime::now() + Duration::from_secs(120)).map_err(|e| e.to_string())?;
    let emb = enigma_mcp::embed::Bge::load()?;
    let image_parent: HashSet<(String, String)> = parents.iter().filter(|(f, _)| file_kind.get(f.as_str()) == Some(&"image")).map(|(_, p)| p.clone()).collect();
    let mut tally: HashMap<(String, usize), usize> = HashMap::new(); // (set, k) → questions with a picture
    let mut n: HashMap<String, usize> = HashMap::new();
    for q in &set {
        let name = q["set"].as_str().unwrap_or("?").to_string();
        if name == "media-audio" {
            continue;
        }
        let hits = enigma_mcp::search::hybrid(&v, st, &emb, q["query"].as_str().unwrap_or_default(), None, None, TOP as i64)?;
        *n.entry(name.clone()).or_default() += 1;
        for k in [1, 3, 10] {
            let found: Vec<(String, String)> = hits
                .iter()
                .take(k)
                .flat_map(|h| h["anchors"].as_array().cloned().unwrap_or_default().into_iter().map(move |a| (h["path"].as_str().unwrap_or_default().to_string(), a.as_str().unwrap_or_default().to_string())))
                .collect();
            let hit = match q["file"].as_str() {
                Some(f) => parents.get(f).is_some_and(|p| found.contains(p)),
                None => found.iter().any(|p| image_parent.contains(p)),
            };
            *tally.entry((name.clone(), k)).or_default() += usize::from(hit);
        }
    }
    h.stop();
    let _ = std::fs::remove_file(st.join("switches.json"));
    for name in ["media-image", "media-negative"] {
        let total = n.get(name).copied().unwrap_or(0).max(1);
        let line: Vec<String> = [1, 3, 10].iter().map(|k| format!("top {k}: {}%", tally.get(&(name.to_string(), *k)).copied().unwrap_or(0) * 100 / total)).collect();
        println!("found exchange holds the picture, {name} ({total}): {}", line.join(", "));
    }
    Ok(())
}
