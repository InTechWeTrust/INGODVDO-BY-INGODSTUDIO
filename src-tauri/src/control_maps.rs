// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use crate::{
    commands::{Reply, blocking, copy_asset},
    desktop::{Desktop, media},
    model_fetch,
};
use anyhow::{Result, ensure};
use ingod_contracts::{Asset, Id, Settings};
use ingod_media::{ControlMap, MOVE_BYTES, MOVE_SHA, verify_pose};
use serde::Deserialize;
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::State;

#[cfg(test)]
mod tests;

const SOURCE: &str = "https://huggingface.co/Xenova/movenet-singlepose-lightning/resolve/ed0f314bb7356fd1dbf1e4f52c2d40791bf6534f/onnx/model.onnx";
const WEIGHTS: &str = "movenet-singlepose-lightning.onnx";
static PROCESS: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MapRequest {
    series: Option<Id>,
    episode: Option<Id>,
    source: String,
    map: MapType,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum MapType {
    Edges { threshold: u8 },
    Pose,
}

fn pose_file(settings: &Settings) -> Result<PathBuf> {
    let root = ingod_tela::isolated_root(
        &settings
            .model_dir(ingod_contracts::ModelKind::Diffusion)
            .to_string_lossy(),
    )?;
    let folder = root.join("control_preprocessors");
    if folder.try_exists()? {
        model_fetch::safe_folder(&folder)?;
    }
    let target = folder.join(WEIGHTS);
    if let Ok(meta) = fs::symlink_metadata(&target) {
        ensure!(
            meta.is_file() && !model_fetch::redirected(&meta),
            "Unexpected MoveNet file type"
        );
    }
    Ok(target)
}

#[tauri::command]
pub async fn install_pose_model(desktop: State<'_, Desktop>) -> Reply<()> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let _task = desktop.task()?;
        install_pose(&desktop.settings()?)
    })
    .await
}

/// Download MoveNet into the control preprocessors folder when it is missing, then check it.
pub(crate) fn install_pose(settings: &Settings) -> Result<()> {
    let _lock = PROCESS
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Control maps are busy"))?;
    let file = pose_file(settings)?;
    let folder = file.parent().expect("model path always has a parent");
    if !folder.try_exists()? {
        fs::create_dir(folder)?;
    }
    model_fetch::safe_folder(folder)?;
    if !file.try_exists()? {
        model_fetch::download(&file, SOURCE, MOVE_BYTES, MOVE_SHA, |_| {})?;
    }
    verify_pose(&file)
}

/// MoveNet's place in the Models folder, and whether it is there.
pub(crate) fn pose_status(settings: &Settings) -> (String, bool) {
    match pose_file(settings) {
        Ok(file) => (file.to_string_lossy().into_owned(), file.is_file()),
        Err(_) => (WEIGHTS.to_owned(), false),
    }
}

#[tauri::command]
pub async fn create_control_map(desktop: State<'_, Desktop>, request: MapRequest) -> Reply<Asset> {
    let desktop = desktop.inner().clone();
    blocking(move || build(&desktop, request)).await
}

pub(crate) fn build(desktop: &Desktop, request: MapRequest) -> Result<Asset> {
    let _task = desktop.task()?;
    let _media = crate::deletion::media_guard(&desktop.root, true)?;
    let _lock = PROCESS
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Control maps are busy"))?;
    let series = match (request.series, request.episode) {
        (Some(id), None) => id,
        (project, episode) => {
            let target = desktop.db(|s| s.studio_target(episode))?.0;
            ensure!(
                project.is_none_or(|id| id == target),
                "Episode belongs to a different project"
            );
            target
        }
    };
    let source = desktop.series_media(series, &request.source)?;
    let settings = desktop.settings()?;
    let model;
    let (kind, title) = match request.map {
        MapType::Edges { threshold } => (ControlMap::Edges(threshold), "Edges"),
        MapType::Pose => {
            model = pose_file(&settings)?;
            (
                ControlMap::Pose {
                    python: settings.speech.python.as_ref(),
                    model: &model,
                },
                "Pose",
            )
        }
    };
    let work = tempfile::tempdir_in(desktop.work("cache")?)?;
    let guide = media(&settings)?.control_map(&source, work.path(), kind)?;
    let label = format!(
        "Control · {title} · {}",
        source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(88)
            .collect::<String>()
    );
    let id = copy_asset(desktop, series, &label, "media", &guide.to_string_lossy())?;
    desktop.db(|s| s.asset(id))
}
