// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Text-only routing. No automatic fallback from local inference to a subscription.
use crate::{
    basalt,
    commands::{Reply, blocking},
    desktop::Desktop,
};
use anyhow::Result;
use ingod_contracts::{BrainProvider, BrainSettings, DEFAULT_PROMPT_MODEL, Settings};
use ingod_director::subscription;
use serde_json::Value;
use tauri::State;

#[tauri::command]
pub async fn subscription_status(binary: String) -> Reply<bool> {
    blocking(move || subscription::status(&binary)).await
}

/// Every official codex.exe found on this PC, most likely first, for the Scan button in Settings.
#[tauri::command]
pub async fn codex_scan() -> Reply<Vec<String>> {
    blocking(move || {
        Ok(subscription::find_codex()
            .into_iter()
            .map(|file| file.display().to_string())
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn subscription_login(binary: String) -> Reply<()> {
    blocking(move || subscription::login(&binary)).await
}

#[tauri::command]
pub async fn subscription_logout(binary: String) -> Reply<()> {
    blocking(move || subscription::logout(&binary)).await
}

pub fn plan(brain: &BrainSettings, model: &str) -> Result<Value> {
    brain.validate().map_err(anyhow::Error::msg)?;
    match brain.provider {
        BrainProvider::Local => basalt::dry_plan(brain, model),
        BrainProvider::Subscription => subscription::plan(brain),
    }
}

#[tauri::command]
pub fn brain_plan(desktop: State<Desktop>, brain: BrainSettings) -> Reply<Value> {
    crate::commands::reply(
        desktop
            .settings()
            .and_then(|s| plan(&brain, s.prompt_model())),
    )
}

pub fn chat(
    desktop: &Desktop,
    settings: &Settings,
    model: &str,
    messages: Value,
) -> Result<String> {
    let brain = &settings.brain;
    brain.validate().map_err(anyhow::Error::msg)?;
    match brain.provider {
        BrainProvider::Subscription => subscription::chat(brain, messages),
        BrainProvider::Local => {
            let id = if model.trim().is_empty() {
                DEFAULT_PROMPT_MODEL
            } else {
                model.trim()
            };
            basalt::with_model(desktop, brain, id, |url, alias| {
                ingod_director::chat_local_at(url, alias, messages)
            })
        }
    }
}

/// A request with pictures. Only a model on this PC can look at them; the subscription path is text only.
pub fn chat_vision(
    desktop: &Desktop,
    settings: &Settings,
    model: &str,
    messages: Value,
) -> Result<String> {
    let brain = &settings.brain;
    brain.validate().map_err(anyhow::Error::msg)?;
    anyhow::ensure!(
        brain.provider == BrainProvider::Local,
        "Smart Audit looks at pictures with the brain on this PC; choose a local brain in Settings"
    );
    let id = if model.trim().is_empty() {
        DEFAULT_PROMPT_MODEL
    } else {
        model.trim()
    };
    basalt::with_model(desktop, brain, id, |url, alias| {
        ingod_director::chat_local_vision_at(url, alias, messages)
    })
}

pub fn director_model(settings: &Settings) -> &str {
    let model = settings.director_model.trim();
    if model.is_empty() {
        settings.prompt_model()
    } else {
        model
    }
}

pub(crate) fn use_director_cli(settings: &Settings) -> bool {
    settings.brain.provider == BrainProvider::Local
        && !settings.brain.managed_basalt
        && !settings.director_cli.trim().is_empty()
}

/// Director tools share the same explicit local CLI override. Preserve its text stdin format.
pub(crate) fn direct(desktop: &Desktop, settings: &Settings, messages: Value) -> Result<String> {
    if !use_director_cli(settings) {
        return chat(desktop, settings, director_model(settings), messages);
    }
    let prompt = messages
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|m| m["content"].as_str())
                .collect::<Option<Vec<_>>>()
        })
        .filter(|items| !items.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Expected a text-only director request"))?
        .join("\n\n");
    let executable = ingod_tela::selected_file(settings.director_cli.trim(), "Local agent CLI")?;
    let _slot = desktop.reserve_compute()?;
    let work = desktop.work("agent")?;
    ingod_director::invoke_cli(&executable, &settings.director_args, &work, &prompt)
}
