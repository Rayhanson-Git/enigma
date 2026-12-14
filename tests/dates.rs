//! Date and time edges, in text and through public functions only: they must read the same whatever date library the code uses.
mod common;
use common::*;
use enigma_mcp::librarian::backstop_due;
use enigma_mcp::yaml::{Y, parse_doc};
use enigma_mcp::{facts, focus, mover, notes, recall, sheets, text, vault};
use serde_json::json;

/// A frontmatter value → [display, quoted, the sheets text], or the calendar error.
fn fm(v: &str) -> Result<[String; 3], String> {
    match parse_doc(&format!("v: {v}\n")) {
        Err(e) => Err(e.msg),
        Ok(Some(Y::Map(pairs))) => {
            let y = vault::get(&pairs, "v").unwrap();
            let sheet = match sheets::normalize(y) {
                Y::Str(s) => s,
                other => panic!("{v}: the sheets text is {other:?}"),
            };
            Ok([text::display(y), text::quoted(y), sheet])
        }
        Ok(other) => panic!("{v}: {other:?}"),
    }
}

fn ok(display: &str, quoted: &str, sheet: &str) -> Result<[String; 3], String> {
    Ok([display.to_string(), quoted.to_string(), sheet.to_string()])
}

#[test]
fn frontmatter_dates() {
    assert_eq!(fm("2026-07-05"), ok("2026-07-05", "datetime.date(2026, 7, 5)", "2026-07-05"));
    assert_eq!(fm("2024-02-29"), ok("2024-02-29", "datetime.date(2024, 2, 29)", "2024-02-29"));
    assert_eq!(fm("0001-01-01"), ok("0001-01-01", "datetime.date(1, 1, 1)", "0001-01-01"));
    assert_eq!(fm("9999-12-31"), ok("9999-12-31", "datetime.date(9999, 12, 31)", "9999-12-31"));
    // a date without its zeros is no date to the YAML reader: it stays text
    assert_eq!(fm("2026-7-5"), ok("2026-7-5", "'2026-7-5'", "2026-7-5"));
    assert_eq!(fm("2023-02-29"), Err("that day does not exist in that month".into()));
    assert_eq!(fm("2026-04-31"), Err("that day does not exist in that month".into()));
    assert_eq!(fm("2026-01-00"), Err("that day does not exist in that month".into()));
    assert_eq!(fm("2026-13-01"), Err("the month must be between 1 and 12".into()));
    assert_eq!(fm("2026-00-01"), Err("the month must be between 1 and 12".into()));
    assert_eq!(fm("0000-01-01"), Err("the year must be 1 or later".into()));
}

