// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The one-time move of files made before project folders existed (data\assets, data\runs,
//! data\exports, data\voices, input\sound, loose files in output) into the folders described in
//! `places.rs`.
//!
//! The database is copied to `data\backup` first. Each file is moved and its stored path
//! rewritten straight after, so a stop half way leaves nothing pointing at a missing file; the
//! next start goes on from there. `data\layout-2.done` marks the move as finished.

use crate::{Desktop, places};
use anyhow::{Context, Result};
use ingod_project::{FileKind, StoredFile, replace_paths};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const DONE: &str = "layout-2.done";

/// Move older files into project folders, once. Errors are logged; the app opens either way.
pub(crate) fn run(desktop: &Desktop) {
    if desktop.root.join(DONE).is_file() {
        return;
    }
    // Another window or the CLI is changing files: move them on a later start.
    let Ok(_guard) = crate::deletion::media_guard(&desktop.root, false) else { return };
    let mut log = Log::open(&desktop.root);
    match move_all(desktop, &mut log) {
        Ok(0) => {
            log.line("Finished.");
            if let Err(error) = fs::write(desktop.root.join(DONE), places::today()) {
                eprintln!("Mark the move into project folders as done: {error:#}");
            }
        }
        Ok(failed) => log.line(&format!("{failed} item(s) could not be moved; the next start tries again.")),
        Err(error) => log.line(&format!("Stopped: {error:#}")),
    }
}

struct Log(Option<fs::File>);

impl Log {
    fn open(root: &Path) -> Self {
        Self(fs::OpenOptions::new().create(true).append(true).open(root.join("layout-2.log")).ok())
    }

    fn line(&mut self, text: &str) {
        if let Some(file) = &mut self.0 {
            let _ = writeln!(file, "{} {text}", places::today());
        }
    }
}

fn move_all(desktop: &Desktop, log: &mut Log) -> Result<usize> {
    let root = desktop.root.clone();
    let olds = ["assets", "runs", "exports"].map(|folder| root.join(folder));
    let stored = desktop.db(|store| store.stored_files())?;
    let old = |path: &str| olds.iter().any(|dir| Path::new(path).starts_with(dir)) && Path::new(path).is_file();
    let voices_old = root.join("voices");
    let has_voices = fs::read_dir(&voices_old).map(|mut d| d.next().is_some()).unwrap_or(false);
    let sound_old = desktop.workspace().join("input").join("sound");
    let has_sound = sound_old.is_dir();
    if !stored.iter().any(|file| old(&file.path)) && !has_voices && !has_sound {
        return Ok(0);
    }
    let backups = root.join("backup");
    fs::create_dir_all(&backups)?;
    let backup = backups.join(format!("studio-before-project-folders-{}.sqlite3", places::today()));
    if !backup.exists() {
        desktop.db(|store| store.backup(&backup)).context("Back up the database")?;
        log.line(&format!("Database copied to {}", backup.display()));
    }
    let mut failed = 0;
    let mut done = BTreeSet::new();
    let mut moved: Vec<(String, String)> = Vec::new();

    // Takes: by take, oldest first, so take numbers follow the order they were made.
    let mut takes: Vec<_> = stored
        .iter()
        .filter(|f| f.kind == FileKind::TakeArtifact && old(&f.path))
        .map(|f| f.owner)
        .collect();
    takes.sort_unstable();
    takes.dedup();
    for take in takes {
        match desktop.file_take(take) {
            Ok(()) => log.line(&format!("take {take} moved")),
            Err(error) => {
                failed += 1;
                log.line(&format!("take {take}: {error:#}"));
            }
        }
    }

    // Covers, pictures, sound and exports.
    for file in stored.iter().filter(|f| f.kind != FileKind::TakeArtifact) {
        if !old(&file.path) || done.contains(&file.path) {
            continue;
        }
        let result = target(desktop, file).and_then(|to| {
            places::move_file(Path::new(&file.path), &to)?;
            let to = dunce::canonicalize(&to)?.to_string_lossy().into_owned();
            let pair = vec![(file.path.clone(), to.clone())];
            desktop.db(|store| store.rewrite_paths(&pair))?;
            // An export's subtitles travel with it.
            if file.kind == FileKind::EpisodeExport {
                let srt = Path::new(&file.path).with_file_name("subtitles.srt");
                if srt.is_file() {
                    let _ = places::move_file(&srt, &Path::new(&to).with_extension("srt"));
                }
            }
            Ok(to)
        });
        match result {
            Ok(to) => {
                done.insert(file.path.clone());
                moved.push((file.path.clone(), to));
            }
            Err(error) => {
                failed += 1;
                log.line(&format!("{}: {error:#}", file.path));
            }
        }
    }

    // Voice Masters and their samples, then the sound library's own folders.
    failed += move_voices(desktop, log, &mut moved);
    if has_sound {
        failed += move_children(&sound_old, &desktop.sound_root(), log);
        let _ = remove_empty(&sound_old);
    }
    failed += move_loose_outputs(desktop, log);

    // Timelines keep full paths of their clips.
    if !moved.is_empty() {
        for entry in fs::read_dir(root.join("timelines"))?.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "json") {
                let text = fs::read_to_string(&path)?;
                let next = replace_paths(&text, &moved);
                if next != text {
                    fs::write(&path, next)?;
                }
            }
        }
    }
    for dir in olds {
        let _ = remove_empty_children(&dir);
    }
    log.line(&format!("{} file(s) moved into project folders", moved.len()));
    Ok(failed)
}

