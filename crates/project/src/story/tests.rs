// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
fn sample() -> Result<(Store, Id, Vec<Id>)> {
    let store = Store::open(":memory:")?;
    let project = store.create_series("Project", "")?;
    let ep = store.add_episode(project, "Episode")?;
    let sc = store.add_scene(ep, "Scene", "")?;
    let spec = RenderSpec {
        seed: 317,
        prompt: "Here".into(),
        ..Default::default()
    };
    let a = store.add_shot(sc, "One", &spec, false)?;
    let b = store.add_shot(sc, "Two", &spec, true)?;
    Ok((store, ep, vec![a, b]))
}
#[test]
fn batch_updates_are_atomic_keep_media_and_invalidate_only_edited_renders() -> Result<()> {
    let (mut store, ep, ids) = sample()?;
    let rows = store.story_rows(ep, &ids)?;
    let mut after = rows
        .iter()
        .map(|r| r.source.text.clone())
        .collect::<Vec<_>>();
    after[0].prompt = "Hello".into();
    after[1].title = "Revised".into();
    assert_eq!(store.apply_story(ep, &rows, &after)?, 2);
    let saved = store.story_rows(ep, &ids)?;
    assert_eq!(saved[0].source.revision, 2);
    assert_eq!(saved[1].source.revision, 1);
    assert_eq!(saved[1].source.text.title, "Revised");
    assert_eq!(saved[0].spec.seed, 317);
    assert!(saved[1].continues);
    assert!(store.apply_story(ep, &rows, &after).is_err());
    Ok(())
}
#[test]
fn revision_and_scope_conflicts_never_partially_save() -> Result<()> {
    let (mut store, ep, ids) = sample()?;
    let rows = store.story_rows(ep, &ids)?;
    assert!(store.story_rows(ep + 1, &ids).is_err());
    assert!(store.story_rows(ep, &[ids[0], ids[0]]).is_err());
    let mut after = rows
        .iter()
        .map(|r| r.source.text.clone())
        .collect::<Vec<_>>();
    after[0].title = "changed".into();
    store.rename_shot(ids[1], "someone else")?;
    assert!(store.apply_story(ep, &rows, &after).is_err());
    assert_eq!(store.story_rows(ep, &ids)?[0].source.text.title, "One");
    store.enqueue_shot(ids[0])?;
    assert!(store.story_rows(ep, &ids).is_err());
    Ok(())
}

#[test]
fn late_failure_rolls_back_the_earlier_write() -> Result<()> {
    let (mut store, ep, ids) = sample()?;
    let rows = store.story_rows(ep, &ids)?;
    let mut after = rows
        .iter()
        .map(|r| r.source.text.clone())
        .collect::<Vec<_>>();
    after[0].prompt = "changed".into();
    after[1].title = " ".into();
    assert!(store.apply_story(ep, &rows, &after).is_err());
    assert_eq!(store.story_rows(ep, &ids)?, rows);
    Ok(())
}

#[test]
fn pre_apply_inspector_cannot_write_through_to_newer_clip_state() -> Result<()> {
    let (mut store, ep, ids) = sample()?;
    let original = store.scenes(ep)?.remove(0).shots;
    let rows = store.story_rows(ep, &ids)?;
    let mut after = rows
        .iter()
        .map(|r| r.source.text.clone())
        .collect::<Vec<_>>();
    after[0].prompt = "New prompt".into();
    after[1].title = "New title".into();
    store.apply_story(ep, &rows, &after)?;
    let first = &original[0];
    let second = &original[1];
    assert!(
        store
            .save_shot_at(first.id, &first.spec, Some(first.spec_revision))
            .is_err()
    );
    assert!(
        store
            .rename_shot_at(second.id, "Mistake", Some(&second.title))
            .is_err()
    );
    let fresh = store.scenes(ep)?.remove(0).shots;
    assert_eq!(fresh[0].spec.prompt, "New prompt");
    assert_eq!(fresh[1].title, "New title");
    store.save_shot_at(first.id, &first.spec, Some(fresh[0].spec_revision))?;
    store.rename_shot_at(second.id, "Approved", Some(&fresh[1].title))?;
    Ok(())
}
