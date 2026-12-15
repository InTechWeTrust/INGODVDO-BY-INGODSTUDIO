// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Whisper large-v3 (OpenAI) on ONNX Runtime, CPU only, int8: every language but Thai, and
//! language detection. The same runtime as OpenThai, so nothing else ships with the app.
//! The sound is cut where it stays quiet (as for Thai), each stretch of up to 30 s is heard on its
//! own, and each stretch becomes one or more cues.

use crate::{SAMPLE_RATE, cues::Cue, openthai::session};
use anyhow::{Context, Result, bail, ensure};
use ort::{
    session::{Session, SessionInputValue},
    value::{DynValue, Tensor},
};
use realfft::{RealFftPlanner, RealToComplex};
use std::{borrow::Cow, collections::HashMap, path::Path, sync::Arc};

pub const NAME: &str = "Whisper large-v3";
/// The files this runner reads, inside the model folder.
pub const FILES: [&str; 5] = [
    "onnx/encoder_model_int8.onnx",
    "onnx/decoder_model_merged_int8.onnx",
    "vocab.json",
    "added_tokens.json",
    "config.json",
];

const N_FFT: usize = 400;
const HOP: usize = 160;
const WINDOW_S: usize = 30;
const FRAMES: usize = WINDOW_S * SAMPLE_RATE / HOP;
/// Whisper's no-speech rule (as in openai/whisper and faster-whisper).
const NO_SPEECH: f32 = 0.6;
const LOW_LOGPROB: f32 = -1.0;
/// Tokens one 30 s window may hold before it is cut off (Whisper's own limit is 224).
const MAX_TOKENS: usize = 224;

pub fn ready(dir: &Path) -> bool {
    FILES.iter().all(|file| dir.join(file).metadata().is_ok_and(|meta| meta.is_file() && meta.len() > 0))
}

pub struct Heard {
    /// The language heard (ISO 639-1, e.g. "en").
    pub language: String,
    pub cues: Vec<Cue>,
}

