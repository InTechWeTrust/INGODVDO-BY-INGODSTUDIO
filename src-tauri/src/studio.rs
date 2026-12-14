// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands::{blocking, copy_asset, reply},
    desktop::{Desktop, media, selected_directory},
};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Asset, Id, ModelChoices, RenderLog, RenderSpec, StudioJob, StudioPreset};
use serde::Deserialize;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use tauri::{State, Window};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Picker {
    Folder,
    Program,
    Media,
    Canvas,
    Image,
    Video,
    Audio,
    Mask,
    Artifact,
    Project,
    Subtitles,
    Skill,
    Onnx,
}

#[tauri::command]
pub async fn pick_paths(
    window: Window,
    desktop: State<'_, Desktop>,
    kind: Picker,
    initial: Option<String>,
    multiple: bool,
    lang: Option<String>,
    series: Option<Id>,
) -> Result<Vec<String>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let mut dialog = window.dialog().file().set_parent(&window);
        let directory = initial
            .as_deref()
            .map(Path::new)
            .and_then(|path| {
                if path.is_dir() {
                    Some(path)
                } else {
                    path.parent().filter(|p| p.is_dir())
                }
            })
            .filter(|path| path.is_absolute())
            .map(Path::to_owned);
        let directory = match directory {
            // A project's own input folder first, else the shared one.
            None if !matches!(kind, Picker::Program | Picker::Folder) => series
                .and_then(|series| desktop.series_dir(series).ok())
                .map(|dir| dir.join("input"))
                .filter(|dir| fs::create_dir_all(dir).is_ok())
                .or_else(|| selected_directory(&desktop.settings().ok()?.input_folder, "Folder Input").ok()),
            directory => directory,
        };
        if let Some(dir) = directory {
            dialog = dialog.set_directory(dir);
        }
        let (th, en, ext): (&str, &str, &[&str]) = match kind {
            Picker::Folder => ("เลือกโฟลเดอร์", "Choose a folder", &[]),
            Picker::Program => ("เลือกไฟล์โปรแกรม", "Choose a program", &["exe"]),
            Picker::Media => (
                "เลือกสื่อ",
                "Choose media files",
                &[
                    "mp4", "mov", "mkv", "webm", "png", "jpg", "jpeg", "webp", "bmp", "wav", "mp3",
                    "m4a", "flac", "ogg",
                ],
            ),
            Picker::Canvas => (
                "เลือกภาพหรือวิดีโอต้นฉบับ",
                "Choose a source image or video",
                &[
                    "mp4", "mov", "mkv", "webm", "png", "jpg", "jpeg", "webp", "bmp",
                ],
            ),
            Picker::Image => (
                "เลือกภาพ",
                "Choose an image",
                &["png", "jpg", "jpeg", "webp", "bmp"],
            ),
            Picker::Video => ("เลือกวิดีโอ", "Choose a video", &["mp4", "mov", "mkv", "webm"]),
            Picker::Audio => (
                "เลือกไฟล์เสียง",
                "Choose an audio file",
                &["wav", "mp3", "m4a", "flac", "ogg"],
            ),
            Picker::Mask => ("เลือกมาสก์", "Choose a mask", &["png", "mp4"]),
            Picker::Artifact => ("เลือกผลงาน Tela", "Choose a Tela result", &["mp4", "png"]),
            Picker::Project => (
                "เลือกข้อมูลการเรนเดอร์",
                "Choose a render settings file",
                &["json", "mp4", "png"],
            ),
            Picker::Subtitles => ("เลือกซับไตเติล", "Choose a subtitles file", &["srt"]),
            Picker::Skill => ("เลือกไฟล์สกิล", "Choose a skill file", &["skill", "zip"]),
            Picker::Onnx => ("เลือกไฟล์โมเดล", "Choose a model file", &["onnx"]),
        };
        let title = if lang.as_deref() == Some("en") {
            en
        } else {
            th
        };
        dialog = dialog.set_title(title);
        if !ext.is_empty() {
            dialog = dialog.add_filter(title, ext);
        }
        let paths = if matches!(kind, Picker::Folder) {
            dialog.blocking_pick_folder().into_iter().collect()
        } else if multiple {
            dialog.blocking_pick_files().unwrap_or_default()
        } else {
            dialog.blocking_pick_file().into_iter().collect()
        };
        paths
            .into_iter()
            .map(|item| {
                let path = item.into_path()?;
                Ok(dunce::canonicalize(path)?.to_string_lossy().into_owned())
            })
            .collect()
    })
    .await
}

