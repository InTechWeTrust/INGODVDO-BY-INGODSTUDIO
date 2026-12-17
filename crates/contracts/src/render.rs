// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use serde::{Deserialize, Serialize};

#[path = "latent.rs"]
mod latent;
pub use latent::{LatentMode, LatentUpscaler};

#[path = "upscale.rs"]
mod upscale;
pub use upscale::Upscaler;

/// The face a FaceFix follows through the clip.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FacePick {
    #[default]
    Largest,
    Smallest,
}

impl FacePick {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Largest => "largest",
            Self::Smallest => "smallest",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderOptions {
    /// On unless turned off: Tela's frames show in the studio while it renders.
    #[serde(skip_serializing_if = "is_true")]
    pub live_preview: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plato_key: Option<String>,
    #[serde(skip_serializing_if = "RefTokens::is_default")]
    pub ref_tokens: RefTokens,
    #[serde(skip_serializing_if = "crate::NativeOptions::is_default")]
    pub native: crate::NativeOptions,
    #[serde(alias = "checkpoint")]
    pub model: Option<String>,
    pub text_encoder: Option<String>,
    pub image_vae: Option<String>,
    pub precision: Option<Precision>,
    pub sampler: Option<Sampler>,
    pub cfg: Option<f32>,
    pub shift: Option<[f32; 2]>,
    pub spark: Option<bool>,
    pub ref_cache: Option<RefCache>,
    pub crf: Option<u8>,
    pub pixel_format: Option<PixelFormat>,
    pub cuda_graph: Option<Toggle>,
    pub window: WindowOptions,
    pub loras: Vec<Lora>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_lora: bool,
    pub refmods: Vec<RefMod>,
    #[serde(skip_serializing_if = "crate::Guidance::is_default")]
    pub guidance: crate::Guidance,
    pub ref_windows: Vec<Option<String>>,
    pub frame_pins: Vec<Option<u32>>,
    pub keyframe_until: Option<f32>,
    pub mask: MaskOptions,
    /// FaceFix: which face the custom Tela driver tracks (the largest when not set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face_pick: Option<FacePick>,
    pub dwd_adapter: Option<String>,
    pub storyboard: Vec<StoryboardShot>,
    pub finish: Option<Finish>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upscaler: Option<Upscaler>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latent: Option<LatentUpscaler>,
    pub warm: bool,
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            live_preview: true,
            plato_key: Default::default(),
            ref_tokens: Default::default(),
            native: Default::default(),
            model: Default::default(),
            text_encoder: Default::default(),
            image_vae: Default::default(),
            precision: Default::default(),
            sampler: Default::default(),
            cfg: Default::default(),
            shift: Default::default(),
            spark: Default::default(),
            ref_cache: Default::default(),
            crf: Default::default(),
            pixel_format: Default::default(),
            cuda_graph: Default::default(),
            window: Default::default(),
            loras: Default::default(),
            no_lora: Default::default(),
            refmods: Default::default(),
            guidance: Default::default(),
            ref_windows: Default::default(),
            frame_pins: Default::default(),
            keyframe_until: Default::default(),
            mask: Default::default(),
            face_pick: Default::default(),
            dwd_adapter: Default::default(),
            storyboard: Default::default(),
            finish: Default::default(),
            upscaler: Default::default(),
            latent: Default::default(),
            warm: Default::default(),
        }
    }
}

impl RenderOptions {
    /// Tela cannot split these jobs across multiple context windows.
    pub fn requires_single_window(&self) -> bool {
        !self.ref_tokens.is_default()
            || self.latent.as_ref().and_then(|l| l.total_steps()).is_some()
    }

