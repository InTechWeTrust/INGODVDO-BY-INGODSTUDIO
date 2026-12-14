// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

fn new_scene(store: &Store, name: &str) -> (Id, Id, Id) {
    let series = store.create_series(name, "").unwrap();
    let episode = store.add_episode(series, "ตอนแรก").unwrap();
    let scene = store.add_scene(episode, "เช้า", "").unwrap();
    (series, episode, scene)
}

fn result(tail: &str) -> Finished {
    Finished {
        artifact: "render.mp4".into(),
        thumbnail: None,
        tail: Some(tail.into()),
        duration: 3.0,
        elapsed_ms: 1200,
        peak_vram_mib: None,
        qc: None,
        resolved_spec: None,
        audit: None,
    }
}

#[test]
fn renaming_scene_and_shot_preserves_takes_and_pending_continuation() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, episode, scene) = new_scene(&store, "เรื่อง ก");
    let spec = RenderSpec::default();
    let first = store.add_shot(scene, "ช็อตแรก", &spec, false).unwrap();
    let second = store.add_shot(scene, "Second shot", &spec, true).unwrap();
    let first_job = store.enqueue_shot(first).unwrap();
    let job = store.claim("gpu0", None).unwrap().unwrap().job;
    let take = store.finish(&job, &result("tail.png")).unwrap();
    let second_job = store.enqueue_shot(second).unwrap();

    store
        .rename_scene(scene, "  ตอนรุ่งเช้า  ", "  เปิดเรื่อง  ")
        .unwrap();
    store.rename_shot(first, "  Opening shot  ").unwrap();

    let scenes = store.scenes(episode).unwrap();
    assert_eq!(scenes[0].id, scene);
    assert_eq!(scenes[0].title, "ตอนรุ่งเช้า");
    assert_eq!(scenes[0].description, "เปิดเรื่อง");
    assert_eq!(scenes[0].shots[0].id, first);
    assert_eq!(scenes[0].shots[0].title, "Opening shot");
    assert_eq!(scenes[0].shots[0].spec, spec);
    assert_eq!(scenes[0].shots[0].selected_take, Some(take));
    assert_eq!(scenes[0].shots[1].continues_from, Some(first));
    assert_eq!(store.job(first_job).unwrap().shot_title, "Opening shot");
    assert!(!store.take(take).unwrap().stale);
    let next = store.claim("gpu0", None).unwrap().unwrap();
    assert_eq!(next.job.id, second_job);
    assert_eq!(next.job.source_take, Some(take));
    assert_eq!(next.source_frame.as_deref(), Some("tail.png"));
}

#[test]
fn rename_rejects_invalid_titles_and_unknown_records() {
    let store = Store::open(":memory:").unwrap();
    let (_, episode, scene) = new_scene(&store, "เรื่อง ก");
    let shot = store
        .add_shot(scene, "Original", &RenderSpec::default(), false)
        .unwrap();

    assert!(store.rename_scene(scene, " ", "New description").is_err());
    assert!(store.rename_shot(shot, &"ก".repeat(161)).is_err());
    assert!(store.rename_scene(-1, "Missing", "").is_err());
    assert!(store.rename_shot(-1, "Missing").is_err());
    let scenes = store.scenes(episode).unwrap();
    assert_eq!(scenes[0].title, "เช้า");
    assert!(scenes[0].description.is_empty());
    assert_eq!(scenes[0].shots[0].title, "Original");
}