/// Where an older file goes: covers to `covers`, exports to the episode's `export`, pictures and
/// sound by kind under `refs` and `sound`.
fn target(desktop: &Desktop, file: &StoredFile) -> Result<PathBuf> {
    let from = Path::new(&file.path);
    let extension = from.extension().and_then(|e| e.to_str()).unwrap_or("bin").to_ascii_lowercase();
    Ok(match file.kind {
        FileKind::SeriesCover => {
            let dir = desktop.series_dir(file.owner)?.join("covers");
            fs::create_dir_all(&dir)?;
            places::versioned(&dir, "project", &extension)
        }
        FileKind::EpisodeCover => {
            let (series, number, _, _) = desktop.db(|store| store.episode_place(file.owner))?;
            let dir = desktop.series_dir(series)?.join("covers");
            fs::create_dir_all(&dir)?;
            places::versioned(&dir, &format!("ep{number:02}"), &extension)
        }
        FileKind::EpisodeExport => {
            let (_, number, _, _) = desktop.db(|store| store.episode_place(file.owner))?;
            let dir = desktop.episode_dir(file.owner)?.join("export");
            fs::create_dir_all(&dir)?;
            places::versioned(&dir, &format!("ep{number:02}"), &extension)
        }
        FileKind::Asset => {
            let (series, kind) = desktop.db(|store| store.asset_kind(file.owner))?;
            let base = desktop.series_dir(series)?;
            let dir = if file.title.starts_with("Cover · ") {
                base.join("covers")
            } else {
                match places::refs_folder(&kind, from) {
                    "" => base.join("sound"),
                    folder => base.join("refs").join(folder),
                }
            };
            fs::create_dir_all(&dir)?;
            let fallback = from.file_stem().and_then(|s| s.to_str()).unwrap_or("asset");
            places::versioned(&dir, &places::safe_name(&file.title, fallback), &extension)
        }
        // Takes move with their own files (`Desktop::file_take`); a stray preview or last frame
        // of a take whose video is gone stays where it is.
        FileKind::TakeArtifact | FileKind::TakeThumbnail | FileKind::TakeTail => {
            anyhow::bail!("Take file without its take")
        }
    })
}

