// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! What a fresh install sets up by itself on first start: the installer's model choice
//! (`first-run.json` beside the program: `none`, `standard` or `all`), read once by the Models page,
//! which then downloads that set. Nothing needs Python: speech to text, sound splitting, FaceFix and
//! pose maps run in the app, and VoxCPM2 voices on audio.cpp from the model checklist.

use crate::commands::{Reply, blocking};
use anyhow::{Context, Result};
use std::{fs, path::PathBuf};

const CHOICE_FILE: &str = "first-run.json";

fn program_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("Missing application folder")?
        .to_owned())
}

/// The installer's model choice, if this is the first start after it. `take` removes it, so the
/// downloads start once.
#[tauri::command]
pub fn first_run(take: bool) -> Reply<Option<String>> {
    crate::commands::reply((|| -> Result<Option<String>> {
        let file = program_dir()?.join(CHOICE_FILE);
        let Ok(text) = fs::read_to_string(&file) else { return Ok(None) };
        if take {
            let _ = fs::remove_file(&file);
        }
        let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        Ok(value["models"]
            .as_str()
            .filter(|choice| ["none", "standard", "all"].contains(choice))
            .map(str::to_owned))
    })())
}

/// The installer's download step again (Tela, Basalt, Bandit v2), for a step that failed during
/// installation.
#[tauri::command]
pub async fn setup_runtimes() -> Reply<()> {
    blocking(crate::runtime_setup::run).await
}
