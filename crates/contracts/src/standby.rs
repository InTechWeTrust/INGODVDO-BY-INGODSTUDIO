// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use crate::RenderSpec;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StandbyMode {
    On,
    Off,
    #[default]
    Auto,
}

impl StandbyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Auto => "auto",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "ON",
            Self::Off => "OFF",
            Self::Auto => "AUTO",
        }
    }
    pub fn apply(self, spec: &RenderSpec) -> RenderSpec {
        let mut planned = spec.clone();
        planned.options.warm = self != Self::Off && spec.supports_warm();
        planned
    }
}

pub(crate) fn read_mode<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<StandbyMode, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        Mode(StandbyMode),
        Legacy(bool),
    }
    Ok(match Input::deserialize(deserializer)? {
        Input::Mode(m) => m,
        Input::Legacy(true) => StandbyMode::On,
        Input::Legacy(false) => StandbyMode::Off,
    })
}

/// A model held in memory right now, with what it uses, for the standby ticker and the Models page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadedModel {
    pub name: String,
    /// "tela" (this app's Model Standby), "brain" (the local AI brain) or "process" (another program on the GPU).
    pub source: String,
    pub detail: String,
    pub gpu: Option<String>,
    pub vram_mib: Option<u64>,
    pub ram_mib: Option<u64>,
    pub busy: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandbyModel {
    pub gpu: String,
    pub checkpoint: String,
    pub encoder: Option<String>,
    pub busy: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_three_policy_labels_and_eligibility() {
        for (policy, label) in [
            (StandbyMode::On, "ON"),
            (StandbyMode::Off, "OFF"),
            (StandbyMode::Auto, "AUTO"),
        ] {
            assert_eq!(policy.label(), label);
            assert_eq!(policy.as_str(), label.to_lowercase());
            let job = RenderSpec::default();
            assert_eq!(policy.apply(&job).options.warm, policy != StandbyMode::Off);
            let unsupported = RenderSpec {
                mode: crate::Mode::RelayVsr,
                ..job
            };
            assert!(!policy.apply(&unsupported).options.warm);
        }
    }
}
