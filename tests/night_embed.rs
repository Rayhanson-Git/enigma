//! acceptance/night_embed.yaml
mod common;
use common::fake_server::{Rig, gone};
use common::{lite, write_file};
use enigma_mcp::helper::Settings;
use enigma_mcp::media::{self, Tools, Type, audio_windows, media_type, plain_wav, wav};
use enigma_mcp::night_embed::{self, Health, Options, Report, conclude};
use enigma_mcp::store::Store;
use enigma_mcp::vault::Vault;
use serde_json::json;
use std::cell::Cell;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const CHAT: &str = "---\ncreated: 2026-01-02\n---\n# Title\n\nExport line.\n\n### 1. System - 2026-01-02 10:00:00\n\nsys\n\n### 2. User - 2026-01-02 10:00:05\n\nWhat is a heap?\n\n### 3. Tool (web.run) - 2026-01-02 10:00:06\n\nTOOL OUTPUT\n\n### 4. Assistant - 2026-01-02 10:00:09\n\nA heap is a tree.\n\n### 12. User - 2026-01-03 08:00:00 \n\nAnd a stack?\n\n### 13. Assistant (final) - 2026-01-03 08:00:04\n\nLast in, first out.\n";
const PLAN: &str = "Notes/2026-03-04 Plan.md";

/// NV of the acceptance file.
fn night_vault() -> TempDir {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), "Chats/c.md", CHAT);
    write_file(d.path(), PLAN, "# Plan\n\nShip it.\n");
    write_file(d.path(), "Claude/Evals.md", "# Evals\n\nGenerated.\n");
    write_file(d.path(), "Media/pic.png", "png bytes");
    std::fs::write(d.path().join("Media/clip.wav"), wav(&[7i16; 16_000])).unwrap();
    write_file(d.path(), "Media/data.zip", "zip bytes");
    d
}

fn tools(rig: &Rig) -> Tools {
    Tools { ffmpeg: "/no/such/ffmpeg".into(), ffprobe: "/no/such/ffprobe".into(), scratch: rig.state.clone() }
}

fn run_with(rig: &Rig, vault: &TempDir, settings: &Settings, text_only: bool, critical: &dyn Fn() -> bool, deadline: SystemTime) -> Report {
    std::fs::create_dir_all(&rig.state).unwrap();
    let o = Options { deadline, text_only, critical, tools: tools(rig), documents: None, pictures: None };
    night_embed::run(&Vault::open(vault.path()).unwrap(), &rig.state, settings, &o).unwrap()
}

fn any_run(rig: &Rig, vault: &TempDir) -> Report {
    run_with(rig, vault, &rig.settings, false, &|| false, SystemTime::now() + Duration::from_secs(60))
}

/// A run that must not end in a health failure.
fn run(rig: &Rig, vault: &TempDir) -> Report {
    let rep = any_run(rig, vault);
    assert!(rep.health.is_none(), "{:?}; server log: {}", rep.health, std::fs::read_to_string(rig.state.join("helper.log")).unwrap_or_default());
    rep
}

fn anchors(rig: &Rig, path: &str) -> Vec<String> {
    Store::open(&rig.state).unwrap().rows(path).unwrap().into_iter().map(|r| r.anchor).collect()
}

fn line(rep: &Report, start: &str) -> String {
    rep.lines().into_iter().find(|l| l.starts_with(start)).unwrap_or_default()
}

#[test]
fn night_embed_me_01() {
    for (kind, names) in [
        (Type::Image, &["a.png", "b.JPG", "c.jpeg", "d.gif", "x/e.webp"][..]),
        (Type::Audio, &["a.wav", "b.MP3", "c.m4a", "d.ogg", "e.oga", "f.opus", "g.flac", "h.aac"]),
        (Type::Video, &["a.mp4", "b.MOV", "c.m4v", "d.webm", "e.mkv"]),
    ] {
        for name in names {
            assert_eq!(media_type(name), Some(kind), "{name}");
        }
    }
    for name in ["x.zip", "x.pdf", "x.md", "noext", ".hidden", "dir.png/noext"] {
        assert_eq!(media_type(name), None, "{name}");
    }
}

#[test]
fn night_embed_me_02() {
    let samples: Vec<i16> = (0..40_000).map(|i| (i % 2000) as i16 - 1000).collect();
    assert_eq!(plain_wav(&wav(&samples)), Some(samples.clone()));
    let windows = audio_windows(&samples, 1);
    let lens: Vec<usize> = windows.iter().map(|w| plain_wav(w).unwrap().len()).collect();
    assert_eq!(lens, [16_000, 16_000, 8_000]);
    let joined: Vec<i16> = windows.iter().flat_map(|w| plain_wav(w).unwrap()).collect();
    assert_eq!(joined, samples);
    let mut other_rate = wav(&samples);
    other_rate[24..28].copy_from_slice(&24_000u32.to_le_bytes());
    let mut stereo = wav(&samples);
    stereo[22..24].copy_from_slice(&2u16.to_le_bytes());
    for not_plain in [other_rate, stereo, b"not a wav file at all".to_vec(), vec![]] {
        assert_eq!(plain_wav(&not_plain), None);
    }
}

/// FFMPEG and FFPROBE of the acceptance file; `sound`, `probe` and `streams` are what the stubs do for the sound track, the length and the question for a sound track.
#[cfg(unix)] // sh scripts, so the cases that use them are POSIX only
fn stubs(dir: &std::path::Path, sound: &str, probe: &str, streams: &str) -> Tools {
    let ffmpeg = format!(
        "#!/bin/sh\necho \"$*\" >> \"{log}\"\nfor last; do :; done\ncase \" $* \" in *' -f s16le '*) {sound} ;; *) printf VIDEO > \"$last\" ;; esac\n",
        log = dir.join("ffmpeg.log").display()
    );
    let ffprobe = format!(
        "#!/bin/sh\necho \"$*\" >> \"{}\"\ncase \" $* \" in *' stream=index '*) {streams} ;; *) {probe} ;; esac\n",
        dir.join("ffprobe.log").display()
    );
    Tools { ffmpeg: common::stub_program(dir, "ffmpeg", &ffmpeg, ""), ffprobe: common::stub_program(dir, "ffprobe", &ffprobe, ""), scratch: dir.to_path_buf() }
}

