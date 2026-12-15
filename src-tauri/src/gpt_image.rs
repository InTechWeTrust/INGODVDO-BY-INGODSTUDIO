// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Pictures with GPT Image when a ChatGPT subscription is signed in (the app's own sign-in; no Codex CLI).
//! A character, prop, place or keyframe is drawn from its name and details and added to the project.

use crate::{
    commands::{blocking, copy_asset_with_description},
    desktop::Desktop,
};
use anyhow::{Result, ensure};
use ingod_contracts::Id;
use ingod_director::subscription;
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub async fn gpt_image_ready(desktop: State<'_, Desktop>) -> Result<bool, String> {
    let desktop = desktop.inner().clone();
    blocking(move || Ok(subscription::image_ready(&desktop.settings()?.brain.codex_binary).unwrap_or(false))).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn gpt_image(
    desktop: State<'_, Desktop>,
    series: Id,
    kind: String,
    title: String,
    description: String,
    shape: Option<String>,
    references: Option<Vec<String>>,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        make(
            &desktop,
            series,
            &kind,
            &title,
            &description,
            shape.as_deref(),
            &references.unwrap_or_default(),
        )
    })
    .await
}

/// The brief GPT Image gets for each kind of reference.
pub(crate) fn brief(kind: &str, title: &str, description: &str, theme: &str, shape: &str) -> Result<String> {
    let frame = match kind {
        "character" => "Character reference picture for a film: one person, full body, front view, relaxed pose, \
                        face clearly visible, even soft light, plain background, no text.",
        "prop" => "Prop reference picture for a film: the single object, whole and centred, even light, plain background, no text.",
        "location" => "Location reference picture for a film: a wide establishing view of the place, no people, no text.",
        "keyframe" | "media" => "A film still: cinematic composition and light, no text or captions.",
        _ => anyhow::bail!("Choose character, prop, location or keyframe"),
    };
    let title = title.trim();
    ensure!(!title.is_empty(), "Give the picture a name");
    let mut text = format!("{frame}\nName: {title}");
    if !description.trim().is_empty() {
        text.push_str(&format!("\nDetails: {}", description.trim()));
    }
    if !theme.trim().is_empty() {
        text.push_str(&format!("\nStyle and genre of the film: {}", theme.trim()));
    }
    text.push_str(&format!("\nPicture shape: {shape}."));
    Ok(text)
}

pub(crate) fn make(
    desktop: &Desktop,
    series: Id,
    kind: &str,
    title: &str,
    description: &str,
    shape: Option<&str>,
    references: &[String],
) -> Result<String> {
    let _task = desktop.task()?;
    let settings = desktop.settings()?;
    let film = desktop.db(|store| store.film(series))?;
    let shape = match shape.unwrap_or("") {
        "landscape" | "wide" => "landscape (wide)",
        "square" => "square",
        "portrait" | "tall" => "portrait (tall)",
        _ if kind == "character" => "portrait (tall)",
        _ if kind == "prop" => "square",
        _ => "landscape (wide)",
    };
    let brief = brief(kind, title, description, &film.theme, shape)?;
    let references = references
        .iter()
        .map(|path| desktop.series_media(series, path))
        .collect::<Result<Vec<PathBuf>>>()?;
    let work = desktop.work("agent")?;
    let target = work.join("gpt-image.png");
    subscription::image(&settings.brain, &brief, &references, &target)?;
    ingod_media::verify_png(&target)?;
    let asset_kind = if kind == "media" { "keyframe" } else { kind };
    let id = copy_asset_with_description(
        desktop,
        series,
        title.trim(),
        asset_kind,
        &target.to_string_lossy(),
        description.trim(),
    )?;
    desktop
        .db(|store| store.assets(series))?
        .into_iter()
        .find(|asset| asset.id == id)
        .map(|asset| asset.path)
        .ok_or_else(|| anyhow::anyhow!("The new picture is no longer in the project"))
}