#[test]
fn frontmatter_datetimes() {
    let dt = |s: &str| fm(&format!("2026-07-05 {s}"));
    assert_eq!(dt("14:30:00"), ok("2026-07-05 14:30:00", "datetime.datetime(2026, 7, 5, 14, 30)", "2026-07-05T14:30:00"));
    assert_eq!(dt("14:30:09"), ok("2026-07-05 14:30:09", "datetime.datetime(2026, 7, 5, 14, 30, 9)", "2026-07-05T14:30:09"));
    assert_eq!(dt("4:05:06"), ok("2026-07-05 04:05:06", "datetime.datetime(2026, 7, 5, 4, 5, 6)", "2026-07-05T04:05:06"));
    assert_eq!(dt("23:59:59"), ok("2026-07-05 23:59:59", "datetime.datetime(2026, 7, 5, 23, 59, 59)", "2026-07-05T23:59:59"));
    assert_eq!(dt("24:00:00"), Err("the hour must be between 0 and 23".into()));
    assert_eq!(dt("10:60:00"), Err("the minute must be between 0 and 59".into()));
    assert_eq!(dt("10:00:60"), Err("the second must be between 0 and 59".into()));
    // fractions: 1, 3, 6 and 9 digits; past six they are cut, not rounded
    assert_eq!(dt("10:00:00.5"), ok("2026-07-05 10:00:00.500000", "datetime.datetime(2026, 7, 5, 10, 0, 0, 500000)", "2026-07-05T10:00:00.500000"));
    assert_eq!(dt("10:00:00.123"), ok("2026-07-05 10:00:00.123000", "datetime.datetime(2026, 7, 5, 10, 0, 0, 123000)", "2026-07-05T10:00:00.123000"));
    assert_eq!(dt("10:00:01.000042"), ok("2026-07-05 10:00:01.000042", "datetime.datetime(2026, 7, 5, 10, 0, 1, 42)", "2026-07-05T10:00:01.000042"));
    assert_eq!(dt("10:00:00.123456789"), ok("2026-07-05 10:00:00.123456", "datetime.datetime(2026, 7, 5, 10, 0, 0, 123456)", "2026-07-05T10:00:00.123456"));
    assert_eq!(dt("10:00:00.0"), ok("2026-07-05 10:00:00", "datetime.datetime(2026, 7, 5, 10, 0)", "2026-07-05T10:00:00"));
    // offsets
    assert_eq!(fm("2026-07-05T10:00:00Z"), ok("2026-07-05 10:00:00+00:00", "datetime.datetime(2026, 7, 5, 10, 0, tzinfo=datetime.timezone.utc)", "2026-07-05T10:00:00+00:00"));
    assert_eq!(
        dt("10:00:00 +02:00"),
        ok("2026-07-05 10:00:00+02:00", "datetime.datetime(2026, 7, 5, 10, 0, tzinfo=datetime.timezone(datetime.timedelta(seconds=7200)))", "2026-07-05T10:00:00+02:00")
    );
    assert_eq!(
        dt("10:00:00.25-05:30"),
        ok(
            "2026-07-05 10:00:00.250000-05:30",
            "datetime.datetime(2026, 7, 5, 10, 0, 0, 250000, tzinfo=datetime.timezone(datetime.timedelta(days=-1, seconds=66600)))",
            "2026-07-05T10:00:00.250000-05:30"
        )
    );
    // the ends of the four-digit years
    assert_eq!(fm("0001-01-01 00:00:00"), ok("0001-01-01 00:00:00", "datetime.datetime(1, 1, 1, 0, 0)", "0001-01-01T00:00:00"));
    assert_eq!(fm("9999-12-31 23:59:59.999999"), ok("9999-12-31 23:59:59.999999", "datetime.datetime(9999, 12, 31, 23, 59, 59, 999999)", "9999-12-31T23:59:59.999999"));
    assert_eq!(fm("2024-02-29 12:00:00"), ok("2024-02-29 12:00:00", "datetime.datetime(2024, 2, 29, 12, 0)", "2024-02-29T12:00:00"));
    assert_eq!(fm("2023-02-29 12:00:00"), Err("that day does not exist in that month".into()));
}

#[test]
fn stamps_in_year_five_and_2026() {
    let five = at(5, 1, 2, 3, 4, 5);
    assert_eq!((text::minute_stamp(&five), text::day(&five), text::clock(&five)), ("0005-01-02 03:04".into(), "0005-01-02".into(), "03:04".into()));
    assert_eq!(mover::second_stamp(&five), "0005-01-02 03:04:05");
    let now = at(2026, 7, 5, 14, 30, 9);
    assert_eq!((text::minute_stamp(&now), text::day(&now), text::clock(&now)), ("2026-07-05 14:30".into(), "2026-07-05".into(), "14:30".into()));
    assert_eq!(mover::second_stamp(&now), "2026-07-05 14:30:09");
    assert_eq!(compact(&now), "20260705-143009");
}

fn due(marker: &str, now: &At) -> bool {
    backstop_due(Some(&json!(marker)), now).unwrap()
}

