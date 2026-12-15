// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Bandit v2 multi (Watcharasupat, Wu and Orife; weights CC BY-SA 4.0, as ONNX): split a mix into
//! speech, music and SFX on the CPU with no Python. The same steps as the app's former
//! `separate.py`: eight-second windows that overlap by half and cross-fade, each channel through
//! SciPy's STFT (Hann 2048, hop 512, even edges), the model's complex masks, and SciPy's inverse.

use anyhow::{Context, Result, ensure};
use ort::{session::Session, value::Tensor};
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub const RATE: u32 = 48_000;
const FFT: usize = 2048;
const HOP: usize = 512;
const BINS: usize = FFT / 2 + 1;
const WINDOW: usize = RATE as usize * 8;
const STEP: usize = WINDOW / 2;
/// The stems in the order the model gives them, and their file names.
pub const STEMS: [&str; 3] = ["speech", "music", "sfx"];

pub struct Bandit {
    session: Session,
    window: Vec<f64>,
    forward: Arc<dyn RealToComplex<f64>>,
    inverse: Arc<dyn ComplexToReal<f64>>,
}

/// SciPy's `even_ext`: `n` samples mirrored on each side, the edge sample not repeated.
fn even_ext(x: &[f32], n: usize) -> Vec<f64> {
    let len = x.len();
    let mut out = Vec::with_capacity(len + 2 * n);
    out.extend((1..=n).rev().map(|i| f64::from(x[i.min(len - 1)])));
    out.extend(x.iter().map(|v| f64::from(*v)));
    out.extend((2..n + 2).map(|i| f64::from(x[len.saturating_sub(i)])));
    out
}

