//! Speech to text (36 §4): Whisper through candle on this machine; no outside program, nothing sent anywhere.
use candle_core::{D, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as m, Config, audio, model::Whisper as Model};
use std::path::Path;
use tokenizers::Tokenizer;

/// The most the model hears at once (36 §4.2): 30 seconds at 16 kHz.
pub const WINDOW: usize = m::N_SAMPLES;
/// The silence guard (36 §4.3): a window quieter than this is never given to the model; one the model calls
/// no speech above this, or writes less sure than this, says nothing; nor does one with fewer words a second than
/// `SPARSE` in a language the model is less sure of than `LANGUAGE`, which is what it writes for music.
const QUIET_PEAK: f32 = 0.01;
const NO_SPEECH: f32 = 0.6;
const UNSURE: f64 = -1.0;
const SPARSE: f64 = 0.5;
const LANGUAGE: f32 = 0.95;
/// A language heard less surely than this is taken from the last window that was sure (36 §4.4).
const SURE_LANGUAGE: f32 = 0.9;
/// The first time stamp of a window is at most this many steps of 0.02 s: one second.
const FIRST_STAMPS: usize = 50;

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

/// What a window said, from what the model wrote for it and what it reported (36 §4.3): nothing for a window the
/// guard calls quiet, and nothing that holds no letter and no digit.
pub fn said(text: &str, heard: &Heard) -> String {
    let text = text.trim();
    let sparse = (text.split_whitespace().count() as f64) < SPARSE * heard.seconds && heard.language < LANGUAGE;
    if heard.no_speech > NO_SPEECH || heard.sure < UNSURE || sparse || !text.chars().any(char::is_alphanumeric) { String::new() } else { text.to_string() }
}

/// What the model's side of the guard goes by, for one window: its length, the no-speech probability, the mean
/// log-probability of the tokens written, and the probability of the likeliest language among the languages.
pub struct Heard {
    pub seconds: f64,
    pub no_speech: f32,
    pub sure: f64,
    pub language: f32,
}

/// The rules for time stamps in a decode (36 §4.4), as the model's makers apply them: the logits of the tokens
/// that may not come next are set to minus infinity. `made` is what was written so far; a token from
/// `first_stamp` on is a time stamp, `eot` closes, and the tokens between them are never written.
pub fn stamp_rules(logits: &mut [f32], made: &[u32], eot: u32, first_stamp: u32) {
    const NO: f32 = f32::NEG_INFINITY;
    let (eot, first) = (eot as usize, (first_stamp as usize).min(logits.len()));
    let stamp = |t: u32| t as usize >= first;
    logits[(eot + 1).min(first)..first].fill(NO);
    let last = made.last().is_some_and(|t| stamp(*t));
    let before = made.len() < 2 || stamp(made[made.len() - 2]);
    if made.is_empty() {
        // a window opens with a stamp of at most one second
        logits[..first].fill(NO);
        let end = (first + FIRST_STAMPS + 1).min(logits.len());
        logits[end..].fill(NO);
    } else if last && before {
        logits[first..].fill(NO); // an opening stamp is followed by words
    } else if last {
        logits[..eot.min(first)].fill(NO); // a closing stamp is followed by the next opening stamp or the end
    }
    // never backwards: after words the next stamp is later, after a closing stamp the opening one may equal it
    if let Some(t) = made.iter().rev().find(|t| stamp(**t)) {
        let floor = (if last && !before { *t as usize } else { *t as usize + 1 }).min(logits.len());
        logits[first..floor].fill(NO);
    }
    // a stamp whenever the stamps together are likelier than any one other token
    let top = logits.iter().copied().fold(NO, f32::max);
    let stamps = logits[first..].iter().map(|x| (x - top).exp()).sum::<f32>();
    let other = logits[..first].iter().copied().fold(NO, f32::max);
    if top.is_finite() && stamps > (other - top).exp() {
        logits[..first].fill(NO);
    }
}

