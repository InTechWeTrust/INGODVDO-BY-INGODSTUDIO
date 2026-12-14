// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

#[test]
fn film_settings_set_new_episode_canvas_and_preserve_existing_clips() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let film = store.create_film(&FilmSettings {
        title: "  รถเที่ยวสุดท้าย  ".into(),
        description: "สถานีร้างก่อนเที่ยงคืน".into(),
        theme: "ระทึกขวัญ".into(),
        aspect: Aspect::Vertical,
        resolution: FilmResolution::P1080,
        dub_language: "ja".into(),
        main_model: "Minimax-H3-Hybrid-DMAD-PDMD_int8.safetensors".into(),
        realistic: true,
    })?;
    assert!(store.episodes_for_film(film)?.is_empty());
    // The project's main model and realistic look go on renders that pick neither.
    let video = film::with_look(&store.db, film, &RenderSpec::default())?.expect("look applied");
    assert_eq!(video.options.model.as_deref(), Some("Minimax-H3-Hybrid-DMAD-PDMD_int8.safetensors"));
    assert!(video.options.loras.is_empty(), "video takes its realism from the main model");
    assert_eq!(video.steps, Some(8), "the main model's recipe");
    let still = film::with_look(&store.db, film, &RenderSpec { mode: Mode::Still, prompt: "ห้อง".into(), ..RenderSpec::default() })?
        .expect("look applied");
    assert_eq!(still.options.model, None, "a video model never goes on a picture");
    assert_eq!(still.options.loras[0].file, ingod_contracts::REALISM_STILL_LORA.0);
    assert!(still.prompt.starts_with("seedreamstyle."));
    let own = RenderSpec { options: ingod_contracts::RenderOptions { model: Some("x.safetensors".into()), no_lora: true, ..Default::default() }, ..RenderSpec::default() };
    assert_eq!(film::with_look(&store.db, film, &own)?, None, "a clip's own choices stay");
    let original = store.film(film)?;
    assert_eq!(original.title, "รถเที่ยวสุดท้าย");
    assert_eq!(original.theme, "ระทึกขวัญ");
    assert_eq!(original.dub_language, "ja");
    assert_eq!(
        original.resolution.export_size(original.aspect),
        (1080, 1920)
    );

    let scenes = [SceneImport {
        title: "ชานชาลา".into(),
        shots: vec![ShotImport {
            title: "โคมไฟ".into(),
            spec: RenderSpec {
                prompt: "One lamp by a rail line".into(),
                ..Default::default()
            },
            continues: false,
        }],
    }];
    let episode = store.import_episode(film, "สัญญาณ", "นายสถานีเห็นแสง", &scenes)?;
    assert_eq!(
        store.episodes_for_film(film)?[0].description,
        "นายสถานีเห็นแสง"
    );
    let saved_shot = |store: &Store, episode| -> Result<(u16, u16)> {
        let spec = &store.scenes(episode)?[0].shots[0].spec;
        Ok((spec.width, spec.height))
    };
    assert_eq!(saved_shot(&store, episode)?, (1088, 1920));
    store.update_film(
        film,
        &FilmSettings {
            title: "เที่ยวดึก".into(),
            description: "เรื่องย่อใหม่".into(),
            theme: "ลึกลับ".into(),
            aspect: Aspect::Square,
            resolution: FilmResolution::P480,
            dub_language: "en".into(),
            ..FilmSettings::default()
        },
    )?;
    assert_eq!(store.film(film)?.dub_language, "en");
    store.set_dub_language(film, "ko")?;
    assert_eq!(store.film(film)?.dub_language, "ko");
    assert!(store.set_dub_language(film, "Thai").is_err());
    let second = store.import_episode(film, "แสง", "", &scenes)?;
    assert_eq!(saved_shot(&store, second)?, (480, 480));
    assert_eq!(saved_shot(&store, episode)?, (1088, 1920));
    // A plan imported under the name of an empty episode fills it; a second import makes a new one.
    let empty = store.add_episode(film, "ว่าง")?;
    assert_eq!(store.import_episode(film, "ว่าง", "", &scenes)?, empty);
    assert_ne!(store.import_episode(film, "ว่าง", "", &scenes)?, empty);
    assert_eq!(store.film(film)?.title, "เที่ยวดึก");
    assert!(
        store
            .update_film(
                film,
                &FilmSettings {
                    title: "Should fail".into(),
                    theme: "ก".repeat(161),
                    ..Default::default()
                }
            )
            .is_err()
    );
    assert_eq!(store.film(film)?.title, "เที่ยวดึก");
    assert!(
        store
            .import_episode(film, "ยาวเกิน", &"ก".repeat(4001), &scenes)
            .is_err()
    );
    assert_eq!(store.episodes_for_film(film)?.len(), 4);

    store.enqueue_episode(episode)?;
    let job = store
        .claim_ready("test-worker", None, |_, _| Ok(()))?
        .context("Expected planned job")?
        .job;
    let take = store.finish(
        &job,
        &Finished {
            artifact: "test-take.mp4".into(),
            thumbnail: None,
            tail: None,
            duration: 3.0,
            elapsed_ms: 20,
            peak_vram_mib: None,
            qc: None,
            resolved_spec: None,
            audit: None,
        },
    )?;
    store.review_take(take, Review::Passed, "")?;
    assert!(
        store
            .publish_approved_export(episode, &[take], (1080, 1920), "stale.mp4")
            .unwrap_err()
            .to_string()
            .contains("Film aspect or resolution changed")
    );
    store.publish_approved_export(episode, &[take], (480, 480), "current.mp4")?;
    Ok(())
}