#[tauri::command]
pub async fn list_models(desktop: State<'_, Desktop>, root: String) -> Result<ModelChoices, String> {
    let desktop = desktop.inner().clone();
    // No root given: the Tela (Diffusion) folder in Settings, the one renders read.
    blocking(move || {
        let root = if root.trim().is_empty() {
            desktop.settings()?.model_dir(ingod_contracts::ModelKind::Diffusion).to_string_lossy().into_owned()
        } else {
            root
        };
        ingod_tela::model_choices(&root)
    })
    .await
}

#[tauri::command]
pub async fn import_picked_media(
    desktop: State<'_, Desktop>,
    episode: Option<Id>,
    series: Option<Id>,
    files: Vec<String>,
) -> Result<Vec<Asset>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        ensure!(
            (1..=16).contains(&files.len()),
            "เลือกไฟล์ได้ครั้งละ 1–16 รายการ"
        );
        let series = match series {
            Some(series) => series,
            None => desktop.db(|db| db.studio_target(episode))?.0,
        };
        files
            .iter()
            .map(|file| {
                let title = Path::new(file)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("สื่ออ้างอิง")
                    .chars()
                    .take(120)
                    .collect::<String>();
                let id = copy_asset(&desktop, series, &title, "media", file)?;
                desktop.db(|db| db.asset(id))
            })
            .collect()
    })
    .await
}

#[tauri::command]
pub fn studio_recent(
    desktop: State<Desktop>,
    episode: Option<Id>,
) -> Result<Vec<StudioJob>, String> {
    reply(desktop.db(|db| db.studio_recent(episode)))
}

#[tauri::command]
pub fn studio_presets(desktop: State<Desktop>) -> Result<Vec<StudioPreset>, String> {
    reply(desktop.db(|db| db.studio_presets()))
}

#[tauri::command]
pub fn save_studio_preset(
    desktop: State<Desktop>,
    name: String,
    spec: RenderSpec,
) -> Result<(), String> {
    reply(desktop.db(|db| db.save_studio_preset(&name, &spec)))
}

#[tauri::command]
pub fn delete_studio_preset(desktop: State<Desktop>, name: String) -> Result<(), String> {
    reply(desktop.db(|db| db.delete_studio_preset(&name)))
}

#[tauri::command]
pub async fn read_subtitles(file: String) -> Result<String, String> {
    blocking(move || {
        let path = ingod_tela::selected_file(&file, "SRT file")?;
        ensure!(extension(&path) == "srt", "Choose an SRT subtitle file");
        let text = ingod_process::read_text(&path, 128 * 1024)?;
        Ok(text.trim_start_matches('\u{feff}').to_owned())
    })
    .await
}

#[tauri::command]
pub async fn studio_prompt(
    desktop: State<'_, Desktop>,
    idea: String,
    seconds: Option<u16>,
    still: Option<bool>,
    offline: Option<bool>,
) -> Result<WrittenPrompt, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let seconds = seconds.unwrap_or(8);
        let still = still.unwrap_or(false);
        if offline.unwrap_or_default() {
            return Ok(WrittenPrompt {
                prompt: ingod_director::offline_h3(&idea, seconds, still)?,
                skill: None,
            });
        }
        rewrite_prompt(&desktop, &idea, seconds, still)
    })
    .await
}

/// A written prompt and the skill it really followed (`None`: the writer's own short rules,
/// because the skill is not installed or the prompt is for a still).
#[derive(Debug, serde::Serialize)]
pub struct WrittenPrompt {
    pub prompt: String,
    pub skill: Option<&'static str>,
}

pub fn rewrite_prompt(desktop: &Desktop, idea: &str, seconds: u16, still: bool) -> Result<WrittenPrompt> {
    let _task = desktop.task()?;
    let settings = desktop.settings()?;
    let references = ["<Picture ", "<Video ", "<Audio "].iter().any(|tag| idea.contains(tag));
    let guide = (!still).then(|| crate::skills::h3_prompt_guide(desktop, references)).flatten();
    let prompt = ingod_director::rewrite_guided(idea, seconds, still, guide.as_deref(), |messages| {
        crate::brain::chat(desktop, &settings, settings.prompt_model(), messages)
    })?;
    Ok(WrittenPrompt {
        prompt,
        skill: guide.is_some().then_some(crate::skills::H3_PROMPT_SKILL),
    })
}

#[tauri::command]
pub async fn prepare_mask_canvas(
    desktop: State<'_, Desktop>,
    episode: Option<Id>,
    file: String,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let (series, _) = desktop.db(|db| db.studio_target(episode))?;
        let input = desktop.series_media(series, &file)?;
        let work = desktop.work("assets")?;
        let path = media(&desktop.settings()?)?.first_frame(&input, &work)?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
}

