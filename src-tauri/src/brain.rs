// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Text-only routing. No automatic fallback from local inference to a subscription.
use crate::{
    basalt,
    commands::{Reply, blocking},
    desktop::Desktop,
};
use anyhow::Result;
use ingod_contracts::{
    AccountModel, BrainProvider, BrainSettings, CodexAccount, DEFAULT_PROMPT_MODEL, DeviceCode,
    Settings,
};
use ingod_director::subscription;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, State};

static CONNECT_CANCEL: AtomicBool = AtomicBool::new(false);
static CONNECTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The codex.exe found, its version and whether the app's Codex is signed in to ChatGPT.
#[tauri::command]
pub async fn codex_account(binary: String) -> Reply<CodexAccount> {
    blocking(move || subscription::account(&binary)).await
}

/// The models the signed-in ChatGPT account may use, with their reasoning efforts.
#[tauri::command]
pub async fn codex_models(binary: String) -> Reply<Vec<AccountModel>> {
    blocking(move || subscription::models(&binary)).await
}

/// Connect a ChatGPT account with a one-time code (device sign-in). The link and the code go to
/// the window as `codex-device-code` and OpenAI's page opens in the browser; the call returns
/// once the person has entered the code and Codex reports the sign-in.
#[tauri::command]
pub async fn codex_connect(app: AppHandle, binary: String) -> Reply<CodexAccount> {
    blocking(move || {
        let _one = CONNECTING
            .try_lock()
            .map_err(|_| anyhow::anyhow!("A sign-in is already waiting for its code"))?;
        CONNECT_CANCEL.store(false, Ordering::SeqCst);
        subscription::device_login(
            &binary,
            |code| {
                let _ = app.emit("codex-device-code", code);
                let _ = open_sign_in_page(&code.url);
            },
            || CONNECT_CANCEL.load(Ordering::SeqCst),
        )?;
        subscription::account(&binary)
    })
    .await
}

#[tauri::command]
pub fn codex_connect_cancel() {
    CONNECT_CANCEL.store(true, Ordering::SeqCst);
}

/// Opens OpenAI's sign-in page again in the default browser.
#[tauri::command]
pub fn codex_open_sign_in(url: String) -> Reply<()> {
    crate::commands::reply(open_sign_in_page(&url))
}

/// Only OpenAI's own https pages are opened.
pub(crate) fn open_sign_in_page(url: &str) -> Result<()> {
    anyhow::ensure!(
        (url.starts_with("https://auth.openai.com/") || url.starts_with("https://chatgpt.com/"))
            && url.len() <= 300
            && !url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"'),
        "Not an OpenAI sign-in page"
    );
    std::process::Command::new("explorer.exe").arg(url).spawn()?;
    Ok(())
}

/// For the CLI: the code is printed on stderr while the sign-in waits.
pub(crate) fn connect_from_cli(binary: &str) -> Result<CodexAccount> {
    subscription::device_login(
        binary,
        |DeviceCode { url, code }| {
            eprintln!("Open {url} , sign in to ChatGPT and enter the code: {code}");
            let _ = open_sign_in_page(url);
        },
        || false,
    )?;
    subscription::account(binary)
}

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