#[test]
fn balances_ready_series_and_preserves_actual_continuation_lineage() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, first, scene) = new_scene(&store, "เรื่อง ก");
    let (other, other_episode, other_scene) = new_scene(&store, "เรื่อง ข");
    let spec = RenderSpec::default();
    let root = store.add_shot(scene, "ก", &spec, false).unwrap();
    let follower = store.add_shot(scene, "ข", &spec, true).unwrap();
    store.add_shot(other_scene, "อิสระ", &spec, false).unwrap();
    assert_eq!(store.enqueue_episode(first).unwrap(), 2);
    assert_eq!(store.enqueue_episode(first).unwrap(), 0);
    assert_eq!(store.enqueue_episode(other_episode).unwrap(), 1);
    let job1 = store.claim("gpu0", None).unwrap().unwrap().job;
    assert_eq!(job1.shot_id, root);
    assert!(store.claim("gpu0", None).unwrap().is_none());
    let old = store.finish(&job1, &result("actual-frame.png")).unwrap();
    let job2 = store
        .claim("gpu0", Some(job1.series_id))
        .unwrap()
        .unwrap()
        .job;
    assert_eq!(job2.series_id, other);
    store.finish(&job2, &result("unrelated.png")).unwrap();
    let chain = store.claim("gpu0", Some(other)).unwrap().unwrap();
    assert_eq!(chain.job.shot_id, follower);
    assert_eq!(chain.source_frame.as_deref(), Some("actual-frame.png"));
    let dependent = store.finish(&chain.job, &result("next-frame.png")).unwrap();
    store.enqueue_shot(root).unwrap();
    let redo = store.claim("gpu0", None).unwrap().unwrap().job;
    let new = store.finish(&redo, &result("alternate.png")).unwrap();
    assert!(!store.take(dependent).unwrap().stale);
    store.select_take(root, new).unwrap();
    assert!(store.take(dependent).unwrap().stale);
    assert!(!store.take(old).unwrap().stale);
    assert!(store.export_takes(first).is_err());
}

#[test]
fn cancellation_retry_and_recovery_do_not_accept_late_results() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, _, scene) = new_scene(&store, "cancel");
    let spec = RenderSpec::default();
    let shot = store.add_shot(scene, "one", &spec, false).unwrap();
    let id = store.enqueue_shot(shot).unwrap();
    let initial = store.claim("gpu0", None).unwrap().unwrap().job;
    store.cancel(id).unwrap();
    assert!(store.cancelled(&initial).unwrap());
    assert!(store.finish(&initial, &result("late")).is_err());
    store.fail(&initial, "cancel").unwrap();
    let newer = store.enqueue_shot(shot).unwrap();
    assert!(store.retry(id).is_err());
    store.cancel(newer).unwrap();
    store.retry(id).unwrap();
    let now = store.claim("gpu0", None).unwrap().unwrap().job;
    assert_eq!(now.attempt, 2);
    assert!(store.finish(&initial, &result("late")).is_err());
    assert_eq!(store.recover_interrupted().unwrap(), 1);
    assert!(store.finish(&now, &result("detached")).is_err());
}

#[test]
fn approved_export_snapshot_excludes_hidden_only_in_the_view_and_repair_is_bounded() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, ep, scene) = new_scene(&store, "scope");
    store.scene_visibility(scene, true, false).unwrap();
    let spec = RenderSpec::default();
    store.add_shot(scene, "one", &spec, false).unwrap();
    store.enqueue_episode(ep).unwrap();
    let job = store.claim("gpu0", None).unwrap().unwrap().job;
    let id = store.finish(&job, &result("tail")).unwrap();
    store.review_take(id, Review::Passed, "ok").unwrap();
    assert_eq!(store.export_takes(ep).unwrap().len(), 1);
    store.review_take(id, Review::NeedsFix, "broken").unwrap();
    assert!(!store.enqueue_auto_repair(id).unwrap());
    store.episode_automation(ep, true, true).unwrap();
    assert!(store.enqueue_auto_repair(id).unwrap());
    assert!(!store.enqueue_auto_repair(id).unwrap());
}

