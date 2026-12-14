// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
#[cfg(test)]
mod tests;
mod url_import;

use crate::{
    commands::{Reply, blocking, copy_asset, reply},
    deletion::media_guard,
    desktop::{Desktop, media},
};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Asset, Id, Mode, RenderSpec};
use std::{collections::BTreeSet, path::Path};
use tauri::State;

fn photos(spec: &RenderSpec) -> Result<Vec<usize>> {
    ensure!(spec.mode == Mode::CharacterSwap, "Select Character Swap");
    ensure!(
        spec.options.storyboard.is_empty()
            && spec.options.refmods.is_empty()
            && !spec.options.frame_pins.iter().any(Option::is_some)
            && !spec.options.ref_windows.iter().any(Option::is_some)
            && !spec
                .options
                .guidance
                .references
                .iter()
                .any(|r| r.prompt_only),
        "For casting, remove storyboards, RefMods, frame pins, reference windows and prompt-only references"
    );
    ensure!(
        spec.references.len() <= 9,
        "Use one guide video and up to eight photos"
    );
    let mut pictures = Vec::new();
    let mut clips = 0;
    let mut seen = BTreeSet::new();
    for (i, file) in spec.references.iter().enumerate() {
        ensure!(
            seen.insert(file.to_lowercase()),
            "A reference appears twice"
        );
        let ext = Path::new(file)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" => pictures.push(i),
            "mp4" | "mov" | "mkv" | "webm" => clips += 1,
            _ => anyhow::bail!(
                "Use only one video and the character photos. Choose external audio separately."
            ),
        }
    }
    ensure!(clips == 1, "Choose exactly one guide video");
    Ok(pictures)
}

fn instruction(roles: &[String], spec: &RenderSpec) -> Result<String> {
    let mut seen = BTreeSet::new();
    let mut mapping = Vec::new();
    let mut definitions = Vec::new();
    let mut retention = Vec::new();
    let mut movement = Vec::new();
    for (index, role) in roles.iter().enumerate() {
        let person = match role.as_str() {
            "left" => "the leftmost person",
            "center" => "the center person",
            "right" => "the rightmost person",
            "only" if roles.len() == 1 => "the only person",
            _ => anyhow::bail!("Choose a distinct opening position per subject"),
        };
        ensure!(seen.insert(role), "Two photos target the same person");
        let id = index + 1;
        let location = match role.as_str() {
            "only" => "in the opening frame".to_owned(),
            "center" => "at the center of the opening frame".to_owned(),
            v => format!("on the {v} of the opening frame"),
        };
        definitions.push(format!(
            "<Subject {id}>: The complete character in <Picture {id}>, {location}."
        ));
        mapping.push(format!(
            "Replace {person} with the full appearance of <Picture {id}>."
        ));
        retention.push(format!("<Subject {id}> (throughout [Shot 1]): face, build, colors and wardrobe fully_preserved from <Picture {id}>."));
        movement.push(format!(
            "<Subject {id}> follows {person} in the opening frame."
        ));
    }
    retention.push("<Video 1> (throughout [Shot 1]): framing, environment and light fully_preserved. Spatial positions, body motion, gestures and camera movement attribute_transfer.".into());
    let (composition, blocking) = match roles.len() {
        2 => (
            "A simultaneous two-shot, both distinct subjects visible together throughout.",
            "Both characters share the same space at the same time.",
        ),
        3 => (
            "A group shot with three distinct subjects visible together throughout.",
            "All three characters share one space at the same time.",
        ),
        _ => (
            "Keep the guide composition.",
            "The replacement occupies exactly the original subject's position.",
        ),
    };
    let sound = match spec.audio {
        ingod_contracts::Audio::Guide => {
            "Follow the original synchronized soundtrack of <Video 1>."
        }
        ingod_contracts::Audio::Generate => {
            "Use natural synchronized ambience and movement sounds."
        }
        _ => "N/A",
    };
    Ok(format!(
        "subject_definitions:\n{}\n\nsummary:\n[reference generation] {composition} {}\n\nretention_analysis:\n{}\n\ndetailed_description:\n[Shot 1] One continuous wide shot matching <Video 1> from first to last frame. {blocking} {} Follow each individual after they move. Keep the backdrop and other characters unchanged. {}\n\noverall_soundscape: {sound}\n\nnon_diegetic_music: N/A",
        definitions.join("\n"),
        mapping.join(" "),
        retention.join("\n"),
        movement.join(" "),
        spec.prompt.trim()
    ))
}

