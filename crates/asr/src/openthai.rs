// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! OpenThai2.1 ASR Edge (iApp Technology, OpenThai Community License 1.1) on ONNX Runtime, CPU only.
//! Based on OpenThai2.1 ASR Edge made available by iApp Technology Co., Ltd. under the OpenThai
//! Community License 1.1. Modified by INGODSTUDIO (ported to Rust).
//! A Rust port of the model's own `onnx/edge_onnx.py`: NeMo's log-mel features and NeMo's greedy
//! TDT decoding, step by step, so the text equals the Python runner's. It also keeps the encoder
//! frame of every token, which the subtitle timing uses.

use crate::files::{Pieces, read_npz};
use anyhow::{Context, Result, ensure};
use ort::{
    environment::Environment,
    session::{Session, builder::GraphOptimizationLevel},
    value::Tensor,
};
use realfft::{RealFftPlanner, RealToComplex};
use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

pub const NAME: &str = "OpenThai2.1-ASR-Edge-20261205";
pub const CREDIT: &str = "Built on OpenThai2.1 ASR Edge by iApp Technology. Based on OpenThai2.1 ASR Edge made available by iApp Technology Co., Ltd. under the OpenThai Community License 1.1. Modified by INGODSTUDIO (ported to Rust).";
/// The files of the model's `onnx/` folder this runner reads.
pub const FILES: [&str; 5] = ["encoder.onnx", "decoder_joint.onnx", "frontend.npz", "meta.json", "tokenizer.model"];

#[derive(Deserialize)]
struct Meta {
    blank_id: usize,
    durations: Vec<usize>,
    max_symbols: usize,
    pred_hidden: usize,
    pred_layers: usize,
    subsampling: usize,
    sample_rate: usize,
    n_fft: usize,
    hop: usize,
    win: usize,
    preemph: f32,
    mag_power: f32,
    log_guard: f32,
    n_mels: usize,
}

/// One token as heard: its piece id and the encoder frame it was read on.
#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub id: usize,
    pub frame: usize,
}

pub struct Heard {
    pub text: String,
    pub tokens: Vec<Token>,
    /// Encoder frames in this piece of sound.
    pub frames: usize,
}

/// The model folder: the model's root (with `onnx/`) or the `onnx/` folder itself.
pub fn onnx_dir(model: &Path) -> PathBuf {
    let inner = model.join("onnx");
    if inner.join("encoder.onnx").is_file() { inner } else { model.to_path_buf() }
}

/// The model's files are all there.
pub fn ready(model: &Path) -> bool {
    let dir = onnx_dir(model);
    FILES.iter().all(|file| dir.join(file).metadata().is_ok_and(|meta| meta.is_file() && meta.len() > 0))
}

pub struct OpenThai {
    meta: Meta,
    filters: Vec<f32>,
    window: Vec<f32>,
    fft: Arc<dyn RealToComplex<f64>>,
    pieces: Pieces,
    encoder: Session,
    decoder: Session,
}

impl OpenThai {
    pub fn load(model: &Path, threads: usize) -> Result<Self> {
        let dir = onnx_dir(model);
        let meta: Meta = serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json")).context("read meta.json")?)?;
        let arrays = read_npz(&dir.join("frontend.npz"))?;
        let (fb_shape, filters) = arrays.get("fb").context("frontend.npz has no fb")?.clone();
        ensure!(fb_shape == [meta.n_mels, meta.n_fft / 2 + 1], "mel filters have shape {fb_shape:?}");
        let (_, short) = arrays.get("window").context("frontend.npz has no window")?.clone();
        ensure!(short.len() == meta.win && meta.win <= meta.n_fft, "window has {} values", short.len());
        let mut window = vec![0.0; meta.n_fft];
        let left = (meta.n_fft - meta.win) / 2;
        window[left..left + meta.win].copy_from_slice(&short);
        let pieces = Pieces::read(&dir.join("tokenizer.model"))?;
        ensure!(pieces.len() == meta.blank_id, "tokenizer has {} pieces, the model {}", pieces.len(), meta.blank_id);
        let encoder = session(&dir.join("encoder.onnx"), threads.max(1)).context("load encoder.onnx")?;
        // A tiny graph, called once per token: one thread is fastest.
        let decoder = session(&dir.join("decoder_joint.onnx"), 1).context("load decoder_joint.onnx")?;
        let fft = RealFftPlanner::<f64>::new().plan_fft_forward(meta.n_fft);
        Ok(Self { meta, filters, window, fft, pieces, encoder, decoder })
    }

