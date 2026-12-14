// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::MemoryBudget;
use serde_json::{Value, json};

/// Plan without a desktop, GPU enumeration, workers, filesystem writes or process launch.
pub fn dry_run(
    spec: &RenderSpec,
    budget: &MemoryBudget,
    total_mib: u64,
    binary: Option<&str>,
) -> Result<Value> {
    let spec = budget.apply(spec, total_mib).map_err(anyhow::Error::msg)?;
    validate(&spec)?;
    let version = match binary {
        Some(path) => verified_release(path)?.1,
        None => VERSION,
    };
    validate_version(&spec, version)?;
    let from_input = spec.mode.is_upscale() || spec.mode.is_canvas_repair();
    let custom = spec.options.latent.as_ref();
    let scale = if custom.is_some_and(|l| l.size.is_some()) {
        Value::Null
    } else if let Some(scale) = custom.and_then(|l| l.scale) {
        json!(scale)
    } else {
        json!(upscale_scale(&spec))
    };
    Ok(json!({
        "dry_run":true,"version":version,"binary_verified":binary.is_some(),"gpu_used":false,
        "transport": if spec.options.warm {"serve"} else {"cli"},
        "scale":scale, "latent_target":latent_target(&spec), "plato_key":spec.options.plato_key, "live_preview":spec.options.live_preview, "ref_tokens":conditioning::ref_token_arg(&spec.options.ref_tokens), "mode":spec.mode,"vram_gib":spec.vram_gib,"ram_gib":spec.ram_gib,
        "native_size":(!from_input).then(||native_size(&spec)),
        "frames":(!from_input).then(||frames(&spec)),
        "models_checked":false,"media_checked":false,
    }))
}