#[cfg(unix)]
const TWO_SECONDS: &str = "head -c 64000 /dev/zero";

#[cfg(unix)]
fn log(dir: &std::path::Path, name: &str) -> Vec<String> {
    std::fs::read_to_string(dir.join(name)).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
}

#[test]
#[cfg(unix)] // FFMPEG is a sh script
fn night_embed_me_03() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let file = dir.join("voice.wav");
    let mut bytes = wav(&[1i16; 100]);
    bytes[24..28].copy_from_slice(&24_000u32.to_le_bytes());
    std::fs::write(&file, bytes).unwrap();
    let t = stubs(&dir, TWO_SECONDS, "echo 0", "echo 0");
    let windows = media::windows(&file, Type::Audio, &t).unwrap();
    assert_eq!(windows.iter().map(|w| w.kind).collect::<Vec<_>>(), [Type::Audio]);
    assert_eq!(log(&dir, "ffmpeg.log"), [format!("-v error -nostdin -i {} -vn -ac 1 -ar 16000 -f s16le -", file.display())]);
    let none = Tools { ffmpeg: "/no/such/ffmpeg".into(), ..t };
    assert!(media::windows(&file, Type::Audio, &none).is_err());
}

#[test]
fn night_embed_me_04() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("pic.png");
    std::fs::write(&file, b"abc").unwrap();
    let t = Tools { ffmpeg: "/no/such/ffmpeg".into(), ffprobe: "/no/such/ffprobe".into(), scratch: d.path().to_path_buf() };
    let windows = media::windows(&file, Type::Image, &t).unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].input, json!({"content": [{"type": "image_url", "image_url": {"url": "data:image/png;base64,YWJj"}}]}));
}

#[test]
#[cfg(unix)] // FFMPEG and FFPROBE are sh scripts
fn night_embed_me_05() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let file = dir.join("v.mp4");
    std::fs::write(&file, b"video").unwrap();
    let windows = media::windows(&file, Type::Video, &stubs(&dir, TWO_SECONDS, "echo 120.5", "echo 0")).unwrap();
    assert_eq!(windows.iter().map(|w| w.kind).collect::<Vec<_>>(), [Type::Video, Type::Video, Type::Video, Type::Audio]);
    assert_eq!(windows[0].input, json!({"content": [{"type": "input_video", "input_video": {"data": "VklERU8="}}]}));
    let calls = log(&dir, "ffmpeg.log");
    let scratch = dir.join(format!("embed-window-{}.mp4", std::process::id()));
    for (k, call) in calls.iter().take(3).enumerate() {
        let want = format!(
            "-v error -nostdin -y -ss {} -t 50 -i {} -an -vf fps=1 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -f mp4 {}",
            k * 50,
            file.display(),
            scratch.display()
        );
        assert_eq!(call, &want);
    }
    assert_eq!(calls.len(), 4);
    assert_eq!(log(&dir, "ffprobe.log"), [format!("-v error -show_entries format=duration -of default=nw=1:nk=1 {}", file.display())]);
    assert!(!scratch.exists());
}

#[test]
#[cfg(unix)] // FFMPEG and FFPROBE are sh scripts
fn night_embed_me_06() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().canonicalize().unwrap();
    let file = dir.join("v.mp4");
    std::fs::write(&file, b"video").unwrap();
    let silent = media::windows(&file, Type::Video, &stubs(&dir, "exit 1", "echo 20", "true")).unwrap();
    assert_eq!(silent.iter().map(|w| w.kind).collect::<Vec<_>>(), [Type::Video]);
    assert!(media::windows(&file, Type::Video, &stubs(&dir, "exit 1", "echo 20", "echo 1")).is_err(), "a sound track that fails is a failed file");
    assert!(media::windows(&file, Type::Video, &stubs(&dir, TWO_SECONDS, "exit 1", "echo 0")).is_err());
}

#[test]
fn night_embed_ne_01() {
    let (rig, vault) = (Rig::new(), night_vault());
    let rep = run(&rig, &vault);
    let store = Store::open(&rig.state).unwrap();
    let chat = store.rows("Chats/c.md").unwrap();
    assert_eq!(chat.iter().map(|r| r.anchor.as_str()).collect::<Vec<_>>(), ["head", "t2", "t12"]);
    assert!(chat.iter().all(|r| r.kind == "chat"));
    let dates: Vec<Option<&str>> = chat.iter().map(|r| r.date.as_deref()).collect();
    assert_eq!(dates, [Some("2026-01-02"), Some("2026-01-02 10:00:05"), Some("2026-01-03 08:00:00")]);
    let plan = store.rows(PLAN).unwrap();
    assert_eq!((plan.len(), plan[0].anchor.as_str(), plan[0].kind.as_str(), plan[0].date.as_deref()), (1, "s1", "note", Some("2026-03-04")));
    for (path, kind) in [("Media/pic.png", "image"), ("Media/clip.wav", "audio")] {
        let rows = store.rows(path).unwrap();
        assert_eq!((rows.len(), rows[0].anchor.as_str(), rows[0].kind.as_str(), rows[0].date.as_deref()), (1, "m1", kind, None), "{path}");
    }
    assert!(store.rows("Claude/Evals.md").unwrap().is_empty() && store.rows("Media/data.zip").unwrap().is_empty());
    assert_eq!((rep.text_done, rep.text_total, rep.notes), (4, 4, 2));
    assert_eq!(rep.media.map(|c| (c.done, c.total, c.windows)), [(1, 1, 1), (1, 1, 1), (0, 0, 0)]);
    assert_eq!((rep.other, rep.unreadable, rep.failed, rep.embedded, rep.tokens, rep.left), (1, 0, 0, 6, 42, 0));
    assert!(rep.health.is_none() && rep.stopped.is_none());
    assert_eq!(line(&rep, "embed: coverage text"), "embed: coverage text 4 of 4 windows (100.0%) in 2 notes");
    assert_eq!(line(&rep, "embed: coverage audio"), "embed: coverage audio 1 of 1 files (100.0%), 1 windows");
    assert_eq!(line(&rep, "embed: not embedded"), "embed: not embedded: 1 other files, 0 unreadable, 0 failed");
    let inputs = rig.inputs();
    assert_eq!(inputs.len(), 10);
    assert!(inputs[..2].iter().all(|i| i.starts_with("\"title: self-check | text: ")), "{:?}", &inputs[..2]);
    assert!(inputs[4..7].iter().all(|i| i.starts_with("\"title: c | text: ")), "{:?}", &inputs[4..7]);
    assert!(inputs[7].starts_with("\"title: 2026-03-04 Plan | text: # Plan"), "{}", inputs[7]);
    assert!(inputs[8].contains("input_audio") && inputs[9].contains("image_url") && !inputs[9].contains("title:"));
    assert!(!rig.state.join("helper.lock").exists());
    assert!(gone(rig.server_pid()));
}

