//! Media windows (20 §1): what of an image, an audio file or a video is given to the model.
use crate::helper;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Image,
    Audio,
    Video,
}

impl Type {
    pub fn name(self) -> &'static str {
        match self {
            Type::Image => "image",
            Type::Audio => "audio",
            Type::Video => "video",
        }
    }

    /// The window size in seconds that goes into the window hash (19 §1).
    pub fn seconds(self) -> u32 {
        match self {
            Type::Image => 0,
            Type::Audio => AUDIO_SECONDS,
            Type::Video => VIDEO_SECONDS,
        }
    }
}

// the model takes about 327 seconds of sound and about 58 frames in one vector
pub const AUDIO_SECONDS: u32 = 300;
pub const VIDEO_SECONDS: u32 = 50;
const RATE: u32 = 16_000;

/// media_type(path) (20 §1).
pub fn media_type(path: &str) -> Option<Type> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (_, ext) = name.rsplit_once('.')?;
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" => Some(Type::Image),
        "wav" | "mp3" | "m4a" | "ogg" | "oga" | "opus" | "flac" | "aac" => Some(Type::Audio),
        "mp4" | "mov" | "m4v" | "webm" | "mkv" => Some(Type::Video),
        _ => None,
    }
}

/// The converters and the folder for the one scratch file a video window needs.
#[derive(Debug, Clone)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub scratch: PathBuf,
}

impl Tools {
    pub fn from_env(state: &Path) -> Tools {
        let tool = |var: &str, default: &str| crate::config::var(var).unwrap_or_else(|| default.into()).into();
        Tools { ffmpeg: tool("ENIGMA_FFMPEG", "ffmpeg"), ffprobe: tool("ENIGMA_FFPROBE", "ffprobe"), scratch: state.to_path_buf() }
    }
}

pub struct Window {
    pub kind: Type,
    pub input: Value,
}

/// The samples of a PCM WAV file that already is mono, 16 kHz and 16-bit; nothing for any other file.
pub fn plain_wav(bytes: &[u8]) -> Option<Vec<i16>> {
    pcm_wav(bytes).filter(|(rate, channels, _)| *rate == RATE && *channels == 1).map(|(_, _, samples)| samples)
}

/// A 16-bit PCM WAV file's rate, channel count and samples as they lie in the file; nothing for any other file.
pub fn pcm_wav(bytes: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut shape) = (12, None);
    loop {
        let id = bytes.get(at..at + 4)?;
        let size = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let body = bytes.get(at + 8..)?;
        if id == b"fmt " {
            let field = |i: usize| body.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
            let rate = u32::from_le_bytes(body.get(4..8)?.try_into().ok()?);
            shape = (field(0)? == 1 && field(2)? > 0 && rate > 0 && field(14)? == 16).then_some((rate, field(2)?));
        } else if id == b"data" {
            // a recording that was never closed says 0 and holds samples: the converter reads it to its end
            if size == 0 && !body.is_empty() {
                return None;
            }
            // a streamed file may declare more than it holds
            let data = &body[..size.min(body.len())];
            return shape.map(|(rate, channels)| (rate, channels, data.as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes(*s)).collect()));
        }
        at += 8 + size + size % 2;
    }
}

/// A mono 16 kHz 16-bit WAV file of the samples.
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for field in [16u32.to_le_bytes().as_slice(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &RATE.to_le_bytes(), &(RATE * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes()] {
        out.extend_from_slice(field);
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// The samples cut into WAV files of at most `seconds` each, in order, without overlap.
pub fn audio_windows(samples: &[i16], seconds: u32) -> Vec<Vec<u8>> {
    samples.chunks((seconds.max(1) * RATE) as usize).map(wav).collect()
}

fn run(cmd: &mut Command) -> Result<Vec<u8>, String> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| format!("cannot run {name}: {e}"))?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let said: String = String::from_utf8_lossy(&out.stderr).trim().chars().take(200).collect();
    Err(format!("{name} failed: {said}"))
}

/// The file's sound as mono 16 kHz samples, through the converter.
pub(crate) fn convert(file: &Path, tools: &Tools) -> Result<Vec<i16>, String> {
    let raw = run(Command::new(&tools.ffmpeg).args(["-v", "error", "-nostdin", "-i"]).arg(file).args(["-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"]))?;
    Ok(raw.as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes(*s)).collect())
}

fn sound(samples: &[i16]) -> impl Iterator<Item = Window> {
    audio_windows(samples, AUDIO_SECONDS).into_iter().map(|w| Window { kind: Type::Audio, input: helper::audio(&w) })
}

/// Does the file have a sound track? Yes when FFPROBE cannot tell.
fn sound_track(file: &Path, tools: &Tools) -> bool {
    !run(Command::new(&tools.ffprobe).args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"]).arg(file))
        .is_ok_and(|said| said.trim_ascii().is_empty())
}

fn frames(file: &Path, tools: &Tools) -> Result<Vec<Window>, String> {
    let said = run(Command::new(&tools.ffprobe).args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"]).arg(file))?;
    let length: f64 = String::from_utf8_lossy(&said).trim().parse().map_err(|_| "ffprobe gave no length".to_string())?;
    let count = (length / f64::from(VIDEO_SECONDS)).ceil().max(1.0) as u32;
    let scratch = tools.scratch.join(format!("embed-window-{}.mp4", std::process::id()));
    let mut out = vec![];
    for k in 0..count {
        let cut = run(Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-nostdin", "-y", "-ss", &(k * VIDEO_SECONDS).to_string(), "-t", &VIDEO_SECONDS.to_string(), "-i"])
            .arg(file)
            .args(["-an", "-vf", "fps=1", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-f", "mp4"])
            .arg(&scratch));
        let bytes = std::fs::read(&scratch);
        let _ = std::fs::remove_file(&scratch);
        cut?;
        out.push(Window { kind: Type::Video, input: helper::video(&bytes.map_err(|e| format!("{e}: {}", scratch.display()))?) });
    }
    Ok(out)
}

/// windows(file) (20 §1). An error is a failed file: tried again the next night.
// shortcut: all windows of one file are held in memory, cut them one at a time when hour-long recordings arrive
pub fn windows(file: &Path, kind: Type, tools: &Tools) -> Result<Vec<Window>, String> {
    let read = || std::fs::read(file).map_err(|e| format!("{e}: {}", file.display()));
    let out: Vec<Window> = match kind {
        Type::Image => vec![Window { kind, input: helper::image(&read()?, &file.to_string_lossy()) }],
        Type::Audio => {
            let samples = match plain_wav(&read()?) {
                Some(s) => s,
                None => convert(file, tools)?,
            };
            sound(&samples).collect()
        }
        Type::Video => {
            let mut out = frames(file, tools)?;
            let samples = match convert(file, tools) {
                Ok(samples) => samples,
                // a video without a sound track makes the converter fail: that is not a failed file, a sound track that fails is
                Err(e) if sound_track(file, tools) => return Err(e),
                Err(_) => vec![],
            };
            out.extend(sound(&samples));
            out
        }
    };
    if out.is_empty() { Err(format!("nothing to embed in {}", file.display())) } else { Ok(out) }
}