    pub fn sample_rate(&self) -> usize {
        self.meta.sample_rate
    }

    /// Seconds per encoder frame (80 ms).
    pub fn frame_seconds(&self) -> f64 {
        (self.meta.hop * self.meta.subsampling) as f64 / self.meta.sample_rate as f64
    }

    pub fn pieces(&self) -> &Pieces {
        &self.pieces
    }

    /// NeMo's log-mel features: [n_mels][frames], normalised per band.
    fn features(&self, audio: &[f32]) -> (Vec<f32>, usize) {
        let Meta { n_fft, hop, n_mels, .. } = self.meta;
        let frames = audio.len() / hop + 1;
        let mut x: Vec<f32> = Vec::with_capacity(audio.len());
        if let Some(&first) = audio.first() {
            x.push(first);
            x.extend(audio.windows(2).map(|pair| pair[1] - self.meta.preemph * pair[0]));
        }
        if self.meta.preemph == 0.0 {
            x = audio.to_vec();
        }
        let pad = n_fft / 2;
        let reflect = |index: isize| -> f32 {
            let n = x.len() as isize;
            if n == 1 {
                return x[0];
            }
            let mut i = index;
            while i < 0 || i >= n {
                i = if i < 0 { -i } else { 2 * (n - 1) - i };
            }
            x[i as usize]
        };
        let bins = n_fft / 2 + 1;
        let mut input = self.fft.make_input_vec();
        let mut output = self.fft.make_output_vec();
        let mut mel = vec![0.0_f32; frames * n_mels];
        let mut power = vec![0.0_f32; bins];
        for frame in 0..frames {
            let start = (frame * hop) as isize - pad as isize;
            for (k, slot) in input.iter_mut().enumerate() {
                *slot = f64::from(reflect(start + k as isize) * self.window[k]);
            }
            self.fft.process(&mut input, &mut output).expect("fft sizes match");
            for (value, spectrum) in power.iter_mut().zip(&output) {
                let (re, im) = (spectrum.re as f32, spectrum.im as f32);
                *value = re * re + im * im;
                if self.meta.mag_power != 2.0 {
                    *value = value.sqrt().powf(self.meta.mag_power);
                }
            }
            for band in 0..n_mels {
                let row = &self.filters[band * bins..(band + 1) * bins];
                let energy: f32 = row.iter().zip(&power).map(|(f, p)| f * p).sum();
                mel[frame * n_mels + band] = (energy + self.meta.log_guard).ln();
            }
        }
        let mut features = vec![0.0_f32; n_mels * frames];
        for band in 0..n_mels {
            let column = || (0..frames).map(|frame| mel[frame * n_mels + band]);
            let mean = column().sum::<f32>() / frames as f32;
            let spread = column().map(|value| (value - mean).powi(2)).sum::<f32>() / (frames.max(2) - 1) as f32;
            let std = spread.sqrt() + 1e-5;
            for (frame, value) in column().enumerate() {
                features[band * frames + frame] = (value - mean) / std;
            }
        }
        (features, frames)
    }

