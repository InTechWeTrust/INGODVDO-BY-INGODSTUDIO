// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::{Context, Result};
use ingod_contracts::Job;
use ingod_project::Claim;
use ingod_tela::TransientRenderError;

/// A second attempt must use the same random seed and its own attempt directory.
/// The database transition, not the renderer, owns cancellation and supersession.
pub(super) fn run<T>(
    claim: Claim,
    mut render: impl FnMut(&Claim) -> Result<T>,
    restart: impl FnOnce(&Job) -> Result<Job>,
) -> (Job, Result<T>) {
    let mut first = claim;
    if first.job.spec.seed < 0 {
        first.job.spec.seed = i64::from(uuid::Uuid::new_v4().as_u128() as u32);
    }
    let error = match render(&first) {
        Err(error) if error.is::<TransientRenderError>() => error,
        outcome => return (first.job, outcome),
    };
    let mut job = match restart(&first.job) {
        Ok(job) => job,
        Err(reason) => {
            return (
                first.job,
                Err(error.context(format!("Retry stopped: {reason:#}"))),
            );
        }
    };
    job.spec.seed = first.job.spec.seed;
    let retry = Claim {
        job,
        source_frame: first.source_frame,
    };
    let outcome = render(&retry).with_context(|| {
        format!(
            "Automatic retry failed after attempt {} ({error:#})",
            first.job.attempt
        )
    });
    (retry.job, outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::RenderSpec;
    use ingod_project::Store;

    fn active() -> (Store, Claim) {
        let mut db = Store::open(":memory:").unwrap();
        let film = db.create_series("fixture", "").unwrap();
        let episode = db.add_episode(film, "one").unwrap();
        let scene = db.add_scene(episode, "scene", "").unwrap();
        let spec = RenderSpec {
            seed: -1,
            ..RenderSpec::default()
        };
        let shot = db.add_shot(scene, "shot", &spec, false).unwrap();
        db.enqueue_shot(shot).unwrap();
        let claim = db
            .claim_ready("fake", None, |_, _| Ok(()))
            .unwrap()
            .unwrap();
        db.set_stage(&claim.job, "render").unwrap();
        (db, claim)
    }

    fn transient() -> anyhow::Error {
        anyhow::Error::new(TransientRenderError("simulated outage")).context("render")
    }

    #[test]
    fn correct_attempt_and_seed_reach_a_single_delivery() {
        let (mut db, claim) = active();
        let mut starts = vec![];
        let mut delivered = 0;
        let (job, result) = run(
            claim,
            |attempt| {
                starts.push((attempt.job.attempt, attempt.job.spec.seed));
                if starts.len() == 1 {
                    return Err(transient());
                }
                delivered += 1;
                Ok("result")
            },
            |j| db.restart_render_attempt(j),
        );
        assert_eq!(job.attempt, 2);
        assert_eq!(result.unwrap(), "result");
        assert_eq!(starts, [(1, job.spec.seed), (2, job.spec.seed)]);
        assert!(job.spec.seed >= 0);
        assert_eq!(delivered, 1);
        assert_eq!(db.job(job.id).unwrap().spec.seed, -1);
    }

    #[test]
    fn exhausted_retry_ends_in_failed_state_without_a_take() {
        let (mut db, claim) = active();
        let (job, result) = run::<()>(
            claim,
            |_| Err(transient()),
            |j| db.restart_render_attempt(j),
        );
        let message = format!("{:#}", result.unwrap_err());
        assert!(message.contains("simulated outage"));
        assert_eq!(job.attempt, 2);
        db.fail(&job, &message).unwrap();
        let saved = db.job(job.id).unwrap();
        assert_eq!(saved.state, "failed");
        assert_eq!(saved.stage, None);
        assert_eq!(saved.take_id, None);
    }

    #[test]
    fn permanent_error_and_cancellation_do_not_retry() {
        let (mut db, claim) = active();
        let (_, result) = run::<()>(
            claim.clone(),
            |_| anyhow::bail!("bad setup"),
            |_| panic!("invalid setup must not retry"),
        );
        assert_eq!(result.unwrap_err().to_string(), "bad setup");
        db.cancel(claim.job.id).unwrap();
        let mut count = 0;
        let (job, result) = run::<()>(
            claim,
            |_| {
                count += 1;
                Err(transient())
            },
            |j| db.restart_render_attempt(j),
        );
        assert!(result.is_err());
        assert_eq!(count, 1);
        assert_eq!(job.attempt, 1);
        db.acknowledge_cancel(&job).unwrap();
        assert_eq!(db.job(job.id).unwrap().state, "cancelled");
    }
}
