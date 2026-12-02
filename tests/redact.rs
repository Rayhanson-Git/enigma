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
}