#[test]
fn night_embed_ne_02() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    let rep = run(&rig, &vault);
    assert_eq!((rep.embedded, rep.left, rig.requests()), (0, 0, 12));
    assert!(!rig.starts()[1].contains(&"--mmproj".to_string()), "nothing to do for media: a text load");
}

#[test]
fn night_embed_ne_03() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    let before = Store::open(&rig.state).unwrap().rows("Chats/c.md").unwrap();
    write_file(vault.path(), "Chats/c.md", &CHAT.replace("Last in, first out.", "A stack is last in, first out."));
    let rep = run(&rig, &vault);
    assert_eq!((rep.embedded, rep.left), (1, 0));
    let after = Store::open(&rig.state).unwrap().rows("Chats/c.md").unwrap();
    assert_eq!((&after[0], &after[1]), (&before[0], &before[1]));
    assert_ne!(after[2].hash, before[2].hash);
    assert!(rig.inputs().last().unwrap().contains("A stack is last in"));
}

#[test]
fn night_embed_ne_04() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    std::fs::create_dir_all(vault.path().join("Media/sorted")).unwrap();
    std::fs::rename(vault.path().join("Media/pic.png"), vault.path().join("Media/sorted/pic.png")).unwrap();
    let rep = run(&rig, &vault);
    assert_eq!((rep.embedded, rep.media[0].done, rep.media[0].total), (0, 1, 1));
    assert!(!rig.starts()[1].contains(&"--mmproj".to_string()), "a moved file needs no media load");
    assert_eq!(anchors(&rig, "Media/sorted/pic.png"), ["m1"]);
    assert!(anchors(&rig, "Media/pic.png").is_empty());
}

#[test]
#[cfg(unix)] // a note made unreadable by its permission bits
fn night_embed_ne_05() {
    use std::os::unix::fs::PermissionsExt;
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    std::fs::remove_file(vault.path().join(PLAN)).unwrap();
    let chat = vault.path().join("Chats/c.md");
    std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable_anyway = std::fs::read(&chat).is_ok(); // a privileged user reads it all the same
    let rep = run(&rig, &vault);
    std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(anchors(&rig, PLAN).is_empty());
    assert_eq!(anchors(&rig, "Chats/c.md").len(), 3);
    assert_eq!(rep.unreadable, usize::from(!readable_anyway));
}

#[test]
fn night_embed_ne_06() {
    let (rig, vault) = (Rig::new(), night_vault());
    rig.behave(json!({"fail_on": "Ship it"}));
    let rep = run(&rig, &vault);
    assert_eq!((rep.embedded, rep.left, rep.health.as_ref()), (5, 1, None));
    rig.behave(json!({}));
    let rep = run(&rig, &vault);
    assert_eq!((rep.embedded, rep.left), (1, 0));
}

#[test]
fn night_embed_ne_07() {
    let (rig, vault) = (Rig::new(), night_vault());
    let soon = SystemTime::now() + Duration::from_secs(60);
    let late = run_with(&rig, &vault, &rig.settings, false, &|| false, SystemTime::now() - Duration::from_secs(1));
    assert_eq!(late.stopped.as_deref(), Some("the deadline has passed"));
    let tight = run_with(&rig, &vault, &rig.settings, false, &|| true, soon);
    assert_eq!(tight.stopped.as_deref(), Some("memory pressure is critical"));
    assert!(line(&tight, "embed: run").ends_with("; stopped: memory pressure is critical"));
    assert!(rig.starts().is_empty(), "no server may be started");

    let many = tempfile::tempdir().unwrap();
    for i in 0..30 {
        write_file(many.path(), &format!("N{i:02}.md"), &format!("# Note {i}\n\nBody {i}.\n"));
    }
    let asked = Cell::new(0);
    let later = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };
    let first = run_with(&rig, &many, &rig.settings, true, &later, soon);
    assert_eq!((first.embedded, first.left, first.stopped.as_deref()), (25, 5, Some("memory pressure is critical")));
    assert_eq!(line(&first, "embed: about"), "embed: about 1 more runs like this one to finish");
    let second = run_with(&rig, &many, &rig.settings, true, &|| false, soon);
    assert_eq!((second.embedded, second.left, second.stopped), (5, 0, None));
}

