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
    /// A model of the signed-in ChatGPT account, as Codex lists it (`gpt-6-sol` …). Blank: the
    /// account's own default model, chosen by Codex.
    pub model: String,
    pub effort: Effort,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct BrainInput {
    provider: BrainProvider,
    /// Missing means a new install: the brain runs in the app's own bundled runtime.
    managed_basalt: Option<bool>,
    basalt_model: String,
    codex_binary: String,
    model: String,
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
            model: input.model.trim().to_owned(),
            effort: input.effort.unwrap_or_default(),
        }
    }
}

/// A model id as Codex names it: lowercase letters, digits, `.`, `-` and `_`, at most 64.
pub fn valid_model_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_'))
        && id.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
}

impl BrainSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !self.model.is_empty() && !valid_model_id(&self.model) {
            return Err(format!("Unknown GPT model name: {}", self.model));
        }
        for path in [&self.basalt_model, &self.codex_binary] {
            if path.len() > 32767 || path.chars().any(char::is_control) {
                return Err("Invalid path in AI settings".into());
            }
        }
        Ok(())
    }

    /// The model as people read it: the id, or the account default.
    pub fn model_title(&self) -> &str {
        if self.model.is_empty() {
            "GPT (account default)"
        } else {
            &self.model
        }
    }

    /// This brain with GODO's own choice applied, when there is one.
    pub fn with_choice(&self, choice: Option<&BrainChoice>) -> Self {
        let Some(choice) = choice else {
            return self.clone();
        };
        let mut brain = self.clone();
        brain.provider = choice.provider;
        if choice.provider == BrainProvider::Subscription {
            brain.model = choice.model.trim().to_owned();
            brain.effort = choice.effort;
        }
        brain
    }
}

/// GODO's own brain, when it should differ from the app's AI setting: the PC (the local brain set
/// in Settings) or one model of the ChatGPT account with its reasoning effort.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BrainChoice {
    pub provider: BrainProvider,
    pub model: String,
    pub effort: Effort,
}

impl BrainChoice {
    pub fn validate(&self) -> Result<(), String> {
        if self.provider == BrainProvider::Subscription
            && !self.model.trim().is_empty()
            && !valid_model_id(self.model.trim())
        {
            return Err(format!("Unknown GPT model name: {}", self.model));
        }
        Ok(())
    }
}

/// One model the signed-in ChatGPT account may use, from Codex's live catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountModel {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub efforts: Vec<Effort>,
    pub default_effort: Effort,
}

/// Efforts offered when the account's list does not say (account default model, list not loaded).
pub const COMMON_EFFORTS: [Effort; 5] = [
    Effort::Low,
    Effort::Medium,
    Effort::High,
    Effort::XHigh,
    Effort::Max,
];

/// The reasoning efforts model `id` takes, from the account's model list.
pub fn efforts_for(models: &[AccountModel], id: &str) -> Vec<Effort> {
    models
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.efforts.clone())
        .filter(|efforts| !efforts.is_empty())
        .unwrap_or_else(|| COMMON_EFFORTS.to_vec())
}

/// What the app knows about the ChatGPT connection, without any token or password.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodexAccount {
    /// A ChatGPT account is connected to the app.
    pub signed_in: bool,
    /// Who is connected and on which ChatGPT plan, for the screen only.
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub plan: String,
    /// The codex.exe GPT Image uses, or blank when none was found (text needs no CLI).
    pub binary: String,
    pub version: String,
    /// The folder where Codex keeps the app's own sign-in (separate from the Codex CLI's).
    pub home: String,
    /// Where the app looked for codex.exe, shown when none was found.
    #[serde(default)]
    pub searched: Vec<String>,
}

/// The one-time code for a device sign-in: open `url`, sign in, enter `code`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCode {
    pub url: String,
    pub code: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Minimal,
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
    pub const ALL: [Self; 8] = [
        Self::Minimal,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::XHigh,
        Self::Max,
        Self::Ultra,
        Self::Persistent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
            Self::Ultra => "ultra",
            Self::Persistent => "persistent",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.as_str() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn efforts_roundtrip_and_control_characters_are_rejected() {
        for effort in Effort::ALL {
            assert_eq!(format!("{effort:?}").to_ascii_lowercase(), effort.as_str());
            assert_eq!(Effort::parse(effort.as_str()), Some(effort));
        }
        let invalid = BrainSettings {
            codex_binary: "a\nb".into(),
            ..Default::default()
        };
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn any_account_model_name_is_kept_and_odd_names_are_refused() {
        let settings: BrainSettings = serde_json::from_value(serde_json::json!({
            "provider": "subscription", "model": " gpt-6.1-terra ", "effort": "ultra"
        }))
        .unwrap();
        assert_eq!(settings.model, "gpt-6.1-terra");
        assert_eq!(settings.effort, Effort::Ultra);
        assert!(settings.validate().is_ok());
        // Settings saved by 1.0.x still load.
        let old: BrainSettings =
            serde_json::from_value(serde_json::json!({"model": "gpt-6.3-astra"})).unwrap();
        assert_eq!(old.model, "gpt-6.3-astra");
        assert_eq!(old.effort, Effort::Medium);
        assert_eq!(BrainSettings::default().provider, BrainProvider::Local);
        assert_eq!(BrainSettings::default().model_title(), "GPT (account default)");
        for bad in ["GPT-6", "gpt 6", "-x", "gpt/6", "a\"b", &"a".repeat(65)] {
            let settings = BrainSettings { model: bad.into(), ..Default::default() };
            assert!(settings.validate().is_err(), "{bad}");
        }
    }

    #[test]
    fn godo_choice_overrides_only_what_it_names() {
        let brain = BrainSettings {
            provider: BrainProvider::Local,
            model: "gpt-6-sol".into(),
            effort: Effort::High,
            basalt_model: "x.basalt".into(),
            ..Default::default()
        };
        assert_eq!(brain.with_choice(None), brain);
        let gpt = BrainChoice {
            provider: BrainProvider::Subscription,
            model: "gpt-6-luna".into(),
            effort: Effort::Low,
        };
        let used = brain.with_choice(Some(&gpt));
        assert_eq!((used.provider, used.model.as_str(), used.effort), (BrainProvider::Subscription, "gpt-6-luna", Effort::Low));
        assert_eq!(used.basalt_model, "x.basalt");
        let local = BrainChoice { provider: BrainProvider::Local, ..gpt };
        let used = brain.with_choice(Some(&local));
        assert_eq!((used.provider, used.model.as_str()), (BrainProvider::Local, "gpt-6-sol"));
    }
}
