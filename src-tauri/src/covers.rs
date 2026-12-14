// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands::blocking,
    deletion::{Journal, media_guard, retired_cover},
    desktop::Desktop,
};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{CoverKind, Id};
use std::{
    fs::{self, File},
    io::{Read, Write},
};
use tauri::State;

const MAX_COVER_BYTES: u64 = 20 * 1024 * 1024;

#[tauri::command]
pub async fn set_cover(
    desktop: State<'_, Desktop>,
    kind: CoverKind,
    id: Id,
    file: Option<String>,
) -> Result<Option<String>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let _task = desktop.task()?;
        ensure!(id > 0, "Choose a film or episode for the cover");
        match file {
            Some(file) => import_cover(&desktop, kind, id, &file).map(Some),
            None => {
                save_cover(&desktop, kind, id, None)?;
                Ok(None)
            }
        }
    })
    .await
}

/// The words a cover is drawn from: the project or episode, its look, and the person's instruction.
pub(crate) fn cover_brief(
    kind: CoverKind,
    film: &ingod_contracts::Series,
    episode: Option<&ingod_contracts::Episode>,
    cast: &[String],
    moments: &[String],
    instruction: &str,
) -> String {
    let mut text = match (kind, episode) {
        (CoverKind::Episode, Some(episode)) => format!(
            "Cover picture for episode {} \"{}\" of the series \"{}\".",
            episode.number, episode.title, film.title
        ),
        _ => format!("Poster cover picture for the film series \"{}\".", film.title),
    };
    let about = match (kind, episode) {
        (CoverKind::Episode, Some(episode)) if !episode.description.trim().is_empty() => episode.description.trim(),
        _ => film.description.trim(),
    };
    if !about.is_empty() {
        text.push_str(&format!("\nStory: {about}"));
    }
    if !film.theme.trim().is_empty() {
        text.push_str(&format!("\nStyle and genre: {}", film.theme.trim()));
    }
    if !moments.is_empty() {
        text.push_str(&format!("\nWhat happens in it (pick the strongest moment): {}", moments.join(" | ")));
    }
    if !cast.is_empty() {
        text.push_str(&format!(
            "\nMain characters, keep each one's face, hair and outfit from the attached pictures in this order: {}.",
            cast.join(", ")
        ));
    }
    text.push_str(
        "\nOne striking key-art image: a clear focal subject, dramatic light and depth, cinematic composition. \
         Do not write any text, title or logo unless the instruction below asks for it.",
    );
    if !instruction.trim().is_empty() {
        text.push_str(&format!("\nInstruction from the person (follow it first): {}", instruction.trim()));
    }
    text
}

