//! acceptance/gate.yaml, GT-23 to GT-27: the owner's look, its parts that read no file (27 §7.4), with made-up
//! hashes and paths; and GT-31: a look recorded in a made-up vault, on every system. No picture is read by a
//! reader and nothing is sent.
use enigma_mcp::gate::{Released, rules};
use enigma_mcp::look::{self, Line, Looks, Named};
use enigma_mcp::store::sha256_hex;
use enigma_mcp::vault::Vault;
use std::collections::BTreeSet;

fn hash(of: &str) -> String {
    enigma_mcp::store::sha256_hex(of.as_bytes())
}

fn stamp() -> String {
    format!("{}|eng|reader 9.9", rules())
}

/// `n` lines of a waiting list, in the order of their paths.
fn lines(n: usize) -> Vec<Line> {
    (1..=n).map(|i| (hash(&format!("picture {i}")), format!("Pics/{i:02}.png"))).collect()
}

#[test]
fn gate_gt_23() {
    let (a, b, c) = (hash("a"), hash("b"), hash("c"));
    let looks = Looks::read(&format!("looks 1\n{a}\tyes\n{b}\tno\n{c}\tyes\n{c}\tno\n")).unwrap();
    assert_eq!((looks.answer(&a), looks.answer(&b), looks.answer(&c), looks.answer(&hash("d"))), (Some(true), Some(false), Some(false), None));
    assert_eq!(Looks::read(&format!("looks 1\n{c}\tno\n{c}\tyes\n")).unwrap().answer(&c), Some(false), "a no stands, in either order");
    assert_eq!(Looks::read("looks 1\n").unwrap().answer(&a), None, "the first line alone holds no answer");
    assert_ne!(a, a.to_uppercase(), "the made-up hash holds a letter");
    let unreadable = [
        String::new(),
        format!("looks 2\n{a}\tyes\n"),
        format!("{a}\tyes\n"),
        format!("looks 1\n{a}\tmaybe\n"),
        format!("looks 1\n{a} yes\n"),
        format!("looks 1\n{}\tyes\n", a.to_uppercase()),
        format!("looks 1\n{}\tyes\n", &a[..63]),
        format!("looks 1\n{a}\tyes\n\n{b}\tno\n"),
        format!("looks 1\r\n{a}\tyes\r\n"),
    ];
    for text in &unreadable {
        assert!(Looks::read(text).is_none(), "{text:?}");
    }
}