#[test]
fn edits_asset_metadata_without_touching_the_file_or_another_film() -> Result<()> {
    let store = Store::open(":memory:")?;
    let film = store.create_series("A", "")?;
    let other = store.create_series("B", "")?;
    let first = store.add_asset(film, "Mira", "character", "mira.png")?;
    let second = store.add_asset_with_description(film, "Mai", "character", "mai.png", " นักบิน ")?;
    assert_eq!(store.asset(second)?.description, "นักบิน");
    assert!(
        store
            .update_asset(other, first, "Mai", "Unauthorised")
            .is_err()
    );
    assert!(store.update_asset(film, first, "", "").is_err());
    assert!(
        store
            .update_asset(film, first, "Mira", &"ส".repeat(4001))
            .is_err()
    );
    store.update_asset(film, first, "Mai", " นักสืบ ")?;
    let edited = store.asset(first)?;
    assert_eq!(
        (edited.title.as_str(), edited.description.as_str()),
        ("Mai", "นักสืบ")
    );
    assert_eq!((edited.version, edited.path.as_str()), (2, "mira.png"));
    store.update_asset(film, first, "Mai", "แก้คำอธิบาย")?;
    assert_eq!(store.assets(film)?[0].version, 2);
    Ok(())
}

#[test]
fn upgrades_v9_theme_canvas_and_notes_with_legacy_defaults() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tests");
    std::fs::create_dir_all(&root)?;
    let token = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = root.join(format!("film-v9-{}-{token}.sqlite3", std::process::id()));
    let film = {
        let store = Store::open(&path)?;
        let film = store.create_series("Legacy", "Old synopsis")?;
        store.set_aspect(film, Aspect::Scope)?;
        store.add_episode(film, "Pilot")?;
        store.add_asset(film, "Key", "prop", "key.png")?;
        store.db.execute_batch(
            "ALTER TABLE series DROP COLUMN theme;
             ALTER TABLE series DROP COLUMN resolution;
             ALTER TABLE episodes DROP COLUMN description;
             ALTER TABLE assets DROP COLUMN description;
             PRAGMA user_version=9;",
        )?;
        film
    };
    let store = Store::open(&path)?;
    let series = store.film(film)?;
    assert_eq!(series.description, "Old synopsis");
    assert_eq!(series.theme, "");
    assert_eq!(series.resolution, FilmResolution::P720);
    assert_eq!(series.resolution.render_size(series.aspect), (1696, 720));
    assert_eq!(series.resolution.export_size(series.aspect), (1692, 720));
    assert_eq!(store.episodes_for_film(film)?[0].description, "");
    assert_eq!(store.assets(film)?[0].description, "");
    drop(store);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn continuity_notebook_is_saved_per_episode_and_goes_with_its_project() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let film = store.create_film(&FilmSettings {
        title: "ตลาดน้ำ".into(),
        ..FilmSettings::default()
    })?;
    let other = store.create_film(&FilmSettings {
        title: "อีกเรื่อง".into(),
        ..FilmSettings::default()
    })?;
    let episode = store.add_episode(film, "ตอนแรก")?;
    let scene = store.add_scene(episode, "ท่าเรือ", "")?;
    let spec = RenderSpec {
        prompt: "Mae <d>มาแล้วจ้า</d>".into(),
        ..RenderSpec::default()
    };
    let shot = store.add_shot(scene, "เปิด", &spec, false)?;
    assert_eq!(store.continuity_book(film)?.updated_ms, 0);
    assert_eq!(store.continuity_gaps(episode)?, vec![shot]);
    let book = ContinuityBook {
        series_id: film,
        summary: "แม่ค้ากับแมว".into(),
        characters: vec![CharacterNote {
            name: "Mae".into(),
            gender: "หญิง".into(),
            age: "40".into(),
            nationality: "ไทย".into(),
            voice: "warm, quick Thai market seller".into(),
            ..CharacterNote::default()
        }],
        scenes: vec![SceneNote {
            scene_id: scene,
            location: "ท่าเรือตลาดน้ำ".into(),
            ..SceneNote::default()
        }],
        shots: vec![ShotNote {
            shot_id: shot,
            people: 1,
            characters: vec!["Mae".into()],
            positions: "Mae centre, facing camera".into(),
            dialogue: vec![DialogueLine {
                speaker: "Mae".into(),
                text: "มาแล้วจ้า".into(),
            }],
            prompt: "an AI rewrite that must not be stored".into(),
            ..ShotNote::default()
        }],
        ..ContinuityBook::default()
    };
    store.save_continuity(&book)?;
    let saved = store.continuity_book(film)?;
    assert!(saved.updated_ms > 0);
    assert_eq!(saved.character("mae").unwrap().nationality, "ไทย");
    assert_eq!(saved.shot(shot).unwrap().prompt, spec.prompt);
    assert_eq!(saved.shot(shot).unwrap().scene_id, scene);
    assert_eq!(saved.shot(shot).unwrap().dialogue[0].speaker, "Mae");
    assert!(store.continuity_gaps(episode)?.is_empty());

    // a row for another project's clip is refused and nothing is written
    let foreign = ContinuityBook {
        series_id: other,
        shots: vec![ShotNote {
            shot_id: shot,
            ..ShotNote::default()
        }],
        ..ContinuityBook::default()
    };
    assert!(store.save_continuity(&foreign).is_err());
    assert_eq!(store.continuity_book(other)?.updated_ms, 0);

    // editing the clip's prompt makes its row stale
    let mut edited = spec.clone();
    edited.prompt = "Mae waves".into();
    store.save_shot(shot, &edited)?;
    assert_eq!(store.continuity_gaps(episode)?, vec![shot]);

    // deleting the project removes its notebook rows
    store.delete_project_item(DeleteKind::Film, film, "batch-1", |_| Ok(()))?;
    let rows: i64 = store.db.query_row(
        "SELECT (SELECT count(*) FROM continuity_books)+(SELECT count(*) FROM continuity_characters)
              +(SELECT count(*) FROM continuity_scenes)+(SELECT count(*) FROM continuity_shots)",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(rows, 0);
    Ok(())
}