/// A clip prompt as plain action: spoken lines and `<Picture N>` tags taken out, spaces squeezed.
fn plain_action(prompt: &str) -> String {
    let mut out = String::new();
    let mut rest = prompt;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        if tail.starts_with("<d>") {
            rest = tail.find("</d>").map_or("", |close| &tail[close + 4..]);
        } else {
            rest = tail.find('>').map_or("", |close| &tail[close + 1..]);
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Draw a cover with GPT Image or Tela and set it. Returns the new cover's path.
fn generate(
    desktop: &Desktop,
    kind: CoverKind,
    id: Id,
    instruction: &str,
    engine: &str,
) -> Result<String> {
    ensure!(instruction.chars().count() <= 1200, "Keep the instruction under 1200 characters");
    let (film, episode) = match kind {
        CoverKind::Film => (desktop.db(|s| s.film(id))?, None),
        CoverKind::Episode => {
            let episode = desktop
                .db(|s| s.board(None))?
                .episodes
                .into_iter()
                .find(|e| e.id == id)
                .context("Choose an episode for the cover")?;
            (desktop.db(|s| s.film(episode.series_id))?, Some(episode))
        }
    };
    // With or without an instruction the cover is drawn from what the episode holds: its scenes
    // and what happens in its clips (spoken lines and picture tags left out).
    let moments = match &episode {
        Some(episode) => {
            let board = desktop.db(|s| s.board(Some(episode.id)))?;
            board
                .scenes
                .iter()
                .filter(|scene| !scene.skipped)
                .flat_map(|scene| {
                    scene.shots.iter().map(move |shot| {
                        let action = plain_action(&shot.spec.prompt);
                        format!("{}: {}", scene.title.trim(), action.chars().take(220).collect::<String>())
                    })
                })
                .take(8)
                .collect::<Vec<_>>()
        }
        None => Vec::new(),
    };
    let named = moments.join(" ");
    // The newest version of each character, at most three, keeps faces the same as in the clips;
    // characters seen in this episode come first.
    let mut seen = std::collections::HashSet::new();
    let mut characters: Vec<_> = desktop.db(|s| s.assets(film.id))?;
    characters.sort_by_key(|a| !named.contains(a.title.trim()));
    let actors: Vec<_> = characters
        .into_iter()
        .filter(|a| a.kind == "character" && seen.insert(a.title.clone()))
        .filter(|a| {
            let lower = a.path.to_ascii_lowercase();
            [".png", ".jpg", ".jpeg", ".webp"].iter().any(|ext| lower.ends_with(ext))
        })
        .take(3)
        .collect();
    let cast: Vec<String> = actors.iter().map(|a| a.title.clone()).collect();
    let references = actors
        .iter()
        .map(|a| desktop.series_media(film.id, &a.path))
        .collect::<Result<Vec<_>>>()?;
    let brief = cover_brief(kind, &film, episode.as_ref(), &cast, &moments, instruction);
    // A project cover is a tall poster; an episode cover follows the project's picture shape.
    let tall = kind == CoverKind::Film || film.aspect == ingod_contracts::Aspect::Vertical;
    let work = desktop.work("agent")?;
    let picture = match engine {
        "gpt_image" => {
            let _task = desktop.task()?;
            let settings = desktop.settings()?;
            let target = work.join("cover.png");
            let shape = if tall { "portrait (tall)" } else { "landscape (wide)" };
            ingod_director::subscription::image(
                &settings.brain,
                &format!("{brief}\nPicture shape: {shape}."),
                &references,
                &target,
            )?;
            target
        }
        "tela" => {
            let (width, height) = if tall { (1024, 1536) } else { (1536, 864) };
            let tags: String = (1..=references.len())
                .map(|n| format!(" <Picture {n}>"))
                .collect();
            let spec = ingod_contracts::RenderSpec {
                mode: ingod_contracts::Mode::Still,
                prompt: if tags.is_empty() {
                    brief
                } else {
                    format!("{brief}\nCharacter pictures:{tags}")
                },
                references: references.iter().map(|p| p.display().to_string()).collect(),
                width,
                height,
                ..Default::default()
            };
            ingod_tela::validate(&spec)?;
            let path = crate::studio::with_gpu(desktop, |engine, cache, device| {
                let settings = desktop.settings()?;
                let out = engine.render(
                    ingod_tela::RenderTask {
                        settings: &settings,
                        spec: &spec,
                        work: cache,
                        device,
                        source: None,
                        canvas_frames: None,
                    },
                    &desktop.warm,
                    || {},
                    || Ok(false),
                )?;
                Ok(out.display().to_string())
            })?;
            std::path::PathBuf::from(path)
        }
        _ => anyhow::bail!("Choose GPT Image or Tela"),
    };
    ingod_media::verify_png(&picture)?;
    let cover = import_cover(desktop, kind, id, &picture.to_string_lossy())?;
    // Keep every drawn cover as a version, so an older one can be looked at and used again. The
    // version is the cover file itself in the project's covers folder (no second copy).
    desktop.db(|store| {
        store.add_asset_with_description(
            film.id,
            &cover_title(kind, &film, episode.as_ref()),
            "keyframe",
            &cover,
            &format!("{engine} · {}", instruction.trim().chars().take(300).collect::<String>()),
        )
    })?;
    Ok(cover)
}

/// The name every version of a project or episode cover is kept under.
pub(crate) fn cover_title(
    kind: CoverKind,
    film: &ingod_contracts::Series,
    episode: Option<&ingod_contracts::Episode>,
) -> String {
    match (kind, episode) {
        (CoverKind::Episode, Some(e)) => format!("Cover · EP{} {}", e.number, e.title),
        _ => format!("Cover · {}", film.title),
    }
    .chars()
    .take(150)
    .collect()
}

#[tauri::command]
pub async fn generate_cover(
    desktop: State<'_, Desktop>,
    kind: CoverKind,
    id: Id,
    instruction: Option<String>,
    engine: Option<String>,
) -> Result<Option<String>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        generate(
            &desktop,
            kind,
            id,
            instruction.as_deref().unwrap_or(""),
            engine.as_deref().unwrap_or("gpt_image"),
        )
        .map(Some)
    })
    .await
}