#[tauri::command]
pub async fn save_painted_mask(
    desktop: State<'_, Desktop>,
    episode: Option<Id>,
    input: String,
    bytes: Vec<u8>,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        ensure!(
            (33..=512 * 1024).contains(&bytes.len())
                && bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"),
            "Invalid painted PNG mask"
        );
        let (series, _) = desktop.db(|db| db.studio_target(episode))?;
        desktop.series_media(series, &input)?;
        let dir = desktop.series_dir(series)?.join("refs").join("masks");
        fs::create_dir_all(&dir)?;
        let file = crate::places::versioned(&dir, "painted-mask", "png");
        fs::write(&file, bytes)?;
        let file = dunce::canonicalize(file)?;
        let path = file.to_string_lossy().into_owned();
        desktop.db(|db| db.add_asset(series, "มาสก์ที่วาด", "media", &path))?;
        Ok(path)
    })
    .await
}

#[tauri::command]
pub async fn create_refmod(
    desktop: State<'_, Desktop>,
    episode: Option<Id>,
    references: Vec<String>,
    name: String,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let (series, _) = desktop.db(|db| db.studio_target(episode))?;
        for file in &references {
            desktop.series_media(series, file)?;
        }
        with_gpu(&desktop, |engine, work, device| {
            engine.create_refmod(work, device, &name, &references)
        })
    })
    .await
}

#[tauri::command]
pub async fn quantize_model(
    desktop: State<'_, Desktop>,
    model: String,
    format: String,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || convert_model(&desktop, &model, &format)).await
}

pub fn convert_model(desktop: &Desktop, model: &str, format: &str) -> Result<String> {
    with_gpu(desktop, |engine, work, device| {
        engine.quantize(work, device, model, format)
    })
}

pub(crate) fn with_gpu(
    desktop: &Desktop,
    execute: impl FnOnce(&ingod_tela::Tela, &Path, &ingod_contracts::Device) -> Result<String>,
) -> Result<String> {
    let _task = desktop.task()?;
    let settings = desktop.settings()?;
    let device = ingod_tela::configured_devices(&settings)
        .into_iter()
        .find(|gpu| gpu.enabled)
        .context("ยังไม่มีการ์ดจอ CUDA ที่เปิดใช้")?;
    let _guard = desktop
        .hold_gpu(&device.uuid)?
        .context("การ์ดจอกำลังเรนเดอร์ รอให้งานจบก่อน")?;
    let _slot = desktop.reserve_compute()?;
    let engine = desktop.tela(&settings)?;
    let _model_guard = crate::desktop::hold_models(engine.model_root(), false)?;
    execute(&engine, &desktop.work("cache")?, &device)
}

#[tauri::command]
pub async fn free_tela_vram(desktop: State<'_, Desktop>) -> Result<usize, String> {
    let desktop = desktop.inner().clone();
    blocking(move || desktop.warm.free()).await
}

#[tauri::command]
pub async fn read_render_file(
    desktop: State<'_, Desktop>,
    file: String,
) -> Result<RenderSpec, String> {
    let desktop = desktop.inner().clone();
    blocking(move || load_render_spec(&desktop, &file)).await
}

pub fn load_render_spec(desktop: &Desktop, file: &str) -> Result<RenderSpec> {
    let path = ingod_tela::selected_file(file, "Render file")?;
    let text = match extension(&path).as_str() {
        "json" => ingod_process::read_text(&path, 256 * 1024)?,
        "png" => ingod_media::read_png_spec(&path)?,
        "mp4" => media(&desktop.settings()?)?.read_video_spec(&path, &desktop.work("cache")?)?,
        _ => anyhow::bail!("เลือก MP4, PNG หรือ JSON จาก INGODVDO"),
    };
    serde_json::from_str(&text).context("ไฟล์นี้ไม่มีค่าเรนเดอร์ INGODVDO ที่อ่านได้")
}

#[tauri::command]
pub async fn studio_import_take(
    desktop: State<'_, Desktop>,
    episode: Option<Id>,
    file: String,
    title: Option<String>,
) -> Result<Id, String> {
    let desktop = desktop.inner().clone();
    blocking(move || import_take(&desktop, episode, &file, title.as_deref())).await
}