#[test]
fn night_embed_ne_08() {
    let (rig, vault) = (Rig::new(), night_vault());
    let soon = SystemTime::now() + Duration::from_secs(60);
    let wrong = Settings { model_sha256: "0".repeat(64), ..rig.settings.clone() };
    let rep = run_with(&rig, &vault, &wrong, false, &|| false, soon);
    assert_eq!(rep.health.as_ref().map(|(h, _)| *h), Some(Health::Pin));
    assert!(line(&rep, "embed: health").starts_with("embed: health pin: "));
    let absent = Settings { server: "/no/such/llama-server".into(), ..rig.settings.clone() };
    let rep = run_with(&rig, &vault, &absent, false, &|| false, soon);
    assert_eq!(rep.health.as_ref().map(|(h, _)| *h), Some(Health::Start));
    assert!(Store::open(&rig.state).unwrap().files().unwrap().is_empty());
}

#[test]
fn night_embed_ne_09() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    rig.behave(json!({"salt": "another model"}));
    write_file(vault.path(), "New.md", "# New\n\nFresh text.\n");
    let rep = any_run(&rig, &vault);
    assert_eq!(rep.health.as_ref().map(|(h, _)| *h), Some(Health::SelfCheck));
    assert_eq!(rep.embedded, 0);
    assert!(anchors(&rig, "New.md").is_empty());
    assert!(!rig.state.join("helper.lock").exists());
}

#[test]
fn night_embed_ne_10() {
    let rig = Rig::new();
    let vault = tempfile::tempdir().unwrap();
    for i in 0..5 {
        write_file(vault.path(), &format!("Z{i}.md"), &format!("# Zoo {i}\n\nA zebra, number {i}.\n"));
    }
    rig.behave(json!({"fail_on": "zebra"}));
    let rep = run_with(&rig, &vault, &rig.settings, true, &|| false, SystemTime::now() + Duration::from_secs(60));
    assert_eq!(rep.health.as_ref().map(|(h, _)| *h), Some(Health::Server));
    assert_eq!(rig.requests(), 2 + 3);
    assert!(!rig.state.join("helper.lock").exists());
}

#[test]
fn night_embed_ne_11() {
    let d = tempfile::tempdir().unwrap();
    let clean = Report::default();
    let pin = Report { health: Some((Health::Pin, "x".into())), ..Default::default() };
    let stuck = Report { stopped: Some("memory pressure is critical".into()), left: 9, ..Default::default() };
    let moved = Report { embedded: 1, left: 8, stopped: Some("the deadline has passed".into()), ..Default::default() };
    assert_eq!(conclude(d.path(), &clean), (0, None));
    assert_eq!(conclude(d.path(), &pin), (10, None));
    assert_eq!(conclude(d.path(), &pin), (0, Some("embed: health pin again (already reported)".into())));
    assert_eq!(conclude(d.path(), &clean), (0, None));
    assert_eq!(conclude(d.path(), &pin).0, 10);
    assert_eq!(conclude(d.path(), &clean).0, 0);
    assert_eq!((conclude(d.path(), &stuck).0, conclude(d.path(), &stuck).0), (0, 0));
    let (code, said) = conclude(d.path(), &stuck);
    assert_eq!(code, 14);
    assert!(said.unwrap().starts_with("embed: health stalled: 3 runs in a row"));
    assert_eq!(conclude(d.path(), &stuck), (0, Some("embed: health stalled again (already reported)".into())));
    assert_eq!(conclude(d.path(), &moved).0, 0);
    assert_eq!((conclude(d.path(), &stuck).0, conclude(d.path(), &stuck).0), (0, 0));
    // a run that stopped with nothing left is not stalled, however often
    let idle = Report { stopped: Some("the deadline has passed".into()), ..Default::default() };
    assert_eq!([0; 4].map(|_| conclude(d.path(), &idle).0), [0; 4]);
    assert_eq!(conclude(d.path(), &stuck).0, 0, "the count began again");
    for (health, code) in [(Health::Start, 11), (Health::SelfCheck, 12), (Health::Server, 13)] {
        assert_eq!(conclude(d.path(), &Report { health: Some((health, "x".into())), ..Default::default() }).0, code);
    }
}

#[test]
fn night_embed_ne_12() {
    let (rig, vault) = (Rig::new(), night_vault());
    let rep = run_with(&rig, &vault, &rig.settings, true, &|| false, SystemTime::now() + Duration::from_secs(60));
    assert!(!rig.starts()[0].contains(&"--mmproj".to_string()));
    assert_eq!((rig.requests(), rep.embedded, rep.left), (6, 4, 0));
    assert!(anchors(&rig, "Media/pic.png").is_empty());
    assert_eq!(line(&rep, "embed: coverage image"), "embed: coverage image 0 of 1 files (0.0%) (media switched off)");
}

#[test]
fn night_embed_ne_13() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    let stamp = Store::open(&rig.state).unwrap().meta("stamp").unwrap().unwrap();
    Store::open(&rig.state).unwrap().set_meta("stamp", "an older rule set").unwrap();
    let rep = run(&rig, &vault);
    assert_eq!((rep.embedded, rep.left), (0, 0));
    assert_eq!(Store::open(&rig.state).unwrap().meta("stamp").unwrap(), Some(stamp));
}

fn night_bin(rig: &Rig, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_enigma-night"));
    for (k, _) in std::env::vars() {
        if k.starts_with("ENIGMA_") {
            cmd.env_remove(k);
        }
    }
    cmd.envs(rig.env()).args(args).arg("--state-dir").arg(&rig.state).stdin(Stdio::null());
    cmd
}

