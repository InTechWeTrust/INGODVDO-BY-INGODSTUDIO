// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands::blocking,
    desktop::{Desktop, media},
};
use anyhow::{Result, ensure};
use ingod_contracts::{Id, VisualReport};
use std::sync::Mutex;
use tauri::State;

static REVIEW: Mutex<()> = Mutex::new(());

/// Resolve the requested take in the current workspace. No user path or executable is accepted.
#[tauri::command]
pub async fn inspect_take(desktop: State<'_, Desktop>, take: Id) -> Result<VisualReport, String> {
    let desktop = desktop.inner().clone();
    blocking(move || inspect(&desktop, take)).await
}

pub(crate) fn inspect(desktop: &Desktop, id: Id) -> Result<VisualReport> {
    let _task = desktop.task()?;
    let _media_guard = crate::deletion::media_guard(&desktop.root, true)?;
    let _slot = REVIEW
        .try_lock()
        .map_err(|_| anyhow::anyhow!("A clip check is already running"))?;
    let take = desktop.db(|db| db.take(id))?;
    let input = desktop.file(&take.artifact)?;
    let work = desktop.work("cache")?;
    let media = media(&desktop.settings()?)?;
    let probe = media.probe(&input, &work)?;
    ensure!(probe.video, "The selected take has no picture");
    let video = (take.duration > 0.0).then_some(&probe);
    let report = media.visual_qc(&input, &work, video, || Ok(false))?;
    let current = desktop.db(|db| db.take(id))?;
    ensure!(
        current.artifact == take.artifact && current.job_id == take.job_id,
        "The take changed during analysis. Run Visual QC again."
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::{Mode, RenderSpec, VisualIssue};
    use std::{env, path::PathBuf, process::Command};

    #[test]
    #[ignore = "requires explicit CPU FFmpeg and scratch directory"]
    fn review_uses_stored_take_and_never_changes_approval() -> Result<()> {
        let root =
            PathBuf::from(env::var("INGOD_TEST_WORK")?).join(uuid::Uuid::new_v4().to_string());
        let desktop = Desktop::open(root)?;
        let mut settings = desktop.settings()?;
        settings.ffmpeg_binary = env::var("INGOD_TEST_FFMPEG")?;
        settings.ffprobe_binary = env::var("INGOD_TEST_FFPROBE")?;
        desktop.db(|db| db.save_settings(&settings))?;
        let input = desktop.work("runs")?.join("still.png");
        let status = Command::new(&settings.ffmpeg_binary)
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "color=white",
                "-frames:v",
                "1",
                "-update",
                "1",
                "-c:v",
                "png",
                "-threads",
                "1",
            ])
            .arg(&input)
            .status()?;
        assert!(status.success());
        let spec = RenderSpec {
            mode: Mode::Still,
            ..Default::default()
        };
        let take = desktop.db(|db| {
            let (_, episode) = db.studio_target(None)?;
            db.import_studio_take(
                episode,
                "fixture",
                &spec,
                ingod_project::ImportedTake {
                    artifact: &input.to_string_lossy(),
                    preview: &input.to_string_lossy(),
                    tail: None,
                    duration: 0.0,
                },
            )?;
            Ok(db.studio_recent(Some(episode))?.remove(0).take.unwrap())
        })?;
        let exclusive = crate::deletion::media_guard(&desktop.root, false)?;
        assert!(inspect(&desktop, take.id).is_err());
        drop(exclusive);
        let report = inspect(&desktop, take.id)?;
        assert_eq!(report.findings[0].kind, VisualIssue::White);
        assert_eq!(report.samples, 1);
        let after = desktop.db(|db| db.take(take.id))?;
        assert_eq!(after.review, take.review);
        assert_eq!(after.notes, take.notes);
        assert!(inspect(&desktop, take.id + 10).is_err());
        Ok(())
    }
}
