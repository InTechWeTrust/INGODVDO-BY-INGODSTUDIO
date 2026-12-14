// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::RenderSpec;
use serde::{Deserialize, Serialize};

/// Planner limits for a single Tela process, independent of how it is launched.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryBudget {
    #[default]
    Auto,
    Compact,
    Fixed {
        vram_gib: u16,
        ram_gib: u16,
    },
    Percent {
        vram_percent: u8,
        ram_gib: u16,
    },
}

impl MemoryBudget {
    pub const MIN_VRAM: u16 = 3;
    pub const MAX_VRAM: u16 = 32;
    pub const MIN_RAM: u16 = 8;
    pub const MAX_RAM: u16 = 128;
    pub const COMPACT_VRAM: u16 = 6;
    pub const COMPACT_RAM: u16 = 10;

    pub fn validate(&self) -> Result<(), String> {
        match *self {
            Self::Auto | Self::Compact => Ok(()),
            Self::Fixed { vram_gib, ram_gib } => check_limits(Some(vram_gib), Some(ram_gib)),
            Self::Percent {
                vram_percent,
                ram_gib,
            } => {
                if !(1..=100).contains(&vram_percent) {
                    return Err("VRAM percentage must be 1–100".into());
                }
                check_limits(None, Some(ram_gib))
            }
        }
    }

    pub fn validate_job(spec: &RenderSpec) -> Result<(), String> {
        check_limits(spec.vram_gib, spec.ram_gib)
    }

    /// Resolve only after device selection. Preserve the user's draft and queued job.
    pub fn apply(&self, spec: &RenderSpec, total_mib: u64) -> Result<RenderSpec, String> {
        self.validate()?;
        Self::validate_job(spec)?;
        let (vram, ram) = match *self {
            Self::Auto => return Ok(spec.clone()),
            Self::Compact => (Self::COMPACT_VRAM, Self::COMPACT_RAM),
            Self::Fixed { vram_gib, ram_gib } => (vram_gib, ram_gib),
            Self::Percent {
                vram_percent,
                ram_gib,
            } => {
                let gib = total_mib
                    .checked_mul(u64::from(vram_percent))
                    .ok_or("Invalid device memory size")?
                    / (100 * 1024);
                if gib < u64::from(Self::MIN_VRAM) {
                    return Err(
                        "VRAM percentage requires a known device size and at least 3 GiB".into(),
                    );
                }
                (gib.min(u64::from(Self::MAX_VRAM)) as u16, ram_gib)
            }
        };
        Ok(RenderSpec {
            vram_gib: Some(spec.vram_gib.unwrap_or(vram).min(vram)),
            ram_gib: Some(spec.ram_gib.unwrap_or(ram).min(ram)),
            ..spec.clone()
        })
    }
}

fn check_limits(vram: Option<u16>, ram: Option<u16>) -> Result<(), String> {
    use MemoryBudget as B;
    if vram.is_some_and(|n| !(B::MIN_VRAM..=B::MAX_VRAM).contains(&n)) {
        return Err(format!(
            "VRAM limit must be {}–{} GiB",
            B::MIN_VRAM,
            B::MAX_VRAM
        ));
    }
    if ram.is_some_and(|n| !(B::MIN_RAM..=B::MAX_RAM).contains(&n)) {
        return Err(format!(
            "RAM limit must be {}–{} GiB",
            B::MIN_RAM,
            B::MAX_RAM
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::MemoryBudget;
    use crate::{Mode, RenderSpec, Settings};

    fn job(vram_gib: u16, ram_gib: u16) -> RenderSpec {
        RenderSpec {
            vram_gib: Some(vram_gib),
            ram_gib: Some(ram_gib),
            ..Default::default()
        }
    }

    #[test]
    fn automatic_preserves_jobs_and_old_settings() {
        let settings = Settings::default();
        assert!(settings.lsplug_binary.is_empty());
        assert_eq!(settings.budget, MemoryBudget::Auto);
        for spec in [RenderSpec::default(), job(8, 16)] {
            assert_eq!(settings.budget.apply(&spec, 0).unwrap(), spec);
        }
    }

    #[test]
    fn compact_leaves_headroom_for_desktop_and_keeps_original_spec() {
        let spec = RenderSpec::default();
        assert_eq!(
            MemoryBudget::Compact.apply(&spec, 8192).unwrap(),
            job(6, 10)
        );
        assert_eq!(spec, RenderSpec::default());
        assert_eq!(
            MemoryBudget::Compact.apply(&job(4, 16), 8192).unwrap(),
            job(4, 10)
        );
        assert_eq!(
            MemoryBudget::Compact.apply(&job(9, 8), 8192).unwrap(),
            job(6, 8)
        );
    }

    #[test]
    fn fixed_applies_to_regular_warm_and_upscale_jobs() {
        let policy = MemoryBudget::Fixed {
            vram_gib: 7,
            ram_gib: 14,
        };
        for (mode, warm) in [
            (Mode::TextVideo, true),
            (Mode::TextVideo, false),
            (Mode::RelayVsr, false),
        ] {
            let mut spec = job(12, 20);
            spec.mode = mode;
            spec.options.warm = warm;
            let expected = RenderSpec {
                vram_gib: Some(7),
                ram_gib: Some(14),
                ..spec.clone()
            };
            assert_eq!(policy.apply(&spec, 8192).unwrap(), expected);
        }
    }

    #[test]
    fn percentage_is_per_device_and_rounds_down_without_exceeding_renderer_limit() {
        let policy = MemoryBudget::Percent {
            vram_percent: 75,
            ram_gib: 10,
        };
        for (mib, gib) in [(8192, 6), (8191, 5), (16384, 12), (98304, 32)] {
            assert_eq!(
                policy.apply(&RenderSpec::default(), mib).unwrap(),
                job(gib, 10)
            );
        }
        assert_eq!(policy.apply(&job(4, 9), 8192).unwrap(), job(4, 9));
        for mib in [0, 4095, u64::MAX] {
            assert!(policy.apply(&RenderSpec::default(), mib).is_err());
        }
    }

    #[test]
    fn invalid_memory_cannot_be_hidden_by_another_limit() {
        for (vram_gib, ram_gib) in [(2, 16), (33, 12), (4, 7), (6, 129)] {
            let policy = MemoryBudget::Fixed { vram_gib, ram_gib };
            assert!(policy.validate().is_err());
            assert!(policy.apply(&job(3, 8), 8192).is_err());
            assert!(
                MemoryBudget::Compact
                    .apply(&job(vram_gib, ram_gib), 8192)
                    .is_err()
            );
        }
        for (vram_percent, ram_gib) in [(0, 16), (101, 16), (75, 7), (75, 129)] {
            assert!(
                MemoryBudget::Percent {
                    vram_percent,
                    ram_gib
                }
                .validate()
                .is_err()
            );
        }
        for (vram_gib, ram_gib) in [(3, 8), (32, 128)] {
            assert!(MemoryBudget::Fixed { vram_gib, ram_gib }.validate().is_ok());
        }
    }
}