#[test]
fn approved_export_reports_count_only_video_output_shots() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, episode, scene) = new_scene(&store, "Mixed media");
    for mode in [
        Mode::Still,
        Mode::EditStill,
        Mode::FaceFix,
        Mode::Inpaint,
        Mode::RelayVsr,
    ] {
        let still = RenderSpec {
            mode,
            output_still: !mode.is_still(),
            ..Default::default()
        };
        store
            .add_shot(scene, "Still output", &still, false)
            .unwrap();
    }
    let video_specs = [
        RenderSpec {
            mode: Mode::TextVideo,
            output_still: true,
            ..Default::default()
        },
        RenderSpec {
            mode: Mode::RelayVsr,
            ..Default::default()
        },
    ];
    let mut approved = Vec::new();
    for spec in video_specs {
        let shot = store.add_shot(scene, "Video output", &spec, false).unwrap();
        store.enqueue_shot(shot).unwrap();
        let job = store.claim("gpu0", None).unwrap().unwrap().job;
        let take = store.finish(&job, &result("tail")).unwrap();
        store.review_take(take, Review::Passed, "ok").unwrap();
        approved.push(take);
    }
    let skipped = store.add_scene(episode, "Skipped scene", "").unwrap();
    store
        .add_shot(skipped, "Skipped clip", &RenderSpec::default(), false)
        .unwrap();
    store.scene_visibility(skipped, true, true).unwrap();
    let report = store.board(Some(episode)).unwrap().reports.remove(0);
    assert_eq!((report.required, report.rendered, report.passed), (2, 2, 2));
    assert_eq!(report.clips, 8);
    let export = store.export_takes(episode).unwrap();
    assert!(export.iter().map(|take| take.id).eq(approved));
}

#[test]
fn board_identifies_standalone_studio_by_inbox_only() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, regular_episode) = store.create_workspace("สตูดิโอ", "งานเรนเดอร์").unwrap();
    let original = store.board(None).unwrap();
    assert_eq!(original.studio_episode, None);
    assert_eq!(original.projects.len(), 1);
    assert_eq!(original.reports[0].clips, 0);
    let (_, studio_episode) = store.studio_target(None).unwrap();
    assert_ne!(studio_episode, regular_episode);
    let board = store.board(Some(regular_episode)).unwrap();
    assert_eq!(board.studio_episode, Some(studio_episode));
    assert_eq!(board.projects.len(), 2);
}

