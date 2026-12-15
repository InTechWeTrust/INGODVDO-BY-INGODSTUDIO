// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Speech to text inside the app, on the CPU, with no Python and no GPU: Thai goes to OpenThai2.1
//! ASR Edge, every other language to Whisper large-v3, both on ONNX Runtime. Auto language asks
//! Whisper which language it hears first; with no Whisper installed, auto means Thai.

use anyhow::{Context, Result, bail, ensure};
use ingod_asr::{cues, cues::Cue, openthai::OpenThai, whisper::Whisper};
use ingod_contracts::{Settings, SoundModel};
use std::path::{Path, PathBuf};

pub struct Heard {
    pub text: String,
    pub language: String,
    pub cues: Vec<Cue>,
    /// Loudness of the whole recording (RMS, dBFS).
    pub rms_dbfs: f64,
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |count| count.get()).clamp(1, 8)
}

fn ready(settings: &Settings, model: SoundModel) -> Option<PathBuf> {
    crate::model_layout::ready(settings, model).ok()
}

/// Hear a recording. `language`: None = detect; `script`: the lines it should say (Thai: one cue
/// per line, timed on the sound).
pub fn hear(settings: &Settings, file: &Path, language: Option<&str>, script: Option<&[String]>) -> Result<Heard> {
    let ffmpeg = ingod_tela::selected_file(&settings.ffmpeg_binary, "FFmpeg")?;
    let audio = ingod_asr::read_audio(&ffmpeg, file)?;
    ensure!(!audio.is_empty(), "Empty audio stream");
    let power = audio.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / audio.len() as f64;
    let rms_dbfs = (100.0 * power.max(1e-12).log10()).round() / 10.0;
    let thai = ready(settings, SoundModel::ThaiAsr);
    // Whisper loads only when it is needed: to find the language, or for a language other than Thai.
    let needs_whisper = language.is_none_or(|language| language != "th" || thai.is_none());
    let mut whisper = match ready(settings, SoundModel::Asr).filter(|_| needs_whisper) {
        Some(dir) => Some(Whisper::load(&dir, threads()).context("Whisper large-v3")?),
        None => None,
    };
    let language = match (language, whisper.as_mut(), &thai) {
        (Some(language), _, _) => language.to_owned(),
        (None, Some(whisper), _) => whisper.detect(&audio)?,
        (None, None, Some(_)) => "th".into(),
        (None, None, None) => bail!("ยังไม่มีโมเดลถอดเสียง ติดตั้ง Whisper หรือ OpenThai ในคลัง Model"),
    };
    if language == "th"
        && let Some(dir) = &thai
    {
        let mut model = OpenThai::load(dir, threads()).context("OpenThai2.1 ASR Edge")?;
        let hearing = cues::hear(&mut model, &audio)?;
        let cues = match script {
            Some(lines) if !lines.is_empty() => hearing.script_cues(lines),
            _ => hearing.cues(),
        };
        return Ok(Heard { text: hearing.text(), language, cues, rms_dbfs });
    }
    let Some(whisper) = whisper.as_mut() else {
        bail!("ภาษา {language} ต้องใช้ Whisper large-v3: ติดตั้งในคลัง Model");
    };
    let heard = whisper.hear(&audio, Some(&language))?;
    Ok(Heard { text: heard.text(), language: heard.language, cues: heard.cues, rms_dbfs })
}
