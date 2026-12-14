// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! A rough memory plan for one render, counted in tokens.
//!
//! A clip is turned into latent tokens: one per 16 × 16 pixels per 4 frames, plus the reference
//! pictures and the soundtrack. The GPU must hold a fixed working floor and about
//! [`KIB_PER_TOKEN`] for every token; the model files (checkpoint, text encoder, LoRAs, VAEs) sit in
//! VRAM where room is left and in RAM for the rest. A clip is over budget when its tokens do not fit
//! in VRAM or the model files that spill out of VRAM do not fit in RAM.
//!
//! When the queue renders a clip that is over budget it keeps, in this order, the model, then the
//! resolution, then the length: the clip is shortened first (never below [`MIN_SECONDS`]), then the
//! resolution steps down (1080P → 720P → 480P); the model is never swapped.

use crate::{MemoryBudget, Mode, RenderSpec};
use serde::{Deserialize, Serialize};

/// Shortest and longest clip the budget plans for.
pub const MIN_SECONDS: u16 = 3;
pub const MAX_SECONDS: u16 = 15;
/// Frames in one window of a long video (Tela's default for long renders).
const LONG_WINDOW_FRAMES: u32 = 141;
/// Activation memory of one latent token on the GPU (rough, includes attention workspace).
pub const KIB_PER_TOKEN: u64 = 48;
/// GPU memory a render needs before any token: CUDA context, streamed blocks, VAE tiles.
pub const FLOOR_MIB: u64 = 3072;
/// Left free on the GPU for the desktop when the budget is automatic.
pub const DESKTOP_VRAM_MIB: u64 = 1536;
/// Left free in RAM for Windows and other programs when the budget is automatic.
pub const SYSTEM_RAM_MIB: u64 = 8192;
/// RAM a render uses besides model files (decoded frames, audio, buffers).
pub const WORK_RAM_MIB: u64 = 2048;

/// Frames Tela renders for a length: 5 + a multiple of 17.
pub fn snap_frames(seconds: u16, fps: u16) -> u32 {
    let requested = u32::from(seconds) * u32::from(fps);
    5 + ((requested.saturating_sub(5) + 8) / 17) * 17
}

/// Latent tokens of a clip.
pub fn tokens(width: u16, height: u16, frames: u32, refs: usize, sound: bool) -> u64 {
    let plane = u64::from(width.div_ceil(16)) * u64::from(height.div_ceil(16));
    let steps = u64::from(frames.saturating_sub(1) / 4 + 1);
    let seconds = u64::from(frames).div_ceil(24);
    plane * steps + plane * refs as u64 + if sound { 40 * seconds } else { 0 }
}

/// The VRAM and RAM one render may use, from the setting and this PC's sizes (MiB).
pub fn limits(budget: &MemoryBudget, spec: &RenderSpec, vram_total_mib: u64, ram_total_mib: u64) -> (u64, u64) {
    let gib = |n: u16| u64::from(n) * 1024;
    let (vram, ram) = match *budget {
        MemoryBudget::Auto => (
            vram_total_mib.saturating_sub(DESKTOP_VRAM_MIB),
            ram_total_mib.saturating_sub(SYSTEM_RAM_MIB),
        ),
        MemoryBudget::Compact => (gib(MemoryBudget::COMPACT_VRAM), gib(MemoryBudget::COMPACT_RAM)),
        MemoryBudget::Fixed { vram_gib, ram_gib } => (gib(vram_gib), gib(ram_gib)),
        MemoryBudget::Percent { vram_percent, ram_gib } => {
            (vram_total_mib * u64::from(vram_percent) / 100, gib(ram_gib))
        }
    };
    let vram = spec.vram_gib.map_or(vram, |n| vram.min(gib(n)));
    let ram = spec.ram_gib.map_or(ram, |n| ram.min(gib(n)));
    (vram, ram)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Overflow {
    Vram,
    Ram,
}

/// What a clip costs and what the budget holds.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct CostEstimate {
    pub tokens: u64,
    /// Tokens the VRAM budget holds.
    pub capacity: u64,
    pub vram_budget_mib: u64,
    pub ram_budget_mib: u64,
    /// Model files this render loads.
    pub weights_mib: u64,
    /// RAM this render needs for what does not stay on the GPU.
    pub ram_need_mib: u64,
    pub over: Option<Overflow>,
    /// The longest clip, 3–15 s, that fits at this size; None when not even 3 s fits.
    pub max_seconds: Option<u16>,
    /// What the queue will render when the clip is over budget: seconds, width, height.
    /// None when the clip fits, or when nothing fits without changing the model.
    pub fitted: Option<(u16, u16, u16)>,
    /// The clip's length cannot change (upscale, repair, still, storyboard): nothing is fitted.
    pub fixed_length: bool,
}