#[test]
fn file_backed_two_series_two_episodes_reopen_and_ownership() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tests");
    std::fs::create_dir_all(&root).unwrap();
    let db = root.join(format!(
        "proof-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut left = Store::open(&db).unwrap();
    let mut right = Store::open(&db).unwrap();
    let (a, a1, s1) = new_scene(&left, "A");
    let (b, b1, s2) = new_scene(&left, "B");
    let a2 = left.add_episode(a, "A.2").unwrap();
    let b2 = left.add_episode(b, "B.2").unwrap();
    let s3 = left.add_scene(a2, "scene", "").unwrap();
    let s4 = left.add_scene(b2, "scene", "").unwrap();
    let spec = RenderSpec::default();
    let shots = [s1, s2, s3, s4].map(|scene| left.add_shot(scene, "shot", &spec, false).unwrap());
    left.enqueue_shot(shots[0]).unwrap();
    left.enqueue_shot(shots[2]).unwrap();
    left.enqueue_episode(b1).unwrap();
    left.enqueue_episode(b2).unwrap();

    let mut first = left.claim("gpu", None).unwrap().unwrap().job;
    assert_eq!(first.series_id, a);
    assert!(right.claim("gpu", None).unwrap().is_none());
    let real_shot = first.shot_id;
    first.shot_id = shots[1]; // DTO cannot affect persisted ownership.
    let take = right.finish(&first, &result("tail-a")).unwrap();
    assert_eq!(left.take(take).unwrap().shot_id, real_shot);
    let next = right.claim("gpu", Some(a)).unwrap().unwrap().job;
    assert_eq!(next.series_id, b);
    assert_eq!(next.episode_id, b1);
    right.finish(&next, &result("tail-b")).unwrap();
    left.review_take(take, Review::Passed, "ok").unwrap();
    assert!(
        right
            .publish_approved_export(b1, &[take], Aspect::Wide.export_size(), "wrong")
            .is_err()
    );
    assert!(
        right
            .publish_approved_export(a1, &[take], Aspect::Wide.export_size(), "ok.mp4")
            .is_ok()
    );
    drop(left);
    drop(right);

    let reopened = Store::open(&db).unwrap();
    let board = reopened.board(Some(a1)).unwrap();
    assert_eq!(board.projects.len(), 2);
    assert_eq!(board.episodes.len(), 4);
    assert_eq!(board.reports.iter().map(|r| r.passed).sum::<i64>(), 1);
    assert_eq!(board.jobs.iter().filter(|j| j.state == "queued").count(), 2);
    assert_eq!(
        board
            .episodes
            .iter()
            .find(|e| e.id == a1)
            .unwrap()
            .final_artifact
            .as_deref(),
        Some("ok.mp4")
    );
}

#[test]
fn fresh_cascade_is_promoted_and_protects_export_from_edits() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, ep, scene) = new_scene(&store, "cascade");
    let spec = RenderSpec::default();
    let first = store.add_shot(scene, "a", &spec, false).unwrap();
    let second = store.add_shot(scene, "b", &spec, true).unwrap();
    let third = store.add_shot(scene, "c", &spec, true).unwrap();
    store.enqueue_episode(ep).unwrap();
    let original: Vec<_> = (0..3)
        .map(|_| {
            let job = store.claim("gpu", None).unwrap().unwrap().job;
            let id = store.finish(&job, &result("old")).unwrap();
            store.review_take(id, Review::Passed, "ok").unwrap();
            id
        })
        .collect();
    let mut edit = spec.clone();
    edit.prompt = "changed".into();
    store.save_shot(first, &edit).unwrap();
    assert!(store.export_takes(ep).is_err());
    assert_eq!(store.enqueue_episode(ep).unwrap(), 3);
    let rebuilt: Vec<_> = [first, second, third]
        .into_iter()
        .map(|expected| {
            let job = store.claim("gpu", None).unwrap().unwrap().job;
            assert_eq!(job.shot_id, expected);
            let id = store.finish(&job, &result("new")).unwrap();
            store.review_take(id, Review::Passed, "ok").unwrap();
            id
        })
        .collect();
    assert!(
        store
            .publish_approved_export(ep, &original, Aspect::Wide.export_size(), "old.mp4")
            .is_err()
    );
    store
        .publish_approved_export(ep, &rebuilt, Aspect::Wide.export_size(), "new.mp4")
        .unwrap();
}

#[test]
fn approving_original_during_repair_keeps_it_selected() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, ep, scene) = new_scene(&store, "review");
    let spec = RenderSpec {
        seed: 42,
        ..RenderSpec::default()
    };
    let shot = store.add_shot(scene, "shot", &spec, false).unwrap();
    store.episode_automation(ep, true, true).unwrap();
    store.enqueue_shot(shot).unwrap();
    let claim = store.claim("gpu", None).unwrap().unwrap();
    let original = store
        .finish(
            &claim.job,
            &Finished {
                qc: Some((Review::NeedsFix, "first render needs changes".into())),
                ..result("frame.png")
            },
        )
        .unwrap();
    let repair = store.claim("gpu", None).unwrap().unwrap();
    assert_eq!(repair.job.spec.seed, -1);
    store
        .review_take(original, Review::Passed, "approved on closer review")
        .unwrap();
    let alternate = store.finish(&repair.job, &result("repair.png")).unwrap();
    assert_ne!(original, alternate);
    assert_eq!(
        store.scenes(ep).unwrap()[0].shots[0].selected_take,
        Some(original)
    );
    assert_eq!(store.export_takes(ep).unwrap()[0].id, original);
}

