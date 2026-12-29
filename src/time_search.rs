//! What a search does with the time its question names (39 §2 to §4), in pure functions.
use crate::time_phrase::Window;
use jiff::civil::Date;

/// The most notes the time lane holds, and the most the boosts reorder.
pub const DEPTH: usize = 50;
const SLICES: i64 = 8;

/// The local day, or the one `ENIGMA_TODAY` puts in its place for measuring (39 §2).
pub fn today() -> Date {
    today_or(crate::config::var("ENIGMA_TODAY").as_deref(), crate::text::now().date())
}

pub fn today_or(put: Option<&str>, clock: Date) -> Date {
    put.and_then(|day| day.parse().ok()).unwrap_or(clock)
}

/// The first and last day of a stored date: a day (with or without a clock), a month or a year.
pub fn days(date: &str) -> Option<(Date, Date)> {
    let day = |text: &str| text.parse::<Date>().ok();
    match date.len() {
        4 => day(&format!("{date}-01-01")).map(|first| (first, first.last_of_year())),
        7 => day(&format!("{date}-01")).map(|first| (first, first.last_of_month())),
        _ => day(date.get(..10)?).map(|day| (day, day)),
    }
}

fn between(a: Date, b: Date) -> i64 {
    i64::from(a.until(b).map_or(0, |span| span.get_days()))
}

fn middle((first, last): (Date, Date)) -> f64 {
    between(Date::ZERO, first) as f64 + between(first, last) as f64 / 2.0
}

fn inside(window: &Window, (first, last): (Date, Date)) -> bool {
    window.first <= first && last <= window.last
}

/// One row the lane may use: a note, the anchor of the row, its date and its score.
pub struct Row {
    pub path: String,
    pub anchor: String,
    pub days: (Date, Date),
    pub score: f32,
}

/// The notes of the window in the lane's order, each with the anchor of the row that placed it (39 §3).
pub fn spread(rows: Vec<Row>, window: &Window) -> Vec<(String, String)> {
    let length = between(window.first, window.last) + 1;
    let start = middle((window.first, window.first));
    let mut slices: Vec<Vec<Row>> = (0..SLICES).map(|_| vec![]).collect();
    for row in rows.into_iter().filter(|r| r.score > 0.0 && inside(window, r.days)) {
        let day = (middle(row.days) - start) as i64;
        slices[(SLICES * day / length) as usize].push(row);
    }
    let better = |a: &Row, b: &Row| b.score.total_cmp(&a.score).then_with(|| a.path.cmp(&b.path));
    let mut seen = std::collections::HashSet::new();
    for slice in &mut slices {
        slice.sort_by(better);
        seen.clear();
        slice.retain(|r| seen.insert(r.path.clone()));
    }
    seen.clear();
    let mut out = vec![];
    let mut slices: Vec<_> = slices.into_iter().map(Vec::into_iter).collect();
    loop {
        let mut round: Vec<Row> = slices.iter_mut().filter_map(Iterator::next).collect();
        if round.is_empty() {
            return out;
        }
        round.sort_by(better);
        out.extend(round.into_iter().filter(|r| seen.insert(r.path.clone())).map(|r| (r.path, r.anchor)));
    }
}

/// Closeness times recency for a note of these dates (39 §4 rules 2 to 5).
pub fn factor(dates: &[(Date, Date)], window: &Window, today: Date) -> f64 {
    let centre = middle((window.first, window.last));
    let far = |d: &(Date, Date)| (middle(*d) - centre).abs();
    let Some(date) = dates.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else { return 1.0 };
    let length = (between(window.first, window.last) + 1) as f64;
    let closeness = if inside(window, *date) { 1.0 - far(date) / length } else { 0.0 };
    let recency = (1.0 - between(date.1, today) as f64 / 365.0).clamp(0.1, 1.0);
    let boost = |x: f64| 1.0 + 0.2 * (x - 0.5);
    let aged = if date.0 == date.1 { boost(recency) } else { boost(recency).min(1.0) };
    boost(closeness) * aged
}

/// The fused notes with the first 50 ordered anew by place, closeness and recency (39 §4). `dates` gives a note's dates.
pub fn boosted(notes: Vec<(String, f64)>, dates: impl Fn(&str) -> Vec<(Date, Date)>, window: &Window, today: Date) -> Vec<(String, f64)> {
    let n = notes.len().min(DEPTH);
    let base = |i: usize| if n < 2 { 1.0 } else { 1.0 - 0.9 * i as f64 / (n - 1) as f64 };
    let mut order: Vec<(usize, f64)> = (0..n).map(|i| (i, base(i) * factor(&dates(&notes[i].0), window, today))).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out: Vec<(String, f64)> = order.iter().enumerate().map(|(place, (i, _))| (notes[*i].0.clone(), notes[place].1)).collect();
    out.extend(notes.into_iter().skip(n));
    out
}
