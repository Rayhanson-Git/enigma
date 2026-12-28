//! acceptance/redact.yaml
use enigma_mcp::redact::{redact, sensitive};

#[test]
fn redact_rd_01() {
    let pem = "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAAB3Nza\nC1yc2E\n-----END OPENSSH PRIVATE KEY-----";
    let samples = [
        "AKIAABCDEFGHIJKLMNOP",
        "ghp_abcdefghijklmnopqrstuvwxyz0123456789",
        "sk-ant-api03-abcdefghijklmnopqrstuv",
        "xoxb-1234567890-abcdefghij",
        "AIzaSyA1234567890abcdefghijklmnopqrstuv",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcdefghijklmnop",
        "Bearer abcdefghijklmnopqrstuvwxyz012345",
        pem,
    ];
    for s in samples {
        let (out, n) = redact(&format!("before {s} after"));
        assert_eq!(n, 1, "{s}");
        assert_eq!(out, "before [redacted] after", "{s}");
    }
}

#[test]
fn redact_rd_02() {
    for (input, want) in [("password: hunter22", "password: [redacted]"), ("API_KEY=abcdef123", "API_KEY=[redacted]"), ("Token = qwerty12", "Token = [redacted]")] {
        assert_eq!(redact(input), (want.to_string(), 1), "{input}");
    }
}

#[test]
fn redact_rd_03() {
    let prose = "I keep forgetting my password is short. The token: abc. Commit 3f2a9c1 fixed it.";
    assert_eq!(redact(prose), (prose.to_string(), 0));
    assert!(!sensitive(prose));
    assert!(sensitive("my key is AKIAABCDEFGHIJKLMNOP"));
}