#[test]
fn librarian_backstop_interval() {
    // a stamp written as the Librarian writes it, and read back 14 days on
    let then = at(2026, 2, 15, 12, 0, 0);
    let stamp = mover::second_stamp(&then);
    assert_eq!(stamp, "2026-02-15 12:00:00");
    assert!(due(&stamp, &plus_days(&then, 14)));
    // across a month end, a leap day and a year end; the whole days are cut toward zero
    assert!(!due(&stamp, &at(2026, 3, 1, 11, 59, 59)));
    assert!(due(&stamp, &at(2026, 3, 1, 12, 0, 0)));
    assert!(!due("2024-02-16 12:00:00", &at(2024, 3, 1, 11, 59, 59)));
    assert!(due("2024-02-16 12:00:00", &at(2024, 3, 1, 12, 0, 0)));
    assert!(!due("2026-12-25 00:00:00", &at(2027, 1, 7, 23, 59, 59)));
    assert!(due("2026-12-25 00:00:00", &at(2027, 1, 8, 0, 0, 0)));
    assert!(!due("2026-07-20 12:00:00", &at(2026, 7, 5, 12, 0, 0)), "a marker in the future");
    assert!(!due("2026-07-20 12:00:00", &at(2026, 7, 6, 12, 0, 0)));
    // the reader takes what chrono's %Y-%m-%d %H:%M:%S took
    assert!(due("2026-2-15 1:2:3", &at(2026, 3, 1, 1, 2, 3)));
    assert!(!due("2026-2-15 1:2:3", &at(2026, 3, 1, 1, 2, 2)));
    assert!(due("+2026-02-15 12:00:00", &at(2026, 3, 1, 12, 0, 0)));
    assert!(due(" 2026-02-15    12:00:00", &at(2026, 3, 1, 12, 0, 0)));
    assert!(due("2026-02-15\u{3000}12:00:00", &at(2026, 3, 1, 12, 0, 0)));
    assert!(due("2026-\u{a0}2-15 12:00:\u{2003}00", &at(2026, 3, 1, 12, 0, 0)));
    // a leap second reads as the second after :59
    assert!(!due("2026-02-15 12:00:60", &at(2026, 3, 1, 12, 0, 59)));
    assert!(due("2026-02-15 12:00:60", &at(2026, 3, 1, 12, 1, 0)));
    for bad in ["2026-02-15T12:00:00", "2026-02-15 12:00", "2026-02-15 12:00:00 ", "2026-02-30 12:00:00", "2026-02-15 24:00:00", "+ 2026-02-15 12:00:00"] {
        let e = backstop_due(Some(&json!(bad)), &then).unwrap_err();
        assert_eq!(e.msg, format!("{} is not a time in the form YYYY-MM-DD HH:MM:SS", text::quote_str(bad)), "{bad}");
    }
}

#[test]
fn claim_dates_as_chrono_read_them() {
    let p = |raw: &str| facts::parse(raw).map(|(d, t)| (d.unwrap_or_default(), t));
    let dated = |d: &str| Some((d.to_string(), "the claim".to_string()));
    assert_eq!(p("2026-07-05: the claim"), dated("2026-07-05"));
    assert_eq!(p("2024-02-29: the claim"), dated("2024-02-29"));
    assert_eq!(p("0000-01-01: the claim"), dated("0000-01-01"));
    assert_eq!(p("+2026-7-05: the claim"), dated("+2026-7-05"));
    assert_eq!(p("-001-01-01: the claim"), dated("-001-01-01"));
    assert_eq!(p("2026-\u{a0}7-5: the claim"), dated("2026-\u{a0}7-5"));
    assert_eq!(p("2026-07- 5: the claim"), dated("2026-07- 5"));
    for undated in ["2026-02-29: the claim", "2026-13-01: the claim", "2026-7-5xx: the claim", "2026-7-05 : the claim", "+ 2026-7-5: the claim", "20260-1-01: the claim"] {
        assert_eq!(p(undated), Some((String::new(), undated.to_string())), "{undated}");
    }
}

#[test]
fn due_dates() {
    assert!(notes::validate_due("2024-02-29").is_ok());
    assert!(notes::validate_due("2026-3-5").is_ok());
    assert!(notes::validate_due("2026-03- 5").is_ok());
    assert_eq!(notes::validate_due("2026-02-29").unwrap_err().msg, "that day does not exist in that month");
    assert_eq!(notes::validate_due("0000-01-01").unwrap_err().msg, "the year must be 1 or later");
}

#[test]
fn recall_seven_days_back() {
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    let since = |now: At, s: Option<&str>| recall::digest(&open(&d), st.path(), s, &now).unwrap()["since"].as_str().unwrap().to_string();
    assert_eq!(since(at(2026, 3, 3, 10, 0, 0), None), "2026-02-24");
    assert_eq!(since(at(2024, 3, 3, 0, 0, 0), None), "2024-02-25");
    assert_eq!(since(at(2026, 1, 3, 23, 59, 59), None), "2025-12-27");
    assert_eq!(since(at(2026, 7, 5, 14, 30, 0), Some("2024-2-29")), "2024-02-29");
    assert_eq!(since(at(2026, 7, 5, 14, 30, 0), Some("0000-01-01")), "0000-01-01");
    assert!(recall::digest(&open(&d), st.path(), Some("2023-02-29"), &now()).is_err());
}