/// The language a window is decoded in (36 §4.4): the detected one when the model is sure of it, which is then
/// remembered; else the last one it was sure of, or the detected one when there was none.
pub fn language(detected: u32, sure: f32, last: &mut Option<u32>) -> u32 {
    if sure >= SURE_LANGUAGE {
        *last = Some(detected);
    }
    last.unwrap_or(detected)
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

/// The most tokens the names may take (36 §7.2).
pub const NAME_TOKENS: usize = 64;

/// names(list) (36 §7.1): the owner's names, one a line.
pub fn names(list: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for (n, line) in list.lines().enumerate() {
        let name = line.trim();
        if name.is_empty() {
            continue;
        }
        let fits = (2..=40).contains(&name.chars().count()) && name.chars().all(|c| c.is_alphanumeric() || " -.'".contains(c)) && name.chars().filter(|c| c.is_alphabetic()).count() >= 2;
        if !fits {
            // the line's number and never its text: a name must not reach what the program prints
            return Err(format!("speech_names.txt: line {} is not a name", n + 1));
        }
        if !out.iter().any(|have| have.to_lowercase() == name.to_lowercase()) {
            out.push(name.to_string());
        }
    }
    Ok(out)
}

/// opening(names, encode, startofprev, eot) (36 §7.2): the tokens the names are given as, before the start token.
pub fn opening(names: &[String], encode: &dyn Fn(&str) -> Option<Vec<u32>>, startofprev: u32, eot: u32) -> Result<Vec<u32>, String> {
    if names.is_empty() {
        return Ok(vec![]);
    }
    // a name that spells a special token adds none: only word tokens are kept
    let ids: Vec<u32> = encode(&format!(" {}.", names.join(", "))).ok_or("the names cannot be written as tokens")?.into_iter().filter(|id| *id < eot).collect();
    if ids.len() > NAME_TOKENS {
        return Err(format!("the names are longer than the prompt holds: {} tokens, {NAME_TOKENS} at most", ids.len()));
    }
    Ok(std::iter::once(startofprev).chain(ids).collect())
}

/// written(tokens, begin, eot): the word tokens that were decoded, which is all that is ever written. What stood
/// before `begin` (the names, the start tokens) never is.
pub fn written(tokens: &[u32], begin: usize, eot: u32) -> Vec<u32> {
    tokens.iter().skip(begin).copied().filter(|t| *t < eot).collect()
}

/// A word without the punctuation around it.
fn core(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric())
}

/// A core without a closing 's.
fn plain_form(core: &str) -> &str {
    core.strip_suffix("'s").or_else(|| core.strip_suffix("\u{2019}s")).unwrap_or(core)
}

fn letters(words: &[&str]) -> Vec<char> {
    words.iter().flat_map(|w| plain_form(core(w)).chars()).filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// How many letters must be put in, taken out or changed to make one row of letters the other.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (last + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            last = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// Are these words the name as it is written, letter case aside?
fn is_name(words: &[&str], name: &str) -> bool {
    let of_name: Vec<String> = name.split_whitespace().map(str::to_lowercase).collect();
    words.len() == of_name.len() && words.iter().zip(&of_name).all(|(w, n)| plain_form(core(w)).to_lowercase() == *n)
}

/// The likeness of 36 §7.3: the words are not the name, and their letters are within a third of the name's letters,
/// rounded down and at least one. Rounded up, a name of five letters was within reach of words as common as
/// `thing`, and a fifth of all kept clips held a near miss of it.
fn resembles(words: &[&str], name: &str) -> bool {
    let (have, want) = (letters(words), letters(&[name]));
    !have.is_empty() && !is_name(words, name) && distance(&have, &want) <= (want.len() / 3).max(1)
}

/// near_miss(text, names) (36 §7.3): does the text hold words that resemble a listed name without being it?
pub fn near_miss(text: &str, names: &[String]) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    names.iter().any(|name| {
        let of_name = name.split_whitespace().count();
        (1..=3).any(|n| {
            words.windows(n).any(|run| {
                // a run that holds the name as written is the name with a neighbour, not a miss of it
                let holds_it = of_name <= n && run.windows(of_name).any(|part| is_name(part, name));
                !holds_it && resembles(run, name)
            })
        })
    })
}

