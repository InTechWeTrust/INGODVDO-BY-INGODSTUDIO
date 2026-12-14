// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use ingod_contracts::{Sampler, WindowBlend};
use std::collections::BTreeSet;

impl Tela {
    fn dwd_adapter(&self, file: &str) -> Result<PathBuf> {
        self.model_file("adapters", file)
            .or_else(|_| self.model_file("loras", file))
            .with_context(|| format!("DWD adapter not found: {file}"))
    }

    pub(super) fn check_option_assets(&self, spec: &RenderSpec) -> Result<()> {
        self.conditioning(spec, None)?;
        self.latent_args(spec, None, None)?;
        self.native_args(spec, None)?;
        for entry in &spec.options.loras {
            self.model_file("loras", &entry.file)?;
        }
        for entry in &spec.options.refmods {
            self.model_file("refmods", &entry.file)?;
        }
        if let Some(adapter) = &spec.options.dwd_adapter {
            self.dwd_adapter(adapter)?;
        }
        Ok(())
    }

    pub(super) fn advanced_args(
        &self,
        spec: &RenderSpec,
        cmd: &mut Command,
        canvas_frames: Option<u32>,
    ) -> Result<()> {
        self.conditioning(spec, Some(cmd))?;
        self.latent_args(spec, Some(cmd), canvas_frames)?;
        self.native_args(spec, Some(cmd))?;
        let options = &spec.options;
        if let Some(precision) = options.precision {
            cmd.arg("--quant")
                .arg(format!("dit={}", precision.as_str()));
        }
        let dwd = options.dwd_adapter.as_deref();
        if let Some(file) = dwd {
            cmd.arg("--dwd-adapter").arg(self.dwd_adapter(file)?);
            if spec.steps.is_none()
                && options
                    .latent
                    .as_ref()
                    .and_then(|l| l.total_steps())
                    .is_none()
            {
                cmd.args([
                    "--steps",
                    if file.contains("2step") {
                        "2"
                    } else if file.contains("8step") {
                        "8"
                    } else {
                        "4"
                    },
                ]);
            }
        }
        if let Some(sampler) = options.sampler.or(dwd.map(|_| Sampler::Piflow)) {
            cmd.arg("--sampler").arg(sampler.as_str());
        }
        if let Some(cfg) = options.cfg.or_else(|| {
            if (spec.mode == Mode::LongVideo && !options.requires_single_window()) || dwd.is_some()
            {
                Some(1.0)
            } else {
                (!spec.negative.trim().is_empty()).then_some(4.5)
            }
        }) {
            cmd.arg("--cfg").arg(cfg.to_string());
        }
        if let Some([video, audio]) = options.shift {
            cmd.arg("--shift").arg(format!("{video}/{audio}"));
        }
        if let Some(spark) = options.spark {
            cmd.args(["--spark", if spark { "on" } else { "off" }]);
        }
        if let Some(cache) = options.ref_cache {
            cmd.arg("--ref-cache").arg(cache.as_str());
        }
        if let Some(graph) = options.cuda_graph {
            cmd.arg("--cuda-graph").arg(graph.as_str());
        }
        let canvas_split = spec.input.is_some()
            && options
                .latent
                .as_ref()
                .and_then(|l| l.total_steps())
                .is_some();
        let denoise = options.mask.denoise.or_else(|| {
            if canvas_split {
                Some(1.0)
            } else {
                (spec.mode == Mode::FaceFix).then_some(0.65)
            }
        });
        if let Some(denoise) = denoise {
            cmd.arg("--denoise").arg(denoise.to_string());
        }
        for lora in &options.loras {
            let mut arg = self.model_file("loras", &lora.file)?.into_os_string();
            arg.push(format!(":{}", lora.strength));
            if let Some(merge) = lora.merge {
                arg.push(format!(":{}", merge.as_str()));
            }
            cmd.arg("--lora").arg(arg);
        }
        for reference in &options.refmods {
            let mut arg = self
                .model_file("refmods", &reference.file)?
                .into_os_string();
            arg.push(format!(":{}:{}", reference.strength, reference.copies));
            cmd.arg("--refmod").arg(arg);
        }
        if !options.frame_pins.is_empty() {
            let pins = options
                .frame_pins
                .iter()
                .map(|pin| pin.map_or("none".into(), |n| n.to_string()))
                .collect::<Vec<_>>();
            cmd.arg("--pins").arg(pins.join(","));
        }
        if let Some(until) = options.keyframe_until {
            cmd.arg("--keyframe-until").arg(until.to_string());
        }
        let (window, overlap) = render_window(spec, canvas_frames)?;
        if let Some(frames) = window {
            cmd.arg("--window-frames").arg(frames.to_string());
        }
        if let Some(frames) = overlap {
            cmd.arg("--window-overlap").arg(frames.to_string());
        }
        if let Some(blend) = options.window.blend {
            cmd.arg("--window-blend").arg(blend.as_str());
        }
        if let Some(rope) = options.window.rope {
            cmd.arg("--window-rope").arg(rope.as_str());
        }
        encode_args(spec, cmd);
        Ok(())
    }
}

