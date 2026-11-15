//! acceptance/passages.yaml
use enigma_mcp::passages::{Kind, Passage, embedded, kind, split};

const CHAT: &str = "# Title\n\nExport line.\n\n### 1. System - 2026-01-02 10:00:00\n\nsys\n\n### 2. User - 2026-01-02 10:00:05\n\nWhat is a heap?\n\n### 3. Tool (web.run) - 2026-01-02 10:00:06\n\nTOOL OUTPUT\n\n### 4. Assistant - 2026-01-02 10:00:09\n\nA heap is a tree.\n\n### 12. User - 2026-01-03 08:00:00 \n\nAnd a stack?\n\n### 13. Assistant (final) - 2026-01-03 08:00:04\n\nLast in, first out.\n";

fn anchors(ps: &[Passage]) -> Vec<&str> {
    ps.iter().map(|p| p.anchor.as_str()).collect()
}

fn texts(ps: &[Passage]) -> Vec<&str> {
    ps.iter().map(|p| p.text.as_str()).collect()
}

#[test]
fn passages_kd_01() {
    for p in ["a/pic.png", "x.wav"] {
        assert_eq!(kind(p, None), Kind::Media, "{p}");
    }
    for p in [
        "Claude/Evals.md",
        "Claude/Organizer.md",
        "Claude/Librarian.md",
        "Agent/Runtime/memory/dreaming/rem/2026-01-01.md",
        "Agent/DREAMS.md",
        "Agent/skills/pdf/SKILL.md",
        "x/snapshots/a.md",
        "Export/Attachment Inventory 2026-04-27.md",
    ] {
        assert_eq!(kind(p, Some("text")), Kind::Derived, "{p}");
    }
    for k in [Kind::Chat, Kind::Entity, Kind::Session, Kind::Instruction, Kind::Media, Kind::Note] {
        assert!(embedded(k), "{k:?}");
    }
    assert!(!embedded(Kind::Derived));
}

#[test]
fn passages_kd_02() {
    assert_eq!(kind("Claude/Graph/Topics/T.md", None), Kind::Entity);
    for p in ["CLAUDE.md", "Agent/AGENTS.md", "Agent/SOUL.md", "Claude/README.md"] {
        assert_eq!(kind(p, None), Kind::Instruction, "{p}");
    }
    for p in ["Claude/Sessions/2026-01-01 x.md", "Agent/daily/2026-01-01.md"] {
        assert_eq!(kind(p, None), Kind::Session, "{p}");
    }
    for p in ["Projects/P.md", "Skills overview.md"] {
        assert_eq!(kind(p, Some("plain")), Kind::Note, "{p}");
    }
}

#[test]
fn passages_kd_03() {
    assert_eq!(kind("Chats/c.md", Some(CHAT)), Kind::Chat);
    assert_eq!(kind("Chats/c.md", None), Kind::Note);
    assert_eq!(kind("Chats/c.md", Some("### 1. User - 2026-01-02 10:00:00\n\nonly one\n")), Kind::Note);
}

#[test]
fn passages_kd_04() {
    assert_eq!(kind("Claude/Graph/skills/x.md", None), Kind::Derived);
    assert_eq!(kind("Claude/Sessions/c.md", Some(CHAT)), Kind::Chat);
}

#[test]
fn passages_ps_01() {
    let ps = split("Chats/c.md", CHAT, 4000);
    assert_eq!(anchors(&ps), ["head", "t2", "t12"]);
    let dates: Vec<Option<&str>> = ps.iter().map(|p| p.date.as_deref()).collect();
    assert_eq!(dates, [None, Some("2026-01-02 10:00:05"), Some("2026-01-03 08:00:00")]);
}

#[test]
fn passages_ps_02() {
    let ps = split("Chats/c.md", CHAT, 4000);
    assert_eq!(
        texts(&ps),
        ["# Title\n\nExport line.", "User: What is a heap?\n\nAssistant: A heap is a tree.", "User: And a stack?\n\nAssistant: Last in, first out."]
    );
}