fn output(cmd: &mut Command) -> (i32, String) {
    let out = cmd.output().unwrap();
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn night_embed_ne_14() {
    let (rig, vault) = (Rig::new(), night_vault());
    let nv = vault.path().to_str().unwrap();
    let (code, said) = output(&mut night_bin(&rig, &["embed", nv]));
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("--attended") && rig.starts().is_empty());
    let (code, said) = output(&mut night_bin(&rig, &["embed", nv, "--deadline", "1"]));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("stopped: the deadline has passed"), "{said}");
    let (code, said) = output(&mut night_bin(&rig, &["embed", nv, "--attended"]));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("embed: coverage text 4 of 4 windows (100.0%) in 2 notes"), "{said}");
    // read as well: Windows locks a file only through a handle that may read or write it
    let held = std::fs::OpenOptions::new().read(true).append(true).open(rig.state.join("embed.lock")).unwrap();
    held.lock().unwrap();
    assert_eq!(output(&mut night_bin(&rig, &["embed", nv, "--attended"])).0, 3);
    drop(held);
    let wrong = |rig: &Rig| output(night_bin(rig, &["embed", nv, "--attended"]).env("ENIGMA_EG2_MODEL_SHA256", "0".repeat(64)));
    assert_eq!(wrong(&rig).0, 10);
    let (code, said) = wrong(&rig);
    assert_eq!(code, 0);
    assert!(said.contains("embed: health pin again (already reported)"), "{said}");
    let (code, said) = output(&mut night_bin(&rig, &["stop", nv]));
    assert_eq!((code, said.trim()), (0, "no model server was left"));
}

#[cfg(unix)]
fn wait_for(what: impl Fn() -> bool, within: Duration) -> bool {
    let until = std::time::Instant::now() + within;
    while std::time::Instant::now() < until {
        if what() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    what()
}

#[test]
#[cfg(unix)] // a shell stands in for the night; Windows has no parent check, so the step lives to its deadline (19 §3.5)
fn night_embed_ne_15() {
    use common::fake_server::alive;
    let (rig, vault) = (Rig::new(), night_vault());
    rig.behave(json!({"delay": 30}));
    let pid_file = rig.dir.path().join("night.pid");
    // the shell stands in for the night script: it starts the step and waits for it
    let script = format!("\"$@\" & echo $! > '{}'; wait", pid_file.display());
    let mut shell = Command::new("sh");
    shell.args(["-c", &script, "sh", env!("CARGO_BIN_EXE_enigma-night"), "embed", vault.path().to_str().unwrap(), "--attended", "--state-dir"]);
    shell.arg(&rig.state).envs(rig.env()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut shell = shell.spawn().unwrap();
    assert!(wait_for(|| rig.requests() > 0, Duration::from_secs(20)), "the step never reached the server");
    let night: u32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    let server = rig.server_pid();
    assert!(alive(night) && alive(server));
    shell.kill().unwrap();
    shell.wait().unwrap();
    assert!(wait_for(|| !alive(night) && !alive(server), Duration::from_secs(10)), "night {} server {}", alive(night), alive(server));
    assert!(!rig.state.join("helper.lock").exists());
}

#[test]
#[cfg(unix)] // a note made unreadable by its permission bits
fn night_embed_ne_16() {
    use std::os::unix::fs::PermissionsExt;
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    let current = Store::open(&rig.state).unwrap().meta("stamp").unwrap().unwrap();
    Store::open(&rig.state).unwrap().set_meta("stamp", "an older rule set").unwrap();
    let chat = vault.path().join("Chats/c.md");
    std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&chat).is_ok() {
        std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(0o644)).unwrap();
        return; // a privileged user reads it all the same
    }
    let rep = any_run(&rig, &vault);
    std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(rep.unreadable, 1);
    assert_eq!(Store::open(&rig.state).unwrap().meta("stamp").unwrap().as_deref(), Some("an older rule set"));
    run(&rig, &vault);
    assert_eq!(Store::open(&rig.state).unwrap().meta("stamp").unwrap(), Some(current));
}

#[test]
fn night_embed_ne_17() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    let before = Store::open(&rig.state).unwrap().files().unwrap();
    let away = tempfile::tempdir().unwrap();
    for entry in std::fs::read_dir(vault.path()).unwrap().flatten() {
        std::fs::rename(entry.path(), away.path().join(entry.file_name())).unwrap();
    }
    any_run(&rig, &vault);
    assert_eq!(Store::open(&rig.state).unwrap().files().unwrap(), before);
}

#[test]
fn night_embed_ne_18() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    std::fs::copy(vault.path().join("Media/pic.png"), vault.path().join("Media/same.wav")).unwrap();
    let rep = run(&rig, &vault);
    assert!(anchors(&rig, "Media/same.wav").is_empty(), "rows of another media type must not be taken over");
    assert_eq!(rep.failed, 1);
    let pic = Store::open(&rig.state).unwrap().rows("Media/pic.png").unwrap();
    assert_eq!((pic.len(), pic[0].kind.as_str()), (1, "image"));
}

#[test]
fn night_embed_ne_19() {
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    let other = rig.settings.model.with_file_name("other.gguf");
    std::fs::write(&other, "other text weights").unwrap();
    let b = Settings { model: other, model_sha256: enigma_mcp::store::sha256_hex(b"other text weights"), ..rig.settings.clone() };
    let rep = run_with(&rig, &vault, &b, false, &|| false, SystemTime::now() + Duration::from_secs(60));
    assert!(rep.health.is_none(), "{:?}", rep.health);
    assert!(rig.starts().last().unwrap().contains(&"--mmproj".to_string()), "the media must be embedded again by the new model");
    let store = Store::open(&rig.state).unwrap();
    for path in ["Media/pic.png", "Media/clip.wav"] {
        let rows = store.rows(path).unwrap();
        assert!(!rows.is_empty() && store.missing(path).unwrap().is_empty(), "{path}");
        let hash = &rows[0].hash;
        assert_eq!(store.vector(hash).unwrap().map(|v| v.len()), Some(4), "{path}");
    }
    assert_eq!(rep.media.map(|c| c.done)[..2], [1, 1]);
    let second = run_with(&rig, &vault, &b, false, &|| false, SystemTime::now() + Duration::from_secs(60));
    assert!(!rig.starts().last().unwrap().contains(&"--mmproj".to_string()), "nothing left for media: a text load");
    assert_eq!(second.embedded, 0);
}

