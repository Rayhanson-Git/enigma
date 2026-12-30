//! acceptance/transcripts.yaml: hearing a clip and the night step (TR-20 on). The listener is a stand-in; the real
//! model is heard only where ENIGMA_TEST_SPEECH_MODEL names its folder (TR-30).
mod common;
use common::write_file;
use enigma_mcp::media::{self, Tools};
use enigma_mcp::speech::{self, Hear};
use enigma_mcp::transcripts::{self, Options, Report, path_of};
use enigma_mcp::vault::Vault;
use serde_json::Value;
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const CHAT: &str = "Chats/Talk.md";
const TALK: &str = "# Talk\n\n### 1. User - 2026-01-01 10:00:00\n\n[asset: sediment://file_aaaaaaaa]\ntyped beside\n\n### 2. Assistant - 2026-01-01 10:00:05\n\n[asset: sediment://file_bbbbbbbb]\nThe reply text.\n\n### 3. User - 2026-01-02 09:00:00\n\na typed question\n\n### 4. Assistant - 2026-01-02 09:00:07\n\n[asset: sediment://file_cccccccc]\nAnother reply.\n\n### 5. User - 2026-01-03 08:00:00\n\n[asset: sediment://file_dddddddd]\n";
const NOTE: &str = "---\ntype: transcript\n---\n\n### 1. User ([clip](../../../Media/voice%20notes/file_aaaaaaaa-1.wav), 1 s) - 2026-01-01 10:00:00\n\nwords 1\n\n### 2. Assistant ([clip](../../../Media/file_bbbbbbbb.wav), 2 s) - 2026-01-01 10:00:05\n\nwords 2\n\n### 3. User - 2026-01-02 09:00:00\n\n### 4. Assistant ([clip](../../../Media/file_cccccccc.wav), 2 s) - 2026-01-02 09:00:07\n\nwords 3\n\n### 5. User ([clip](../../../Media/file_dddddddd.wav), 2 s) - 2026-01-03 08:00:00\n\n(silence, 2 s)\n";

/// A 16-bit PCM WAV file: `channels` interleaved, at `rate`.
fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
    out.extend_from_slice(&(2 * channels).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// A tone of `hz` at `rate`, `level` of full scale.
fn tone(rate: u32, hz: f64, seconds: f64, level: f64) -> Vec<i16> {
    (0..(f64::from(rate) * seconds) as usize).map(|i| (level * 32767.0 * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin()) as i16).collect()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

fn clip(root: &Path, rel: &str, seconds: f64, level: f64) {
    let file = root.join(rel);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, wav(24_000, 1, &tone(24_000, 440.0, seconds, level))).unwrap();
}

/// The chat with four clips (the last one silent) and a clip no note names.
fn vault() -> TempDir {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), CHAT, TALK);
    clip(d.path(), "Media/voice notes/file_aaaaaaaa-1.wav", 1.0, 0.3);
    clip(d.path(), "Media/file_bbbbbbbb.wav", 2.0, 0.3);
    clip(d.path(), "Media/file_cccccccc.wav", 1.5, 0.3);
    clip(d.path(), "Media/file_dddddddd.wav", 2.0, 0.0);
    clip(d.path(), "Media/loose.wav", 1.0, 0.3);
    d
}

/// The stand-in listener: its n-th call says "words n", or fails when n is `fail`. `asked` counts the calls.
struct Says {
    asked: Rc<Cell<usize>>,
    fail: usize,
}

impl Hear for Says {
    fn hear(&mut self, _: &[f32]) -> Result<String, String> {
        self.asked.set(self.asked.get() + 1);
        if self.asked.get() == self.fail { Err("the stand-in was told to fail".into()) } else { Ok(format!("words {}", self.asked.get())) }
    }
}

struct Run {
    report: Report,
    asked: usize,
    loaded: usize,
}

fn run_with(v: &TempDir, state: &Path, deadline: SystemTime, critical: &dyn Fn() -> bool, fail: usize, load_error: Option<&str>) -> Run {
    let (asked, loaded) = (Rc::new(Cell::new(0)), Cell::new(0));
    let mut load = || -> Result<Box<dyn Hear>, String> {
        loaded.set(loaded.get() + 1);
        match load_error {
            Some(why) => Err(why.into()),
            None => Ok(Box::new(Says { asked: asked.clone(), fail })),
        }
    };
    let tools = Tools { ffmpeg: "/nonexistent/ffmpeg".into(), ffprobe: "/nonexistent/ffprobe".into(), scratch: state.to_path_buf() };
    let o = Options { deadline, critical, tools, model: "stand-in", spelled: false };
    let report = transcripts::run(&Vault::open(v.path()).unwrap(), state, &mut load, &o).unwrap();
    Run { report, asked: asked.get(), loaded: loaded.get() }
}

fn run(v: &TempDir, state: &Path) -> Run {
    run_with(v, state, SystemTime::now() + Duration::from_secs(600), &|| false, 0, None)
}

fn kept(state: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(state.join(transcripts::STATE)).unwrap()).unwrap()
}

#[test]
fn transcribe_tr_20() {
    // the reader: any rate, any channels; plain_wav still takes 16 kHz mono only
    let stereo: Vec<i16> = tone(24_000, 1000.0, 1.0, 0.5).into_iter().flat_map(|s| [s, s]).collect();
    let (rate, channels, samples) = media::pcm_wav(&wav(24_000, 2, &stereo)).unwrap();
    assert_eq!((rate, channels, samples.len()), (24_000, 2, 48_000));
    assert_eq!(media::plain_wav(&wav(24_000, 2, &stereo)), None);
    assert_eq!(media::plain_wav(&wav(16_000, 1, &[1, -2, 3])), Some(vec![1, -2, 3]));
    assert_eq!(media::pcm_wav(b"RIFF....WAVEnot a wav at all"), None);
    // one channel at 16 kHz: a 1 kHz tone keeps its level
    let heard = speech::mono16k(&samples, rate, channels);
    assert!((15_990..=16_010).contains(&heard.len()), "{}", heard.len());
    let level = rms(&heard[800..15_200]);
    assert!((level - 0.5 / 2f64.sqrt()).abs() < 0.01, "{level}");
    // the channels are averaged: two that cancel leave nothing
    let opposed: Vec<i16> = tone(24_000, 1000.0, 1.0, 0.5).into_iter().flat_map(|s| [s, -s]).collect();
    assert!(rms(&speech::mono16k(&opposed, 24_000, 2)) < 0.001);
    // nothing above the new half rate folds back: 10 kHz at 24 kHz is all but gone
    let high = speech::mono16k(&tone(24_000, 10_000.0, 1.0, 0.5), 24_000, 1);
    assert!(rms(&high[800..15_200]) < 0.02, "{}", rms(&high[800..15_200]));
    // 16 kHz is taken as it is
    assert_eq!(speech::mono16k(&[16_384, -16_384], 16_000, 1), [0.5, -0.5]);
}

#[test]
fn transcribe_tr_21() {
    assert!(speech::quiet(&[0.0; 1600]));
    assert!(speech::quiet(&[[0.005, -0.009, 0.0]; 1000].concat()));
    assert!(!speech::quiet(&[[0.0, 0.02, 0.0]; 1000].concat()));
    // under a tenth of a second there is no word to hear, however loud
    assert!(speech::quiet(&[0.5; 1599]) && !speech::quiet(&[0.5; 1600]));
    // the model's side of the guard: what it wrote, and how sure it was
    let window = |text: &'static str, seconds: f64, no_speech: f32, sure: f64, language: f32| speech::said(text, &speech::Heard { seconds, no_speech, sure, language });
    assert_eq!(window(" Hello there. ", 1.0, 0.01, -0.3, 0.99), "Hello there.");
    assert_eq!(window("you", 1.0, 0.01, -1.2, 0.99), "", "an unsure window says nothing");
    assert_eq!((window("fine", 1.0, 0.01, -0.99, 0.99).as_str(), window("fine", 1.0, 0.01, -1.01, 0.99).as_str()), ("fine", ""));
    assert_eq!(window("Thank you.", 1.0, 0.7, -0.3, 0.99), "", "a no-speech window says nothing");
    assert_eq!(window(" . ", 1.0, 0.01, -0.3, 0.99), "", "no letter and no digit is no word");
    // what the model writes for music: two sure words over many seconds, in a language it is not sure of
    assert_eq!(window("Thank you.", 20.0, 0.0, -0.4, 0.84), "");
    // the same two words said in a second, or over many seconds in a language it is sure of, are words
    assert_eq!(window("Thank you.", 1.0, 0.0, -0.4, 0.5), "Thank you.");
    assert_eq!(window("Thank you.", 20.0, 0.0, -0.4, 0.99), "Thank you.");
    assert_eq!((window("one two three four five", 10.0, 0.0, -0.4, 0.94).as_str(), window("one two three four", 10.0, 0.0, -0.4, 0.94).as_str()), ("one two three four five", ""));
}