// The guide goes first in a multi-person submission. Preserve picture numbering and
// move each size/role override with its original media. Never mutate the editor draft.
fn guide_first(job: &mut RenderSpec, pictures: &[usize]) {
    if pictures.len() < 2 {
        return;
    }
    let Some(guide) = (0..job.references.len()).find(|i| !pictures.contains(i)) else {
        return;
    };
    job.references[..=guide].rotate_right(1);
    let rules = &mut job.options.guidance.references;
    if !rules.is_empty() {
        rules.resize_with(job.references.len(), Default::default);
        rules[..=guide].rotate_right(1);
    }
}

/// An image slot's scale belongs to that photo, even when the guide is between photos.
fn candidate(spec: &RenderSpec, pictures: &[usize], keep: usize) -> RenderSpec {
    let mut job = spec.clone();
    for &index in pictures.iter().rev().filter(|&&i| i != keep) {
        job.references.remove(index);
        job.options.guidance.remove_reference(index);
    }
    job.options.frame_pins.clear();
    job.options.ref_windows.clear();
    job
}

pub(crate) fn plan(spec: &RenderSpec, batch: bool, roles: &[String]) -> Result<Vec<RenderSpec>> {
    let pictures = photos(spec)?;
    ensure!(
        (1..=if batch { 8 } else { 3 }).contains(&pictures.len()),
        "Use 1–3 photos for one cast or 1–8 photos for separate takes"
    );
    ensure!(
        roles.len() == if batch { 1 } else { pictures.len() },
        "Assign a guide position to each character"
    );
    let lower = spec.prompt.to_ascii_lowercase();
    ensure!(
        !["<picture", "<video", "<audio"]
            .iter()
            .any(|tag| lower.contains(tag)),
        "Remove numbered media tags from the extra prompt. Casting assigns them automatically."
    );
    let prompt = instruction(roles, spec)?;
    let mut jobs = if batch {
        pictures
            .iter()
            .map(|&index| candidate(spec, &pictures, index))
            .collect::<Vec<_>>()
    } else {
        vec![spec.clone()]
    };
    for job in &mut jobs {
        if !batch {
            guide_first(job, &pictures);
        }
        job.prompt = prompt.clone();
        ingod_tela::validate(job)?;
    }
    Ok(jobs)
}

#[tauri::command]
pub fn cast_plan(spec: RenderSpec, batch: bool, roles: Vec<String>) -> Reply<Vec<RenderSpec>> {
    reply(plan(&spec, batch, &roles))
}

pub(crate) fn enqueue(
    desktop: &Desktop,
    episode: Option<Id>,
    spec: &RenderSpec,
    batch: bool,
    roles: &[String],
) -> Result<Vec<Id>> {
    let mut jobs = plan(spec, batch, roles)?;
    // The candidate image should be the only varying input in a comparison.
    if batch && spec.seed == -1 {
        let seed = i64::from(uuid::Uuid::new_v4().as_u128() as u32);
        for job in &mut jobs {
            job.seed = seed;
        }
    }
    let _task = desktop.task()?;
    let _media = media_guard(&desktop.root, true)?;
    let (series, episode) = desktop.db(|db| db.studio_target(episode))?;
    for job in &jobs {
        desktop.check_render_media(series, job)?;
    }
    let label = if batch { "Casting A/B" } else { "Cast" };
    let title = format!("{label} · {}", roles.join(" + "));
    desktop.db(|db| db.enqueue_studio_takes(episode, &title, &jobs))
}

#[tauri::command]
pub async fn queue_cast(
    desktop: State<'_, Desktop>,
    episode: Option<Id>,
    spec: RenderSpec,
    batch: bool,
    roles: Vec<String>,
) -> Reply<Vec<Id>> {
    let desktop = desktop.inner().clone();
    blocking(move || enqueue(&desktop, episode, &spec, batch, &roles)).await
}

#[tauri::command]
pub async fn import_guide_url(
    desktop: State<'_, Desktop>,
    episode: Option<Id>,
    url: String,
    consent: bool,
) -> Reply<Asset> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let request = url_import::approved(&url, consent)?;
        let _task = desktop.task()?;
        let settings = desktop.settings()?;
        let media = media(&settings)?;
        let download = url_import::download(&desktop, request)?;
        let file = download.checked_video(&settings, &media)?;
        let series = desktop.db(|db| db.studio_target(episode))?.0;
        let id = copy_asset(
            &desktop,
            series,
            "Guide video",
            "media",
            file.to_str().context("Invalid guide path")?,
        )?;
        desktop.db(|db| db.asset(id))
    })
    .await
}
