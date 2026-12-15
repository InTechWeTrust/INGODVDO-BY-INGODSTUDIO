// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::desktop::{Desktop, media, selected_directory};
use anyhow::{Context, Result, ensure};
use ingod_contracts::*;
use ingod_media::{Clip, Kind, Timeline};
use ingod_project::{SceneImport, ShotImport};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
use tauri::State;

pub(crate) type Reply<T> = std::result::Result<T, String>;

pub(crate) fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub fn board(desktop: State<Desktop>, episode: Option<Id>) -> Reply<Board> {
    reply(desktop.db(|store| store.board(episode)))
}

#[tauri::command]
pub fn create_workspace(
    desktop: State<Desktop>,
    title: String,
    episode: String,
) -> Reply<(Id, Id)> {
    reply(desktop.db(|store| store.create_workspace(&title, &episode)))
}

#[tauri::command]
pub async fn runtime_status(desktop: State<'_, Desktop>) -> Reply<RuntimeStatus> {
    let desktop = desktop.inner().clone();
    blocking(move || read_runtime(&desktop)).await
}

pub(crate) fn read_runtime(desktop: &Desktop) -> Result<RuntimeStatus> {
    let settings = desktop.settings()?;
    let engine = desktop.tela(&settings);
    let (cpu_percent, ram_mib) = crate::hardware::usage();
    let devices = ingod_tela::configured_devices(&settings);
    let model_errors = engine
        .as_ref()
        .map(|tela| tela.model_errors(&settings, &devices))
        .unwrap_or_default();
    let tela_version = ingod_tela::verified_release(&settings.tela_binary)
        .ok()
        .map(|(_, version)| version.to_owned());
    let mut status = RuntimeStatus {
        data_root: desktop.root.display().to_string(),
        temp_folder: desktop.temp.display().to_string(),
        devices,
        model_standby: settings.model_standby,
        standby_models: desktop.warm.snapshot()?,
        tela_ready: tela_version.is_some() && ingod_tela::launcher(&settings.lsplug_binary).is_ok(),
        tela_version,
        recommended_tela: desktop.recommended_tela(),
        model_root_ready: ingod_tela::isolated_root(
            &settings
                .model_dir(ingod_contracts::ModelKind::Diffusion)
                .to_string_lossy(),
        )
        .is_ok(),
        media_ready: media(&settings).is_ok(),
        model_errors,
        free_bytes: fs2::available_space(&desktop.root).ok(),
        waiting_for_worker: desktop
            .waiting_for_worker
            .load(std::sync::atomic::Ordering::Relaxed),
        cpu_percent,
        ram_mib,
        loaded_models: Vec::new(),
    };
    status.loaded_models = crate::loaded::loaded(desktop, &status);
    Ok(status)
}

#[tauri::command]
pub fn get_settings(desktop: State<Desktop>) -> Reply<Settings> {
    reply(desktop.settings())
}

#[tauri::command]
pub async fn save_settings(
    app: tauri::AppHandle,
    desktop: State<'_, Desktop>,
    mut settings: Settings,
) -> Reply<()> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        // The Settings page does not hold GODO's instructions (the chat bar does): keep the saved ones.
        // The same for GODO's own brain choice, set in its chat panel.
        let saved = desktop.settings().unwrap_or_default();
        settings.godo_instructions = saved.godo_instructions;
        settings.godo_brain = saved.godo_brain;
        update_settings(&desktop, &settings)?;
        // A projects folder chosen just now plays in the app without a restart.
        use tauri::Manager;
        app.asset_protocol_scope().allow_directory(desktop.projects_root(), true)?;
        Ok(())
    })
    .await
}