#[test]
fn pending_input_does_not_consume_attempt_or_hold_ready_series() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, ep, scene) = new_scene(&store, "blocked");
    let (other_series, _, other) = new_scene(&store, "ready");
    let spec = RenderSpec::default();
    let first = store.add_shot(scene, "first", &spec, false).unwrap();
    let chained = store.add_shot(scene, "chained", &spec, true).unwrap();
    let independent = store.add_shot(other, "independent", &spec, false).unwrap();
    store.enqueue_episode(ep).unwrap();
    assert!(
        store
            .jobs()
            .unwrap()
            .iter()
            .any(|job| job.shot_id == chained
                && job.blocked.as_deref() == Some("source_not_selected"))
    );
    store.enqueue_shot(independent).unwrap();
    let claim = store
        .claim_ready("gpu", Some(other_series), |job, _| {
            ensure!(job.shot_id != first, "Missing model");
            Ok(())
        })
        .unwrap()
        .unwrap();
    assert_eq!(claim.job.shot_id, independent);
    let blocked = store
        .jobs()
        .unwrap()
        .into_iter()
        .find(|job| job.shot_id == first)
        .unwrap();
    assert_eq!(blocked.attempt, 0);
    assert_eq!(blocked.error.as_deref(), Some("Missing model"));
}

#[test]
fn upgrades_existing_schema_without_rewriting_takes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tests");
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join(format!(
        "legacy-{}-{}.sqlite3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch(include_str!("../schema.sql")).unwrap();
        db.execute_batch(
            "INSERT INTO series VALUES(1,'A','');
             INSERT INTO episodes(id,series_id,title,number) VALUES(1,1,'Ep',1);
             INSERT INTO scenes(id,episode_id,title,number) VALUES(1,1,'Scene',1);
             INSERT INTO shots(id,scene_id,number,title,spec) VALUES(1,1,1,'Shot','{}');
             INSERT INTO jobs(id,shot_id,spec,shot_revision,state,attempt,worker) VALUES(1,1,'{}',1,'succeeded',1,'0');
             INSERT INTO takes(id,shot_id,job_id,attempt,artifact,tail,duration,spec,shot_revision)
                VALUES(1,1,1,1,'take.mp4','tail.png',3.0,'{}',1);
             UPDATE shots SET selected_take=1 WHERE id=1;
             INSERT INTO jobs(id,shot_id,spec,shot_revision,state,attempt,worker) VALUES(2,1,'{}',1,'running',1,'0');
             INSERT INTO jobs(id,shot_id,spec,shot_revision) VALUES(3,1,'{}',1);"
        ).unwrap();
    }
    let store = Store::open(&path).unwrap();
    let jobs = store.jobs().unwrap();
    assert_eq!(jobs.len(), 3);
    assert!(jobs.iter().all(|job| job.started_ms.is_none()));
    assert_eq!(store.series_aspect(1).unwrap(), Aspect::Wide);
    let board = store.board(None).unwrap();
    assert_eq!(board.projects[0].cover, None);
    assert_eq!(board.episodes[0].cover, None);
    assert!(
        store
            .set_cover(CoverKind::Film, 99, Some("missing.png"))
            .is_err()
    );
    store
        .set_cover(CoverKind::Film, 1, Some("film.png"))
        .unwrap();
    store
        .set_cover(CoverKind::Episode, 1, Some("episode.png"))
        .unwrap();
    assert_eq!(store.recover_interrupted().unwrap(), 1);
    drop(store);
    let reopened = Store::open(&path).unwrap();
    let board = reopened.board(None).unwrap();
    assert_eq!(board.projects[0].cover.as_deref(), Some("film.png"));
    assert_eq!(board.episodes[0].cover.as_deref(), Some("episode.png"));
    reopened.set_cover(CoverKind::Episode, 1, None).unwrap();
    let board = reopened.board(None).unwrap();
    assert_eq!(board.projects[0].cover.as_deref(), Some("film.png"));
    assert_eq!(board.episodes[0].cover, None);
    assert_eq!(reopened.take(1).unwrap().tail.as_deref(), Some("tail.png"));
    assert_eq!(
        reopened
            .jobs()
            .unwrap()
            .iter()
            .find(|job| job.id == 2)
            .unwrap()
            .state,
        "failed"
    );
}

