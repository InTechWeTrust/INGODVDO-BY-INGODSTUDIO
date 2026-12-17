// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{Audio, Mode, RenderSpec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Guidance {
    /// Indexed by original reference slot, including any intervening audio slots.
    pub references: Vec<ReferenceGuidance>,
    pub audio_lock: Option<AudioLock>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReferenceGuidance {
    pub size: String,
    pub prompt_only: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AudioLock {
    pub start_ms: u32,
    pub end_ms: u32,
}

impl Guidance {
    pub fn is_default(&self) -> bool {
        self.references.is_empty() && self.audio_lock.is_none()
    }

    pub fn update_reference(&mut self, index: usize, edit: impl FnOnce(&mut ReferenceGuidance)) {
        if index >= 16 {
            return;
        }
        if self.references.len() <= index {
            self.references.resize(index + 1, Default::default());
        }
        edit(&mut self.references[index]);
        self.trim();
    }

    pub fn remove_reference(&mut self, index: usize) {
        if index < self.references.len() {
            self.references.remove(index);
            self.trim();
        }
    }

    fn trim(&mut self) {
        while self
            .references
            .last()
            .is_some_and(ReferenceGuidance::unused)
        {
            self.references.pop();
        }
    }

    pub fn reference_suffix(&self, index: usize) -> String {
        let Some(entry) = self.references.get(index) else {
            return String::new();
        };
        let mut suffix = String::new();
        if !entry.size.is_empty() {
            suffix.push(':');
            suffix.push_str(&entry.size);
        }
        if entry.prompt_only {
            suffix.push_str(":prompt");
        }
        suffix
    }

    pub fn audio_suffix(&self) -> String {
        self.audio_lock.map_or_else(String::new, |lock| {
            format!(":{}s-{}s", seconds(lock.start_ms), seconds(lock.end_ms))
        })
    }

    pub fn validate(&self, spec: &RenderSpec, version: &str) -> Result<(), String> {
        if self.references.len() > spec.references.len() || self.references.len() > 16 {
            return Err("Reference options must correspond to existing files".into());
        }
        if spec.mode.is_upscale() && !self.is_default() {
            return Err("Upscaling does not accept reference or audio guidance".into());
        }
        if let Some(lock) = self.audio_lock {
            lock.validate(spec)?;
        }
        let mut image_slot = 0;
        for (file, entry) in spec.references.iter().zip(&self.references) {
            let ext = file
                .rsplit_once('.')
                .map_or("", |(_, ext)| ext)
                .to_ascii_lowercase();
            let image = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp");
            let video = matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi");
            if !entry.unused() && !image && !video {
                return Err(
                    "Reference size and prompt-only options require an image or video".into(),
                );
            }
            let pinned = image
                && spec
                    .options
                    .frame_pins
                    .get(image_slot)
                    .is_some_and(Option::is_some);
            if entry.prompt_only && (pinned || spec.mode == Mode::Remake) {
                return Err("Prompt-only references cannot be pinned or used with Remake".into());
            }
            entry.validate_size(image, version)?;
            image_slot += usize::from(image);
        }
        Ok(())
    }
}

impl ReferenceGuidance {
    fn unused(&self) -> bool {
        self.size.is_empty() && !self.prompt_only
    }

    fn validate_size(&self, image: bool, version: &str) -> Result<(), String> {
        let special = matches!(self.size.as_str(), "match" | "max");
        if (special || self.prompt_only) && version == "0.5.19" {
            return Err("Match, Max and prompt-only references require Tela 0.5.20 or newer".into());
        }
        if self.size.is_empty() || (image && special) {
            return Ok(());
        }
        if let Some(value) = self.size.strip_suffix("mp")
            && value.len() <= 12
            && value.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && value.parse::<f64>().is_ok_and(|n| n > 0.0 && n <= 23.04)
        {
            return Ok(());
        }
        let axis = |s: &str| {
            s.bytes().all(|b| b.is_ascii_digit())
                && s.parse::<u16>().is_ok_and(|n| (1..=4800).contains(&n))
        };
        if image
            && self
                .size
                .split_once('x')
                .is_some_and(|(w, h)| axis(w) && axis(h))
        {
            return Ok(());
        }
        Err("Use a positive MP size, or match, max or WxH for an image".into())
    }
}

impl AudioLock {
    fn validate(self, spec: &RenderSpec) -> Result<(), String> {
        if spec.still_output() || !matches!(spec.audio, Audio::External | Audio::Guide) {
            return Err("Audio lock needs reference or external audio on a video".into());
        }
        if self.start_ms >= self.end_ms || self.end_ms > audio_duration_ms(spec) {
            return Err("Audio lock must start before its end and fit inside the video".into());
        }
        Ok(())
    }
}

pub fn audio_duration_ms(spec: &RenderSpec) -> u32 {
    let shots = &spec.options.storyboard;
    let seconds = if shots.is_empty() {
        u32::from(spec.seconds)
    } else {
        shots
            .iter()
            .map(|s| u32::from(s.seconds))
            .fold(0, u32::saturating_add)
    };
    seconds.saturating_mul(1000)
}

fn seconds(ms: u32) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Audio, Mode, RenderSpec};

    fn refs() -> RenderSpec {
        RenderSpec {
            mode: Mode::Reference,
            references: vec![
                r"C:\film\guide.mp4".into(),
                "head.PNG".into(),
                "line.wav".into(),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn prompt_and_size_are_versioned_and_stay_on_the_original_reference() {
        let mut spec = refs();
        let g = &mut spec.options.guidance;
        g.update_reference(1, |r| {
            r.size = "max".into();
            r.prompt_only = true;
        });
        assert_eq!(g.reference_suffix(0), "");
        assert_eq!(g.reference_suffix(1), ":max:prompt");
        assert_eq!(g.reference_suffix(2), "");
        assert!(spec.options.guidance.validate(&spec, "0.5.20").is_ok());
        assert!(spec.options.guidance.validate(&spec, "0.5.19").is_err());
        spec.options.guidance.remove_reference(0);
        assert_eq!(spec.options.guidance.reference_suffix(0), ":max:prompt");
        spec.options.guidance.remove_reference(0);
        assert!(spec.options.guidance.is_default());
    }

    #[test]
    fn reject_incompatible_prompt_refs_and_bad_size_syntax() {
        let mut spec = refs();
        let mut g = Guidance::default();
        g.update_reference(1, |r| r.prompt_only = true);
        spec.options.frame_pins = vec![Some(10)];
        assert!(g.validate(&spec, "0.5.20").is_err());
        spec.options.frame_pins.clear();
        spec.mode = Mode::Remake;
        assert!(g.validate(&spec, "0.5.20").is_err());
        spec.mode = Mode::Reference;
        g.update_reference(2, |r| r.prompt_only = true);
        assert!(g.validate(&spec, "0.5.20").is_err());
        g.remove_reference(2);
        for size in ["match", "max", "720x480", "0.5mp"] {
            g.update_reference(1, |r| r.size = size.into());
            assert!(g.validate(&spec, "0.5.20").is_ok(), "{size}");
        }
        for size in [
            "max", "match", "720x480", "1mp:w0", "0mp", "-5mp", "NaNmp", "../x",
        ] {
            g.update_reference(0, |r| r.size = size.into());
            assert!(g.validate(&spec, "0.5.20").is_err(), "{size}");
        }
        g.update_reference(0, |r| r.size = "1mp".into());
        assert!(g.validate(&spec, "0.5.20").is_ok());
        spec.references.clear();
        assert!(g.validate(&spec, "0.5.20").is_err());
    }

    #[test]
    fn audio_locks_use_explicit_units_and_reject_wrong_mode_or_time() {
        let mut spec = refs();
        let mut g = Guidance::default();
        assert_eq!(g.audio_suffix(), "");
        g.audio_lock = Some(AudioLock {
            start_ms: 400,
            end_ms: 2800,
        });
        assert_eq!(g.audio_suffix(), ":0.4s-2.8s");
        for audio in [Audio::External, Audio::Guide] {
            spec.audio = audio;
            assert!(g.validate(&spec, "0.5.19").is_ok());
        }
        for audio in [Audio::Generate, Audio::Silent] {
            spec.audio = audio;
            assert!(g.validate(&spec, "0.5.20").is_err());
        }
        spec.audio = Audio::External;
        for (start_ms, end_ms) in [(0, 0), (200, 1), (0, 3001)] {
            g.audio_lock = Some(AudioLock { start_ms, end_ms });
            assert!(g.validate(&spec, "0.5.20").is_err());
        }
        g.audio_lock = Some(AudioLock {
            start_ms: 0,
            end_ms: 2001,
        });
        assert_eq!(g.audio_suffix(), ":0s-2.001s");
        spec.mode = Mode::Still;
        assert!(g.validate(&spec, "0.5.20").is_err());
    }
}