pub(super) fn encode_args(spec: &RenderSpec, cmd: &mut Command) {
    if let Some(crf) = spec.options.crf {
        cmd.arg("--crf").arg(crf.to_string());
    }
    if let Some(format) = spec.options.pixel_format {
        cmd.arg("--pix-fmt").arg(format.as_str());
    }
}

/// A storyboard is a sequence of separate Tela renders. Only the longest shot
/// must fit in one context window, not the sum of all output frame counts.
pub(super) fn pass_frames(spec: &RenderSpec) -> u32 {
    spec.options
        .storyboard
        .iter()
        .map(|shot| snap_frames(shot.seconds, spec.fps))
        .max()
        .unwrap_or_else(|| frames(spec))
}

/// A repair uses the probed input count, even when seconds in the draft are rounded.
pub(super) fn render_window(
    spec: &RenderSpec,
    canvas_frames: Option<u32>,
) -> Result<(Option<u32>, Option<u32>)> {
    let (window, overlap) = window_sizes(spec);
    if !spec.options.ref_tokens.is_default()
        && spec.mode.is_canvas_repair()
        && let (Some(_), Some(count)) = (window, canvas_frames)
    {
        let chosen = spec.options.window.frames.unwrap_or(count);
        ensure!(
            (1..=1450).contains(&count) && chosen >= count,
            "Pruned references need one full canvas window"
        );
        return Ok((Some(chosen), overlap));
    }
    Ok((window, overlap))
}

pub(super) fn window_sizes(spec: &RenderSpec) -> (Option<u32>, Option<u32>) {
    if spec
        .options
        .latent
        .as_ref()
        .and_then(|l| l.total_steps())
        .is_some()
    {
        return (None, None);
    }
    let settings = &spec.options.window;
    // Pruning is incompatible with actual multi-window video. Never leave this
    // choice to Tela's memory planner when the caller has not provided a size.
    if !spec.options.ref_tokens.is_default() {
        return (
            Some(settings.frames.unwrap_or_else(|| pass_frames(spec))),
            settings.overlap,
        );
    }
    let frames = settings
        .frames
        .or((spec.mode == Mode::LongVideo).then_some(141));
    let overlap = settings
        .overlap
        .or_else(|| frames.filter(|&n| n > 5).map(|n| 39.min(n - 1)));
    (frames, overlap)
}