impl Heard {
    pub fn text(&self) -> String {
        self.cues.iter().map(|cue| cue.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

pub struct Whisper {
    encoder: Session,
    decoder: Session,
    mels: usize,
    layers: usize,
    heads: usize,
    head_dim: usize,
    filters: Vec<f32>,
    window: Vec<f32>,
    fft: Arc<dyn RealToComplex<f64>>,
    /// Token id → its bytes.
    vocab: Vec<Vec<u8>>,
    languages: Vec<(String, usize)>,
    sot: usize,
    eot: usize,
    transcribe: usize,
    no_timestamps: usize,
    no_speech: usize,
}

/// GPT-2's byte ↔ printable character table, reversed: the character a byte became → the byte.
fn byte_decoder() -> HashMap<char, u8> {
    let mut printable: Vec<u32> = (u32::from(b'!')..=u32::from(b'~')).chain(0xA1..=0xAC).chain(0xAE..=0xFF).collect();
    let mut chars = printable.clone();
    let mut extra = 0;
    for byte in 0..=255_u32 {
        if !printable.contains(&byte) {
            printable.push(byte);
            chars.push(256 + extra);
            extra += 1;
        }
    }
    printable.iter().zip(&chars).map(|(byte, ch)| (char::from_u32(*ch).unwrap_or('?'), *byte as u8)).collect()
}

/// librosa's Slaney mel filters (as Whisper's own mel_filters.npz): [mels][n_fft/2 + 1].
fn mel_filters(mels: usize) -> Vec<f32> {
    let bins = N_FFT / 2 + 1;
    let (f_sp, min_log_hz, min_log_mel) = (200.0 / 3.0, 1000.0, 15.0);
    let log_step = 6.4_f64.ln() / 27.0;
    let hz_to_mel = |hz: f64| if hz < min_log_hz { hz / f_sp } else { min_log_mel + (hz / min_log_hz).ln() / log_step };
    let mel_to_hz = |mel: f64| if mel < min_log_mel { f_sp * mel } else { min_log_hz * (log_step * (mel - min_log_mel)).exp() };
    let top = hz_to_mel(SAMPLE_RATE as f64 / 2.0);
    let points: Vec<f64> = (0..mels + 2).map(|i| mel_to_hz(top * i as f64 / (mels + 1) as f64)).collect();
    let freqs: Vec<f64> = (0..bins).map(|i| i as f64 * SAMPLE_RATE as f64 / N_FFT as f64).collect();
    let mut weights = vec![0.0_f32; mels * bins];
    for m in 0..mels {
        let norm = 2.0 / (points[m + 2] - points[m]);
        for (k, f) in freqs.iter().enumerate() {
            let lower = (f - points[m]) / (points[m + 1] - points[m]);
            let upper = (points[m + 2] - f) / (points[m + 2] - points[m + 1]);
            weights[m * bins + k] = (lower.min(upper).max(0.0) * norm) as f32;
        }
    }
    weights
}

impl Whisper {
    pub fn load(dir: &Path, threads: usize) -> Result<Self> {
        ensure!(ready(dir), "{} is missing Whisper's ONNX files", dir.display());
        let config: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("config.json"))?)?;
        let number = |key: &str| config[key].as_u64().map(|v| v as usize).with_context(|| format!("config.json has no {key}"));
        let (mels, layers, heads, width) =
            (number("num_mel_bins")?, number("decoder_layers")?, number("decoder_attention_heads")?, number("d_model")?);
        let pieces: HashMap<String, usize> = serde_json::from_str(&std::fs::read_to_string(dir.join("vocab.json"))?)?;
        let added: HashMap<String, usize> = serde_json::from_str(&std::fs::read_to_string(dir.join("added_tokens.json"))?)?;
        let size = pieces.values().chain(added.values()).copied().max().unwrap_or(0) + 1;
        let bytes = byte_decoder();
        let mut vocab = vec![Vec::new(); size];
        for (piece, id) in &pieces {
            vocab[*id] = piece.chars().map(|ch| bytes.get(&ch).copied().unwrap_or(b'?')).collect();
        }
        let special = |name: &str| added.get(name).copied().with_context(|| format!("no {name} token"));
        let mut languages: Vec<(String, usize)> = added
            .iter()
            .filter_map(|(name, id)| {
                let code = name.strip_prefix("<|")?.strip_suffix("|>")?;
                (code.len() <= 3 && code.chars().all(|c| c.is_ascii_lowercase()) && *id > 50258 && *id < 50360)
                    .then(|| (code.to_string(), *id))
            })
            .collect();
        languages.sort_by_key(|(_, id)| *id);
        ensure!(languages.len() >= 99, "Whisper's language tokens are missing");
        let n = N_FFT as f64;
        Ok(Self {
            encoder: session(&dir.join(FILES[0]), threads)?,
            decoder: session(&dir.join(FILES[1]), threads)?,
            mels,
            layers,
            heads,
            head_dim: width / heads,
            filters: mel_filters(mels),
            window: (0..N_FFT).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n).cos()) as f32).collect(),
            fft: RealFftPlanner::<f64>::new().plan_fft_forward(N_FFT),
            vocab,
            languages,
            sot: special("<|startoftranscript|>")?,
            eot: special("<|endoftext|>")?,
            transcribe: special("<|transcribe|>")?,
            no_timestamps: special("<|notimestamps|>")?,
            no_speech: special("<|nospeech|>")?,
        })
    }

    /// Whisper's log-mel features of up to 30 s of sound, padded to 30 s: [mels][3000].
    fn features(&self, audio: &[f32]) -> Vec<f32> {
        let total = WINDOW_S * SAMPLE_RATE;
        let mut x = audio[..audio.len().min(total)].to_vec();
        x.resize(total, 0.0);
        let pad = N_FFT / 2;
        let n = x.len() as isize;
        let at = |i: isize| -> f32 {
            let mut i = i;
            while i < 0 || i >= n {
                i = if i < 0 { -i } else { 2 * (n - 1) - i };
            }
            x[i as usize]
        };
        let bins = N_FFT / 2 + 1;
        let (mut input, mut output) = (self.fft.make_input_vec(), self.fft.make_output_vec());
        let mut mel = vec![0.0_f32; self.mels * FRAMES];
        let mut power = vec![0.0_f32; bins];
        for frame in 0..FRAMES {
            let start = (frame * HOP) as isize - pad as isize;
            for (k, slot) in input.iter_mut().enumerate() {
                *slot = f64::from(at(start + k as isize) * self.window[k]);
            }
            self.fft.process(&mut input, &mut output).expect("fft sizes match");
            for (value, spectrum) in power.iter_mut().zip(&output) {
                *value = (spectrum.re * spectrum.re + spectrum.im * spectrum.im) as f32;
            }
            for band in 0..self.mels {
                let row = &self.filters[band * bins..(band + 1) * bins];
                let energy: f32 = row.iter().zip(&power).map(|(f, p)| f * p).sum();
                mel[band * FRAMES + frame] = energy.max(1e-10).log10();
            }
        }
        let top = mel.iter().copied().fold(f32::MIN, f32::max);
        mel.iter().map(|value| (value.max(top - 8.0) + 4.0) / 4.0).collect()
    }

    fn encode(&mut self, audio: &[f32]) -> Result<DynValue> {
        let features = self.features(audio);
        let name = self.encoder.outputs()[0].name().to_string();
        let mut outputs = self
            .encoder
            .run(ort::inputs!["input_features" => Tensor::from_array(([1_usize, self.mels, FRAMES], features))?])?;
        outputs.remove(&name).context("Whisper encoder gave no output")
    }

    /// One decoder pass: the logits of the last position, and the cache for the next pass.
    fn step(&mut self, ids: &[i64], hidden: &DynValue, cache: Option<Cache>) -> Result<(Vec<f32>, Cache)> {
        let (layers, heads, dim) = (self.layers, self.heads, self.head_dim);
        let empty = || -> Result<DynValue> { Ok(Tensor::from_array(([1_usize, heads, 0, dim], Vec::<f32>::new()))?.into_dyn()) };
        let mut inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)> = vec![
            ("input_ids".into(), Tensor::from_array(([1_usize, ids.len()], ids.to_vec()))?.into_dyn().into()),
            ("encoder_hidden_states".into(), hidden.into()),
            ("use_cache_branch".into(), Tensor::from_array(([1_usize], vec![cache.is_some()]))?.into_dyn().into()),
        ];
        let cached = cache.as_ref();
        for layer in 0..layers {
            for (part, kind) in [(0, "decoder.key"), (1, "decoder.value"), (2, "encoder.key"), (3, "encoder.value")] {
                let name = format!("past_key_values.{layer}.{kind}");
                let value: SessionInputValue<'_> = match cached {
                    Some(cache) => (&cache.values[layer * 4 + part]).into(),
                    None => empty()?.into(),
                };
                inputs.push((name.into(), value));
            }
        }
        let mut outputs = self.decoder.run(inputs)?;
        let (shape, logits) = outputs["logits"].try_extract_tensor::<f32>()?;
        let vocab = shape[2] as usize;
        let last = logits[logits.len() - vocab..].to_vec();
        // On later passes the encoder part is passed through unchanged: keep the first one.
        let mut old: Vec<Option<DynValue>> = cache.map(|cache| cache.values.into_iter().map(Some).collect()).unwrap_or_default();
        let mut values = Vec::with_capacity(layers * 4);
        for layer in 0..layers {
            for kind in ["decoder.key", "decoder.value", "encoder.key", "encoder.value"] {
                let name = format!("present.{layer}.{kind}");
                let kept = if kind.starts_with("encoder") { old.get_mut(values.len()).and_then(Option::take) } else { None };
                let value = match kept {
                    Some(value) => value,
                    None => outputs.remove(&name).with_context(|| format!("Whisper decoder gave no {name}"))?,
                };
                values.push(value);
            }
        }
        Ok((last, Cache { values }))
    }

    /// What Whisper expects right after its start token: the language, and how likely the window
    /// holds no speech at all.
    fn first_look(&mut self, hidden: &DynValue) -> Result<(String, f32)> {
        let (logits, _) = self.step(&[self.sot as i64], hidden, None)?;
        let (code, _) = self
            .languages
            .iter()
            .max_by(|a, b| logits[a.1].total_cmp(&logits[b.1]))
            .context("no language tokens")?;
        let top = logits.iter().copied().fold(f32::MIN, f32::max);
        let sum: f32 = logits.iter().map(|v| (v - top).exp()).sum();
        Ok((code.clone(), (logits[self.no_speech] - top).exp() / sum))
    }

    /// The language of a recording (ISO 639-1), from its first 30 s of speech.
    pub fn detect(&mut self, audio: &[f32]) -> Result<String> {
        let first = audio.iter().position(|v| v.abs() > 0.02).unwrap_or(0).saturating_sub(SAMPLE_RATE / 2);
        let hidden = self.encode(&audio[first..])?;
        Ok(self.first_look(&hidden)?.0)
    }

    /// The sentences of up to 30 s of sound with Whisper's own timestamps (greedy, with
    /// openai/whisper's timestamp rules), and the mean log-probability of the tokens.
    fn segments(&mut self, hidden: &DynValue, language: usize, seconds: f64) -> Result<(Vec<Cue>, f32)> {
        let begin = self.no_timestamps + 1;
        let prompt = [self.sot, language, self.transcribe].map(|id| id as i64);
        let (mut logits, mut cache) = self.step(&prompt, hidden, None)?;
        let mut tokens: Vec<usize> = Vec::new();
        let mut logprob = 0.0_f32;
        while tokens.len() < MAX_TOKENS {
            let allowed = self.allowed(&tokens, &logits, begin);
            let next = (0..logits.len()).filter(|id| allowed(*id)).max_by(|a, b| logits[*a].total_cmp(&logits[*b])).context("no token")?;
            let top = logits[next];
            let sum: f32 = (0..logits.len()).filter(|id| allowed(*id)).map(|id| (logits[id] - top).exp()).sum();
            logprob -= sum.ln();
            if next == self.eot || (next < self.eot && looping(&tokens, next)) {
                break;
            }
            tokens.push(next);
            (logits, cache) = self.step(&[next as i64], hidden, Some(cache))?;
        }
        let mean = logprob / (tokens.len() + 1) as f32;
        // Text between a start and an end timestamp is one sentence.
        let mut cues = Vec::new();
        let (mut start, mut text): (Option<f64>, Vec<u8>) = (None, Vec::new());
        let time = |id: usize| ((id - begin) as f64 * 0.02).min(seconds);
        for id in tokens {
            if id >= begin {
                match start {
                    Some(from) if !text.is_empty() => {
                        cues.push(Cue { start: from, end: time(id), text: String::from_utf8_lossy(&text).trim().to_string() });
                        text.clear();
                        start = None;
                    }
                    _ => start = Some(time(id)),
                }
            } else if id < self.eot {
                text.extend(self.vocab.get(id).map(Vec::as_slice).unwrap_or_default());
            }
        }
        if !text.is_empty() {
            cues.push(Cue { start: start.unwrap_or(0.0), end: seconds, text: String::from_utf8_lossy(&text).trim().to_string() });
        }
        cues.retain(|cue| !cue.text.is_empty());
        Ok((cues, mean))
    }

    /// openai/whisper's rules for the next token: text and the end only, timestamps in pairs,
    /// never going back, the first one within 1 s, and a timestamp when timestamps are likelier
    /// than any text.
    fn allowed(&self, tokens: &[usize], logits: &[f32], begin: usize) -> impl Fn(usize) -> bool + use<> {
        let (eot, vocab) = (self.eot, logits.len());
        let last_ts = tokens.last().is_some_and(|id| *id >= begin);
        let before_ts = tokens.len() < 2 || tokens[tokens.len() - 2] >= begin;
        let last_time = tokens.iter().rev().find(|id| **id >= begin).copied();
        let floor = match last_time {
            Some(id) if last_ts && !before_ts => id,
            Some(id) => id + 1,
            None => begin,
        };
        let (mut text_ok, mut time_ok) = (true, true);
        if tokens.is_empty() {
            text_ok = false;
        } else if last_ts {
            if before_ts { time_ok = false } else { text_ok = false }
        }
        // Timestamps likelier than the best text token: a timestamp it is.
        if time_ok && text_ok {
            let top = logits.iter().copied().fold(f32::MIN, f32::max);
            let mass = |range: std::ops::Range<usize>| logits[range].iter().map(|v| (v - top).exp()).sum::<f32>();
            let best_text = logits[..eot].iter().map(|v| (v - top).exp()).fold(0.0_f32, f32::max);
            if mass(begin..vocab) > best_text {
                text_ok = false;
            }
        }
        let first = tokens.is_empty();
        move |id: usize| {
            if id >= begin {
                time_ok && id >= floor && id < vocab && (!first || id <= begin + 50)
            } else if id == eot {
                !first
            } else {
                text_ok && id < eot && !(id == 220 && first)
            }
        }
    }

    /// Hear a recording. The sound is cut where it stays quiet and the pieces are packed into
    /// windows of up to 28 s (so a lone breath never reaches Whisper by itself, where it would make
    /// up words); each window gives sentences with Whisper's own timestamps.
    /// `language`: None = detect it from the first window.
    pub fn hear(&mut self, audio: &[f32], language: Option<&str>) -> Result<Heard> {
        let windows = pack(&crate::cues::stretches(audio, (WINDOW_S - 2) as f64), (WINDOW_S - 2) as f64);
        if windows.is_empty() {
            bail!("No speech detected in the selected file");
        }
        let mut language = language.map(str::to_owned);
        let mut cues = Vec::new();
        for (a, b) in windows {
            let sound = &audio[(a * SAMPLE_RATE as f64) as usize..((b * SAMPLE_RATE as f64) as usize).min(audio.len())];
            let hidden = self.encode(sound)?;
            let (heard, no_speech) = self.first_look(&hidden)?;
            // With no language given, the first window (up to 28 s of speech) names it.
            let code = language.get_or_insert(heard).clone();
            let token = self
                .languages
                .iter()
                .find(|(known, _)| *known == code)
                .map(|(_, id)| *id)
                .with_context(|| format!("Whisper does not know the language {code}"))?;
            let (found, logprob) = self.segments(&hidden, token, b - a)?;
            // Whisper's own rule: likely no speech and little confidence in the words = skip it.
            if no_speech > NO_SPEECH && logprob < LOW_LOGPROB {
                continue;
            }
            for cue in found {
                cues.extend(split_cue(a + cue.start, a + cue.end.max(cue.start + 0.2), &cue.text));
            }
        }
        Ok(Heard { language: language.unwrap_or_default(), cues })
    }
}

