//! Speech to text (36 §4): Whisper through candle on this machine; no outside program, nothing sent anywhere.
use candle_core::{D, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as m, Config, audio, model::Whisper as Model};
use std::path::Path;
use tokenizers::Tokenizer;

/// The most the model hears at once (36 §4.2): 30 seconds at 16 kHz.
pub const WINDOW: usize = m::N_SAMPLES;
/// The silence guard (36 §4.3): a window quieter than this is never given to the model; one the model calls
/// no speech above this, or writes less sure than this, says nothing.
const QUIET_PEAK: f32 = 0.01;
const NO_SPEECH: f32 = 0.6;
// measured 21 Dec 2026: speech read -0.33 or better, clips without speech -0.54 or worse
const UNSURE: f64 = -0.6;

/// What hears one window: the model, or a test's stand-in.
pub trait Hear {
    /// The words of at most 30 seconds of one channel at 16 kHz; the empty text when it holds no speech.
    fn hear(&mut self, pcm: &[f32]) -> Result<String, String>;
}

/// One channel at 16 kHz in -1..1 from 16-bit samples as a file holds them (36 §4.1).
pub fn mono16k(samples: &[i16], rate: u32, channels: u16) -> Vec<f32> {
    let c = usize::from(channels.max(1));
    let mono: Vec<f32> = samples.chunks_exact(c).map(|frame| frame.iter().map(|s| f32::from(*s) / 32768.0).sum::<f32>() / c as f32).collect();
    resample(&mono, rate)
}

/// To 16 kHz with a windowed sinc, so nothing above the new half rate folds back.
fn resample(x: &[f32], rate: u32) -> Vec<f32> {
    if rate as usize == m::SAMPLE_RATE || rate == 0 {
        return x.to_vec();
    }
    const HALF: i64 = 24;
    let step = f64::from(rate) / m::SAMPLE_RATE as f64;
    let cut = (1.0 / step).min(1.0);
    (0..(x.len() as f64 / step) as usize)
        .map(|i| {
            let t = i as f64 * step;
            let mid = t.floor() as i64;
            let mut sum = 0.0;
            for k in (mid - HALF).max(0)..=(mid + HALF).min(x.len() as i64 - 1) {
                let d = (t - k as f64) * cut * std::f64::consts::PI;
                let sinc = if d.abs() < 1e-9 { 1.0 } else { d.sin() / d };
                let hann = 0.5 + 0.5 * (std::f64::consts::PI * (t - k as f64) / (HALF as f64 + 1.0)).cos();
                sum += f64::from(x[k as usize]) * sinc * hann * cut;
            }
            sum as f32
        })
        .collect()
}

/// A window with nothing loud enough to be speech, or shorter than a tenth of a second (36 §4.3): the model is
/// never asked about it.
pub fn quiet(pcm: &[f32]) -> bool {
    pcm.len() < m::SAMPLE_RATE / 10 || pcm.iter().all(|x| x.abs() < QUIET_PEAK)
}

/// What a window said, from what the model wrote for it, its no-speech probability and how sure it was of its
/// tokens (36 §4.3): nothing for a window the guard calls quiet, and nothing that holds no letter and no digit.
pub fn said(text: &str, no_speech: f32, logprob: f64) -> String {
    let text = text.trim();
    if no_speech > NO_SPEECH || logprob < UNSURE || !text.chars().any(char::is_alphanumeric) { String::new() } else { text.to_string() }
}

/// The mel filter table Whisper was trained with (Slaney scale and norm), `n_mels` rows of 201 bins.
fn mel_filters(n_mels: usize) -> Vec<f32> {
    let step = 6.4f64.ln() / 27.0;
    let to_mel = |f: f64| if f < 1000.0 { f * 3.0 / 200.0 } else { 15.0 + (f / 1000.0).ln() / step };
    let to_hz = |v: f64| if v < 15.0 { v * 200.0 / 3.0 } else { 1000.0 * ((v - 15.0) * step).exp() };
    let (bins, top) = (m::N_FFT / 2 + 1, m::SAMPLE_RATE as f64 / 2.0);
    let hz: Vec<f64> = (0..n_mels + 2).map(|i| to_hz(to_mel(top) * i as f64 / (n_mels + 1) as f64)).collect();
    let mut out = vec![0f32; n_mels * bins];
    for j in 0..n_mels {
        for k in 0..bins {
            let f = k as f64 * m::SAMPLE_RATE as f64 / m::N_FFT as f64;
            let w = ((f - hz[j]) / (hz[j + 1] - hz[j])).min((hz[j + 2] - f) / (hz[j + 2] - hz[j + 1])).max(0.0);
            out[j * bins + k] = (w * 2.0 / (hz[j + 2] - hz[j])) as f32;
        }
    }
    out
}