#[test]
#[cfg(unix)] // a folder made unlistable by its permission bits
fn night_embed_ne_20() {
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        return; // root lists every folder
    }
    let rig = Rig::new();
    let vault = tempfile::tempdir().unwrap();
    write_file(vault.path(), "A/a.md", "# A\n\nFirst note.\n");
    write_file(vault.path(), "B/b.md", "# B\n\nSecond note.\n");
    run(&rig, &vault);
    let b = vault.path().join("B");
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unlisted = any_run(&rig, &vault);
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(anchors(&rig, "B/b.md"), ["s1"], "a folder that could not be listed is not a folder that went away");
    let said = line(&unlisted, "embed: the walk");
    assert_eq!(said, "embed: the walk met an entry it could not read (a folder that could not be listed); nothing was forgotten this run");
    let lines = unlisted.lines();
    assert_eq!(lines[lines.iter().position(|l| l.starts_with("embed: not embedded")).unwrap() + 1], said, "{lines:?}");
    std::fs::remove_dir_all(&b).unwrap();
    let listed = run(&rig, &vault);
    assert!(anchors(&rig, "B/b.md").is_empty(), "once it is gone, its rows go");
    assert_eq!(line(&listed, "embed: the walk"), "", "a walk that read every folder has no such line");
}

#[test]
fn night_embed_ne_21() {
    use enigma_mcp::faults::{self, Fault};
    let (rig, vault) = (Rig::new(), night_vault());
    faults::arm("dataless", Fault::Os(0), 10_000); // no file is downloaded
    let rep = any_run(&rig, &vault);
    faults::reset();
    assert!(rep.health.is_none(), "{:?}", rep.health);
    assert_eq!(rep.unreadable, 5, "the three notes, pic.png and clip.wav are counted, not opened");
    assert!(!rig.starts()[0].contains(&"--mmproj".to_string()), "no media to do: a text load");
    assert!(anchors(&rig, "Media/pic.png").is_empty() && anchors(&rig, "Media/clip.wav").is_empty());
    assert!(anchors(&rig, "Chats/c.md").is_empty() && anchors(&rig, PLAN).is_empty(), "a note that is not downloaded is not read");
    run(&rig, &vault);
    faults::arm("dataless", Fault::Os(0), 10_000);
    let rep = any_run(&rig, &vault);
    faults::reset();
    assert_eq!((rep.unreadable, anchors(&rig, "Media/pic.png"), anchors(&rig, "Media/clip.wav")), (5, vec!["m1".to_string()], vec!["m1".to_string()]), "their rows stay");
    assert_eq!((anchors(&rig, "Chats/c.md").len(), anchors(&rig, PLAN)), (3, vec!["s1".to_string()]), "and so do the notes' rows");
}

#[test]
fn night_embed_ne_22() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(d.path()).unwrap();
    // keyed before its first embed: keys, and no passages row yet
    s.put_keys("Chats/x.md", "t2", &[("context".into(), "about boats".into(), enigma_mcp::store::window_hash("m", "key: about boats"))]).unwrap();
    assert_eq!(s.remove_missing(&std::collections::HashSet::from(["Other.md".to_string()])).unwrap(), 1);
    assert!(s.keyed().unwrap().is_empty(), "the keys of a deleted note leave with it");
}

#[test]
fn night_embed_ne_23() {
    let d = tempfile::tempdir().unwrap();
    let gone = Vault { root: d.path().join("gone") };
    for notes in [true, false] {
        let (found, complete) = enigma_mcp::search::walk_checked(&gone, None, notes).unwrap();
        assert!(found.is_empty() && !complete, "a vault folder that is not there is no complete walk (notes: {notes})");
    }
}

#[test]
#[cfg(unix)] // a folder made unlistable by its permission bits
fn night_embed_ne_24() {
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        return; // root lists every folder
    }
    let rig = Rig::new();
    let vault = tempfile::tempdir().unwrap();
    write_file(vault.path(), "A/a.md", "# A\n\nFirst note.\n");
    write_file(vault.path(), "B/b.md", "# B\n\nSecond note.\n");
    run(&rig, &vault);
    let stamp = || Store::open(&rig.state).unwrap().meta("stamp").unwrap();
    let (stamp_a, row_a) = (stamp(), Store::open(&rig.state).unwrap().rows("B/b.md").unwrap());
    let other = rig.settings.model.with_file_name("other.gguf");
    std::fs::write(&other, "other text weights").unwrap();
    let model_b = Settings { model: other, model_sha256: enigma_mcp::store::sha256_hex(b"other text weights"), ..rig.settings.clone() };
    let run_b = || run_with(&rig, &vault, &model_b, false, &|| false, SystemTime::now() + Duration::from_secs(60));
    let b = vault.path().join("B");
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unlisted = run_b();
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(unlisted.health.is_none(), "{:?}", unlisted.health);
    assert_eq!(stamp(), stamp_a, "b.md was not listed: its row is still model A's, so the stamp must be too");
    assert!(run_b().health.is_none());
    let store = Store::open(&rig.state).unwrap();
    let row_b = store.rows("B/b.md").unwrap();
    assert_ne!(row_b[0].hash, row_a[0].hash, "listed again, b.md is split again for model B");
    assert!(store.missing("B/b.md").unwrap().is_empty());
    assert_ne!(stamp(), stamp_a, "every note was listed and read: the stamp is model B's");
}