/// Neighbouring stretches joined while the window stays within `max_s`.
fn pack(stretches: &[(f64, f64)], max_s: f64) -> Vec<(f64, f64)> {
    let mut windows: Vec<(f64, f64)> = Vec::new();
    for &(a, b) in stretches {
        match windows.last_mut() {
            Some(last) if b - last.0 <= max_s => last.1 = b,
            _ => windows.push((a, b)),
        }
    }
    windows
}

/// The decoder caches of one pass: per layer decoder key, value, encoder key, value.
struct Cache {
    values: Vec<DynValue>,
}

/// The same few tokens over and over: Whisper is stuck.
fn looping(tokens: &[usize], next: usize) -> bool {
    for size in 1..=8 {
        let repeats = if size <= 2 { 8 } else { 3 };
        let need = size * repeats;
        if tokens.len() + 1 < need {
            continue;
        }
        let mut all: Vec<usize> = tokens[tokens.len() + 1 - need..].to_vec();
        all.push(next);
        if all.chunks(size).all(|chunk| chunk == &all[..size]) {
            return true;
        }
    }
    false
}

/// Long text becomes several cues, cut after sentence ends, each timed by its share of the letters.
fn split_cue(start: f64, end: f64, text: &str) -> Vec<Cue> {
    let wide = text.chars().any(|ch| matches!(ch as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF));
    let limit = if wide { 36 } else { 84 };
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        let ends = matches!(ch, '.' | '?' | '!' | '。' | '？' | '！' | '…');
        if ends && current.chars().count() >= limit / 3 {
            parts.push(std::mem::take(&mut current));
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    // Join short sentences back together up to the limit.
    let mut joined: Vec<String> = Vec::new();
    for part in parts {
        match joined.last_mut() {
            Some(last) if last.chars().count() + part.chars().count() <= limit => last.push_str(&part),
            _ => joined.push(part),
        }
    }
    let total: usize = joined.iter().map(|part| part.chars().count()).sum::<usize>().max(1);
    let mut at = start;
    joined
        .into_iter()
        .map(|part| {
            let share = (end - start) * part.chars().count() as f64 / total as f64;
            let cue = Cue { start: at, end: (at + share).min(end), text: part.trim().to_string() };
            at += share;
            cue
        })
        .filter(|cue| !cue.text.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_round_trip_through_the_gpt2_table() {
        let table = byte_decoder();
        assert_eq!(table.len(), 256);
        assert_eq!(table[&'Ġ'], b' ');
        assert_eq!(table[&'a'], b'a');
    }

    #[test]
    fn mel_filters_cover_the_band_once() {
        let filters = mel_filters(128);
        assert_eq!(filters.len(), 128 * 201);
        assert!(filters.iter().all(|w| *w >= 0.0));
        assert!((0..128).all(|m| filters[m * 201..(m + 1) * 201].iter().any(|w| *w > 0.0)));
    }

    #[test]
    fn stretches_pack_into_windows() {
        let windows = pack(&[(0.0, 5.0), (6.0, 20.0), (21.0, 30.0), (31.0, 33.0)], 28.0);
        assert_eq!(windows, vec![(0.0, 20.0), (21.0, 33.0)]);
    }

    #[test]
    fn a_stuck_decoder_is_caught() {
        assert!(looping(&[5, 6, 7, 5, 6, 7, 5, 6], 7));
        assert!(!looping(&[1, 2, 3, 4], 5));
    }

    #[test]
    fn long_text_is_split_after_sentences() {
        let text = "This is the first sentence of a long stretch of speech. And here comes the second one, also long enough to matter. Third.";
        let cues = split_cue(0.0, 12.0, text);
        assert!(cues.len() >= 2);
        assert_eq!(cues[0].start, 0.0);
        assert!((cues.last().unwrap().end - 12.0).abs() < 1e-9);
    }
}
