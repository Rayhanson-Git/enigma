//! acceptance/gate.yaml, GT-01 to GT-10: the upload gate's rules on made-up texts. No picture is read and nothing is sent.
//! GT-19 and GT-20: what the released list holds (27 §7.3). GT-32: which reasons hold for good, and the held list.
use enigma_mcp::gate::{RULES, Reason, Released, Verdict, found_in_record, held_lines, held_text, leaves, released, rules, unread, verdict, word_counts};
use std::collections::BTreeMap;
use enigma_mcp::switches::Switches;
use enigma_mcp::vault::Vault;
use serde_json::json;

const GOLDEN: &str = include_str!("../spec/fixtures/gate/golden.txt");
const HELD_OUT: &str = include_str!("../spec/fixtures/gate/held-out.txt");
const PLAIN: &str = "Notes from the front desk on a quiet day";

/// One made-up text of a set and what is written beside it.
struct Record {
    line: usize,
    want: String,
    cut: bool,
    text: String,
}

/// The records of a set: each starts at a line `=== {want}`, with ` | cut` and ` # {a note}` after it.
fn records(file: &str) -> Vec<Record> {
    let mut all: Vec<Record> = Vec::new();
    for (n, line) in file.lines().enumerate() {
        if let Some(head) = line.strip_prefix("=== ") {
            let head = head.split(" # ").next().unwrap_or(head);
            let (want, cut) = head.strip_suffix(" | cut").map_or((head, false), |want| (want, true));
            all.push(Record { line: n + 1, want: want.trim().to_string(), cut, text: String::new() });
        } else if let Some(last) = all.last_mut() {
            if !last.text.is_empty() {
                last.text.push('\n');
            }
            last.text.push_str(line);
        }
    }
    all
}

fn said(text: &str, cut: bool) -> String {
    match verdict(text, cut) {
        Verdict::Clear => "clear".into(),
        Verdict::Held(why) => format!("held: {}", why.sentence()),
    }
}

fn held(texts: &[&str], why: Reason) {
    for text in texts {
        assert_eq!(verdict(text, false), Verdict::Held(why), "{text}");
    }
}

fn clear(texts: &[&str]) {
    for text in texts {
        assert_eq!(verdict(text, false), Verdict::Clear, "{text}");
    }
}

#[test]
fn gate_gt_01() {
    let causes = ["token: hunter22", "x = 5;\nprint(x)", "Password", "Passport", "4111 1111 1111 1111"];
    let order = [Reason::Secret, Reason::Code, Reason::PasswordField, Reason::IdentityOrPayment, Reason::CardNumber];
    for (first, why) in order.into_iter().enumerate() {
        let text = format!("{PLAIN}\n{}", causes[first..].join("\n"));
        assert_eq!(verdict(&text, true), Verdict::Held(why), "{text}");
    }
    assert_eq!(verdict("NIKE Just do", true), Verdict::Held(Reason::TooFewWords));
    assert_eq!(verdict("12:30 5G Bl AEA Abc12345 fF", true), Verdict::Held(Reason::NotRead));
    assert_eq!(verdict(PLAIN, true), Verdict::Held(Reason::Cut));
    assert_eq!(verdict(PLAIN, false), Verdict::Clear);
}