pub(crate) fn update_settings(desktop: &Desktop, settings: &Settings) -> Result<()> {
    settings.budget.validate().map_err(anyhow::Error::msg)?;
    settings.brain.validate().map_err(anyhow::Error::msg)?;
    if let Some(choice) = &settings.godo_brain {
        choice.validate().map_err(anyhow::Error::msg)?;
    }
    settings.audit.validate().map_err(anyhow::Error::msg)?;
    if !settings.model_root.trim().is_empty() {
        // Whatever folder the user picks, the kind folders are made inside it.
        crate::model_layout::ensure_layout(
            &ingod_tela::isolated_root(&settings.model_root)?,
            settings.diffusion_elsewhere(),
        )?;
    }
    if settings.diffusion_elsewhere() {
        ensure!(
            std::path::Path::new(settings.diffusion_folder.trim()).is_dir(),
            "Tela models folder not found: {}",
            settings.diffusion_folder.trim()
        );
    }
    if !settings.lsplug_binary.trim().is_empty() {
        ingod_tela::launcher(&settings.lsplug_binary)?;
    }
    ensure!(
        settings
            .gpu_ids
            .iter()
            .all(|id| ingod_tela::valid_gpu_uuid(id)),
        "Use a full GPU UUID from the dashboard, or leave GPU selection blank"
    );
    for (path, label) in [
        (&settings.input_folder, "Folder Input"),
        (&settings.export_folder, "Folder Output"),
    ] {
        if !path.trim().is_empty() {
            selected_directory(path, label)?;
        }
    }
    // A new projects folder takes the existing projects with it.
    desktop.move_projects(&settings.projects_folder)?;
    desktop.db(|store| store.save_settings(settings))?;
    release_if_off(desktop, settings.model_standby);
    Ok(())
}

fn release_if_off(desktop: &Desktop, mode: ingod_contracts::StandbyMode) {
    if mode == ingod_contracts::StandbyMode::Off
        && let Err(e) = desktop.warm.free()
    {
        eprintln!("Model Standby will stop after current job: {e}");
    }
}

#[tauri::command]
pub async fn set_model_standby(
    desktop: State<'_, Desktop>,
    mode: ingod_contracts::StandbyMode,
) -> Reply<()> {
    let desktop = desktop.inner().clone();
    blocking(move || change_standby(&desktop, mode)).await
}

pub(crate) fn change_standby(desktop: &Desktop, mode: ingod_contracts::StandbyMode) -> Result<()> {
    desktop.db(|store| {
        let settings = Settings {
            model_standby: mode,
            ..store.settings()?
        };
        store.save_settings(&settings)
    })?;
    release_if_off(desktop, mode);
    Ok(())
}

#[tauri::command]
pub async fn plan_render(
    desktop: State<'_, Desktop>,
    spec: RenderSpec,
    total_mib: u64,
) -> Reply<Value> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let settings = desktop.settings()?;
        ingod_tela::dry_run(
            &settings.model_standby.apply(&spec),
            &settings.budget,
            total_mib,
            Some(&settings.tela_binary),
        )
    })
    .await
}

#[tauri::command]
pub async fn doctor(desktop: State<'_, Desktop>) -> Reply<Value> {
    let desktop = desktop.inner().clone();
    blocking(move || diagnose(&desktop)).await
}

pub(crate) fn diagnose(desktop: &Desktop) -> Result<Value> {
    let settings = desktop.settings()?;
    let engine = desktop.tela(&settings)?;
    let work = desktop.work("cache")?;
    let device = ingod_tela::configured_devices(&settings)
        .into_iter()
        .find(|device| device.enabled)
        .ok_or_else(|| anyhow::anyhow!("No selected CUDA GPU is online"))?;
    let _slot = desktop.reserve_compute()?;
    engine.doctor(&work, &device)
}

#[tauri::command]
pub fn create_series(desktop: State<Desktop>, title: String, description: String) -> Reply<Id> {
    reply(desktop.db(|store| store.create_series(&title, &description)))
}

#[tauri::command]
pub fn create_film(desktop: State<Desktop>, settings: FilmSettings) -> Reply<Id> {
    reply(desktop.db(|store| store.create_film(&settings)))
}

#[tauri::command]
pub fn update_film(desktop: State<Desktop>, series: Id, settings: FilmSettings) -> Reply<()> {
    reply(desktop.db(|store| store.update_film(series, &settings)).map(|()| desktop.refresh_folders(series)))
}

/// Rename a project from its card; every other setting stays as it is.
#[tauri::command]
pub fn rename_film(desktop: State<Desktop>, series: Id, title: String) -> Reply<()> {
    reply(
        desktop
            .db(|store| {
                let film = store.film(series)?;
                store.update_film(
                    series,
                    &ingod_contracts::FilmSettings {
                        title: title.trim().to_owned(),
                        description: film.description,
                        theme: film.theme,
                        aspect: film.aspect,
                        resolution: film.resolution,
                        dub_language: film.dub_language,
                        main_model: film.main_model,
                        realistic: film.realistic,
                    },
                )
            })
            .map(|()| desktop.refresh_folders(series)),
    )
}

