// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
mod variants;

fn scene_fixture() -> Result<(Store, Id, Id, Id, Id, Id)> {
    let store = Store::open(":memory:")?;
    let project = store.create_series("fixture", "")?;
    let episode = store.add_episode(project, "Pilot")?;
    let scene = store.add_scene(episode, "School", "")?;
    let actor = store.add_asset(project, "Mai", "character", "mai.png")?;
    let outfit = store.add_asset(project, "Summer dress", "prop", "summer.jpg")?;
    Ok((store, project, episode, scene, actor, outfit))
}

fn binding(character: Id, image: Id) -> Outfit {
    Outfit {
        character,
        image: Some(image),
        instruction: "linen, no hat".to_owned(),
        referenced_only: false,
    }
}
fn spec() -> RenderSpec {
    RenderSpec {
        prompt: "Mai on a bicycle".into(),
        ..Default::default()
    }
}
fn finish(store: &mut Store, job: &Job) -> Result<Id> {
    store.finish(
        job,
        &Finished {
            artifact: "result.png".into(),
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
}

#[test]
fn scene_overrides_reach_all_dispatch_paths_without_editing_source_or_repeating_on_retry()
-> Result<()> {
    let (mut db, project, episode, scene, actor, outfit) = scene_fixture()?;
    let shot = db.add_shot(scene, "Travel", &spec(), false)?;
    let other = db.add_scene(episode, "Unrelated", "")?;
    let sibling = db.add_shot(other, "Same actor", &spec(), false)?;
    let edits = vec![binding(actor, outfit)];
    let preview = db.preview_wardrobe(project, scene, &edits, |_, _| Ok(()))?;
    assert_eq!(preview[0].shot, shot);
    assert_eq!(preview[0].references, ["mai.png", "summer.jpg"]);
    assert!(preview[0].prompt.contains("linen, no hat"));
    assert!(db.scene_wardrobe(project, scene)?.outfits.is_empty());
    db.set_scene_wardrobe(project, scene, &[], &edits, |_, _| Ok(()))?;
    assert_eq!(db.enqueue_episode(episode)?, 2);
    let job = db
        .claim_ready("mock", None, |j, _| {
            ensure!(
                j.spec.mode == Mode::Reference && j.spec.prompt.contains("<Picture 2>"),
                "wrong preflight"
            );
            Ok(())
        })?
        .unwrap()
        .job;
    assert_eq!(job.shot_id, shot);
    assert_eq!(job.spec.references, preview[0].references);
    assert!(job.spec.prompt.contains("override"));
    assert_eq!(db.shots(scene)?[0].spec, spec());
    assert!(
        db.set_scene_wardrobe(project, scene, &edits, &[], |_, _| Ok(()))
            .is_err()
    );
    db.fail(&job, "mock")?;
    db.retry(job.id)?;
    let retry = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(job.spec, retry.spec);
    let take = finish(&mut db, &retry)?;
    assert_eq!(db.take(take)?.spec, retry.spec);
    let next = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(next.shot_id, sibling);
    assert_eq!(next.spec, spec());
    finish(&mut db, &next)?;
    db.set_scene_wardrobe(project, scene, &edits, &[], |_, _| Ok(()))?;
    assert!(db.take(take)?.stale);
    assert_eq!(db.enqueue_batch(episode, &[shot], None)?, 1);
    assert_eq!(
        db.claim_ready("mock", None, |_, _| Ok(()))?
            .unwrap()
            .job
            .spec,
        spec()
    );
    Ok(())
}

#[test]
fn refuses_invalid_scope_conflicts_lost_updates_and_unrenderable_plans() -> Result<()> {
    let (mut db, p, _, scene, actor, outfit) = scene_fixture()?;
    let other = db.create_series("other", "")?;
    let foreign = db.add_asset(other, "street", "prop", "not-yours.jpg")?;
    let audio = db.add_asset(p, "audio", "media", "voice.wav")?;
    let valid = binding(actor, outfit);
    let invalid = vec![
        vec![binding(actor, foreign)],
        vec![binding(actor, actor)],
        vec![binding(outfit, actor)],
        vec![binding(actor, audio)],
        vec![valid.clone(), valid.clone()],
        vec![Outfit {
            instruction: String::new(),
            image: None,
            ..valid.clone()
        }],
    ];
    for edits in invalid {
        assert!(
            db.set_scene_wardrobe(p, scene, &[], &edits, |_, _| Ok(()))
                .is_err()
        );
    }
    let edits = vec![valid];
    db.add_shot(scene, "shot", &spec(), false)?;
    assert!(
        db.set_scene_wardrobe(other, scene, &[], &edits, |_, _| Ok(()))
            .is_err()
    );
    assert!(
        db.set_scene_wardrobe(p, scene, &[], &edits, |_, _| bail!("fail preflight"))
            .is_err()
    );
    db.set_scene_wardrobe(p, scene, &[], &edits, |_, _| Ok(()))?;
    assert!(
        db.set_scene_wardrobe(p, scene, &[], &[], |_, _| Ok(()))
            .is_err()
    );
    assert!(
        db.delete_project_item(DeleteKind::Asset, outfit, "blocked", |_| Ok(()))
            .is_err()
    );
    db.delete_project_item(DeleteKind::Film, p, "all", |_| Ok(()))?;
    assert!(db.scene_wardrobe(p, scene).is_err());
    Ok(())
}

#[test]
fn matching_scope_preserves_image_numbers_pins_and_storyboard_prompt() -> Result<()> {
    let (mut db, p, _, scene, actor, outfit) = scene_fixture()?;
    let mut multi = RenderSpec {
        mode: Mode::Reference,
        references: vec!["guide.mp4".into(), "wide.jpg".into(), "mai.png".into()],
        ..spec()
    };
    multi.options.storyboard = vec![StoryboardShot {
        prompt: "travel".into(),
        seconds: 2,
    }];
    let edits = vec![Outfit {
        referenced_only: true,
        ..binding(actor, outfit)
    }];
    db.add_shot(scene, "No character", &spec(), false)?;
    let id = db.add_shot(scene, "With references", &multi, false)?;
    db.set_scene_wardrobe(p, scene, &[], &edits, |_, _| Ok(()))?;
    db.enqueue_shot(id)?;
    let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(
        job.spec.options.storyboard[0]
            .prompt
            .matches("<Picture 2>")
            .count(),
        1
    );
    assert!(
        job.spec.options.storyboard[0]
            .prompt
            .contains("<Picture 3>")
    );
    assert_eq!(job.spec.references.len(), 4);
    finish(&mut db, &job)?;
    let mut pinned = multi.clone();
    pinned.options.storyboard.clear();
    pinned.options.frame_pins = vec![None, Some(4)];
    db.save_shot(id, &pinned)?;
    db.enqueue_shot(id)?;
    let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(job.spec.options.frame_pins, vec![None, Some(4), None]);
    let unaffected = db.shots(scene)?[0].id;
    db.enqueue_shot(unaffected)?;
    assert_eq!(
        db.claim_ready("other", None, |_, _| Ok(()))?
            .unwrap()
            .job
            .spec,
        spec()
    );
    Ok(())
}

#[test]
fn generated_sheet_reuses_project_identity_and_is_saved_only_after_approval() -> Result<()> {
    let (mut db, p, episode, _, actor, prop) = scene_fixture()?;
    let other = db.create_series("other", "")?;
    let foreign = db.add_episode(other, "Other episode")?;
    let plan = db.sheet_spec(p, actor, "studio light")?;
    assert_eq!(plan.mode, Mode::Still);
    assert_eq!(plan.references, ["mai.png"]);
    for angle in ["front", "three-quarter", "profile", "back"] {
        assert!(plan.prompt.contains(angle));
    }
    assert!(db.sheet_spec(p, prop, "").is_err());
    assert!(db.enqueue_sheet(p, actor, foreign, &plan).is_err());
    let id = db.enqueue_sheet(p, actor, episode, &plan)?;
    assert!(db.enqueue_sheet(p, actor, episode, &plan).is_err());
    assert!(db.sheet_to_save(p, actor, id).is_err());
    let claim = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(claim.spec, plan);
    finish(&mut db, &claim)?;
    assert_eq!(db.assets(p)?.len(), 2);
    assert_eq!(db.sheet_to_save(p, actor, id)?, "result.png");
    let new = db.store_sheet(p, actor, id, "result.png", "copy.png")?;
    let asset = db.asset(new)?;
    assert_eq!(asset.version, 2);
    assert_eq!(asset.title, "Mai");
    assert_eq!(asset.kind, "character");
    assert!(
        db.store_sheet(p, actor, id, "result.png", "duplicate.png")
            .is_err()
    );
    assert_eq!(db.character_sheets(p, actor)?.rows[0].saved, Some(new));
    db.delete_project_item(DeleteKind::Film, p, "all", |_| Ok(()))?;
    Ok(())
}

#[test]
fn wardrobe_migrates_v11_without_touching_original_shot_spec() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tests");
    std::fs::create_dir_all(&root)?;
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = root.join(format!("wardrobe-v11-{id}.sqlite3"));
    let store = Store::open(&path)?;
    let project = store.create_series("Project", "")?;
    let episode = store.add_episode(project, "ep")?;
    let scene = store.add_scene(episode, "sc", "")?;
    store.add_shot(scene, "sh", &spec(), false)?;
    store.db.execute_batch(
        "DROP TABLE scene_wardrobe; DROP TABLE character_sheets; PRAGMA user_version=11;",
    )?;
    drop(store);
    let db = Store::open(&path)?;
    assert_eq!(db.shots(scene)?[0].spec, spec());
    assert!(db.scene_wardrobe(project, scene)?.outfits.is_empty());
    drop(db);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn too_many_references_and_pinned_fl2va_fail_before_modification() -> Result<()> {
    let (mut db, p, _, scene, actor, outfit) = scene_fixture()?;
    let mut busy = spec();
    busy.references = (0..16).map(|i| format!("source-{i}.png")).collect();
    let id = db.add_shot(scene, "shot", &busy, false)?;
    assert!(
        db.preview_wardrobe(p, scene, &[binding(actor, outfit)], |_, _| Ok(()))
            .is_err()
    );
    let pinned = RenderSpec {
        options: RenderOptions {
            model: Some("H3-FL2VA.safetensors".into()),
            ..Default::default()
        },
        ..spec()
    };
    db.save_shot(id, &pinned)?;
    assert!(
        db.set_scene_wardrobe(p, scene, &[], &[binding(actor, outfit)], |_, _| Ok(()))
            .is_err()
    );
    assert_eq!(db.shots(scene)?[0].spec, pinned);
    Ok(())
}

#[test]
fn changed_shots_require_fresh_preview_and_cannot_merge_two_bound_characters() -> Result<()> {
    let (mut db, p, _, scene, actor, outfit) = scene_fixture()?;
    let second = db.add_asset(p, "Pim", "character", "pim.png")?;
    let edits = vec![binding(actor, outfit), binding(second, outfit)];
    let id = db.add_shot(scene, "Shot", &spec(), false)?;
    let preview = db.preview_wardrobe(p, scene, &edits, |_, _| Ok(()))?;
    db.save_shot(
        id,
        &RenderSpec {
            seconds: 6,
            ..spec()
        },
    )?;
    assert!(
        db.apply_scene_wardrobe(p, scene, &[], &edits, Some(&preview), |_, _| Ok(()))
            .is_err()
    );
    let fresh = db.preview_wardrobe(p, scene, &edits, |_, _| Ok(()))?;
    assert_eq!(
        db.apply_scene_wardrobe(p, scene, &[], &edits, Some(&fresh), |_, _| Ok(()))?,
        1
    );
    assert!(db.update_asset(p, actor, "Pim", "").is_err());
    assert!(db.update_asset(p, actor, "<Picture 2>", "").is_err());
    db.enqueue_shot(id)?;
    assert!(db.update_asset(p, actor, "Mae", "").is_err());
    let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    let take = finish(&mut db, &job)?;
    db.update_asset(p, actor, "Mae", "")?;
    assert!(db.take(take)?.stale);
    let undo = db.preview_wardrobe(p, scene, &[], |_, _| Ok(()))?;
    assert_eq!(undo.len(), 1);
    assert_eq!(undo[0].prompt, spec().prompt);
    db.add_shot(scene, "New", &spec(), false)?;
    assert!(
        db.apply_scene_wardrobe(p, scene, &edits, &[], Some(&undo), |_, _| Ok(()))
            .is_err()
    );
    Ok(())
}

#[test]
fn all_take_retries_and_repairs_keep_reference_indices_exactly_once() -> Result<()> {
    let (mut db, p, episode, scene, actor, outfit) = scene_fixture()?;
    db.episode_automation(episode, true, true)?;
    let shot = db.add_shot(scene, "Shot", &spec(), false)?;
    db.set_scene_wardrobe(p, scene, &[], &[binding(actor, outfit)], |_, _| Ok(()))?;
    let job = db.enqueue_shot(shot)?;
    assert!(
        db.claim_ready("mock", None, |_, _| bail!("missing Tela"))?
            .is_none()
    );
    assert_eq!(db.job(job)?.spec, spec());
    let first = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    db.set_stage(&first, "render")?;
    let second = db.restart_render_attempt(&first)?;
    assert_eq!(first.spec, second.spec);
    let take = finish(&mut db, &second)?;
    db.review_take(take, Review::NeedsFix, "retry")?;
    assert!(db.enqueue_auto_repair(take)?);
    let repair = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(repair.spec, first.spec);
    Ok(())
}

#[test]
fn selected_non_default_cast_keeps_its_template_across_scene_changes_and_auto_repair() -> Result<()>
{
    let (mut db, p, episode, _, actor, outfit) = scene_fixture()?;
    db.episode_automation(episode, true, true)?;
    let candidate = |file: &str| RenderSpec {
        mode: Mode::CharacterSwap,
        references: vec!["guide.mp4".into(), file.into()],
        ..spec()
    };
    let first = candidate("pim.png");
    let second = candidate("mai.png");
    let ids = db.enqueue_studio_takes(episode, "Candidates", &[first.clone(), second.clone()])?;
    let shot = db.job(ids[1])?.shot_id;
    let scene = db
        .db
        .query_row("SELECT scene_id FROM shots WHERE id=?1", [shot], |r| {
            r.get(0)
        })?;
    let edits = vec![Outfit {
        referenced_only: true,
        ..binding(actor, outfit)
    }];
    let plan = db.preview_wardrobe(p, scene, &edits, |_, _| Ok(()))?;
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].references, ["guide.mp4", "mai.png", "summer.jpg"]);
    assert!(
        db.set_scene_wardrobe(p, scene, &[], &edits, |_, _| Ok(()))
            .is_err()
    );
    assert!(db.scene_wardrobe(p, scene)?.outfits.is_empty());
    for id in &ids {
        let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
        assert_eq!(job.id, *id);
        let take = finish(&mut db, &job)?;
        db.select_take(shot, take)?;
    }
    let selected = db.shots(scene)?[0].selected_take.unwrap();
    assert_eq!(db.take(selected)?.spec, second);
    db.set_scene_wardrobe(p, scene, &[], &edits, |_, _| Ok(()))?;
    assert!(db.take(selected)?.stale);
    assert_eq!(db.shots(scene)?[0].selected_take, Some(selected));
    assert_eq!(db.shots(scene)?[0].spec, first);
    assert_eq!(db.enqueue_episode(episode)?, 1);
    let dressed = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(
        dressed.spec.references,
        ["guide.mp4", "mai.png", "summer.jpg"]
    );
    let take = finish(&mut db, &dressed)?;
    db.review_take(take, Review::NeedsFix, "retry")?;
    assert!(db.enqueue_auto_repair(take)?);
    let repair = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(repair.spec, dressed.spec);
    let last = finish(&mut db, &repair)?;
    assert_eq!(db.shots(scene)?[0].selected_take, Some(last));
    db.set_scene_wardrobe(p, scene, &edits, &[], |_, _| Ok(()))?;
    assert_eq!(db.enqueue_batch(episode, &[shot], None)?, 1);
    let restored = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(restored.spec, second);
    assert_eq!(db.take(selected)?.spec, second);
    assert_eq!(db.take(last)?.spec, dressed.spec);
    finish(&mut db, &restored)?;
    let edited = RenderSpec {
        prompt: "User edit".into(),
        ..first
    };
    db.save_shot(shot, &edited)?;
    db.enqueue_shot(shot)?;
    let direct = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(direct.spec, edited);
    finish(&mut db, &direct)?;
    db.delete_project_item(DeleteKind::Film, p, "all", |_| Ok(()))?;
    Ok(())
}

