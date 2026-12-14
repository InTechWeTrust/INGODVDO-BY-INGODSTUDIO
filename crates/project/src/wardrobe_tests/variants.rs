// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
struct Batch {
    db: Store,
    project: Id,
    scene: Id,
    shot: Id,
    pim: Id,
    mai: Id,
    robe: Id,
    primary: Id,
    second: Id,
}

fn batch() -> Result<Batch> {
    let (mut db, project, episode, _, mai, robe) = scene_fixture()?;
    let pim = db.add_asset(project, "Pim", "character", "pim.png")?;
    let candidate = |file: &str| RenderSpec {
        mode: Mode::CharacterSwap,
        references: vec!["guide.mp4".into(), file.into()],
        ..spec()
    };
    let jobs = db.enqueue_studio_takes(
        episode,
        "Candidates",
        &[candidate("pim.png"), candidate("mai.png")],
    )?;
    let shot = db.job(jobs[1])?.shot_id;
    let scene = db
        .db
        .query_row("SELECT scene_id FROM shots WHERE id=?1", [shot], |r| {
            r.get(0)
        })?;
    let first = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    let primary = finish(&mut db, &first)?;
    Ok(Batch {
        db,
        project,
        scene,
        shot,
        pim,
        mai,
        robe,
        primary,
        second: jobs[1],
    })
}
fn active_only(actor: Id, robe: Id) -> [Outfit; 1] {
    [Outfit {
        referenced_only: true,
        ..binding(actor, robe)
    }]
}

#[test]
fn discarded_variants_never_require_deleted_files_or_change_primary_take() -> Result<()> {
    for state in ["cancelled", "failed", "deleted", "unselected"] {
        let Batch {
            mut db,
            project: p,
            scene,
            shot,
            pim,
            mai,
            robe,
            primary,
            second,
        } = batch()?;
        let edit = active_only(mai, robe);
        if state == "cancelled" {
            db.cancel(second)?;
        } else {
            let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
            if state == "failed" {
                db.fail(&job, "fixture")?;
            } else {
                let result = finish(&mut db, &job)?;
                if state == "deleted" {
                    db.delete_project_item(DeleteKind::Take, result, "retire", |_| Ok(()))?;
                }
            }
        }
        assert!(
            db.preview_wardrobe(p, scene, &edit, |_, _| Ok(()))?
                .is_empty(),
            "{state}"
        );
        assert_eq!(
            db.set_scene_wardrobe(p, scene, &[], &edit, |_, _| Ok(()))?,
            0
        );
        db.update_asset(p, mai, "New name", "")?;
        assert!(!db.take(primary)?.stale);
        assert_eq!(
            db.set_scene_wardrobe(p, scene, &edit, &[], |_, _| Ok(()))?,
            0
        );
        assert_eq!(db.take(primary)?.shot_id, shot);
        assert_eq!(db.shots(scene)?[0].selected_take, Some(primary));
        db.delete_project_item(DeleteKind::Asset, mai, "release", |plan| {
            ensure!(
                !plan.referenced_files.contains("mai.png"),
                "Dead asset reference"
            );
            Ok(())
        })?;
        let check = |s: &RenderSpec, _| {
            ensure!(
                !s.references.iter().any(|v| v == "mai.png"),
                "Missing alternate image"
            );
            Ok(())
        };
        let all = [binding(pim, robe)];
        let preview = db.preview_wardrobe(p, scene, &all, check)?;
        assert_eq!(preview.len(), 1);
        assert_eq!(
            db.apply_scene_wardrobe(p, scene, &[], &all, Some(&preview), check)?,
            1
        );
        assert!(db.take(primary)?.stale);
    }
    Ok(())
}