#[tauri::command]
pub fn add_episode(desktop: State<Desktop>, series: Id, title: String) -> Reply<Id> {
    reply(desktop.db(|store| store.add_episode(series, &title)))
}

#[tauri::command]
pub fn series_aspect(desktop: State<Desktop>, series: Id, aspect: Aspect) -> Reply<()> {
    reply(desktop.db(|store| store.set_aspect(series, aspect)))
}

#[tauri::command]
pub fn move_episode(desktop: State<Desktop>, episode: Id, toward_start: bool) -> Reply<()> {
    reply((|| {
        desktop.db(|store| store.move_episode(episode, toward_start))?;
        desktop.refresh_folders(desktop.db(|store| store.episode_series(episode))?);
        Ok(())
    })())
}

#[tauri::command]
pub fn add_scene(
    desktop: State<Desktop>,
    episode: Id,
    title: String,
    description: String,
) -> Reply<Id> {
    reply(desktop.db(|store| store.add_scene(episode, &title, &description)))
}

#[tauri::command]
pub fn rename_scene(
    desktop: State<Desktop>,
    scene: Id,
    title: String,
    description: String,
) -> Reply<()> {
    reply(desktop.db(|store| store.rename_scene(scene, &title, &description)))
}

#[tauri::command]
pub fn add_shot(
    desktop: State<Desktop>,
    scene: Id,
    title: String,
    spec: RenderSpec,
    continues: bool,
) -> Reply<Id> {
    reply(create_shot(&desktop, scene, &title, &spec, continues))
}

/// How a clip joins the one before it: hard_cut or last_frame.
#[tauri::command]
pub fn set_join(desktop: State<Desktop>, shot: Id, join: String) -> Reply<()> {
    reply(desktop.db(|store| store.set_join(shot, &join)))
}

/// Hard cut: the clip starts fresh. Off: it continues from the last frame of the clip before it.
#[tauri::command]
pub fn set_hard_cut(desktop: State<Desktop>, shot: Id, hard_cut: bool) -> Reply<()> {
    reply(desktop.db(|store| store.set_hard_cut(shot, hard_cut)))
}

pub(crate) fn create_shot(
    desktop: &Desktop,
    scene: Id,
    title: &str,
    spec: &RenderSpec,
    continues: bool,
) -> Result<Id> {
    // New clips lip-sync by default: a clip with spoken lines speaks with its characters' voices.
    let mut spec = spec.clone();
    if desktop.settings()?.audit.lipsync
        && spec.prompt.contains("<d>")
        && spec.audio_file.is_none()
        && matches!(spec.audio, Audio::Silent | Audio::Generate)
    {
        spec.audio = Audio::Cast;
    }
    ingod_tela::validate_with_continuity(&spec, continues)?;
    let series = desktop.db(|store| store.scene_series(scene))?;
    desktop.check_render_media(series, &spec)?;
    desktop.db(|store| store.add_shot(scene, title, &spec, continues))
}

#[tauri::command]
pub fn rename_shot(
    desktop: State<Desktop>,
    shot: Id,
    title: String,
    expected_title: String,
) -> Reply<()> {
    reply((|| {
        desktop.db(|store| store.rename_shot_at(shot, &title, Some(&expected_title)))?;
        desktop.refresh_folders(desktop.db(|store| store.shot_folders(shot))?.series);
        Ok(())
    })())
}

#[tauri::command]
pub fn save_shot(desktop: State<Desktop>, shot: Id, spec: RenderSpec, revision: i64) -> Reply<()> {
    reply(update_shot_at(&desktop, shot, &spec, Some(revision)))
}

pub(crate) fn update_shot_at(
    desktop: &Desktop,
    shot: Id,
    spec: &RenderSpec,
    revision: Option<i64>,
) -> Result<()> {
    let (series, continues) = desktop.db(|store| store.shot_identity(shot))?;
    ingod_tela::validate_with_continuity(spec, continues)?;
    desktop.check_render_media(series, spec)?;
    desktop.db(|store| store.save_shot_at(shot, spec, revision))
}

#[tauri::command]
pub fn scene_visibility(
    desktop: State<Desktop>,
    scene: Id,
    hidden: bool,
    skipped: bool,
) -> Reply<()> {
    reply(desktop.db(|store| store.scene_visibility(scene, hidden, skipped)))
}

