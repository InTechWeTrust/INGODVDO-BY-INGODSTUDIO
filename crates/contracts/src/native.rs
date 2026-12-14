// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use crate::RenderSpec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct NativeOptions {
    pub dials: Vec<Dial>,
    pub control: Option<ControlNet>,
    pub spark_reblock: Option<bool>,
    pub swiglu_quant: Option<bool>,
    pub step_cache: Option<StepCache>,
}

impl NativeOptions {
    pub fn select_control(&mut self, file: String) {
        if file.is_empty() {
            self.control = None;
        } else if let Some(control) = &mut self.control {
            control.file = file;
        } else {
            self.control = Some(ControlNet {
                file,
                source: String::new(),
                strength: 1.0,
                start: 0.0,
                end: 1.0,
            });
        }
    }

    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Dial {
    pub file: String,
    pub strength: f32,
    #[serde(default)]
    pub hold: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ControlNet {
    pub file: String,
    pub source: String,
    pub strength: f32,
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepCache {
    Reuse,
    Tea,
    Taylor,
}
impl StepCache {
    pub const ALL: [Self; 3] = [Self::Reuse, Self::Tea, Self::Taylor];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reuse => "reuse",
            Self::Tea => "tea",
            Self::Taylor => "taylor",
        }
    }
}

impl RenderSpec {
    // Keep project ownership checks, embedded paths and deletion protection aligned.
    pub fn media_files(&self) -> impl Iterator<Item = &String> {
        self.references.iter().chain(
            [
                self.first_frame.as_ref(),
                self.last_frame.as_ref(),
                self.input.as_ref(),
                self.mask.as_ref(),
                self.options.ref_tokens.mask.as_ref(),
                self.audio_file.as_ref(),
                self.options.native.control.as_ref().map(|v| &v.source),
            ]
            .into_iter()
            .flatten(),
        )
    }
    pub fn media_files_mut(&mut self) -> impl Iterator<Item = &mut String> {
        self.references.iter_mut().chain(
            [
                self.first_frame.as_mut(),
                self.last_frame.as_mut(),
                self.input.as_mut(),
                self.mask.as_mut(),
                self.options.ref_tokens.mask.as_mut(),
                self.audio_file.as_mut(),
                self.options.native.control.as_mut().map(|v| &mut v.source),
            ]
            .into_iter()
            .flatten(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control() -> ControlNet {
        ControlNet {
            file: "control-model.safetensors".into(),
            source: "pose.mp4".into(),
            strength: 0.7,
            start: 0.1,
            end: 0.9,
        }
    }

    #[test]
    fn path_iteration_preserves_all_slots_including_duplicate_references() {
        let mut spec = RenderSpec {
            references: vec!["person.png".into(), "คู่.mp4".into(), "person.png".into()],
            first_frame: Some("open.png".into()),
            last_frame: Some("close.png".into()),
            input: Some("canvas.mp4".into()),
            mask: Some("mask.png".into()),
            audio_file: Some("voice.wav".into()),
            loras: vec!["lora.safetensors".into()],
            ..Default::default()
        };
        spec.options.native.control = Some(control());
        spec.options.native.dials.push(Dial {
            file: "dial.safetensors".into(),
            strength: 1.5,
            hold: true,
        });
        let paths = [
            "person.png",
            "คู่.mp4",
            "person.png",
            "open.png",
            "close.png",
            "canvas.mp4",
            "mask.png",
            "voice.wav",
            "pose.mp4",
        ];
        assert!(spec.media_files().map(String::as_str).eq(paths));
        let original = spec.clone();
        for (index, path) in spec.media_files_mut().enumerate() {
            assert_eq!(path, paths[index]);
            *path = format!("assets/{index}/{path}");
        }
        assert!(
            spec.media_files().cloned().eq(paths
                .iter()
                .enumerate()
                .map(|(index, path)| format!("assets/{index}/{path}")))
        );
        assert_eq!(spec.loras, original.loras);
        assert_eq!(spec.options.native.dials, original.options.native.dials);
        let updated = spec.options.native.control.unwrap();
        assert_eq!(
            updated,
            ControlNet {
                source: "assets/8/pose.mp4".into(),
                ..control()
            }
        );
    }

    #[test]
    fn sparse_media_updates_preserve_absent_slots_and_non_path_fields() {
        let mut spec = RenderSpec::default();
        assert_eq!(spec.media_files().count(), 0);
        assert_eq!(spec.media_files_mut().count(), 0);
        spec.last_frame = Some("end.png".into());
        spec.audio_file = Some("voice.wav".into());
        let before = spec.clone();
        for path in spec.media_files_mut() {
            path.insert_str(0, "project/");
        }
        let expected = RenderSpec {
            last_frame: Some("project/end.png".into()),
            audio_file: Some("project/voice.wav".into()),
            ..before
        };
        assert_eq!(spec, expected);
        assert!(
            spec.media_files()
                .map(String::as_str)
                .eq(["project/end.png", "project/voice.wav"])
        );
    }

    #[test]
    fn explicitly_disabled_native_flags_are_distinct_from_unset_defaults() {
        assert!(NativeOptions::default().is_default());
        assert_eq!(
            StepCache::ALL.map(StepCache::as_str),
            ["reuse", "tea", "taylor"]
        );
        for options in [
            NativeOptions {
                spark_reblock: Some(false),
                ..Default::default()
            },
            NativeOptions {
                swiglu_quant: Some(false),
                ..Default::default()
            },
            NativeOptions {
                control: Some(control()),
                ..Default::default()
            },
            NativeOptions {
                step_cache: Some(StepCache::Taylor),
                ..Default::default()
            },
        ] {
            assert!(!options.is_default());
            let mut spec = RenderSpec::default();
            spec.options.native = options;
            assert!(!spec.supports_warm());
        }
    }
}

#[cfg(test)]
mod switching_tests {
    use super::*;
    #[test]
    fn change_control_model_keeps_the_source_and_strength() {
        let mut native = NativeOptions::default();
        native.select_control("a.safetensors".into());
        let c = native.control.as_mut().unwrap();
        c.source = "pose.png".into();
        c.strength = 0.8;
        native.select_control("b.safetensors".into());
        let next = native.control.as_ref().unwrap();
        assert_eq!(next.source, "pose.png");
        assert_eq!(next.strength, 0.8);
        assert_eq!(next.file, "b.safetensors");
        native.select_control(String::new());
        assert!(native.control.is_none());
    }
}
