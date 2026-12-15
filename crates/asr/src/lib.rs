// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Speech to text on the CPU, with no Python and no GPU.
//! Thai: OpenThai2.1 ASR Edge on ONNX Runtime ([`openthai`]), timed subtitles from its own token
//! frames and the loudness of the sound ([`cues`]).

pub mod cues;
mod files;
pub mod openthai;
pub mod stems;
pub mod whisper;

use anyhow::{Context, Result, ensure};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
};

pub const SAMPLE_RATE: usize = 16_000;

/// 16 kHz mono sound from any audio or video file, through FFmpeg (16-bit, as the model was tested).
pub fn read_audio(ffmpeg: &Path, file: &Path) -> Result<Vec<f32>> {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(file)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-acodec", "pcm_s16le", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().with_context(|| format!("start {}", ffmpeg.display()))?;
    let mut bytes = Vec::new();
    child.stdout.take().context("FFmpeg gave no output")?.read_to_end(&mut bytes)?;
    let mut error = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut error);
    }
    let status = child.wait()?;
    ensure!(status.success(), "FFmpeg could not read {}: {}", file.display(), error.trim());
    Ok(bytes.as_chunks::<2>().0.iter().map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32768.0).collect())
}

/// Seconds of sound.
pub fn seconds(audio: &[f32]) -> f64 {
    audio.len() as f64 / SAMPLE_RATE as f64
}
