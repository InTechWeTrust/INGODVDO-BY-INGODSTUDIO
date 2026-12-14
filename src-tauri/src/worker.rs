// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::desktop::{Desktop, QueueBusy, media};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Audio, Device, FacePick, Job, MaskOptions, Mode, PixelFormat, RenderSpec, Settings};
use ingod_project::{Claim, Finished};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

mod idle;
mod retry;

pub fn start(desktop: Desktop) {
    thread::spawn(move || {
        loop {
            match work_queue(&desktop, false) {
                Err(error) if error.is::<QueueBusy>() => {
                    desktop.waiting_for_worker.store(true, Ordering::Relaxed);
                    thread::sleep(Duration::from_secs(2));
                }
                Err(error) => {
                    eprintln!("Render queue: {error:#}");
                    break;
                }
                Ok(_) => break,
            }
        }
    });
}

#[derive(Default, serde::Serialize)]
pub struct DrainReport {
    reason: &'static str,
    attempted: usize,
    succeeded: usize,
    failed: usize,
    cancelled: usize,
}

struct Rendered {
    finished: Finished,
    /// Files moved into the clip's folder: removed again when the job was cancelled meanwhile.
    saved: Vec<PathBuf>,
}

pub fn work_queue(desktop: &Desktop, until_idle: bool) -> Result<DrainReport> {
    let _owner = desktop.own_queue()?;
    desktop.waiting_for_worker.store(false, Ordering::Relaxed);
    let (send, receive) = mpsc::channel::<(Job, Result<Rendered>)>();
    let mut previous_series = None;
    let mut active = 0;
    let mut completed = Vec::new();
    let mut report = DrainReport::default();
    let mut idle = idle::IdleLease::default();
    loop {
        completed.extend(receive.try_iter());
        completed.retain(|(job, result)| {
            let saved = desktop.db(|store| {
                if store.cancelled(job)? {
                    store.acknowledge_cancel(job)?;
                    if let Ok(rendered) = result {
                        for file in &rendered.saved {
                            if let Err(error) = fs::remove_file(file)
                                && error.kind() != std::io::ErrorKind::NotFound
                            {
                                eprintln!("Remove cancelled take {}: {error}", file.display());
                            }
                        }
                    }
                    return Ok("cancelled");
                }
                match result {
                    Ok(result) => store.finish(job, &result.finished).map(|_| "succeeded"),
                    Err(error) => store.fail(job, &format!("{error:#}")).map(|_| "failed"),
                }
            });
            match saved {
                Ok("succeeded") => report.succeeded += 1,
                Ok("failed") => report.failed += 1,
                Ok(_) => report.cancelled += 1,
                Err(error) => {
                    eprintln!("Persist job {}: {error:#}", job.id);
                    return true;
                }
            }
            report.attempted += 1;
            active -= 1;
            false
        });
        let dispatch = tick(desktop, &mut previous_series, &send, &mut active);
        if until_idle && active == 0 {
            desktop.warm.free()?;
            report.reason = dispatch?;
            return Ok(report);
        }
        if let Err(error) = dispatch {
            eprintln!("Dispatch: {error:#}");
        }
        let mode = desktop
            .db(|store| Ok(store.settings()?.model_standby))
            .unwrap_or_else(|e| {
                eprintln!("Cannot read Model Standby mode: {e}");
                ingod_contracts::StandbyMode::Off
            });
        if let Err(error) = idle.apply(Instant::now(), mode, active != 0, || {
            desktop.warm.free().map(drop)
        }) {
            eprintln!("Releasing idle Tela server: {error:#}");
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn tick(
    desktop: &Desktop,
    previous: &mut Option<i64>,
    send: &mpsc::Sender<(Job, Result<Rendered>)>,
    active: &mut usize,
) -> Result<&'static str> {
    // lsplug grants a single GPU lease across all devices on this host.
    if *active > 0 {
        return Ok("rendering");
    }
    let Ok(activity) = desktop.task() else {
        return Ok("app_updating");
    };
    if !desktop.db(|store| store.has_queued_jobs())? {
        return Ok("drained");
    }
    let settings = desktop.settings()?;
    let Ok(engine) = desktop.tela(&settings) else {
        return Ok("tela_setup_required");
    };
    if media(&settings).is_err() {
        return Ok("media_setup_required");
    }
    if desktop.brain_waiting() {
        return Ok("compute_busy");
    }
    let Some(slot) = desktop.try_compute_slot()? else {
        return Ok("compute_busy");
    };
    let mut devices = ingod_tela::configured_devices(&settings)
        .into_iter()
        .filter(|gpu| gpu.enabled)
        .peekable();
    if devices.peek().is_none() {
        return Ok("no_enabled_gpu");
    }
    for device in devices {
        let Ok(model_guard) = crate::desktop::hold_models(engine.model_root(), false) else {
            continue;
        };
        let Some(gpu_guard) = desktop.hold_gpu(&device.uuid)? else {
            continue;
        };
        if let Some(claim) = desktop.db(|store| {
            store.claim_ready(&device.uuid, *previous, |job, source| {
                let spec = settings
                    .budget
                    .apply(&settings.model_standby.apply(&job.spec), device.total_mib)
                    .map_err(anyhow::Error::msg)?;
                ingod_tela::validate_with_continuity(&spec, source.is_some())?;
                engine.check_assets(&settings, &spec, Some(&device))?;
                if let Some(frame) = source {
                    desktop.file(frame)?;
                }
                Ok(())
            })
        })? {
            *previous = Some(claim.job.series_id);
            let desktop = desktop.clone();
            let settings = settings.clone();
            let send = send.clone();
            let activity = desktop
                .task()
                .expect("Dispatch already holds a shared task lock");
            *active += 1;
            thread::spawn(move || {
                let _activity = activity;
                let _compute = crate::desktop::JobCompute::begin();
                let started = Instant::now();
                let result = retry::run(
                    claim,
                    |attempt| render(&desktop, &settings, &device, attempt, started),
                    |job| {
                        desktop.warm.stop(&device.uuid)?;
                        desktop.db(|store| store.restart_render_attempt(job))
                    },
                );
                // A headless drain can claim the next job immediately after notification.
                drop((gpu_guard, model_guard, slot));
                let _ = send.send(result);
            });
            break;
        }
    }
    drop(activity);
    Ok("waiting_for_inputs")
}

fn render(
    desktop: &Desktop,
    settings: &Settings,
    device: &Device,
    claim: &Claim,
    start: Instant,
) -> Result<Rendered> {
    let root = desktop.data_dir("runs")?;
    let work = root.join(format!(
        "job-{}-attempt-{}",
        claim.job.id, claim.job.attempt
    ));
    fs::create_dir(&work)?;
    let media = media(settings)?;
    let engine = desktop.tela(settings)?;
    desktop.warm.release_other_devices(&device.uuid)?;
    let set_stage = |stage| {
        if let Err(error) = desktop.db(|store| store.set_stage(&claim.job, stage)) {
            eprintln!("Job {} stage: {error:#}", claim.job.id);
        }
    };
    // Apply caps before creating the native canvas so the take and embedded
    // metadata describe the same resolved budgets sent to either Tela path.
    let mut spec = settings
        .budget
        .apply(
            &settings.model_standby.apply(&claim.job.spec),
            device.total_mib,
        )
        .map_err(anyhow::Error::msg)?;
    // A video clip that picks no model runs on the default one (10ErosMax Turbo) with its recipe.
    if let Some(model) = engine.default_video_model(settings, &spec) {
        spec.options.model = Some(model);
        ingod_contracts::apply_model_recipe(&mut spec);
    }
    // Never render over the memory budget: keep the model, then the resolution, then the length.
    let budget_note = crate::clip_cost::estimate(desktop, settings, &spec, Some(device))
        .ok()
        .map(|cost| {
            ingod_contracts::cost::fit(&spec, &cost).map(|fitted| {
                fitted.map(|fitted| {
                    let note = format!(
                        "Memory budget: {}×{} {} s was {} of {} tokens; rendered at {}×{} {} s.",
                        spec.width,
                        spec.height,
                        spec.seconds,
                        ingod_contracts::cost::short_tokens(cost.tokens),
                        ingod_contracts::cost::short_tokens(cost.capacity),
                        fitted.width,
                        fitted.height,
                        fitted.seconds
                    );
                    spec = fitted;
                    note
                })
            })
        })
        .transpose()
        .map_err(anyhow::Error::msg)?
        .flatten();
    // A hunt's new take: rewrite the prompt from what Smart Audit found before rendering it.
    let hunt_note = claim.job.prompt_fix.then(|| {
        set_stage("prompt_fix");
        crate::smart_audit::rewrite_for_hunt(desktop, settings, &claim.job, &mut spec)
    });
    // Reference pictures only hold the look when the prompt says who is in which picture.
    let tags_note = crate::picture_tags::tag(desktop, claim.job.series_id, &mut spec).unwrap_or_else(|e| {
        Some(format!("Reference pictures were not named in the prompt: {e:#}"))
    });
    // The notebook feeds Smart Audit and tells lip-sync who speaks; refresh it when clips changed.
    let checked = desktop.db(|store| store.automation_for_shot(claim.job.shot_id))?;
    let notebook_note = (checked || spec.audio == Audio::Cast)
        .then(|| {
            set_stage("notebook");
            crate::notebook::refresh_if_stale(desktop, claim.job.episode_id)
        })
        .flatten();
    // Lip-sync: find each speaker's voice (or make it) before the render.
    if spec.audio == Audio::Cast {
        set_stage("voices");
    }
    // The take keeps "the characters' voices" as its sound with the prompt and references from
    // before lip-sync, so a hunt's next render resolves the voices again instead of reusing them.
    let before_cast = (spec.audio == Audio::Cast)
        .then(|| {
            let options = (spec.options.storyboard.clone(), spec.options.guidance.audio_lock);
            (spec.audio_file.clone(), spec.prompt.clone(), spec.references.clone(), options)
        });
    let cast = crate::cast_voice::resolve(desktop, settings, &claim.job, &mut spec, &work);
    let prep_note = [budget_note, tags_note, notebook_note, hunt_note, cast.note]
        .into_iter()
        .flatten()
        .reduce(|a, b| format!("{a}\n{b}"));
    desktop.check_render_media(claim.job.series_id, &spec)?;
    // The checked voice track, placed in time for this clip inside the run's own folder.
    if cast.placed.is_some() {
        spec.audio_file = cast.placed;
    }
    // Voice Masters are the app's own files: they join the references after the project check.
    spec.references.extend(cast.voices);
    if let Some(frame) = claim.source_frame.as_deref() {
        desktop.series_media(claim.job.series_id, frame)?;
    }
    let cancelled = || desktop.db(|store| store.cancelled(&claim.job));
    let canvas = if spec.mode.is_upscale() || spec.mode.is_canvas_repair() {
        let input = spec
            .input
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("Missing input clip"))?;
        let probe = media.probe_cancellable(&desktop.file(input)?, &work, cancelled)?;
        if spec.mode.is_canvas_repair() && probe.audio && spec.audio == Audio::Silent {
            spec.audio = Audio::External;
            spec.audio_file = spec.input.clone();
        }
        Some(probe)
    } else {
        None
    };
    engine.record_models(settings, &mut spec, device)?;
    // FaceFix that follows a face (after PixelAI Labs' H3 FaceFix): the face is found and followed
    // on the CPU, Tela redraws a zoomed square around it and that is pasted back softly. Tela's own
    // face fix on the followed mask is the way back when the zoomed redraw fails.
    let mut face_zoom = None;
    if spec.mode == Mode::FaceFix
        && let Some(pick) = spec.options.face_pick
    {
        let source = canvas.as_ref().context("Missing input clip")?;
        let clip = desktop.file(spec.input.as_deref().context("Missing input clip")?)?;
        let follow = ingod_media::FaceFollow::new(std::path::Path::new(&settings.speech.python), &face_model()?)?;
        let frames = source.repair_frames()?;
        let track = media.face_track(&follow, &clip, &work.join("face"), pick == FacePick::Largest, frames, cancelled)?;
        spec.mask = Some(track.full_mask.to_string_lossy().into_owned());
        spec.options.face_pick = None;
        let mut zoom = spec.clone();
        zoom.mode = Mode::Inpaint;
        zoom.input = Some(track.crop.to_string_lossy().into_owned());
        zoom.mask = Some(track.crop_mask.to_string_lossy().into_owned());
        (zoom.width, zoom.height) = (ingod_media::FACE_ZOOM, ingod_media::FACE_ZOOM);
        zoom.audio = Audio::Silent;
        zoom.audio_file = None;
        // Half the sampling (denoise 0.5 on H3's shift 12) starts Tela at sigma 0.92.
        zoom.options.mask = MaskOptions { denoise: Some(0.92), ..MaskOptions::default() };
        face_zoom = Some((zoom, track, clip, follow, frames));
    }
    let still = spec.still_output();
    let mut native_spec = spec.clone();
    let mut canvas_frames = None;
    if let Some(source) = canvas.as_ref().filter(|_| spec.mode.is_canvas_repair()) {
        ensure!(
            (256..=4800).contains(&source.width)
                && (256..=4800).contains(&source.height)
                && source.width.is_multiple_of(2)
                && source.height.is_multiple_of(2),
            "Tela repair needs even canvas dimensions between 256 and 4800"
        );
        let original_size = (source.width, source.height);
        native_spec.width = source.width as u16;
        native_spec.height = source.height as u16;
        let aligned = ingod_tela::native_size(&native_spec);
        (native_spec.width, native_spec.height) = aligned;
        if !still {
            canvas_frames = Some(source.repair_frames()?);
        }
        let layout = ingod_media::CanvasLayout {
            source_size: original_size,
            aligned_size: aligned,
        };
        if (u64::from(aligned.0), u64::from(aligned.1)) != original_size {
            let path = desktop.file(
                spec.input
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("Missing canvas"))?,
            )?;
            let aligned =
                media.prepare_aligned_canvas(&path, &work, layout, !still, false, cancelled)?;
            native_spec.input = Some(aligned.to_string_lossy().into_owned());
        }
        let mask = desktop.file(
            spec.mask
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("Missing mask"))?,
        )?;
        let mask_video = mask
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"));
        let aligned_mask =
            media.prepare_aligned_canvas(&mask, &work, layout, mask_video, true, cancelled)?;
        native_spec.mask = Some(aligned_mask.to_string_lossy().into_owned());
    }
    let source = claim.source_frame.as_deref();
    let running = AtomicBool::new(true);
    let peak = AtomicU64::new(0);
    let output = thread::scope(|scope| {
        let sampler = scope.spawn(|| {
            while running.load(Ordering::Relaxed) {
                if let Some(gpu) = ingod_tela::devices()
                    .into_iter()
                    .find(|gpu| gpu.uuid == device.uuid)
                {
                    peak.fetch_max(gpu.used_mib, Ordering::Relaxed);
                }
                thread::park_timeout(Duration::from_secs(1));
            }
        });
        let whole = || {
            engine.render(
                ingod_tela::RenderTask {
                    settings,
                    spec: &native_spec,
                    work: &work,
                    device,
                    source,
                    canvas_frames,
                },
                &desktop.warm,
                || set_stage("render"),
                cancelled,
            )
        };
        let output = match &face_zoom {
            Some((zoom, track, clip, follow, frames)) => {
                let zoom_work = work.join("face-zoom");
                let zoomed = fs::create_dir_all(&zoom_work).map_err(anyhow::Error::from).and_then(|()| {
                    let redraw = engine.render(
                        ingod_tela::RenderTask {
                            settings,
                            spec: zoom,
                            work: &zoom_work,
                            device,
                            source: None,
                            canvas_frames: Some(*frames),
                        },
                        &desktop.warm,
                        || set_stage("render"),
                        cancelled,
                    )?;
                    let out = work.join("take.mp4");
                    media.face_paste(follow, clip, track, &redraw, &out, cancelled)?;
                    Ok(out)
                });
                match zoomed {
                    Err(error) if !cancelled().unwrap_or(true) => {
                        let _ = fs::write(work.join("facefix-zoom-failed.txt"), format!("{error:#}"));
                        whole()
                    }
                    other => other,
                }
            }
            None => whole(),
        };
        running.store(false, Ordering::Relaxed);
        sampler.thread().unpark();
        output
    })?;
    set_stage("media");
    let scale = ingod_tela::upscale_scale(&spec);
    let expected_size = canvas.as_ref().map_or(
        (
            u64::from(spec.width) * scale,
            u64::from(spec.height) * scale,
        ),
        |source| (source.width * scale, source.height * scale),
    );
    let expected_size = ingod_tela::latent_target(&native_spec).unwrap_or(expected_size);
    let mut probe = media.probe_cancellable(&output, &work, cancelled)?;
    if !spec.mode.is_upscale() && (probe.width, probe.height) != expected_size {
        let (native_width, native_height) = ingod_tela::native_size(&native_spec);
        if (probe.width, probe.height)
            == (
                u64::from(native_width) * scale,
                u64::from(native_height) * scale,
            )
        {
            let encoding = (!still).then_some((
                spec.options.crf.unwrap_or(16),
                spec.options.pixel_format.unwrap_or(PixelFormat::Yuv420p),
            ));
            media.crop_alignment(&output, &work, expected_size, encoding, cancelled)?;
            probe = media.probe_cancellable(&output, &work, cancelled)?;
        }
    }
    let mut embedded = spec.clone();
    if let Some(source) = &claim.source_frame {
        embedded.first_frame = Some(source.clone());
    }
    for file in embedded.media_files_mut() {
        // Files in the data folder are kept relative to it; project files keep their full path.
        let full = desktop.file(&*file)?;
        *file = full
            .strip_prefix(&desktop.root)
            .unwrap_or(&full)
            .to_string_lossy()
            .into_owned();
    }
    ensure!(
        probe.video && (still || probe.video_end > 0.0),
        "Output is missing decodable video"
    );
    let mut issues = Vec::new();
    if (probe.width, probe.height) != expected_size {
        issues.push("ขนาดภาพไม่ตรงกับค่าที่ขอ");
    }
    if let Some(input) = canvas {
        if !still
            && ((probe.video_end - probe.video_start) - (input.video_end - input.video_start)).abs()
                > 0.09
        {
            issues.push("ความยาวภาพเปลี่ยนจากคลิปต้นฉบับ");
        }
        let expects_audio = if spec.mode.is_upscale() {
            input.audio
        } else {
            spec.audio != Audio::Silent
        };
        if probe.audio != expects_audio {
            issues.push("แทร็กเสียงไม่ตรงกับต้นฉบับหรือค่าที่ขอ");
        } else if input.audio
            && probe.audio
            && (spec.mode.is_upscale() || claim.job.derived_from.is_some())
            && ((probe.audio_start - input.audio_start).abs() > 0.15
                || (probe.audio_end - input.audio_end).abs() > 0.15)
        {
            issues.push("ตำแหน่งหรือความยาวเสียงเปลี่ยนจากคลิปต้นฉบับ");
        }
    } else {
        if !still {
            let expected_frames = ingod_tela::frames(&spec);
            let duration = f64::from(expected_frames) / f64::from(spec.fps);
            if probe.frames.is_some_and(|frames| frames != expected_frames)
                || (probe.video_end - duration).abs() > 0.09
                || !probe
                    .fps
                    .is_some_and(|fps| (fps - f64::from(spec.fps)).abs() < 0.05)
            {
                issues.push("จำนวนเฟรม ความยาว หรือเฟรมเรตไม่ตรงกับค่าที่ขอ");
            }
        }
        if probe.audio != (spec.audio != Audio::Silent) {
            issues.push("แทร็กเสียงไม่ตรงกับโหมดเสียงที่ขอ");
        } else if spec.audio == Audio::Generate
            && (probe.audio_start > 0.15 || probe.audio_end < probe.video_end - 0.30)
        {
            issues.push("แทร็กเสียงที่เจนไม่ครอบคลุมคลิป");
        }
    }
    // A sound track that stops before the picture (a placed voice line) is run on in silence to
    // the end, so the sound does not drop out early in players and episode joins.
    if !still && probe.audio && probe.audio_end < probe.video_end - 0.05 {
        media.pad_audio(&output, &work, probe.video_end, cancelled)?;
        probe = media.probe_cancellable(&output, &work, cancelled)?;
    }
    let auto_qc = desktop.db(|store| store.automation_for_shot(claim.job.shot_id))?;
    ensure!(auto_qc || issues.is_empty(), "{}", issues.join(" · "));
    media.embed_render_spec(
        &output,
        &work,
        &serde_json::to_string(&embedded)?,
        cancelled,
    )?;
    let (preview, last) = media.previews_cancellable(&output, &work, still, cancelled)?;
    let elapsed_ms = start.elapsed().as_millis() as i64;
    let (qc, audit) = if auto_qc {
        let summary = format!(
            "ไฟล์ {}×{} · {:.3} วิ · {}",
            probe.width,
            probe.height,
            probe.video_end,
            if probe.audio {
                "มีแทร็กเสียง"
            } else {
                "ไม่มีแทร็กเสียง"
            }
        );
        set_stage("qc");
        let scan = media.visual_qc(
            &output,
            &work,
            if still { None } else { Some(&probe) },
            cancelled,
        );
        ensure!(!cancelled()?, "Cancelled during visual QC");
        let outcome = crate::smart_audit::audit(
            desktop,
            settings,
            &media,
            crate::smart_audit::Finished {
                job: &claim.job,
                spec: &spec,
                output: &output,
                work: &work,
                seconds: if still { 0.0 } else { probe.video_end },
                issues: &issues,
                visual: scan,
                source_frame: claim.source_frame.as_deref(),
                hunt_note: prep_note,
            },
            cancelled,
        )?;
        (
            Some((outcome.verdict, format!("{}\n{summary}", outcome.notes))),
            Some(outcome.report),
        )
    } else {
        (None, None)
    };
    let sampled = peak.load(Ordering::Relaxed);
    ensure!(!cancelled()?, "Cancelled before saving the output");
    // The take, its preview and its last frame move into the clip's own folder; logs and work
    // files stay in the run folder.
    let saved = save_take(desktop, claim, &spec, &output, &preview, last.as_deref())?;
    Ok(Rendered {
        finished: Finished {
            artifact: saved[0].to_string_lossy().into(),
            thumbnail: Some(saved[1].to_string_lossy().into()),
            tail: saved.get(2).map(|path| path.to_string_lossy().into_owned()),
            duration: if still { 0.0 } else { probe.video_end },
            elapsed_ms,
            peak_vram_mib: (sampled > 0).then_some(sampled as i64),
            qc,
            audit,
            resolved_spec: Some(match before_cast {
                Some((audio_file, prompt, references, (storyboard, audio_lock))) => {
                    let mut spec = RenderSpec { audio: Audio::Cast, audio_file, prompt, references, ..spec };
                    spec.options.storyboard = storyboard;
                    spec.options.guidance.audio_lock = audio_lock;
                    spec
                }
                None => spec,
            }),
        },
        saved,
    })
}