/// named(plain, prompted, names) (36 §7.4): the first text, with a listed name where the second decode heard one
/// in place of words that resemble it. Nothing else of the second text is taken.
pub fn named(plain: &str, prompted: &str, names: &[String]) -> String {
    let (ours, theirs): (Vec<&str>, Vec<&str>) = (plain.split_whitespace().collect(), prompted.split_whitespace().collect());
    if names.is_empty() || ours.is_empty() || theirs.is_empty() {
        return plain.to_string();
    }
    // the longest common run of equal words, by their cores
    let mut common = vec![vec![0usize; theirs.len() + 1]; ours.len() + 1];
    for i in (0..ours.len()).rev() {
        for j in (0..theirs.len()).rev() {
            common[i][j] = if core(ours[i]) == core(theirs[j]) { common[i + 1][j + 1] + 1 } else { common[i + 1][j].max(common[i][j + 1]) };
        }
    }
    let (mut out, mut taken, mut i, mut j): (Vec<String>, usize, usize, usize) = (vec![], 0, 0, 0);
    while i < ours.len() || j < theirs.len() {
        if i < ours.len() && j < theirs.len() && core(ours[i]) == core(theirs[j]) {
            out.push(ours[i].to_string());
            (i, j) = (i + 1, j + 1);
            continue;
        }
        // a run where the two differ: up to the next pair of equal words on the common run
        let (from_i, from_j) = (i, j);
        while i < ours.len() && j < theirs.len() && core(ours[i]) != core(theirs[j]) {
            if common[i + 1][j] >= common[i][j + 1] { i += 1 } else { j += 1 }
        }
        // one text has ended: nothing is equal after this, so the rest of both is the run
        if i == ours.len() || j == theirs.len() {
            (i, j) = (ours.len(), theirs.len());
        }
        let (gone, came) = (&ours[from_i..i], &theirs[from_j..j]);
        let name = names.iter().find(|name| (1..=3).contains(&gone.len()) && (1..=3).contains(&came.len()) && is_name(came, name) && resembles(gone, name));
        match name {
            Some(name) => {
                let (first, last) = (gone[0], gone[gone.len() - 1]);
                let lead = &first[..first.len() - first.trim_start_matches(|c: char| !c.is_alphanumeric()).len()];
                let tail = &last[last.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..];
                let ending = came.last().map(|w| core(w)).filter(|c| plain_form(c).len() != c.len()).map_or("", |_| "'s");
                out.push(format!("{lead}{name}{ending}{tail}"));
                taken += 1;
            }
            None => out.extend(gone.iter().map(|w| w.to_string())),
        }
    }
    // with nothing taken the first text is returned as it stands, its spaces included
    if taken == 0 { plain.to_string() } else { out.join(" ") }
}