#[test]
fn gate_gt_24() {
    let all = lines(30);
    assert_eq!(look::wait_lines(&look::wait_text(&stamp(), &all)), Some(all.clone()));
    assert_eq!(look::wait_lines(&format!("{}\n", stamp())), Some(vec![]), "a list of this program's with no line");
    let h = &all[0].0;
    let nothing = [
        format!("999|eng|reader 9.9\n{h}\tPics/a.png\n"),
        format!("{}\n{h}\tPics/a.png\n", rules()),
        format!("{h}\tPics/a.png\n"),
        format!("{}\n{h} Pics/a.png\n", stamp()),
        format!("{}\n{}\tPics/a.png\n", stamp(), &h[..63]),
        format!("{}\n{h}\t\n", stamp()),
        format!("{}\n{h}\tPics/a.png\n{}\n", stamp(), all[1].0),
    ];
    for text in nothing.iter().chain(&[String::new(), stamp()]) {
        assert_eq!(look::wait_lines(text), None, "{text:?}");
    }
    // answers for the 2nd and 3rd: the page shows lines 1 and 4 to 26
    let looks = Looks::read(&format!("looks 1\n{}\tyes\n{}\tno\n", all[1].0, all[2].0)).unwrap();
    let shown = look::shown(&all, &looks);
    assert_eq!(shown, std::iter::once(&all[0]).chain(&all[3..26]).collect::<Vec<_>>());
    assert_eq!((shown.len(), look::PAGE, look::waits(&all, &looks)), (24, 24, 28));
    let code = look::code(&shown);
    assert!(code.len() == 16 && code.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{code}");
    assert_eq!(code, look::code(&look::shown(&all, &looks)));
    let (mut moved, mut other, mut later) = (all.clone(), all.clone(), all.clone());
    moved[4].1 = "Pics/elsewhere.png".into();
    other[4].0 = hash("other bytes");
    later[26].1 = "Pics/not shown.png".into();
    assert_ne!(code, look::code(&look::shown(&moved, &looks)), "a shown path changed");
    assert_ne!(code, look::code(&look::shown(&other, &looks)), "a shown hash changed");
    assert_ne!(code, look::code(&shown[..23]), "one picture fewer");
    assert_ne!(code, look::code(&std::iter::once(&all[0]).chain(&all[3..27]).collect::<Vec<_>>()), "one picture more");
    assert_ne!(code, look::code(&look::shown(&all, &Looks::default())), "other pictures are shown");
    assert_eq!(code, look::code(&look::shown(&later, &looks)), "the 25th waiting line is not on the page");
}

#[test]
fn gate_gt_25() {
    let none: BTreeSet<usize> = BTreeSet::new();
    assert_eq!(look::kept_back("", 5), Ok(none.clone()));
    assert_eq!(look::kept_back("   ", 5), Ok(none));
    assert_eq!(look::kept_back("3", 5), Ok([3].into()));
    assert_eq!(look::kept_back(" 2  5 2 ", 5), Ok([2, 5].into()));
    for typed in ["0", "6", "-1", "+3", "3,5", "3-5", "1.5", "x", "yes", "2 x"] {
        assert_eq!(look::kept_back(typed, 5), Err(look::BAD_NUMBERS), "{typed:?}");
    }
    let all = lines(4);
    let shown: Vec<&Line> = all.iter().collect();
    // the 2nd and 4th are kept back; the 3rd and 4th changed since the page was written
    let got = look::answers(&shown, &[2, 4].into(), |line| line.1 != "Pics/03.png" && line.1 != "Pics/04.png");
    assert_eq!(got, [(all[0].0.clone(), true), (all[1].0.clone(), false), (all[3].0.clone(), false)]);
    assert!(look::said_yes("yes") && look::said_yes(" yes\n"));
    for typed in ["", "y", "Yes", "YES", "no", "yes please", "yes yes"] {
        assert!(!look::said_yes(typed), "{typed:?}");
    }
}

#[test]
fn gate_gt_26() {
    let (a, b, c, d) = (hash("a"), hash("b"), hash("c"), hash("d"));
    let clear: BTreeSet<String> = [a.clone(), b.clone(), c.clone()].into();
    // d is held: a yes for it releases nothing
    let looks = Looks::read(&format!("looks 1\n{a}\tyes\n{b}\tyes\n{b}\tno\n{d}\tyes\n")).unwrap();
    let released = look::release(&clear, &looks);
    assert_eq!(released, [a.clone()].into());
    let set = Released::read(&look::released_text(&released));
    assert!(set.allows(&a) && !set.allows(&b) && !set.allows(&c) && !set.allows(&d));
    assert_eq!(look::released_text(&BTreeSet::new()), format!("{}\n", rules()));
    let first = look::looks_text("", &[(a.clone(), true)]);
    assert_eq!(first, format!("looks 1\n{a}\tyes\n"));
    let second = look::looks_text(&first, &[(a.clone(), false), (b.clone(), true)]);
    assert_eq!(second, format!("looks 1\n{a}\tyes\n{a}\tno\n{b}\tyes\n"));
    assert_eq!((Looks::read(&second).unwrap().answer(&a), Looks::read(&second).unwrap().answer(&b)), (Some(false), Some(true)));
    assert_eq!(look::looks_text(&format!("looks 1\n{a}\tyes"), &[(b.clone(), false)]), format!("looks 1\n{a}\tyes\n{b}\tno\n"), "an old text that does not end with a line end");
}

#[test]
fn gate_gt_27() {
    // the last characters turn the direction of the text around: a name could be made to read as another
    const ODD: &str = "Pics/<script>alert(1)</script> & \"two\" 'three'\u{7}\u{202E}\u{2066}.png";
    const ESCAPED: &str = "Pics/&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;two&quot; &#39;three&#39;???.png";
    let named = |path, link: Option<&str>| Named { path, link: link.map(String::from) };
    let shown = [named("Pics/a.png", Some("file:///v/Pics/a.png")), named(ODD, Some("file:///v/Pics/odd%20one.png"))];
    let held = [("a password field", named("Pics/held.png", Some("file:///v/Pics/held.png"))), ("too few words", named(ODD, None))];
    let page = look::page(&shown, 7, &held, "0123456789abcdef", "enigma-night look '/v' 0123456789abcdef");
    assert!(page.contains("shows 2 of 7"), "{page}");
    assert_eq!(page.matches("<img ").count(), 2, "the shown pictures are drawn, the held ones are not");
    assert!(page.contains("<h2>Picture 1</h2>\n<p>Pics/a.png</p>\n<p><img alt=\"picture 1\" src=\"file:///v/Pics/a.png\"></p>"), "{page}");
    assert!(page.contains(&format!("<h2>Picture 2</h2>\n<p>{ESCAPED}</p>\n<p><img alt=\"picture 2\" src=\"file:///v/Pics/odd%20one.png\"></p>")), "{page}");
    assert_eq!(page.matches(ESCAPED).count(), 2, "shown and held, escaped both times");
    assert!(!page.contains("<script") && !page.contains("alert(1)</") && !page.contains("\"two\"") && !page.contains("'three'"), "{page}");
    assert!(!page.contains(['\u{7}', '\u{202E}', '\u{2066}']), "{page}");
    assert!(page.contains("Keep back a picture that does not appear here or that you cannot read."), "{page}");
    assert!(page.contains("an agent that opens it sends it to the company behind its model"), "the page says what a yes allows: {page}");
    assert_eq!(look::POLICY, "default-src 'none'; img-src file:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'");
    assert!(page.contains(&format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">", look::POLICY)));
    let (last_drawn, code_at) = (page.rfind("<img ").unwrap(), page.find("<code>0123456789abcdef</code>").unwrap());
    assert!(last_drawn < code_at, "the code stands under the last picture");
    assert!(page.contains("<code>enigma-night look &#39;/v&#39; 0123456789abcdef</code>"), "{page}");
    assert!(page.contains("<summary>a password field: 1</summary>") && page.contains("<li><a href=\"file:///v/Pics/held.png\">Pics/held.png</a></li>"), "{page}");
    assert!(page.contains(&format!("<summary>too few words: 1</summary>\n<ul>\n<li>{ESCAPED}</li>")), "{page}");
    let alone = look::page(&[named("Pics/gone.png", None)], 1, &[], "c", "x");
    assert!(!alone.contains("<img ") && alone.contains("Picture 1 is not drawn") && !alone.contains("Held on this Mac"), "{alone}");
    // no picture waits: the page gives no code and no command
    let empty = look::page(&[], 0, &held, "0123456789abcdef", "enigma-night look '/v' 0123456789abcdef");
    assert!(empty.contains("shows 0 of 0") && empty.contains("No picture waits for your look.") && !empty.contains("<code>") && empty.contains("<summary>a password field: 1</summary>"), "{empty}");
}