/// Move a clip to a place in a scene of the same episode (Timeline Editor drag and drop).
#[tauri::command]
pub fn move_shot(desktop: State<Desktop>, shot: Id, scene: Id, index: usize) -> Reply<()> {
    reply((|| {
        desktop.db(|store| store.move_shot(shot, scene, index))?;
        desktop.refresh_folders(desktop.db(|store| store.scene_series(scene))?);
        Ok(())
    })())
}

#[tauri::command]
pub fn move_scene(desktop: State<Desktop>, scene: Id, toward_start: bool) -> Reply<()> {
    reply((|| {
        desktop.db(|store| store.move_scene(scene, toward_start))?;
        desktop.refresh_folders(desktop.db(|store| store.scene_series(scene))?);
        Ok(())
    })())
}

#[tauri::command]
pub fn episode_automation(
    desktop: State<Desktop>,
    episode: Id,
    auto_qc: bool,
    repair: bool,
    seeds: Option<u8>,
    takes: Option<u8>,
) -> Reply<()> {
    reply(set_automation(&desktop, episode, auto_qc, repair, seeds, takes))
}

/// Smart Audit on/off, hunting on/off and, when given, the hunt's most renders and prompt versions.
pub(crate) fn set_automation(
    desktop: &Desktop,
    episode: Id,
    auto_qc: bool,
    repair: bool,
    seeds: Option<u8>,
    takes: Option<u8>,
) -> Result<()> {
    desktop.db(|store| {
        if seeds.is_some() || takes.is_some() {
            let current = store
                .episodes_for_film(store.episode_series(episode)?)?
                .into_iter()
                .find(|e| e.id == episode)
                .context("Episode not found")?;
            store.episode_hunt(
                episode,
                seeds.unwrap_or(current.hunt_seeds),
                takes.unwrap_or(current.hunt_takes),
            )?;
        }
        store.episode_automation(episode, auto_qc, repair)
    })
}

#[tauri::command]
pub fn enqueue(desktop: State<Desktop>, shot: Id) -> Reply<Id> {
    reply(desktop.db(|store| store.enqueue_shot(shot)))
}

#[tauri::command]
pub fn enqueue_episode(desktop: State<Desktop>, episode: Id) -> Reply<usize> {
    reply(desktop.db(|store| store.enqueue_episode(episode)))
}

#[tauri::command]
pub fn enqueue_batch(
    desktop: State<Desktop>,
    episode: Id,
    shots: Vec<Id>,
    upscale: Option<Mode>,
) -> Reply<usize> {
    reply(desktop.db(|store| store.enqueue_batch(episode, &shots, upscale)))
}

#[tauri::command]
pub fn enqueue_derived(
    desktop: State<Desktop>,
    take: Id,
    mode: Mode,
    mask: Option<String>,
    scale: Option<u8>,
    pick: Option<ingod_contracts::FacePick>,
) -> Reply<Id> {
    reply((|| {
        if mode == Mode::FaceFix && mask.is_none() {
            return desktop.db(|store| store.enqueue_face_follow(take, pick.unwrap_or_default()));
        }
        if scale == Some(4) && mode.is_upscale() {
            return desktop.db(|store| store.enqueue_derived_at(take, mode, None, Some(ingod_contracts::Upscaler::RelayX4)));
        }
        enqueue_processing(&desktop, take, mode, mask)
    })())
}

pub(crate) fn enqueue_processing(
    desktop: &Desktop,
    take: Id,
    mode: Mode,
    mask: Option<String>,
) -> Result<Id> {
    if let Some(file) = mask.as_deref() {
        let (series, _) = desktop.db(|store| store.shot_identity(store.take(take)?.shot_id))?;
        desktop.series_media(series, file)?;
    } else if mode == Mode::FaceFix {
        // No mask: the custom Tela FaceFix follows the largest face itself.
        return desktop.db(|store| store.enqueue_face_follow(take, ingod_contracts::FacePick::Largest));
    }
    desktop.db(|store| store.enqueue_derived(take, mode, mask))
}

#[tauri::command]
pub fn cancel_job(desktop: State<Desktop>, job: Id) -> Reply<()> {
    reply(desktop.db(|store| store.cancel(job)))
}

/// Clear old failures from "Needs you": one job, or every failure when `job` is left out.
#[tauri::command]
pub fn dismiss_failed_jobs(desktop: State<Desktop>, job: Option<Id>) -> Reply<usize> {
    reply(desktop.db(|store| store.dismiss_failed(job)))
}