/// Whisper, loaded (36 §4.5).
pub struct Whisper {
    model: Model,
    config: Config,
    tokenizer: Tokenizer,
    filters: Vec<f32>,
    sot: u32,
    eot: u32,
    transcribe: u32,
    /// the token that would switch time stamps off; the stamps are the tokens after it
    plain: u32,
    /// the language tokens run from the first up to `translate`
    languages: std::ops::Range<u32>,
    no_speech: u32,
    /// the language of the last window the model was sure of
    spoken: Option<u32>,
    /// the names the model is told to expect, and their tokens (36 §7); none unless `expect` gave some
    names: Vec<String>,
    prompt: Vec<u32>,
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
        let (filters, languages) = (mel_filters(config.num_mel_bins), id("<|en|>")?..translate);
        Ok(Whisper { model, config, tokenizer, filters, sot, eot, transcribe, plain, languages, no_speech, spoken: None, names: vec![], prompt: vec![] })
    }

    /// expect(names) (36 §7): the names the model is told to expect from now on; how many.
    pub fn expect(&mut self, names: Vec<String>) -> Result<usize, String> {
        let startofprev = if names.is_empty() { 0 } else { self.tokenizer.token_to_id("<|startofprev|>").ok_or("the tokenizer has no token <|startofprev|>")? };
        let tokenizer = &self.tokenizer;
        let encode = |text: &str| tokenizer.encode(text, false).ok().map(|written| written.get_ids().to_vec());
        self.prompt = opening(&names, &encode, startofprev, self.eot)?;
        self.names = names;
        Ok(self.names.len())
    }

    /// One greedy decode of a heard window in `language`, after `before` (the names' tokens, or nothing): its text
    /// and how sure the model was of it.
    fn decode(&mut self, features: &Tensor, language: u32, before: &[u32]) -> candle_core::Result<(String, f64)> {
        let device = Device::Cpu;
        // with time stamps: without them the model often ends a window at its first pause
        let mut tokens: Vec<u32> = before.iter().copied().chain([self.sot, language, self.transcribe]).collect();
        let (begin, mut sure, mut steps) = (tokens.len(), 0f64, 0usize);
        for i in 0..self.config.max_target_positions / 2 {
            let ys = self.model.decoder.forward(&Tensor::new(tokens.as_slice(), &device)?.unsqueeze(0)?, features, i == 0)?;
            let (_, len, _) = ys.dims3()?;
            let mut logits: Vec<f32> = self.model.decoder.final_linear(&ys.i((..1, len - 1..))?)?.i(0)?.i(0)?.to_vec1()?;
            for token in &self.config.suppress_tokens {
                logits[*token as usize] = f32::NEG_INFINITY;
            }
            logits[self.plain as usize] = f32::NEG_INFINITY;
            stamp_rules(&mut logits, &tokens[begin..], self.eot, self.plain + 1);
            let (next, best) = logits.iter().enumerate().fold((self.eot as usize, f32::NEG_INFINITY), |a, (i, x)| if *x > a.1 { (i, *x) } else { a });
            // the log-probability of the token taken, among those that were allowed
            sure += f64::from(-logits.iter().map(|x| (x - best).exp()).sum::<f32>().ln());
            steps += 1;
            if next as u32 == self.eot {
                break;
            }
            tokens.push(next as u32);
        }
        let text = self.tokenizer.decode(&written(&tokens, begin, self.eot), true).map_err(candle_core::Error::msg)?;
        Ok((text, sure / steps.max(1) as f64))
    }

    fn window(&mut self, pcm: &[f32]) -> candle_core::Result<(String, Heard)> {
        let device = Device::Cpu;
        let mel = audio::pcm_to_mel(&self.config, pcm, &self.filters);
        let frames = mel.len() / self.config.num_mel_bins;
        let mel = Tensor::from_vec(mel, (1, self.config.num_mel_bins, frames), &device)?;
        let features = self.model.encoder.forward(&mel.narrow(2, 0, frames.min(m::N_FRAMES))?, true)?;
        // one step from the start token: how likely no speech at all, and which language
        let first = self.model.decoder.forward(&Tensor::new(&[[self.sot]], &device)?, &features, true)?;
        let probs: Vec<f32> = candle_nn::ops::softmax(&self.model.decoder.final_linear(&first.i(..1)?)?.i(0)?.i(0)?, D::Minus1)?.to_vec1()?;
        let detected = self.languages.clone().max_by(|a, b| probs[*a as usize].total_cmp(&probs[*b as usize])).unwrap_or(self.languages.start);
        let among = probs[detected as usize] / self.languages.clone().map(|t| probs[t as usize]).sum::<f32>().max(f32::MIN_POSITIVE);
        let spoken = language(detected, among, &mut self.spoken);
        let (mut text, sure) = self.decode(&features, spoken, &[])?;
        let heard = Heard { seconds: pcm.len() as f64 / m::SAMPLE_RATE as f64, no_speech: probs[self.no_speech as usize], sure, language: among };
        // 36 §7.3: a second decode with the names, only where the first text says something and holds a near miss
        // of one; the guard has judged the first text alone, and a second decode that fails changes nothing
        if !self.prompt.is_empty() && !said(&text, &heard).is_empty() && near_miss(&text, &self.names) {
            let before = self.prompt.clone();
            if let Ok((prompted, _)) = self.decode(&features, spoken, &before) {
                text = named(&text, &prompted, &self.names);
            }
        }
        Ok((text, heard))
    }
}

impl Hear for Whisper {
    fn hear(&mut self, pcm: &[f32]) -> Result<String, String> {
        let (text, heard) = self.window(pcm).map_err(|e| e.to_string())?;
        Ok(said(&text, &heard))
    }
}