fn active_render() -> (Store, Job, Id) {
    let mut store = Store::open(":memory:").unwrap();
    let (_, _, scene) = new_scene(&store, "retry");
    let shot = store
        .add_shot(scene, "one", &RenderSpec::default(), false)
        .unwrap();
    store.enqueue_shot(shot).unwrap();
    let job = store.claim("gpu0", None).unwrap().unwrap().job;
    store.set_stage(&job, "render").unwrap();
    (store, job, scene)
}

#[test]
fn renderer_retry_has_a_new_attempt_and_old_results_cannot_overwrite_it() {
    let (mut store, first, _) = active_render();
    let retry = store.restart_render_attempt(&first).unwrap();
    assert_eq!(retry.id, first.id);
    assert_eq!(retry.worker, first.worker);
    assert_eq!(retry.attempt, first.attempt + 1);
    assert_eq!(retry.stage.as_deref(), Some("retry"));
    assert_eq!(retry.started_ms, first.started_ms);
    assert_eq!(retry.spec, first.spec);
    assert!(store.cancelled(&first).unwrap());
    assert!(store.restart_render_attempt(&first).is_err());
    assert!(store.finish(&first, &result("late")).is_err());
    assert!(store.fail(&first, "stale error").is_err());
    assert!(!store.cancelled(&retry).unwrap());
    assert_eq!(store.jobs().unwrap().len(), 1);
    let id = store.finish(&retry, &result("fresh")).unwrap();
    assert_eq!(store.job(first.id).unwrap().take_id, Some(id));
    assert!(store.finish(&retry, &result("duplicate")).is_err());
}

#[test]
fn renderer_retry_respects_cancellation_and_worker_ownership() {
    let (mut store, first, _) = active_render();
    let foreign = Job {
        worker: Some("other".into()),
        ..first.clone()
    };
    assert!(store.restart_render_attempt(&foreign).is_err());
    store.cancel(first.id).unwrap();
    assert!(store.restart_render_attempt(&first).is_err());
    assert_eq!(store.job(first.id).unwrap().attempt, 1);
    store.acknowledge_cancel(&first).unwrap();
    assert_eq!(store.job(first.id).unwrap().state, "cancelled");
}

#[test]
fn renderer_retry_stops_on_skipped_or_edited_shot() {
    let (mut store, first, scene) = active_render();
    store.scene_visibility(scene, false, true).unwrap();
    assert!(store.restart_render_attempt(&first).is_err());
    store.scene_visibility(scene, false, false).unwrap();
    store
        .save_shot(
            first.shot_id,
            &RenderSpec {
                seed: 99,
                ..first.spec.clone()
            },
        )
        .unwrap();
    assert!(store.restart_render_attempt(&first).is_err());
    assert_eq!(store.job(first.id).unwrap().attempt, 1);
}

#[test]
fn renderer_retry_does_not_reuse_a_replaced_source() {
    let (mut store, first, scene) = active_render();
    let old = store.finish(&first, &result("old")).unwrap();
    store.enqueue_shot(first.shot_id).unwrap();
    let other = store.claim("gpu0", None).unwrap().unwrap().job;
    let new = store.finish(&other, &result("new")).unwrap();
    store.select_take(first.shot_id, old).unwrap();
    let follower = store.add_shot(scene, "follow", &first.spec, true).unwrap();
    store.enqueue_shot(follower).unwrap();
    let job = store.claim("gpu0", None).unwrap().unwrap().job;
    store.set_stage(&job, "render").unwrap();
    assert_eq!(job.source_take, Some(old));
    store.select_take(first.shot_id, new).unwrap();
    assert!(store.restart_render_attempt(&job).is_err());
    assert_eq!(store.job(job.id).unwrap().attempt, 1);
}

