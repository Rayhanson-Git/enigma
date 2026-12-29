//! acceptance/time.yaml, TL-01, TL-02 and TL-07: the pure functions of 39 §2 to §4.
use enigma_mcp::time_phrase::Window;
use enigma_mcp::time_search::{Row, boosted, days, factor, spread, today_or};
use jiff::civil::Date;

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn window(first: &str, last: &str) -> Window {
    Window { first: day(first), last: day(last), words: "made up".into() }
}

#[test]
fn time_tl_01() {
    let row = |path: &str, anchor: &str, date: &str, score: f32| Row { path: path.into(), anchor: anchor.into(), days: days(date).unwrap(), score };
    let rows = || {
        vec![
            row("B", "t1", "2026-12-07 10:00:00", 0.8),
            row("C", "t2", "2026-12-08", 0.6),
            row("A", "t0", "2026-12-07", 0.3),
            row("A", "t3", "2026-12-07", 0.9),
            row("B", "t4", "2026-12-08", 0.7),
            row("D", "t5", "2026-12-14 23:59:59", 0.5),
            row("E", "t6", "2026-12-15", 1.0),
            row("F", "t7", "2026-12-06", 1.0),
            row("G", "t8", "2026-12-10", 0.0),
            row("H", "s1", "2026-12", 1.0),
            row("I", "s1", "2026", 1.0),
        ]
    };
    let names = |lane: Vec<(String, String)>| lane.into_iter().map(|(p, a)| format!("{p}#{a}")).collect::<Vec<_>>();
    assert_eq!(names(spread(rows(), &window("2026-12-07", "2026-12-14"))), ["A#t3", "B#t4", "D#t5", "C#t2"]);
    assert_eq!(names(spread(rows(), &window("2026-12-07", "2026-12-07"))), ["A#t3", "B#t1"]);
    assert!(names(spread(rows(), &window("2026-12-01", "2026-12-31"))).contains(&"H#s1".to_string()));
    assert!(!names(spread(rows(), &window("2026-12-01", "2026-12-30"))).contains(&"H#s1".to_string()));
    // a note stands once in a slice, so its second row costs no other note its round
    let twice = vec![row("X", "t1", "2026-12-07", 0.9), row("X", "t3", "2026-12-07", 0.8), row("Y", "t1", "2026-12-07", 0.7), row("Z", "t1", "2026-12-08", 0.6), row("W", "t1", "2026-12-08", 0.5)];
    assert_eq!(names(spread(twice, &window("2026-12-07", "2026-12-14"))), ["X#t1", "Z#t1", "Y#t1", "W#t1"]);
    // a month stands at its middle day: in 2026 March is day 74 of 365, slice 1, before a better April row in slice 2
    let year = vec![row("April", "s1", "2026-04-20", 0.9), row("March", "s1", "2026-03", 0.8), row("Second", "s1", "2026-03-10", 0.7)];
    assert_eq!(names(spread(year, &window("2026-01-01", "2026-12-31"))), ["April#s1", "March#s1", "Second#s1"]);
    assert_eq!(days("2028-02"), Some((day("2028-02-01"), day("2028-02-29"))));
    assert_eq!((days("2026"), days("soon"), days("2026-13-01")), (Some((day("2026-01-01"), day("2026-12-31"))), None, None));
}

#[test]
fn time_tl_02() {
    let (w, today) = (window("2026-12-07", "2026-12-13"), day("2026-12-16"));
    let of = |date: Option<&str>| factor(&date.map(|d| days(d).unwrap()).into_iter().collect::<Vec<_>>(), &w, today);
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-9, "{got}, not {want}");
    near(of(None), 1.0);
    near(of(Some("2026-12-10")), 1.1 * (1.0 + 0.2 * (1.0 - 6.0 / 365.0 - 0.5)));
    near(of(Some("2026-12-07")), (1.0 + 0.2 * (1.0 - 3.0 / 7.0 - 0.5)) * (1.0 + 0.2 * (1.0 - 9.0 / 365.0 - 0.5)));
    near(of(Some("2026-12-14")), 0.9 * (1.0 + 0.2 * (1.0 - 2.0 / 365.0 - 0.5)));
    near(of(Some("2020-05-05")), 0.9 * 0.92);
    near(of(Some("2026-12")), 0.9); // partly outside, and its recency never lifts it
    near(of(Some("2026-01")), 0.9 * (1.0 + 0.2 * (1.0 - 319.0 / 365.0 - 0.5))); // aged from 31 January
    near(factor(&[days("2020-01-01").unwrap(), days("2026-12-10").unwrap()], &w, today), of(Some("2026-12-10")));
    let list: Vec<(String, f64)> = (0..52).map(|i| (format!("n{i}"), 1.0 / (i + 1) as f64)).collect();
    let got = boosted(list.clone(), |p| if matches!(p, "n5" | "n51") { vec![days("2026-12-10").unwrap()] } else { vec![] }, &w, today);
    assert_eq!(got.iter().map(|(_, s)| *s).collect::<Vec<_>>(), list.iter().map(|(_, s)| *s).collect::<Vec<_>>(), "the scores keep their row");
    assert_eq!((got[0].0.as_str(), got[1].0.as_str(), got[50].0.as_str(), got[51].0.as_str()), ("n5", "n0", "n50", "n51"));
}

#[test]
fn time_tl_07() {
    let clock = day("2026-12-27");
    assert_eq!([today_or(Some("2026-12-13"), clock), today_or(None, clock), today_or(Some("soon"), clock)], [day("2026-12-13"), clock, clock]);
}