#[test]
fn redact_rd_04() {
    for (input, want) in [
        ("POSTGRES_PASSWORD=Sup3rS3cret!", "POSTGRES_PASSWORD=[redacted]"),
        ("JWT_SECRET=abcdef123456", "JWT_SECRET=[redacted]"),
        ("client_secret: abcdef123456", "client_secret: [redacted]"),
        ("GITHUB_TOKEN=abcdef123456", "GITHUB_TOKEN=[redacted]"),
        ("AWS_SECRET_ACCESS_KEY=abcdef123456", "AWS_SECRET_ACCESS_KEY=[redacted]"),
        ("SECRET_KEY=abcdef123456", "SECRET_KEY=[redacted]"),
        (r#"{"password": "correct horse battery"}"#, r#"{"password": [redacted]"#),
        ("clientSecret: abcdef123456", "clientSecret: [redacted]"),
        (r#""refreshToken": "abcdef123456""#, r#""refreshToken": [redacted]"#),
        ("dbpassword=abcdef123456", "dbpassword=[redacted]"),
        // what follows a quoted value up to a space is part of the value, as it was before quotes were read
        (r#"token="abcdefgh"+"ijklmnop""#, "token=[redacted]"),
        (r#""password": "abcdefgh\"ijklmnop""#, r#""password": [redacted]"#),
        ("password='abcdefgh'ijklmnop", "password=[redacted]"),
    ] {
        assert_eq!(redact(input), (want.to_string(), 1), "{input}");
    }
    let (out, n) = redact(r#""token": "ghp_abcdefghijklmnopqrstuvwxyz0123456789""#);
    assert_eq!(n, 1, "{out}");
    assert!(!out.contains("ghp_") && !out.contains("abcdefghij"), "{out}");
    for template in [enigma_mcp::extractor::PROMPT, enigma_mcp::consolidate::PROMPT, enigma_mcp::keys::PROMPT] {
        assert_eq!(redact(template).1, 0);
    }
}

#[test]
fn redact_rd_05() {
    // 27 §1: a quoted value too short for the quoted reading is read plain, quotes included, and redacted
    for input in [r#"password="abcde""#, r#"password="hunter2secret"#, "password='abcde'"] {
        assert_eq!(redact(input), ("password=[redacted]".to_string(), 1), "{input}");
    }

    // the bound is 6 characters, for every label; each label word and each way a name is built
    check("password: abc123", "password: [redacted]", 1);
    check("pw: abcdef", "pw: [redacted]", 1);
    check("DB_PASS=abc123", "DB_PASS=[redacted]", 1);
    stays(&["password: abcde", "pw: abcde", "DB_PASS=abcde", "password: user: hunter22"]);
    for (input, want) in [
        ("pwd=hunter22", "pwd=[redacted]"),
        ("PASSWD=hunter22", "PASSWD=[redacted]"),
        ("api key: abcdef123", "api key: [redacted]"),
        ("api-key: abcdef123", "api-key: [redacted]"),
        ("apikey=abcdef123", "apikey=[redacted]"),
        ("token-2: abcdef123", "token-2: [redacted]"),
        ("TOKEN_2=abcdef123", "TOKEN_2=[redacted]"),
        ("'token'=abcdefgh", "'token'=[redacted]"),
        ("'pw': hunter22", "'pw': [redacted]"),
    ] {
        check(input, want, 1);
    }
}

/// The output and count of one text; a redacted text redacted again is itself (27 §1, RD-10).
fn check(input: &str, want: &str, n: usize) {
    assert_eq!(redact(input), (want.to_string(), n), "{input}");
    assert_eq!(redact(want), (want.to_string(), 0), "again: {want}");
    assert_eq!(sensitive(input), n > 0, "{input}");
}

fn stays(texts: &[&str]) {
    for text in texts {
        check(text, text, 0);
    }
}

const BASIC: &str = "dXNlcjpodW50ZXIyMg==";

#[test]
fn redact_rd_06() {
    for (input, want) in [
        ("postgres://app:hunter22@db.example/main", "postgres://app:[redacted]@db.example/main"),
        ("redis://:hunter22@cache:6379/0", "redis://:[redacted]@cache:6379/0"),
        ("HTTPS://App:hunter22@host.example", "HTTPS://App:[redacted]@host.example"),
        ("see https://app:p@ss/w0rd@host.example/x now", "see https://app:[redacted]@host.example/x now"),
        ("git+ssh://app:hunter22@host.example/r.git", "git+ssh://app:[redacted]@host.example/r.git"),
        ("h2://app:hunter22@db.example", "h2://app:[redacted]@db.example"),
        ("s3://app:hunter22@bucket.example", "s3://app:[redacted]@bucket.example"),
        // no shortest password, and a colon inside it goes with it
        ("https://app:x@host.example", "https://app:[redacted]@host.example"),
        ("postgres://app:root@db.example/main", "postgres://app:[redacted]@db.example/main"),
        ("postgres://app:hunt:er22@db.example", "postgres://app:[redacted]@db.example"),
        ("postgres://app:hunter:22/x@db.example", "postgres://app:[redacted]@db.example"),
        // six digits are no port
        ("postgres://app:123456/x@db.example/main", "postgres://app:[redacted]@db.example/main"),
        // a link with a port hides nothing that follows it without white space
        (
            r#""Env":["API_URL=http://api:8080/","DATABASE_URL=postgres://app:hunter22@db:5432/main"]"#,
            r#""Env":["API_URL=http://api:8080/","DATABASE_URL=postgres://app:[redacted]@db:5432/main"]"#,
        ),
        ("http://localhost:8080/?next=https://app:hunter22@host.example/", "http://localhost:8080/?next=https://app:[redacted]@host.example/"),
        // the named cost: a port with no `/`, `?` or `#` after it, and an `@` further on
        (r#"{"url":"http://localhost:8080","email":"me@host.example"}"#, r#"{"url":"http://localhost:[redacted]@host.example"}"#),
    ] {
        check(input, want, 1);
    }
    stays(&[
        "https://name@host.example/x",
        "http://localhost:5173/@vite/client",
        "https://host.example:8443/a?to=me@host.example",
        "https://host.example:50051/a?to=me@host.example",
        "https://host.example:8443?to=me@host.example",
        "https://host.example:443#me@host.example",
        "http://host.example:9/@x",
        "redis://:6379/@x",
        "mailto:me@host.example",
        "ssh://git@host.example:22/repo.git",
        "https://app:@host.example",
        "https://host.example/wiki/Help:Contents?ref=me@host.example",
        "at 10:30 write to me@host.example",
        // the named limit: a password that begins like a port is let through
        "mysql://root:2024#Winter@db.example/shop",
    ]);
}

#[test]
fn redact_rd_07() {
    for (input, want) in [
        ("DB_PASS=hunter22", "DB_PASS=[redacted]"),
        (r#"MAIL_PASS="two words here""#, "MAIL_PASS=[redacted]"),
        ("smtp_pass: hunter22", "smtp_pass: [redacted]"),
        ("DB_PW=hunter22", "DB_PW=[redacted]"),
        ("SMTP-PW: hunter22", "SMTP-PW: [redacted]"),
        ("wifi pw: hunter22", "wifi pw: [redacted]"),
        ("Pw = hunter22", "Pw = [redacted]"),
        ("line one\npw: hunter22", "line one\npw: [redacted]"),
        ("db2pw=hunter22", "db2pw=[redacted]"),
        ("pw\u{a0}:\u{a0}hunter22", "pw\u{a0}:\u{a0}[redacted]"),
        // at the end of any name, when the value is in quotes
        ("pass: 'hunter22'", "pass: [redacted]"),
        (r#"dbPass = "hunter22""#, "dbPass = [redacted]"),
        (r#"DBPASS="hunter22""#, "DBPASS=[redacted]"),
        ("smtpPw: 'hunter22'", "smtpPw: [redacted]"),
        (r#"{"pass": "hunter22"}"#, r#"{"pass": [redacted]"#),
        // the named costs: a name that is no password, and an everyday word before a quoted value
        ("last_pass = datetime.now()", "last_pass = [redacted]"),
        (r#"compass: "northwest""#, "compass: [redacted]"),
    ] {
        check(input, want, 1);
    }
    stays(&[
        // `pass` alone is an everyday word: with a plain value it is no label, and that is a choice
        "pass: hunter22",
        "Pass = hunter22",
        "First pass: outline; second pass: details",
        "Season pass: Arsenal renewed for next year",
        "--- PASS: TestLogin (0.01s)",
        "LastPass: migrated to Bitwarden last year",
        "DBPASS=hunter22",
        "dbPass = hunter22",
        "BYPASS=enabled",
        "COMPASS: NORTHWEST",
        "compass: northwest",
        "bypass=enabled",
        "pass-through: enabled",
        "db-pass: hunter22",
        "DB_PASS_PROD=hunter22",
        r#"{"name":"t1","pass":false}"#,
        // a letter before `pw`, in any alphabet
        "WPW: diagnosed in 2019",
        "épw: hunter22",
        "wifi pw: 1234",
        // the value of `pass` and `pw` stands on their own line
        "DB_USER=app\nDB_PASS=\nDB_HOST=localhost",
        "wifi pw:\n\nRemember to call the plumber",
        "Boarding pass:\nFlight BA117 at nine",
        "pw\n: hunter22",
    ]);
    // an empty `pw:` takes nothing from the next line, so the label there is still read
    check("smtp:\n  user: app\n  pw:\n  token: hunter22hunter22", "smtp:\n  user: app\n  pw:\n  token: [redacted]", 1);

    // `pass` before quotes: 6 or more characters between quotes that close on the label's own line, or it is no label
    check("pass: 'ab cde'", "pass: [redacted]", 1);
    check(r#"pw: "1234""#, "pw: [redacted]", 1);
    stays(&["pass: 'ab cd'", r#"{"user":"admin","pass":"admin"}"#, r#"pass: "abcde""#, r#"pass: "hunter2secret"#, "pass:\n\"hunter22x\"", "pass\n: \"hunter22x\""]);
    // white space on a line is every white space but CR and LF, and only CR and LF end a line
    check("pw:\u{2003}hunter22", "pw:\u{2003}[redacted]", 1);
    check("DB_PASS=\u{2028}DB_HOST=localhost", "DB_PASS=\u{2028}[redacted]", 1);
    // a value that is the mark already, in quotes of either kind, is left
    stays(&["pw: '[redacted]'", r#"pw: "[redacted]""#]);
    check("token: [redacted]x", "token: [redacted]", 1);
}

#[test]
fn redact_rd_08() {
    for (input, want) in [
        (format!("Authorization: Basic {BASIC}"), "Authorization: Basic [redacted]".to_string()),
        (format!(r#""Authorization": "Basic {BASIC}","#), r#""Authorization": "Basic [redacted]","#.to_string()),
        (format!("'Authorization': 'Basic {BASIC}'"), "'Authorization': 'Basic [redacted]'".to_string()),
        (format!("Proxy-Authorization: basic {BASIC}"), "Proxy-Authorization: basic [redacted]".to_string()),
        (format!("X_AUTHORIZATION=Basic {BASIC}"), "X_AUTHORIZATION=Basic [redacted]".to_string()),
        (format!("Authorization : Basic  {BASIC}"), "Authorization : Basic  [redacted]".to_string()),
        (format!("Authorization:\tBasic\t\t{BASIC}"), "Authorization:\tBasic\t\t[redacted]".to_string()),
        (format!("Authorization:\u{a0}Basic\u{a0}{BASIC}"), "Authorization:\u{a0}Basic\u{a0}[redacted]".to_string()),
        ("AUTHORIZATION=Token hunter22hunter22".to_string(), "AUTHORIZATION=Token [redacted]".to_string()),
        ("Authorization: Bearer hunter22".to_string(), "Authorization: Bearer [redacted]".to_string()),
        ("Authorization: Negotiate YIIhunter22".to_string(), "Authorization: Negotiate [redacted]".to_string()),
        ("authorization:NTLM\tTlRMhunter22".to_string(), "authorization:NTLM\t[redacted]".to_string()),
        // 6 characters are enough, 5 are not (below)
        ("Authorization: Basic abcde1".to_string(), "Authorization: Basic [redacted]".to_string()),
        // 20 or more characters: the whole-match rule took it, and it is not counted twice
        ("Authorization: Bearer abcdefghijklmnopqrstuvwxyz012345".to_string(), "Authorization: [redacted]".to_string()),
        // the named limit: the whole-match rule stops at a character it does not know, and the rest stays
        ("Authorization: Bearer abcdefghijklmnopqrstuvwx:yz012345".to_string(), "Authorization: [redacted]:yz012345".to_string()),
    ] {
        check(&input, &want, 1);
    }
    stays(&[
        "Authorization: pending review by the insurer",
        "Authorization: Basic abcd1",
        // a word in small letters is no value
        "Authorization: Basic auth",
        "Prior authorization: Basic coverage approved",
        "Authorization: token expired yesterday",
        "Authorization: Basic authentication sends the name and password in base64",
        // a placeholder is no value
        "Authorization: Bearer <token>",
        "Authorization: Bearer $API_TOKEN",
        "Authorization: Bearer ${API_TOKEN}",
        "Authorization: Basic <base64>",
        "Authorization: Bearer {token}",
        // the scheme word stands on the header's own line, and the word ends the name
        &format!("Authorization:\nBasic {BASIC}"),
        &format!("Basic {BASIC}"),
        &format!("AUTHORIZATION_HEADER=Basic {BASIC}"),
    ]);

    // only a run of the small letters a to z is a word: capitals or other letters make a value
    check("Authorization: Basic QWxhZGRpbjpPcGVu", "Authorization: Basic [redacted]", 1);
    check("Authorization: Basic übergröße", "Authorization: Basic [redacted]", 1);
    stays(&["Authorization: Basic\nabcdef12"]);
}

#[test]
fn redact_rd_09() {
    for (input, want) in [
        ("Cookie: sid=abc123; theme=dark", "Cookie: [redacted]"),
        ("Set-Cookie: id=a3fWa; Path=/; HttpOnly\nthe next line stays", "Set-Cookie: [redacted]\nthe next line stays"),
        ("set-cookie: id=a3fWa\r\nnext", "set-cookie: [redacted]\r\nnext"),
        (r#""Cookie": "sid=abc123""#, r#""Cookie": "[redacted]"#),
        ("'Cookie': 'sid=abc123'", "'Cookie': '[redacted]"),
        (r#"document.cookie = "sid=abc123""#, r#"document.cookie = "[redacted]"#),
        ("Cookie:\tsid=abc123", "Cookie:\t[redacted]"),
        ("Cookie:\u{a0}sid=abc123", "Cookie:\u{a0}[redacted]"),
        ("XSRF_COOKIE=a=b", "XSRF_COOKIE=[redacted]"),
        ("Cookie: sid=", "Cookie: [redacted]"),
        ("Cookie: a.b-c_d=1", "Cookie: [redacted]"),
        // the named cost: the word in a sentence, then a name and `=`
        ("Third-party cookie: blocked=true in Safari", "Third-party cookie: [redacted]"),
    ] {
        check(input, want, 1);
    }
    stays(&[
        "Cookie: chocolate chip",
        "Cookie:\nsid=abc123",
        "Cookie\n: sid=abc123",
        "cookies: sid=abc123",
        "Cookie: 2 = two",
        "Cookie: oatmeal;raisin=best",
        // a name holds letters, digits, `_`, `.` and `-` only: a link is no name
        "Favourite cookie: https://bakery.example/r?id=12",
        r#"cookie = make_cookie(name="theme", value="dark")"#,
    ]);

    // the cookie's name is never empty, and a line ends at CR or LF only
    stays(&["cookie == null", r#"if (cookie === "") return null;"#, "Cookie: =abc"]);
    check("Cookie: sid=abc123\u{2028}Call the plumber", "Cookie: [redacted]", 1);
}

#[test]
fn redact_rd_10() {
    // labels come before links, `Authorization` and cookies; links before `Authorization`; `Authorization` before cookies
    check("Cookie: token=abcdefgh", "Cookie: [redacted]", 2);
    check("Set-Cookie: sid=ghp_abcdefghijklmnopqrstuvwxyz0123456789", "Set-Cookie: [redacted]", 2);
    check("DB_PASS=postgres://app:hunter22@db.example/main", "DB_PASS=[redacted]", 1);
    check("postgres://app:ghp_abcdefghijklmnopqrstuvwxyz0123456789@db.example", "postgres://app:[redacted]@db.example", 1);
    check("Authorization: Token ghp_abcdefghijklmnopqrstuvwxyz0123456789", "Authorization: Token [redacted]", 1);
    check("Cookie: Authorization=Basic abcdefg1", "Cookie: [redacted]", 2);
    check("Cookie: u=postgres://app:hunter22@db.example", "Cookie: [redacted]", 2);
    check("Authorization: Basic https://app:hunter22@host.example", "Authorization: Basic [redacted]", 2);
    // a label after a link in one run: the label is read first, so the link rule cannot cut its value in two
    check(
        "jdbc:sqlserver://db.example:1433;databaseName=main;user=sa;password=P@ssw0rd99;",
        "jdbc:sqlserver://db.example:1433;databaseName=main;user=sa;password=[redacted];",
        1,
    );
    check(r#"{"url":"http://localhost:8080","password":"P@ssw0rd99"}"#, r#"{"url":"http://localhost:8080","password":[redacted]"#, 1);
    // a label inside an `Authorization` value, quoted: nothing of it stays
    check(r#"Authorization: Token token="hunter22hunter22""#, "Authorization: Token [redacted]", 2);
    check(r#"Authorization: Basic pw="aa bbb""#, "Authorization: Basic [redacted]", 2);
    check(
        "DB_PASS=http://localhost:8080/x,postgres://app:hunter22@db.example/main",
        "DB_PASS=[redacted],postgres://app:[redacted]@db.example/main",
        2,
    );

    // `pw` and `_pass` before the quoted rule, the quoted rule before links
    check("pw: pass='abc defgh'", "pw: [redacted] defgh'", 1);
    check("postgres://dbpass:'hunter22'@db.example", "postgres://dbpass:[redacted]", 1);
}

#[test]
fn redact_rd_11() {
    // a value that is itself a name and its `:` or `=` takes the rest of its line with it, for every label
    check("pw: password: hunter22", "pw: [redacted]", 2);
    check("x_pass: {token: hunter22hunter}", "x_pass: [redacted]", 2);
    check(r#""pw": {"password": "hunter22"}"#, r#""pw": [redacted]"#, 2);
    check("secret: {token: hunter22hunter}", "secret: [redacted]", 1);
    check("password:\n  token: hunter22hunter22\nnext line", "password:\n  [redacted]\nnext line", 1);
    // the old labels still take a value from the next line
    check("password:\nhunter22", "password:\n[redacted]", 1);

    // a name ends in `=` as well as `:`; what is glued to a quoted value is read the same way; the line end stays
    check("token: abcdefgh= x y z", "token: [redacted]", 1);
    check(r#"pass: "abcdefgh"= hunter22"#, "pass: [redacted]", 1);
    check("secret: abcdef: x\r\nnext", "secret: [redacted]\r\nnext", 1);
}

/// The rules before the four shapes were added (2.0.3), kept to compare against.
fn before(text: &str) -> String {
    use regex::{Captures, Regex};
    use std::sync::LazyLock;
    static WHOLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----",
            r"|\bAKIA[0-9A-Z]{16}\b|\bgh[pousr]_\w{30,}|\bsk-(?:ant-)?[\w-]{20,}|\bxox[abprs]-[\w-]{10,}|\bAIza[\w-]{35}",
            r"|\beyJ[\w-]{10,}\.[\w-]{10,}\.[\w-]{10,}|\bBearer\s+[\w.~+/-]{20,}=*",
        ))
        .unwrap()
    });
    static LABELLED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?i)((?:password|passwd|pwd|secret|token|api[ _-]?key)(?:[_-][a-z0-9]+)*)(["']?\s*[:=]\s*)("[^"\n]{6,}"[^\s,;]*|'[^'\n]{6,}'[^\s,;]*|[^\s,;]{6,})"#,
        )
        .unwrap()
    });
    let first = WHOLE.replace_all(text, "[redacted]");
    LABELLED
        .replace_all(&first, |c: &Captures| if c[3].trim_matches(['"', '\'']) == "[redacted]" { c[0].to_string() } else { format!("{}{}[redacted]", &c[1], &c[2]) })
        .into_owned()
}

#[test]
fn redact_rd_12() {
    // every two shapes side by side, glued in each way: the secret of each is gone, nothing the old rules
    // took comes back, and the output redacted again is itself
    const M: &str = "Mk7xQ2marker";
    let parts: Vec<String> = [
        "http://localhost:8080/x",
        "me@host.example",
        "plain words here",
        "postgres://app:{M}@db.example/main",
        "password={M}",
        "token: {M}",
        r#""secret": "{M}""#,
        "DB_PASS={M}",
        "wifi pw: {M}",
        "pass: '{M}'",
        "Authorization: Basic {M}",
        "Cookie: sid={M}",
        "https://token:{M}@host.example/x",
    ]
    .iter()
    .map(|part| part.replace("{M}", M))
    .collect();
    let (mut tried, mut kept) = (0, Vec::new());
    for a in &parts {
        for b in &parts {
            for glue in [",", ";", "\"", " ", "\n", ", ", "\r\n"] {
                let text = format!("{a}{glue}{b}");
                let (out, n) = redact(&text);
                tried += 1;
                assert_eq!(redact(&out), (out.clone(), 0), "again: {text:?}");
                assert!(out.matches(M).count() <= before(&text).matches(M).count(), "the old rules took more: {text:?} gave {out:?}");
                if out.contains(M) {
                    kept.push(format!("{text:?} gave {out:?} ({n})"));
                }
            }
        }
    }
    assert_eq!(tried, 13 * 13 * 7);
    assert!(kept.is_empty(), "{} of {tried} keep a secret:\n{}", kept.len(), kept.join("\n"));
}

#[test]
fn redact_rd_13() {
    // a label that a name's line takes with it still loses its value: the label rule never replaces less than
    // its first form (the first run only) did
    let key = format!("ghp_{}", "a1B2".repeat(9));
    let with_key = format!("token: {key}: old one. password:\nhunter22");
    let padded = format!("client_secret: {BASIC} refresh_token:\nMk7xQ2markerMk7xQ2");
    let rows: [(&str, &str, usize); 13] = [
        ("API key: status: revoked. New password:\nhunter22", "API key: [redacted]\n[redacted]", 2),
        // a value that ends in the `=` of base64 padding reads as a name
        (&padded, "client_secret: [redacted]\n[redacted]", 2),
        ("{\"token\": {\"type\": \"refresh\", \"secret\":\n  \"Mk7xQ2marker\"}}", "{\"token\": [redacted]\n  [redacted]", 2),
        ("secret: {enabled: true, password:\n  hunter22}", "secret: [redacted]\n  [redacted]", 2),
        ("passwd: (old): gone secret\n= hunter22", "passwd: [redacted]\n= [redacted]", 2),
        ("secret: updated: today. Password:\r\n\"correct horse battery\"\r\n", "secret: [redacted]\r\n[redacted]\r\n", 2),
        ("api_key:\n  owner: app password:\n  hunter22", "api_key:\n  [redacted]\n  [redacted]", 2),
        (&with_key, "token: [redacted]\n[redacted]", 3),
        ("password: 'hunter11': old. token:\nMk7xQ2marker", "password: [redacted]\n[redacted]", 2),
        // a lone CR inside a quoted value: the name's line ends there, the quoted value does not
        ("token: status: active password: \"correct\rhorse battery\"", "token: [redacted]", 1),
        ("Cookie: token=abcdefgh: x; secret=\nhunter22", "Cookie: [redacted]\n[redacted]", 3),
        ("Authorization: Basic token=abcdef: password:\nhunter22", "Authorization: Basic [redacted]\n[redacted]", 3),
        ("token: github: password:\nhunter22hunter", "token: [redacted]\n[redacted]", 2),
    ];
    for (input, want, n) in rows {
        check(input, want, n);
    }
    // the same family, generated: a label, a value that is a name, a second label at the line's end, its value below
    const M: &str = "Mk7xQ2marker";
    let mut tried = 0;
    for first in ["password", "token", "api_key", "client_secret"] {
        for name in ["status:", "abcdefgh=", "{\"type\":", "'hunter11':", "(old):", "\"two words\"="] {
            for second in ["password", "token", "DB_SECRET"] {
                for end in ["\n", "\r\n", "\n  ", "\r"] {
                    for value in [M.to_string(), format!("\"{M} two\"")] {
                        let text = format!("{first}: {name} old one. {second}:{end}{value}");
                        let (out, _) = redact(&text);
                        tried += 1;
                        assert!(!before(&text).contains(M), "the first form keeps it: {text:?}");
                        assert!(!out.contains(M), "{text:?} gave {out:?}");
                        assert_eq!(redact(&out), (out.clone(), 0), "again: {text:?}");
                    }
                }
            }
        }
    }
    assert_eq!(tried, 4 * 6 * 3 * 4 * 2);
}

#[test]
fn redact_rd_14() {
    // the rules run again on their own output until a pass replaces nothing: a mark can complete a shape that an
    // earlier rule reads, and redacting a redacted text changes nothing
    check("https://token:ab,cdefgh@host.example/x", "https://token:[redacted]", 2);
    check("redis://token:ab@h", "redis://token:[redacted]", 2);
    check("secret: pw='I love tea 22'", "secret: [redacted]", 2);
    // a second key glued to the end of an `AIza` key has no word boundary before it until the first is replaced
    let glued = format!("AIza{}{}", "a1B2c".repeat(7), ["xoxb", "1234567890", "abcdefghij"].join("-"));
    check(&glued, "[redacted][redacted]", 2);
}

#[test]
fn redact_rd_15() {
    assert_eq!(enigma_mcp::redact::RULES, "3");
}

#[test]
fn redact_rd_16() {
    // a named limit (27 §1): when a rule for it comes, this case and the limit go together
    stays(&["**Password:** hunter22", "**Password**: hunter22"]);
}