#[test]
fn face_repair_is_derived_and_atomic_and_references_are_scoped() -> Result<()> {
    let mut db = Store::open(":memory:")?;
    let (series, _, scene) = new_scene(&db, "หนึ่ง");
    let (other, _, _) = new_scene(&db, "สอง");
    let shot = db.add_shot(scene, "ต้นฉบับ", &RenderSpec::default(), false)?;
    db.enqueue_shot(shot)?;
    let job = db.claim("cpu", None)?.unwrap().job;
    let take = db.finish(&job, &result("tail.png"))?;
    let m = db.add_asset(series, "คน", "character", "face.png")?;
    let wrong = db.add_asset(other, "ผิด", "character", "wrong.png")?;
    let original = db.take(take)?;
    assert_eq!(db.project_for_take(take)?, series);
    let spec = RenderSpec {
        mode: Mode::FaceFix,
        input: Some(original.artifact.clone()),
        mask: Some("mask.mp4".into()),
        references: vec!["face.png".into()],
        ..Default::default()
    };
    assert!(db.enqueue_face_fix(&original, wrong, &spec).is_err());
    assert_eq!(db.assets(series)?.len(), 1);
    let id = db.enqueue_face_fix(&original, m, &spec)?;
    assert!(db.enqueue_face_fix(&original, m, &spec).is_err());
    assert_eq!(db.assets(series)?.len(), 2);
    assert!(db.track_media(series, "mask.mp4")?);
    let next = db.jobs()?.into_iter().find(|j| j.id == id).unwrap();
    assert_eq!(next.derived_from, Some(take));
    assert_eq!(next.spec.references, ["face.png"]);
    assert_eq!(db.take(take)?.artifact, original.artifact);
    Ok(())
}

fn audited(score: f64, verdict: Review, tail: &str) -> Finished {
    Finished {
        qc: Some((verdict, format!("score {score}"))),
        audit: Some(AuditReport {
            total: score,
            passed: verdict == Review::Passed,
            judged: true,
            ..AuditReport::default()
        }),
        ..result(tail)
    }
}

#[test]
fn default_hunt_tries_two_seeds_then_one_rewritten_take_and_shows_the_best() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, ep, scene) = new_scene(&store, "hunt");
    let spec = RenderSpec {
        seed: 7,
        ..RenderSpec::default()
    };
    let shot = store.add_shot(scene, "shot", &spec, false).unwrap();
    store.episode_automation(ep, true, true).unwrap();
    store.enqueue_shot(shot).unwrap();

    let first = store.claim("gpu", None).unwrap().unwrap().job;
    assert_eq!((first.hunt_seed, first.hunt_take, first.prompt_fix), (1, 1, false));
    let take1 = store.finish(&first, &audited(61.0, Review::NeedsFix, "a")).unwrap();

    let second = store.claim("gpu", None).unwrap().unwrap().job;
    assert_eq!((second.hunt_seed, second.hunt_take, second.prompt_fix), (2, 1, false));
    assert_eq!(second.hunt_root, Some(take1));
    assert_eq!(second.spec.seed, -1);
    let take2 = store.finish(&second, &audited(70.0, Review::NeedsFix, "b")).unwrap();
    // the better take is shown while the hunt goes on
    assert_eq!(store.scenes(ep).unwrap()[0].shots[0].selected_take, Some(take2));

    let third = store.claim("gpu", None).unwrap().unwrap().job;
    assert_eq!((third.hunt_seed, third.hunt_take, third.prompt_fix), (3, 2, true));
    assert_eq!(third.repair_of, Some(take2));
    let take3 = store.finish(&third, &audited(55.0, Review::NeedsFix, "c")).unwrap();

    // three renders spent: nothing more is queued and the best take stays shown
    assert!(store.claim("gpu", None).unwrap().is_none());
    let shown = store.scenes(ep).unwrap()[0].shots[0].selected_take;
    assert_eq!(shown, Some(take2));
    assert!(store.take(take2).unwrap().notes.contains("ล่าครบแล้ว"));
    assert_eq!(store.take(take3).unwrap().hunt_take, 2);
    assert_eq!(store.take(take2).unwrap().audit.unwrap().total, 70.0);
}

