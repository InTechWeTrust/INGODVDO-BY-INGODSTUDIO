// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{Finish, Mode, RenderSpec};
use serde::{Deserialize, Serialize};

/// RelayVSR ×2 or ×4. SeedVR2 profiles were removed in 1.0.0; older records read as RelayVSR ×2.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Upscaler {
    #[serde(alias = "seed_3b", alias = "seed3_b", alias = "seed_7b", alias = "seed7_b")]
    RelayX2,
    RelayX4,
}

impl Upscaler {
    pub const ALL: [Self; 2] = [Self::RelayX2, Self::RelayX4];

    pub fn scale(self) -> u64 {
        if self == Self::RelayX4 { 4 } else { 2 }
    }

    pub fn family(self) -> Finish {
        Finish::RelayVsr
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::RelayX2 => "RelayVSR ×2",
            Self::RelayX4 => "RelayVSR ×4",
        }
    }
}

impl RenderSpec {
    pub fn upscale_family(&self) -> Option<Finish> {
        match self.mode {
            Mode::RelayVsr => Some(Finish::RelayVsr),
            _ => self.options.finish,
        }
    }

    /// Before profiles were saved, RelayVSR meant its x2 model.
    pub fn upscale_profile(&self) -> Option<Upscaler> {
        self.upscale_family()
            .map(|_| self.options.upscaler.unwrap_or(Upscaler::RelayX2))
    }

    /// Whether the output went through an upscaler: a RelayVSR take, or a render finished with one.
    pub fn upscaled(&self) -> bool {
        self.mode.is_upscale() || self.options.finish.is_some()
    }

    /// The height class of the output ("480P", "720P", "1080P" …): the short side of the frame,
    /// times the upscaler's scale when one ran.
    pub fn resolution_label(&self) -> String {
        let short = u64::from(self.width.min(self.height));
        let lines = if self.upscaled() { short * self.upscale_profile().map_or(1, Upscaler::scale) } else { short };
        let named = [360u64, 480, 540, 720, 1080, 1440, 2160]
            .into_iter()
            .min_by_key(|tier| tier.abs_diff(lines))
            .filter(|tier| tier.abs_diff(lines) * 10 <= *tier);
        format!("{}P", named.unwrap_or(lines))
    }

    pub fn select_upscaler(&mut self, choice: Option<Upscaler>) {
        self.options.finish = if self.mode.is_upscale() {
            None
        } else {
            choice.map(Upscaler::family)
        };
        self.options.upscaler = choice;
        if choice.is_some() {
            self.options.warm = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_and_standalone_jobs_resolve_the_same_profiles() {
        let profiles = [
            (Upscaler::RelayX2, 2, "RelayVSR ×2"),
            (Upscaler::RelayX4, 4, "RelayVSR ×4"),
        ];
        assert_eq!(Upscaler::ALL, profiles.map(|row| row.0));
        for (profile, scale, title) in profiles {
            assert_eq!(profile.title(), title);
            assert_eq!(profile.family(), Finish::RelayVsr);
            for mode in [Mode::RelayVsr, Mode::TextVideo, Mode::Still] {
                let mut spec = RenderSpec {
                    mode,
                    ..Default::default()
                };
                spec.options.warm = true;
                spec.select_upscaler(Some(profile));
                assert_eq!(spec.upscale_family(), Some(Finish::RelayVsr));
                assert_eq!(spec.upscale_profile(), Some(profile));
                assert_eq!(spec.upscale_profile().unwrap().scale(), scale);
                assert_eq!(
                    spec.options.finish,
                    (mode != Mode::RelayVsr).then_some(Finish::RelayVsr)
                );
                assert!(!spec.options.warm);
                assert!(!spec.supports_warm());
            }
        }
    }

    #[test]
    fn legacy_specs_default_to_relay_x2() {
        let mut base = RenderSpec::default();
        base.options.warm = true;
        base.select_upscaler(None);
        assert!(base.options.warm);
        assert_eq!(base.upscale_profile(), None);
        let mut spec = RenderSpec::default();
        spec.options.finish = Some(Finish::RelayVsr);
        assert_eq!(spec.upscale_profile(), Some(Upscaler::RelayX2));
        spec.mode = Mode::RelayVsr;
        spec.select_upscaler(None);
        assert_eq!(spec.options.finish, None);
        assert_eq!(spec.upscale_profile(), Some(Upscaler::RelayX2));
    }

    #[test]
    fn removed_seedvr2_records_read_as_relay() {
        let spec: RenderSpec = serde_json::from_str(
            r#"{"mode":"seed_vr2","prompt":"","options":{"finish":"seed_vr2","upscaler":"seed_7b"}}"#,
        )
        .unwrap();
        assert_eq!(spec.mode, Mode::RelayVsr);
        assert_eq!(spec.upscale_profile(), Some(Upscaler::RelayX2));
        let saved = serde_json::to_string(&spec).unwrap();
        assert!(!saved.contains("seed_vr2") && !saved.contains("seed_7b"), "{saved}");
    }

    #[test]
    fn replacing_then_removing_a_finish_leaves_no_stale_profile() {
        let mut spec = RenderSpec::default();
        spec.select_upscaler(Some(Upscaler::RelayX4));
        assert_eq!(spec.upscale_profile(), Some(Upscaler::RelayX4));
        spec.select_upscaler(None);
        assert_eq!(spec.options.upscaler, None);
        assert_eq!(spec.upscale_family(), None);
        assert_eq!(spec.upscale_profile(), None);
        spec.options.live_preview = false;
        assert!(spec.supports_warm());
    }

    #[test]
    fn a_take_names_its_resolution_and_counts_the_upscaler() {
        let mut spec: RenderSpec = serde_json::from_value(serde_json::json!({"prompt":"x","width":480,"height":848})).unwrap();
        assert_eq!(spec.resolution_label(), "480P");
        spec.width = 1280;
        spec.height = 720;
        assert_eq!(spec.resolution_label(), "720P");
        spec.mode = Mode::RelayVsr;
        assert_eq!(spec.resolution_label(), "1440P");
        spec.options.upscaler = Some(Upscaler::RelayX4);
        spec.width = 480;
        spec.height = 848;
        assert_eq!(spec.resolution_label(), "1920P");
    }

}
