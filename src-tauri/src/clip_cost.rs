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
    let weights: u64 = engine
        .weight_files(settings, spec, Some(device))?
        .iter()
        .filter_map(|file| file.metadata().ok())
        .map(|meta| meta.len() / 1_048_576)
        .sum();
    let ram_total = crate::hardware::usage().1.map_or(0, |(_, total)| total);
    let (vram, ram) = cost::limits(&settings.budget, spec, device.total_mib, ram_total);
    Ok(cost::estimate(spec, vram, ram, weights))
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
            "a render needs at least {:.1} GiB of RAM, the budget is {:.1} GiB",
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