#[tauri::command]
pub fn retry_job(desktop: State<Desktop>, job: Id) -> Reply<()> {
    reply(desktop.db(|store| store.retry(job)))
}

#[tauri::command]
pub fn review(desktop: State<Desktop>, take: Id, verdict: Review, notes: String) -> Reply<()> {
    reply(review_take(&desktop, take, verdict, &notes))
}

pub(crate) fn review_take(desktop: &Desktop, take: Id, verdict: Review, notes: &str) -> Result<()> {
    ensure!(notes.len() <= 24_000, "Review notes are too long");
    desktop.db(|store| {
        store.review_take(take, verdict, notes)?;
        if verdict == Review::NeedsFix {
            store.enqueue_auto_repair(take)?;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn select_take(desktop: State<Desktop>, shot: Id, take: Id) -> Reply<()> {
    reply(desktop.db(|store| store.select_take(shot, take)))
}

#[tauri::command]
pub fn assets(desktop: State<Desktop>, series: Id) -> Reply<Vec<Asset>> {
    reply(desktop.db(|store| store.assets(series)))
}

#[tauri::command]
pub fn update_asset(
    desktop: State<Desktop>,
    series: Id,
    asset: Id,
    title: String,
    description: String,
) -> Reply<()> {
    reply(desktop.db(|store| store.update_asset(series, asset, &title, &description)))
}

/// Use this version of a character, place or prop as its main picture from now on.
#[tauri::command]
pub fn promote_asset(desktop: State<Desktop>, series: Id, asset: Id) -> Reply<()> {
    reply(desktop.db(|store| store.promote_asset(series, asset)))
}

#[tauri::command]
pub async fn import_asset(
    desktop: State<'_, Desktop>,
    series: Id,
    title: String,
    kind: String,
    file: String,
    description: Option<String>,
) -> Reply<Id> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        copy_asset_with_description(
            &desktop,
            series,
            &title,
            &kind,
            &file,
            description.as_deref().unwrap_or_default(),
        )
    })
    .await
}

pub(crate) fn copy_asset(
    desktop: &Desktop,
    series: Id,
    title: &str,
    kind: &str,
    file: &str,
) -> Result<Id> {
    copy_asset_with_description(desktop, series, title, kind, file, "")
}

pub(crate) fn copy_asset_with_description(
    desktop: &Desktop,
    series: Id,
    title: &str,
    kind: &str,
    file: &str,
    description: &str,
) -> Result<Id> {
    let _task = desktop.task()?;
    let _media_guard = crate::deletion::media_guard(&desktop.root, true)?;
    desktop.db(|store| store.series_aspect(series))?;
    let source = ingod_tela::selected_file(file, "Reference media")?;
    let extension = source
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    ensure!(
        matches!(
            extension.as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "bmp"
                | "mp4"
                | "mov"
                | "webm"
                | "mkv"
                | "wav"
                | "mp3"
                | "m4a"
                | "flac"
                | "ogg"
                | "aac"
                | "opus"
        ),
        "Choose an image, video or audio file"
    );
    // AAC and Opus from the sound library are kept as WAV, which every part of the app reads.
    let transcode = matches!(extension.as_str(), "aac" | "opus");
    // Pictures and clips go to the project's refs\<kind> folder, sound to its sound folder,
    // named after the title (ต้นกล้า.png, ต้นกล้า_v2.png …).
    let stored_ext = if transcode { "wav".to_owned() } else { extension.clone() };
    let folder = crate::places::refs_folder(kind, &source);
    let base = desktop.series_dir(series)?;
    let dir = if folder.is_empty() { base.join("sound") } else { base.join("refs").join(folder) };
    fs::create_dir_all(&dir)?;
    let fallback = source.file_stem().and_then(|s| s.to_str()).unwrap_or("asset").to_owned();
    let copied = crate::places::versioned(&dir, &crate::places::safe_name(title, &fallback), &stored_ext);
    let stored = (|| {
        if transcode {
            let ffmpeg = ingod_tela::selected_file(&desktop.settings()?.ffmpeg_binary, "FFmpeg")?;
            let mut cmd = std::process::Command::new(ffmpeg);
            cmd.args(["-nostdin", "-v", "error", "-n", "-protocol_whitelist", "file,pipe", "-i"])
                .arg(&source)
                .args(["-vn", "-c:a", "pcm_s16le"])
                .arg(&copied)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null());
            let exit = ingod_process::run(&mut cmd, std::time::Duration::from_secs(600), || Ok(false))?;
            ensure!(exit.success() && copied.is_file(), "Could not convert the audio to WAV");
        } else {
            fs::copy(&source, &copied)?;
        }
        desktop.db(|store| {
            store.add_asset_with_description(
                series,
                title,
                kind,
                &dunce::canonicalize(&copied)?.to_string_lossy(),
                description,
            )
        })
    })();
    if stored.is_err() {
        let _ = fs::remove_file(&copied);
    }
    stored
}