    /// The words of one piece of 16 kHz mono sound (cut it at pauses first when it is long).
    pub fn hear(&mut self, audio: &[f32]) -> Result<Heard> {
        if audio.is_empty() {
            return Ok(Heard { text: String::new(), tokens: Vec::new(), frames: 0 });
        }
        let (features, frames) = self.features(audio);
        let n_mels = self.meta.n_mels;
        let outputs = self.encoder.run(ort::inputs![
            "audio_signal" => Tensor::from_array(([1_usize, n_mels, frames], features))?,
            "length" => Tensor::from_array(([1_usize], vec![frames as i64]))?,
        ])?;
        let (shape, encoded) = outputs[0].try_extract_tensor::<f32>()?;
        let (_, lengths) = outputs[1].try_extract_tensor::<i64>()?;
        let (depth, total) = (shape[1] as usize, shape[2] as usize);
        let steps = (lengths[0].max(0) as usize).min(total);
        let column = |t: usize| -> Vec<f32> { (0..depth).map(|d| encoded[d * total + t]).collect() };
        let encoded_frames: Vec<Vec<f32>> = (0..steps).map(column).collect();
        drop(outputs);

        let Meta { blank_id: blank, pred_hidden: hidden, pred_layers: layers, max_symbols, .. } = self.meta;
        let durations = self.meta.durations.clone();
        let kinds = durations.len();
        let mut h = vec![0.0_f32; layers * hidden];
        let mut c = vec![0.0_f32; layers * hidden];
        let mut last = blank;
        let mut tokens = Vec::new();
        let mut t = 0;
        while t < steps {
            let mut added = 0;
            while added < max_symbols {
                let outputs = self.decoder.run(ort::inputs![
                    "encoder_outputs" => Tensor::from_array(([1_usize, depth, 1], encoded_frames[t].clone()))?,
                    "targets" => Tensor::from_array(([1_usize, 1], vec![last as i32]))?,
                    "target_length" => Tensor::from_array(([1_usize], vec![1_i32]))?,
                    "input_states_1" => Tensor::from_array(([layers, 1, hidden], h.clone()))?,
                    "input_states_2" => Tensor::from_array(([layers, 1, hidden], c.clone()))?,
                ])?;
                let (_, logits) = outputs[0].try_extract_tensor::<f32>()?;
                let split = logits.len() - kinds;
                let token = arg_max(&logits[..split]);
                let skip = durations[arg_max(&logits[split..])];
                if token != blank {
                    tokens.push(Token { id: token, frame: t });
                    let (_, next_h) = outputs[2].try_extract_tensor::<f32>()?;
                    let (_, next_c) = outputs[3].try_extract_tensor::<f32>()?;
                    h.copy_from_slice(next_h);
                    c.copy_from_slice(next_c);
                    last = token;
                } else if skip == 0 {
                    // A blank that stays on the frame: NeMo repeats it max_symbols times, then moves on.
                    added = max_symbols;
                    break;
                }
                added += 1;
                t += skip;
                if skip != 0 {
                    break;
                }
            }
            if added == max_symbols {
                t += 1;
            }
        }
        let ids: Vec<usize> = tokens.iter().map(|token| token.id).collect();
        Ok(Heard { text: self.pieces.decode(&ids), tokens, frames: steps })
    }
}

/// One ONNX Runtime environment for the app, CPU only.
fn environment() -> Result<&'static Environment> {
    static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment);
    }
    let built = ort::init().with_name("ingod-asr").with_telemetry(false).build()?;
    Ok(ENVIRONMENT.get_or_init(|| built))
}

pub(crate) fn session(file: &Path, threads: usize) -> Result<Session> {
    let build = || -> ort::Result<Session> {
        Session::builder(environment().map_err(|error| ort::Error::new(error.to_string()))?)?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_intra_threads(threads)?
            .with_inter_threads(1)?
            .with_config_entry("session.intra_op.allow_spinning", "0")?
            .commit_from_file(file)
    };
    Ok(build()?)
}

fn arg_max(values: &[f32]) -> usize {
    // The first of equal values, as NumPy's argmax.
    let mut best = 0;
    for (index, value) in values.iter().enumerate() {
        if *value > values[best] {
            best = index;
        }
    }
    best
}