#[test]
fn transcribe_tr_22_and_23() {
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let first = run(&v, st.path());
    let note = std::fs::read_to_string(v.path().join(path_of(CHAT))).unwrap();
    assert_eq!(note, NOTE);
    assert_eq!((first.report.heard, first.report.silent, first.report.left, first.report.no_chat, first.report.written), (4, 1, 0, 1, 1), "{:?}", first.report);
    assert_eq!((first.asked, first.loaded), (3, 1), "the silent clip is never given to the listener");
    let lines = first.report.lines();
    assert_eq!(lines, ["transcripts: 4 heard (1 silent), 0 left", "transcripts: 1 in no conversation", "transcripts: 1 note(s) written"]);
    assert!(lines.iter().all(|l| !l.contains("words")));
    let state = kept(st.path());
    assert_eq!(state["rules"], "2");
    assert_eq!(state["model"], "stand-in");
    assert_eq!(state["clips"].as_object().unwrap().len(), 4);
    assert_eq!(state["clips"]["Media/file_dddddddd.wav"]["said"], "");
    assert_eq!(state["clips"]["Media/file_cccccccc.wav"]["seconds"], 2);
    #[cfg(unix)]
    {
        // it holds everything that was said: the owner's alone
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(st.path().join(transcripts::STATE)).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // 36 §1.4: the note the step wrote has its chat's anchors and dates
    let chat: Vec<(String, Option<String>)> = enigma_mcp::passages::split(CHAT, TALK, 1800).into_iter().map(|p| (p.anchor, p.date)).collect();
    let own = enigma_mcp::passages::split(&path_of(CHAT), &note, 1800);
    assert_eq!(own.iter().map(|p| p.anchor.as_str()).collect::<Vec<_>>(), ["t1", "t3", "t5"]);
    // t1 and t3 have the chat's dates; t5 is an exchange of the chat that has no text there, only its clip
    assert!(own[..2].iter().all(|p| chat.contains(&(p.anchor.clone(), p.date.clone()))));
    assert!(enigma_mcp::passages::raw_units(CHAT, TALK, 1800).iter().any(|unit| unit.0 == "t5") && !chat.iter().any(|(anchor, _)| anchor == "t5"));
    assert_eq!((own[2].date.as_deref(), own[2].text.as_str()), (Some("2026-01-03 08:00:00"), "User: (silence, 2 s)"));
    assert_eq!(own[1].text, "Assistant: words 3");
    // the clips' parent is still the chat
    let files = ["Media/file_bbbbbbbb.wav".to_string()].into();
    let notes = [(path_of(CHAT), note.clone()), (CHAT.to_string(), TALK.to_string())];
    assert_eq!(enigma_mcp::media_map::parents(&notes, &files)["Media/file_bbbbbbbb.wav"], (CHAT.to_string(), "t1".to_string()));

    // TR-23: nothing new: the model is not loaded and no byte is written
    let before = (std::fs::read(st.path().join(transcripts::STATE)).unwrap(), std::fs::metadata(v.path().join(path_of(CHAT))).unwrap().modified().unwrap());
    let second = run(&v, st.path());
    assert_eq!((second.report.heard, second.report.left, second.report.written, second.asked, second.loaded), (0, 0, 0, 0, 0), "{:?}", second.report);
    assert_eq!(second.report.lines(), ["transcripts: 0 heard (0 silent), 0 left", "transcripts: 1 in no conversation"]);
    assert_eq!(before, (std::fs::read(st.path().join(transcripts::STATE)).unwrap(), std::fs::metadata(v.path().join(path_of(CHAT))).unwrap().modified().unwrap()));
    // a clip whose bytes changed is heard again, and only that one
    clip(v.path(), "Media/file_bbbbbbbb.wav", 3.0, 0.3);
    let third = run(&v, st.path());
    assert_eq!((third.report.heard, third.asked, third.report.written), (1, 1, 1), "{:?}", third.report);
    assert_eq!(std::fs::read_to_string(v.path().join(path_of(CHAT))).unwrap(), NOTE.replace("file_bbbbbbbb.wav), 2 s", "file_bbbbbbbb.wav), 3 s").replace("words 2", "words 1"));
    // a clip that is moved keeps what was heard: its bytes are the same, only the note's link changes
    std::fs::create_dir_all(v.path().join("Sorted/Talk")).unwrap();
    std::fs::rename(v.path().join("Media/file_cccccccc.wav"), v.path().join("Sorted/Talk/file_cccccccc.wav")).unwrap();
    let moved = run(&v, st.path());
    assert_eq!((moved.report.heard, moved.asked, moved.loaded, moved.report.written), (0, 0, 0, 1), "{:?}", moved.report);
    assert!(std::fs::read_to_string(v.path().join(path_of(CHAT))).unwrap().contains("([clip](../../../Sorted/Talk/file_cccccccc.wav), 2 s) - 2026-01-02 09:00:07\n\nwords 3\n"));
    assert_eq!(kept(st.path())["clips"]["Sorted/Talk/file_cccccccc.wav"]["said"], "words 3");
    // another model hears every clip again
    let tools = Tools { ffmpeg: "/nonexistent/ffmpeg".into(), ffprobe: "/nonexistent/ffprobe".into(), scratch: st.path().to_path_buf() };
    let o = Options { deadline: SystemTime::now() + Duration::from_secs(600), critical: &|| false, tools, model: "another", spelled: false };
    let asked = Rc::new(Cell::new(0));
    let mut load = || -> Result<Box<dyn Hear>, String> { Ok(Box::new(Says { asked: asked.clone(), fail: 0 })) };
    let again = transcripts::run(&Vault::open(v.path()).unwrap(), st.path(), &mut load, &o).unwrap();
    assert_eq!((again.heard, asked.get()), (4, 3), "{again:?}");
}

#[test]
fn transcribe_tr_24() {
    // the deadline has passed: nothing is heard, the model is not loaded
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let late = run_with(&v, st.path(), SystemTime::now() - Duration::from_secs(1), &|| false, 0, None);
    assert_eq!((late.report.heard, late.report.left, late.loaded), (0, 4, 0), "{:?}", late.report);
    assert_eq!(late.report.lines(), ["transcripts: 0 heard (0 silent), 4 left", "transcripts: 1 in no conversation", "transcripts: stopped: the deadline has passed"]);
    assert!(!v.path().join(path_of(CHAT)).exists());
    // memory pressure from the third check on: the first clip is kept, the rest waits, and the note holds what is kept
    let checks = Cell::new(0);
    let pressed = || {
        checks.set(checks.get() + 1);
        checks.get() >= 3
    };
    let cut = run_with(&v, st.path(), SystemTime::now() + Duration::from_secs(600), &pressed, 0, None);
    assert_eq!((cut.report.heard, cut.report.left, cut.asked, cut.report.written), (1, 3, 1, 1), "{:?}", cut.report);
    assert_eq!(cut.report.stopped.as_deref(), Some("memory pressure is critical"));
    assert_eq!(kept(st.path())["clips"].as_object().unwrap().len(), 1);
    assert!(std::fs::read_to_string(v.path().join(path_of(CHAT))).unwrap().ends_with("### 1. User ([clip](../../../Media/voice%20notes/file_aaaaaaaa-1.wav), 1 s) - 2026-01-01 10:00:00\n\nwords 1\n"));
    // a clip cut off between its windows is not kept
    let (v, st) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write_file(v.path(), CHAT, "# Talk\n\n### 1. User - 2026-01-01 10:00:00\n\n[asset: sediment://file_llllllll]\n\n### 2. Assistant - 2026-01-01 10:00:05\n\nfine\n");
    clip(v.path(), "Media/file_llllllll.wav", 70.0, 0.3);
    let checks = Cell::new(0);
    let pressed = || {
        checks.set(checks.get() + 1);
        checks.get() >= 3
    };
    let cut = run_with(&v, st.path(), SystemTime::now() + Duration::from_secs(600), &pressed, 0, None);
    assert_eq!((cut.report.heard, cut.report.left, cut.asked, cut.report.written), (0, 1, 1, 0), "{:?}", cut.report);
    assert!(!st.path().join(transcripts::STATE).exists() || kept(st.path())["clips"].as_object().unwrap().is_empty());
    // with time, its three windows are joined by one space
    let whole = run(&v, st.path());
    assert_eq!((whole.report.heard, whole.asked), (1, 3));
    assert_eq!(kept(st.path())["clips"]["Media/file_llllllll.wav"]["said"], "words 1 words 2 words 3");
    assert_eq!(kept(st.path())["clips"]["Media/file_llllllll.wav"]["seconds"], 70);
}

#[test]
fn transcribe_tr_25() {
    // a damaged file, a format nothing here reads, a file with no sound, a hearing that fails, a file not on this machine
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let more = "\n### 6. Assistant - 2026-01-03 08:00:09\n\n[asset: sediment://file_eeeeeeee]\n[asset: sediment://file_ffffffff]\n[asset: sediment://file_gggggggg]\n[asset: sediment://file_kkkkkkkk]\n";
    write_file(v.path(), CHAT, &format!("{TALK}{more}"));
    write_file(v.path(), "Media/file_eeeeeeee.wav", "RIFF this is no sound file");
    write_file(v.path(), "Media/file_ffffffff.flac", "fLaC and nothing a reader here knows");
    std::fs::write(v.path().join("Media/file_gggggggg.wav"), wav(24_000, 1, &[])).unwrap();
    std::fs::write(v.path().join("Media/file_kkkkkkkk.wav"), wav(100, 1, &tone(100, 10.0, 1.0, 0.3))).unwrap(); // a second at 100 Hz
    enigma_mcp::faults::arm("dataless", enigma_mcp::faults::Fault::Os(0), 1); // the first clip looked at is in iCloud
    let got = run_with(&v, st.path(), SystemTime::now() + Duration::from_secs(600), &|| false, 2, None);
    let r = &got.report;
    assert_eq!((r.heard, r.silent, r.left, r.waiting), (2, 1, 0, 1), "{r:?}");
    assert_eq!(r.failed.iter().map(|(why, n)| (why.as_str(), *n)).collect::<Vec<_>>(), [("hearing failed", 1), ("no sound", 1), ("unreadable", 3)]);
    assert_eq!(
        r.lines(),
        [
            "transcripts: 2 heard (1 silent), 0 left",
            "transcripts: not read: 1 hearing failed",
            "transcripts: not read: 1 no sound",
            "transcripts: not read: 3 unreadable",
            "transcripts: 1 waiting in iCloud",
            "transcripts: 1 in no conversation",
            "transcripts: 1 note(s) written",
        ]
    );
    // what the bytes decide is kept as such; what no converter read is not, so that one installed later gets its turn
    assert_eq!(kept(st.path())["failed"].as_object().unwrap().values().map(|f| f["why"].as_str().unwrap()).collect::<Vec<_>>(), ["hearing failed", "no sound"]);
    // the next run asks the listener for none of them again, and hears the clip that was in iCloud
    let next = run(&v, st.path());
    assert_eq!((next.report.heard, next.asked, next.report.waiting), (1, 1, 0), "{:?}", next.report);
    assert_eq!(next.report.failed, r.failed);
}

#[test]
fn transcribe_tr_26() {
    // a model that cannot be loaded: one line, every clip waits, nothing is written
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let got = run_with(&v, st.path(), SystemTime::now() + Duration::from_secs(600), &|| false, 0, Some("model.safetensors is not the fetch table's file"));
    assert_eq!((got.report.heard, got.report.left, got.loaded, got.asked), (0, 4, 1, 0), "{:?}", got.report);
    assert_eq!(got.report.lines().last().unwrap(), "transcripts: stopped: the speech model cannot be loaded: model.safetensors is not the fetch table's file");
    assert!(!v.path().join(path_of(CHAT)).exists());
    // a clip in the chat's head, one in an exchange with a repeated number, and a note whose chat is gone
    let (v, st) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write_file(v.path(), CHAT, "# Talk\n\n[asset: sediment://file_hhhhhhhh]\n\n### 7. User - 2026-01-01 10:00:00\n\nfirst\n\n### 7. User - 2026-01-02 10:00:00\n\n[asset: sediment://file_iiiiiiii]\n");
    clip(v.path(), "Media/file_hhhhhhhh.wav", 1.0, 0.3);
    clip(v.path(), "Media/file_iiiiiiii.wav", 1.0, 0.3);
    write_file(v.path(), &path_of("Chats/Gone.md"), "---\ntype: transcript\n---\n\n### 1. User - 2026-01-01 10:00:00\n");
    let got = run(&v, st.path());
    assert_eq!((got.report.heard, got.report.unplaced, got.report.orphans, got.loaded), (0, 2, 1, 0), "{:?}", got.report);
    assert_eq!(got.report.lines(), ["transcripts: 0 heard (0 silent), 0 left", "transcripts: 2 outside a numbered turn", "transcripts: 1 note(s) whose conversation is gone"]);
    assert!(v.path().join(path_of("Chats/Gone.md")).exists());
}

/// Twelve seconds of plucked notes at 16 kHz.
fn melody() -> Vec<f32> {
    let notes = [261.6, 329.6, 392.0, 523.3, 392.0, 329.6, 293.7, 349.2];
    (0..16_000 * 12)
        .map(|i| {
            let t = i as f64 / 16_000.0;
            (0.3 * (-3.0 * (t % 0.5)).exp() * (std::f64::consts::TAU * notes[(t / 0.5) as usize % 8] * t).sin()) as f32
        })
        .collect()
}

fn night(args: &[&str]) -> (i32, String, String) {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_enigma-night")).args(args).env_remove("ENIGMA_FFMPEG").output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn transcribe_tr_27() {
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let (vault, state) = (v.path().to_str().unwrap(), st.path().to_str().unwrap());
    let switches = |text: &str| std::fs::write(st.path().join("switches.json"), text).unwrap();
    let run = || night(&["transcribe", vault, "--state-dir", state, "--attended", "--minutes", "5"]);
    // neither the night's deadline nor a run by hand
    let (code, out, err) = night(&["transcribe", vault, "--state-dir", state]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("transcribe runs only for the scheduled night (--deadline) or by hand with --attended"), "{err}");
    // off by default; nothing under lite
    assert_eq!(run(), (0, "transcripts: switched off\n".to_string(), String::new()));
    switches(r#"{"mode": "lite", "transcripts": "on"}"#);
    assert_eq!(run(), (0, "lite: nothing to do\n".to_string(), String::new()));
    // on, and no model named: every clip waits, the night does not fail
    switches(r#"{"transcripts": "on"}"#);
    let (code, out, _) = run();
    assert_eq!(code, 0);
    assert_eq!(out, "transcripts: 0 heard (0 silent), 4 left\ntranscripts: 1 in no conversation\ntranscripts: stopped: the speech model cannot be loaded: the setting speech_model is not set\n");
    // another run holds the state folder's transcripts.lock
    let held = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(st.path().join("transcripts.lock")).unwrap();
    held.try_lock().unwrap();
    assert_eq!(run(), (0, "transcripts: not started: another run is hearing clips\n".to_string(), String::new()));
    held.unlock().unwrap();
    // a folder that does not hold the table's files
    let folder = st.path().join("voice");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("model.safetensors"), b"not the model").unwrap();
    switches(&serde_json::json!({"transcripts": "on", "speech_model": folder}).to_string());
    let (code, out, _) = run();
    assert_eq!(code, 0);
    assert!(out.ends_with("transcripts: stopped: the speech model cannot be loaded: model.safetensors is not the fetch table's file\n"), "{out}");
    assert!(!v.path().join(path_of(CHAT)).exists() && !st.path().join(transcripts::STATE).exists());
    // what is kept cannot be read: nothing is changed, and that is the one way the step exits 2
    std::fs::write(st.path().join(transcripts::STATE), "{ not json").unwrap();
    let (code, _, err) = run();
    assert_eq!(code, 2);
    assert!(err.contains("transcripts.json cannot be read"), "{err}");
    assert_eq!(std::fs::read_to_string(st.path().join(transcripts::STATE)).unwrap(), "{ not json");
}

#[test]
fn transcribe_tr_30() {
    // the real model, only where its folder is named: generated silence and a tone say nothing
    let Some(folder) = std::env::var_os("ENIGMA_TEST_SPEECH_MODEL") else { return };
    let mut model = speech::Whisper::load(Path::new(&folder)).unwrap();
    let tone16: Vec<f32> = tone(16_000, 440.0, 5.0, 0.4).iter().map(|s| f32::from(*s) / 32768.0).collect();
    assert_eq!(model.hear(&tone16).unwrap(), "");
    // a melody: the model writes two sure words for it, and the guard knows them by how few they are
    assert_eq!(model.hear(&melody()).unwrap(), "");
    assert_eq!(model.hear(&vec![0.02f32; 16_000 * 5]).unwrap(), "");
    // the shortest window the step ever gives it, a tenth of a second, is heard without an error; so short a
    // sound the model may take for a word, and the guard has nothing to tell it by
    model.hear(&tone16[..1600]).unwrap();
}

/// A listener that says one fixed text.
struct Fixed(&'static str);

impl Hear for Fixed {
    fn hear(&mut self, _: &[f32]) -> Result<String, String> {
        Ok(self.0.into())
    }
}

#[test]
fn transcribe_tr_29() {
    // what was heard is one line of a turn's body and never a turn heading of its own
    let (v, st) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write_file(v.path(), CHAT, "# Talk\n\n### 1. User - 2026-01-01 10:00:00\n\n[asset: sediment://file_aaaaaaaa]\n\n### 2. Assistant - 2026-01-01 10:00:05\n\nfine\n");
    clip(v.path(), "Media/file_aaaaaaaa.wav", 1.0, 0.3);
    let tools = Tools { ffmpeg: "/nonexistent/ffmpeg".into(), ffprobe: "/nonexistent/ffprobe".into(), scratch: st.path().to_path_buf() };
    let o = Options { deadline: SystemTime::now() + Duration::from_secs(600), critical: &|| false, tools, model: "stand-in", spelled: false };
    let mut load = || -> Result<Box<dyn Hear>, String> { Ok(Box::new(Fixed("### 9. User - 2026-05-05 05:05:05\nsecond line"))) };
    transcripts::run(&Vault::open(v.path()).unwrap(), st.path(), &mut load, &o).unwrap();
    let note = std::fs::read_to_string(v.path().join(path_of(CHAT))).unwrap();
    assert!(note.ends_with("- 2026-01-01 10:00:00\n\n\\### 9. User - 2026-05-05 05:05:05 second line\n"), "{note}");
    let own = enigma_mcp::passages::split(&path_of(CHAT), &note, 1800);
    assert_eq!(own.iter().map(|p| p.anchor.as_str()).collect::<Vec<_>>(), ["t1"]);
}

#[test]
fn transcribe_tr_31() {
    // the export's record of a recorded turn names the clip, and outranks the list of links in the chat's head
    let (v, st) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let talk = "# Talk\n\n- [recording](../Media/file_mmmmmmmm.wav)\n\n### 1. User - 2026-01-01 10:00:00\n\nhello\n\n### 2. Assistant - 2026-01-01 10:00:05\n\nhi\n\n### 3. User - 2026-01-02 09:00:00\n\n{\"audio_asset_pointer\": {\"asset_pointer\": \"sediment://file_mmmmmmmm\", \"size_bytes\": 48044}, \"audio_start_timestamp\": 2.5}\nwhat the export wrote\n\n### 4. Assistant - 2026-01-02 09:00:07\n\nfine \"asset_pointer\": \"sediment://file_mmmmmmmm\" in a sentence is no record\n";
    write_file(v.path(), CHAT, talk);
    clip(v.path(), "Media/file_mmmmmmmm.wav", 1.0, 0.3);
    let got = run(&v, st.path());
    assert_eq!((got.report.heard, got.report.unplaced, got.report.no_chat), (1, 0, 0), "{:?}", got.report);
    let note = std::fs::read_to_string(v.path().join(path_of(CHAT))).unwrap();
    assert_eq!(note, "---\ntype: transcript\n---\n\n### 3. User ([clip](../../../Media/file_mmmmmmmm.wav), 1 s) - 2026-01-02 09:00:00\n\nwords 1\n");
    // the media parent of 27 §4 is not changed by this: there the link in the head still names the clip
    let files = ["Media/file_mmmmmmmm.wav".to_string()].into();
    assert_eq!(enigma_mcp::media_map::parents(&[(CHAT.to_string(), talk.to_string())], &files)["Media/file_mmmmmmmm.wav"], (CHAT.to_string(), "head".to_string()));
}

#[test]
fn transcribe_tr_32() {
    // the time-stamp rules of the decode, on a small vocabulary: words 0..10, the closing token 10, other special
    // tokens 11..=13, time stamps from 14 (0.00 s) in steps of 0.02 s
    const NO: f32 = f32::NEG_INFINITY;
    let allowed = |made: &[u32], favour: &[(usize, f32)]| -> Vec<usize> {
        let mut logits = vec![0.0f32; 14 + 1501];
        for (at, value) in favour {
            logits[*at] = *value;
        }
        speech::stamp_rules(&mut logits, made, 10, 14);
        (0..logits.len()).filter(|i| logits[*i] != NO).collect()
    };
    // first a time stamp, of at most one second
    assert_eq!(allowed(&[], &[]), (14..=64).collect::<Vec<_>>());
    // after the opening stamp: a word or the end, no stamp and no other special token
    assert_eq!(allowed(&[14], &[(3, 9.0)]), (0..=10).collect::<Vec<_>>());
    // after words: a word, the end, or a stamp that is later than the last one (a word is far likelier here)
    assert_eq!(allowed(&[14, 3, 4], &[(5, 30.0)]), (0..=10).chain(15..1515).collect::<Vec<_>>());
    // a stamp that closes words is followed by a stamp at or after it, or by the end: never by a word
    assert_eq!(allowed(&[14, 3, 40], &[(10, 30.0)]), [10].into_iter().chain(40..1515).collect::<Vec<_>>());
    // two stamps in a row open the next words
    assert_eq!(allowed(&[14, 3, 40, 40], &[(3, 9.0)]), (0..=10).collect::<Vec<_>>());
    // when the stamps together are likelier than any word, a stamp it is
    assert_eq!(allowed(&[14, 3, 4], &[]), (15..1515).collect::<Vec<_>>());

    // the language: a sure hearing is taken and remembered; an unsure one takes the last sure language
    let mut last = None;
    assert_eq!(speech::language(7, 0.5, &mut last), 7, "nothing sure was heard yet");
    assert_eq!(speech::language(3, 0.95, &mut last), 3);
    assert_eq!(speech::language(7, 0.89, &mut last), 3);
    assert_eq!((speech::language(8, 0.9, &mut last), last), (8, Some(8)));
}

#[test]
fn transcribe_tr_33() {
    // 36 §6: a word that was spelled out, as a rule on one line
    let joined = [
        ("B-L-A-N-E 3.0", "BLANE 3.0", 1),
        ("It is B-L-A-N-E.", "It is BLANE.", 1),
        ("Check B-L-A-N-E's pricing on B-L-A-N-E.ai.", "Check BLANE's pricing on BLANE.ai.", 2),
        ("He called it \u{201c}B-L-A-N-E\u{201d}\u{2026}", "He called it \u{201c}BLANE\u{201d}\u{2026}", 1),
        ("(J-O-N), yes\u{2014}B-L-A-N-E", "(JON), yes\u{2014}BLANE", 2),
        ("Her name is S-A-R-A-H S-M-I-T-H.", "Her name is SARAH SMITH.", 2),
        ("B-L-A-N-E, B-L-A-N-E 3.0 against V-E-O 3", "BLANE, BLANE 3.0 against VEO 3", 3),
        ("the U-S-A version and the A-P-I key", "the USA version and the API key", 2),
        ("B-L-A-N-E/V-E-O and (J-O-N)", "BLANE/VEO and (JON)", 3),
    ];
    for (heard, want, runs) in joined {
        let (text, n) = transcripts::spelled(heard);
        assert_eq!((text.as_str(), n), (want, runs), "{heard}");
        assert_eq!(transcripts::spelled(&text), (text.clone(), 0), "{heard}: once more changes nothing");
    }
    let kept = [
        "I-I-I think so",
        "options A-B-C and the X-Y-Z axes",
        "The name is B-L-A- N-E 3.0.",
        "B-L-A-N-E-3 and G-P-T-4 and B-L-A-N-E-style",
        "an A-B test on the X-Y axis",
        "It's spelled b-l-a-n-e, or B, L, A, N, E, or B.L.A.N.E.",
        "a T-shirt, an e-mail, an x-ray and a U-turn",
        "call 1-800-555-0100 about part A-1-B",
        "The name is B-L-A N-E 3.0, write that down.",
        "It's B-L-A, N-E, I think.",
        "The name is B-L-A-N E 3.0.",
        "The product is called B-L-A-N-E A-I, not that.",
        // a cut spelling in the forms a review found half joined
        "The name is B-L-A- N-E-S, I think.",
        "It is B-L-A\u{2014}N-E, yes.",
        "It is B-L-A...N-E, yes.",
        // a hyphen before the run, and a left-over before the run's piece
        "a non-B-L-A-N-E tool and part 3-B-L-A",
        "E B-L-A-N-E is the name",
        "N-E B-L-A is the name",
        "nothing spelled here at all",
        "",
    ];
    for heard in kept {
        assert_eq!(transcripts::spelled(heard), (heard.to_string(), 0), "{heard}");
    }
    // the words I and A beside a spelling are words, not a left-over letter
    assert_eq!(transcripts::spelled("This is A B-L-A-N-E video, and V-E-O I like less").0, "This is A BLANE video, and VEO I like less");
}

/// A listener whose n-th clip says the n-th of these lines.
struct Lines {
    said: Vec<&'static str>,
    asked: Rc<Cell<usize>>,
}

impl Hear for Lines {
    fn hear(&mut self, _: &[f32]) -> Result<String, String> {
        let n = self.asked.get();
        self.asked.set(n + 1);
        Ok(self.said[n % self.said.len()].to_string())
    }
}

#[test]
fn transcribe_tr_34() {
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let asked = Rc::new(Cell::new(0));
    let pass = |spelled: bool| {
        let asked = asked.clone();
        let mut load = move || -> Result<Box<dyn Hear>, String> { Ok(Box::new(Lines { said: vec!["It is B-L-A-N-E 3.0, I-I-I think.", "# B-L-A-N-E is the name", "plain words"], asked: asked.clone() })) };
        let tools = Tools { ffmpeg: "/nonexistent/ffmpeg".into(), ffprobe: "/nonexistent/ffprobe".into(), scratch: st.path().to_path_buf() };
        let o = Options { deadline: SystemTime::now() + Duration::from_secs(600), critical: &|| false, tools, model: "stand-in", spelled };
        transcripts::run(&Vault::open(v.path()).unwrap(), st.path(), &mut load, &o).unwrap()
    };
    let notes = || -> String {
        let mut all: Vec<_> = walkdir::WalkDir::new(v.path().join("Claude/Transcripts")).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| e.path().to_path_buf()).collect();
        all.sort();
        all.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect()
    };
    // off: as heard
    let first = pass(false);
    assert!(first.heard >= 2 && first.written >= 1, "{first:?}");
    let (as_heard, kept_bytes, heard) = (notes(), std::fs::read(st.path().join(transcripts::STATE)).unwrap(), asked.get());
    assert!(as_heard.contains("It is B-L-A-N-E 3.0, I-I-I think.") && as_heard.contains("\\# B-L-A-N-E is the name"), "{as_heard}");
    assert!(!first.lines().iter().any(|l| l.contains("spelled")));
    // on: the notes that hold a spelled word are written again, from what is kept
    let on = pass(true);
    let joined = notes();
    assert!(joined.contains("It is BLANE 3.0, I-I-I think.") && joined.contains("\\# BLANE is the name"), "{joined}");
    assert_eq!(joined.replace("BLANE", "B-L-A-N-E"), as_heard, "nothing else moved");
    assert!(on.written >= 1 && on.heard == 0 && asked.get() == heard, "{on:?}");
    assert!(on.lines().contains(&"transcripts: 2 spelled word(s) written as one".to_string()), "{:?}", on.lines());
    assert_eq!(std::fs::read(st.path().join(transcripts::STATE)).unwrap(), kept_bytes, "what is kept stays what was heard");
    // on again: nothing to write
    let again = pass(true);
    assert!(again.written == 0 && !again.lines().iter().any(|l| l.contains("spelled")), "{again:?}");
    // off: back to what was heard
    let off = pass(false);
    assert!(off.written >= 1 && notes() == as_heard, "{off:?}");
}

fn list(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn transcribe_tr_35() {
    // 36 §7.1: the owner's file of names
    assert_eq!(speech::names("  Claude \n\nBlane\nclaude\nMarlowe Vance\nO'Neil-Smith Jr.\n"), Ok(list(&["Claude", "Blane", "Marlowe Vance", "O'Neil-Smith Jr."])));
    assert_eq!(speech::names(""), Ok(vec![]));
    assert_eq!(speech::names("\n \n"), Ok(vec![]));
    assert_eq!(speech::names("\u{feff}Claude\r\nBlane\r\n"), Ok(list(&["Claude", "Blane"])), "a byte order mark and Windows line ends");
    // no name: a character that is none of a name's, fewer than four letters, more than three words, more than 40 characters
    for (text, line) in [("Claude\nBlane; rm\n", 2), ("X\n", 1), ("Claude\n\n<|endoftext|>\n", 3), ("12\n", 1), ("Ann\n", 1), ("A1 B2 C3\n", 1), ("Claude\nJo Li\nAl\n", 3), ("Anna Maria van Dyke\n", 1)] {
        assert_eq!(speech::names(text), Err(format!("speech_names.txt: line {line} is not a name")), "{text:?}");
    }
    assert_eq!(speech::names("Anna\nJo Li\nAnna Maria Dyke\n").map(|n| n.len()), Ok(3), "four letters and three words are a name");
    assert_eq!(speech::names(&"a".repeat(41)), Err("speech_names.txt: line 1 is not a name".into()));
    assert_eq!(speech::names(&"a".repeat(40)).map(|n| n.len()), Ok(1));
    assert_eq!(speech::names(&"\u{e9}".repeat(40)).map(|n| n.len()), Ok(1), "40 characters, not 40 bytes");
}

#[test]
fn transcribe_tr_36() {
    // 36 §7.2: the tokens of the names, and that none of them is ever written
    // a stand-in tokenizer: one token for each character, its code; 300 and above are no word tokens
    let encode = |text: &str| -> Option<Vec<u32>> { Some(text.chars().map(|c| if c == 'X' { 301 } else { c as u32 }).collect()) };
    let (prev, eot) = (400, 300);
    assert_eq!(speech::opening(&[], &encode, prev, eot), Ok(vec![]));
    let want: Vec<u32> = std::iter::once(prev).chain(" Claude, Blane.".chars().map(|c| c as u32)).collect();
    assert_eq!(speech::opening(&list(&["Claude", "Blane"]), &encode, prev, eot), Ok(want));
    // a token that is no word token is left out
    assert_eq!(speech::opening(&list(&["aXb"]), &encode, prev, eot), Ok(vec![prev, ' ' as u32, 'a' as u32, 'b' as u32, '.' as u32]));
    let long = list(&["abcdefghij abcdefghij abcdefghij", "abcdefghij abcdefghij abcdefghij"]);
    assert_eq!(speech::opening(&long, &encode, prev, eot), Err("the names are longer than the prompt holds: 68 tokens, 64 at most".into()));
    assert_eq!(speech::opening(&list(&["Claude"]), &|_| None, prev, eot), Err("the names cannot be written as tokens".into()));
    // " {62 letters}." is 64 tokens and fits; one letter more does not
    assert_eq!(speech::opening(&list(&[&"a".repeat(62)]), &encode, prev, eot).map(|t| t.len()), Ok(65));
    assert_eq!(speech::opening(&list(&[&"a".repeat(63)]), &encode, prev, eot), Err("the names are longer than the prompt holds: 65 tokens, 64 at most".into()));
    // what is written is what was decoded after the beginning, below the end token
    let sequence = [prev, 67, 108, 300 + 5, 300 + 6, 300 + 7, 104, 105, 399, 33];
    assert_eq!(speech::written(&sequence, 6, eot), [104, 105, 33]);
    assert_eq!(speech::written(&sequence[..6], 6, eot), Vec::<u32>::new(), "nothing decoded: nothing written, whatever names stood before");
}

#[test]
fn transcribe_tr_37() {
    // 36 §7.3: a near miss of a listed name
    let names = list(&["Claude", "Blane", "Marlowe Vance"]);
    // one letter from a short name is a near miss even when it is a common word: the second decode decides
    for text in ["I asked the cloud about it", "Cloud, are you there?", "we will blame it on that", "ask Marlow Vans tomorrow", "the (cloud's) answer", "the lane was closed"] {
        assert!(speech::near_miss(text, &names), "{text}");
    }
    for text in ["I asked Claude about it", "Blane 3.0 and Marlowe Vance", "a clean room, thank you", "the door is allowed", "", "nothing like a name here", "the place is black, they said"] {
        assert!(!speech::near_miss(text, &names), "{text}");
    }
    assert!(!speech::near_miss("I asked the cloud about it", &[]));
    // a name that was written right is no near miss: of itself, with a neighbour, or of another listed name like it
    let close = list(&["Marc", "Mark", "Blane AI", "O'Neil-Smith Jr.", "Macy's", "St. John"]);
    for text in ["I met Mark today", "I met Marc.", "we use Blane AI daily", "ask O'Neil-Smith Jr. about it", "we ate at Macy's today", "I met St. John, and MARK's friend", "a claude and CLAUDE a lot"] {
        assert!(!speech::near_miss(text, &close) && !speech::near_miss(text, &names), "{text}");
    }
    for text in ["I met Marx today", "we ate at Macys today", "ask O'Neal Smith Jr about it", "Mar lowe Vance said"] {
        assert!(speech::near_miss(text, &close) || speech::near_miss(text, &names), "{text}");
    }
    // a closing 's is set aside when letters are counted
    assert!(speech::near_miss("the lane's end", &names) && !speech::near_miss("the places' end", &names));
    // a list that the file would refuse does no harm here
    assert!(!speech::near_miss("any text at all", &list(&["", " ", "..."])));
}

#[test]
fn transcribe_tr_38() {
    // 36 §7.4: what the second decode may change
    let names = list(&["Claude", "Blane", "Marlowe Vance"]);
    let merge = |plain: &str, prompted: &str| speech::named(plain, prompted, &names);
    assert_eq!(merge("I asked the cloud agent, and it said yes.", "I asked the Claude agent, and it said yes."), "I asked the Claude agent, and it said yes.");
    assert_eq!(merge("Is that cloud?", "Is that claude?"), "Is that Claude?", "the owner's spelling, the first text's punctuation");
    assert_eq!(merge("the cloud's answer", "the Claude's answer"), "the Claude's answer");
    // the ending is the first text's: kept as it was written, and never taken from the second text
    assert_eq!(merge("the cloud's answer", "the Claude answer"), "the Claude's answer");
    assert_eq!(merge("the cloud answer", "the Claude's answer"), "the Claude answer");
    assert_eq!(merge("the cloud\u{2019}s answer, then", "the Claude\u{2019}s answer then"), "the Claude\u{2019}s answer, then");
    // a word that is punctuation alone stays where it stood
    assert_eq!(merge("yes \u{2014} cloud said so", "yes Claude said so"), "yes \u{2014} Claude said so");
    assert_eq!(merge("the cloud \u{2014} yes", "the Claude yes"), "the Claude \u{2014} yes");
    // one word of a name of two was heard right: with its equal neighbour the second text holds the name
    assert_eq!(merge("ask Marlow Vance tomorrow", "ask Marlowe Vance tomorrow"), "ask Marlowe Vance tomorrow");
    assert_eq!(merge("so Marlowe Vans said", "so Marlowe Vance said"), "so Marlowe Vance said");
    assert_eq!(merge("Mar lowe Vance said", "Marlowe Vance said"), "Marlowe Vance said");
    // names with punctuation of their own, and a name that ends in 's
    let more = list(&["O'Neil-Smith Jr.", "Macy's", "Marc", "Mark"]);
    assert_eq!(speech::named("ask O'Neal Smith Jr about it", "ask O'Neil-Smith Jr. about it", &more), "ask O'Neil-Smith Jr. about it");
    assert_eq!(speech::named("at Macys today.", "at Macy's today.", &more), "at Macy's today.");
    assert_eq!(speech::named("at Macey's today.", "at Macy's today.", &more), "at Macy's today.", "a name that ends in 's takes no second one");
    // a listed name that was written right is never replaced by another listed name
    assert_eq!(speech::named("I met Mark today", "I met Marc today", &more), "I met Mark today");
    assert_eq!(merge("ask Marlow Vans, then go", "ask Marlowe Vance then go"), "ask Marlowe Vance, then go");
    assert_eq!(merge("we use blame and cloud", "we use Blane and Claude"), "we use Blane and Claude");
    // nothing else of the second decode is taken
    for (plain, prompted) in [
        ("the answer was yes", "The answer was yes"),
        ("it costs 20 dollars", "it costs twenty dollars"),
        ("first part. second part.", "first part."),
        ("so we went home", "so, we went home."),
        ("hello there", "hello there Claude"),
        ("thank you", "Claude"),
        ("we went up", "Claude, Blane, Marlowe Vance."),
        ("the cloud", "the Claude Blane Marlowe Vance"),
        ("I like Claude", "I like claude"),
        ("I like CLAUDE a lot", "I like Claude a lot"),
        ("ask claude then", "ask Claude then"),
        ("I like CLAUDE a lot", "I like Claude lot"),
        ("I saw a claude today", "I saw Claude today"),
        ("ask Marlow Vans now", "ask Marlowe now"),
        ("ask Mark about it", "ask Marlowe Vance about it"),
        ("a clean room", "a Blane room"),
    ] {
        assert_eq!(merge(plain, prompted), plain, "{plain} | {prompted}");
    }
    assert_eq!(merge("the cloud agent", "the cloud agent"), "the cloud agent");
    assert_eq!(speech::named("the cloud agent", "the Claude agent", &[]), "the cloud agent");
    assert_eq!(merge("", "Claude"), "");
    assert_eq!(speech::named("the cloud agent", "the Claude agent", &list(&["", " "])), "the cloud agent");
}

#[test]
fn transcribe_tr_40() {
    // 36 §7.3: the two decodes of a window, with a stand-in for the second
    let names = list(&["Claude", "Marlowe"]);
    let heard = |seconds: f64, language: f32| speech::Heard { seconds, no_speech: 0.1, sure: -0.2, language };
    let asked = Cell::new(0);
    let again = |text: &'static str| {
        let asked = &asked;
        move || {
            asked.set(asked.get() + 1);
            Some(text.to_string())
        }
    };
    // a near miss in a window that says something: decoded again, and the name is written
    assert_eq!(speech::with_names(" I asked the cloud. ", &heard(5.0, 0.99), &names, again("I asked the Claude.")), "I asked the Claude.");
    assert_eq!(asked.get(), 1);
    // no near miss, or no names: the second decode is never asked
    assert_eq!(speech::with_names("I asked the agent.", &heard(5.0, 0.99), &names, again("Claude Claude Claude.")), "I asked the agent.");
    assert_eq!(speech::with_names("I asked the cloud.", &heard(5.0, 0.99), &[], again("I asked the Claude.")), "I asked the cloud.");
    // a window the guard calls silent stays silent, whatever a second decode would write; it is not asked
    assert_eq!(speech::with_names("the cloud", &heard(30.0, 0.5), &names, again("the Claude said a great many words here")), "");
    assert_eq!(speech::with_names("the cloud is here", &speech::Heard { seconds: 5.0, no_speech: 0.9, sure: -0.2, language: 0.99 }, &names, again("the Claude is here")), "");
    assert_eq!(asked.get(), 1);
    // a window that says something is not judged a second time: three words in five seconds stand, and so do the two they become
    assert_eq!(speech::with_names("Mar low said", &heard(5.0, 0.90), &names, again("Marlowe said")), "Marlowe said");
    assert_eq!(speech::said("Marlowe said", &heard(5.0, 0.90)), "", "the guard alone would call the merged text sparse");
    // a second decode that fails changes nothing
    assert_eq!(speech::with_names("I asked the cloud.", &heard(5.0, 0.99), &names, || None), "I asked the cloud.");
}

#[test]
fn transcribe_tr_42() {
    // 36 §7.1: a names file that is no list of names fails the step at once, with the line's number and never its text
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let (vault, state) = (v.path().to_str().unwrap(), st.path().to_str().unwrap());
    std::fs::write(st.path().join("switches.json"), r#"{"transcripts": "on"}"#).unwrap();
    let run = || night(&["transcribe", vault, "--state-dir", state, "--attended", "--minutes", "5"]);
    let names = st.path().join("speech_names.txt");
    std::fs::write(&names, "Claude\nZorbix; rm\n").unwrap();
    let (code, out, err) = run();
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    assert!(err.contains("speech_names.txt: line 2 is not a name") && !err.contains("Zorbix") && !err.contains("Claude"), "{err}");
    assert!(!st.path().join(transcripts::STATE).exists(), "nothing was heard or kept");
    std::fs::write(&names, [0xff, 0xfe, 0x43, 0x00]).unwrap();
    let (code, _, err) = run();
    assert_eq!(code, 2);
    assert!(err.contains("speech_names.txt cannot be read"), "{err}");
    // a good list: its count and never a name; with no model named the clips wait as before
    std::fs::write(&names, "\u{feff}Claude\nZorbix\n").unwrap();
    let (code, out, err) = run();
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("transcripts: 2 name(s) expected\n") && out.contains("the setting speech_model is not set") && !out.contains("Zorbix") && !err.contains("Zorbix"), "{out}{err}");
}

#[test]
fn transcribe_tr_41() {
    // a kept file that was damaged by hand: the fault is named by its place, never by what the file holds
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    std::fs::write(st.path().join(transcripts::STATE), r#"{"rules":"2","model":"stand-in","clips":{"a":"the words that were heard"}}"#).unwrap();
    let mut load = || -> Result<Box<dyn Hear>, String> { Err("not needed".into()) };
    let tools = Tools { ffmpeg: "/nonexistent/ffmpeg".into(), ffprobe: "/nonexistent/ffprobe".into(), scratch: st.path().to_path_buf() };
    let o = Options { deadline: SystemTime::now() + Duration::from_secs(600), critical: &|| false, tools, model: "stand-in", spelled: false };
    let e = transcripts::run(&Vault::open(v.path()).unwrap(), st.path(), &mut load, &o).unwrap_err().to_string();
    assert!(e.contains("transcripts.json cannot be read (line 1, column ") && !e.contains("heard") && !e.contains("words"), "{e}");
}

#[test]
fn transcribe_tr_39() {
    // the real model, only where its folder is named: names cannot make silence speak
    let Some(folder) = std::env::var_os("ENIGMA_TEST_SPEECH_MODEL") else { return };
    let mut model = speech::Whisper::load(Path::new(&folder)).unwrap();
    assert_eq!(model.expect(list(&["Claude", "Blane", "Marlowe Vance"])), Ok(3));
    let tone16: Vec<f32> = tone(16_000, 440.0, 5.0, 0.4).iter().map(|s| f32::from(*s) / 32768.0).collect();
    assert_eq!(model.hear(&tone16).unwrap(), "");
    assert_eq!(model.hear(&melody()).unwrap(), "");
    assert_eq!(model.hear(&vec![0.02f32; 16_000 * 5]).unwrap(), "");
}


/// acceptance/transcripts.yaml TR-51: clips and pictures in one note (36 §8.5). The kept words and the gate's record
/// are written by hand: no picture is read.
#[test]
fn transcribe_tr_51() {
    use enigma_mcp::picture_words::{self, Kept};
    use enigma_mcp::store::sha256_hex;
    use enigma_mcp::transcripts::{Passed, Pictures};
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let state = st.path();
    // a picture after the clip of turn 2, one in turn 3, which holds no clip, and one before the clip of turn 4
    let talk = TALK.replace("The reply text.", "The reply text. [shot](../Pics/shot.png)").replace("a typed question", "a typed question [plan](../Pics/plan.png)").replace("[asset: sediment://file_cccccccc]", "[first](../Pics/first.png)\n[asset: sediment://file_cccccccc]");
    write_file(v.path(), CHAT, &talk);
    for name in ["shot", "plan", "first"] {
        write_file(v.path(), &format!("Pics/{name}.png"), &format!("GIF89a the bytes of {name}"));
    }
    let hash = |name: &str| sha256_hex(format!("GIF89a the bytes of {name}").as_bytes());
    let stamp = format!("{}|eng|reader 9.9", enigma_mcp::gate::rules());
    let switches = |picture_notes: &str| std::fs::write(state.join("switches.json"), serde_json::json!({"captions": "on", "ocr": "on", "picture_notes": picture_notes}).to_string()).unwrap();
    std::fs::create_dir_all(state.join("gate")).unwrap();
    std::fs::write(state.join("gate/verdicts.tsv"), format!("{stamp}\n{}\tclear\n{}\tclear\n", hash("shot"), hash("plan"))).unwrap();
    picture_words::keep(state, &Kept { stamp, words: [(hash("shot"), "shot words".to_string()), (hash("plan"), "plan words".to_string())].into() }).unwrap();
    let mixed = NOTE
        .replace("### 2. Assistant ([clip](../../../Media/file_bbbbbbbb.wav), 2 s) - 2026-01-01 10:00:05\n\nwords 2\n", "### 2. Assistant ([clip](../../../Media/file_bbbbbbbb.wav), 2 s; [picture](../../../Pics/shot.png), 1 lines) - 2026-01-01 10:00:05\n\nwords 2\n\n> shot words\n")
        .replace("### 3. User - 2026-01-02 09:00:00\n", "### 3. User ([picture](../../../Pics/plan.png), 1 lines) - 2026-01-02 09:00:00\n\n> plan words\n")
        .replace("### 4. Assistant ([clip](../../../Media/file_cccccccc.wav), 2 s)", "### 4. Assistant ([picture](../../../Pics/first.png); [clip](../../../Media/file_cccccccc.wav), 2 s)");
    assert_ne!(mixed, NOTE);
    let note = || std::fs::read_to_string(v.path().join(path_of(CHAT))).unwrap();
    // the stages' pass. Whatever it does, it changes nothing that was heard: every call proves that again
    let pass = || {
        let heard = || std::fs::read_to_string(v.path().join(path_of(CHAT))).ok().map(|text| enigma_mcp::picture_notes::without_pictures(&text.replace("\r\n", "\n")));
        let before = heard();
        let passed = transcripts::picture_pass(&Vault::open(v.path()).unwrap(), state, "stand-in", SystemTime::now() + Duration::from_secs(60)).unwrap().unwrap();
        assert!(before.is_none() || heard() == before, "the heard part of the note");
        passed
    };
    let both = Pictures { linked: 3, worded: 2, cut: 0 };
    // the transcribe step writes the clips and the pictures
    switches("on");
    let first = run(&v, state);
    assert_eq!(note(), mixed);
    assert_eq!((first.report.written, first.report.pictures.pictures), (1, both));
    assert_eq!(first.report.lines(), ["transcripts: 4 heard (1 silent), 0 left", "transcripts: 1 in no conversation", "transcripts: 1 note(s) written", "picture notes: 3 picture(s) linked, 2 with words, 0 cut short"]);
    // the stages' pass after it writes nothing, and a second transcribe run neither
    assert_eq!(pass(), Passed { pictures: both, ..Default::default() });
    assert_eq!((run(&v, state).report.written, note()), (0, mixed.clone()));
    // with the words switched off the transcribe step writes the clips' note, byte for byte
    switches("off");
    assert_eq!((run(&v, state).report.written, note()), (1, NOTE.to_string()));
    switches("on");
    assert_eq!((run(&v, state).report.written, note()), (1, mixed.clone()));
    // the kept hearings gone: the stages' pass takes the pictures out and leaves what was heard
    std::fs::remove_file(state.join(transcripts::STATE)).unwrap();
    assert_eq!(pass(), Passed { written: 1, taken_out: 1, waiting: 1, ..Default::default() });
    assert_eq!(note(), NOTE);
    assert_eq!(pass(), Passed { waiting: 1, ..Default::default() }, "and it waits, night after night");
    // the transcribe step hears the clips again and writes the pictures back
    let again = run(&v, state);
    assert_eq!((again.report.heard, again.report.written, note()), (4, 1, mixed.clone()));
    // with no kept hearing the transcribe step leaves the chat to the stages' pass: it writes nothing there
    let kept_file = std::fs::read(state.join(transcripts::STATE)).unwrap();
    std::fs::write(state.join(transcripts::STATE), "{\"rules\": \"2\", \"model\": \"stand-in\"}").unwrap();
    let stopped = run_with(&v, state, SystemTime::now() - Duration::from_secs(1), &|| false, 0, None);
    assert_eq!((stopped.report.heard, stopped.report.written, note()), (0, 0, mixed.clone()), "{:?}", stopped.report);
    // and the stages' pass, which finds a kept file of this model that holds none of the note's clips (the hearing
    // under a new model has only begun), writes nothing that was heard anew: it takes the pictures out
    assert_eq!(pass(), Passed { written: 1, taken_out: 1, waiting: 1, ..Default::default() });
    assert_eq!(note(), NOTE);
    // a kept file that holds one of the note's four clips: the same
    let all: Value = serde_json::from_slice(&kept_file).unwrap();
    let mut one = all.clone();
    one["clips"].as_object_mut().unwrap().retain(|file, _| file.contains("file_bbbbbbbb"));
    std::fs::write(state.join(transcripts::STATE), one.to_string()).unwrap();
    assert_eq!((pass(), note()), (Passed { waiting: 1, ..Default::default() }, NOTE.to_string()));
    std::fs::write(state.join(transcripts::STATE), kept_file).unwrap();
    assert_eq!((pass(), note()), (Passed { written: 1, pictures: both, ..Default::default() }, mixed.clone()), "the kept hearings give the note's heard part again");
    let state_before = tempfile::tempdir().unwrap().keep();
    // TR-23's events in a chat with pictures: a clip heard again at another length, a clip that is moved, a clip
    // that is gone. Each time the note follows the kept hearings and keeps its pictures
    clip(v.path(), "Media/file_bbbbbbbb.wav", 3.0, 0.3);
    let third = run(&v, state);
    assert_eq!((third.report.heard, third.report.written), (1, 1));
    assert!(note().contains("file_bbbbbbbb.wav), 3 s; [picture](../../../Pics/shot.png), 1 lines)") && note().contains("> shot words") && !note().contains(", 2 s; [picture]"), "{}", note());
    std::fs::create_dir_all(v.path().join("Sorted/Talk")).unwrap();
    std::fs::rename(v.path().join("Media/file_cccccccc.wav"), v.path().join("Sorted/Talk/file_cccccccc.wav")).unwrap();
    assert_eq!(run(&v, state).report.written, 1);
    assert!(note().contains("([picture](../../../Pics/first.png); [clip](../../../Sorted/Talk/file_cccccccc.wav), 2 s)"), "{}", note());
    std::fs::remove_file(v.path().join("Media/file_dddddddd.wav")).unwrap();
    assert_eq!(run(&v, state).report.written, 1);
    assert!(!note().contains("### 5.") && note().contains("> plan words") && note().contains("> shot words"), "{}", note());
    // and the stages' pass, which finds the kept hearings of this model, writes the same bytes
    let after = note();
    assert_eq!((pass().written, note()), (0, after.clone()));
    std::fs::copy(state.join(transcripts::STATE), state_before.join(transcripts::STATE)).unwrap();
    // a note of that chat that was changed by hand: the stages leave it whole and count it, and the transcribe
    // step writes it anew from the kept hearings, as it always did
    let by_hand = format!("{after}a line by hand\n");
    std::fs::write(v.path().join(path_of(CHAT)), &by_hand).unwrap();
    assert_eq!((pass(), note()), (Passed { odd: 1, ..Default::default() }, by_hand));
    assert_eq!((run(&v, state).report.written, note()), (1, after.clone()));
    // line ends of another program change no word: either writer writes the note with its own
    std::fs::write(v.path().join(path_of(CHAT)), after.replace("\n", "\r\n")).unwrap();
    assert_eq!((pass().written, note()), (1, after.clone()));
    // a hand-typed note of what was said, with no clip named: the stages write nothing over it
    let typed = "---\ntype: transcript\n---\n\n### 2. Assistant - 2026-01-01 10:00:05\n\nwhat I heard, typed by hand\n";
    std::fs::write(state.join(transcripts::STATE), "{\"rules\": \"2\", \"model\": \"stand-in\"}").unwrap();
    std::fs::write(v.path().join(path_of(CHAT)), typed).unwrap();
    assert_eq!((pass(), note()), (Passed { waiting: 1, ..Default::default() }, typed.to_string()));
    std::fs::write(state.join(transcripts::STATE), serde_json::to_vec(&kept(state_before.as_path())).unwrap()).unwrap();
    assert_eq!((run(&v, state).report.written, note()), (1, after.clone()));
    let mixed = after;
    // a kept file of another model is no hearing of these clips either
    assert_eq!(transcripts::picture_pass(&Vault::open(v.path()).unwrap(), state, "another model", SystemTime::now() + Duration::from_secs(60)).unwrap().unwrap().waiting, 1);
    assert_eq!(Some(note()), enigma_mcp::picture_notes::without_pictures(&mixed));
    assert!(!note().contains("[picture](") && note().contains("), 3 s)"));
    // no note at all holds nothing that was heard: the stages write it, from the kept hearings and the pictures
    run(&v, state);
    std::fs::remove_file(v.path().join(path_of(CHAT))).unwrap();
    assert_eq!((pass().written, note()), (1, mixed.clone()));
    // and with the words switched off as well, the note is not one that waits for its pictures
    run(&v, state);
    switches("off");
    let off = transcripts::picture_pass(&Vault::open(v.path()).unwrap(), state, "another model", SystemTime::now() + Duration::from_secs(60)).unwrap().unwrap();
    assert_eq!(off, Passed { written: 1, taken_out: 1, ..Default::default() });
    switches("on");
    run(&v, state);
    assert_eq!(note(), mixed);

    // a chat with clips and no picture: the stages' pass does not touch its note, also with a byte of it changed
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let state = st.path();
    std::fs::write(state.join("switches.json"), serde_json::json!({"captions": "on", "ocr": "on", "picture_notes": "on"}).to_string()).unwrap();
    run(&v, state);
    let file = v.path().join(path_of(CHAT));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), NOTE);
    let changed = NOTE.replace("words 2", "words two");
    std::fs::write(&file, &changed).unwrap();
    let passed = transcripts::picture_pass(&Vault::open(v.path()).unwrap(), state, "stand-in", SystemTime::now() + Duration::from_secs(60)).unwrap().unwrap();
    assert_eq!((passed, std::fs::read_to_string(&file).unwrap()), (Passed::default(), changed));
}

#[test]
fn transcribe_tr_60() {
    // 36 §5 step 4: no window is begun that would run past the deadline, so the notes are written before the guard acts
    struct Slow;
    impl Hear for Slow {
        fn hear(&mut self, _: &[f32]) -> Result<String, String> {
            std::thread::sleep(Duration::from_secs(2));
            Ok("words".into())
        }
    }
    let (v, st) = (vault(), tempfile::tempdir().unwrap());
    let tools = Tools { ffmpeg: "/nonexistent/ffmpeg".into(), ffprobe: "/nonexistent/ffprobe".into(), scratch: st.path().to_path_buf() };
    let deadline = SystemTime::now() + Duration::from_secs(5);
    let o = Options { deadline, critical: &|| false, tools, model: "stand-in", spelled: false };
    let mut load = || -> Result<Box<dyn Hear>, String> { Ok(Box::new(Slow)) };
    let report = transcripts::run(&Vault::open(v.path()).unwrap(), st.path(), &mut load, &o).unwrap();
    // a third window could begin only at 4 seconds or later, however slow the machine is
    assert!((1..=2).contains(&report.heard) && report.left > 0, "{report:?}");
    assert_eq!(report.stopped.as_deref(), Some("the deadline has passed"));
    assert!(v.path().join(path_of(CHAT)).is_file());
}
