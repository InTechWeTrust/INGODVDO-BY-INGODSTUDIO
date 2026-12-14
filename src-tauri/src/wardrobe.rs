// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use crate::{
    commands::{Reply, blocking, reply},
    deletion::media_guard,
    desktop::Desktop,
};
use anyhow::Result;
use ingod_contracts::{Id, Outfit, RenderSpec, SceneWardrobe, SheetArchive, WardrobePreview};
use std::fs;
use tauri::State;

#[tauri::command]
pub fn character_sheets(desktop: State<Desktop>, series: Id, character: Id) -> Reply<SheetArchive> {
    reply(desktop.db(|db| db.character_sheets(series, character)))
}

#[tauri::command]
pub async fn queue_character_sheet(
    desktop: State<'_, Desktop>,
    series: Id,
    character: Id,
    episode: Id,
    notes: String,
) -> Reply<Id> {
    let desktop = desktop.inner().clone();
    blocking(move || queue(&desktop, series, character, episode, &notes)).await
}

pub fn queue(desktop: &Desktop, series: Id, character: Id, episode: Id, notes: &str) -> Result<Id> {
    let _activity = desktop.task()?;
    let _media = media_guard(&desktop.root, true)?;
    let spec = desktop.db(|db| db.sheet_spec(series, character, notes))?;
    ingod_tela::validate(&spec)?;
    desktop.check_render_media(series, &spec)?;
    desktop.db(|db| db.enqueue_sheet(series, character, episode, &spec))
}

#[tauri::command]
pub async fn save_character_sheet(
    desktop: State<'_, Desktop>,
    series: Id,
    character: Id,
    job: Id,
) -> Reply<Id> {
    let desktop = desktop.inner().clone();
    blocking(move || save(&desktop, series, character, job)).await
}

pub fn save(desktop: &Desktop, series: Id, character: Id, job: Id) -> Result<Id> {
    let _activity = desktop.task()?;
    let _media = media_guard(&desktop.root, true)?;
    let original = desktop.db(|db| db.sheet_to_save(series, character, job))?;
    let file = desktop.series_media(series, &original)?;
    ingod_media::verify_png(&file)?;
    // refs\characters\<name> sheet.png beside the character's own pictures.
    let folder = desktop.series_dir(series)?.join("refs").join("characters");
    fs::create_dir_all(&folder)?;
    let name = desktop
        .db(|db| db.asset_title(character))
        .map(|title| crate::places::safe_name(&format!("{title} sheet"), "sheet"))
        .unwrap_or_else(|_| "sheet".into());
    let copy = crate::places::versioned(&folder, &name, "png");
    let publish = (|| {
        fs::copy(&file, &copy)?;
        let copy = dunce::canonicalize(&copy)?;
        desktop.db(|db| db.store_sheet(series, character, job, &original, &copy.to_string_lossy()))
    })();
    if publish.is_err() && copy.exists() {
        fs::remove_file(copy)?;
    }
    publish
}

#[tauri::command]
pub fn scene_wardrobe(desktop: State<Desktop>, series: Id, scene: Id) -> Reply<SceneWardrobe> {
    reply(desktop.db(|db| db.scene_wardrobe(series, scene)))
}

// Called inside a single Store transaction, so do not reacquire its database mutex.
fn validate(desktop: &Desktop, spec: &RenderSpec, source: bool) -> Result<()> {
    ingod_tela::validate_with_continuity(spec, source)?;
    for path in spec.media_files() {
        desktop.file(path)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn preview_wardrobe(
    desktop: State<'_, Desktop>,
    series: Id,
    scene: Id,
    outfits: Vec<Outfit>,
) -> Reply<Vec<WardrobePreview>> {
    let desktop = desktop.inner().clone();
    blocking(move || preview(&desktop, series, scene, &outfits)).await
}

pub fn preview(
    desktop: &Desktop,
    series: Id,
    scene: Id,
    outfits: &[Outfit],
) -> Result<Vec<WardrobePreview>> {
    desktop.db(|db| {
        db.preview_wardrobe(series, scene, outfits, |spec, source| {
            validate(desktop, spec, source)
        })
    })
}

#[tauri::command]
pub async fn set_scene_wardrobe(
    desktop: State<'_, Desktop>,
    series: Id,
    scene: Id,
    expected: Vec<Outfit>,
    outfits: Vec<Outfit>,
    reviewed: Vec<WardrobePreview>,
) -> Reply<usize> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        apply(
            &desktop,
            series,
            scene,
            &expected,
            &outfits,
            Some(&reviewed),
        )
    })
    .await
}

