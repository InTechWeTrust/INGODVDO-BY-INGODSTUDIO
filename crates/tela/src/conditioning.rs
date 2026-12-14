// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Validate cross-model controls on CPU before a render reserves the device.
use super::*;
use ingod_contracts::{LoraMerge, RefTokenMode, RefTokens};
use std::io::Read;

#[cfg(test)]
mod tests;

pub(super) fn validate(spec: &RenderSpec) -> Result<()> {
    let options = &spec.options;
    if let Some(key) = &options.plato_key {
        ensure!(
            models::valid_model_name(key),
            "Select a Plato key in plato_keys"
        );
        ensure!(
            options
                .text_encoder
                .as_deref()
                .is_some_and(models::valid_encoder_name),
            "Select an explicit small Qwen3-VL text encoder with its matching Plato key"
        );
    }
    let r = &options.ref_tokens;
    if r.is_default() {
        return Ok(());
    }
    ensure!(
        r.drop.is_none_or(|v| v > 0.0 && v < 1.0),
        "Reference drop must be strictly between 0 and 1"
    );
    ensure!(
        r.sigma.is_none_or(|v| (0.0..=1.0).contains(&v)),
        "PCRG sigma must be 0–1"
    );
    let videos = spec
        .references
        .iter()
        .filter(|f| validation::is_clip(f))
        .count();
    let has_guide = spec.references.iter().enumerate().any(|(i, f)| {
        validation::is_clip(f)
            && !options
                .guidance
                .references
                .get(i)
                .is_some_and(|r| r.prompt_only)
    });
    ensure!(
        has_guide,
        "Token reduction requires a video guide that is not prompt-only"
    );
    if options
        .latent
        .as_ref()
        .and_then(|l| l.total_steps())
        .is_none()
    {
        let (window, _) = super::options::window_sizes(spec);
        ensure!(
            window.is_some_and(|size| size > 0 && size >= super::options::pass_frames(spec)),
            "Reference reduction on video requires one window. Leave the size blank for a full pass"
        );
    }
    if let Some(mask) = &r.mask {
        ensure!(
            videos == 1 && has_guide && (validation::is_image(mask) || validation::is_clip(mask)),
            "Reference keep-mask needs exactly one reference video and a valid mask"
        );
    }
    match r.mode {
        RefTokenMode::Full => ensure!(
            r.mask.is_none()
                && r.drop.is_none()
                && r.sigma.is_none()
                && !r.threshold
                && r.vlm_drop.is_none(),
            "Full mode cannot set pruning parameters"
        ),
        RefTokenMode::Codec => {
            ensure!(
                !r.threshold || r.drop.is_none(),
                "Codec threshold and a fixed drop rate are mutually exclusive"
            );
            ensure!(r.sigma.is_none(), "Only PCRG accepts sigma");
            ensure!(
                options
                    .loras
                    .iter()
                    .any(|l| l.merge == Some(LoraMerge::Reference)
                        && l.strength > 0.0
                        && l.file.to_ascii_lowercase().contains("codecopsd")),
                "Codec needs the CodecOPSD LoRA with merge mode ref"
            );
        }
        RefTokenMode::Pcrg => {
            ensure!(
                !r.threshold && r.vlm_drop.is_none(),
                "PCRG does not accept Codec options"
            );
            ensure!(
                videos == 1
                    && has_guide
                    && spec.mode != Mode::Remake
                    && options.native.control.is_none(),
                "PCRG requires one non-prompt-only video reference without ControlNet or Remake"
            );
        }
    }
    Ok(())
}

pub(super) fn ref_token_arg(r: &RefTokens) -> String {
    match r.mode {
        RefTokenMode::Full => "full".into(),
        RefTokenMode::Codec if r.threshold => "codec:threshold".into(),
        RefTokenMode::Codec => format!("codec:{}", r.drop.unwrap_or(0.7)),
        RefTokenMode::Pcrg => format!("pcrg:{}:{}", r.drop.unwrap_or(0.7), r.sigma.unwrap_or(0.4)),
    }
}

impl Tela {
    pub(super) fn conditioning(
        &self,
        spec: &RenderSpec,
        mut cmd: Option<&mut Command>,
    ) -> Result<()> {
        let o = &spec.options;
        if let Some(key) = &o.plato_key {
            let key = self.model_file("plato_keys", key)?;
            let (_, encoder) = models::resolve_encoder(
                &self.models,
                o.text_encoder
                    .as_deref()
                    .context("Choose a donor encoder")?,
            )?;
            check_dimensions(&header(&key)?, &header(&encoder)?)?;
            if let Some(c) = cmd.as_mut() {
                c.arg("--plato-key").arg(key);
            }
        }
        if let Some(path) = &o.ref_tokens.mask {
            let mask = self.input(path)?;
            if let Some(c) = cmd.as_mut() {
                c.arg("--ref-mask").arg(mask);
            }
        }
        if let Some(c) = cmd
            && !o.ref_tokens.is_default()
        {
            c.arg("--ref-tokens").arg(ref_token_arg(&o.ref_tokens));
            if let Some(v) = o.ref_tokens.vlm_drop {
                c.args(["--ref-vlm-drop", if v { "on" } else { "off" }]);
            }
        }
        Ok(())
    }
}

fn header(path: &Path) -> Result<serde_json::Value> {
    let mut source = File::open(path)?;
    let mut size = [0u8; 8];
    source
        .read_exact(&mut size)
        .context("Missing safetensors header")?;
    let size = u64::from_le_bytes(size);
    ensure!(
        (2..=16 * 1024 * 1024).contains(&size) && size + 8 <= source.metadata()?.len(),
        "Invalid safetensors header length"
    );
    serde_json::from_reader(source.take(size)).context("Invalid safetensors metadata")
}

fn check_dimensions(key: &serde_json::Value, encoder: &serde_json::Value) -> Result<()> {
    let tensors = encoder.as_object().context("Invalid text encoder")?;
    let hidden = tensors
        .iter()
        .find_map(|(name, tensor)| {
            let dims = tensor["shape"].as_array()?;
            if name.ends_with("input_layernorm.weight")
                && !name.contains("visual")
                && dims.len() == 1
            {
                dims[0].as_u64()
            } else if name.ends_with("embed_tokens.weight") && dims.len() == 2 {
                dims[1].as_u64()
            } else {
                None
            }
        })
        .context("Cannot identify the Qwen3-VL encoder width")?;
    ensure!(
        hidden > 0 && hidden < 5120,
        "Choose a smaller Qwen3-VL donor encoder"
    );
    let matches = |name: &str, dims: &[u64]| key[name]["shape"] == serde_json::json!(dims);
    let standard = matches("weight", &[5120, hidden])
        && matches("mu_x", &[hidden])
        && matches("mu_y", &[5120]);
    let rotated = matches("R", &[hidden, 5120])
        && matches("donor_mean", &[hidden])
        && matches("target_mean", &[5120]);
    ensure!(
        standard || rotated,
        "Plato key must map encoder width {hidden} to H3 width 5120"
    );
    Ok(())
}