#[test]
fn clips_continue_across_scenes_unless_hard_cut() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let (_, episode) = store.create_workspace("Film", "EP1")?;
    let rooftop = store.add_scene(episode, "Rooftop", "")?;
    let alley = store.add_scene(episode, "Alley", "")?;
    let video = RenderSpec::default();
    let first = store.add_shot(rooftop, "Wake", &video, true)?;
    let second = store.add_shot(rooftop, "Punch", &video, true)?;
    // The first clip of a scene continues from the last clip of the scene before it.
    let third = store.add_shot(alley, "Shadow", &video, true)?;
    let cut = store.add_shot(alley, "Elsewhere", &video, false)?;
    let shots: Vec<_> = [rooftop, alley]
        .into_iter()
        .flat_map(|scene| store.shots(scene).unwrap())
        .map(|shot| (shot.id, shot.continues_from))
        .collect();
    assert_eq!(shots, vec![(first, None), (second, Some(first)), (third, Some(second)), (cut, None)]);
    // The first clip can never continue; any other can be switched between hard cut and continuing.
    assert!(store.set_hard_cut(first, false).is_err());
    store.set_hard_cut(cut, false)?;
    store.set_hard_cut(third, true)?;
    let links: Vec<_> = store.shots(alley)?.into_iter().map(|s| s.continues_from).collect();
    assert_eq!(links, vec![None, Some(third)]);
    // A skipped scene is passed over.
    store.scene_visibility(alley, false, true)?;
    let after = store.add_scene(episode, "Dawn", "")?;
    store.add_shot(after, "Dawn", &video, true)?;
    assert_eq!(store.shots(after)?[0].continues_from, Some(second));
    Ok(())
}

