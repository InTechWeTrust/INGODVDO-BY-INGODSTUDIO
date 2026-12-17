// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::Tela;
use anyhow::{Result, ensure};
use ingod_contracts::{RenderSpec, Upscaler};
use std::ffi::OsString;

pub fn upscale_scale(spec: &RenderSpec) -> u64 {
    if spec.options.latent.is_some() {
        return 2;
    }
    spec.upscale_profile().map_or(1, Upscaler::scale)
}

pub(super) fn validate(spec: &RenderSpec) -> Result<()> {
    ensure!(
        !spec.mode.is_upscale() || spec.options.finish.is_none(),
        "Standalone upscaling cannot include a second finish"
    );
    if let Some(profile) = spec.options.upscaler {
        ensure!(
            Some(profile.family()) == spec.upscale_family(),
            "Choose a matching upscaler for this mode or finish"
        );
    }
    Ok(())
}

pub fn validate_upscale_version(spec: &RenderSpec, version: &str) -> Result<()> {
    validate(spec)?;
    ensure!(
        spec.upscale_profile() != Some(Upscaler::RelayX4) || crate::at_least(version, "0.5.20"),
        "RelayVSR ×4 requires Tela 0.5.20 or newer"
    );
    Ok(())
}

type Candidates = &'static [&'static str];

fn filenames(profile: Upscaler) -> (Candidates, Candidates) {
    match profile {
        Upscaler::RelayX2 => (
            &["relayvsr_x2_lightx2v_int8_convrot.safetensors"],
            &["relayvsr_flash_vae_x2_fp32.safetensors"],
        ),
        Upscaler::RelayX4 => (
            &[
                "relayvsr_x4_int8_convrot.safetensors",
                "relayvsr_x4_lightx2v_int8_convrot.safetensors",
                "relayvsr_x4_lightx2v_bf16.safetensors",
                "relayvsr_x4_lightx2v_fp16.safetensors",
            ],
            &[
                "relayvsr_flash_vae_x4_fp32.safetensors",
                "relayvsr_flash_vae_x4_bf16.safetensors",
                "relayvsr_flash_vae_x4_fp16.safetensors",
            ],
        ),
    }
}

impl Tela {
    pub(super) fn upscale_argument(&self, spec: &RenderSpec) -> Result<Option<OsString>> {
        validate_upscale_version(spec, self.version)?;
        let Some(profile) = spec.upscale_profile() else {
            return Ok(None);
        };
        let (models, decoders) = filenames(profile);
        let mut arg = self
            .models_present("diffusion_models", models)?
            .into_os_string();
        arg.push(format!(":x{}:vae=", profile.scale()));
        arg.push(self.models_present("vae", decoders)?);
        Ok(Some(arg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::{Finish, Mode, RenderSpec, Upscaler};

    fn standalone(mode: Mode) -> RenderSpec {
        RenderSpec {
            mode,
            input: Some("source.mp4".into()),
            ..Default::default()
        }
    }

    #[test]
    fn legacy_and_explicit_profiles_have_the_correct_scale() -> Result<()> {
        let mut spec: RenderSpec =
            serde_json::from_str(r#"{"mode":"relay_vsr","input":"take.mp4","options":{}}"#)?;
        assert_eq!(upscale_scale(&spec), 2);
        assert!(!serde_json::to_string(&spec)?.contains("upscaler"));
        validate_upscale_version(&spec, "0.5.19")?;
        spec.options.upscaler = Some(Upscaler::RelayX4);
        crate::options::validate(&spec, false)?;
        assert_eq!(upscale_scale(&spec), 4);
        assert!(validate_upscale_version(&spec, "0.5.19").is_err());
        validate_upscale_version(&spec, "0.5.20")?;
        validate_upscale_version(&spec, "0.5.23")?;
        let mut generated = RenderSpec::default();
        assert_eq!(upscale_scale(&generated), 1);
        generated.options.finish = Some(Finish::RelayVsr);
        assert_eq!(upscale_scale(&generated), 2);
        generated.options.upscaler = Some(Upscaler::RelayX4);
        assert_eq!(upscale_scale(&generated), 4);
        generated.options.upscaler = Some(Upscaler::RelayX2);
        validate(&generated)?;
        assert_eq!(upscale_scale(&generated), 2);
        Ok(())
    }

    #[test]
    fn rejects_orphan_mismatched_and_nested_profiles() {
        let mut spec = standalone(Mode::RelayVsr);
        spec.options.upscaler = Some(Upscaler::RelayX4);
        validate(&spec).unwrap();
        spec.options.finish = Some(Finish::RelayVsr);
        assert!(validate(&spec).is_err());
        spec.options.finish = None;
        spec.mode = Mode::TextVideo;
        assert!(validate(&spec).is_err());
    }

    #[test]
    fn matches_decoder_scale_and_sharp_checkpoint() {
        assert_eq!(serde_json::json!(Upscaler::RelayX2), "relay_x2");
        assert_eq!(serde_json::json!(Upscaler::RelayX4), "relay_x4");
        let (models, decoder) = filenames(Upscaler::RelayX4);
        assert!(models.iter().all(|file| file.contains("_x4_")));
        assert!(decoder.iter().all(|file| file.contains("_x4_")));
        let (models, decoder) = filenames(Upscaler::RelayX2);
        assert!(models.iter().all(|file| file.contains("_x2_")));
        assert!(decoder.iter().all(|file| file.contains("_x2_")));
    }

    #[test]
    fn checked_native_argument_uses_selected_pair_for_both_job_types() -> Result<()> {
        use std::fs;
        let root = std::env::temp_dir().join(format!("ingod-scale-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root)?;
        let models = dunce::canonicalize(&root)?;
        let engine = Tela {
            models,
            version: "0.5.20",
            binary: Default::default(),
            launcher: Default::default(),
            cache: Default::default(),
            data: Default::default(),
            temp: Default::default(),
            inputs: Vec::new(),
            codecs: Vec::new(),
        };
        let weights = engine.models.join("diffusion_models");
        let vaes = engine.models.join("vae");
        fs::create_dir(&weights)?;
        fs::create_dir(&vaes)?;
        for choice in Upscaler::ALL {
            let (names, decoders) = filenames(choice);
            let weight = weights.join(names[0]);
            let vae = vaes.join(decoders[0]);
            let mut spec = RenderSpec::default();
            spec.options.warm = true;
            spec.select_upscaler(Some(choice));
            assert!(!spec.options.warm);
            assert!(engine.upscale_argument(&spec).is_err());
            fs::write(&weight, b"cpu fixture")?;
            assert!(engine.upscale_argument(&spec).is_err());
            fs::write(&vae, b"cpu fixture")?;
            let expected = format!(
                "{}:x{}:vae={}",
                weight.display(),
                choice.scale(),
                vae.display()
            );
            assert_eq!(
                engine.upscale_argument(&spec)?,
                Some(expected.clone().into())
            );
            spec.select_upscaler(None);
            assert_eq!(engine.upscale_argument(&spec)?, None);
            let mut spec = standalone(match choice.family() {
                Finish::RelayVsr => Mode::RelayVsr,
            });
            spec.select_upscaler(Some(choice));
            assert_eq!(spec.options.finish, None);
            assert_eq!(engine.upscale_argument(&spec)?, Some(expected.into()));
            fs::remove_file(weight)?;
            fs::remove_file(vae)?;
        }
        fs::remove_dir(weights)?;
        fs::remove_dir(vaes)?;
        fs::remove_dir(root)?;
        Ok(())
    }
}