    // Studio submission, mode changes and backend validation share this allowlist.
    pub fn standalone(&self) -> Self {
        Self {
            live_preview: self.live_preview,
            crf: self.crf,
            pixel_format: self.pixel_format,
            upscaler: self.upscaler,
            ..Default::default()
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefTokenMode {
    #[default]
    Full,
    Codec,
    Pcrg,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RefTokens {
    pub mode: RefTokenMode,
    pub drop: Option<f32>,
    pub sigma: Option<f32>,
    pub threshold: bool,
    pub vlm_drop: Option<bool>,
    pub mask: Option<String>,
}

impl RefTokens {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowOptions {
    pub frames: Option<u32>,
    pub overlap: Option<u32>,
    pub blend: Option<WindowBlend>,
    pub rope: Option<WindowRope>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct MaskOptions {
    pub denoise: Option<f32>,
    pub feather: u16,
    pub grow: u16,
    pub invert: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Lora {
    pub file: String,
    pub strength: f32,
    pub merge: Option<LoraMerge>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefMod {
    pub file: String,
    pub strength: f32,
    pub copies: u8,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StoryboardShot {
    pub prompt: String,
    pub seconds: u16,
}

// These spellings are the pinned Tela CLI contract.
macro_rules! tela_values {
    ($name:ident { $($variant:ident => $value:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
        pub enum $name {
            $(#[serde(rename = $value)] $variant),+
        }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
        }
    };
}

tela_values!(Precision {
    Int8 => "int8", Bf16 => "bf16", W4a8 => "w4a8", Nvfp4 => "nvfp4", Nvfp4a8 => "nvfp4a8",
});
tela_values!(Sampler {
    Lcm => "lcm", Euler => "euler", Piflow => "piflow", ResMultistep => "res_multistep",
    Res2s => "res_2s", ErSde => "er_sde", EulerAncestral => "euler_ancestral",
    Dpmpp2m => "dpmpp_2m", Dpmpp2mSde => "dpmpp_2m_sde", Dpmpp3mSde => "dpmpp_3m_sde",
});
tela_values!(RefCache { Auto => "auto", Dna => "dna", Off => "off" });
tela_values!(PixelFormat { Yuv420p => "yuv420p", Yuv444p => "yuv444p" });
tela_values!(Toggle { Auto => "auto", On => "on", Off => "off" });
tela_values!(WindowBlend { Auto => "auto", Average => "average", Pin => "pin", Warmup => "warmup" });
tela_values!(WindowRope { Local => "local", Global => "global" });
tela_values!(LoraMerge { Fold => "fold", Branch => "branch", Reference => "ref" });
/// The upscale step after a render. Only RelayVSR remains; SeedVR2 was removed in 1.0.0 and
/// older records that used it read as RelayVSR.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Finish {
    #[serde(rename = "relay_vsr", alias = "seed_vr2")]
    RelayVsr,
}
impl Finish {
    pub const ALL: &'static [Self] = &[Self::RelayVsr];
    pub const fn as_str(self) -> &'static str {
        "relay_vsr"
    }
}

/// A main (diffusion) model the app offers by name: Tela's standard MiniMax H3 files and the
/// DMAD-PDMD bakes (the Hybrid merge, and merges such as 10ErosMax Sulphur that bake DMAD-PDMD in),
/// which Tela runs as they are. Other merges (PRISM Flex and the like) need converting for Tela
/// first, and RelayVSR is an upscaler, so neither is listed.
pub fn offered_main_model(file: &str) -> bool {
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file).to_ascii_lowercase();
    name.ends_with(".safetensors")
        && !name.contains("relayvsr")
        && (name.contains("dmad")
            || is_eros_turbo(&name)
            || (!name.contains("prism") && (name.starts_with("minimax_h3_") || name.starts_with("viggle_remake"))))
}

/// 10ErosMax 8-step Turbo v1.0 (TenStrip): an FL2VA hybrid that also takes references, run as it is.
fn is_eros_turbo(name: &str) -> bool {
    name.starts_with("10eros_max_8stepturbo_v1")
}

/// True for a DMAD-PDMD bake: distilled for 8 Euler steps at CFG 1, shift 12/3, Spark attention.
pub fn is_dmad_model(file: &str) -> bool {
    file.rsplit(['\\', '/']).next().unwrap_or(file).to_ascii_lowercase().contains("dmad")
}

/// Fill in the settings the clip's main model was made for, where the clip sets none: a
/// DMAD-PDMD bake and 10ErosMax 8-step Turbo run their authors' recipe (8 steps, Euler, CFG 1,
/// shift 12/3, Spark on).
/// Returns true when anything changed.
pub fn apply_model_recipe(spec: &mut crate::RenderSpec) -> bool {
    let eight_steps = spec.options.model.as_deref().is_some_and(|file| {
        is_dmad_model(file) || is_eros_turbo(&file.rsplit(['\\', '/']).next().unwrap_or(file).to_ascii_lowercase())
    });
    if !eight_steps || spec.options.dwd_adapter.is_some() {
        return false;
    }
    let before = spec.clone();
    let options = &mut spec.options;
    spec.steps.get_or_insert(8);
    options.sampler.get_or_insert(Sampler::Euler);
    options.cfg.get_or_insert(1.0);
    options.shift.get_or_insert([12.0, 3.0]);
    options.spark.get_or_insert(true);
    *spec != before
}

/// A short name for a main model file: "H3 FL2VA · INT8", "H3 Hybrid DMAD-PDMD · INT8".
pub fn main_model_label(file: &str) -> String {
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file).to_ascii_lowercase();
    let kind = if is_eros_turbo(&name) {
        "10ErosMax 8-step Turbo v1.0"
    } else if name.contains("dmad") && (name.contains("sulphur") || name.contains("eros")) {
        "10ErosMax Sulphur DMAD-PDMD"
    } else if name.contains("dmad") {
        "H3 Hybrid DMAD-PDMD"
    } else if name.contains("fl2va") {
        "H3 FL2VA"
    } else if name.contains("ref2va") {
        "H3 Ref2VA"
    } else if name.contains("h3_image") {
        "H3 Image"
    } else if name.contains("viggle") {
        "Viggle Remake"
    } else {
        return file.rsplit(['\\', '/']).next().unwrap_or(file).trim_end_matches(".safetensors").to_owned();
    };
    let precision = ["nvfp4", "int4", "int8", "fp8", "bf16", "fp16"]
        .into_iter()
        .find(|p| name.contains(&format!("-{p}")) || name.contains(&format!("_{p}.")))
        .or_else(|| ["nvfp4", "int4", "int8", "fp8", "bf16", "fp16"].into_iter().find(|p| name.contains(p)))
        .unwrap_or("");
    if precision.is_empty() { kind.to_owned() } else { format!("{kind} · {}", precision.to_ascii_uppercase()) }
}

#[cfg(test)]
mod main_model_tests {
    use super::*;

    #[test]
    fn only_tela_standard_and_dmad_pdmd_are_offered() {
        for (file, offered, label) in [
            ("minimax_h3_fl2va_pruned_int8_convrot.safetensors", true, "H3 FL2VA · INT8"),
            ("minimax_h3_fl2va_pruned_int8_convrot-int4.safetensors", true, "H3 FL2VA · INT4"),
            ("minimax_h3_fl2va_pruned_int8_convrot-nvfp4.safetensors", true, "H3 FL2VA · NVFP4"),
            ("minimax_h3_ref2va_pruned_int8_convrot.safetensors", true, "H3 Ref2VA · INT8"),
            ("minimax_h3_image_pruned_int8_convrot.safetensors", true, "H3 Image · INT8"),
            ("viggle_remake_swap_pruned_int8_convrot.safetensors", true, "Viggle Remake · INT8"),
            ("Minimax-H3-Hybrid-DMAD-PDMD_int8.safetensors", true, "H3 Hybrid DMAD-PDMD · INT8"),
            ("10Eros_Max_SingularityV2_PRISM2_PikaFlex_0.85_int8HQ.safetensors", false, ""),
            ("10Eros_Max_8stepTurbo_v1.0_ref2va_orthfix_int8.safetensors", true, "10ErosMax 8-step Turbo v1.0 · INT8"),
            ("10Eros_Max_raw_v1.0_ref2va_int8.safetensors", false, ""),
            (
                "Sulphur3_10ErosMax_SingularityV2_TriPRISM_dmad_pdmd_realism_int8_convrot.safetensors",
                true,
                "10ErosMax Sulphur DMAD-PDMD · INT8",
            ),
            ("relayvsr_x2_lightx2v_int8_convrot.safetensors", false, ""),
        ] {
            assert_eq!(offered_main_model(file), offered, "{file}");
            if offered {
                assert_eq!(main_model_label(file), label);
            }
        }
    }
}

#[cfg(test)]
mod recipe_tests {
    use super::*;

    #[test]
    fn dmad_bakes_get_their_recipe_and_keep_the_clips_own_settings() {
        let mut spec = crate::RenderSpec::default();
        assert!(!apply_model_recipe(&mut spec));
        spec.options.model = Some("Minimax-H3-Hybrid-DMAD-PDMD_int8.safetensors".into());
        spec.options.cfg = Some(2.0);
        assert!(apply_model_recipe(&mut spec));
        assert_eq!(spec.steps, Some(8));
        assert_eq!(spec.options.sampler, Some(Sampler::Euler));
        assert_eq!(spec.options.cfg, Some(2.0));
        assert_eq!(spec.options.shift, Some([12.0, 3.0]));
        assert_eq!(spec.options.spark, Some(true));
        assert!(!apply_model_recipe(&mut spec));
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelFamily {
    Fl2va,
    Ref2va,
    Still,
    Remake,
}

impl ModelFamily {
    pub fn for_mode(mode: crate::Mode) -> Option<Self> {
        use crate::Mode;
        Some(match mode {
            Mode::RelayVsr => return None,
            Mode::Still | Mode::EditStill => Self::Still,
            Mode::Reference
            | Mode::TalkingImage
            | Mode::CharacterSwap
            | Mode::LongVideo
            | Mode::FaceFix
            | Mode::Inpaint => Self::Ref2va,
            Mode::Remake => Self::Remake,
            _ => Self::Fl2va,
        })
    }

    pub fn matches_file(self, file: &str) -> bool {
        let name = file.to_ascii_lowercase();
        let hybrid = name.contains("prism") || name.contains("dmad") || name.contains("hybrid") || is_eros_turbo(&name);
        match self {
            Self::Fl2va => name.contains("fl2va") || hybrid,
            Self::Ref2va => name.contains("ref2va") || hybrid,
            Self::Still => name.contains("h3_image") || name.contains("h3-image"),
            Self::Remake => name.contains("viggle") || name.contains("remake"),
        }
    }
}

#[cfg(test)]
mod submission_tests {
    use super::*;
    #[test]
    fn explicit_upscale_profile_is_preserved_after_submit() {
        for profile in Upscaler::ALL {
            let source = RenderOptions {
                upscaler: Some(profile),
                crf: Some(18),
                spark: Some(true),
                ..Default::default()
            };
            let submitted = source.standalone();
            assert_eq!(submitted.upscaler, Some(profile));
            assert_eq!(submitted.crf, Some(18));
            assert_eq!(submitted.spark, None);
        }
    }
}
