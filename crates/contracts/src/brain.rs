// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainProvider {
    #[default]
    Local,
    Subscription,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "BrainInput")]
pub struct BrainSettings {
    pub provider: BrainProvider,
    pub managed_basalt: bool,
    pub basalt_model: String,
    pub codex_binary: String,
    pub model: GptModel,
    pub effort: Effort,
}

// Missing effort should use the selected model's catalog default, including Sol's Low.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct BrainInput {
    provider: BrainProvider,
    /// Missing means a new install: the brain runs in the app's own bundled runtime.
    managed_basalt: Option<bool>,
    basalt_model: String,
    codex_binary: String,
    model: GptModel,
    effort: Option<Effort>,
}

impl Default for BrainSettings {
    fn default() -> Self {
        BrainInput::default().into()
    }
}

impl From<BrainInput> for BrainSettings {
    fn from(input: BrainInput) -> Self {
        Self {
            provider: input.provider,
            managed_basalt: input.managed_basalt.unwrap_or(true),
            basalt_model: input.basalt_model,
            codex_binary: input.codex_binary,
            model: input.model,
            effort: input.effort.unwrap_or_else(|| input.model.default_effort()),
        }
    }
}

impl BrainSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !self.model.efforts().contains(&self.effort) {
            return Err(format!(
                "{} does not support {}",
                self.model.title(),
                self.effort.as_str()
            ));
        }
        for path in [&self.basalt_model, &self.codex_binary] {
            if path.len() > 32767 || path.chars().any(char::is_control) {
                return Err("Invalid path in AI settings".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GptModel {
    #[default]
    #[serde(rename = "gpt-6.3-astra")]
    Astra,
    #[serde(rename = "gpt-6.2-sol")]
    Sol,
    #[serde(rename = "gpt-6-luna")]
    Luna,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    #[default]
    Medium,
    High,
    XHigh,
    Max,
    Ultra,
    Persistent,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
            Self::Ultra => "ultra",
            Self::Persistent => "persistent",
        }
    }
}

impl GptModel {
    pub const ALL: [Self; 3] = [Self::Astra, Self::Sol, Self::Luna];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Astra => "gpt-6.3-astra",
            Self::Sol => "gpt-6.2-sol",
            Self::Luna => "gpt-6-luna",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Astra => "GPT-6.3 Astra",
            Self::Sol => "GPT-6.2 Sol",
            Self::Luna => "GPT-6 Luna",
        }
    }
    pub fn efforts(self) -> &'static [Effort] {
        use Effort::*;
        const ALL: &[Effort] = &[Low, Medium, High, XHigh, Max, Ultra, Persistent];
        &ALL[..match self {
            Self::Astra => 7,
            Self::Sol => 6,
            Self::Luna => 5,
        }]
    }
    pub fn default_effort(self) -> Effort {
        if self == Self::Sol {
            Effort::Low
        } else {
            Effort::Medium
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_roundtrip_and_control_characters_are_rejected() {
        for model in GptModel::ALL {
            assert_eq!(
                model.title().to_ascii_lowercase().replace(' ', "-"),
                model.as_str()
            );
            for effort in model.efforts() {
                assert_eq!(format!("{effort:?}").to_ascii_lowercase(), effort.as_str());
            }
        }
        let invalid = BrainSettings {
            codex_binary: "a\nb".into(),
            ..Default::default()
        };
        assert!(invalid.validate().is_err());
    }
    #[test]
    fn defaults_match_the_installed_model_catalog() {
        let settings = BrainSettings::default();
        assert_eq!(settings.provider, BrainProvider::Local);
        for (model, id, count, default) in [
            (GptModel::Astra, "gpt-6.3-astra", 7, Effort::Medium),
            (GptModel::Sol, "gpt-6.2-sol", 6, Effort::Low),
            (GptModel::Luna, "gpt-6-luna", 5, Effort::Medium),
        ] {
            assert_eq!(model.as_str(), id);
            assert_eq!(model.efforts().len(), count);
            assert_eq!(model.default_effort(), default);
            for effort in model.efforts() {
                assert!(
                    BrainSettings {
                        model,
                        effort: *effort,
                        ..Default::default()
                    }
                    .validate()
                    .is_ok()
                );
            }
        }
        assert!(
            BrainSettings {
                model: GptModel::Luna,
                effort: Effort::Ultra,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            BrainSettings {
                model: GptModel::Sol,
                effort: Effort::Persistent,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
}
