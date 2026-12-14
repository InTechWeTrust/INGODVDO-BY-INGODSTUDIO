// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Preview-only generation. Saving is a separate, explicit transaction.
use crate::{
    brain,
    commands::{Reply, blocking},
    desktop::Desktop,
};
use anyhow::{Result, ensure};
use ingod_contracts::{Id, StoryRevision};
use ingod_director::story_edits;
use ingod_project::StoryRow;
use serde_json::Value;
use tauri::State;

#[cfg(test)]
mod tests;

pub(crate) use ingod_director::has_cues;

#[tauri::command]
pub async fn offline_episode(
    title: String,
    text: String,
    cast: String,
    pace: u16,
    link: bool,
) -> Reply<ingod_director::EpisodeDraft> {
    blocking(move || ingod_director::offline_episode(&title, &text, &cast, pace, link)).await
}

fn current(rows: &[StoryRow], draft: &StoryRevision) -> Result<()> {
    ensure!(
        rows.iter().map(|r| &r.source).eq(&draft.base),
        "คลิปมีการเปลี่ยนแปลง โปรดเริ่มร่างใหม่ · Selected clips changed. Start a new revision."
    );
    story_edits::validate(draft)?;
    for (row, shot) in rows.iter().zip(&draft.shots) {
        let next = row.edited(shot)?;
        ingod_tela::validate_with_continuity(&next, row.continues)?;
    }
    Ok(())
}

fn propose(
    desktop: &Desktop,
    episode: Id,
    ids: &[Id],
    draft: Option<StoryRevision>,
    instruction: &str,
    respond: impl FnOnce(Value) -> Result<String>,
) -> Result<StoryRevision> {
    let _task = desktop.task()?;
    let rows = desktop.db(|s| s.story_rows(episode, ids))?;
    let draft = draft
        .unwrap_or_else(|| StoryRevision::new(rows.iter().map(|r| r.source.clone()).collect()));
    current(&rows, &draft)?;
    let next = story_edits::revise(&draft, instruction, respond)?;
    current(&desktop.db(|s| s.story_rows(episode, ids))?, &next)?;
    Ok(next)
}

#[tauri::command]
pub async fn propose_shot_edits(
    desktop: State<'_, Desktop>,
    episode: Id,
    shots: Vec<Id>,
    draft: Option<StoryRevision>,
    instruction: String,
) -> Reply<StoryRevision> {
    let desktop = desktop.inner().clone();
    blocking(move || propose_saved(&desktop, episode, &shots, draft, &instruction)).await
}

pub(crate) fn propose_saved(
    desktop: &Desktop,
    episode: Id,
    shots: &[Id],
    draft: Option<StoryRevision>,
    instruction: &str,
) -> Result<StoryRevision> {
    let settings = desktop.settings()?;
    propose(desktop, episode, shots, draft, instruction, |messages| {
        brain::direct(desktop, &settings, messages)
    })
}

pub(crate) fn commit(desktop: &Desktop, episode: Id, draft: &StoryRevision) -> Result<usize> {
    let _task = desktop.task()?;
    let _guard = crate::deletion::media_guard(&desktop.root, true)?;
    let ids = draft.base.iter().map(|r| r.text.id).collect::<Vec<_>>();
    let rows = desktop.db(|s| s.story_rows(episode, &ids))?;
    current(&rows, draft)?;
    for (row, shot) in rows.iter().zip(&draft.shots) {
        if &row.source.text != shot {
            desktop.check_render_media(row.project, &row.edited(shot)?)?;
        }
    }
    desktop.db(|s| s.apply_story(episode, &rows, &draft.shots))
}

#[tauri::command]
pub async fn apply_shot_edits(
    desktop: State<'_, Desktop>,
    episode: Id,
    draft: StoryRevision,
) -> Reply<usize> {
    let desktop = desktop.inner().clone();
    blocking(move || commit(&desktop, episode, &draft)).await
}