#[tauri::command]
pub async fn director_draft(desktop: State<'_, Desktop>, idea: String) -> Reply<String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let settings = desktop.settings()?;
        let prompt = ingod_director::episode_prompt(&idea)?;
        let text = crate::brain::direct(
            &desktop,
            &settings,
            json!([{"role":"user","content":prompt}]),
        )?;
        Ok(serde_json::to_string_pretty(
            &ingod_director::parse_episode(&text)?,
        )?)
    })
    .await
}

#[tauri::command]
pub fn import_episode(
    desktop: State<Desktop>,
    series: Id,
    json: String,
    cue_audio: Option<bool>,
) -> Reply<Id> {
    reply(import_plan_with_audio(
        &desktop,
        series,
        &json,
        cue_audio.unwrap_or(false),
    ))
}

pub(crate) fn import_plan_with_audio(
    desktop: &Desktop,
    series: Id,
    json: &str,
    cue_audio: bool,
) -> Result<Id> {
    // Lip-sync by default: a shot with spoken lines speaks with its characters' voices.
    let lipsync = desktop.settings()?.audit.lipsync;
    ingod_director::parse_episode(json).and_then(|draft| {
        let scenes: Vec<_> = draft
            .scenes
            .into_iter()
            .map(|scene| SceneImport {
                title: scene.title,
                shots: scene
                    .shots
                    .into_iter()
                    .map(|shot| ShotImport {
                        continues: shot.continues(),
                        title: shot.title,
                        spec: RenderSpec {
                            mode: if shot.seconds > 15 {
                                Mode::LongVideo
                            } else {
                                Mode::TextVideo
                            },
                            audio: if lipsync && shot.prompt.contains("<d>") {
                                Audio::Cast
                            } else if cue_audio && crate::story::has_cues(&shot.prompt) {
                                Audio::Generate
                            } else {
                                Audio::Silent
                            },
                            prompt: shot.prompt,
                            seconds: shot.seconds,
                            ..RenderSpec::default()
                        },
                    })
                    .collect(),
            })
            .collect();
        desktop.db(|store| store.import_episode(series, &draft.title, &draft.synopsis, &scenes))
    })
}

#[tauri::command]
pub async fn export_episode(
    desktop: State<'_, Desktop>,
    episode: Id,
    subtitles: Option<String>,
) -> Reply<String> {
    let desktop = desktop.inner().clone();
    blocking(move || assemble_episode(&desktop, episode, subtitles)).await
}

/// Four frames at 24 fps: the dissolve over a join where a clip continues from the one before.
const JOIN_DISSOLVE: f64 = 4.0 / 24.0;
/// The most a clip loses at its head or tail where it holds still.
const STILL_TRIM: f64 = 0.5;