#[test]
#[cfg(unix)] // a folder made unlistable by its permission bits
fn night_embed_ne_25() {
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        return; // root lists every folder
    }
    // a pass under model B that could not finish leaves rows of both models; back on model A, the stamp it
    // kept would have vouched for a.md's model-B rows and the note would have been skipped unread
    let rig = Rig::new();
    let vault = tempfile::tempdir().unwrap();
    write_file(vault.path(), "A/a.md", "# A\n\nFirst note.\n");
    write_file(vault.path(), "B/b.md", "# B\n\nSecond note.\n");
    run(&rig, &vault);
    let rows = |note: &str| Store::open(&rig.state).unwrap().rows(note).unwrap();
    let (a_under_a, b_under_a) = (rows("A/a.md"), rows("B/b.md"));
    let other = rig.settings.model.with_file_name("other.gguf");
    std::fs::write(&other, "other text weights").unwrap();
    let model_b = Settings { model: other, model_sha256: enigma_mcp::store::sha256_hex(b"other text weights"), ..rig.settings.clone() };
    let b = vault.path().join("B");
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unlisted = run_with(&rig, &vault, &model_b, false, &|| false, SystemTime::now() + Duration::from_secs(60));
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(unlisted.health.is_none(), "{:?}", unlisted.health);
    assert_ne!(rows("A/a.md")[0].hash, a_under_a[0].hash, "listed under model B, a.md was split for it");
    assert!(run(&rig, &vault).health.is_none());
    assert_eq!(rows("A/a.md"), a_under_a, "back on model A, a.md is split for model A again");
    assert_eq!(rows("B/b.md"), b_under_a);
}

#[test]
fn night_embed_ne_26() {
    // an older macOS keeps a note that is not downloaded as `.Name.md.icloud` beside where the note was: no walk
    // lists the note, and its rows were forgotten as a deleted note's are
    let rig = Rig::new();
    let vault = tempfile::tempdir().unwrap();
    write_file(vault.path(), "A/a.md", "# A\n\nFirst note.\n");
    write_file(vault.path(), "B/b.md", "# B\n\nSecond note.\n");
    run(&rig, &vault);
    let store = || Store::open(&rig.state).unwrap();
    let (row_b, stamp_a) = (store().rows("B/b.md").unwrap(), store().meta("stamp").unwrap());
    std::fs::rename(vault.path().join("B/b.md"), vault.path().join("B/.b.md.icloud")).unwrap();
    // a placeholder left beside a note that is on the Mac stands for nothing: the note itself was read
    write_file(vault.path(), "A/.a.md.icloud", "placeholder");
    // nor does one beside a generated note, which is read and has no rows to keep
    write_file(vault.path(), "Claude/Archive.md", "# Archive\n");
    write_file(vault.path(), "Claude/.Archive.md.icloud", "placeholder");
    let rep = run(&rig, &vault);
    assert!(rep.health.is_none(), "{:?}", rep.health);
    assert_eq!((rep.unreadable, store().rows("B/b.md").unwrap()), (1, row_b.clone()), "counted, and its rows stay");
    // its rows are still the old rules': a run under another model must not store that model's stamp
    let other = rig.settings.model.with_file_name("other.gguf");
    std::fs::write(&other, "other text weights").unwrap();
    let model_b = Settings { model: other, model_sha256: enigma_mcp::store::sha256_hex(b"other text weights"), ..rig.settings.clone() };
    let run_b = || run_with(&rig, &vault, &model_b, false, &|| false, SystemTime::now() + Duration::from_secs(60));
    assert!(run_b().health.is_none());
    assert_eq!((store().rows("B/b.md").unwrap(), store().meta("stamp").unwrap()), (row_b.clone(), stamp_a.clone()));
    std::fs::rename(vault.path().join("B/.b.md.icloud"), vault.path().join("B/b.md")).unwrap();
    assert!(run_b().health.is_none());
    assert_ne!(store().rows("B/b.md").unwrap()[0].hash, row_b[0].hash, "downloaded again, b.md is split for model B");
    assert_ne!(store().meta("stamp").unwrap(), stamp_a, "every note was read: the stamp is model B's");
}

#[test]
fn night_embed_ne_27() {
    // 20 §2 step 3: pictures and sound but no media file set; the text is embedded and the media wait
    let (rig, vault) = (Rig::new(), night_vault());
    let no_media = Settings { mmproj: None, mmproj_sha256: None, ..rig.settings.clone() };
    for night in 0..4 {
        let rep = run_with(&rig, &vault, &no_media, false, &|| false, SystemTime::now() + Duration::from_secs(60));
        assert!(rep.health.is_none(), "night {night}: {:?}", rep.health);
        assert_eq!((rep.text_done, rep.text_total, rep.embedded, rep.left), (4, 4, if night == 0 { 4 } else { 0 }, 0), "night {night}");
        assert_eq!(line(&rep, "embed: coverage image"), "embed: coverage image 0 of 1 files (0.0%) (waiting for a media file: eg2_mmproj)");
        assert_eq!(conclude(&rig.state, &rep).0, 0, "night {night}: media that wait never look stalled");
    }
    assert!(rig.starts().iter().all(|argv| !argv.contains(&"--mmproj".to_string())), "a text load every night");
    assert!(anchors(&rig, "Media/pic.png").is_empty() && anchors(&rig, "Media/clip.wav").is_empty());
    // the media file set, the next run embeds the media
    let rep = run(&rig, &vault);
    assert_eq!((rep.embedded, rep.left), (2, 0));
    assert!(rig.starts().last().unwrap().contains(&"--mmproj".to_string()));
}

#[test]
fn night_embed_ne_30() {
    // 20 §2 steps 2 and 3: a run that stops at once counts media that wait as not work left, like any other run
    let (rig, vault) = (Rig::new(), night_vault());
    let no_media = Settings { mmproj: None, mmproj_sha256: None, ..rig.settings.clone() };
    assert!(run_with(&rig, &vault, &no_media, false, &|| false, SystemTime::now() + Duration::from_secs(60)).health.is_none());
    let past = SystemTime::now() - Duration::from_secs(1);
    let later = SystemTime::now() + Duration::from_secs(60);
    for (night, critical, deadline) in [(0, false, past), (1, false, past), (2, false, past), (3, true, later)] {
        let rep = run_with(&rig, &vault, &no_media, false, &|| critical, deadline);
        assert!(rep.stopped.is_some(), "night {night}");
        assert_eq!(rep.left, 0, "night {night}");
        assert_eq!(line(&rep, "embed: coverage image"), "embed: coverage image 0 of 1 files (0.0%) (waiting for a media file: eg2_mmproj)");
        assert_eq!(conclude(&rig.state, &rep).0, 0, "night {night}: media that wait never look stalled");
    }
}