/// GT-31: a look recorded in a made-up vault. No reader and no other program is started, so it runs on every system.
#[test]
fn gate_gt_31() {
    let (vault, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let state = state.path();
    let gate = state.join("gate");
    std::fs::create_dir_all(&gate).unwrap();
    let pictures = [("a one.png", "bytes of the first"), ("b.png", "bytes of the second"), ("c.png", "bytes of the third")];
    for (name, bytes) in pictures {
        std::fs::write(vault.path().join(name), bytes).unwrap();
    }
    let hashes = pictures.map(|(_, bytes)| sha256_hex(bytes.as_bytes()));
    let wait: Vec<Line> = pictures.iter().zip(&hashes).map(|((name, _), hash)| (hash.clone(), name.to_string())).collect();
    std::fs::write(gate.join("wait.tsv"), look::wait_text(&stamp(), &wait)).unwrap();
    // another program had released the second and the third
    std::fs::write(gate.join("released.tsv"), format!("{}\n{}\n{}\n", rules(), hashes[1], hashes[2])).unwrap();
    let v = Vault::open(vault.path()).unwrap();
    let (lines, looks) = look::page_now(state).unwrap();
    assert_eq!((lines.len(), look::waits(&lines, &looks)), (3, 3));
    let code = look::code(&look::shown(&lines, &looks));
    // the first picture changes after the stage ran; the second is kept back
    std::fs::write(vault.path().join("a one.png"), "other bytes").unwrap();
    let done = look::record(&v, state, &format!(" {} ", code.to_uppercase()), "2").unwrap_or_else(|(why, _)| panic!("{why}"));
    assert_eq!((done.yes, done.no, done.changed, done.waits), (1, 1, 1, 1));
    assert_eq!(std::fs::read_to_string(gate.join("looks.tsv")).unwrap(), format!("looks 1\n{}\tno\n{}\tyes\n", hashes[1], hashes[2]));
    assert_eq!(std::fs::read_to_string(gate.join("released.tsv")).unwrap(), format!("{}\n{}\n", rules(), hashes[2]), "the no left the list at once; the other stays");
    let page = std::fs::read_to_string(gate.join("look.html")).unwrap();
    assert!(page.contains("shows 1 of 1") && page.matches("<img ").count() == 1 && page.contains("a%20one.png") && !page.contains(&code), "{page}");
    assert_eq!(look::record(&v, state, &code, "").err(), Some((look::OTHER_PAGE, 2)));
    // a picture the held list names is on no page, though an older waiting list names it; a held list that cannot
    // be read refuses the look
    std::fs::write(gate.join("held.tsv"), format!("held 1\n{}\tcode\n", hashes[0])).unwrap();
    let (lines, looks) = look::page_now(state).unwrap();
    assert_eq!((lines.len(), look::waits(&lines, &looks)), (2, 0));
    std::fs::write(gate.join("held.tsv"), "held 1\nnot a line\n").unwrap();
    assert_eq!(look::page_now(state).err(), Some(look::NO_HELD_LIST));
    assert_eq!(look::record(&v, state, &code, "").err(), Some((look::NO_HELD_LIST, 2)));
    std::fs::remove_file(gate.join("held.tsv")).unwrap();
    // a no written by hand holds once the look is asked where its page is
    std::fs::write(gate.join("looks.tsv"), format!("looks 1\n{}\tno\n{}\tyes\n{}\tno\n", hashes[1], hashes[2], hashes[2])).unwrap();
    look::hold(state).unwrap();
    assert_eq!(std::fs::read_to_string(gate.join("released.tsv")).unwrap(), format!("{}\n", rules()));
}

#[test]
fn gate_gt_40() {
    // 27 §7.4: answers that cannot be read may hold a no, so nothing stays released
    let state = tempfile::tempdir().unwrap();
    let gate = state.path().join("gate");
    std::fs::create_dir_all(&gate).unwrap();
    std::fs::write(gate.join("released.tsv"), format!("{}\n{}\n", rules(), hash("a picture"))).unwrap();
    std::fs::write(gate.join("looks.tsv"), "looks 1\nnot a line\n").unwrap();
    look::hold(state.path()).unwrap();
    assert!(!gate.join("released.tsv").exists());
    look::hold(state.path()).unwrap();
}

#[test]
fn gate_gt_42() {
    // 27 §7.4: a no holds from the moment it is written: also while a night holds the lock, when a run is cut off
    // before its last write, and over a released list that was put back alone from a snapshot
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path();
    let (a, b) = (hash("a"), hash("b"));
    std::fs::create_dir_all(state.join("gate")).unwrap();
    std::fs::write(state.join("switches.json"), r#"{"captions": "on", "ocr": "on"}"#).unwrap();
    std::fs::write(state.join("gate/released.tsv"), format!("{}\n{a}\n{b}\n", rules())).unwrap();
    let released = || enigma_mcp::gate::released(state, &enigma_mcp::switches::Switches::load(state));
    assert!(released().allows(&a) && released().allows(&b), "with no answers the list stands");
    let lock = std::fs::File::create(state.join("stages.lock")).unwrap();
    lock.lock().unwrap();
    std::fs::write(state.join("gate/looks.tsv"), format!("looks 1\n{a}\tyes\n{b}\tyes\n{a}\tno\n")).unwrap();
    look::hold(state).unwrap();
    assert!(!released().allows(&a) && released().allows(&b), "the no holds though the night has the lock");
    std::fs::write(state.join("gate/looks.tsv"), "looks 1\nnot a line\n").unwrap();
    assert!(released().is_empty(), "answers that cannot be read may hold a no");
}
