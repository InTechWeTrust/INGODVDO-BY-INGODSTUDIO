// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands::blocking,
    desktop::{Desktop, media, selected_directory},
};
use anyhow::{Context, Result, ensure};
use ingod_contracts::Id;
use ingod_media::{ComparisonLayout, Motion};
use serde::Deserialize;
use tauri::State;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Horizontal,
    Vertical,
    Smooth,
    Slow,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReviewRequest {
    primary: Id,
    secondary: Option<Id>,
    audio: Option<Id>,
    kind: Kind,
}

enum Plan {
    Compare(ComparisonLayout, Id, usize),
    Motion(Motion),
}

impl ReviewRequest {
    fn plan(&self) -> Result<Plan> {
        ensure!(self.primary > 0, "Choose a video take");
        match self.kind {
            Kind::Horizontal | Kind::Vertical => {
                let b = self.secondary.context("Choose a second video take")?;
                ensure!(b > 0 && b != self.primary, "Select two distinct takes");
                let audio = self.audio.unwrap_or(self.primary);
                ensure!(
                    audio == self.primary || audio == b,
                    "Select audio from one of the two takes"
                );
                let layout = if matches!(self.kind, Kind::Horizontal) {
                    ComparisonLayout::Horizontal
                } else {
                    ComparisonLayout::Vertical
                };
                Ok(Plan::Compare(layout, b, usize::from(audio == b)))
            }
            Kind::Slow | Kind::Smooth => {
                ensure!(
                    self.secondary.is_none() && self.audio.is_none(),
                    "Interpolation uses a single take"
                );
                Ok(Plan::Motion(if matches!(self.kind, Kind::Slow) {
                    Motion::HalfSpeed
                } else {
                    Motion::Smooth
                }))
            }
        }
    }
}

/// A new take of the same clip at 48 or 60 frames a second, made on the CPU from `take`.
#[tauri::command]
pub async fn retime_take(desktop: State<'_, Desktop>, take: Id, fps: u16) -> Result<Id, String> {
    let desktop = desktop.inner().clone();
    blocking(move || retime(&desktop, take, fps)).await
}

pub(crate) fn retime(desktop: &Desktop, take: Id, fps: u16) -> Result<Id> {
    ensure!(matches!(fps, 48 | 60), "Choose 48 or 60 fps");
    let _task = desktop.task()?;
    let _guard = crate::deletion::media_guard(&desktop.root, true)?;
    let settings = desktop.settings()?;
    let (original, job) = desktop.db(|store| {
        let take = store.take(take)?;
        let job = store.job(take.job_id)?;
        ensure!(take.duration > 0.0 && !take.stale, "Choose a current video take");
        Ok((take, job))
    })?;
    let input = desktop.series_media(job.series_id, &original.artifact)?;
    let media = media(&settings)?;
    let work = desktop.work("runs")?;
    let output = media.interpolate(&input, Motion::Rate(fps), &work)?;
    let probe = media.probe(&output, &work)?;
    let (preview, tail) = media.previews(&output, &work, false)?;
    let mut spec = original.spec.clone();
    spec.fps = fps;
    // Saved beside the clip's other takes as take<NN>-<fps>fps.mp4.
    let place = desktop.take_place(original.shot_id)?;
    let stem = format!(
        "{}take{:02}{}-{fps}fps",
        place.prefix,
        crate::places::next_take(&place.dir, &place.prefix),
        crate::worker::take_suffix(&original.spec)
    );
    let mut saved = Vec::new();
    for (from, to) in [
        (Some(output.as_path()), format!("{stem}.mp4")),
        (Some(preview.as_path()), format!("{stem}-preview.png")),
        (tail.as_deref(), format!("{stem}-last.png")),
    ] {
        let Some(from) = from else { continue };
        let target = place.dir.join(to);
        crate::places::move_file(from, &target)?;
        saved.push(dunce::canonicalize(target)?.to_string_lossy().into_owned());
    }
    let _ = std::fs::remove_dir_all(&work);
    let (artifact, preview) = (saved[0].clone(), saved[1].clone());
    let tail = saved.get(2).cloned();
    desktop.db(|store| {
        store.add_processed_take(
            take,
            &spec,
            ingod_project::ImportedTake {
                artifact: &artifact,
                preview: &preview,
                tail: tail.as_deref(),
                duration: probe.video_end - probe.video_start,
            },
            &format!("{fps} fps"),
        )
    })
}

#[tauri::command]
pub async fn export_review(
    desktop: State<'_, Desktop>,
    request: ReviewRequest,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || export(&desktop, request)).await
}