#[test]
fn night_embed_ne_28() {
    // 20 §4 (D7): the model settings from the switch file alone; a value there wins over the variable
    let (rig, vault) = (Rig::new(), night_vault());
    let s = &rig.settings;
    std::fs::create_dir_all(&rig.state).unwrap();
    let sw = json!({"eg2_server": s.server, "eg2_model": s.model, "eg2_model_sha256": s.model_sha256, "eg2_mmproj": s.mmproj, "eg2_mmproj_sha256": s.mmproj_sha256});
    std::fs::write(rig.state.join("switches.json"), sw.to_string()).unwrap();
    let nv = vault.path().to_str().unwrap();
    let night = || {
        let mut cmd = night_bin(&rig, &["embed", nv, "--attended"]);
        for (name, _) in rig.env() {
            cmd.env_remove(name);
        }
        cmd
    };
    let (code, said) = output(&mut night());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("embed: coverage text 4 of 4 windows (100.0%) in 2 notes"), "{said}");
    assert!(rig.starts()[0].contains(&"--mmproj".to_string()), "the media file came from the switch file");
    let (code, said) = output(night().env("ENIGMA_EG2_MODEL_SHA256", "0".repeat(64)));
    assert_eq!(code, 0, "the switch's pin wins over the variable's: {said}");
}

#[test]
fn night_embed_ne_31() {
    // 19 §3.1: a night without a model says which setting to record
    let (rig, vault) = (Rig::new(), night_vault());
    let mut cmd = night_bin(&rig, &["embed", vault.path().to_str().unwrap(), "--attended"]);
    for (name, _) in rig.env() {
        cmd.env_remove(name);
    }
    let (_, said) = output(&mut cmd);
    assert!(said.contains("eg2_model is not set (the switch eg2_model, or the variable ENIGMA_EG2_MODEL)"), "{said}");
    assert!(rig.starts().is_empty());
}

#[test]
fn night_embed_ne_29() {
    // 20 §4: under lite the night's two steps start nothing and change nothing
    let (rig, vault) = (Rig::new(), night_vault());
    lite(&rig.state);
    let nv = vault.path().to_str().unwrap();
    for step in ["embed", "stages"] {
        let (code, said) = output(&mut night_bin(&rig, &[step, nv, "--attended"]));
        assert_eq!((code, said.trim()), (0, "lite: nothing to do"), "{step}");
    }
    assert!(rig.starts().is_empty(), "no model server was started");
    for file in ["embed.lock", "stages.lock", "passages.db"] {
        assert!(!rig.state.join(file).exists(), "{file}");
    }
}

#[test]
fn night_embed_tr_45() {
    // 36 §1.5: a stray copy of a transcript note is not embedded, and rows an older night gave it leave with the next
    const COPY: &str = "Claude/Transcripts/Chats/c (transcript) 2.md";
    let (rig, vault) = (Rig::new(), night_vault());
    write_file(vault.path(), COPY, CHAT);
    run(&rig, &vault);
    assert!(anchors(&rig, COPY).is_empty(), "a stray copy is not embedded");
    let mut store = Store::open(&rig.state).unwrap();
    let rows = store.rows("Chats/c.md").unwrap();
    store.replace(COPY, "as an older night left them", &rows).unwrap();
    drop(store);
    assert_eq!(anchors(&rig, COPY).len(), 3);
    run(&rig, &vault);
    assert!(anchors(&rig, COPY).is_empty(), "its old rows are forgotten");
    assert_eq!(anchors(&rig, "Chats/c.md").len(), 3);
}

#[test]
fn night_embed_tr_54() {
    // 36 §8: a note's picture lines are embedded with their exchange, and leave the store when they leave the note
    const NOTE: &str = "Claude/Transcripts/Chats/c (transcript).md";
    const HEAD: &str = "---\ntype: transcript\n---\n\n";
    let (rig, vault) = (Rig::new(), night_vault());
    run(&rig, &vault);
    assert!(anchors(&rig, NOTE).is_empty());
    let with = format!("{HEAD}### 2. User ([picture](../../../Media/pic.png), 1 lines) - 2026-01-02 10:00:05\n\n> PICMARK zebra crossing words\n");
    write_file(vault.path(), NOTE, &with);
    run(&rig, &vault);
    assert_eq!(anchors(&rig, NOTE), ["t2"], "the exchange of the picture's turn is embedded");
    let hash = Store::open(&rig.state).unwrap().rows(NOTE).unwrap()[0].hash.clone();
    // other words in the picture's lines are another text: the row is embedded anew
    write_file(vault.path(), NOTE, &with.replace("PICMARK zebra", "another"));
    run(&rig, &vault);
    assert_ne!(Store::open(&rig.state).unwrap().rows(NOTE).unwrap()[0].hash, hash);
    // the pictures taken out of a note of pictures alone: its frontmatter alone, and no row of it is left
    write_file(vault.path(), NOTE, HEAD);
    run(&rig, &vault);
    assert!(anchors(&rig, NOTE).is_empty(), "no row of a note that holds nothing");
    assert_eq!(anchors(&rig, "Chats/c.md").len(), 3);
    // and of a note with a clip, the picture's turn leaves and the clip's stays
    let clip = "### 12. User ([clip](../../../Media/clip.wav), 1 s) - 2026-01-03 08:00:00\n\nheard words\n";
    write_file(vault.path(), NOTE, &format!("{with}\n{clip}"));
    run(&rig, &vault);
    assert_eq!(anchors(&rig, NOTE), ["t2", "t12"]);
    write_file(vault.path(), NOTE, &format!("{HEAD}{clip}"));
    run(&rig, &vault);
    assert_eq!(anchors(&rig, NOTE), ["t12"]);
}
