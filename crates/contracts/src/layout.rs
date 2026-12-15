// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! One Models folder holds every model, one sub-folder per kind:
//!
//! ```text
//! Models/
//! ├── LLM/        brain (Qwen4 Basalt pack)
//! ├── Diffusion/  video and image (Tela: diffusion_models, text_encoders, vae, loras …)
//! ├── ASR/        speech to text (whisper-large-v3-onnx/, OpenThai2.1-ASR-Edge-20261205/)
//! ├── TTS/        voices (VoxCPM2/)
//! ├── Audio/      sound tools (bandit-v2-multi.onnx)
//! └── Other/      anything that is not one of the kinds above
//! ```

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Llm,
    Diffusion,
    Asr,
    Tts,
    Audio,
    Other,
}

impl ModelKind {
    pub const ALL: [Self; 6] = [
        Self::Llm,
        Self::Diffusion,
        Self::Asr,
        Self::Tts,
        Self::Audio,
        Self::Other,
    ];

    pub fn folder(self) -> &'static str {
        match self {
            Self::Llm => "LLM",
            Self::Diffusion => "Diffusion",
            Self::Asr => "ASR",
            Self::Tts => "TTS",
            Self::Audio => "Audio",
            Self::Other => "Other",
        }
    }

    /// A folder name in the Models folder, any letter case.
    pub fn from_folder(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.folder().eq_ignore_ascii_case(name))
    }

    /// Thai and English description for screens and help.
    pub fn describe(self) -> (&'static str, &'static str) {
        match self {
            Self::Llm => ("สมอง AI (Qwen4)", "AI brain (Qwen4)"),
            Self::Diffusion => ("สร้างวิดีโอและภาพ (Tela)", "Video and image generation (Tela)"),
            Self::Asr => ("ถอดเสียงเป็นข้อความ", "Speech to text"),
            Self::Tts => ("สร้างเสียงพูดและโคลนเสียง", "Voices and voice cloning"),
            Self::Audio => ("เครื่องมือเสียง เช่น แยกเสียงพูด เพลง เอฟเฟกต์", "Sound tools such as splitting speech, music and SFX"),
            Self::Other => ("โมเดลอื่นที่ไม่เข้าประเภทข้างบน", "Models that fit none of the kinds above"),
        }
    }
}

pub fn model_dir(root: &str, kind: ModelKind) -> PathBuf {
    Path::new(root).join(kind.folder())
}

/// The sound models the app uses, each found the same way: the path set in Settings, then its
/// environment variable, then its kind folder in the Models folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundModel {
    /// Whisper large-v3 on ONNX Runtime (int8): every language but Thai, and language detection.
    Asr,
    /// OpenThai2.1 ASR Edge on ONNX Runtime: Thai speech and timed Thai subtitles.
    ThaiAsr,
    Tts,
    Stems,
}

impl SoundModel {
    pub const ALL: [Self; 4] = [Self::Asr, Self::ThaiAsr, Self::Tts, Self::Stems];

    pub fn kind(self) -> ModelKind {
        match self {
            Self::Asr | Self::ThaiAsr => ModelKind::Asr,
            Self::Tts => ModelKind::Tts,
            Self::Stems => ModelKind::Audio,
        }
    }

    /// File or folder name inside the kind folder.
    pub fn name(self) -> &'static str {
        match self {
            Self::Asr => "whisper-large-v3-onnx",
            Self::ThaiAsr => "OpenThai2.1-ASR-Edge-20261205",
            Self::Tts => "VoxCPM2",
            Self::Stems => "bandit-v2-multi.onnx",
        }
    }

    pub fn env(self) -> &'static str {
        match self {
            Self::Asr => "INGOD_ASR_MODEL",
            Self::ThaiAsr => "INGOD_THAI_ASR_MODEL",
            Self::Tts => "INGOD_TTS_MODEL",
            Self::Stems => "INGOD_BANDIT_ONNX",
        }
    }

    /// A folder of files (ASR, TTS) or one file (Stems).
    pub fn is_folder(self) -> bool {
        !matches!(self, Self::Stems)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Asr => "asr",
            Self::ThaiAsr => "thai_asr",
            Self::Tts => "tts",
            Self::Stems => "stems",
        }
    }

    pub fn describe(self) -> (&'static str, &'static str) {
        match self {
            Self::Asr => ("ถอดเสียงภาษาอื่น (Whisper)", "Speech to text, other languages (Whisper)"),
            Self::ThaiAsr => ("ถอดเสียงไทย (OpenThai)", "Thai speech to text (OpenThai)"),
            Self::Tts => ("เสียงตัวละคร (TTS)", "Character voices (TTS)"),
            Self::Stems => ("แยกเสียงพูด เพลง SFX", "Split speech, music, SFX"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSource {
    /// The path set in Settings.
    Setting,
    /// The model's environment variable.
    Env,
    /// Its kind folder in the Models folder.
    Models,
    /// The copy the installer put beside the program (`bundled\`), used when no other copy exists.
    Bundled,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SoundModelStatus {
    pub model: SoundModel,
    pub kind: ModelKind,
    pub name: String,
    /// Where the app found it, or where it should go when it was found nowhere.
    pub path: String,
    pub source: ModelSource,
    pub found: bool,
    /// Found and its files check out (size and SHA-256 for a single file).
    pub ready: bool,
    /// Every place looked at, in order.
    pub looked: Vec<String>,
    #[serde(default)]
    pub problem: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_have_one_folder_each() {
        let folders: std::collections::BTreeSet<_> = ModelKind::ALL.iter().map(|k| k.folder()).collect();
        assert_eq!(folders.len(), ModelKind::ALL.len());
        assert_eq!(ModelKind::from_folder("asr"), Some(ModelKind::Asr));
        assert_eq!(ModelKind::from_folder("ComfyUI"), None);
        assert_eq!(
            model_dir(r"D:\App\models", SoundModel::Stems.kind()),
            Path::new(r"D:\App\models").join("Audio")
        );
    }
}

/// What one kind folder holds, for the Models page.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct KindCatalog {
    pub kind: ModelKind,
    pub folder: String,
    pub exists: bool,
    pub entries: Vec<CatalogEntry>,
    /// The listing stopped early: the folder holds more than the page shows.
    pub truncated: bool,
}

/// One model in a kind folder: a model folder or a single file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct CatalogEntry {
    pub name: String,
    /// The Tela sub-folder (diffusion_models, text_encoders, loras, vae …) for Diffusion files.
    pub group: Option<String>,
    pub size_mib: u64,
    pub files: u32,
    pub path: String,
}
