// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Finding and freeing disk space: open a project's folders, how much a project uses, and the
//! two clean-ups (takes a project can do without, temporary files). Everything removed here goes
//! to the Recycle Bin.

use crate::{Desktop, commands::{blocking, reply}};
use anyhow::{Context, Result, bail};
use ingod_contracts::Id;
use ingod_project::DeleteKind;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use tauri::State;

/// Open one of a project's folders (or a shared one) in File Explorer, making it first.
#[tauri::command]
pub fn reveal_folder(desktop: State<Desktop>, place: String, id: Option<Id>) -> Result<(), String> {
    reply((|| {
        let folder = folder(&desktop, &place, id)?;
        fs::create_dir_all(&folder)?;
        std::process::Command::new("explorer.exe").arg(&folder).spawn()?;
        Ok(())
    })())
}

fn folder(desktop: &Desktop, place: &str, id: Option<Id>) -> Result<PathBuf> {
    let id = || id.context("Missing project, episode or clip");
    Ok(match place {
        "projects" => desktop.projects_root(),
        "program" => desktop.workspace().to_owned(),
        "studio" => desktop.studio_root(),
        "sound_library" => desktop.sound_root(),
        "project" => desktop.series_dir(id()?)?,
        "input" | "covers" | "sound" | "refs" => desktop.series_dir(id()?)?.join(place),
        "episode" => desktop.episode_dir(id()?)?,
        "episode_studio" => {
            let series = desktop.db(|store| store.episode_series(id()?))?;
            desktop.series_dir(series)?.join("studio")
        }
        "clip" => desktop.take_place(id()?)?.dir,
        "output" => desktop.output_dir(&desktop.settings()?, id()?)?,
        _ => bail!("Unknown folder"),
    })
}

#[derive(Serialize)]
pub struct ProjectStorage {
    pub folder: String,
    pub bytes: u64,
    pub unused_takes: usize,
    pub unused_bytes: u64,
}

/// What a project's folder holds, and what "clean unused takes" would free.
#[tauri::command]
pub async fn project_storage(desktop: State<'_, Desktop>, series: Id) -> Result<ProjectStorage, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let folder = desktop.series_dir(series)?;
        let unused = unused(&desktop, series)?;
        Ok(ProjectStorage {
            folder: folder.to_string_lossy().into_owned(),
            bytes: size(&folder),
            unused_takes: unused.len(),
            unused_bytes: unused.iter().flat_map(|(_, files)| files).map(|f| size(Path::new(f))).sum(),
        })
    })
    .await
}

/// Takes a project can do without, leaving out any a timeline still plays.
fn unused(desktop: &Desktop, series: Id) -> Result<Vec<(Id, Vec<String>)>> {
    let mut in_timelines = String::new();
    for entry in fs::read_dir(desktop.root.join("timelines")).into_iter().flatten().flatten() {
        if let Ok(text) = fs::read_to_string(entry.path()) {
            in_timelines.push_str(&text);
        }
    }
    let takes = desktop.db(|store| store.unused_takes(series))?;
    Ok(takes
        .into_iter()
        .filter(|(_, files)| {
            files.iter().all(|file| {
                !in_timelines.contains(file.as_str())
                    && !in_timelines.contains(&serde_json::to_string(file).unwrap_or_default())
            })
        })
        .collect())
}

/// Delete the takes a project can do without; their files go to the Recycle Bin.
#[tauri::command]
pub async fn clean_unused_takes(desktop: State<'_, Desktop>, series: Id) -> Result<usize, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let mut removed = 0;
        for (take, _) in unused(&desktop, series)? {
            let result = crate::deletion::delete(&desktop, DeleteKind::Take, take)?;
            removed += 1;
            // The files were parked for undo; this clean-up hands them to the Recycle Bin instead.
            for parked in result.recovery_path.iter().flat_map(|p| p.lines()) {
                let parked = Path::new(parked);
                if parked.starts_with(desktop.root.join("deleted")) && parked.exists() {
                    trash::delete(parked).context("Could not move to the Recycle Bin")?;
                }
            }
        }
        Ok(removed)
    })
    .await
}

/// Temporary files that can go: work folders of finished AI runs, staged copies for Tela and
/// what earlier versions left in the data folder. Model warm-up files are kept.
fn temporary(desktop: &Desktop) -> Vec<PathBuf> {
    let temp = desktop.workspace().join("temp");
    let mut found = Vec::new();
    for dir in [temp.join("agent"), temp.join("cache")] {
        found.extend(fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()));
    }
    found.push(temp.join("tela").join("inputs"));
    // Older versions kept their temporary folder and work folders inside data.
    found.push(desktop.root.join("temp"));
    for old in ["runs", "assets", "exports", "output", "input"] {
        found.extend(
            fs::read_dir(desktop.root.join(old))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && files_in(p) == 0),
        );
    }
    found.retain(|p| p.exists() && !p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".lock")));
    found
}

#[tauri::command]
pub async fn temp_storage(desktop: State<'_, Desktop>) -> Result<u64, String> {
    let desktop = desktop.inner().clone();
    blocking(move || Ok(temporary(&desktop).iter().map(|p| size(p)).sum())).await
}

/// Send temporary files to the Recycle Bin. Only while nothing renders or exports.
#[tauri::command]
pub async fn clean_temp(desktop: State<'_, Desktop>) -> Result<u64, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let _idle = desktop.idle()?;
        let mut freed = 0;
        let mut failed = BTreeSet::new();
        for path in temporary(&desktop) {
            let bytes = size(&path);
            match trash::delete(&path) {
                Ok(()) => freed += bytes,
                Err(_) => {
                    failed.insert(path.display().to_string());
                }
            }
        }
        if freed == 0 && !failed.is_empty() {
            bail!("Some files are in use: {}", failed.into_iter().collect::<Vec<_>>().join(", "));
        }
        Ok(freed)
    })
    .await
}

/// How much disk a project's or an episode's folder uses, for the size on its card.
#[tauri::command]
pub async fn item_size(desktop: State<'_, Desktop>, kind: String, id: Id) -> Result<u64, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let kind = match kind.as_str() {
            "film" => DeleteKind::Film,
            "episode" => DeleteKind::Episode,
            _ => bail!("Choose a project or an episode"),
        };
        Ok(desktop.existing_folder(kind, id).map_or(0, |folder| size(&folder)))
    })
    .await
}

/// Bytes in a file or folder (links are not followed).
pub(crate) fn size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| size(&entry.path()))
        .sum()
}

fn files_in(path: &Path) -> usize {
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let path = entry.path();
            if path.is_dir() { files_in(&path) } else { 1 }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_count_every_file_inside() -> Result<()> {
        let root = tempfile::tempdir()?;
        fs::create_dir_all(root.path().join("a/b"))?;
        fs::write(root.path().join("a/x.bin"), [0; 10])?;
        fs::write(root.path().join("a/b/y.bin"), [0; 5])?;
        assert_eq!(size(root.path()), 15);
        assert_eq!(files_in(root.path()), 2);
        fs::create_dir(root.path().join("empty"))?;
        assert_eq!(files_in(&root.path().join("empty")), 0);
        Ok(())
    }
}