/// Whisper, loaded (36 §4.5).
pub struct Whisper {
    model: Model,
    config: Config,
    tokenizer: Tokenizer,
    filters: Vec<f32>,
    /// minus infinity for every token that is never written: the model's suppressed ones and the time stamps
    mask: Tensor,
    sot: u32,
    eot: u32,
    transcribe: u32,
    plain: u32,
    /// the language tokens run from the first up to `translate`
    languages: std::ops::Range<u32>,
    no_speech: u32,
}

impl Whisper {
    /// load(dir): the model of the three files in `dir`, each checked against the fetch table first.
    pub fn load(dir: &Path) -> Result<Whisper, String> {
        crate::models::speech_checked(dir)?;
        let said = |e: &dyn std::fmt::Display| e.to_string();
        let config: Config = serde_json::from_slice(&std::fs::read(dir.join("config.json")).map_err(|e| said(&e))?).map_err(|e| said(&e))?;
        let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| said(&e))?;
        // SAFETY: the file was just checked to be the fetch table's, byte for byte; nothing here writes it while it is mapped
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], m::DTYPE, &Device::Cpu) }.map_err(|e| said(&e))?;
        let model = Model::load(&vb, config.clone()).map_err(|e| said(&e))?;
        let id = |token: &str| tokenizer.token_to_id(token).ok_or(format!("the tokenizer has no token {token}"));
        let (sot, eot, transcribe, plain, translate) = (id(m::SOT_TOKEN)?, id(m::EOT_TOKEN)?, id(m::TRANSCRIBE_TOKEN)?, id(m::NO_TIMESTAMPS_TOKEN)?, id(m::TRANSLATE_TOKEN)?);
        let no_speech = m::NO_SPEECH_TOKENS.iter().find_map(|t| tokenizer.token_to_id(t)).ok_or("the tokenizer has no no-speech token")?;
        let mask: Vec<f32> = (0..config.vocab_size as u32).map(|i| if config.suppress_tokens.contains(&i) || i > plain { f32::NEG_INFINITY } else { 0.0 }).collect();
        let mask = Tensor::new(mask.as_slice(), &Device::Cpu).map_err(|e| said(&e))?;
        let (filters, languages) = (mel_filters(config.num_mel_bins), id("<|en|>")?..translate);
        Ok(Whisper { model, config, tokenizer, filters, mask, sot, eot, transcribe, plain, languages, no_speech })
    }

    fn window(&mut self, pcm: &[f32]) -> candle_core::Result<(String, f32, f64)> {
        let device = Device::Cpu;
        let mel = audio::pcm_to_mel(&self.config, pcm, &self.filters);
        let frames = mel.len() / self.config.num_mel_bins;
        let mel = Tensor::from_vec(mel, (1, self.config.num_mel_bins, frames), &device)?;
        let features = self.model.encoder.forward(&mel.narrow(2, 0, frames.min(m::N_FRAMES))?, true)?;
        // one step from the start token: how likely no speech at all, and which language
        let first = self.model.decoder.forward(&Tensor::new(&[[self.sot]], &device)?, &features, true)?;
        let probs: Vec<f32> = candle_nn::ops::softmax(&self.model.decoder.final_linear(&first.i(..1)?)?.i(0)?.i(0)?, D::Minus1)?.to_vec1()?;
        let language = self.languages.clone().max_by(|a, b| probs[*a as usize].total_cmp(&probs[*b as usize])).unwrap_or(self.languages.start);
        let mut tokens = vec![self.sot, language, self.transcribe, self.plain];
        let (mut sure, mut steps) = (0f64, 0usize);
        for i in 0..self.config.max_target_positions / 2 {
            let ys = self.model.decoder.forward(&Tensor::new(tokens.as_slice(), &device)?.unsqueeze(0)?, &features, i == 0)?;
            let (_, len, _) = ys.dims3()?;
            let logits = self.model.decoder.final_linear(&ys.i((..1, len - 1..))?)?.i(0)?.i(0)?.broadcast_add(&self.mask)?;
            let next = logits.argmax(D::Minus1)?.to_scalar::<u32>()?;
            sure += f64::from(candle_nn::ops::log_softmax(&logits, D::Minus1)?.i(next as usize)?.to_scalar::<f32>()?);
            steps += 1;
            if next == self.eot {
                break;
            }
            tokens.push(next);
        }
        let text = self.tokenizer.decode(&tokens[4..], true).map_err(candle_core::Error::msg)?;
        Ok((text, probs[self.no_speech as usize], sure / steps.max(1) as f64))
    }
}

impl Hear for Whisper {
    fn hear(&mut self, pcm: &[f32]) -> Result<String, String> {
        let (text, no_speech, sure) = self.window(pcm).map_err(|e| e.to_string())?;
        Ok(said(&text, no_speech, sure))
    }
}
