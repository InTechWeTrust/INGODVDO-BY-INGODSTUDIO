// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::RefCache;

use super::models::valid_model_name as model_name;
pub(super) fn validate(spec: &RenderSpec, version: &str) -> Result<()> {
    let o = &spec.options;
    let n = &o.native;
    if n.is_default() {
        return Ok(());
    }
    ensure!(
        crate::at_least(version, "0.5.20"),
        "Choose Tela 0.5.20 or newer for native controls"
    );
    ensure!(
        !spec.mode.is_upscale() && !o.warm,
        "Native controls require a standalone generation without Model Standby"
    );
    ensure!(n.dials.len() <= 8, "Choose up to eight dials");
    for d in &n.dials {
        ensure!(
            model_name(&d.file) && d.strength.is_finite() && (-10.0..=10.0).contains(&d.strength),
            "Choose a valid dial and strength between -10 and 10"
        );
    }
    if let Some(c) = &n.control {
        ensure!(
            model_name(&c.file) && (is_image(&c.source) || is_clip(&c.source)),
            "Select a ControlNet model and a pose, depth or edge image/video"
        );
        ensure!(
            (0.0..=2.0).contains(&c.strength)
                && (0.0..=1.0).contains(&c.start)
                && (0.0..=1.0).contains(&c.end)
                && c.start < c.end,
            "Check ControlNet strength (0–2) and interval (0 ≤ start < end ≤ 1)"
        );
        ensure!(
            matches!(
                spec.mode,
                Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast | Mode::Reference
            ) && spec.input.is_none()
                && o.storyboard.is_empty()
                && o.window.frames.unwrap_or_default() == 0
                && o.dwd_adapter.is_none()
                && n.step_cache.is_none()
                && matches!(o.ref_cache, None | Some(RefCache::Off))
                && o.loras
                    .iter()
                    .all(|v| v.merge != Some(ingod_contracts::LoraMerge::Reference)),
            "ControlNet requires single-pass T2V, I2V, FL2VA or reference mode without windows, DWD, reference LoRA or caching"
        );
    }
    Ok(())
}

impl Tela {
    pub(super) fn native_args(
        &self,
        spec: &RenderSpec,
        mut cmd: Option<&mut Command>,
    ) -> Result<()> {
        let n = &spec.options.native;
        for d in &n.dials {
            let mut path = self.model_file("dials", &d.file)?.into_os_string();
            path.push(format!(":{}", d.strength));
            if d.hold {
                path.push(":hold");
            }
            if let Some(c) = cmd.as_mut() {
                c.arg("--dial").arg(path);
            }
        }
        if let Some(control) = &n.control {
            let mut model = self
                .model_file("model_patches", &control.file)?
                .into_os_string();
            let source = self.input(&control.source)?;
            model.push(format!(
                ":{}:{}:{}",
                control.strength, control.start, control.end
            ));
            if let Some(c) = cmd.as_mut() {
                c.arg("--controlnet")
                    .arg(model)
                    .arg("--control")
                    .arg(source);
                if spec.options.ref_cache.is_none() {
                    c.args(["--ref-cache", "off"]);
                }
            }
        }
        if let Some(c) = cmd {
            for (key, flag) in [
                ("--spark-reblock-reuse", n.spark_reblock),
                ("--swiglu-quant", n.swiglu_quant),
            ] {
                if let Some(on) = flag {
                    c.args([key, if on { "on" } else { "off" }]);
                }
            }
            if let Some(cache) = n.step_cache {
                c.args(["--step-cache", cache.as_str()]);
            }
        }
        Ok(())
    }
}