impl CostEstimate {
    pub fn fits(&self) -> bool {
        self.over.is_none()
    }
}

/// Length and size can be changed to fit: a clip generated from text, pictures or sound.
fn adjustable(spec: &RenderSpec) -> bool {
    // A long video keeps its length: Tela renders it window by window.
    spec.mode != Mode::LongVideo
        && !spec.still_output()
        && !spec.mode.is_upscale()
        && !spec.mode.is_canvas_repair()
        && spec.mode != Mode::Remake
        && spec.options.storyboard.is_empty()
        && spec.input.is_none()
}

fn check(spec: &RenderSpec, vram: u64, ram: u64, weights: u64) -> (u64, u64, u64, Option<Overflow>) {
    let frames = if spec.still_output() { 1 } else { snap_frames(spec.seconds, spec.fps.max(1)) };
    // Tela renders a long video in windows; one window is what has to fit on the card.
    let frames = if spec.mode == Mode::LongVideo { frames.min(LONG_WINDOW_FRAMES) } else { frames };
    let refs = spec.references.len()
        + usize::from(spec.first_frame.is_some())
        + usize::from(spec.last_frame.is_some());
    let tokens = tokens(spec.width, spec.height, frames, refs, spec.audio != crate::Audio::Silent);
    let room = vram.saturating_sub(FLOOR_MIB);
    let capacity = room * 1024 / KIB_PER_TOKEN;
    let activations = (tokens * KIB_PER_TOKEN).div_ceil(1024);
    let resident = room.saturating_sub(activations);
    let ram_need = weights.saturating_sub(resident) + WORK_RAM_MIB;
    let over = if tokens > capacity {
        Some(Overflow::Vram)
    } else if ram_need > ram {
        Some(Overflow::Ram)
    } else {
        None
    };
    (tokens, capacity, ram_need, over)
}

/// The next smaller resolution tier (1080P → 720P → 480P), keeping the aspect.
fn step_down(width: u16, height: u16) -> Option<(u16, u16)> {
    let short = width.min(height);
    let target: u16 = if short > 720 { 720 } else if short > 480 { 480 } else { return None };
    let scale = |n: u16| ((u32::from(n) * u32::from(target)).div_ceil(u32::from(short)).div_ceil(16) * 16) as u16;
    Some((scale(width), scale(height)))
}

/// Estimate one clip against the budget (all sizes in MiB).
pub fn estimate(spec: &RenderSpec, vram_budget_mib: u64, ram_budget_mib: u64, weights_mib: u64) -> CostEstimate {
    let (tokens, capacity, ram_need, over) = check(spec, vram_budget_mib, ram_budget_mib, weights_mib);
    let adjustable = adjustable(spec);
    let longest = |trial: &RenderSpec| {
        (MIN_SECONDS..=MAX_SECONDS).rev().find(|&seconds| {
            let probe = RenderSpec { seconds, ..trial.clone() };
            check(&probe, vram_budget_mib, ram_budget_mib, weights_mib).3.is_none()
        })
    };
    let max_seconds = if adjustable { longest(spec) } else { None };
    let fitted = if over.is_none() || !adjustable {
        None
    } else {
        let mut trial = spec.clone();
        loop {
            if let Some(seconds) = longest(&trial) {
                break Some((seconds.min(trial.seconds.max(MIN_SECONDS)), trial.width, trial.height));
            }
            let Some((width, height)) = step_down(trial.width, trial.height) else {
                break None;
            };
            trial.width = width;
            trial.height = height;
        }
    };
    CostEstimate {
        tokens,
        capacity,
        vram_budget_mib,
        ram_budget_mib,
        weights_mib,
        ram_need_mib: ram_need,
        over,
        max_seconds,
        fitted,
        fixed_length: !adjustable,
    }
}