fn import_cover(desktop: &Desktop, kind: CoverKind, id: Id, file: &str) -> Result<String> {
    let source = ingod_tela::selected_file(file, "Cover image")?;
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut bytes = Vec::new();
    File::open(&source)?
        .take(MAX_COVER_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_COVER_BYTES,
        "Choose a cover image under 20 MiB"
    );
    ensure!(
        cover_type_matches(&extension, &bytes),
        "Choose a valid PNG, JPG, WebP, or BMP cover image"
    );
    // covers\project.png, covers\project_v2.png …; covers\ep01.png … for an episode.
    let (series, stem) = match kind {
        CoverKind::Film => (id, "project".to_owned()),
        CoverKind::Episode => {
            let (series, number, _, _) = desktop.db(|store| store.episode_place(id))?;
            (series, format!("ep{number:02}"))
        }
    };
    let directory = desktop.series_dir(series)?.join("covers");
    fs::create_dir_all(&directory)?;
    let path = crate::places::versioned(&directory, &stem, &extension);
    let result = (|| {
        let mut cover = File::create_new(&path)?;
        cover.write_all(&bytes)?;
        cover.sync_all()?;
        let saved = path.to_str().context("Cover path is not valid Unicode")?;
        save_cover(desktop, kind, id, Some(saved))?;
        Ok(saved.to_owned())
    })();
    if result.is_err() {
        // Only the unreferenced copy created by this attempt can be removed.
        let _ = fs::remove_file(&path);
    }
    result
}

fn save_cover(desktop: &Desktop, kind: CoverKind, id: Id, cover: Option<&str>) -> Result<()> {
    let _guard = media_guard(&desktop.root, false)?;
    let batch = uuid::Uuid::new_v4().to_string();
    let mut journal = Journal::new(&desktop.root, &batch);
    desktop
        .db(|store| {
            store.change_cover(kind, id, cover, &batch, |plan| {
                let Some(previous) = retired_cover(&desktop.root, plan)? else {
                    return Ok(false);
                };
                journal.park(&desktop.root, vec![previous])?;
                Ok(true)
            })
        })
        .or_else(|error| {
            journal.rollback(&desktop.root, &error)?;
            Err(error)
        })
}

fn cover_type_matches(extension: &str, bytes: &[u8]) -> bool {
    match extension {
        "png" => {
            bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR")
                && bytes.len() >= 45
                && bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
        }
        "jpg" | "jpeg" => bytes.starts_with(b"\xff\xd8\xff") && bytes.ends_with(b"\xff\xd9"),
        "webp" => {
            bytes.starts_with(b"RIFF")
                && bytes
                    .get(8..16)
                    .is_some_and(|header| matches!(header, b"WEBPVP8 " | b"WEBPVP8L" | b"WEBPVP8X"))
                && file_length(bytes, 4) == Some(bytes.len() - 8)
        }
        "bmp" => {
            bytes.len() >= 26
                && bytes.starts_with(b"BM")
                && file_length(bytes, 2) == Some(bytes.len())
        }
        _ => false,
    }
}

fn file_length(bytes: &[u8], start: usize) -> Option<usize> {
    let length = bytes.get(start..start + 4)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(length)).ok()
}

#[cfg(test)]
mod tests {
    use super::{CoverKind, cover_brief, cover_type_matches};
    use ingod_contracts::{Aspect, Series};

    #[test]
    fn a_cover_brief_names_the_story_the_cast_and_the_instruction() {
        let film: Series = serde_json::from_value(serde_json::json!({
            "id": 1, "title": "Thunder Fist", "description": "Two fighters on a rooftop",
            "aspect": "vertical", "theme": "3D cartoon action"
        }))
        .unwrap();
        assert_eq!(film.aspect, Aspect::Vertical);
        let text = cover_brief(CoverKind::Film, &film, None, &["Tongkla".into()], &[], "ใส่ชื่อเรื่องด้านบน");
        assert!(text.contains("Thunder Fist") && text.contains("Two fighters"));
        assert!(text.contains("Tongkla") && text.contains("3D cartoon action"));
        assert!(text.contains("ใส่ชื่อเรื่องด้านบน") && text.contains("Do not write any text"));
        // Without an instruction the brief still carries what happens in the episode.
        let moments = vec!["Rooftop: Tongkla throws a lightning punch".to_owned()];
        let text = cover_brief(CoverKind::Film, &film, None, &[], &moments, "");
        assert!(text.contains("lightning punch") && !text.contains("Instruction from the person"));
    }

    #[test]
    fn clip_prompts_become_plain_action() {
        assert_eq!(
            super::plain_action("Rooftop. ต้นกล้า <Picture 1> shouts, ต้นกล้า <d>ไปไหนมา</d> and   jumps."),
            "Rooftop. ต้นกล้า shouts, ต้นกล้า and jumps."
        );
    }

    #[test]
    fn rejects_unsupported_extensions_and_disguised_or_truncated_files() {
        assert!(!cover_type_matches("png", b"\x89PNG\r\n\x1a\n"));
        assert!(!cover_type_matches("jpeg", b"\xff\xd8\xff"));
        assert!(!cover_type_matches("webp", b"RIFF\x20\0\0\0WEBPVP8L"));
        assert!(!cover_type_matches("bmp", b"BM"));
        assert!(!cover_type_matches(
            "svg",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>"
        ));
        assert!(!cover_type_matches("jpg", b"%PDF-1.7"));
    }
}
