// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LatentUpscaler {
    pub file: String,
    pub mode: LatentMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[u16; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denoise: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_sigma: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage1: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage2: Option<u16>,
}

impl LatentUpscaler {
    pub fn stages(&self) -> Option<(u16, u16)> {
        match self.mode {
            LatentMode::Custom => Some((self.stage1.unwrap_or(2), self.stage2.unwrap_or(1))),
            mode => mode.split_steps().map(|n| (n - 1, 1)),
        }
    }
    pub fn total_steps(&self) -> Option<u16> {
        self.stages().map(|(a, b)| a.saturating_add(b))
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LatentMode {
    #[default]
    Only,
    #[serde(rename = "split_2_1")]
    Split21,
    #[serde(rename = "split_3_1")]
    Split31,
    Refine,
    Custom,
}

impl LatentMode {
    pub const ALL: [Self; 5] = [
        Self::Only,
        Self::Split21,
        Self::Split31,
        Self::Refine,
        Self::Custom,
    ];

    pub fn split_steps(self) -> Option<u16> {
        match self {
            Self::Split21 => Some(3),
            Self::Split31 => Some(4),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_split_sums_only_the_selected_stages() {
        let mut job = LatentUpscaler {
            mode: LatentMode::Custom,
            ..Default::default()
        };
        assert_eq!(job.total_steps(), Some(3));
        job.stage1 = Some(4);
        job.stage2 = Some(2);
        assert_eq!(job.total_steps(), Some(6));
        job.mode = LatentMode::Split31;
        assert_eq!(job.stages(), Some((3, 1)));
        job.mode = LatentMode::Refine;
        assert_eq!(job.total_steps(), None);
    }
    #[test]
    fn split_modes_require_each_pass_and_one_refinement() {
        assert_eq!(
            LatentMode::ALL.map(LatentMode::split_steps),
            [None, Some(3), Some(4), None, None]
        );
    }
}
