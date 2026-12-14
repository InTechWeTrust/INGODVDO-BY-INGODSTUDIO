// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
pub fn validate(spec: &RenderSpec) -> Result<()> {
    validate_with_continuity(spec, false)
}

pub fn validate_with_continuity(spec: &RenderSpec, source: bool) -> Result<()> {
    validate_version(spec, VERSION)?;
    if spec.mode.is_upscale() {
        ensure!(
            !source,
            "Upscaling uses a take as input and cannot continue a shot"
        );
        ensure!(
            spec.input.as_ref().is_some_and(|value| !value.is_empty()),
            "Select a source clip"
        );
    } else {
        ensure!(
            (!spec.prompt.trim().is_empty() || !spec.options.storyboard.is_empty())
                && spec.prompt.len() <= 24_000,
            "Enter a prompt up to 24,000 UTF-8 bytes"
        );
        ensure!(spec.negative.len() <= 24_000, "Negative prompt is too long");
        ensure!(
            spec.mode != Mode::LongVideo
                || spec.options.requires_single_window()
                || spec.negative.trim().is_empty(),
            "Tela does not support negative prompts with context windows"
        );
        // Source-sized repairs are padded by the worker and cropped back after rendering.
        let alignment = if spec.mode.is_canvas_repair() { 2 } else { 16 };
        ensure!(
            (256..=4800).contains(&spec.width)
                && (256..=4800).contains(&spec.height)
                && spec.width.is_multiple_of(alignment)
                && spec.height.is_multiple_of(alignment),
            "Width and height must be multiples of {alignment} between 256 and 4800"
        );
        if !spec.still_output() {
            ensure!(spec.fps == 24, "This Tela video configuration uses 24 fps");
            ensure!(
                (2..=ingod_contracts::MAX_LONG_SECONDS).contains(&spec.seconds)
                    || (spec.mode.is_canvas_repair() && spec.seconds == 1),
                "Choose a duration of 2 seconds to 5 minutes"
            );
            ensure!(
                spec.seconds <= 15 || spec.mode == Mode::LongVideo || spec.mode.is_canvas_repair(),
                "Use long video for more than 15 seconds"
            );
        }
        ensure!(
            spec.steps.is_none_or(|steps| (1..=100).contains(&steps)),
            "Steps must be 1–100"
        );
        ensure!(spec.seed >= -1, "Seed must be -1 or non-negative");
        ensure!(
            spec.references.len() <= 16 && spec.loras.len() <= 8,
            "Too many references or LoRAs"
        );
        match spec.mode {
            Mode::ImageVideo => ensure!(
                source || spec.first_frame.is_some(),
                "Select an opening image"
            ),
            Mode::FirstLast => ensure!(
                (source || spec.first_frame.is_some()) && spec.last_frame.is_some(),
                "Select both keyframes"
            ),
            Mode::Reference => {
                ensure!(
                    !spec.references.is_empty() || !spec.options.refmods.is_empty(),
                    "Add at least one reference"
                )
            }
            Mode::CharacterSwap => ensure!(
                spec.references.iter().any(|file| is_clip(file))
                    && spec
                        .references
                        .iter()
                        .any(|file| by_extension(file, &["png", "jpg", "jpeg", "webp", "bmp"])),
                "Character swap needs a guide video and a character image"
            ),
            Mode::TalkingImage => ensure!(
                spec.references.iter().any(|file| is_image(file))
                    && spec.audio == Audio::External
                    && spec.audio_file.is_some(),
                "Select a portrait reference and an external audio file"
            ),
            Mode::Remake => ensure!(
                spec.references.iter().filter(|file| is_clip(file)).count() == 1
                    && (spec.references.iter().any(|file| is_image(file))
                        || !spec.options.refmods.is_empty()),
                "Viggle Remake needs exactly one guide video and at least one image or RefMod"
            ),
            Mode::EditStill => ensure!(spec.input.is_some(), "Select an image to edit"),
            // A FaceFix that follows a face (custom Tela driver) finds the face and makes its own mask.
            Mode::FaceFix if spec.options.face_pick.is_some() => {
                ensure!(spec.input.is_some(), "Select the take to repair")
            }
            Mode::FaceFix | Mode::Inpaint => ensure!(
                spec.input.is_some() && spec.mask.is_some(),
                "Select a source and mask"
            ),
            _ => {}
        }
        ensure!(
            !spec.still_output() || spec.audio == Audio::Silent,
            "Still images cannot have audio"
        );
        ensure!(
            !(spec.still_output() || spec.mode.is_canvas_repair())
                || (!source && spec.first_frame.is_none() && spec.last_frame.is_none()),
            "Tela cannot use continuation keyframes for a still image or FaceFix"
        );
        ensure!(
            spec.audio != Audio::External || spec.audio_file.is_some(),
            "Select an external audio file"
        );
        if spec.audio == Audio::Guide {
            ensure!(
                spec.references
                    .iter()
                    .filter(|value| is_clip(value)
                        || by_extension(value, &["wav", "mp3", "m4a", "flac", "ogg"]))
                    .count()
                    == 1,
                "Forced audio needs exactly one video or audio guide"
            );
        }
    }
    ingod_contracts::MemoryBudget::validate_job(spec).map_err(anyhow::Error::msg)?;
    options::validate(spec, source)
}

fn by_extension(file: &str, list: &[&str]) -> bool {
    Path::new(file)
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| list.iter().any(|item| item.eq_ignore_ascii_case(ext)))
}

pub(crate) fn is_clip(file: &str) -> bool {
    by_extension(file, &["mp4", "mov", "webm", "mkv", "avi"])
}
pub(crate) fn is_image(file: &str) -> bool {
    by_extension(file, &["png", "jpg", "jpeg", "webp", "bmp"])
}

pub fn frames(spec: &RenderSpec) -> u32 {
    if spec.still_output() {
        1
    } else if !spec.options.storyboard.is_empty() {
        spec.options
            .storyboard
            .iter()
            .map(|shot| snap_frames(shot.seconds, spec.fps))
            .sum()
    } else {
        snap_frames(spec.seconds, spec.fps)
    }
}

pub(crate) fn snap_frames(seconds: u16, fps: u16) -> u32 {
    ingod_contracts::cost::snap_frames(seconds, fps)
}

pub fn finish_mode(spec: &RenderSpec) -> Option<Mode> {
    spec.options.finish.map(|finish| match finish {
        Finish::RelayVsr => Mode::RelayVsr,
    })
}

pub fn native_size(spec: &RenderSpec) -> (u16, u16) {
    // The CLI accepts text before CUDA starts, but decoded H3 media requires a 32px grid.
    (spec.width.div_ceil(32) * 32, spec.height.div_ceil(32) * 32)
}

pub(super) fn validate_version(spec: &RenderSpec, version: &str) -> Result<()> {
    crate::conditioning::validate(spec)?;
    crate::latent::validate(spec, version)?;
    spec.options
        .guidance
        .validate(spec, version)
        .map_err(anyhow::Error::msg)?;
    native::validate(spec, version)?;
    validate_upscale_version(spec, version)
}