#[test]
fn early_v12_queue_upgrades_without_rewriting_its_media_or_specs() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tests");
    std::fs::create_dir_all(&root)?;
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = root.join(format!("wardrobe-v12-{id}.sqlite3"));
    let mut store = Store::open(&path)?;
    let project = store.create_series("Project", "")?;
    let episode = store.add_episode(project, "ep")?;
    let character = store.add_asset(project, "Mai", "character", "mai.png")?;
    let outfit = store.add_asset(project, "Dress", "prop", "clothing.png")?;
    store.db.execute_batch(
        "DROP TRIGGER wardrobe_actor_renamed; DROP TRIGGER wardrobe_capture_candidate;
        DROP TABLE wardrobe_variants; PRAGMA user_version=12;",
    )?;
    let cast = |file: &str| RenderSpec {
        mode: Mode::CharacterSwap,
        references: vec!["clip.mp4".into(), file.into()],
        ..spec()
    };
    let jobs =
        store.enqueue_studio_takes(episode, "Candidates", &[cast("other.png"), cast("mai.png")])?;
    let scene = store.db.query_row(
        "SELECT scene_id FROM shots WHERE id=?1",
        [store.job(jobs[0])?.shot_id],
        |r| r.get(0),
    )?;
    drop(store);
    for _ in 0..2 {
        let db = Store::open(&path)?;
        assert_eq!(db.job(jobs[1])?.spec, cast("mai.png"));
        let edits = vec![Outfit {
            referenced_only: true,
            ..binding(character, outfit)
        }];
        let preview = db.preview_wardrobe(project, scene, &edits, |_, _| Ok(()))?;
        assert_eq!(preview[0].candidate, Some(jobs[1]));
        assert_eq!(db.jobs()?.len(), 2);
    }
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn pending_second_shot_rolls_back_previous_shot_and_all_outfits() -> Result<()> {
    let (mut db, p, _, scene, actor, outfit) = scene_fixture()?;
    let first = db.add_shot(scene, "First", &spec(), false)?;
    let pending = db.add_shot(scene, "Waiting", &spec(), false)?;
    let edits = [binding(actor, outfit)];
    let preview = db.preview_wardrobe(p, scene, &edits, |_, _| Ok(()))?;
    db.enqueue_shot(pending)?;
    assert!(
        db.apply_scene_wardrobe(p, scene, &[], &edits, Some(&preview), |_, _| Ok(()))
            .is_err()
    );
    assert!(db.scene_wardrobe(p, scene)?.outfits.is_empty());
    let current = db.preview_wardrobe(p, scene, &edits, |_, _| Ok(()))?;
    assert_eq!(current[0].shot, first);
    assert_eq!(preview, current);
    Ok(())
}