/// `data\voices\<id>` → `sound\voice-masters\<id>`, and the Voice Master samples and voice lines
/// from the output folder → `sound\voice-lines`.
fn move_voices(desktop: &Desktop, log: &mut Log, moved: &mut Vec<(String, String)>) -> usize {
    let old = desktop.root.join("voices");
    let Ok(new) = desktop.voices_dir() else { return 1 };
    let mut failed = 0;
    let mut rewrites = Vec::new();
    for entry in fs::read_dir(&old).into_iter().flatten().flatten() {
        let from = entry.path();
        let to = new.join(entry.file_name());
        if to.exists() {
            continue;
        }
        match fs::rename(&from, &to) {
            Ok(()) => {
                let (a, b) = (format!("{}\\", from.display()), format!("{}\\", to.display()));
                rewrites.push((a, b));
            }
            Err(error) => {
                failed += 1;
                log.line(&format!("{}: {error}", from.display()));
            }
        }
    }
    // Samples and lines that were written to the output folder.
    let mut lines = BTreeMap::new();
    if let (Ok(settings), Ok(dir)) = (desktop.settings(), desktop.voice_lines_dir())
        && let Ok(output) = crate::desktop::selected_directory(&settings.export_folder, "Folder Output")
    {
        for entry in fs::read_dir(&output).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if (name.starts_with("voice-") && name.ends_with(".wav")) && entry.path().is_file() {
                let to = dir.join(&name);
                match places::move_file(&entry.path(), &to) {
                    Ok(()) => {
                        lines.insert(entry.path(), to);
                    }
                    Err(error) => {
                        failed += 1;
                        log.line(&format!("{name}: {error:#}"));
                    }
                }
            }
        }
    }
    for (from, to) in &lines {
        rewrites.push((from.display().to_string(), to.display().to_string()));
    }
    // Voice Master records keep the full path of their sample and of the copy they wrote out.
    for entry in fs::read_dir(&new).into_iter().flatten().flatten() {
        let record = entry.path().join("master.json");
        if let Ok(text) = fs::read_to_string(&record) {
            let next = replace_paths(&text, &rewrites);
            if next != text {
                let _ = fs::write(&record, next);
            }
        }
    }
    if !rewrites.is_empty() {
        if let Err(error) = desktop.db(|store| store.rewrite_paths(&rewrites)) {
            failed += 1;
            log.line(&format!("Voice paths: {error:#}"));
        }
        moved.extend(rewrites);
        log.line(&format!("Voice Masters and voice lines moved to {}", desktop.sound_root().display()));
    }
    failed
}

/// Older copies the app wrote straight into the output folder (`take-<job>-<id>.mp4`,
/// `episode-<id>.mp4`): into `output\<project>\` (takes under `takes`). Nothing is deleted.
fn move_loose_outputs(desktop: &Desktop, log: &mut Log) -> usize {
    let Ok(settings) = desktop.settings() else { return 0 };
    let Ok(output) = crate::desktop::selected_directory(&settings.export_folder, "Folder Output") else {
        return 0;
    };
    // Which project each older episode export belongs to, from its delivery record.
    let mut episode_of = BTreeMap::new();
    for entry in fs::read_dir(desktop.root.join("exports")).into_iter().flatten().flatten() {
        let marker = entry.path().join("ingodvdo-delivery.json");
        if let Ok(value) = fs::read_to_string(&marker).map(|t| serde_json::from_str::<serde_json::Value>(&t))
            && let Ok(value) = value
            && let (Some(file), Some(episode)) = (value["file"].as_str(), value["owner"]["episode"].as_i64())
        {
            episode_of.insert(PathBuf::from(file), episode);
        }
    }
    let mut failed = 0;
    for entry in fs::read_dir(&output).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !path.is_file() {
            continue;
        }
        let series = if let Some(rest) = name.strip_prefix("take-") {
            rest.split('-').next().and_then(|job| job.parse().ok()).and_then(|job| {
                desktop.db(|store| store.job_series(job)).ok().flatten().map(|s| (s, true))
            })
        } else if name.starts_with("episode-") {
            episode_of
                .get(&path)
                .and_then(|episode| desktop.db(|store| store.episode_place(*episode)).ok())
                .map(|(series, ..)| (series, false))
        } else {
            None
        };
        let Some((series, take)) = series else { continue };
        let result = desktop.output_dir(&settings, series).and_then(|dir| {
            let dir = if take { dir.join("takes") } else { dir };
            fs::create_dir_all(&dir)?;
            places::move_file(&path, &dir.join(&name))
        });
        if let Err(error) = result {
            failed += 1;
            log.line(&format!("{name}: {error:#}"));
        }
    }
    failed
}