/// The spec the queue renders: unchanged when it fits; shortened, then smaller, when it does not.
/// Err when nothing fits without changing the model.
pub fn fit(spec: &RenderSpec, estimate: &CostEstimate) -> Result<Option<RenderSpec>, String> {
    if estimate.fits() || estimate.fixed_length {
        return Ok(None);
    }
    let (seconds, width, height) = estimate.fitted.ok_or_else(|| {
        format!(
            "Over the memory budget even at {MIN_SECONDS} s and 480P ({} of {} tokens). Raise the VRAM/RAM budget in Settings or choose a smaller model.",
            estimate.tokens, estimate.capacity
        )
    })?;
    Ok(Some(RenderSpec { seconds, width, height, ..spec.clone() }))
}

/// Short tokens for people: 118k.
pub fn short_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1000 {
        format!("{}k", n / 1000)
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Audio;

    const W5090: u64 = 32_579;
    const R128: u64 = 130_407;
    const H3: u64 = 50_000;

    fn clip(width: u16, height: u16, seconds: u16) -> RenderSpec {
        RenderSpec { width, height, seconds, fps: 24, audio: Audio::Generate, ..Default::default() }
    }

    fn on_5090(spec: &RenderSpec) -> CostEstimate {
        let (vram, ram) = limits(&MemoryBudget::Auto, spec, W5090, R128);
        estimate(spec, vram, ram, H3)
    }

    #[test]
    fn frames_match_tela() {
        assert_eq!(snap_frames(12, 24), 294);
        assert_eq!(snap_frames(15, 24), 362);
    }

    #[test]
    fn a_5090_holds_a_720p_15_second_clip_and_a_native_1080p_10_second_clip() {
        assert!(on_5090(&clip(1280, 720, 15)).fits());
        assert!(on_5090(&clip(1920, 1088, 10)).fits());
        assert!(on_5090(&clip(480, 864, 12)).fits());
    }

    #[test]
    fn a_small_budget_shortens_first_then_lowers_the_resolution() {
        let spec = clip(1280, 720, 15);
        let (vram, ram) = limits(&MemoryBudget::Fixed { vram_gib: 12, ram_gib: 64 }, &spec, W5090, R128);
        let cost = estimate(&spec, vram, ram, H3);
        assert_eq!(cost.over, Some(Overflow::Vram));
        let (seconds, width, height) = cost.fitted.unwrap();
        assert_eq!((width, height), (1280, 720));
        assert!((MIN_SECONDS..15).contains(&seconds));
        assert_eq!(cost.max_seconds, Some(seconds));
        let fitted = fit(&spec, &cost).unwrap().unwrap();
        assert!(on_budget(&fitted, vram, ram));

        let (vram, ram) = limits(&MemoryBudget::Compact, &spec, W5090, R128);
        let cost = estimate(&spec, vram, ram, 8_000);
        let (_, width, height) = cost.fitted.unwrap();
        assert!(width < 1280 && height < 720);
        assert_eq!(cost.max_seconds, None);
    }

    fn on_budget(spec: &RenderSpec, vram: u64, ram: u64) -> bool {
        estimate(spec, vram, ram, H3).fits()
    }

    #[test]
    fn nothing_fits_says_so_and_ram_counts_too() {
        let spec = clip(480, 864, 3);
        let cost = estimate(&spec, 4096, 8192, H3);
        assert!(!cost.fits());
        assert!(fit(&spec, &cost).is_err());
        let cost = estimate(&clip(480, 864, 5), 30_000, 16_384, H3);
        assert_eq!(cost.over, Some(Overflow::Ram));
    }

    #[test]
    fn an_upscale_keeps_its_length() {
        let spec = RenderSpec { mode: Mode::RelayVsr, input: Some("a.mp4".into()), ..clip(1920, 1080, 15) };
        let cost = estimate(&spec, 4096, 8192, H3);
        assert!(cost.fixed_length);
        assert_eq!(fit(&spec, &cost), Ok(None));
    }

    #[test]
    fn resolution_steps_keep_the_aspect() {
        assert_eq!(step_down(1920, 1088), Some((1280, 720)));
        assert_eq!(step_down(720, 1280), Some((480, 864)));
        assert_eq!(step_down(480, 864), None);
    }
}