#[test]
fn passages_ps_03() {
    let chat = "### 1. Assistant - 2026-01-02 10:00:00\n\nHello.\n\n### 2. User - 2026-01-02 10:00:05\n\nHi.\n";
    let ps = split("c.md", chat, 4000);
    assert_eq!((anchors(&ps), texts(&ps)), (vec!["t1", "t2"], vec!["Assistant: Hello.", "User: Hi."]));
}

#[test]
fn passages_ps_04() {
    let note = "---\ntags: [a]\n---\n\nIntro line.\n\n## A\n\naaaaaaaaaa\n\n## B\n\nbbbbbbbbbb\n";
    let ps = split("N.md", note, 4000);
    assert_eq!(anchors(&ps), ["s1"]);
    assert_eq!((ps[0].date.as_deref(), ps[0].text.as_str()), (None, "Intro line.\n\n## A\n\naaaaaaaaaa\n\n## B\n\nbbbbbbbbbb"));
    let ps = split("N.md", note, 20);
    assert_eq!((anchors(&ps), texts(&ps)), (vec!["s1", "s2", "s3"], vec!["Intro line.", "## A\n\naaaaaaaaaa", "## B\n\nbbbbbbbbbb"]));
}

#[test]
fn passages_ps_05() {
    let note = "## Real\n\n```\n# not a heading\n```\n\n~~~\n# not a heading\n~~~\n\n## Second\n\nx\n";
    let ps = split("N.md", note, 60);
    assert_eq!(anchors(&ps), ["s1", "s2"]);
    assert!(ps[0].text.contains("~~~\n# not a heading\n~~~"));
}

#[test]
fn passages_ps_06() {
    let (a, b, c) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
    let ps = split("N.md", &format!("{a}\n\n{b}\n\n{c}\n"), 90);
    assert_eq!((anchors(&ps), texts(&ps)), (vec!["s1", "s1.2"], vec![format!("{a}\n\n{b}").as_str(), c.as_str()]));
}

#[test]
fn passages_ps_07() {
    let line = "x".repeat(30);
    let para = [line.as_str(); 5].join("\n");
    let ps = split("N.md", &para, 64);
    assert_eq!(texts(&ps), [format!("{line}\n{line}"), format!("{line}\n{line}"), line.clone()]);
    let long = "é".repeat(100);
    let ps = split("N.md", &long, 64);
    assert_eq!(texts(&ps), ["é".repeat(64), "é".repeat(36)]);
    assert_eq!(anchors(&ps), ["s1", "s1.2"]);
}

#[test]
fn passages_ps_08() {
    assert!(split("Claude/Evals.md", "# Evals\n\ntext\n", 100).is_empty());
    assert!(split("a/pic.png", "bytes", 100).is_empty());
    assert!(split("N.md", "", 100).is_empty());
    assert!(split("N.md", "---\ntags: [a]\n---\n", 100).is_empty());
}

#[test]
fn passages_ps_09() {
    let body = vec!["word ".repeat(100); 10].join("\n\n");
    let chat = format!("### 1. System - 2026-01-02 10:00:00\n\ns\n\n### 2. User - 2026-01-02 10:00:05\n\n{body}\n\n### 3. Assistant - 2026-01-02 10:00:09\n\nok\n");
    let ps = split("c.md", &chat, 2000);
    assert!(ps.len() >= 3);
    assert_eq!(&anchors(&ps)[..3], ["t2", "t2.2", "t2.3"]);
    assert!(ps.iter().all(|p| p.date.as_deref() == Some("2026-01-02 10:00:05") && p.text.chars().count() <= 2000));
    let joined: String = ps.iter().map(|p| p.text.replace(char::is_whitespace, "")).collect();
    assert_eq!(joined, format!("User:{}Assistant:ok", "word".repeat(1000)), "nothing lost or repeated");
}