pub fn import_take(
    desktop: &Desktop,
    episode: Option<Id>,
    file: &str,
    title: Option<&str>,
) -> Result<Id> {
    let _task = desktop.task()?;
    let source = ingod_tela::selected_file(file, "ผลงาน Tela")?;
    let format = extension(&source);
    ensure!(
        matches!(format.as_str(), "mp4" | "png"),
        "เลือก MP4 หรือ PNG ที่เรนเดอร์จาก INGODVDO"
    );
    let spec = load_render_spec(desktop, file)?;
    let title = title
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .or_else(|| {
            spec.prompt
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
        })
        .unwrap_or("ผลงาน Tela");
    let title: String = title.chars().take(100).collect();
    let settings = desktop.settings()?;
    let media = media(&settings)?;
    let work = desktop.work("runs")?;
    let artifact = work.join(format!("take.{format}"));
    copy_new(&source, &artifact)?;
    let probe = media.probe(&artifact, &work)?;
    let still = format == "png";
    ensure!(
        probe.video && (still || probe.video_end > 0.0),
        "เปิดผลงานนี้ไม่ได้"
    );
    let (preview, tail) = media.previews(&artifact, &work, still)?;
    let (_, episode) = desktop.db(|db| db.studio_target(episode))?;
    let imported = desktop.db(|db| {
        db.import_studio_take(
            episode,
            &title,
            &spec,
            ingod_project::ImportedTake {
                artifact: &artifact.to_string_lossy(),
                preview: &preview.to_string_lossy(),
                tail: tail.as_ref().map(|p| p.to_string_lossy()).as_deref(),
                duration: if still { 0.0 } else { probe.video_end },
            },
        )
    })?;
    // Into the studio folder beside the other studio takes.
    desktop.file_take(desktop.db(|db| db.take_for_job(imported))?)?;
    let _ = fs::remove_dir_all(&work);
    Ok(imported)
}

#[tauri::command]
pub async fn save_render_settings(
    window: Window,
    desktop: State<'_, Desktop>,
    take: Id,
    lang: Option<String>,
) -> Result<Option<String>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let take = desktop.db(|store| store.take(take))?;
        let spec = load_render_spec(&desktop, &take.artifact).unwrap_or(take.spec);
        let title = if lang.as_deref() == Some("en") {
            "Save Tela render settings"
        } else {
            "บันทึกค่าเรนเดอร์ Tela"
        };
        let bytes = serde_json::to_vec_pretty(&spec)?;
        let mut dialog = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(title)
            .add_filter("JSON", &["json"])
            .set_file_name(format!("INGODVDO-{}-tela.json", take.id));
        if let Ok(folder) = selected_directory(&desktop.settings()?.export_folder, "Folder Output")
        {
            dialog = dialog.set_directory(folder);
        }
        let Some(file) = dialog.blocking_save_file() else {
            return Ok(None);
        };
        let path = file.into_path()?;
        use std::io::Write;
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?
            .write_all(&bytes)?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

#[tauri::command]
pub async fn render_log(desktop: State<'_, Desktop>, job: Id) -> Result<RenderLog, String> {
    let desktop = desktop.inner().clone();
    blocking(move || read_render_log(&desktop, job)).await
}

pub(crate) fn read_render_log(desktop: &Desktop, id: Id) -> Result<RenderLog> {
    let job = desktop.db(|db| db.job(id))?;
    if job.stage.as_deref() == Some("imported") {
        return Ok(RenderLog {
            text: "นำเข้าไฟล์ที่เรนเดอร์ไว้แล้ว".into(),
            ..RenderLog::default()
        });
    }
    if job.attempt == 0 {
        return Ok(RenderLog::default());
    }
    let run = desktop
        .data_dir("runs")?
        .join(format!("job-{id}-attempt-{}", job.attempt));
    let mut report = RenderLog::default();
    if job.state == "running"
        && job.spec.options.live_preview
        && let Ok(path) = desktop.file(run.join(ingod_tela::PREVIEW_FILE))
        && let Some(data) = ingod_tela::read_live_preview(&path)
    {
        report.live_preview = Some((id, job.attempt, data));
    }
    let receipt = run.join("tela-request.json");
    if let Ok(path) = desktop.file(&receipt)
        && let Ok(value) =
            serde_json::from_str::<serde_json::Value>(&ingod_process::read_text(&path, 256 * 1024)?)
    {
        if let Some(launcher) = value["launcher"].as_str() {
            report
                .command
                .extend([launcher.to_owned(), "run".into(), "--".into()]);
        }
        report
            .command
            .extend(value["binary"].as_str().map(str::to_owned));
        if let Some(args) = value["arguments"].as_array() {
            report.command.extend(
                args.iter()
                    .filter_map(|arg| arg.as_str().map(str::to_owned)),
            );
        }
    }
    for name in ["doctor.log", "tela.log", "tela.stderr.log"] {
        if let Ok(path) = desktop.file(run.join(name)) {
            let mut file = fs::File::open(path)?;
            file.seek(SeekFrom::Start(
                file.metadata()?.len().saturating_sub(12 * 1024),
            ))?;
            let mut bytes = Vec::new();
            file.take(12 * 1024).read_to_end(&mut bytes)?;
            let text = String::from_utf8_lossy(&bytes).replace('\r', "\n");
            for line in text.lines() {
                let lower = line.to_ascii_lowercase();
                if let Some(progress) = lower
                    .strip_prefix("model standby progress: ")
                    .or_else(|| lower.strip_prefix("tela warm progress: "))
                    .and_then(|v| v.trim_end_matches('%').parse::<u32>().ok())
                {
                    report.progress_percent = Some(progress.min(100));
                }
                if let Some(sample) = lower.split_once("step").map(|(_, rest)| rest) {
                    for token in sample.split(|c: char| !c.is_ascii_digit() && c != '/') {
                        if let Some((step, total)) = token.split_once('/')
                            && let (Ok(step), Ok(total)) =
                                (step.parse::<u32>(), total.parse::<u32>())
                            && 0 < total
                            && total <= 100
                            && step <= total
                        {
                            report.step = Some(step);
                            report.steps = Some(total);
                        }
                    }
                }
            }
            if !text.trim().is_empty() {
                report
                    .text
                    .push_str(&format!("[{name}]\n{}\n", text.trim_end()));
            }
        }
    }
    Ok(report)
}

