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