impl Bandit {
    pub fn load(model: &Path, threads: usize) -> Result<Self> {
        let mut planner = RealFftPlanner::<f64>::new();
        Ok(Self {
            session: ingod_onnx::session(model, threads).context("Bandit v2 multi")?,
            // SciPy's "hann" is the periodic window.
            window: (0..FFT).map(|k| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / FFT as f64).cos()).collect(),
            forward: planner.plan_fft_forward(FFT),
            inverse: planner.plan_fft_inverse(FFT),
        })
    }

    /// The three stems of one channel (at least FFT samples long), each as long as the channel.
    fn predict(&mut self, channel: &[f32]) -> Result<[Vec<f32>; 3]> {
        let mut x = even_ext(channel, FFT / 2);
        let extra = (HOP - (x.len() - FFT) % HOP) % HOP;
        x.resize(x.len() + extra, 0.0);
        let frames = (x.len() - FFT) / HOP + 1;
        let sum: f64 = self.window.iter().sum();
        // Spectrum as SciPy's stft gives it ("spectrum" scaling): [bin][frame].
        let mut spectrum = vec![Complex::new(0.0, 0.0); BINS * frames];
        let (mut input, mut output) = (self.forward.make_input_vec(), self.forward.make_output_vec());
        for t in 0..frames {
            for (k, slot) in input.iter_mut().enumerate() {
                *slot = x[t * HOP + k] * self.window[k];
            }
            self.forward.process(&mut input, &mut output).expect("fft sizes match");
            for (f, value) in output.iter().enumerate() {
                spectrum[f * frames + t] = value / sum;
            }
        }
        // Bandit takes a unitary FFT.
        let scale = (FFT as f64 / 2.0) / (FFT as f64).sqrt();
        let mut features = Vec::with_capacity(BINS * frames * 2);
        for value in &spectrum {
            features.push((value.re * scale) as f32);
            features.push((value.im * scale) as f32);
        }
        let outputs = self.session.run(ort::inputs!["spec" => Tensor::from_array(([1_usize, BINS, frames, 2], features))?])?;
        let (shape, masks) = outputs["masks"].try_extract_tensor::<f32>()?;
        ensure!(
            shape.len() == 5 && shape[1] == 3 && shape[2] == BINS as i64 && shape[3] == frames as i64 && shape[4] == 2,
            "Invalid Bandit multi mask output"
        );
        ensure!(masks.iter().all(|v| v.is_finite()), "Invalid Bandit multi mask output");
        let length = (frames - 1) * HOP + FFT;
        let mut norm = vec![0.0_f64; length];
        for t in 0..frames {
            for k in 0..FFT {
                norm[t * HOP + k] += self.window[k] * self.window[k];
            }
        }
        let (mut bins, mut samples) = (self.inverse.make_input_vec(), self.inverse.make_output_vec());
        let mut stems: [Vec<f32>; 3] = Default::default();
        for (stem, out) in stems.iter_mut().enumerate() {
            let mut y = vec![0.0_f64; length];
            for t in 0..frames {
                for (f, slot) in bins.iter_mut().enumerate() {
                    let at = ((stem * BINS + f) * frames + t) * 2;
                    let mask = Complex::new(f64::from(masks[at]), f64::from(masks[at + 1]));
                    *slot = mask * spectrum[f * frames + t];
                }
                // NumPy's irfft ignores the imaginary part of the DC and Nyquist bins.
                bins[0].im = 0.0;
                bins[BINS - 1].im = 0.0;
                self.inverse.process(&mut bins, &mut samples).expect("fft sizes match");
                for k in 0..FFT {
                    // irfft is normalised by 1/N; "spectrum" scaling multiplies by sum(window).
                    y[t * HOP + k] += samples[k] / FFT as f64 * sum * self.window[k];
                }
            }
            let start = FFT / 2;
            *out = (0..channel.len())
                .map(|i| {
                    let at = start + i;
                    let n = norm[at];
                    (if n > 1e-10 { y[at] / n } else { y[at] }) as f32
                })
                .collect();
        }
        Ok(stems)
    }

    /// Split `input` (a 48 kHz mono or stereo WAV) into `speech.wav`, `music.wav` and `sfx.wav` in
    /// `out`, 16-bit, as many channels as the input. `cancelled` is asked between windows.
    pub fn split(&mut self, input: &Path, out: &Path, mut cancelled: impl FnMut() -> Result<bool>) -> Result<Vec<PathBuf>> {
        let mut reader = hound::WavReader::open(input)?;
        let spec = reader.spec();
        ensure!(spec.sample_rate == RATE && (1..=2).contains(&spec.channels), "Expected mono or stereo 48 kHz audio");
        let channels = usize::from(spec.channels);
        let data: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
            hound::SampleFormat::Int => {
                let scale = (1_i64 << (spec.bits_per_sample - 1)) as f32;
                reader.samples::<i32>().map(|v| v.map(|v| v as f32 / scale)).collect::<Result<_, _>>()?
            }
        };
        let total = data.len() / channels;
        ensure!(total > 0, "Expected mono or stereo 48 kHz audio");
        let paths: Vec<PathBuf> = STEMS.iter().map(|name| out.join(format!("{name}.wav"))).collect();
        let format = hound::WavSpec { channels: spec.channels, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writers = paths.iter().map(|path| hound::WavWriter::create(path, format)).collect::<Result<Vec<_>, _>>()?;
        let ramp: Vec<f32> =
            (0..STEP).map(|i| ((std::f64::consts::FRAC_PI_2 * i as f64 / STEP as f64).sin().powi(2)) as f32).collect();
        // [stem][sample][channel] of the half window still to be blended with the next window.
        let mut tail: Option<Vec<Vec<f32>>> = None;
        let mut start = 0;
        loop {
            ensure!(!cancelled()?, "Cancelled");
            let n = WINDOW.min(total - start);
            // [stem][sample * channels + channel]
            let mut stems = vec![vec![0.0_f32; n * channels]; 3];
            for c in 0..channels {
                let mut channel: Vec<f32> = (0..n).map(|i| data[(start + i) * channels + c]).collect();
                // Short inputs still need enough context for the FFT and the RNN.
                channel.resize(n.max(FFT), 0.0);
                let split = self.predict(&channel)?;
                for (stem, values) in split.iter().enumerate() {
                    for i in 0..n {
                        stems[stem][i * channels + c] = values[i];
                    }
                }
            }
            if let Some(tail) = &tail {
                for (stem, old) in tail.iter().enumerate() {
                    let overlap = old.len() / channels;
                    for (i, r) in ramp.iter().enumerate().take(overlap.min(n)) {
                        for c in 0..channels {
                            let at = i * channels + c;
                            stems[stem][at] = old[at] * (1.0 - r) + stems[stem][at] * r;
                        }
                    }
                }
            }
            let last = start + n == total;
            let count = if last { n } else { STEP };
            for (stem, writer) in writers.iter_mut().enumerate() {
                for value in &stems[stem][..count * channels] {
                    writer.write_sample((value * 32767.0).round().clamp(-32768.0, 32767.0) as i16)?;
                }
            }
            if last {
                break;
            }
            tail = Some(stems.iter().map(|stem| stem[STEP * channels..].to_vec()).collect());
            start += STEP;
        }
        for writer in writers {
            writer.finalize()?;
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::even_ext;

    #[test]
    fn edges_mirror_like_scipy() {
        let x = [1.0_f32, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(even_ext(&x, 2), vec![3.0, 2.0, 1.0, 2.0, 3.0, 4.0, 5.0, 4.0, 3.0]);
    }
}
