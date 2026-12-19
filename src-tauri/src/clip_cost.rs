// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The memory budget of a clip in tokens (see `ingod_contracts::cost`): shown on the generate page,
//! told to GODO, and kept by the queue, which shortens a clip, then lowers its resolution, rather
//! than render over budget.

use crate::{
    commands::{Reply, blocking},
    desktop::Desktop,
};
use anyhow::{Context, Result};
use ingod_contracts::{
    Device, Id, RenderSpec, Settings,
    cost::{self, CostEstimate, Overflow},
};
use tauri::State;

/// Estimate a clip on `device`, or on the first enabled GPU.
pub fn estimate(
    desktop: &Desktop,
    settings: &Settings,
    spec: &RenderSpec,
    device: Option<&Device>,
) -> Result<CostEstimate> {
    let engine = desktop.tela(settings)?;
    let devices;
    let device = match device {
        Some(device) => device,
        None => {
            devices = ingod_tela::configured_devices(settings);
            devices
                .iter()
                .find(|d| d.enabled)
                .or(devices.first())
                .context("No NVIDIA GPU found")?
        }
    };
    let files = engine.weight_files(settings, spec, Some(device))?;
    let mut weights = Vec::with_capacity(files.len());
    for file in &files {
        let bytes = file.metadata().with_context(|| format!("Cannot size {}", file.display()))?.len();
        weights.push((file.file_name().and_then(|n| n.to_str()).unwrap_or(""), bytes.div_ceil(1_048_576)));
    }
    let ram_total = crate::hardware::usage().1.map_or(0, |(_, total)| total);
    let (vram, ram) = cost::limits(&settings.budget, spec, device.total_mib, ram_total);
    Ok(estimate_weights(spec, vram, ram, &weights))
}

// Tela 0.5.20 maps the INT4 text encoder, then evicts it before diffusion.
// Count both VAEs and all LoRAs with the denoiser. Keep the full size for
// the UI, and use the peak phase throughout fitting, including shorter clips.
fn estimate_weights(
    spec: &RenderSpec,
    vram: u64,
    ram: u64,
    files: &[(&str, u64)],
) -> CostEstimate {
    let total = files.iter().map(|(_, size)| *size).sum::<u64>();
    let peak = match files {
        [("minimax-h3-fl2va-int4.safetensors", _),
         ("qwen3vl_32b_minimax_h3_int4.safetensors", encoder), ..]
            if spec.mode == ingod_contracts::Mode::TextVideo
                && !spec.still_output()
                && spec.options.dwd_adapter.is_none()
                && matches!(spec.options.precision, None | Some(ingod_contracts::Precision::W4a8)) =>
        {
            (*encoder).max(total - *encoder)
        }
        _ => total,
    };
    let mut result = cost::estimate(spec, vram, ram, peak);
    result.weights_mib = total;
    result
}

/// One line for GODO and the CLI when a clip is over budget.
pub fn advice(estimate: &CostEstimate, spec: &RenderSpec) -> Option<String> {
    let over = estimate.over?;
    let what = match over {
        Overflow::Vram => format!(
            "{} of {} tokens (VRAM {:.0} GiB)",
            cost::short_tokens(estimate.tokens),
            cost::short_tokens(estimate.capacity),
            estimate.vram_budget_mib as f64 / 1024.0
        ),
        Overflow::Ram => format!(
            "model files need {:.0} GiB of RAM, the budget is {:.0} GiB",
            estimate.ram_need_mib as f64 / 1024.0,
            estimate.ram_budget_mib as f64 / 1024.0
        ),
    };
    let then = if estimate.fixed_length {
        "Its length cannot change; raise the VRAM/RAM budget in Settings.".to_owned()
    } else {
        match (estimate.max_seconds, estimate.fitted) {
            (Some(max), _) => format!(
                "At {}×{} it fits up to {max} s; rendered as is, the queue makes it {max} s.",
                spec.width, spec.height
            ),
            (None, Some((seconds, width, height))) => format!(
                "Even {} s does not fit at {}×{}; rendered as is, the queue makes it {seconds} s at {width}×{height}.",
                cost::MIN_SECONDS,
                spec.width,
                spec.height
            ),
            (None, None) => format!(
                "Nothing fits with this model, even {} s at 480P; it will not render. Raise the budget in Settings.",
                cost::MIN_SECONDS
            ),
        }
    };
    Some(format!("Over the memory budget: {what}. {then}"))
}

/// The budget of every clip in `shots` that is over it, one line each.
pub fn over_budget(desktop: &Desktop, shots: &[Id]) -> Option<String> {
    let settings = desktop.settings().ok()?;
    let lines: Vec<String> = shots
        .iter()
        .filter_map(|&shot| {
            let spec = desktop.db(|s| s.shot_spec(shot)).ok()?;
            let estimate = estimate(desktop, &settings, &spec, None).ok()?;
            advice(&estimate, &spec).map(|text| format!("Clip {shot}: {text}"))
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

#[tauri::command]
pub async fn clip_cost(desktop: State<'_, Desktop>, spec: RenderSpec) -> Reply<CostEstimate> {
    let desktop = desktop.inner().clone();
    blocking(move || estimate(&desktop, &desktop.settings()?, &spec, None)).await
}


#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &[(&str, u64)] = &[
        ("minimax-h3-fl2va-int4.safetensors", 11231),
        ("qwen3vl_32b_minimax_h3_int4.safetensors", 14044),
        ("pika", 1866),
        ("video", 2681),
        ("audio", 578),
    ];

    #[test]
    fn streamed_int4_fits_laptop_and_respects_both_caps() {
        let spec = RenderSpec { width: 864, height: 480, seconds: 3, ..Default::default() };
        let (v, r) = cost::limits(&ingod_contracts::MemoryBudget::Auto, &spec, 8188, 31959);
        let result = estimate_weights(&spec, v, r, FILES);
        assert_eq!(result.weights_mib, 30400);
        assert_eq!(result.ram_need_mib, cost::estimate(&spec, v, r, 16356).ram_need_mib);
        assert_eq!(cost::fit(&spec, &result), Ok(None));
        assert!(result.fits());
        assert_eq!(estimate_weights(&spec, v, 8192, FILES).over, Some(Overflow::Ram));
        assert_eq!(estimate_weights(&spec, 3072, r, FILES).over, Some(Overflow::Vram));
        let mut other = FILES.to_vec();
        other[1].0 = "other.safetensors";
        assert_eq!(estimate_weights(&spec, v, r, &other), cost::estimate(&spec, v, r, 30400));
    }

    #[test]
    fn encoder_can_be_the_larger_phase() {
        let spec = RenderSpec::default();
        let result = estimate_weights(&spec, 6144, 20000, &FILES[..2]);
        assert_eq!(result.ram_need_mib, cost::estimate(&spec, 6144, 20000, 14044).ram_need_mib);
    }
}