/// Move a finished take into its clip's folder as `take<NN>[-kind].<ext>`, with
/// `-preview.png` and `-last.png` beside it. Returns [take, preview, last frame?].
fn save_take(
    desktop: &Desktop,
    claim: &Claim,
    spec: &RenderSpec,
    output: &std::path::Path,
    preview: &std::path::Path,
    last: Option<&std::path::Path>,
) -> Result<Vec<PathBuf>> {
    let place = desktop.take_place(claim.job.shot_id)?;
    let number = crate::places::next_take(&place.dir, &place.prefix);
    let stem = format!("{}take{number:02}{}", place.prefix, take_suffix(spec));
    let extension = output.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let mut saved = Vec::new();
    for (from, to) in [
        (Some(output), format!("{stem}.{extension}")),
        (Some(preview), format!("{stem}-preview.png")),
        (last, format!("{stem}-last.png")),
    ] {
        let Some(from) = from else { continue };
        let target = place.dir.join(to);
        crate::places::move_file(from, &target)?;
        saved.push(dunce::canonicalize(target)?);
    }
    Ok(saved)
}

/// What a derived take was made with, for its file name.
pub(crate) fn take_suffix(spec: &RenderSpec) -> String {
    match spec.mode {
        Mode::RelayVsr => format!("-upscale{}x", ingod_tela::upscale_scale(spec)),
        Mode::FaceFix => "-facefix".into(),
        Mode::Inpaint => "-fix".into(),
        _ => String::new(),
    }
}

/// The face detector that ships with the app: `resources/face` beside the program, or in the
/// source tree a build folder sits in.
fn face_model() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    exe.ancestors()
        .skip(1)
        .take(4)
        .map(|dir| dir.join("resources").join("face").join(ingod_media::FACE_MODEL))
        .find(|file| file.is_file())
        .context("The face detector that ships with INGODVDO is missing (resources\\face). Reinstall the app.")
}
