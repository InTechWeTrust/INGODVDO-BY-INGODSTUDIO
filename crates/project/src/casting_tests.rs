// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[test]
fn candidates_share_a_shot_with_independent_jobs_and_selected_take() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let (_, episode) = store.studio_target(None)?;
    let options = [11, 22, 33].map(|seed| RenderSpec {
        seed,
        ..Default::default()
    });
    let ids = store.enqueue_studio_takes(episode, "Casting", &options)?;
    assert_eq!(ids.len(), 3);
    let first = store.job(ids[0])?;
    store.cancel(ids[1])?;
    let mut takes = Vec::new();
    for i in [0, 2] {
        let claim = store.claim_ready("cpu-test", None, |_, _| Ok(()))?.unwrap();
        assert_eq!(claim.job.id, ids[i]);
        assert_eq!(claim.job.shot_id, first.shot_id);
        assert_eq!(claim.job.spec, options[i]);
        let take = store.finish(
            &claim.job,
            &Finished {
                artifact: format!("take-{i}.mp4"),
                thumbnail: None,
                tail: None,
                duration: 2.0,
                elapsed_ms: 1,
                peak_vram_mib: None,
                qc: None,
                resolved_spec: None,
                audit: None,
            },
        )?;
        takes.push(take);
    }
    let scenes = store.scenes(episode)?;
    assert_eq!(scenes[0].shots.len(), 1);
    assert_eq!(scenes[0].shots[0].takes.len(), 2);
    assert_eq!(scenes[0].shots[0].selected_take, Some(takes[0]));
    assert_eq!(store.take(takes[1])?.spec.seed, 33);
    Ok(())
}

#[test]
fn invalid_or_failed_batch_leaves_no_partial_shot() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let (_, episode) = store.studio_target(None)?;
    assert!(store.enqueue_studio_takes(episode, "Cast", &[]).is_err());
    assert!(
        store
            .enqueue_studio_takes(episode, "Cast", &vec![RenderSpec::default(); 9])
            .is_err()
    );
    store.db.execute_batch(
        "CREATE TRIGGER fail_second BEFORE INSERT ON jobs WHEN EXISTS(SELECT 1 FROM jobs)
         BEGIN SELECT RAISE(ABORT,'fixture'); END;",
    )?;
    assert!(
        store
            .enqueue_studio_takes(episode, "Cast", &vec![RenderSpec::default(); 2])
            .is_err()
    );
    assert!(store.scenes(episode)?.is_empty());
    assert!(store.jobs()?.is_empty());
    Ok(())
}

#[test]
fn clearing_memory_stops_only_the_running_jobs() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let (_, episode) = store.studio_target(None)?;
    let options = [1, 2].map(|seed| RenderSpec { seed, ..Default::default() });
    let ids = store.enqueue_studio_takes(episode, "Clear", &options)?;
    let running = store.claim_ready("cpu-test", None, |_, _| Ok(()))?.unwrap().job;
    assert_eq!(store.cancel_running()?, 1);
    assert!(store.cancelled(&running)?);
    let waiting = store.job(ids[1])?;
    assert_eq!(waiting.state, "queued");
    assert_eq!(store.cancel_running()?, 0);
    Ok(())
}

#[test]
fn old_failures_can_be_cleared_one_or_all() -> Result<()> {
    let mut store = Store::open(":memory:")?;
    let (_, episode) = store.studio_target(None)?;
    let options = [1, 2, 3].map(|seed| RenderSpec { seed, ..Default::default() });
    let ids = store.enqueue_studio_takes(episode, "Clear", &options)?;
    for _ in 0..2 {
        let job = store.claim_ready("cpu-test", None, |_, _| Ok(()))?.unwrap().job;
        store.fail(&job, "broke")?;
    }
    assert_eq!(store.dismiss_failed(Some(ids[2]))?, 0, "a queued job is not a failure");
    assert_eq!(store.dismiss_failed(Some(ids[0]))?, 1);
    assert!(store.job(ids[0]).is_err());
    assert_eq!(store.dismiss_failed(None)?, 1);
    assert_eq!(store.job(ids[2])?.state, "queued");
    Ok(())
}
