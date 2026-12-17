// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{Tela, native_size};
use anyhow::{Result, ensure};
use ingod_contracts::{LatentMode, LatentUpscaler, Mode, RenderSpec};
use std::{ffi::OsString, process::Command};

pub(super) fn validate(spec: &RenderSpec, version: &str) -> Result<()> {
    let o = &spec.options;
    let Some(l) = &o.latent else { return Ok(()) };
    ensure!(crate::at_least(version, "0.5.20"), "SelfLift requires Tela 0.5.20 or newer");
    ensure!(
        !spec.mode.is_upscale()
            && spec.mode != Mode::Remake
            && !o.warm
            && o.finish.is_none()
            && o.upscaler.is_none()
            && o.guidance.audio_lock.is_none(),
        "SelfLift requires one-shot generation without pixel upscaling, Remake or a partial audio lock"
    );
    ensure!(
        super::models::valid_model_name(&l.file),
        "Select a checkpoint under latent_upscale_models"
    );
    ensure!(
        l.mode != LatentMode::Only || o.dwd_adapter.is_none(),
        "DWD requires SelfLift Split or Refine"
    );
    ensure!(
        l.mode == LatentMode::Refine || l.denoise.is_none(),
        "Only Refine accepts denoise"
    );
    ensure!(
        l.denoise.is_none_or(|v| v > 0.0 && v <= 1.0),
        "Refine denoise must be greater than 0 and at most 1"
    );
    ensure!(
        l.mode == LatentMode::Custom || (l.stage1.is_none() && l.stage2.is_none()),
        "Explicit stages require Custom split"
    );
    if let Some((a, b)) = l.stages() {
        ensure!(
            a > 0 && b > 0 && a.saturating_add(b) <= 100,
            "Choose two positive stage lengths totaling at most 100 steps"
        );
        let total = a + b;
        ensure!(
            spec.steps.is_none_or(|n| n == total),
            "SelfLift requires {total} steps or Auto"
        );
        ensure!(
            l.split_sigma.is_none_or(|v| v > 0.0 && v < 1.0),
            "Split sigma must lie strictly between 0 and 1"
        );
        ensure!(
            o.mask.denoise.is_none_or(|v| v == 1.0) && o.window == Default::default(),
            "SelfLift split needs one full window and canvas denoise 1"
        );
    } else {
        ensure!(l.split_sigma.is_none(), "Split sigma requires a split mode");
    }
    validate_size(l, spec)
}

fn validate_size(l: &LatentUpscaler, spec: &RenderSpec) -> Result<()> {
    ensure!(
        l.scale.is_none() || l.size.is_none(),
        "Choose a scale or an exact output size, not both"
    );
    if let Some([w, h]) = l.size {
        ensure!(
            w > 0 && h > 0 && w.is_multiple_of(32) && h.is_multiple_of(32),
            "Latent output dimensions must be positive multiples of 32"
        );
    }
    if let Some(f) = l.scale {
        ensure!(
            f.is_finite()
                && f > 0.0
                && f64::from(f) * f64::from(spec.width.max(spec.height).max(1)) <= 65504.0,
            "Invalid latent scale or output dimensions"
        );
    }
    Ok(())
}

/// Explicit targets use the native 32-pixel grid. The default x2 profile keeps the
/// existing worker crop, removing alignment padding added before the render.
pub fn latent_target(spec: &RenderSpec) -> Option<(u64, u64)> {
    let l = spec.options.latent.as_ref()?;
    if let Some([w, h]) = l.size {
        return Some((w.into(), h.into()));
    }
    let scale = l.scale?;
    let (w, h) = native_size(spec);
    let round = |n| {
        ((f64::from(n) * f64::from(scale) / 32.0)
            .round_ties_even()
            .max(1.0) as u64)
            * 32
    };
    Some((round(w), round(h)))
}

impl Tela {
    pub(super) fn latent_args(
        &self,
        spec: &RenderSpec,
        cmd: Option<&mut Command>,
        canvas_frames: Option<u32>,
    ) -> Result<()> {
        if let Some(l) = &spec.options.latent {
            let model = self.model_file("latent_upscale_models", &l.file)?;
            if let Some(cmd) = cmd {
                encode(spec, l, model.into_os_string(), cmd, canvas_frames);
            }
        }
        Ok(())
    }
}

fn modifier(l: &LatentUpscaler) -> String {
    let mut suffix = String::new();
    if let Some((a, b)) = l.stages() {
        suffix.push_str(&format!(":{a}+{b}"));
    }
    if let Some(split) = l.split_sigma {
        suffix.push_str(&format!(":split={split}"));
    }
    if let Some([w, h]) = l.size {
        suffix.push_str(&format!(":size={w}x{h}"));
    } else {
        suffix.push_str(&format!(":x{}", l.scale.unwrap_or(2.0)));
    }
    if l.mode == LatentMode::Refine {
        suffix.push_str(&format!(":denoise={}", l.denoise.unwrap_or(0.45)));
    }
    suffix
}

