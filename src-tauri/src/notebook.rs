// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The continuity notebook: the AI reads a project's brief, references and every clip of an
//! episode and writes clear tables (characters, scenes, shots with positions, wardrobe, lines and
//! end state) into the project database. Deleting the project deletes them.

use crate::{
    brain,
    commands::{blocking, reply},
    desktop::Desktop,
};
use anyhow::{Context, Result};
use ingod_contracts::{Asset, CharacterNote, ContinuityBook, Id, Scene};
use ingod_director::audit as writer;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use tauri::State;

/// Scenes sent to the model in one request, so a long episode still fits.
const SCENES_PER_REQUEST: usize = 6;

#[tauri::command]
pub fn continuity_book(desktop: State<Desktop>, series: Id) -> Result<ContinuityBook, String> {
    reply(desktop.db(|store| store.continuity_book(series)))
}

#[tauri::command]
pub async fn continuity_build(desktop: State<'_, Desktop>, episode: Id) -> Result<ContinuityBook, String> {
    let desktop = desktop.inner().clone();
    blocking(move || build(&desktop, episode)).await
}

/// Write or refresh the notebook rows of one episode, scene batch by scene batch.
pub(crate) fn build(desktop: &Desktop, episode: Id) -> Result<ContinuityBook> {
    let settings = desktop.settings()?;
    let (series, film, about, assets, scenes, mut book) = desktop.db(|store| {
        let series = store.episode_series(episode)?;
        let about = store
            .episodes_for_film(series)?
            .into_iter()
            .find(|e| e.id == episode)
            .context("Episode not found")?;
        Ok((
            series,
            store.film(series)?,
            about,
            store.assets(series)?,
            store.scenes(episode)?,
            store.continuity_book(series)?,
        ))
    })?;
    let scenes: Vec<&Scene> = scenes.iter().filter(|scene| !scene.skipped).collect();
    anyhow::ensure!(!scenes.is_empty(), "This episode has no scenes yet");
    for batch in scenes.chunks(SCENES_PER_REQUEST) {
        let project = json!({
            "film": {"title": film.title, "theme": film.theme, "synopsis": excerpt(&film.description, 2000),
                     "dub_language": film.dub_language},
            "episode": {"title": about.title, "synopsis": excerpt(&about.description, 2000)},
            "references": references(&assets),
            "characters_known_so_far": book.characters,
            "scenes": batch.iter().map(|scene| json!({
                "scene_id": scene.id, "title": scene.title, "notes": excerpt(&scene.description, 600),
                "clips": scene.shots.iter().map(|shot| json!({
                    "shot_id": shot.id, "title": shot.title, "seconds": shot.spec.seconds,
                    "prompt": clip_text(&shot.spec),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        });
        let answer = brain::direct(
            desktop,
            &settings,
            writer::continuity_messages(&project, &film.dub_language),
        )
        .context("Continuity notebook: the brain did not answer")?;
        let written = writer::parse_continuity(&answer)?;
        merge(&mut book, written, batch);
    }
    book.series_id = series;
    desktop.db(|store| store.save_continuity(&book))?;
    desktop.db(|store| store.continuity_book(series))
}

/// Keep the clips of this batch only; characters are merged by name so an earlier batch's
/// details are not lost.
fn merge(book: &mut ContinuityBook, written: ContinuityBook, batch: &[&Scene]) {
    let scene_ids: BTreeSet<Id> = batch.iter().map(|scene| scene.id).collect();
    let shot_scene: BTreeMap<Id, Id> = batch
        .iter()
        .flat_map(|scene| scene.shots.iter().map(move |shot| (shot.id, scene.id)))
        .collect();
    if !written.summary.trim().is_empty() {
        book.summary = written.summary;
    }
    for note in written.characters {
        match book
            .characters
            .iter_mut()
            .find(|known| known.name.eq_ignore_ascii_case(note.name.trim()))
        {
            Some(known) => fill(known, note),
            None if !note.name.trim().is_empty() => book.characters.push(note),
            None => {}
        }
    }
    book.scenes.retain(|scene| !scene_ids.contains(&scene.scene_id));
    book.scenes
        .extend(written.scenes.into_iter().filter(|scene| scene_ids.contains(&scene.scene_id)));
    book.shots.retain(|shot| !shot_scene.contains_key(&shot.shot_id));
    book.shots.extend(written.shots.into_iter().filter_map(|mut shot| {
        shot.scene_id = *shot_scene.get(&shot.shot_id)?;
        Some(shot)
    }));
}

fn fill(known: &mut CharacterNote, new: CharacterNote) {
    for (old, value) in [
        (&mut known.gender, new.gender),
        (&mut known.age, new.age),
        (&mut known.nationality, new.nationality),
        (&mut known.personality, new.personality),
        (&mut known.look, new.look),
        (&mut known.wardrobe, new.wardrobe),
        (&mut known.voice, new.voice),
    ] {
        if !value.trim().is_empty() {
            *old = value;
        }
    }
}

fn clip_text(spec: &ingod_contracts::RenderSpec) -> String {
    if spec.options.storyboard.is_empty() {
        excerpt(&spec.prompt, 4000)
    } else {
        spec.options
            .storyboard
            .iter()
            .map(|shot| excerpt(&shot.prompt, 1500))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn references(assets: &[Asset]) -> Value {
    let mut seen = HashSet::new();
    let mut by_kind = BTreeMap::<&str, Vec<Value>>::new();
    for asset in assets {
        if matches!(asset.kind.as_str(), "character" | "location" | "prop")
            && seen.insert((asset.kind.as_str(), asset.title.as_str()))
        {
            by_kind
                .entry(asset.kind.as_str())
                .or_default()
                .push(json!({"name": asset.title, "description": excerpt(&asset.description, 400)}));
        }
    }
    json!(by_kind)
}

fn excerpt(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

/// Before a clip of an episode renders with Smart Audit or lip-sync: refresh the notebook when a
/// clip has no row or its prompt changed. Returns a note for the take, or None when nothing ran.
pub(crate) fn refresh_if_stale(desktop: &Desktop, episode: Id) -> Option<String> {
    let gaps = desktop.db(|store| store.continuity_gaps(episode)).ok()?;
    if gaps.is_empty() {
        return None;
    }
    Some(match build(desktop, episode) {
        Ok(book) => format!(
            "อัปเดตสมุดความต่อเนื่อง {} คลิป · ตัวละคร {} คน",
            gaps.len(),
            book.characters.len()
        ),
        Err(error) => format!("เขียนสมุดความต่อเนื่องไม่สำเร็จ · {error:#}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::{SceneNote, ShotNote};

    fn scene(id: Id, shots: &[Id]) -> Scene {
        Scene {
            id,
            episode_id: 1,
            number: id,
            title: String::new(),
            description: String::new(),
            hidden: false,
            skipped: false,
            shots: shots
                .iter()
                .map(|shot| serde_json::from_value(json!({
                    "id": shot, "scene_id": id, "number": shot, "title": "", "spec": {}, "takes": []
                })).unwrap())
                .collect(),
        }
    }

    #[test]
    fn batches_merge_by_name_and_drop_rows_of_other_clips() {
        let mut book = ContinuityBook {
            characters: vec![CharacterNote { name: "Mae".into(), gender: "female".into(), ..Default::default() }],
            shots: vec![ShotNote { shot_id: 5, scene_id: 2, people: 9, ..Default::default() }],
            ..Default::default()
        };
        let first = scene(2, &[5, 6]);
        let written = ContinuityBook {
            summary: "s".into(),
            characters: vec![
                CharacterNote { name: "mae".into(), age: "60".into(), ..Default::default() },
                CharacterNote { name: "Ton".into(), ..Default::default() },
            ],
            scenes: vec![SceneNote { scene_id: 2, ..Default::default() }, SceneNote { scene_id: 99, ..Default::default() }],
            shots: vec![
                ShotNote { shot_id: 5, people: 2, ..Default::default() },
                ShotNote { shot_id: 404, people: 1, ..Default::default() },
            ],
            ..Default::default()
        };
        merge(&mut book, written, &[&first]);
        assert_eq!(book.characters.len(), 2);
        assert_eq!((book.characters[0].gender.as_str(), book.characters[0].age.as_str()), ("female", "60"));
        assert_eq!(book.scenes.len(), 1);
        assert_eq!(book.shots.len(), 1);
        assert_eq!((book.shots[0].shot_id, book.shots[0].scene_id, book.shots[0].people), (5, 2, 2));
    }
}