/// The episode's chosen takes laid end to end at the project's export size: the cut
/// `export_episode` makes, and the timeline an editor starts from before anything is saved.
/// Returns the project, the timeline and the takes it uses.
pub(crate) fn takes_timeline(desktop: &Desktop, episode: Id) -> Result<(Id, Timeline, Vec<Id>)> {
    let takes = desktop.db(|store| store.export_takes(episode))?;
    let ids: Vec<_> = takes.iter().map(|take| take.id).collect();
    let (series, (width, height)) = desktop.db(|store| {
        let series = store.episode_series(episode)?;
        let film = store.film(series)?;
        Ok((series, film.resolution.export_size(film.aspect)))
    })?;
    // A clip that opens on the last frame of the clip before it starts with a small jump in
    // place and colour: it dissolves in over that clip's last frames. Hard cuts stay cuts.
    let continues: std::collections::HashMap<Id, Id> = desktop
        .db(|store| store.scenes(episode))?
        .into_iter()
        .flat_map(|scene| scene.shots)
        .filter_map(|shot| shot.continues_from.map(|from| (shot.id, from)))
        .collect();
    // H3 often holds its first frames and settles into its end pose: trimmed (half a second at
    // most a side, never over speech) the cuts flow instead of stopping and starting. A join
    // where the next clip continues keeps both sides whole and dissolves instead.
    let media = media(&desktop.settings()?)?;
    let shots: Vec<Id> = takes.iter().map(|take| take.shot_id).collect();
    let mut start = 0.0;
    let mut clips = Vec::with_capacity(takes.len());
    for (index, take) in takes.into_iter().enumerate() {
        let previous = index.checked_sub(1).map(|i| shots[i]);
        let joins = previous.is_some() && continues.get(&take.shot_id) == previous.as_ref();
        let continued = shots.get(index + 1).is_some_and(|next| continues.get(next) == Some(&take.shot_id));
        let work = desktop.work("cache")?;
        let (head, tail) = media
            .still_ends(std::path::Path::new(&take.artifact), &work, STILL_TRIM)
            .unwrap_or((0.0, 0.0));
        let _ = fs::remove_dir_all(&work);
        let head = if joins { 0.0 } else { head };
        let tail = if continued { 0.0 } else { tail };
        let duration = (take.duration - head - tail).max(take.duration / 2.0);
        let dissolve = if joins { JOIN_DISSOLVE.min(duration / 4.0) } else { 0.0 };
        let mut clip = Clip::new(take.artifact, Kind::Video, (start - dissolve).max(0.0), duration);
        clip.trim = head;
        clip.fade = dissolve;
        start = clip.start + clip.duration;
        clips.push(clip);
    }
    let grade = ingod_contracts::DEFAULT_GRADE.to_owned();
    Ok((series, Timeline { width, height, clips, subtitles: None, revision: 0, grade }, ids))
}

pub(crate) fn assemble_episode(
    desktop: &Desktop,
    episode: Id,
    subtitles: Option<String>,
) -> Result<String> {
    let _task = desktop.task()?;
    let _media_guard = crate::deletion::media_guard(&desktop.root, true)?;
    let settings = desktop.settings()?;
    selected_directory(&settings.export_folder, "Folder Output")?;
    let (series, mut timeline, ids) = takes_timeline(desktop, episode)?;
    // SRT text only: "none" or an empty string means no subtitles.
    timeline.subtitles = subtitles.filter(|content| content.contains("-->"));
    let size = (timeline.width, timeline.height);
    let output = render_timeline(desktop, series, timeline, &settings)?;
    let output = publish_export(desktop, &settings, series, episode, &output)?;
    let preview = output.to_string_lossy();
    desktop.db(|store| store.publish_approved_export(episode, &ids, size, &preview))?;
    Ok(preview.into_owned())
}

/// A finished episode export: moved into the episode's `export` folder as `ep01.mp4`,
/// `ep01_v2.mp4` … (its subtitles beside it) and copied to `output\<project>\` for delivery.
/// Returns the file in the project folder.
pub(crate) fn publish_export(
    desktop: &Desktop,
    settings: &Settings,
    series: Id,
    episode: Id,
    rendered: &std::path::Path,
) -> Result<PathBuf> {
    let (_, number, _, _) = desktop.db(|store| store.episode_place(episode))?;
    let dir = desktop.episode_dir(episode)?.join("export");
    fs::create_dir_all(&dir)?;
    let target = crate::places::versioned(&dir, &format!("ep{number:02}"), "mp4");
    crate::places::move_file(rendered, &target)?;
    let subtitles = rendered.with_file_name("subtitles.srt");
    if subtitles.is_file() {
        let _ = crate::places::move_file(&subtitles, &target.with_extension("srt"));
    }
    let out_dir = desktop.output_dir(settings, series)?;
    let name = target.file_name().context("Missing export name")?.to_string_lossy().into_owned();
    let stem = name.trim_end_matches(".mp4");
    let delivered = crate::places::versioned(&out_dir, stem, "mp4");
    fs::copy(&target, &delivered).context("The export is in the project folder, but copying it to the output folder failed")?;
    if target.with_extension("srt").is_file() {
        let _ = fs::copy(target.with_extension("srt"), delivered.with_extension("srt"));
    }
    Ok(dunce::canonicalize(target)?)
}

#[tauri::command]
pub async fn export_timeline(
    desktop: State<'_, Desktop>,
    episode: Id,
    timeline: Timeline,
) -> Reply<String> {
    let desktop = desktop.inner().clone();
    blocking(move || write_timeline_export(&desktop, episode, timeline)).await
}

