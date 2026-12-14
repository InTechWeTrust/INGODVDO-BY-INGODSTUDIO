// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{commands::blocking, desktop::Desktop};
use anyhow::Context;
use ingod_contracts::{Aspect, Asset, Episode, Id, Series};
use serde_json::{Value, json};
use std::collections::HashSet;
use tauri::State;

#[tauri::command]
pub async fn draft_film_episode(
    desktop: State<'_, Desktop>,
    series: Id,
    language: String,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let brief = desktop.db(|store| {
            let film = store.film(series)?;
            let episodes = store.episodes_for_film(series)?;
            let assets = store.assets(series)?;
            Ok(film_brief(&film, &episodes, &assets))
        })?;
        let settings = desktop.settings()?;
        let draft = ingod_director::request_film_episode(&language, &brief, |messages| {
            crate::brain::direct(&desktop, &settings, messages)
        })
        .context("ไม่สามารถร่างตอนด้วยโมเดลที่เลือก • Could not draft with the selected model")?;
        Ok(serde_json::to_string_pretty(&draft)?)
    })
    .await
}

fn film_brief(film: &Series, episodes: &[Episode], assets: &[Asset]) -> Value {
    let (width, height) = film.resolution.render_size(film.aspect);
    let aspect_ratio = match film.aspect {
        Aspect::Wide => "16:9",
        Aspect::Vertical => "9:16",
        Aspect::Square => "1:1",
        Aspect::Scope => "2.39:1",
    };
    let recent_episodes = &episodes[episodes.len().saturating_sub(6)..];
    json!({
        "film": {
            "title": film.title,
            "theme": film.theme,
            "synopsis": film.description,
            "aspect_ratio": aspect_ratio,
            "dub_language": film.dub_language,
            "render_resolution": { "width": width, "height": height },
        },
        "next_episode_number": episodes.last().map_or(1, |episode| episode.number.saturating_add(1)),
        "recent_episodes": recent_episodes.iter().map(|episode| json!({
            "number": episode.number,
            "title": episode.title,
            "synopsis": excerpt(&episode.description, 1000),
        })).collect::<Vec<_>>(),
        "references": {
            "characters": reference_notes(assets, "character"),
            "locations": reference_notes(assets, "location"),
            "props": reference_notes(assets, "prop"),
            "keyframes": reference_notes(assets, "keyframe"),
        },
    })
}

fn reference_notes(assets: &[Asset], kind: &str) -> Vec<Value> {
    let mut seen = HashSet::new();
    assets
        .iter()
        // Assets are sorted by title and latest version first within a kind.
        .filter(|asset| asset.kind == kind && seen.insert(asset.title.as_str()))
        .take(12)
        .map(|asset| {
            json!({
                "name": asset.title,
                "description": excerpt(&asset.description, 400),
            })
        })
        .collect()
}

fn excerpt(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::FilmResolution;

    #[test]
    fn prompt_uses_recent_continuity_and_latest_reference_notes() -> anyhow::Result<()> {
        let film = Series {
            id: 9,
            title: "รถเที่ยวสุดท้าย".into(),
            description: "รถไฟเที่ยวสุดท้ายมีผู้โดยสารลึกลับ".into(),
            theme: "ปริศนา".into(),
            aspect: Aspect::Vertical,
            resolution: FilmResolution::P1080,
            cover: Some("private-cover.png".into()),
            dub_language: "th".into(),
            main_model: String::new(),
            realistic: false,
        };
        let episodes = (1..=8)
            .map(|number| Episode {
                id: number + 20,
                series_id: film.id,
                title: format!("ตอน {number}"),
                description: format!("สรุปตอน {number}"),
                number,
                automatic_repair: false,
                auto_qc: false,
                final_artifact: Some("private-output.mp4".into()),
                cover: None,
                hunt_seeds: 3,
                hunt_takes: 2,
            })
            .collect::<Vec<_>>();
        let character = |version, description: &str| Asset {
            id: version + 10,
            series_id: film.id,
            title: "มินตรา".into(),
            kind: "character".into(),
            description: description.into(),
            version,
            path: "private-character.png".into(),
        };
        let brief = film_brief(
            &film,
            &episodes,
            &[character(2, "เสื้อกันฝนสีแดง"), character(1, "เสื้อสีขาว")],
        );
        assert_eq!(brief["film"]["theme"], "ปริศนา");
        assert_eq!(brief["film"]["aspect_ratio"], "9:16");
        assert_eq!(
            brief["film"]["render_resolution"],
            json!({"width": 1088, "height": 1920})
        );
        assert_eq!(brief["next_episode_number"], 9);
        assert_eq!(brief["recent_episodes"][0]["number"], 3);
        assert_eq!(brief["recent_episodes"][5]["synopsis"], "สรุปตอน 8");
        assert_eq!(
            brief["references"]["characters"],
            json!([{"name": "มินตรา", "description": "เสื้อกันฝนสีแดง"}])
        );
        assert!(!serde_json::to_string(&brief)?.contains("private-"));
        Ok(())
    }
}