#[test]
fn explicit_retry_restores_variant_and_resolves_wardrobe_once() -> Result<()> {
    for failed in [true, false] {
        let Batch {
            mut db,
            project: p,
            scene,
            mai,
            robe,
            primary,
            second,
            ..
        } = batch()?;
        let edit = active_only(mai, robe);
        let plan = |store: &Store| store.preview_wardrobe(p, scene, &edit, |_, _| Ok(()));
        assert_eq!(plan(&db)?[0].candidate, Some(second));
        if failed {
            let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
            db.fail(&job, "fixture")?;
        } else {
            db.cancel(second)?;
        }
        assert!(plan(&db)?.is_empty());
        assert_eq!(
            db.set_scene_wardrobe(p, scene, &[], &edit, |_, _| Ok(()))?,
            0
        );
        db.retry(second)?;
        assert_eq!(plan(&db)?[0].candidate, Some(second));
        let running = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
        assert_eq!(
            running.spec.references,
            ["guide.mp4", "mai.png", "summer.jpg"]
        );
        assert_eq!(running.spec.prompt.matches("linen, no hat").count(), 1);
        assert!(
            db.set_scene_wardrobe(p, scene, &edit, &[], |_, _| Ok(()))
                .is_err()
        );
        db.fail(&running, "fixture")?;
        db.retry(second)?;
        let retry = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
        assert_eq!(retry.spec, running.spec);
        db.fail(&retry, "fixture")?;
        db.set_scene_wardrobe(p, scene, &edit, &[], |_, _| Ok(()))?;
        db.retry(second)?;
        let restored = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
        assert_eq!(restored.spec.references, ["guide.mp4", "mai.png"]);
        assert_eq!(restored.spec.prompt, spec().prompt);
        assert!(!db.take(primary)?.stale);
    }
    Ok(())
}

#[test]
fn selected_variant_keeps_media_in_use_and_is_invalidated_on_rename() -> Result<()> {
    let Batch {
        mut db,
        project: p,
        scene,
        shot,
        mai,
        robe,
        second,
        ..
    } = batch()?;
    let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    let take = finish(&mut db, &job)?;
    db.select_take(shot, take)?;
    let staged = db.delete_project_item(DeleteKind::Asset, mai, "deny", |plan| {
        if plan.referenced_files.contains("mai.png") {
            bail!("protected");
        }
        Ok(())
    });
    assert!(staged.is_err());
    let edit = active_only(mai, robe);
    assert_eq!(
        db.preview_wardrobe(p, scene, &edit, |_, _| Ok(()))?[0].candidate,
        Some(second)
    );
    db.set_scene_wardrobe(p, scene, &[], &edit, |_, _| Ok(()))?;
    db.enqueue_shot(shot)?;
    let dressed = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    let selected = finish(&mut db, &dressed)?;
    assert!(!db.take(selected)?.stale);
    db.update_asset(p, mai, "Nid", "")?;
    assert!(db.take(selected)?.stale);
    Ok(())
}

#[test]
fn selecting_a_dormant_take_detects_later_wardrobe_edits_without_rewriting_provenance() -> Result<()>
{
    let Batch {
        mut db,
        project: p,
        scene,
        shot,
        mai,
        robe,
        primary,
        ..
    } = batch()?;
    let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    let secondary = finish(&mut db, &job)?;
    db.select_take(shot, secondary)?;
    assert!(!db.take(secondary)?.stale);
    db.select_take(shot, primary)?;
    let look = active_only(mai, robe);
    db.set_scene_wardrobe(p, scene, &[], &look, |_, _| Ok(()))?;
    db.select_take(shot, secondary)?;
    assert_eq!(db.take(secondary)?.spec, job.spec);
    assert_eq!(db.job(job.id)?.spec, job.spec);
    assert!(db.take(secondary)?.stale);
    assert!(!db.take(primary)?.stale);
    db.enqueue_shot(shot)?;
    let updated = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(
        updated.spec.references,
        ["guide.mp4", "mai.png", "summer.jpg"]
    );
    Ok(())
}

#[test]
fn queued_upscale_of_unselected_variant_does_not_reactivate_its_sources() -> Result<()> {
    let Batch {
        mut db,
        shot,
        primary,
        ..
    } = batch()?;
    let job = db.claim_ready("mock", None, |_, _| Ok(()))?.unwrap().job;
    let other = finish(&mut db, &job)?;
    db.select_take(shot, primary)?;
    let derived = db.enqueue_derived(other, Mode::RelayVsr, None)?;
    let included: bool = db.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM live_wardrobe_variants WHERE job=?1)",
        [derived],
        |row| row.get(0),
    )?;
    assert!(!included);
    Ok(())
}