#[test]
fn moving_a_clip_reorders_and_relinks_the_continuing_clips() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let (_, episode) = store.create_workspace("Film", "EP1")?;
    let rooftop = store.add_scene(episode, "Rooftop", "")?;
    let alley = store.add_scene(episode, "Alley", "")?;
    let video = RenderSpec::default();
    let a = store.add_shot(rooftop, "A", &video, true)?;
    let b = store.add_shot(rooftop, "B", &video, true)?;
    let c = store.add_shot(rooftop, "C", &video, true)?;
    let d = store.add_shot(alley, "D", &video, true)?;
    // C moves to the front: it is now first (fresh). A was first, so it stays a fresh start.
    store.move_shot(c, rooftop, 0)?;
    let links: Vec<_> = store.shots(rooftop)?.into_iter().map(|s| (s.id, s.continues_from)).collect();
    assert_eq!(links, vec![(c, None), (a, None), (b, Some(a))]);
    // A moves into the next scene, after D: D now follows B (the clip before it).
    store.move_shot(a, alley, 5)?;
    let rooftop_clips: Vec<_> = store.shots(rooftop)?.into_iter().map(|s| (s.id, s.number)).collect();
    assert_eq!(rooftop_clips, vec![(c, 1), (b, 2)]);
    let alley_clips: Vec<_> = store.shots(alley)?.into_iter().map(|s| (s.id, s.continues_from)).collect();
    assert_eq!(alley_clips, vec![(d, Some(b)), (a, None)]);
    // A can then open on D's last frame again.
    store.set_join(a, "last_frame")?;
    assert_eq!(store.shots(alley)?[1].continues_from, Some(d));
    assert!(store.set_join(a, "carry").is_err());
    Ok(())
}

/// A database from before the retired carry join opens with the column gone and its clip still
/// continuing from the last frame.
#[test]
fn retired_carry_column_is_dropped() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tests");
    std::fs::create_dir_all(&root)?;
    let token = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = root.join(format!("carry-v14-{}-{token}.sqlite3", std::process::id()));
    let (scene, second) = {
        let store = Store::open(&path)?;
        let film = store.create_series("Old", "")?;
        let episode = store.add_episode(film, "One")?;
        let scene = store.add_scene(episode, "Roof", "")?;
        store.add_shot(scene, "A", &RenderSpec::default(), false)?;
        let second = store.add_shot(scene, "B", &RenderSpec::default(), true)?;
        store.db.execute_batch(
            "ALTER TABLE shots ADD COLUMN carry INTEGER NOT NULL DEFAULT 0 CHECK(carry IN (0,1));
             UPDATE shots SET carry=1;
             PRAGMA user_version=14;",
        )?;
        (scene, second)
    };
    let store = Store::open(&path)?;
    let has_carry: bool = store.db.query_row(
        "SELECT count(*)>0 FROM pragma_table_info('shots') WHERE name='carry'",
        [],
        |r| r.get(0),
    )?;
    assert!(!has_carry);
    let shots = store.shots(scene)?;
    assert!(shots.iter().any(|shot| shot.id == second && shot.continues_from.is_some()));
    drop(store);
    let _ = std::fs::remove_file(&path);
    Ok(())
}