pub(crate) fn write_timeline_export(
    desktop: &Desktop,
    episode: Id,
    timeline: Timeline,
) -> Result<String> {
    let _task = desktop.task()?;
    let _media_guard = crate::deletion::media_guard(&desktop.root, true)?;
    let settings = desktop.settings()?;
    let series = desktop.db(|store| store.episode_series(episode))?;
    let output = render_timeline(desktop, series, timeline, &settings)?;
    let output = publish_export(desktop, &settings, series, episode, &output)?;
    Ok(output.to_string_lossy().into_owned())
}

fn render_timeline(
    desktop: &Desktop,
    series: Id,
    mut timeline: Timeline,
    settings: &Settings,
) -> Result<PathBuf> {
    for clip in &mut timeline.clips {
        clip.file = desktop
            .series_media(series, &clip.file)?
            .to_string_lossy()
            .into_owned();
    }
    let work = desktop.work("exports")?;
    media(settings)?.export(&timeline, &work)
}

#[tauri::command]
pub async fn save_timeline(
    desktop: State<'_, Desktop>,
    episode: Id,
    timeline: Timeline,
) -> Reply<u32> {
    let desktop = desktop.inner().clone();
    blocking(move || store_timeline(&desktop, episode, &timeline)).await
}

pub(crate) fn store_timeline(desktop: &Desktop, episode: Id, timeline: &Timeline) -> Result<u32> {
    let _task = desktop.task()?;
    let _media_guard = crate::deletion::media_guard(&desktop.root, true)?;
    ingod_media::validate(timeline)?;
    let series = desktop.db(|store| store.episode_series(episode))?;
    for clip in &timeline.clips {
        desktop.series_media(series, &clip.file)?;
    }
    let folder = desktop.data_dir("timelines")?;
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(folder.join(format!("{episode}.lock")))?;
    fs2::FileExt::lock_exclusive(&guard)?;
    let revision = read_timeline(desktop, episode)?.map_or(0, |stored| stored.revision);
    ensure!(
        timeline.revision == revision,
        "Timeline changed in another window or CLI; reload before saving"
    );
    let mut timeline = timeline.clone();
    timeline.revision = revision
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("Timeline revision limit reached"))?;
    let stage = folder.join(format!("{episode}-{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&stage, serde_json::to_vec_pretty(&timeline)?)?;
    fs::rename(stage, folder.join(format!("{episode}.json")))?;
    Ok(timeline.revision)
}

#[tauri::command]
pub fn load_timeline(desktop: State<Desktop>, episode: Id) -> Reply<Option<Timeline>> {
    reply(read_timeline(&desktop, episode))
}

#[tauri::command]
pub async fn timeline_source(desktop: State<'_, Desktop>, series: Id, file: String) -> Reply<Clip> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let path = desktop.series_media(series, &file)?;
        let probe = media(&desktop.settings()?)?.probe(&path, &desktop.work("cache")?)?;
        let still = path.extension().is_some_and(|ext| {
            ["png", "jpg", "jpeg", "bmp", "webp"]
                .iter()
                .any(|name| ext.eq_ignore_ascii_case(name))
        });
        let (kind, duration) = match (probe.video, probe.audio, still) {
            (true, _, true) => (Kind::Image, 3.0),
            (true, _, false) => (Kind::Video, probe.video_end),
            (false, true, _) => (Kind::Audio, probe.audio_end),
            _ => anyhow::bail!("ไม่พบภาพหรือเสียงที่เปิดได้"),
        };
        ensure!(
            (0.04..=3600.0).contains(&duration),
            "ความยาวสื่อที่ใช้ตัดต่อได้คือ 0.04–3,600 วินาที"
        );
        Ok(Clip::new(
            path.to_string_lossy().into_owned(),
            kind,
            0.0,
            duration,
        ))
    })
    .await
}

pub(crate) fn read_timeline(desktop: &Desktop, episode: Id) -> Result<Option<Timeline>> {
    desktop.db(|store| store.episode_series(episode))?;
    let path = desktop
        .root
        .join("timelines")
        .join(format!("{episode}.json"));
    if !path.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&fs::read(
        desktop.file(&path)?,
    )?)?))
}

pub(crate) async fn blocking<T: Send + 'static>(
    action: impl FnOnce() -> Result<T> + Send + 'static,
) -> Reply<T> {
    let result = tauri::async_runtime::spawn_blocking(action)
        .await
        .map_err(|err| err.to_string())?;
    reply(result)
}