pub fn set(
    desktop: &Desktop,
    series: Id,
    scene: Id,
    expected: &[Outfit],
    outfits: &[Outfit],
    reviewed: &[WardrobePreview],
) -> Result<usize> {
    apply(desktop, series, scene, expected, outfits, Some(reviewed))
}

fn apply(
    desktop: &Desktop,
    series: Id,
    scene: Id,
    expected: &[Outfit],
    outfits: &[Outfit],
    reviewed: Option<&[WardrobePreview]>,
) -> Result<usize> {
    let _activity = desktop.task()?;
    let _media = media_guard(&desktop.root, true)?;
    desktop.db(|db| {
        db.apply_scene_wardrobe(
            series,
            scene,
            expected,
            outfits,
            reviewed,
            |spec, source| validate(desktop, spec, source),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sheet_and_wardrobe_use_project_files_and_never_start_a_worker() -> Result<()> {
        let root = tempfile::tempdir()?;
        let desktop = Desktop::open(root.path().to_owned())?;
        let source = desktop.work("assets")?.join("actor.png");
        fs::write(&source, b"\x89PNG\r\n\x1a\n")?;
        let (project, episode) = desktop.db(|db| db.studio_target(None))?;
        let actor = desktop
            .db(|db| db.add_asset(project, "Mai", "character", &source.to_string_lossy()))?;
        let scene = desktop.db(|db| db.add_scene(episode, "Set", ""))?;
        desktop.db(|db| {
            db.add_shot(
                scene,
                "Shot",
                &RenderSpec {
                    prompt: "walking".into(),
                    ..Default::default()
                },
                false,
            )
        })?;
        let outfit = Outfit {
            character: actor,
            image: None,
            instruction: "Yellow jacket".into(),
            referenced_only: false,
        };
        let outfits = [outfit];
        let plan = preview(&desktop, project, scene, &outfits)?;
        assert_eq!(plan.len(), 1);
        assert!(plan[0].prompt.contains("Yellow jacket"));
        assert!(set(&desktop, project, scene, &[], &outfits, &[]).is_err(), "needs the reviewed preview");
        assert_eq!(set(&desktop, project, scene, &[], &outfits, &plan)?, 1);
        let id = queue(&desktop, project, actor, episode, "soft light")?;
        let job = desktop.db(|db| db.job(id))?;
        assert_eq!(job.state, "queued");
        assert!(save(&desktop, project, actor, id).is_err());
        let claimed = desktop
            .db(|db| db.claim_ready("cpu-fixture", None, |_, _| Ok(())))?
            .unwrap();
        let fake = desktop.work("runs")?.join("output.png");
        fs::copy(&source, &fake)?;
        desktop.db(|db| {
            db.finish(
                &claimed.job,
                &ingod_project::Finished {
                    artifact: fake.to_string_lossy().into_owned(),
                    thumbnail: None,
                    tail: None,
                    duration: 0.,
                    elapsed_ms: 1,
                    peak_vram_mib: None,
                    qc: None,
                    resolved_spec: None,
                    audit: None,
                },
            )
        })?;
        let id = save(&desktop, project, actor, id)?;
        let asset = desktop.db(|db| db.asset(id))?;
        assert_eq!(asset.version, 2);
        assert_ne!(asset.path, fake.to_string_lossy());
        desktop.series_media(project, &asset.path)?;
        Ok(())
    }
}
