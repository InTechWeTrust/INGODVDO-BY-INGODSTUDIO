// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The Models page: what each kind folder holds, with sizes, and opening a model's folder.

use crate::{
    commands::{Reply, blocking},
    desktop::Desktop,
};
use anyhow::{Result, ensure};
use ingod_contracts::{CatalogEntry, KindCatalog, ModelKind, Settings};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::State;

/// Files counted per kind folder; a larger folder is listed only in part.
const FILE_LIMIT: u32 = 20_000;
/// Tela keeps its files in these sub-folders of the Diffusion folder.
const TELA_GROUPS: [&str; 6] = ["diffusion_models", "text_encoders", "loras", "vae", "adapters", "dials"];

/// Size and file count of a folder, counting at most `budget` files.
fn folder_size(dir: &Path, budget: &mut u32) -> (u64, u32) {
    let mut bytes = 0;
    let mut files = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if *budget == 0 {
                return (bytes, files);
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                stack.push(entry.path());
            } else if kind.is_file() {
                *budget -= 1;
                files += 1;
                bytes += entry.metadata().map_or(0, |m| m.len());
            }
        }
    }
    (bytes, files)
}

fn entry(path: &Path, group: Option<&str>, budget: &mut u32) -> CatalogEntry {
    let (bytes, files) = if path.is_dir() {
        folder_size(path, budget)
    } else {
        *budget = budget.saturating_sub(1);
        (path.metadata().map_or(0, |m| m.len()), 1)
    };
    CatalogEntry {
        name: path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        group: group.map(str::to_owned),
        size_mib: bytes / 1_048_576,
        files,
        path: path.display().to_string(),
    }
}

fn children(dir: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    list.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    list
}

pub fn catalog(settings: &Settings) -> Vec<KindCatalog> {
    ModelKind::ALL
        .into_iter()
        .map(|kind| {
            let dir = settings.model_dir(kind);
            let mut budget = FILE_LIMIT;
            let mut entries = Vec::new();
            if kind == ModelKind::Diffusion {
                for group in TELA_GROUPS {
                    for file in children(&dir.join(group)) {
                        entries.push(entry(&file, Some(group), &mut budget));
                    }
                }
                // Anything else at the top of the Tela folder.
                for path in children(&dir) {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if !TELA_GROUPS.contains(&name.as_str()) {
                        entries.push(entry(&path, None, &mut budget));
                    }
                }
            } else {
                for path in children(&dir) {
                    entries.push(entry(&path, None, &mut budget));
                }
            }
            entries.retain(|e| (e.size_mib > 0 || e.files > 0) && !ingod_tela::retired_model(&e.name));
            KindCatalog {
                kind,
                folder: dir.display().to_string(),
                exists: dir.is_dir(),
                entries,
                truncated: budget == 0,
            }
        })
        .collect()
}

#[tauri::command]
pub async fn model_catalog(desktop: State<'_, Desktop>) -> Reply<Vec<KindCatalog>> {
    let desktop = desktop.inner().clone();
    blocking(move || Ok(catalog(&desktop.settings()?))).await
}

/// Open a model's folder in Explorer. Only paths inside the Models folder (or the Tela folder).
#[tauri::command]
pub fn reveal_model(desktop: State<Desktop>, path: String) -> Reply<()> {
    crate::commands::reply((|| -> Result<()> {
        let settings = desktop.settings()?;
        let target = PathBuf::from(&path).canonicalize()?;
        // The Models folder itself (where downloaded models are dropped), or anything inside a kind folder.
        let root = PathBuf::from(&settings.model_root).canonicalize().ok();
        let inside = root.as_deref() == Some(target.as_path()) || ModelKind::ALL.into_iter().any(|kind| {
            settings
                .model_dir(kind)
                .canonicalize()
                .is_ok_and(|root| target.starts_with(root))
        }) || crate::model_layout::bundled_dir()
            .and_then(|dir| dir.canonicalize().ok())
            .is_some_and(|root| target.starts_with(root));
        ensure!(inside, "Only folders inside the Models folder can be opened here");
        let mut explorer = std::process::Command::new("explorer.exe");
        if target.is_file() {
            explorer.arg(format!("/select,{}", target.display()));
        } else {
            explorer.arg(&target);
        }
        explorer.spawn()?;
        Ok(())
    })())
}

/// Release every model held in Model Standby now.
#[tauri::command]
pub async fn release_standby(desktop: State<'_, Desktop>) -> Reply<usize> {
    let desktop = desktop.inner().clone();
    blocking(move || desktop.warm.free()).await
}

/// Clear VRAM: unload the models kept warm. Clear VRAM + RAM (`full`): also stop the running jobs,
/// whose model processes then end and hand their memory back. Returns how many jobs were stopped.
#[tauri::command]
pub async fn clear_memory(desktop: State<'_, Desktop>, full: bool) -> Reply<usize> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let stopped = if full { desktop.db(|store| store.cancel_running())? } else { 0 };
        desktop.warm.free()?;
        Ok(stopped)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_list_their_models_and_tela_groups() -> Result<()> {
        let root = tempfile::tempdir()?;
        let tela = root.path().join("Diffusion");
        fs::create_dir_all(tela.join("loras"))?;
        fs::write(tela.join("loras").join("a.safetensors"), vec![0u8; 2_097_152])?;
        let asr = root.path().join("ASR").join("whisper");
        fs::create_dir_all(&asr)?;
        fs::write(asr.join("model.bin"), vec![0u8; 1_048_576])?;
        fs::write(asr.join("config.json"), b"{}")?;
        fs::create_dir_all(tela.join("vae"))?;
        fs::write(tela.join("vae").join("seedvr2_ema_vae_fp16.safetensors"), b"old")?;
        let settings = Settings {
            model_root: root.path().display().to_string(),
            ..Settings::default()
        };
        let list = catalog(&settings);
        let diffusion = list.iter().find(|k| k.kind == ModelKind::Diffusion).unwrap();
        assert_eq!(diffusion.entries[0].group.as_deref(), Some("loras"));
        assert_eq!(diffusion.entries[0].size_mib, 2);
        assert_eq!(diffusion.entries.len(), 1, "SeedVR2 is listed nowhere");
        let speech = list.iter().find(|k| k.kind == ModelKind::Asr).unwrap();
        assert_eq!((speech.entries[0].name.as_str(), speech.entries[0].files), ("whisper", 2));
        assert!(!list.iter().find(|k| k.kind == ModelKind::Tts).unwrap().exists);
        Ok(())
    }
}