fn encode(
    spec: &RenderSpec,
    l: &LatentUpscaler,
    mut model: OsString,
    cmd: &mut Command,
    canvas_frames: Option<u32>,
) {
    model.push(modifier(l));
    cmd.arg("--latent-upscaler").arg(model);
    if let Some(total) = l.total_steps() {
        if spec.steps.is_none() {
            cmd.arg("--steps").arg(total.to_string());
        }
        if !spec.still_output() {
            cmd.arg("--window-frames").arg(
                canvas_frames
                    .unwrap_or_else(|| crate::options::pass_frames(spec))
                    .to_string(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::{Finish, MemoryBudget};

    fn request(mode: LatentMode) -> RenderSpec {
        let mut spec = RenderSpec {
            prompt: "River".into(),
            ..Default::default()
        };
        spec.options.latent = Some(LatentUpscaler {
            file: "h3.safetensors".into(),
            mode,
            ..Default::default()
        });
        spec
    }

    #[test]
    fn split_uses_one_window_and_explicit_total_steps() -> Result<()> {
        for (mode, split, total) in [
            (LatentMode::Split21, "2+1", "3"),
            (LatentMode::Split31, "3+1", "4"),
        ] {
            let spec = request(mode);
            let plan = crate::dry_run(&spec, &MemoryBudget::Compact, 8192, None)?;
            assert_eq!(plan["scale"], 2);
            assert_eq!(plan["native_size"], serde_json::json!([1280, 736]));
            let mut cmd = Command::new("never-run");
            encode(
                &spec,
                spec.options.latent.as_ref().unwrap(),
                "h3.safetensors".into(),
                &mut cmd,
                None,
            );
            let args = cmd
                .get_args()
                .map(|arg| arg.to_string_lossy().to_string())
                .collect::<Vec<_>>();
            assert_eq!(args[0], "--latent-upscaler");
            assert_eq!(args[1], format!("h3.safetensors:{split}:x2"));
            assert!(args.windows(2).any(|a| a == ["--steps", total]));
            assert!(args.windows(2).any(|a| a[0] == "--window-frames"
                && a[1].parse::<u32>().unwrap() >= crate::frames(&spec)));
        }
        Ok(())
    }

    #[test]
    fn reject_conflicts_wrong_runtime_and_unsafe_paths() {
        let spec = request(LatentMode::Split21);
        assert!(validate(&spec, "0.5.19").is_err());
        assert!(validate(&spec, "0.5.20").is_ok() && validate(&spec, "0.5.23").is_ok());
        for patch in [
            (|s: &mut RenderSpec| s.options.warm = true) as fn(&mut RenderSpec),
            |s| s.mode = Mode::Remake,
            |s| s.seconds = 16,
            |s| s.options.window.frames = Some(60),
            |s| s.steps = Some(4),
            |s| s.options.mask.denoise = Some(0.5),
            |s| s.options.finish = Some(Finish::RelayVsr),
            |s| s.options.latent.as_mut().unwrap().file = "../bad.safetensors".into(),
        ] {
            let mut candidate = spec.clone();
            patch(&mut candidate);
            assert!(crate::validate(&candidate).is_err(), "{candidate:?}");
        }
    }

    #[test]
    fn custom_selflift_can_target_a_grid_with_an_explicit_split() -> Result<()> {
        let mut spec: RenderSpec = serde_json::from_value(serde_json::json!({
            "mode":"reference", "references":["face.png"], "seconds":12,
            "prompt":"A quiet scene","options":{"latent":{"file":"model.safetensors",
            "mode":"custom","stage1":4,"stage2":2,"split_sigma":0.15,"size":[1920,1088]}}
        }))?;
        crate::validate(&spec)?;
        let l = spec.options.latent.as_ref().unwrap();
        assert_eq!(l.total_steps(), Some(6));
        assert_eq!(modifier(l), ":4+2:split=0.15:size=1920x1088");
        spec.options.latent.as_mut().unwrap().size = Some([1920, 1080]);
        assert!(crate::validate(&spec).is_err());
        Ok(())
    }

    #[test]
    fn refine_allows_long_video_and_scaling_without_split() -> Result<()> {
        let mut spec = request(LatentMode::Refine);
        spec.mode = Mode::LongVideo;
        spec.seconds = 60;
        let l = spec.options.latent.as_mut().unwrap();
        l.denoise = Some(0.35);
        l.scale = Some(1.5);
        assert_eq!(modifier(l), ":x1.5:denoise=0.35");
        crate::validate(&spec)?;
        spec.options.latent.as_mut().unwrap().split_sigma = Some(0.5);
        assert!(crate::validate(&spec).is_err());
        Ok(())
    }

    #[test]
    fn refine_and_only_keep_the_generation_step_count() -> Result<()> {
        for (mode, suffix) in [
            (LatentMode::Refine, ":x2:denoise=0.45"),
            (LatentMode::Only, ":x2"),
        ] {
            let mut spec = request(mode);
            spec.mode = Mode::ImageVideo;
            spec.first_frame = Some("first.png".into());
            spec.steps = Some(6);
            crate::validate(&spec)?;
            let mut cmd = Command::new("never-run");
            encode(
                &spec,
                spec.options.latent.as_ref().unwrap(),
                "h3.safetensors".into(),
                &mut cmd,
                None,
            );
            assert_eq!(cmd.get_args().count(), 2);
            assert!(
                cmd.get_args()
                    .last()
                    .unwrap()
                    .to_string_lossy()
                    .ends_with(suffix)
            );
        }
        Ok(())
    }

    #[test]
    fn split_uses_exact_canvas_frame_count_and_supports_cfg_when_one_window() -> Result<()> {
        let mut spec = request(LatentMode::Split31);
        spec.options.cfg = Some(2.0);
        spec.negative = "text".into();
        spec.options.keyframe_until = Some(0.5);
        crate::validate(&spec)?;
        let mut cmd = Command::new("not-run");
        encode(
            &spec,
            spec.options.latent.as_ref().unwrap(),
            "latent.safetensors".into(),
            &mut cmd,
            Some(177),
        );
        assert!(
            cmd.get_args()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|args| args == ["--window-frames", "177"])
        );
        Ok(())
    }
}