const PROFILE: &str = "# Profile\n\n## What he is building\n- He builds Enigma.\n";

/// A proposal made on `created` for a time-bound section → the notices of focus apply at `now`.
fn focus_apply(created: &str, now: &At) -> Vec<String> {
    let d = mini_vault();
    let st = tempfile::tempdir().unwrap();
    std::fs::write(st.path().join("switches.json"), json!({"mode": "lite", "seal": "on", "focus_edits": "off"}).to_string()).unwrap();
    enigma_mcp::profile::publish(st.path(), PROFILE).unwrap();
    let p = json!([{"id": "p1", "section": "What he is building", "old": "- He builds Enigma.", "new": "- He builds Enigma 2.", "source": "Daily.md", "created": created, "status": "pending"}]);
    std::fs::write(st.path().join("profile/proposals.json"), p.to_string()).unwrap();
    focus::apply(&open(&d), st.path(), now).unwrap()
}

#[test]
fn focus_waits_seven_days() {
    let applied = |created: &str, now: At| {
        let n = focus_apply(created, &now);
        assert!(n.len() <= 1, "{n:?}");
        n.first().map(|l| l.split(' ').next().unwrap().to_string())
    };
    assert_eq!(applied("2026-02-26", at(2026, 3, 4, 23, 59, 59)), None);
    assert_eq!(applied("2026-02-26", at(2026, 3, 5, 0, 0, 0)), Some("2026-03-05".into()));
    assert_eq!(applied("2024-02-26", at(2024, 3, 3, 12, 0, 0)), None);
    assert_eq!(applied("2024-02-26", at(2024, 3, 4, 12, 0, 0)), Some("2024-03-04".into()));
    assert_eq!(applied("2026-12-28", at(2027, 1, 3, 12, 0, 0)), None);
    assert_eq!(applied("2026-12-28", at(2027, 1, 4, 12, 0, 0)), Some("2027-01-04".into()));
    // the stored day is read as chrono read %Y-%m-%d; one it cannot read counts from today and so never comes due
    assert_eq!(applied("2026-2-26", at(2026, 3, 5, 0, 0, 0)), Some("2026-03-05".into()));
    assert_eq!(applied(" +2026-02-\u{3000}26", at(2026, 3, 5, 0, 0, 0)), Some("2026-03-05".into()));
    assert_eq!(applied("2026-02-26T00:00:00", at(2026, 3, 5, 0, 0, 0)), None);
    assert_eq!(applied("9999-12-31", at(9999, 12, 31, 12, 0, 0)), None);
}

#[cfg(unix)]
mod local_time {
    //! A time stamp turned into local wall-clock time, in a child process with `TZ` set.
    use super::common::{Mcp, bin, mini_vault, objects, texts, vault_with};
    use serde_json::{Value, json};
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::time::{Duration, UNIX_EPOCH};

    // (file, seconds since the epoch): each side of the 2026 clock changes in New York, a summer evening, and before 1970
    const FILES: [(&str, i64); 6] = [
        ("Spring before.md", 1_772_953_140), // 2026-03-08 06:59 UTC
        ("Spring after.md", 1_772_953_200),  // 2026-03-08 07:00 UTC
        ("Autumn first.md", 1_793_511_000),  // 2026-11-01 05:30 UTC
        ("Autumn second.md", 1_793_514_600), // 2026-11-01 06:30 UTC
        ("Summer.md", 1_783_282_500),        // 2026-07-05 20:15 UTC
        ("Old.md", -3600),                   // 1969-12-31 23:00 UTC
    ];

    fn vault() -> tempfile::TempDir {
        let d = vault_with(&FILES.map(|(f, _)| (f, "# note\n")));
        for (f, secs) in FILES {
            let t = if secs < 0 { UNIX_EPOCH - Duration::from_secs(secs.unsigned_abs()) } else { UNIX_EPOCH + Duration::from_secs(secs as u64) };
            std::fs::File::options().write(true).open(d.path().join(f)).unwrap().set_modified(t).unwrap();
        }
        d
    }

    type Rows = Vec<(String, String)>;

    fn by_path(rows: &[Value]) -> Rows {
        let mut v: Vec<(String, String)> = rows.iter().map(|r| (r["path"].as_str().unwrap().to_string(), r["modified"].as_str().unwrap().to_string())).collect();
        v.sort();
        v
    }

