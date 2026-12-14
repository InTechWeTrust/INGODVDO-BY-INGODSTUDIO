// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Smart Audit: score a finished take part by part, decide pass / needs fix, and rewrite the prompt
//! when a hunt moves from new seeds to a new take.

use crate::{brain, desktop::Desktop, skills};
use anyhow::{Context, Result};
use ingod_contracts::{
    AuditPart, AuditReport, Audio, ContinuityBook, Job, PartScore, RenderSpec, Review, Settings,
    VisualReport,
};
use ingod_director::audit::{self as judge, AuditRequest, Picture};
use ingod_media::Media;
use serde_json::{Value, json};
use std::path::Path;

pub(crate) struct Finished<'a> {
    pub job: &'a Job,
    pub spec: &'a RenderSpec,
    pub output: &'a Path,
    pub work: &'a Path,
    /// Clip length in seconds; 0 for a still.
    pub seconds: f64,
    /// Problems the worker measured: size, frames, audio track.
    pub issues: &'a [&'a str],
    pub visual: Result<VisualReport>,
    /// Frame this clip continues from, when it continues the previous one.
    pub source_frame: Option<&'a str>,
    /// What the hunt did before this render, e.g. the prompt it rewrote.
    pub hunt_note: Option<String>,
}

pub(crate) struct Outcome {
    pub verdict: Review,
    pub notes: String,
    pub report: AuditReport,
}

pub(crate) fn audit(
    desktop: &Desktop,
    settings: &Settings,
    media: &Media,
    take: Finished<'_>,
    mut cancelled: impl FnMut() -> Result<bool>,
) -> Result<Outcome> {
    let mut report = AuditReport::default();
    report.parts.push(PartScore {
        part: AuditPart::Technical,
        score: Some(if take.issues.is_empty() { 10 } else { 0 }),
        note: take.issues.join(" · "),
    });
    let mut measured: Vec<String> = take.issues.iter().map(|s| (*s).to_owned()).collect();
    let (picture, picture_note) = match &take.visual {
        Ok(scan) if scan.has_warnings() => {
            measured.push(scan.summary());
            (Some(4), scan.summary())
        }
        Ok(_) => (Some(10), String::new()),
        Err(error) => (None, format!("ตรวจคลิปไม่สำเร็จ · {error:#}")),
    };
    let spoken = !spoken_lines(&take.spec.prompt).is_empty();
    let mut judge_error = None;
    if !settings.qc_cli.trim().is_empty() {
        // An external reviewer chosen in Settings gives one verdict, no part scores.
        report.judge = "Clip check CLI".into();
        match external_review(desktop, settings, media, &take, &mut cancelled) {
            Ok((needs_fix, reason)) => {
                if needs_fix {
                    report.issues.push(reason);
                } else {
                    report.fix = reason;
                }
            }
            Err(error) => judge_error = Some(format!("{error:#}")),
        }
    } else {
        match look(desktop, settings, media, &take, spoken, &measured, &mut cancelled) {
            Ok(verdict) => {
                report.judged = true;
                report.judge = audit_model(settings).to_owned();
                report.parts.extend(verdict.parts);
                report.issues = verdict.issues;
                report.fix = verdict.fix;
            }
            Err(error) => judge_error = Some(format!("{error:#}")),
        }
    }
    anyhow::ensure!(!cancelled()?, "Cancelled during Smart Audit");
    merge_picture(&mut report, picture, &picture_note);
    if take.spec.audio == Audio::Silent
        && !spoken
        && let Some(sound) = report.parts.iter_mut().find(|p| p.part == AuditPart::Sound)
    {
        sound.score = None;
    }
    for issue in take.issues {
        report.issues.insert(0, (*issue).to_owned());
    }
    report.settle(&settings.audit);
    let verdict = if !take.issues.is_empty() {
        Review::NeedsFix
    } else if report.judged {
        if report.passed { Review::Passed } else { Review::NeedsFix }
    } else if report.judge == "Clip check CLI" && judge_error.is_none() && !report.issues.is_empty() {
        Review::NeedsFix
    } else {
        Review::Pending
    };
    let notes = notes(&take, &report, verdict, judge_error.as_deref(), settings);
    Ok(Outcome { verdict, notes, report })
}

fn audit_model(settings: &Settings) -> &str {
    let model = settings.audit.model.trim();
    if model.is_empty() { settings.prompt_model() } else { model }
}