pub(crate) fn export(desktop: &Desktop, request: ReviewRequest) -> Result<String> {
    let plan = request.plan()?;
    let _task = desktop.task()?;
    let _guard = crate::deletion::media_guard(&desktop.root, true)?;
    let settings = desktop.settings()?;
    selected_directory(&settings.export_folder, "Folder Output")?;
    let (a, job) = desktop.db(|store| {
        let take = store.take(request.primary)?;
        let job = store.job(take.job_id)?;
        ensure!(
            take.duration > 0.0 && job.shot_id == take.shot_id,
            "Expected a video take"
        );
        Ok((take, job))
    })?;
    let input = desktop.series_media(job.series_id, &a.artifact)?;
    let media = media(&settings)?;
    let output = match plan {
        Plan::Motion(motion) => media.interpolate(&input, motion, &desktop.work("exports")?)?,
        Plan::Compare(layout, id, audio) => {
            let b = desktop.db(|store| store.take(id))?;
            ensure!(
                b.duration > 0.0 && b.shot_id == a.shot_id,
                "Compare two video takes of the same shot"
            );
            let second = desktop.series_media(job.series_id, &b.artifact)?;
            media.compare_videos([&input, &second], layout, audio, &desktop.work("exports")?)?
        }
    };
    // Review videos are deliveries: output\<project>\review-take<id>.mp4.
    let dir = desktop.output_dir(&settings, job.series_id)?;
    let file = crate::places::versioned(&dir, &format!("review-take{}", request.primary), "mp4");
    crate::places::move_file(&output, &file)?;
    Ok(file.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    #[ignore = "requires INGOD_TEST_FFMPEG and INGOD_TEST_FFPROBE"]
    fn cpu_project_export_checks_scope_and_files_by_project() -> Result<()> {
        use ingod_contracts::{RenderSpec, Settings};
        use ingod_project::Finished;
        use std::{fs, path::Path, process::Command};
        let root = tempfile::tempdir()?;
        let desktop = Desktop::open(root.path().to_owned())?;
        let folder = root.path().join("delivery");
        fs::create_dir(&folder)?;
        let settings = Settings {
            ffmpeg_binary: std::env::var("INGOD_TEST_FFMPEG")?,
            ffprobe_binary: std::env::var("INGOD_TEST_FFPROBE")?,
            export_folder: folder.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let (_episode, first, other) = desktop.db(|store| {
            store.save_settings(&settings)?;
            let (series, episode) = store.create_workspace("fixture", "test")?;
            assert_eq!(store.episode_series(episode)?, series);
            let scene = store.add_scene(episode, "test", "")?;
            let shot = |title| store.add_shot(scene, title, &RenderSpec::default(), false);
            Ok((episode, shot("A")?, shot("B")?))
        })?;
        let make = |shot| -> Result<Id> {
            let input = desktop.work("runs")?.join("take.mp4");
            assert!(
                Command::new(&settings.ffmpeg_binary)
                    .args([
                        "-nostdin",
                        "-loglevel",
                        "error",
                        "-f",
                        "lavfi",
                        "-i",
                        "testsrc2=s=128x72:r=24:d=0.5",
                        "-c:v",
                        "libx264",
                        "-threads",
                        "2"
                    ])
                    .arg(&input)
                    .status()?
                    .success()
            );
            desktop.db(|store| {
                store.enqueue_shot(shot)?;
                let claim = store
                    .claim_ready("cpu-fixture", None, |_, _| Ok(()))?
                    .context("missing fixture")?;
                store.finish(
                    &claim.job,
                    &Finished {
                        artifact: input.to_string_lossy().into_owned(),
                        thumbnail: None,
                        tail: None,
                        duration: 0.5,
                        elapsed_ms: 1,
                        peak_vram_mib: None,
                        qc: None,
                        resolved_spec: None,
                        audit: None,
                    },
                )
            })
        };
        let (a, b, c) = (make(first)?, make(first)?, make(other)?);
        let pair = |secondary| ReviewRequest {
            primary: a,
            secondary: Some(secondary),
            audio: Some(a),
            kind: Kind::Horizontal,
        };
        assert!(export(&desktop, pair(c)).is_err());
        assert_eq!(fs::read_dir(&folder)?.count(), 0);
        let file = export(&desktop, pair(b))?;
        assert!(Path::new(&file).starts_with(&folder) && Path::new(&file).is_file());
        let motion = |kind| {
            export(
                &desktop,
                ReviewRequest {
                    primary: a,
                    secondary: None,
                    audio: None,
                    kind,
                },
            )
        };
        let smooth = motion(Kind::Smooth)?;
        let slow = motion(Kind::Slow)?;
        // Review videos are deliveries of the project: output\<project>\review-take<id>….
        for path in [&file, &smooth, &slow] {
            assert_eq!(Path::new(path).parent().and_then(|p| p.parent()), Some(folder.as_path()));
        }
        assert_ne!(smooth, slow);
        Ok(())
    }

    #[test]
    fn only_matching_audio_and_distinct_takes_are_accepted() {
        for request in [
            json!({"kind":"horizontal","primary":2,"secondary":2,"audio":2}),
            json!({"kind":"vertical","primary":2,"secondary":4,"audio":1}),
            json!({"kind":"horizontal","primary":3}),
            json!({"kind":"smooth","primary":3,"secondary":4}),
            json!({"kind":"slow","primary":-1}),
        ] {
            let value: ReviewRequest = serde_json::from_value(request).unwrap();
            assert!(value.plan().is_err());
        }
        let bad = json!({"kind":"smooth","primary":2,"path":"outside.mp4"});
        assert!(serde_json::from_value::<ReviewRequest>(bad).is_err());
    }

    #[test]
    fn plans_both_layouts_with_selected_sound_and_separate_motion() -> Result<()> {
        for name in ["horizontal", "vertical"] {
            let req: ReviewRequest =
                serde_json::from_value(json!({"kind":name,"primary":1,"secondary":2,"audio":2}))?;
            assert!(matches!(req.plan()?, Plan::Compare(_, 2, 1)));
        }
        for name in ["smooth", "slow"] {
            let req: ReviewRequest = serde_json::from_value(json!({"kind":name,"primary":1}))?;
            assert!(matches!(req.plan()?, Plan::Motion(_)));
        }
        Ok(())
    }
}