    /// (list_recent, the digest's recent notes) under `tz`.
    fn modified(tz: &str) -> (Rows, Rows) {
        let d = vault();
        let st = tempfile::tempdir().unwrap();
        let mut m = Mcp::vault(d.path(), st.path(), &[("TZ", tz)]);
        let recent = by_path(&objects(&m.call("list_recent", json!({"n": 10}))));
        let b: Value = serde_json::from_str(&texts(&m.call("recall_bundle", json!({"mode": "digest", "since": "1960-01-01"})))[0]).unwrap();
        m.close();
        (recent, by_path(b["recent_notes"]["notes"].as_array().unwrap()))
    }

    fn rows(list: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = list.iter().map(|(p, m)| (p.to_string(), m.to_string())).collect();
        v.sort();
        v
    }

    #[test]
    fn behind_utc_across_the_clock_changes() {
        let (recent, digest) = modified("America/New_York");
        let mut want = vec![
            ("Spring before.md", "2026-03-08 01:59"),
            ("Spring after.md", "2026-03-08 03:00"),
            ("Autumn first.md", "2026-11-01 01:30"),
            ("Autumn second.md", "2026-11-01 01:30"),
            ("Summer.md", "2026-07-05 16:15"),
        ];
        assert_eq!(recent, rows(&[want.clone(), vec![("Old.md", "1969-12-31 18:00")]].concat()));
        // the digest reads a time before 1970 as 1970-01-01 00:00 UTC
        want.push(("Old.md", "1969-12-31 19:00"));
        assert_eq!(digest, rows(&want));
    }

    #[test]
    fn ahead_of_utc() {
        let (recent, digest) = modified("Asia/Kolkata");
        let want = [
            ("Spring before.md", "2026-03-08 12:29"),
            ("Spring after.md", "2026-03-08 12:30"),
            ("Autumn first.md", "2026-11-01 11:00"),
            ("Autumn second.md", "2026-11-01 12:00"),
            ("Summer.md", "2026-07-06 01:45"),
        ];
        assert_eq!(recent, rows(&[want.to_vec(), vec![("Old.md", "1970-01-01 04:30")]].concat()));
        assert_eq!(digest, rows(&[want.to_vec(), vec![("Old.md", "1970-01-01 05:30")]].concat()));
    }

    /// The session-start health line for a night that started at `started` and never finished, under `tz`.
    fn unfinished_night(started: i64, tz: &str) -> String {
        let (vault, state, night) = (mini_vault(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(state.path().join("switches.json"), json!({"pulse": "on", "night_home": night.path()}).to_string()).unwrap();
        std::fs::write(night.path().join("night-finished.stamp"), json!({"finished": started - 100, "exit": 0}).to_string()).unwrap();
        std::fs::write(night.path().join("night-started.stamp"), started.to_string()).unwrap();
        let mut c = Command::new(bin());
        c.args(["hook", "session-start"]).env("ENIGMA_VAULT_PATH", vault.path()).env("ENIGMA_STATE_DIR", state.path()).env("TZ", tz).env_remove("ENIGMA_CHILD");
        for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("OPENCLAW") || k.starts_with("CLAUDE_CODE_")) {
            c.env_remove(k);
        }
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let payload = json!({"cwd": "/work/Lighthouse", "source": "startup", "hook_event_name": "SessionStart"});
        child.stdin.take().unwrap().write_all(payload.to_string().as_bytes()).unwrap();
        let out = String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).into_owned();
        let at = out.find("started at ").unwrap_or_else(|| panic!("{out}"));
        out[at..].split(" and did not finish").next().unwrap().to_string()
    }

    #[test]
    fn health_line_in_local_time() {
        assert_eq!(unfinished_night(1_772_953_140, "America/New_York"), "started at 01:59 on 2026-03-08");
        assert_eq!(unfinished_night(1_772_953_200, "America/New_York"), "started at 03:00 on 2026-03-08");
        assert_eq!(unfinished_night(1_793_514_600, "America/New_York"), "started at 01:30 on 2026-11-01");
        assert_eq!(unfinished_night(1_783_282_500, "Asia/Kolkata"), "started at 01:45 on 2026-07-06");
        assert_eq!(unfinished_night(1_783_282_500, "UTC"), "started at 20:15 on 2026-07-05");
    }
}