/// The judge's picture score cannot be better than what the pixel scan measured.
fn merge_picture(report: &mut AuditReport, measured: Option<u8>, note: &str) {
    match report.parts.iter_mut().find(|p| p.part == AuditPart::Picture) {
        Some(part) => {
            part.score = match (part.score, measured) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            if !note.is_empty() {
                part.note = format!("{note} {}", part.note).trim().to_owned();
            }
        }
        None => report.parts.push(PartScore {
            part: AuditPart::Picture,
            score: measured,
            note: note.to_owned(),
        }),
    }
}

/// Lines inside `<d>…</d>` and its storyboard shots.
pub(crate) fn spoken_lines(prompt: &str) -> Vec<String> {
    prompt
        .split("<d>")
        .skip(1)
        .filter_map(|part| part.split_once("</d>"))
        .map(|(text, _)| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
}

fn data_url(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("Read {}", path.display()))?;
    Ok(format!("data:image/jpeg;base64,{}", base64(&bytes)))
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(TABLE[(n >> shift & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Notebook rows for one clip: the shot, its scene and the characters in it.
pub(crate) fn notebook_for(book: &ContinuityBook, shot: i64, scene: i64) -> Option<Value> {
    if book.updated_ms == 0 {
        return None;
    }
    let note = book.shot(shot);
    let people: Vec<_> = match note {
        Some(note) if !note.characters.is_empty() => note
            .characters
            .iter()
            .filter_map(|name| book.character(name))
            .collect(),
        _ => book.characters.iter().take(8).collect(),
    };
    Some(json!({
        "shot": note,
        "scene": book.scene(note.map_or(scene, |n| n.scene_id)),
        "characters": people,
    }))
}

/// When the clip's placed voice track is heard: from the end of its leading silence to the start
/// of its trailing silence. None when there is no such track or FFmpeg cannot read it.
fn speech_window(settings: &Settings, voice: &std::path::Path, seconds: f64) -> Option<(f64, f64)> {
    if !voice.is_file() {
        return None;
    }
    let output = std::process::Command::new(&settings.ffmpeg_binary)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(voice)
        .args(["-af", "silencedetect=n=-40dB:d=0.4", "-f", "null", "-"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let value = |line: &str, key: &str| -> Option<f64> {
        line.split(key).nth(1)?.split_whitespace().next()?.parse().ok()
    };
    let starts: Vec<f64> = text.lines().filter_map(|l| value(l, "silence_start: ")).collect();
    let ends: Vec<f64> = text.lines().filter_map(|l| value(l, "silence_end: ")).collect();
    let start = if starts.first().is_some_and(|s| *s < 0.05) { *ends.first()? } else { 0.0 };
    let end = starts.iter().copied().rfind(|s| *s > start).unwrap_or(seconds);
    (end > start).then_some((start, end))
}

/// Where the lines are probably spoken when no voice track was placed: they take about 0.12 s a
/// character and start as far in as the first line sits in the prompt.
pub(crate) fn likely_line(prompt: &str, seconds: f64) -> Option<(f64, f64)> {
    let characters: usize = spoken_lines(prompt).iter().map(|line| line.chars().count()).sum();
    if characters == 0 || seconds < 1.0 {
        return None;
    }
    let length = (characters as f64 * 0.12).clamp(1.0, seconds);
    let start = crate::cast_voice::line_start(prompt, seconds, length);
    Some((start, (start + length).min(seconds)))
}

fn look(
    desktop: &Desktop,
    settings: &Settings,
    media: &Media,
    take: &Finished<'_>,
    spoken: bool,
    measured: &[String],
    cancelled: &mut impl FnMut() -> Result<bool>,
) -> Result<judge::Verdict> {
    let mut frames = media.audit_frames(take.output, take.work, take.seconds, settings.audit.frames, &mut *cancelled)?
        .into_iter()
        .map(|(seconds, path)| (seconds, path, None))
        .collect::<Vec<_>>();
    // Lip-sync: evenly spread frames can miss the line, so add frames from while the voice plays:
    // measured on the placed voice track (exact voice), else guessed from where the line sits in
    // the prompt (H3 made the speech together with the sound effects).
    let window = if spoken {
        speech_window(settings, &take.work.join("voice-placed.wav"), take.seconds)
            .map(|window| (window, ", while the line is heard"))
            .or_else(|| likely_line(&take.spec.prompt, take.seconds).map(|window| (window, ", when the line is likely spoken")))
    } else {
        None
    };
    if let Some(((start, end), label)) = window {
        for (index, at) in [start + 0.2, (start + end) / 2.0, (end - 0.2).max(start)].into_iter().enumerate() {
            let at = at.min(take.seconds - 0.1).max(0.0);
            let path = media.small_jpeg(take.output, take.work, &format!("audit-line-{}.jpg", index + 1), at, &mut *cancelled)?;
            frames.push((at, path, Some(label)));
        }
        frames.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let frames = frames
        .iter()
        .enumerate()
        .map(|(i, (seconds, path, line))| {
            Ok(Picture {
                label: format!(
                    "Frame {} of the take at {seconds:.1} s{}",
                    i + 1,
                    line.unwrap_or("")
                ),
                url: data_url(path)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let (scene, previous_tail) = desktop.db(|store| store.shot_place(take.job.shot_id))?;
    let previous = match take.source_frame.map(str::to_owned).or(previous_tail) {
        Some(frame) => {
            let file = desktop.file(&frame)?;
            let jpeg = media.small_jpeg(&file, take.work, "audit-previous.jpg", 0.0, &mut *cancelled)?;
            Some(Picture {
                label: "Last frame of the previous shot in this scene".into(),
                url: data_url(&jpeg)?,
            })
        }
        None => None,
    };
    let mut references = Vec::new();
    for (index, file) in take
        .spec
        .references
        .iter()
        .filter(|file| {
            let lower = file.to_ascii_lowercase();
            [".png", ".jpg", ".jpeg", ".webp", ".bmp"].iter().any(|ext| lower.ends_with(ext))
        })
        .take(4)
        .enumerate()
    {
        let path = desktop.file(file)?;
        let jpeg = media.small_jpeg(&path, take.work, &format!("audit-ref-{}.jpg", index + 1), 0.0, &mut *cancelled)?;
        references.push(Picture {
            label: format!(
                "Reference <Picture {}> (the subject only; its background is not part of the scene)",
                index + 1
            ),
            url: data_url(&jpeg)?,
        });
    }
    let book = desktop.db(|store| store.continuity_book(take.job.series_id))?;
    let request = AuditRequest {
        prompt: if take.spec.prompt.trim().is_empty() { "(no prompt)" } else { &take.spec.prompt },
        seconds: take.spec.seconds,
        notebook: notebook_for(&book, take.job.shot_id, scene),
        measured: measured.to_vec(),
        spoken,
        frames,
        previous,
        references,
    };
    desktop.warm.free()?;
    let answer = brain::chat_vision(desktop, settings, audit_model(settings), judge::audit_messages(&request)?)?;
    judge::parse_audit(&answer)
}

fn external_review(
    desktop: &Desktop,
    settings: &Settings,
    media: &Media,
    take: &Finished<'_>,
    cancelled: &mut impl FnMut() -> Result<bool>,
) -> Result<(bool, String)> {
    desktop.warm.free()?;
    let qc_work = desktop.work("agent")?;
    let cli = ingod_tela::selected_file(&settings.qc_cli, "Clip check CLI")?;
    let frames = media.qc_frames(take.output, &qc_work, take.seconds, &mut *cancelled)?;
    let report = ingod_director::invoke_visual_qc(
        &cli,
        &settings.qc_args,
        &qc_work,
        &take.spec.prompt,
        &frames,
        &mut *cancelled,
    )?;
    Ok((
        report.verdict == ingod_director::QcVerdict::NeedsFix,
        format!("{}\n{}", report.reason, report.evidence.join("\n")),
    ))
}

fn part_label(part: AuditPart) -> &'static str {
    match part {
        AuditPart::Technical => "ไฟล์",
        AuditPart::Picture => "ภาพ",
        AuditPart::Identity => "ตัวละคร",
        AuditPart::Blocking => "จำนวน/ตำแหน่ง",
        AuditPart::Wardrobe => "เสื้อผ้า",
        AuditPart::Place => "สถานที่/ของ",
        AuditPart::Continuity => "ต่อเนื่อง",
        AuditPart::Motion => "การแสดง/กล้อง",
        AuditPart::Sound => "เสียง/ลิปซิงก์",
    }
}

fn notes(
    take: &Finished<'_>,
    report: &AuditReport,
    verdict: Review,
    judge_error: Option<&str>,
    settings: &Settings,
) -> String {
    let mut lines = vec![format!(
        "Smart Audit {:.0}/100 · {}",
        report.total,
        match verdict {
            Review::Passed => "ผ่าน",
            Review::NeedsFix => "ไม่ผ่าน",
            Review::Pending => "รอตรวจ",
        }
    )];
    if take.job.repair_of.is_some() {
        lines.push(format!(
            "ล่า: เจนครั้งที่ {} · Take {}{}",
            take.job.hunt_seed,
            take.job.hunt_take,
            if take.job.prompt_fix { " (แก้พรอมต์)" } else { " (seed ใหม่)" }
        ));
    }
    if let Some(note) = &take.hunt_note {
        lines.push(note.clone());
    }
    let scores: Vec<String> = report
        .parts
        .iter()
        .filter(|p| settings.audit.weight(p.part) > 0)
        .filter_map(|p| p.score.map(|s| format!("{} {s}", part_label(p.part))))
        .collect();
    if !scores.is_empty() {
        lines.push(scores.join(" · "));
    }
    for part in report.weak_parts(&settings.audit) {
        if let Some(found) = report.parts.iter().find(|p| p.part == part && !p.note.is_empty()) {
            lines.push(format!("{}: {}", part_label(part), found.note));
        }
    }
    for issue in report.issues.iter().take(8) {
        lines.push(format!("• {issue}"));
    }
    if !report.fix.is_empty() && verdict != Review::Passed {
        lines.push(format!("ควรแก้: {}", report.fix));
    }
    if let Some(error) = judge_error {
        lines.push(format!("ไม่ได้ตรวจภาพด้วย AI · {error}"));
    }
    lines.join("\n")
}

/// Before a hunt's new take renders: rewrite its prompt from what Smart Audit found on the take it
/// follows. Returns a line for the take's notes; on failure the old prompt stays and a new seed is
/// all that changes.
pub(crate) fn rewrite_for_hunt(
    desktop: &Desktop,
    settings: &Settings,
    job: &Job,
    spec: &mut RenderSpec,
) -> String {
    match try_rewrite(desktop, settings, job, spec) {
        Ok(prompt) => {
            spec.prompt = prompt;
            "แก้พรอมต์ตามผล Smart Audit แล้ว".into()
        }
        Err(error) => format!("แก้พรอมต์ไม่สำเร็จ ใช้พรอมต์เดิมกับ seed ใหม่ · {error:#}"),
    }
}

fn try_rewrite(desktop: &Desktop, settings: &Settings, job: &Job, spec: &RenderSpec) -> Result<String> {
    anyhow::ensure!(
        spec.options.storyboard.is_empty(),
        "คลิปแบ่งเป็นช็อตแก้พรอมต์อัตโนมัติไม่ได้"
    );
    anyhow::ensure!(!spec.prompt.trim().is_empty(), "คลิปนี้ไม่มีพรอมต์");
    let followed = job.repair_of.context("ไม่พบเทคก่อนหน้า")?;
    let audit = desktop
        .db(|store| store.take(followed))?
        .audit
        .context("เทคก่อนหน้าไม่มีผล Smart Audit")?;
    let mut issues = audit.issues.clone();
    for part in audit.weak_parts(&settings.audit) {
        if let Some(found) = audit.parts.iter().find(|p| p.part == part && !p.note.is_empty()) {
            issues.push(format!("{}: {}", part.as_str(), found.note));
        }
    }
    let (scene, _) = desktop.db(|store| store.shot_place(job.shot_id))?;
    let book = desktop.db(|store| store.continuity_book(job.series_id))?;
    let notebook = notebook_for(&book, job.shot_id, scene);
    let guide = skills::h3_prompt_guide(desktop, !spec.references.is_empty());
    judge::fix_prompt(
        &spec.prompt,
        spec.seconds,
        &issues,
        &audit.fix,
        notebook.as_ref(),
        guide.as_deref(),
        |messages| brain::chat(desktop, settings, settings.prompt_model(), messages),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe]), "//4=");
    }

    #[test]
    fn a_line_near_the_end_of_the_prompt_is_looked_for_near_the_end() {
        let prompt = "Rain on the roof, lightning around his fists. He shouts, Ton <d>พลังสายฟ้า ปลุกขึ้นมาเลย</d>";
        let (start, end) = likely_line(prompt, 5.0).unwrap();
        assert!(start >= 0.3 && end <= 5.0 && end - start >= 2.0, "{start} {end}");
        assert!(likely_line("no lines", 5.0).is_none());
    }

    #[test]
    fn spoken_lines_come_from_dialogue_tags() {
        assert_eq!(
            spoken_lines("Mae <d>มาแล้วจ้า</d> Ton <d> ok </d><d></d>"),
            vec!["มาแล้วจ้า", "ok"]
        );
        assert!(spoken_lines("no lines").is_empty());
    }

    #[test]
    fn pixel_scan_caps_the_judges_picture_score() {
        let mut report = AuditReport {
            parts: vec![PartScore { part: AuditPart::Picture, score: Some(9), note: "clean".into() }],
            ..AuditReport::default()
        };
        merge_picture(&mut report, Some(4), "Black 1.00–1.50 s");
        assert_eq!(report.score(AuditPart::Picture), Some(4));
        assert!(report.parts[0].note.starts_with("Black"));
    }
}