pub(super) fn validate(spec: &RenderSpec, continued: bool) -> Result<()> {
    let options = &spec.options;
    ensure!(options.crf.is_none_or(|n| n <= 51), "CRF must be 0–51");
    ensure!(
        !options.warm || spec.supports_warm(),
        "Model Standby supports normal video jobs; use the one-shot Tela process for this operation"
    );
    if spec.mode.is_upscale() {
        let encoding = options.standalone();
        ensure!(
            *options == encoding,
            "Standalone upscaling only accepts encoding and memory settings"
        );
        return Ok(());
    }
    ensure!(
        options.cfg.is_none_or(|n| (1.0..=30.0).contains(&n))
            && options
                .shift
                .is_none_or(|n| n.iter().all(|n| (0.1..=100.0).contains(n))),
        "CFG must be 1–30 and shifts 0.1–100"
    );
    ensure!(
        spec.loras.len() + options.loras.len() <= 8
            && options
                .loras
                .iter()
                .all(|entry| (-4.0..=4.0).contains(&entry.strength)),
        "Use at most 8 LoRAs, with strength between −4 and 4"
    );
    ensure!(
        !options.no_lora || (spec.loras.is_empty() && options.loras.is_empty()),
        "Choose either LoRA Off or add LoRAs manually"
    );
    ensure!(
        options.refmods.len() <= 8
            && options
                .refmods
                .iter()
                .all(|entry| (0.0..=1.0).contains(&entry.strength)
                    && (1..=10).contains(&entry.copies)),
        "Use up to 8 RefMods, strength 0–1 and 1–10 copies"
    );
    ensure!(
        options.ref_windows.len() <= spec.references.len()
            && options
                .ref_windows
                .iter()
                .flatten()
                .all(|value| valid_window_list(value)),
        "Use zero-based reference windows, such as 0,2 or 0–2 (typed 0-2)"
    );
    let (window, overlap) = window_sizes(spec);
    if let Some(window) = window {
        ensure!(
            window == 0 || (22..=1450).contains(&window),
            "Window size must be 22–1450 frames, or 0 for automatic"
        );
        ensure!(
            overlap.is_none_or(|n| window > n),
            "Window overlap must be shorter than the window"
        );
    } else {
        ensure!(
            overlap.is_none(),
            "Choose a window size before setting its overlap"
        );
    }
    // Ref-token and SelfLift validation already forbid shorter/automatic windows.
    // Their generated full-pass CLI argument does not mean MultiDiffusion.
    let explicit_windows = !options.requires_single_window() && window.is_some_and(|n| n > 0);
    if explicit_windows {
        ensure!(
            !spec.still_output() && !spec.mode.is_canvas_repair(),
            "Window mode requires a video generation"
        );
        ensure!(
            options.cfg.unwrap_or(1.0) <= 1.0 && spec.negative.trim().is_empty(),
            "Tela window mode needs CFG 1 and no negative prompt"
        );
        ensure!(
            options.keyframe_until.unwrap_or_default() == 0.0,
            "Window mode cannot release keyframes"
        );
        if matches!(
            options.window.blend,
            Some(WindowBlend::Average | WindowBlend::Warmup)
        ) {
            ensure!(
                !matches!(
                    options.sampler,
                    Some(
                        Sampler::ResMultistep
                            | Sampler::ErSde
                            | Sampler::Dpmpp2m
                            | Sampler::Dpmpp2mSde
                            | Sampler::Dpmpp3mSde
                    )
                ),
                "Use Pin in window mode with a multistep sampler"
            );
        }
    } else {
        ensure!(
            options.ref_windows.iter().all(Option::is_none),
            "Choose a window size before limiting references to windows"
        );
    }
    if options.dwd_adapter.is_some() {
        ensure!(
            matches!(
                spec.mode,
                Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast
            ) && !explicit_windows
                && options.cfg.unwrap_or(1.0) <= 1.0
                && spec.negative.trim().is_empty()
                && options.storyboard.is_empty(),
            "DWD requires a single FL2VA render with CFG 1 and no negative prompt"
        );
    }
    if !options.frame_pins.is_empty() {
        let image_count = spec.references.iter().filter(|file| is_image(file)).count();
        ensure!(
            !spec.still_output()
                && !spec.mode.is_canvas_repair()
                && options.frame_pins.len() == image_count,
            "Frame pins require exactly one entry per reference image and a video output"
        );
        let mut indexes = BTreeSet::new();
        if continued || spec.first_frame.is_some() {
            indexes.insert(0);
        }
        let last = frames(spec) - 1;
        if spec.last_frame.is_some() {
            indexes.insert(last);
        }
        ensure!(
            options
                .frame_pins
                .iter()
                .flatten()
                .all(|&n| n <= last && indexes.insert(n)),
            "Frame pins must be unique and cannot overlap the opening or closing frame"
        );
    }
    ensure!(
        options.keyframe_until.is_none_or(|n| !spec.still_output()
            && !spec.mode.is_canvas_repair()
            && (0.0..=1.0).contains(&n)),
        "Keyframe release must be 0–1 and needs a video timeline"
    );
    let mask = &options.mask;
    ensure!(
        mask.denoise
            .is_none_or(|n| spec.input.is_some() && (0.0..=1.0).contains(&n))
            && mask.feather <= 256
            && mask.grow <= 256,
        "Denoise requires a canvas and must be 0–1; mask grow and feather are limited to 256 pixels"
    );
    if spec.mask.is_some() {
        ensure!(spec.input.is_some(), "Choose a canvas for the mask");
    }
    if spec.still_output() {
        ensure!(
            spec.references.iter().all(|file| is_image(file)),
            "Use image references with a still render"
        );
    }
    if !options.storyboard.is_empty() {
        ensure!(
            !spec.still_output()
                && !spec.mode.is_canvas_repair()
                && spec.mode != Mode::Remake
                && spec.audio != Audio::External
                && !explicit_windows
                && !continued
                && options.frame_pins.is_empty()
                && options.storyboard.len() <= 12
                && options.storyboard.iter().all(|shot| {
                    (2..=15).contains(&shot.seconds)
                        && !shot.prompt.trim().is_empty()
                        && shot.prompt.len() <= 3_000
                })
                && options
                    .storyboard
                    .iter()
                    .map(|shot| u32::from(shot.seconds))
                    .sum::<u32>()
                    <= 60,
            "Storyboard accepts 1–12 video shots, 2–15 seconds each and at most 60 seconds total"
        );
    }
    Ok(())
}

fn valid_window_list(value: &str) -> bool {
    let parse = |n: &str| n.parse::<u8>().ok().filter(|&i| i < 80);
    !value.is_empty()
        && value.len() <= 32
        && value.split(',').all(|part| {
            if let Some((first, last)) = part.split_once('-') {
                parse(first).zip(parse(last)).is_some_and(|(a, b)| a <= b)
            } else {
                parse(part).is_some()
            }
        })
}