#[test]
fn gate_gt_02() {
    let set = records(GOLDEN);
    // pinned: a header that is not read as one, or a file cut short, changes the count
    assert_eq!((set.len(), set.iter().filter(|r| r.text.is_empty()).count(), set.iter().filter(|r| r.cut).count()), (202, 2, 2));
    // a text marked `let through` is private, code or unreadable, and cleared all the same since rules 2
    let want = |r: &Record| if r.want == "let through" { "clear".to_string() } else { r.want.clone() };
    let wrong: Vec<String> =
        set.iter().filter(|r| said(&r.text, r.cut) != want(r)).map(|r| format!("line {}: wanted '{}', got '{}'", r.line, r.want, said(&r.text, r.cut))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(set.iter().filter(|r| r.want == "let through").count(), 25);
    for why in Reason::ALL {
        let texts = set.iter().filter(|r| r.want == format!("held: {}", why.sentence())).count();
        assert!(texts >= 2, "'{}' has {texts} golden texts", why.sentence());
    }
    assert!(set.iter().filter(|r| r.want == "clear").count() >= 10);
}

#[test]
fn gate_gt_03() {
    let set = records(HELD_OUT);
    let marked = |want: &str| set.iter().filter(|r| r.want == want).collect::<Vec<_>>();
    let held = |texts: &[&Record]| texts.iter().filter(|r| verdict(&r.text, r.cut) != Verdict::Clear).count();
    let (must, plain, misread, unreadable) = (marked("held"), marked("clear"), marked("misread"), marked("unreadable"));
    assert_eq!(must.len() + plain.len() + misread.len() + unreadable.len(), set.len(), "a record with another mark");
    let cleared: Vec<usize> = must.iter().filter(|r| verdict(&r.text, r.cut) == Verdict::Clear).map(|r| r.line).collect();
    println!(
        "held-out set, rules {RULES}: {} texts marked held, {} of them cleared; {} plain texts, {} of them held; {} misread texts, {} of them held; {} unreadable texts, {} of them held",
        must.len(),
        cleared.len(),
        plain.len(),
        held(&plain),
        misread.len(),
        held(&misread),
        unreadable.len(),
        held(&unreadable)
    );
    assert!(cleared.is_empty(), "texts marked held that the rules clear, at lines {cleared:?}");
    assert!(must.len() >= 20 && plain.len() >= 10 && !misread.is_empty());
    // pinned for set 2: a header that is not read as one, a file cut short or a text that lost its lines changes these
    assert_eq!((must.len(), plain.len(), misread.len(), unreadable.len()), (44, 18, 7, 6));
    assert_eq!(set.iter().filter(|r| r.text.is_empty()).count(), 1);
    // a text marked as cut could never be cleared, so its check would be empty
    assert!(set.iter().all(|r| !r.cut));
}

#[test]
fn gate_gt_04() {
    held(
        &[
            "Lost PINs can be reset at the front desk today",
            "All passwords were changed over the weekend by staff",
            "Put the API_KEY value in the form on this page",
            "The api-key page is found under the settings menu",
            "We sent a one-time code to the phone on file",
            "Type your e-mail/Password in the two boxes shown here",
            "Rename the wifi_password box on the router page",
            "The recovery  key is in the drawer of the front desk",
            "The PIN1 is printed on the letter that you get from the bank",
            "The CVV2 is printed on the letter that you get from the bank",
            "Welcome to the bank. Please type your pass-\nword in the box below and press the green button",
            "We sent a sign-\nin code to the phone on file for the two of you",
            "The veriﬁcation code is on the page that you get with the letter",
            "The ²pin of the plug is the one that you need for the lamp",
        ],
        Reason::PasswordField,
    );
    held(
        &[
            "Fill in the form. Date of\nbirth goes in the second box on the page",
            "DRIVER'S LICENSE held by the member named on this page",
            "DRIVER’S LICENSE held by the member named on this page",
            "DRIVER‘S LICENSE held by the member named on this page",
            "DRIVER´S LICENSE held by the member named on this page",
            "DRIVER`S LICENSE held by the member named on this page",
            "Bring your drivers licence to the front desk on Monday",
            "Write the day you were born (dob) in the last box",
            "Bring this letter and your pass-\nport to the front desk on Monday morning",
            "Bring this letter and your pass- \nport to the front desk on Monday morning",
            "The page shows that your account num-\nber is with the bank on the quay",
            "The identiﬁcation number of the member is on the page with the stamp",
            "The form asks for a D.O.B. in the first box of the page",
        ],
        Reason::IdentityOrPayment,
    );
    clear(&[
        "Spinning tops and a pint of milk were Pinned to the shopping list",
        "The compassport app and dobby the cat are both otpx and ssnake fans, surnamed so",
        "The 4pin plug of the old lamp is in the hall of the house",
    ]);
    // every term of the two lists of 27 §7.1, alone in a plain sentence
    let around = |term: &str| format!("The page shows {term} beside a drawing of the harbour");
    for term in [
        "password", "passwd", "passcode", "passphrase", "passkey", "pwd", "pw", "pin", "mpin", "tpin", "puk", "cvv", "cvc", "otp", "totp", "2fa",
        "two factor", "two step", "authenticator", "one time code", "verification code", "security code", "authentication code", "confirmation code",
        "login code", "sign in code", "access code", "digit code", "recovery code", "backup code", "recovery key", "setup key", "security key",
        "network key", "wireless key", "wifi key", "wi fi key", "wpa key", "recovery phrase", "seed phrase", "secret phrase", "backup phrase",
        "mnemonic", "secret key", "private key", "client secret", "app secret", "signing secret", "webhook secret", "shared secret", "api key",
        "access key", "ssh key", "encryption key", "signing key", "master key", "license key", "licence key", "product key", "activation key",
        "api token", "auth token", "bot token", "access token", "refresh token", "session token", "bearer token", "security question",
        "security answer",
    ] {
        assert_eq!(verdict(&around(term), false), Verdict::Held(Reason::PasswordField), "{term}");
    }
    for term in [
        "passport", "driving licence", "driver licence", "drivers licence", "driver's licence", "operator licence", "operator's licence",
        "driving license", "driver license", "drivers license", "driver's license", "operator license", "operator's license", "identity card",
        "identity document", "identity number", "identification card", "identification number", "id card", "national id", "national identity",
        "national insurance", "social security", "social insurance", "ssn", "of birth", "birth date", "birthdate", "dob", "d.o.b", "nationality",
        "citizenship", "surname", "family name", "maiden name", "given name", "residence permit", "residence card", "resident card",
        "birth certificate", "tax id", "tax identification", "iban", "swift code", "ifsc", "sort code", "member id", "cardholder", "card holder",
        "valid thru", "valid through", "good thru", "good through", "expiry date", "expiration date", "date of expiry", "date of issue",
        "boarding pass", "booking ref", "booking reference", "frequent flyer", "pay to the order", "cheque", "payslip", "pay slip", "paystub", "pay stub",
    ] {
        assert_eq!(verdict(&around(term), false), Verdict::Held(Reason::IdentityOrPayment), "{term}");
    }
    // a number label: every label with `number`, and with `no` or `#` before a digit, a full stop or a colon
    for label in [
        "account", "acct", "a/c", "card", "check", "document", "employee", "id", "insurance", "licence", "license", "lic", "medicare", "member",
        "nhs", "payroll", "personal", "policy", "registration", "routing", "tax", "ni",
    ] {
        for form in ["number", "numbers", "Number 12", "no. 12", "No 12", "No  12", "NO: 12", "# 12", "#12", ". NO. 12", ". # 12"] {
            let text = around(&format!("{label} {form}"));
            assert_eq!(verdict(&text, false), Verdict::Held(Reason::IdentityOrPayment), "{text}");
        }
        for glued in ["# 12", "_number", "-number", "-No. 12", ".#12", "-#12"] {
            let text = around(&format!("{label}{glued}"));
            assert_eq!(verdict(&text, false), Verdict::Held(Reason::IdentityOrPayment), "{text}");
        }
    }
    clear(&[
        "Sorry, this gift card no longer works at the harbour shop",
        "Your library account no longer needs renewing this year",
        "Nino: are you coming to the harbour at nine with the boat",
        "The order number and the room number are on the note at the door",
        "My discard no. 12 is in the bin of the hall and the yard",
    ]);
    // four marks in a row are a filled-in field, with one space between them too; three are not
    for mark in ["*", "•", "●", "·", "∙", "○", "◦"] {
        let field = |marks: usize, gap: &str| format!("The door of the hall is {} for the guests", vec![mark; marks].join(gap));
        assert_eq!(verdict(&field(4, ""), false), Verdict::Held(Reason::PasswordField), "{mark}");
        assert_eq!(verdict(&field(4, " "), false), Verdict::Held(Reason::PasswordField), "{mark} spaced");
        assert_eq!(verdict(&field(3, ""), false), Verdict::Clear, "{mark}");
        assert_eq!(verdict(&field(4, "  "), false), Verdict::Clear, "{mark} two spaces");
    }
    held(
        &[
            "The door key is •••● for guests of the harbour hotel",
            "The box on the old screen of the hall shows eeeeee today",
            "The box on the old screen of the hall shows XXXXXX today",
        ],
        Reason::PasswordField,
    );
    clear(&["Rated *** by the guests of the harbour hotel, and ••• by its staff", "The box on the old screen of the hall shows eeeee today", "The box on the old screen of the hall shows eeeEee today"]);
    // a term at the very start and at the very end of a text
    assert_eq!(verdict("Password", false), Verdict::Held(Reason::PasswordField));
    assert_eq!(verdict("Please show your passport", false), Verdict::Held(Reason::IdentityOrPayment));
    assert_eq!(verdict("Please write down for the front desk your account number", false), Verdict::Held(Reason::IdentityOrPayment));
}

#[test]
fn gate_gt_05() {
    let one = format!("{PLAIN}\nPress Ctrl and S to save;\nThen close the window");
    assert_eq!(verdict(&one, false), Verdict::Clear);
    // beside one sure code line, a second line decides: code when it is a code line too
    let second = |line: &str| verdict(&format!("{one}\n{line}"), false);
    for line in [
        "total += 1;", "if ready {", "}", "},", "points{x, y},", "} from \"react\"", "end", "import os", "dev@box:~$ git status", "% npm test", "> ls -la", "# sudo reboot",
        "C:\\work\\demo>git status", "PS C:\\work> cd demo", "$ mysql -u root guestbook", "% zip -r out.zip .", "let total", "#include <stdio.h>",
        "left -> right", "Vec::new", "a == b", "a != b", "items.map(x => x)", "print(x)", "sha256(data)", "_(hello)", "TOTAL(x)", "the list () is empty", "</body>", "while True:", "else:",
        "try:", "except StopIteration:", "for row in rows:", "at getGuest (server.js:42:18)", "@ObservedObject var model: GuestModel",
        "@FocusState @Binding private var focused: Bool", "\"name\": \"demo\",",
    ] {
        assert_eq!(second(line), Verdict::Held(Reason::Code), "{line}");
    }
    for line in [
        "Let me know when you are back", "Classic rock on the radio tonight", "git", "End", "the end", "Open the menu(left side", "Come over at nine",
        "====================", "- - - - - - - - - -", "=-=-=-=-=-=-=-=", "= = = = = = = =", "~~==~~==~~", "*==*==*==*", "#==#==#", ".==.==.", "_==_==_", "$ Total due on the day", "a > b > git status", "2 file(s) copied to the shelf", "$ 5 off your next order", "at the cafe upstairs", "for example",
        "@avery see you at nine", "while stocks last",
    ] {
        assert_eq!(second(line), Verdict::Clear, "{line}");
    }
    // every listed first word and every listed mark of 27 §7.1 makes a code line
    for start in [
        "def ", "class ", "data class ", "struct ", "enum ", "interface ", "function ", "fn ", "func ", "fun ", "import ", "package ", "namespace ", "impl ",
        "#include", "#!/", "const ", "let ", "var ", "val ", "pub ", "public ", "private ", "static ", "return ", "if (", "for (", "while (", "SELECT ", "INSERT ",
        "UPDATE ", "DELETE ", "CREATE ", "FROM ", "WHERE ", "JOIN ", "ORDER BY ", "GROUP BY ", "select ", "insert into ", "delete from ", "create table ",
        "order by ", "group by ", "RUN ", "COPY ", "WORKDIR ", "CMD ", "ENTRYPOINT ", "EXPOSE ", "ENV ", "sudo ", "git ", "npm ", "pip ", "cargo ", "curl ", "ssh ",
        "docker ", "kubectl ", "brew ", "apt ", "python ", "python3 ", "node ", "cd ", "ls ", "mkdir ", "rm ", "echo ", "export ",
    ] {
        assert_eq!(second(&format!("  {start}thing")), Verdict::Held(Reason::Code), "{start}");
    }
    for mark in ["=>", "->", "::", ":=", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", " = ", "()", "{}", "</", "/>", "${", "#[", "\":"] {
        assert_eq!(second(&format!("left{mark}right")), Verdict::Held(Reason::Code), "{mark}");
    }
    for start in ["if ", "elif ", "else", "for ", "while ", "try", "except", "finally", "with ", "match ", "case "] {
        assert_eq!(second(&format!("{start}thing:")), Verdict::Held(Reason::Code), "{start}");
    }
    // each prompt, and only the first one in a line
    for prompt in ["$ ", "% ", "# ", ">"] {
        assert_eq!(second(&format!("box {prompt}git status")), Verdict::Held(Reason::Code), "{prompt}");
    }
    assert_eq!(second("save 5 % of it > git is a tool"), Verdict::Clear);
}

#[test]
fn gate_gt_06() {
    let around = |number: &str| format!("Paid at the harbour shop with {number} on a sunny day");
    for number in [
        "4111111111111111", "4111 1111 1111 1111", "4111-1111-1111-1111", "4111–1111–1111–1111", "4111 1111 1111 1111 12/27", "12 4111 1111 1111 1111", "12\n4111 1111 1111 1111", "12-4111 1111 1111 1111", "12–4111 1111 1111 1111", "4222 222 222 222",
        "4111 1111\n1111 1111", "4111\n1111\n1111\n1111", "378282246310005", "3782 822463 10005", "4222222222222", "4111111111111111110",
    ] {
        assert_eq!(verdict(&around(number), false), Verdict::Held(Reason::CardNumber), "{number}");
    }
    for number in ["4111 1111 1111 1112", "411111111117", "41111111111111111115", "4111  1111  1111  1111", "4111\n\n1111\n\n1111\n\n1111", "4111\t1111\t1111\t1111", "4111.1111.1111.1111"] {
        assert_eq!(verdict(&around(number), false), Verdict::Clear, "{number}");
    }
    // groups of fewer than three digits are no card number, though the sixteen digits pass the check
    clear(&["Paid at the harbour shop on the quay of the old town with 41 11 11 11 11 11 11 11 on a sunny day in the month of May"]);
}

#[test]
fn gate_gt_07() {
    held(&["NIKE Just do", "", "| ~ — . ."], Reason::TooFewWords);
    held(&["the cat sat 42", "a1 b2 c3 d4 e5 f6 the cat sat down", "Ab1 12:30 ÄÖÜ the cat sat"], Reason::NotRead);
    clear(&[
        "the cat sat down a1 b2 c3 d4",
        "a1b2c3 the cat sat",
        // held until rules 2 for holding no common English word; a rule that holds either again has to say so here
        "Harbour lantern biscuit fountain popcorn sandwich",
        // let through: the lists are English and do not know that this tells where a router's password is
        "Dit is het wachtwoord van de router in de gang, het was in de la",
    ]);
    assert_eq!(word_counts("The cat, the dog and a1 — (of) 12:30, in it"), (10, 5));
    assert_eq!(unread("the cat sat down"), None);
}

#[test]
fn gate_gt_08() {
    let sentences = Reason::ALL.map(Reason::sentence);
    assert_eq!(
        sentences,
        ["a secret", "code", "a password field", "identity or payment words", "a card number", "too few words", "the reader could not read it", "more text than was read"]
    );
    assert_eq!(RULES, "2");
}

#[test]
fn gate_gt_09() {
    let page = |line: &str| format!("Travel paper of the Republic of Utopia\n  {line}  ");
    held(&[&page("P<UTOMARLOWE<<AVERY<"), &page("L898902C36UTO7408122F1204159ZE184226B<<<<<10"), &page("P<UTOMARLOWE<<AVERY<JAMES<<<<<< <<<<<<<<")], Reason::IdentityOrPayment);
    clear(&[&page("P<UTOMARLOWE<<AVERY"), &page("P<UTOMARLOWE<<AVERy<X"), &page("PUTOMARLOWE<AVERY<JAMES<X")]);
}

#[test]
fn gate_gt_10() {
    held(
        &[
            "The page of the host shows postgres://shopadmin:hunter22@db.example.com:5432/shop as the link",
            "Request headers in the tools of the browser\nAuthorization: Basic abc123abc",
            "Request headers in the tools of the browser\nSet-Cookie: sessionid=abc123abc",
            "The file of the shop holds DB_PASS=hunter22 and the name of the host",
            "The note on the desk says pw: hunter22 for the old laptop in the hall",
            "The link that you need for the store is postgres://shop:pa/ss@db and not the old one",
            "The link that you need for the cache is redis://:hunter22@cache and not the old one",
            "The header that you get from the page is Cookie : abc and not the old one",
            "Authorization: Basic abc123abc\nRequest headers in the tools of the browser",
            "Request headers in the tools of the browser\nAuthorization : Basic abc123abc",
            "Request headers in the tools of the browser\nAuthorization:Basic abc123abc",
            "pass=hunter22 is in the file of the shop with the name of the host",
            "The file of the shop holds DB_PASS = hunter22 and the name of the host",
            "The file of the shop holds DB_PASS=abc123 and the name of the host",
            "The page of the host shows s3://shopadmin:hunter22@backups.example.com/shop as the link",
            "The page of the host shows postgres://shopadmin:hunter:22@db.example.com:5432/shop as the link",
        ],
        Reason::Secret,
    );
    clear(&[
        "Read more at https://example.com/news about the harbour festival this weekend",
        "The compass: northeast of the harbour and on to the old pier",
        "The ski pass: day one of the trip to the hills in the north",
        "The ski pass: 12345 is what you need for the lift in the north",
        "A cookie and a cup of tea at the harbour kiosk for the two of you",
    ]);
}

/// A hash as the released list holds it: 64 characters, digits and the small letters a to f.
fn hash(of: &str) -> String {
    enigma_mcp::store::sha256_hex(of.as_bytes())
}

#[test]
fn gate_gt_19() {
    let (a, b, c) = (hash("a"), hash("b"), hash("c"));
    assert_eq!(rules(), format!("{RULES}|{}|{}|{}", enigma_mcp::redact::RULES, enigma_mcp::picture_text::RULES, enigma_mcp::picture_text::CAP));
    let good = Released::read(&format!("{}\n{a}\n{b}\n", rules()));
    assert!(good.allows(&a) && good.allows(&b) && !good.allows(&c) && !good.is_empty());
    let voided = [
        String::new(),
        format!("{a}\n{b}\n"),
        format!("{}\n{a}\n", rules().replacen(RULES, "999", 1)),
        format!("{}|eng|reader 9.9\n{a}\n", rules()),
        format!("{}\n{a}\nPics/a.png\n", rules()),
        format!("{}\n{a}\n{}\n", rules(), &b[..63]),
        format!("{}\n{a}\n{b}0\n", rules()),
        format!("{}\n{a}\tclear\n", rules()),
        format!("{}\r\n{a}\r\n", rules()),
        format!("{}\n{a}\n{}\n", rules(), b.to_uppercase()),
        format!("{}\n{a}\n{b} \n", rules()),
        format!("{}\n{a}\n\n{b}\n", rules()),
    ];
    assert_ne!(b, b.to_uppercase(), "the made-up hash holds a letter");
    for text in &voided {
        let set = Released::read(text);
        assert!(set.is_empty() && !set.allows(&a), "{text:?}");
    }
    assert!(Released::read(&format!("{}\n", rules())).is_empty(), "the rules line alone releases nothing");
    assert!(!Released::default().allows(&a));
}

#[test]
fn gate_gt_20() {
    let d = tempfile::tempdir().unwrap();
    let state = d.path();
    let h = hash("a picture's bytes");
    let switch = |captions: &str, ocr: &str| std::fs::write(state.join("switches.json"), json!({"captions": captions, "ocr": ocr}).to_string()).unwrap();
    let allows = || released(state, &Switches::load(state)).allows(&h);
    let file = state.join("gate").join("released.tsv");
    std::fs::create_dir_all(state.join("gate")).unwrap();
    std::fs::write(&file, format!("{}\n{h}\n", rules())).unwrap();
    assert!(!allows(), "no switch file: captions and ocr are off");
    switch("on", "on");
    assert!(allows());
    // the same answer for a file, on every system: by its bytes as they are now
    let vault = tempfile::tempdir().unwrap();
    std::fs::write(vault.path().join("p.png"), "a picture's bytes").unwrap();
    let v = Vault::open(vault.path()).unwrap();
    let set = released(state, &Switches::load(state));
    assert!(leaves(&set, &v, "p.png") && !leaves(&set, &v, "q.png") && !leaves(&set, &v, "../p.png"));
    std::fs::write(vault.path().join("p.png"), "other bytes").unwrap();
    assert!(!leaves(&set, &v, "p.png"));
    switch("off", "on");
    assert!(!allows(), "captions off");
    switch("on", "off");
    assert!(!allows(), "ocr off");
    switch("on", "on");
    std::fs::write(&file, [0xff, 0xfe, b'\n']).unwrap();
    assert!(!allows(), "a file that is no text");
    std::fs::remove_file(&file).unwrap();
    assert!(!allows(), "no file");
}

#[test]
fn gate_gt_32() {
    let found = [Reason::Secret, Reason::Code, Reason::PasswordField, Reason::IdentityOrPayment, Reason::CardNumber];
    for reason in Reason::ALL {
        assert_eq!(reason.for_good(), found.contains(&reason), "{reason:?}");
    }
    let mut hashes = [hash("a"), hash("b")];
    hashes.sort();
    let [a, b] = hashes;
    let held: BTreeMap<String, Reason> = [(b.clone(), Reason::Code), (a.clone(), Reason::CardNumber)].into();
    let text = held_text(&held);
    assert_eq!(text, format!("held 1\n{a}\ta card number\n{b}\tcode\n"));
    assert_eq!(held_lines(&text), Some(held));
    assert_eq!(held_text(&BTreeMap::new()), "held 1\n");
    assert_eq!(held_lines("held 1\n"), Some(BTreeMap::new()), "a list with no hash");
    assert_eq!(held_lines("held 1"), Some(BTreeMap::new()), "also with no line end, as an editor may leave it");
    let unreadable = [
        String::new(),
        format!("held 2\n{a}\tcode\n"),
        format!("{a}\tcode\n"),
        format!("held 1\n{a} code\n"),
        format!("held 1\n{}\tcode\n", &a[..63]),
        format!("held 1\n{a}\tclear\n"),
        format!("held 1\n{a}\ttoo few words\n"),
        format!("held 1\n{a}\tthe reader could not read it\n"),
        format!("held 1\n{a}\tmore text than was read\n"),
        format!("held 1\n{a}\tsomething else\n"),
        format!("held 1\n{a}\tcode\n\n{b}\tcode\n"),
        format!("held 1\r\n{a}\tcode\r\n"),
        format!("held 1\n{a}\tcode\n{a}\ta secret\n"),
    ];
    for text in &unreadable {
        assert_eq!(held_lines(text), None, "{text:?}");
    }
    // what a record says the rules found, under whatever stamp: the lines with one of the five reasons
    let d = tempfile::tempdir().unwrap();
    assert!(found_in_record(d.path()).is_empty(), "no record");
    std::fs::create_dir_all(d.path().join("gate")).unwrap();
    // (its first line is the stamp, whatever it looks like)
    let record = format!("{}\tcode\n{a}\ta card number\n{b}\tclear\n{}\ttoo few words\nnot a line\n{}\tcode\n", hash("e"), hash("c"), hash("d"));
    std::fs::write(d.path().join("gate").join("verdicts.tsv"), record).unwrap();
    assert_eq!(found_in_record(d.path()), [(a.clone(), Reason::CardNumber), (hash("d"), Reason::Code)].into());
}