/// Move everything inside `from` into `to` (skipping names already there).
fn move_children(from: &Path, to: &Path, log: &mut Log) -> usize {
    let mut failed = 0;
    for entry in fs::read_dir(from).into_iter().flatten().flatten() {
        let target = to.join(entry.file_name());
        if target.exists() {
            if entry.path().is_dir() {
                failed += move_children(&entry.path(), &target, log);
            }
            continue;
        }
        let _ = fs::create_dir_all(to);
        if let Err(error) = fs::rename(entry.path(), &target) {
            failed += 1;
            log.line(&format!("{}: {error}", entry.path().display()));
        }
    }
    failed
}

fn remove_empty(dir: &Path) -> std::io::Result<()> {
    remove_empty_children(dir)?;
    if fs::read_dir(dir)?.next().is_none() {
        fs::remove_dir(dir)?;
    }
    Ok(())
}

/// Remove empty folders inside `dir` (the old uuid folders after their files moved out).
fn remove_empty_children(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)?.flatten() {
        if entry.file_type()?.is_dir() {
            let _ = remove_empty(&entry.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::RenderSpec;
    use ingod_project::Finished;

    /// A project made the old way: a take in data\runs, a picture in data\assets and a Voice
    /// Master in data\voices.
    fn old_project(desktop: &Desktop) -> Result<(i64, i64, PathBuf)> {
        let run = desktop.work("runs")?;
        let video = run.join("take.mp4");
        fs::write(&video, b"video")?;
        fs::write(run.join("preview.png"), b"png")?;
        let picture = desktop.work("assets")?.join("hero.png");
        fs::write(&picture, b"hero")?;
        let voice = desktop.root.join("voices").join("1b25ff3f-78ac-4670-b6e2-1ef5e75bd1e8");
        fs::create_dir_all(&voice)?;
        fs::write(voice.join("master.json"), b"{}")?;
        let (series, take) = desktop.db(|store| {
            let (series, episode) = store.create_workspace("หมัดสายฟ้า", "ตอนที่ 1")?;
            let scene = store.add_scene(episode, "ฉาก", "")?;
            let shot = store.add_shot(scene, "เปิดเรื่อง", &RenderSpec::default(), false)?;
            store.add_asset(series, "ต้นกล้า", "character", &picture.to_string_lossy())?;
            store.enqueue_shot(shot)?;
            let claim = store.claim_ready("fixture", None, |_, _| Ok(()))?.context("no job")?;
            let take = store.finish(
                &claim.job,
                &Finished {
                    artifact: video.to_string_lossy().into_owned(),
                    thumbnail: Some(run.join("preview.png").to_string_lossy().into_owned()),
                    tail: None,
                    duration: 1.0,
                    elapsed_ms: 1,
                    peak_vram_mib: None,
                    qc: None,
                    resolved_spec: None,
                    audit: None,
                },
            )?;
            Ok((series, take))
        })?;
        Ok((series, take, run))
    }

    #[test]
    fn old_files_move_into_project_folders_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let desktop = Desktop::open(dir.path().join("data"))?;
        let (series, take_id, old_run) = old_project(&desktop)?;
        run(&desktop);
        assert!(desktop.root.join(DONE).is_file());
        assert!(desktop.root.join("backup").read_dir()?.next().is_some(), "database copied first");
        let project = desktop.series_dir(series)?;
        let take = desktop.db(|store| store.take(take_id))?;
        let clip = project.join("ep01 ตอนที่ 1").join("clips");
        assert!(Path::new(&take.artifact).starts_with(&project), "{}", take.artifact);
        assert!(Path::new(&take.artifact).starts_with(&clip), "{}", take.artifact);
        assert!(take.artifact.ends_with("take01.mp4"));
        assert_eq!(fs::read(&take.artifact)?, b"video");
        assert!(take.thumbnail.as_deref().is_some_and(|t| t.ends_with("take01-preview.png") && Path::new(t).is_file()));
        assert!(!old_run.join("take.mp4").exists());
        let asset = desktop.db(|store| store.assets(series))?.remove(0);
        assert_eq!(Path::new(&asset.path), project.join("refs").join("characters").join("ต้นกล้า.png"));
        assert!(desktop.voices_dir()?.join("1b25ff3f-78ac-4670-b6e2-1ef5e75bd1e8").join("master.json").is_file());
        // A second start does nothing.
        let before = take.artifact.clone();
        run(&desktop);
        assert_eq!(desktop.db(|store| store.take(take_id))?.artifact, before);
        Ok(())
    }
}