/// The words GPT Image gets for a 4-view character sheet.
pub(crate) fn sheet_brief(title: &str, theme: &str, notes: &str) -> String {
    let mut text = format!(
        "Character turnaround sheet for a film, using the attached picture as the only identity reference.\n\
         Name: {title}\n\
         One wide picture with four full-length views in equal columns, left to right: front view, three-quarter view, \
         right profile and back view. The same person, face, hairstyle, build, outfit, colours and rendering style in all four. \
         Neutral standing pose, hands visible, same scale, head and feet in frame, feet on one line. Soft even light, \
         plain background. No text, captions, dividers or extra figures."
    );
    if !theme.trim().is_empty() {
        text.push_str(&format!("\nStyle and genre of the film: {}", theme.trim()));
    }
    if !notes.trim().is_empty() {
        text.push_str(&format!("\nKeep these details: {}", notes.trim()));
    }
    text.push_str("\nPicture shape: landscape (wide).");
    text
}

/// Draw a 4-view sheet of a character with GPT Image and keep it as the character's new version.
pub(crate) fn sheet(desktop: &Desktop, series: Id, character: Id, notes: &str) -> Result<String> {
    let _task = desktop.task()?;
    ensure!(notes.chars().count() <= 600, "Keep the details under 600 characters");
    let settings = desktop.settings()?;
    let film = desktop.db(|store| store.film(series))?;
    let actor = desktop
        .db(|store| store.assets(series))?
        .into_iter()
        .find(|asset| asset.id == character && asset.kind == "character")
        .ok_or_else(|| anyhow::anyhow!("Choose a character with a picture"))?;
    let reference = desktop.series_media(series, &actor.path)?;
    let work = desktop.work("agent")?;
    let target = work.join("gpt-sheet.png");
    subscription::image(
        &settings.brain,
        &sheet_brief(&actor.title, &film.theme, notes),
        &[reference],
        &target,
    )?;
    ingod_media::verify_png(&target)?;
    let id = copy_asset_with_description(
        desktop,
        series,
        &actor.title,
        "character",
        &target.to_string_lossy(),
        "4 views · GPT Image",
    )?;
    desktop
        .db(|store| store.assets(series))?
        .into_iter()
        .find(|asset| asset.id == id)
        .map(|asset| asset.path)
        .ok_or_else(|| anyhow::anyhow!("The new sheet is no longer in the project"))
}

#[tauri::command]
pub async fn gpt_character_sheet(
    desktop: State<'_, Desktop>,
    series: Id,
    character: Id,
    notes: String,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || sheet(&desktop, series, character, &notes)).await
}

/// Save who draws character sheets (and, for Tela, which image model) in Settings.
#[tauri::command]
pub async fn set_sheet_model(
    desktop: State<'_, Desktop>,
    engine: String,
    image_model: Option<String>,
) -> Result<(), String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        ensure!(
            matches!(engine.as_str(), "tela" | "gpt_image"),
            "Choose Tela or GPT Image"
        );
        let mut settings = desktop.settings()?;
        settings.sheet_engine = engine;
        if let Some(model) = image_model {
            ensure!(
                !model.contains(['/', '\\']) && model.ends_with(".safetensors"),
                "Choose an image model file from diffusion_models"
            );
            settings.image_model = model;
        }
        desktop.db(|store| store.save_settings(&settings))
    })
    .await
}

/// Tela image models (diffusion_models files with "image" in the name), for the sheet dialog.
#[tauri::command]
pub async fn image_models(desktop: State<'_, Desktop>) -> Result<Vec<String>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let dir = desktop
            .settings()?
            .model_dir(ingod_contracts::ModelKind::Diffusion)
            .join("diffusion_models");
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.to_ascii_lowercase().contains("image") && n.ends_with(".safetensors"))
            .collect();
        names.sort();
        Ok(names)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_asks_for_four_views_of_the_same_person() {
        let text = sheet_brief("Tongkla", "action", "torn blue gi");
        assert!(text.contains("four full-length views") && text.contains("Tongkla"));
        assert!(text.contains("torn blue gi") && text.contains("landscape"));
    }

    #[test]
    fn brief_frames_each_kind_without_forcing_a_background_colour() {
        let text = brief("character", "Mae", "old fisherwoman", "action, VFX", "portrait (tall)").unwrap();
        assert!(text.contains("full body") && text.contains("Mae") && text.contains("action, VFX"));
        assert!(!text.contains("white") && !text.contains("grey"));
        assert!(brief("prop", " ", "", "", "square").is_err());
        assert!(brief("unknown", "x", "", "", "square").is_err());
    }
}