#[tauri::command]
pub fn reveal_results(desktop: State<Desktop>, take: Option<Id>) -> Result<(), String> {
    reply((|| {
        let mut explorer = std::process::Command::new("explorer.exe");
        if let Some(take) = take {
            let take = desktop.db(|db| db.take(take))?;
            let path = desktop.file(&take.artifact)?;
            explorer.arg(format!("/select,{}", path.display()));
        } else {
            explorer.arg(selected_directory(
                &desktop.settings()?.export_folder,
                "Folder Output",
            )?);
        }
        explorer.spawn()?;
        Ok(())
    })())
}

#[tauri::command]
pub fn open_tela_releases() -> Result<(), String> {
    reply((|| {
        std::process::Command::new("explorer.exe")
            .arg(ingod_tela::RELEASE_URL)
            .spawn()?;
        Ok(())
    })())
}

#[tauri::command]
pub fn studio_submit(
    desktop: State<Desktop>,
    episode: Option<Id>,
    title: Option<String>,
    spec: RenderSpec,
) -> Result<Id, String> {
    reply(submit(&desktop, episode, title.as_deref(), &spec))
}

pub(crate) fn submit(
    desktop: &Desktop,
    episode: Option<Id>,
    title: Option<&str>,
    spec: &RenderSpec,
) -> Result<Id> {
    ingod_tela::validate(spec)?;
    let (series, episode) = desktop.db(|db| db.studio_target(episode))?;
    desktop.check_render_media(series, spec)?;
    let inferred = spec
        .prompt
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(72)
        .collect::<String>();
    let title = title
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(if inferred.is_empty() {
            "งานเรนเดอร์"
        } else {
            inferred.as_str()
        });
    desktop.db(|db| db.enqueue_studio(episode, title, spec))
}

#[tauri::command]
pub async fn save_take_copy(
    window: Window,
    desktop: State<'_, Desktop>,
    take: Id,
    lang: Option<String>,
) -> Result<Option<String>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let take = desktop.db(|db| db.take(take))?;
        let source = desktop.file(&take.artifact)?;
        let extension = source
            .extension()
            .and_then(|value| value.to_str())
            .context("Unknown media type")?;
        let (title, filter) = if lang.as_deref() == Some("en") {
            ("Save a copy", "Result")
        } else {
            ("บันทึกสำเนาผลงาน", "ผลงาน")
        };
        let mut dialog = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(title)
            .add_filter(filter, &[extension])
            .set_file_name(format!("INGODVDO-{}.{}", take.id, extension));
        let settings = desktop.settings()?;
        let folder = Path::new(&settings.export_folder);
        if folder.is_absolute() && folder.is_dir() {
            dialog = dialog.set_directory(folder);
        }
        let Some(path) = dialog.blocking_save_file() else {
            return Ok(None);
        };
        let path = path.into_path()?;
        copy_new(&source, &path)?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
}

fn copy_new(source: &Path, path: &Path) -> Result<()> {
    let mut input = fs::File::open(source)?;
    let mut output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .context("เลือกชื่อไฟล์ใหม่เพื่อบันทึกสำเนา")?;
    let result = std::io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
    drop(output);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result?;
    Ok(())
}
