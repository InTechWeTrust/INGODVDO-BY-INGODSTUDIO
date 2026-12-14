// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use ingod_contracts::{Id, Take};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

mod comparison;
mod stems;
#[cfg(test)]
mod tests;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Emotion {
    Neutral,
    Joy,
    Anger,
    Sad,
    Fear,
    Whisper,
    Calm,
}

impl Emotion {
    fn direction(&self) -> &'static str {
        match self {
            Self::Neutral => "",
            Self::Joy => "cheerful, smiling",
            Self::Anger => "angry and emphatic",
            Self::Sad => "sad, fragile voice",
            Self::Fear => "frightened, trembling",
            Self::Whisper => "whisper softly",
            Self::Calm => "calm and reassuring",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Line {
    actor: Id,
    master: String,
    text: String,
    emotion: Emotion,
    gap_ms: u32,
}

#[tauri::command]
pub(crate) async fn sound_project(
    desktop: State<'_, Desktop>,
    series: Id,
) -> Result<Value, String> {
    let desktop = desktop.inner().clone();
    blocking(move || inventory(&desktop, series)).await
}

fn inventory(d: &Desktop, series: Id) -> Result<Value> {
    let (assets, links, jobs) = d.db(|db| {
        db.film(series)?;
        Ok((db.assets(series)?, db.character_voices(series)?, db.jobs()?))
    })?;
    let links: BTreeMap<_, _> = links.into_iter().collect();
    let mut seen = BTreeSet::new();
    // All same-title versions share one binding within a project. The store
    // returns the latest version first. Only linked characters reserve a row.
    let actors: Vec<_> = assets
        .iter()
        .filter(|a| a.kind == "character")
        .filter_map(|a| links.get(&a.id).map(|master| (a, master)))
        .filter(|(a, _)| seen.insert(&a.title))
        .map(|(a, master)| json!({"id":a.id,"title":a.title,"master":master}))
        .collect();
    let takes: Vec<_> = jobs
        .iter()
        .filter(|j| j.series_id == series && !j.spec.still_output())
        .filter_map(|j| {
            j.take_id.map(|id| {
                json!({
                    "id":id,"title":j.shot_title,"script":comparison::script_for(&j.spec)
                })
            })
        })
        .collect();
    let settings = d.settings()?;
    let model = crate::model_layout::status(&settings, ingod_contracts::SoundModel::Stems);
    Ok(json!({"actors":actors,"takes":takes,"model":model}))
}

fn prepare(d: &Desktop, series: Id, lines: &[Line]) -> Result<Vec<(String, Value)>> {
    ensure!(
        (1..=32).contains(&lines.len()),
        "Enter 1 to 32 dialogue lines"
    );
    let voices = d.voices_dir()?;
    let mut total = 0;
    let mut prepared = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let text = checked_text(&line.text, 380)?;
        total += text.chars().count();
        ensure!(
            total <= 4000 && line.gap_ms <= 10_000,
            "Limit the script to 4000 characters and each pause to 10 seconds"
        );
        let (name, master) = d.db(|db| db.character_voice(series, line.actor))?;
        ensure!(
            master == line.master,
            "The voice on line {} changed. Reload the cast.",
            i + 1
        );
        let reference = voice_master_dir(&voices, &master)?.join("master.wav");
        let label = format!(
            "{:02} · {}",
            i + 1,
            name.chars().take(148).collect::<String>()
        );
        let request = json!({
            "style":line.emotion.direction(), "text":text,
            "reference":reference, "gap_ms":line.gap_ms
        });
        prepared.push((label, request));
    }
    Ok(prepared)
}

#[tauri::command]
pub(crate) async fn dialogue_batch(
    desktop: State<'_, Desktop>,
    series: Id,
    lines: Vec<Line>,
) -> Result<Vec<(String, String)>, String> {
    let d = desktop.inner().clone();
    blocking(move || batch(&d, series, &lines)).await
}

fn batch(d: &Desktop, series: Id, lines: &[Line]) -> Result<Vec<(String, String)>> {
    let _task = d.task()?;
    let _media = crate::deletion::media_guard(&d.root, true)?;
    let _speech = speech_lock(d)?;
    let (names, requests): (Vec<_>, Vec<_>) = prepare(d, series, lines)?.into_iter().unzip();
    let work = run(
        d,
        &d.settings()?,
        Pack::VoxCpm,
        SpeechDevice::Cpu,
        json!({"action":"synthesize","lines":requests}),
    )?;
    let outputs = std::iter::once(("Dialogue".to_owned(), work.path().join("speech.wav")))
        .chain(
            names
                .into_iter()
                .enumerate()
                .map(|(i, name)| (name, work.path().join(format!("line-{i}.wav")))),
        )
        .collect();
    publish(d, series, outputs)
}

// All files are checked before we start importing any of them. Existing assets
// keep their versions, so a second recording does not replace the first one.
fn publish(
    d: &Desktop,
    series: Id,
    files: Vec<(String, PathBuf)>,
) -> Result<Vec<(String, String)>> {
    for (_, file) in &files {
        verify_wav(file)?;
    }
    let mut names = BTreeMap::new();
    for (name, path) in files {
        let id = crate::commands::copy_asset(d, series, &name, "media", &path.to_string_lossy())
            .with_context(|| {
                format!("Saved {} WAVs to project before import failed", names.len())
            })?;
        names.insert(id, name);
    }
    let paths: BTreeMap<_, _> = d
        .db(|db| db.assets(series))?
        .into_iter()
        .map(|a| (a.id, a.path))
        .collect();
    names
        .into_iter()
        .map(|(id, name)| Ok((name, paths.get(&id).context("Missing project WAV")?.clone())))
        .collect()
}

fn take_file(d: &Desktop, series: Id, id: Id) -> Result<(Take, PathBuf)> {
    let take = d.db(|db| {
        let take = db.take(id)?;
        ensure!(
            db.job(take.job_id)?.series_id == series && take.duration > 0.0,
            "Choose a video take in this project"
        );
        Ok(take)
    })?;
    let input = d.series_media(series, &take.artifact)?;
    Ok((take, input))
}

/// Speak `lines` (Voice Master id, text) one after another with a short pause and save the joined
/// WAV as project media titled `title`. Returns the project path. The caller holds no speech lock.
pub(crate) fn voice_track(
    d: &Desktop,
    series: Id,
    title: &str,
    lines: &[(String, String)],
) -> Result<String> {
    ensure!(
        (1..=32).contains(&lines.len()),
        "A clip speaks 1 to 32 lines"
    );
    let _media = crate::deletion::media_guard(&d.root, true)?;
    let _speech = speech_lock(d)?;
    let voices = d.voices_dir()?;
    let mut requests = Vec::with_capacity(lines.len());
    let mut total = 0;
    for (master, text) in lines {
        let text = checked_text(text, 380)?;
        total += text.chars().count();
        ensure!(total <= 4000, "Limit the lines to 4000 characters");
        let reference = voice_master_dir(&voices, master)?.join("master.wav");
        requests.push(json!({"style":"","text":text,"reference":reference,"gap_ms":250}));
    }
    let work = run(
        d,
        &d.settings()?,
        Pack::VoxCpm,
        SpeechDevice::Cpu,
        json!({"action":"synthesize","lines":requests}),
    )?;
    let (_, path) = publish(d, series, vec![(title.to_owned(), work.path().join("speech.wav"))])?
        .into_iter()
        .next()
        .context("Missing dialogue track")?;
    Ok(path)
}

pub(crate) fn separate(
    d: &Desktop,
    series: Id,
    take: Option<Id>,
    file: Option<&str>,
) -> Result<Vec<(String, String)>> {
    stems::split(d, series, take, file)
}

#[tauri::command]
pub(crate) async fn separate_stems(
    desktop: State<'_, Desktop>,
    series: Id,
    take: Option<Id>,
    file: Option<String>,
) -> Result<Vec<(String, String)>, String> {
    let d = desktop.inner().clone();
    blocking(move || stems::split(&d, series, take, file.as_deref())).await
}

#[tauri::command]
pub(crate) async fn check_dialogue(
    desktop: State<'_, Desktop>,
    series: Id,
    take: Id,
    script: String,
    language: Option<String>,
) -> Result<Value, String> {
    let d = desktop.inner().clone();
    blocking(move || comparison::check(&d, series, take, &script, language)).await
}