#[test]
fn a_passed_hunt_take_ends_the_hunt_and_is_shown() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, ep, scene) = new_scene(&store, "hunt pass");
    let shot = store.add_shot(scene, "shot", &RenderSpec::default(), false).unwrap();
    store.episode_automation(ep, true, true).unwrap();
    store.episode_hunt(ep, 5, 2).unwrap();
    store.enqueue_shot(shot).unwrap();
    let first = store.claim("gpu", None).unwrap().unwrap().job;
    store.finish(&first, &audited(80.0, Review::NeedsFix, "a")).unwrap();
    let second = store.claim("gpu", None).unwrap().unwrap().job;
    let passed = store.finish(&second, &audited(78.0, Review::Passed, "b")).unwrap();
    assert!(store.claim("gpu", None).unwrap().is_none());
    assert_eq!(store.scenes(ep).unwrap()[0].shots[0].selected_take, Some(passed));
    assert_eq!(store.take(passed).unwrap().review, Review::Passed);
}

#[test]
fn hunt_limits_are_checked_and_hunting_off_queues_nothing() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, ep, scene) = new_scene(&store, "limits");
    assert!(store.episode_hunt(ep, 2, 3).is_err());
    assert!(store.episode_hunt(ep, 13, 1).is_err());
    store.episode_hunt(ep, 1, 1).unwrap();
    let episode = store.episodes_for_film(store.episode_series(ep).unwrap()).unwrap();
    assert_eq!((episode[0].hunt_seeds, episode[0].hunt_takes), (1, 1));
    let shot = store.add_shot(scene, "shot", &RenderSpec::default(), false).unwrap();
    store.episode_automation(ep, true, true).unwrap();
    store.enqueue_shot(shot).unwrap();
    let job = store.claim("gpu", None).unwrap().unwrap().job;
    let take = store.finish(&job, &audited(10.0, Review::NeedsFix, "a")).unwrap();
    // one render allowed: the hunt is over at once
    assert!(store.claim("gpu", None).unwrap().is_none());
    assert!(store.take(take).unwrap().notes.contains("ล่าครบแล้ว"));
}

#[test]
fn whole_episode_queues_clips_without_a_usable_take_only() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, episode, scene) = new_scene(&store, "เรื่อง ทั้งตอน");
    let spec = RenderSpec::default();
    let shots: Vec<Id> = (0..3)
        .map(|i| store.add_shot(scene, &format!("ช็อต {i}"), &spec, false).unwrap())
        .collect();
    assert_eq!(store.enqueue_episode(episode).unwrap(), 3);
    let mut takes = Vec::new();
    for _ in 0..3 {
        let job = store.claim("gpu0", None).unwrap().unwrap().job;
        takes.push(store.finish(&job, &result("t.png")).unwrap());
    }
    store.review_take(takes[0], Review::Passed, "").unwrap();
    store.review_take(takes[1], Review::NeedsFix, "two people, not three").unwrap();
    // takes[2] waits for review.
    assert_eq!(store.enqueue_episode(episode).unwrap(), 1);
    let job = store.claim("gpu0", None).unwrap().unwrap().job;
    assert_eq!(job.shot_id, shots[1]);
    assert_eq!(store.enqueue_episode(episode).unwrap(), 0, "a render already waits or runs");
}

#[test]
fn an_edited_clip_can_be_queued_again_while_its_old_render_waits() {
    let mut store = Store::open(":memory:").unwrap();
    let (_, episode, scene) = new_scene(&store, "เรื่อง แก้คลิป");
    let spec = RenderSpec::default();
    let shot = store.add_shot(scene, "ช็อต", &spec, false).unwrap();
    let old = store.enqueue_shot(shot).unwrap();
    assert!(store.enqueue_shot(shot).is_err(), "same version waits already");
    store
        .save_shot(shot, &RenderSpec { prompt: "edited".into(), ..spec })
        .unwrap();
    assert_eq!(store.enqueue_episode(episode).unwrap(), 1);
    let job = store.claim("gpu0", None).unwrap().unwrap().job;
    assert_ne!(job.id, old);
    assert_eq!(job.spec.prompt, "edited");
    assert_eq!(store.job(old).unwrap().state, "cancelled");
}
