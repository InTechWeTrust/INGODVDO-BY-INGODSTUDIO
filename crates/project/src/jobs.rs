// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

const JOB_COLUMNS: &str =
    "j.id,j.shot_id,sc.episode_id,ep.series_id,j.attempt,j.spec,j.state,j.worker,j.error,
     j.source_take,j.derived_from,j.elapsed_ms,j.peak_vram_mib,sh.title,
     (SELECT id FROM takes WHERE job_id=j.id), j.started_ms,
     CASE WHEN j.state='queued' THEN CASE
       WHEN sc.skipped THEN 'scene_skipped'
       WHEN j.derived_from IS NOT NULL OR previous.id IS NULL THEN NULL
       WHEN json_extract(previous.spec,'$.mode') IN ('still','edit_still') THEN 'source_is_still'
       WHEN source.id IS NULL THEN 'source_not_selected'
       WHEN source.id IN (SELECT id FROM stale_takes) THEN 'source_stale'
       WHEN COALESCE(source.tail,'')='' THEN 'source_no_tail'
     END END, j.stage,
     (SELECT thumbnail FROM takes WHERE job_id=j.id), sc.number, sh.number, j.priority,
     j.hunt_root, j.hunt_seed, j.hunt_take, j.prompt_fix, j.repair_of";
const JOB_JOIN: &str =
    "FROM jobs j JOIN shots sh ON sh.id=j.shot_id JOIN scenes sc ON sc.id=sh.scene_id
     JOIN episodes ep ON ep.id=sc.episode_id
     LEFT JOIN shots previous ON previous.id=sh.continues_from
     LEFT JOIN takes source ON source.id=previous.selected_take";

// A queued render and an in-place retry both require a current request. A hunt render stays
// current while hunting is on, the take it follows still needs a fix, the clip still shows a take
// of the same hunt and nobody has passed the shown take.
const CURRENT_REQUEST: &str = "(j.derived_from IS NOT NULL OR j.shot_revision=sh.spec_revision)
    AND (j.repair_of IS NULL OR (
        ep.automatic_repair=1 AND ep.auto_qc=1
        AND EXISTS(SELECT 1 FROM takes repair WHERE repair.id=j.repair_of AND repair.review='needs_fix')
        AND (sh.selected_take IS j.repair_of OR sh.selected_take IN (
            SELECT ht.id FROM takes ht JOIN jobs hj ON hj.id=ht.job_id
            WHERE ht.id=COALESCE(j.hunt_root,j.repair_of) OR hj.hunt_root=COALESCE(j.hunt_root,j.repair_of)))
        AND NOT EXISTS(SELECT 1 FROM takes shown WHERE shown.id=sh.selected_take AND shown.review='passed')
    ))";

fn read_job(db: &Connection, id: Id) -> Result<Job> {
    Ok(db.query_row(
        &format!("SELECT {JOB_COLUMNS} {JOB_JOIN} WHERE j.id=?1"),
        [id],
        job_row,
    )?)
}

/// Finished jobs the board and queue page show; older ones stay in the database.
pub const RECENT_JOBS: usize = 300;

/// The same rules for every way a clip is queued (one clip, a batch, the whole episode).
/// A render job (not an upscale or face fix of a take) is already running, or waiting for the
/// clip as it is now. A waiting job for an older version of the clip is cancelled when its turn
/// comes, so it does not block a new render.
const NO_ACTIVE_RENDER: &str = "NOT EXISTS(SELECT 1 FROM jobs aj WHERE aj.shot_id=sh.id AND aj.derived_from IS NULL
     AND (aj.state IN ('running','cancel_requested') OR (aj.state='queued' AND aj.shot_revision=sh.spec_revision)))";
/// The chosen take a new render replaces: one that is out of date or marked needs fix.
const REPLACED: &str = "CASE WHEN sh.selected_take IN (SELECT id FROM stale_takes)
     OR sh.selected_take IN (SELECT id FROM takes WHERE review='needs_fix') THEN sh.selected_take END";
/// A clip without a usable take.
const NEEDS_RENDER: &str = "(sh.selected_take IS NULL OR sh.selected_take IN (SELECT id FROM stale_takes)
     OR sh.selected_take IN (SELECT id FROM takes WHERE review='needs_fix'))";

impl Store {
    pub fn has_active_jobs(&self) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN ('running','cancel_requested'))",
            [],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn recent_jobs(&self, episode: Id) -> Result<Vec<Job>> {
        let mut query = self.db.prepare(&format!(
            "SELECT {JOB_COLUMNS} {JOB_JOIN} WHERE sc.episode_id=?1
             ORDER BY j.id DESC LIMIT 40",
        ))?;
        collect(query.query_map([episode], job_row)?)
    }

    pub fn job(&self, id: Id) -> Result<Job> {
        read_job(&self.db, id)
    }

    pub fn has_queued_jobs(&self) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE state='queued')",
            [],
            |row| row.get(0),
        )?)
    }

    /// Every waiting or running job, then the most recent finished ones (newest first), so the
    /// board stays light however long a project's history grows.
    pub fn jobs(&self) -> Result<Vec<Job>> {
        self.jobs_with_history(RECENT_JOBS)
    }

    pub fn jobs_with_history(&self, finished: usize) -> Result<Vec<Job>> {
        let mut query = self.db.prepare(&format!(
            "SELECT {JOB_COLUMNS} {JOB_JOIN}
             WHERE j.state IN ('running','cancel_requested','queued')
                OR j.id IN (SELECT id FROM jobs WHERE state NOT IN ('running','cancel_requested','queued')
                            ORDER BY id DESC LIMIT ?1)
             ORDER BY CASE WHEN j.state IN ('running','cancel_requested','queued') THEN 0 ELSE 1 END,j.id DESC",
        ))?;
        collect(query.query_map([finished as i64], job_row)?)
    }

    pub fn enqueue_shot(&self, shot: Id) -> Result<Id> {
        changed(self.db.execute(
            &format!(
                "INSERT INTO jobs (shot_id,spec,priority,shot_revision,replaces_take)
                 SELECT sh.id,sh.spec,1,sh.spec_revision,{REPLACED}
                 FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                 WHERE sh.id=?1 AND sc.skipped=0 AND {NO_ACTIVE_RENDER}"
            ),
            [shot],
        )?)?;
        Ok(self.db.last_insert_rowid())
    }

    /// Queue every clip of the episode that has no usable take: none chosen, the chosen one is out
    /// of date, or it was marked needs fix. Takes waiting for review are left for the user.
    pub fn enqueue_episode(&self, episode: Id) -> Result<usize> {
        Ok(self.db.execute(
            &format!(
                "INSERT INTO jobs (shot_id,spec,shot_revision,replaces_take)
                 SELECT sh.id,sh.spec,sh.spec_revision,{REPLACED}
                 FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                 WHERE sc.episode_id=?1 AND sc.skipped=0 AND {NEEDS_RENDER} AND {NO_ACTIVE_RENDER}
                 ORDER BY sc.number,sh.number,sh.id"
            ),
            [episode],
        )?)
    }

    pub fn enqueue_batch(
        &mut self,
        episode: Id,
        shots: &[Id],
        upscale: Option<Mode>,
    ) -> Result<usize> {
        ensure!((1..=1000).contains(&shots.len()), "Select 1–1000 shots");
        ensure!(
            upscale.is_none_or(Mode::is_upscale),
            "Select a valid batch action"
        );
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut count = 0;
        for shot in shots
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
        {
            let belongs: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                  WHERE sh.id=?1 AND sc.episode_id=?2 AND sc.skipped=0)",
                params![shot, episode],
                |r| r.get(0),
            )?;
            ensure!(belongs, "Shot is not active in this episode");
            if let Some(mode) = upscale {
                let take = tx
                    .query_row(
                        "SELECT t.artifact,t.duration,t.id,t.spec FROM takes t
                     JOIN shots sh ON sh.selected_take=t.id AND sh.id=t.shot_id
                     WHERE sh.id=?1 AND t.id NOT IN (SELECT id FROM stale_takes)",
                        [shot],
                        |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, f64>(1)?,
                                r.get::<_, Id>(2)?,
                                json_column::<RenderSpec>(r, 3)?,
                            ))
                        },
                    )
                    .optional()?;
                if let Some((path, duration, take_id, spec)) = take {
                    let spec = derived_spec(spec, path, duration, mode, None);
                    count += push_derived(&tx, take_id, &spec, 0)?;
                }
            } else {
                count += tx.execute(
                    &format!(
                        "INSERT INTO jobs (shot_id,spec,shot_revision,replaces_take)
                         SELECT sh.id,sh.spec,sh.spec_revision,{REPLACED}
                         FROM shots sh WHERE sh.id=?1 AND {NO_ACTIVE_RENDER}"
                    ),
                    [shot],
                )?;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn enqueue_derived(&self, take: Id, mode: Mode, mask: Option<String>) -> Result<Id> {
        self.enqueue_derived_at(take, mode, mask, None)
    }

    /// `enqueue_derived` with the upscaler to use for RelayVSR (×2 when none is given).
    pub fn enqueue_derived_at(
        &self,
        take: Id,
        mode: Mode,
        mask: Option<String>,
        upscaler: Option<ingod_contracts::Upscaler>,
    ) -> Result<Id> {
        ensure!(
            mode.is_upscale() || mode == Mode::FaceFix,
            "Not a take processing mode"
        );
        let original = self.take(take)?;
        ensure!(!original.stale, "Choose a current take for processing");
        ensure!(
            mode != Mode::FaceFix || mask.as_ref().is_some_and(|m| !m.trim().is_empty()),
            "Select a mask for FaceFix"
        );
        let mut spec = derived_spec(
            original.spec,
            original.artifact,
            original.duration,
            mode,
            mask,
        );
        if mode.is_upscale() {
            spec.options.upscaler = upscaler;
        }
        changed(push_derived(&self.db, take, &spec, 1)?)?;
        Ok(self.db.last_insert_rowid())
    }

    /// FaceFix after PixelAI Labs' H3 FaceFix (custom Tela): the face `pick` is followed through the
    /// take and redrawn from the clip's first picture reference, into a new take.
    pub fn enqueue_face_follow(&self, take: Id, pick: ingod_contracts::FacePick) -> Result<Id> {
        let original = self.take(take)?;
        ensure!(!original.stale && original.duration > 0.0, "Choose a current video take");
        let mut spec = derived_spec(original.spec, original.artifact, original.duration, Mode::FaceFix, None);
        spec.options.face_pick = Some(pick);
        changed(push_derived(&self.db, take, &spec, 1)?)?;
        Ok(self.db.last_insert_rowid())
    }

    /// A take made from `take` on this machine (a new frame rate): recorded as a finished job
    /// derived from it, on the same clip and revision. The clip keeps the take it uses.
    pub fn add_processed_take(
        &mut self,
        take: Id,
        spec: &RenderSpec,
        media: crate::ImportedTake<'_>,
        note: &str,
    ) -> Result<Id> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let encoded = serde_json::to_string(spec)?;
        let made = tx.execute(
            "INSERT INTO jobs(shot_id,spec,derived_from,shot_revision,state,stage)
             SELECT shot_id,?2,id,shot_revision,'succeeded','processed' FROM takes WHERE id=?1",
            params![take, encoded],
        )?;
        ensure!(made == 1, "No such take");
        let job = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO takes(shot_id,job_id,attempt,artifact,thumbnail,tail,derived_from,duration,spec,shot_revision,notes)
             SELECT shot_id,?2,0,?3,?4,?5,?1,?6,?7,shot_revision,?8 FROM takes WHERE id=?1",
            params![take, job, media.artifact, media.preview, media.tail, media.duration, encoded, note],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    pub fn project_for_take(&self, take: Id) -> Result<Id> {
        self.db
            .query_row(
                "SELECT ep.series_id FROM takes t JOIN shots sh ON sh.id=t.shot_id
             JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes ep ON ep.id=sc.episode_id
             WHERE t.id=?1",
                [take],
                |r| r.get(0),
            )
            .context("No project for this take")
    }

    /// Publish the generated mask and its derivative in the same transaction.
    pub fn enqueue_face_fix(
        &mut self,
        original: &Take,
        reference: Id,
        spec: &RenderSpec,
    ) -> Result<Id> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mask = spec
            .mask
            .as_deref()
            .filter(|p| !p.is_empty())
            .context("Missing face mask")?;
        ensure!(
            spec.mode == Mode::FaceFix
                && spec.input.as_ref() == Some(&original.artifact)
                && spec.references.len() == 1,
            "Select the original take and one reference"
        );
        let project:Id=tx.query_row(
            "SELECT ep.series_id FROM takes t JOIN shots sh ON sh.id=t.shot_id
             JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes ep ON ep.id=sc.episode_id
             JOIN assets a ON a.series_id=ep.series_id WHERE t.id=?1 AND t.job_id=?2 AND t.artifact=?3
             AND t.id NOT IN (SELECT id FROM stale_takes) AND a.id=?4 AND a.path=?5",
            params![original.id,original.job_id,original.artifact,reference,spec.references[0]],|r|r.get(0)
        ).context("Choose a current take and a reference from its project")?;
        let name = format!("FaceFix · #{}", original.id);
        tx.execute(
            "INSERT INTO assets(series_id,title,kind,version,path,description)
          SELECT ?1,?2,'media',COALESCE(MAX(version),0)+1,?3,'Tela FaceFix mask'
          FROM assets WHERE series_id=?1 AND title=?2 AND kind='media'",
            params![project, name, mask],
        )?;
        changed(push_derived(&tx, original.id, spec, 1)?)?;
        let job = tx.last_insert_rowid();
        tx.commit()?;
        Ok(job)
    }

    pub fn enqueue_auto_repair(&self, take: Id) -> Result<bool> {
        Ok(matches!(
            enqueue_hunt(&self.db, take)?,
            Some(HuntStep::Seed | HuntStep::Take)
        ))
    }

    #[cfg(test)]
    fn claim(&mut self, worker: &str, last_series: Option<Id>) -> Result<Option<Claim>> {
        self.claim_ready(worker, last_series, |_, _| Ok(()))
    }

    pub fn claim_ready(
        &mut self,
        worker: &str,
        last_series: Option<Id>,
        mut ready: impl FnMut(&Job, Option<&str>) -> Result<()>,
    ) -> Result<Option<Claim>> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(&format!(
            "UPDATE jobs AS j SET state='cancelled',error='Shot or automatic repair settings changed'
             WHERE j.state='queued' AND EXISTS(
               SELECT 1 FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes ep ON ep.id=sc.episode_id
                WHERE sh.id=j.shot_id AND NOT ({CURRENT_REQUEST})
             )"), [],
        )?;
        let mut candidate = None;
        for (job, source, frame) in job_candidates(&tx, worker, last_series)? {
            let preflight = wardrobe::prepare(&tx, &job).and_then(|resolved| {
                // The project's main model and realistic look go on top of the dressed spec.
                let base = resolved.as_ref().unwrap_or(&job.spec);
                let resolved = film::with_look(&tx, job.series_id, base)?.or(resolved);
                if let Some(spec) = resolved {
                    let dressed = Job {
                        spec,
                        ..job.clone()
                    };
                    ready(&dressed, frame.as_deref())?;
                    tx.execute(
                        "UPDATE jobs SET spec=?2 WHERE id=?1",
                        params![job.id, serde_json::to_string(&dressed.spec)?],
                    )?;
                    Ok(())
                } else {
                    ready(&job, frame.as_deref())
                }
            });
            if let Err(error) = preflight {
                let reason = format!("{error:#}");
                tx.execute(
                    "UPDATE jobs SET error=?2 WHERE id=?1 AND error IS NOT ?2",
                    params![job.id, reason],
                )?;
            } else {
                candidate = Some((job.id, source, frame));
                break;
            }
        }
        let Some((id, source_take, source_frame)) = candidate else {
            tx.commit()?;
            return Ok(None);
        };
        changed(tx.execute(
            "UPDATE jobs SET state='running',worker=?2,attempt=attempt+1,source_take=?3,error=NULL,
               started_ms=CAST(unixepoch('subsec')*1000 AS INTEGER),stage='preflight'
             WHERE id=?1 AND state='queued'",
            params![id, worker, source_take],
        )?)?;
        let job = read_job(&tx, id)?;
        tx.commit()?;
        Ok(Some(Claim { job, source_frame }))
    }

    pub fn cancel(&self, id: Id) -> Result<()> {
        changed(self.db.execute(
            "UPDATE jobs SET state=CASE state WHEN 'queued' THEN 'cancelled' ELSE 'cancel_requested' END
             WHERE id=?1 AND state IN ('queued','running','cancel_requested')", [id],
        )?)
    }

    /// Ask every running job to stop (Clear VRAM + RAM): the worker ends its process tree. Returns
    /// how many were asked. Queued jobs stay queued.
    pub fn cancel_running(&self) -> Result<usize> {
        Ok(self.db.execute("UPDATE jobs SET state='cancel_requested' WHERE state='running'", [])?)
    }

    /// Clear failed jobs from the "Needs you" list: one (`Some(id)`) or all. Only a failure that
    /// left no take and roots no seed hunt goes; returns how many went.
    pub fn dismiss_failed(&self, id: Option<Id>) -> Result<usize> {
        Ok(self.db.execute(
            "DELETE FROM jobs WHERE state='failed' AND (?1 IS NULL OR id=?1)
               AND NOT EXISTS(SELECT 1 FROM takes t WHERE t.job_id=jobs.id)
               AND NOT EXISTS(SELECT 1 FROM jobs o WHERE o.hunt_root=jobs.id AND o.id<>jobs.id)",
            [id],
        )?)
    }

    pub fn retry(&self, id: Id) -> Result<()> {
        changed(self.db.execute(
            "UPDATE jobs AS j SET state='queued',worker=NULL,error=NULL,started_ms=NULL,elapsed_ms=NULL,peak_vram_mib=NULL,stage=NULL
             WHERE id=?1 AND state IN ('failed','cancelled')
               AND (j.derived_from IS NOT NULL OR j.shot_revision=(SELECT spec_revision FROM shots WHERE id=j.shot_id))
               AND NOT EXISTS(SELECT 1 FROM jobs active WHERE active.shot_id=j.shot_id
                   AND active.state IN ('queued','running','cancel_requested') AND active.derived_from IS j.derived_from
                   AND (j.derived_from IS NULL OR json_extract(active.spec,'$.mode')=json_extract(j.spec,'$.mode')))",
            [id],
        )?)
    }

    /// Keep the worker lease and invalidate all receipts from the interrupted attempt.
    /// Only the worker may request this transition, before any media is delivered.
    pub fn restart_render_attempt(&mut self, job: &Job) -> Result<Job> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let updated = tx.execute(
            &format!(
                "UPDATE jobs AS j SET attempt=attempt+1,stage='retry'
                 WHERE id=?1 AND attempt=?2 AND worker=?3 AND state='running' AND stage='render'
                 AND EXISTS(
                    SELECT 1 FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                    JOIN episodes ep ON ep.id=sc.episode_id
                    LEFT JOIN shots previous ON previous.id=sh.continues_from
                    WHERE sh.id=j.shot_id AND sc.skipped=0 AND {CURRENT_REQUEST}
                      AND CASE WHEN j.derived_from IS NOT NULL THEN
                        j.derived_from NOT IN (SELECT id FROM stale_takes)
                      ELSE
                        j.source_take IS previous.selected_take AND
                        (j.source_take IS NULL OR j.source_take NOT IN (SELECT id FROM stale_takes))
                      END
                 )"
            ),
            params![job.id, job.attempt, job.worker],
        )?;
        ensure!(
            updated == 1,
            "Job cancelled, changed or no longer rendering"
        );
        let next = read_job(&tx, job.id)?;
        tx.commit()?;
        Ok(next)
    }

    pub fn set_stage(&self, job: &Job, stage: &str) -> Result<()> {
        self.db.execute(
            "UPDATE jobs SET stage=?4 WHERE id=?1 AND attempt=?2 AND worker=?3 AND state='running'",
            params![job.id, job.attempt, job.worker, stage],
        )?;
        Ok(())
    }

    pub fn cancelled(&self, job: &Job) -> Result<bool> {
        let state: Option<String> = self
            .db
            .query_row(
                "SELECT state FROM jobs WHERE id=?1 AND attempt=?2 AND worker=?3",
                params![job.id, job.attempt, job.worker],
                |r| r.get(0),
            )
            .optional()?;
        Ok(state.as_deref() != Some("running"))
    }

    pub fn finish(&mut self, job: &Job, result: &Finished) -> Result<Id> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "UPDATE jobs SET state='succeeded',elapsed_ms=?4,peak_vram_mib=?5,stage=NULL
             WHERE id=?1 AND attempt=?2 AND worker=?3 AND state='running'",
            params![
                job.id,
                job.attempt,
                job.worker,
                result.elapsed_ms,
                result.peak_vram_mib
            ],
        )? != 1
        {
            tx.execute(
                "UPDATE jobs SET state='cancelled',error='Cancelled before completion',stage=NULL
                 WHERE id=?1 AND attempt=?2 AND worker=?3 AND state='cancel_requested'",
                params![job.id, job.attempt, job.worker],
            )?;
            tx.commit()?;
            bail!("Attempt is cancelled or no longer current");
        }
        let (verdict, notes) = result
            .qc
            .as_ref()
            .map_or((Review::Pending, ""), |(verdict, notes)| {
                (*verdict, notes.as_str())
            });
        let audit = result.audit.as_ref().map(serde_json::to_string).transpose()?;
        let score = result.audit.as_ref().map(|report| report.total);
        tx.execute(
            "INSERT INTO takes (shot_id,job_id,attempt,artifact,thumbnail,tail,source_take,derived_from,duration,spec,shot_revision,review,notes,audit,score)
             SELECT shot_id,id,attempt,?2,?3,?4,source_take,derived_from,?5,COALESCE(?8,spec),shot_revision,?6,?7,?9,?10 FROM jobs WHERE id=?1",
             params![job.id, result.artifact, result.thumbnail, result.tail, result.duration, verdict.as_str(), notes,
                result.resolved_spec.as_ref().map(serde_json::to_string).transpose()?, audit, score],
        )?;
        let take = tx.last_insert_rowid();
        tx.execute(
            "UPDATE shots SET selected_take=?2
             WHERE ?2 NOT IN (SELECT id FROM stale_takes) AND EXISTS(
                SELECT 1 FROM jobs j WHERE j.id=?1 AND j.shot_id=shots.id AND j.derived_from IS NULL
                   AND j.repair_of IS NULL
                   AND (shots.selected_take IS NULL OR shots.selected_take IS j.replaces_take)
             )",
            params![job.id, take],
        )?;
        if job.repair_of.is_some() {
            show_best_of_hunt(&tx, job, take, verdict)?;
        }
        if verdict == Review::NeedsFix && enqueue_hunt(&tx, take)? == Some(HuntStep::Done) {
            let best = best_of_hunt(&tx, take)?;
            tx.execute(
                "UPDATE takes SET notes=notes || char(10) || ?2 WHERE id=?1",
                params![
                    best,
                    "ล่าครบแล้ว · เก็บเทคคะแนนสูงสุดไว้ให้ตัดสิน • Hunt finished: the best take waits for your call"
                ],
            )?;
        }
        tx.commit()?;
        Ok(take)
    }

    pub fn fail(&self, job: &Job, message: &str) -> Result<()> {
        let count=self.db.execute(
            "UPDATE jobs SET state=CASE state WHEN 'cancel_requested' THEN 'cancelled' ELSE 'failed' END,error=?4,stage=NULL
             WHERE id=?1 AND attempt=?2 AND worker=?3 AND state IN ('running','cancel_requested')",
            params![job.id, job.attempt, job.worker, message],
        )?;
        if count == 1 {
            return Ok(());
        }
        ensure!(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE id=?1 AND attempt=?2 AND worker=?3 AND state='cancelled')",
            params![job.id,job.attempt,job.worker], |row| row.get::<_,bool>(0),
        )?, "Attempt is no longer current");
        Ok(())
    }

    pub fn acknowledge_cancel(&self, job: &Job) -> Result<()> {
        self.db.execute(
            "UPDATE jobs SET state='cancelled',error='Cancelled before completion',stage=NULL
             WHERE id=?1 AND attempt=?2 AND worker=?3 AND state='cancel_requested'",
            params![job.id, job.attempt, job.worker],
        )?;
        Ok(())
    }

    /// Call only after acquiring the desktop's exclusive data-directory lock.
    pub fn recover_interrupted(&self) -> Result<usize> {
        Ok(self.db.execute(
            "UPDATE jobs SET state=CASE state WHEN 'cancel_requested' THEN 'cancelled' ELSE 'failed' END,
              error='Previous session ended before confirming this attempt',stage=NULL
             WHERE state IN ('running','cancel_requested')", [],
        )?)
    }
}

type JobCandidate = (Job, Option<Id>, Option<String>);

fn job_candidates(
    db: &Connection,
    worker: &str,
    last_series: Option<Id>,
) -> Result<Vec<JobCandidate>> {
    let mut query = db.prepare(&format!(
        "SELECT {JOB_COLUMNS},
            CASE WHEN j.derived_from IS NULL THEN source.id END,
            CASE WHEN j.derived_from IS NULL THEN source.tail END
         {JOB_JOIN} WHERE j.state='queued' AND sc.skipped=0
           AND NOT EXISTS(SELECT 1 FROM jobs active WHERE active.worker=?1 AND active.state IN ('running','cancel_requested'))
           AND (j.derived_from IS NOT NULL OR previous.id IS NULL OR
                (json_extract(previous.spec,'$.mode') NOT IN ('still','edit_still')
                  AND COALESCE(source.tail,'')<>'' AND source.id NOT IN (SELECT id FROM stale_takes)))
         ORDER BY ep.series_id IS ?2, j.priority DESC, j.id",
    ))?;
    collect(query.query_map(params![worker, last_series], |r| {
        Ok((job_row(r)?, r.get(27)?, r.get(28)?))
    })?)
}

fn derived_spec(
    original: RenderSpec,
    path: String,
    duration: f64,
    mode: Mode,
    mask: Option<String>,
) -> RenderSpec {
    // A face fix keeps the first picture reference as identity and asks for the face only, the
    // same way the face repair panel does.
    let face_fix = mode == Mode::FaceFix;
    let identity: Vec<String> = if face_fix {
        original
            .references
            .iter()
            .find(|file| {
                let lower = file.to_ascii_lowercase();
                [".png", ".jpg", ".jpeg", ".webp", ".bmp"].iter().any(|ext| lower.ends_with(ext))
            })
            .cloned()
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    let mut options = RenderOptions {
        crf: original.options.crf,
        pixel_format: original.options.pixel_format,
        ..RenderOptions::default()
    };
    if face_fix {
        options.mask.denoise = Some(0.45);
        options.mask.feather = 5;
    }
    let prompt = match (face_fix, identity.is_empty()) {
        (true, false) => "Restore the masked face using <Picture 1> as the identity reference. Preserve the source expression, head motion, lighting, framing, background and lip movement.".to_owned(),
        (true, true) => "Restore the masked face. Preserve the source expression, head motion, lighting, framing, background and lip movement.".to_owned(),
        _ => original.prompt.clone(),
    };
    RenderSpec {
        mode,
        prompt,
        steps: if face_fix { Some(8) } else { original.steps },
        input: Some(path),
        mask,
        first_frame: None,
        last_frame: None,
        references: identity,
        audio: Audio::Silent,
        audio_file: None,
        output_still: duration <= 0.0,
        loras: Vec::new(),
        options,
        ..original
    }
}

fn push_derived(db: &Connection, take: Id, spec: &RenderSpec, priority: i64) -> Result<usize> {
    Ok(db.execute(
        "INSERT INTO jobs (shot_id,spec,derived_from,priority,shot_revision)
         SELECT shot_id,?2,id,?3,shot_revision FROM takes WHERE id=?1 AND NOT EXISTS(
           SELECT 1 FROM jobs WHERE derived_from=?1 AND state IN ('queued','running','cancel_requested')
             AND json_extract(spec,'$.mode')=json_extract(?2,'$.mode')
         )", params![take,serde_json::to_string(spec)?,priority],
    )?)
}

/// Takes of the hunt that `take` belongs to: its first take and every take rendered for it.
const HUNT_TAKES: &str = "SELECT ht.id FROM takes ht JOIN jobs hj ON hj.id=ht.job_id
     WHERE ht.id=?1 OR hj.hunt_root=?1";

fn hunt_root(db: &Connection, take: Id) -> Result<Id> {
    Ok(db.query_row(
        "SELECT COALESCE(j.hunt_root,t.id) FROM takes t JOIN jobs j ON j.id=t.job_id WHERE t.id=?1",
        [take],
        |r| r.get(0),
    )?)
}

/// The take of the hunt to show: a passed one, else the highest score, else the newest.
fn best_of_hunt(db: &Connection, take: Id) -> Result<Id> {
    let root = hunt_root(db, take)?;
    Ok(db.query_row(
        &format!(
            "SELECT t.id FROM takes t WHERE t.id IN ({HUNT_TAKES})
               AND t.id NOT IN (SELECT id FROM stale_takes)
             ORDER BY t.review='passed' DESC, t.score IS NULL, t.score DESC, t.id DESC LIMIT 1"
        ),
        [root],
        |r| r.get(0),
    )?)
}

/// After a hunt render, the clip shows the best take of the hunt, unless someone picked another.
fn show_best_of_hunt(db: &Connection, job: &Job, take: Id, verdict: Review) -> Result<()> {
    let best = if verdict == Review::Passed {
        take
    } else {
        best_of_hunt(db, take)?
    };
    let root = hunt_root(db, take)?;
    db.execute(
        &format!(
            "UPDATE shots SET selected_take=?2
             WHERE id=?3 AND ?2 NOT IN (SELECT id FROM stale_takes)
               AND (selected_take IS NULL OR selected_take IN ({HUNT_TAKES}))"
        ),
        params![root, best, job.shot_id],
    )?;
    Ok(())
}

/// Queue the next render of a hunt after `take` failed Smart Audit: a new seed while the prompt
/// version still has renders, then a rewritten prompt, until the episode's budget is spent.
/// Returns None when this take is not part of an active hunt.
fn enqueue_hunt(db: &Connection, take: Id) -> Result<Option<HuntStep>> {
    let row = db
        .query_row(
            "SELECT COALESCE(j.hunt_root,t.id),j.hunt_seed,j.hunt_take,ep.hunt_seeds,ep.hunt_takes
             FROM takes t JOIN jobs j ON j.id=t.job_id
             JOIN shots sh ON sh.id=t.shot_id JOIN scenes sc ON sc.id=sh.scene_id
             JOIN episodes ep ON ep.id=sc.episode_id
             WHERE t.id=?1 AND t.review='needs_fix' AND t.derived_from IS NULL
                AND ep.automatic_repair=1 AND ep.auto_qc=1 AND sc.skipped=0
                AND t.id NOT IN (SELECT id FROM stale_takes)
                AND (sh.selected_take IS t.id OR sh.selected_take IN (
                    SELECT ht.id FROM takes ht JOIN jobs hj ON hj.id=ht.job_id
                    WHERE ht.id=COALESCE(j.hunt_root,t.id) OR hj.hunt_root=COALESCE(j.hunt_root,t.id)))",
            [take],
            |r| {
                Ok((
                    r.get::<_, Id>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((root, seed, version, seeds, takes)) = row else {
        return Ok(None);
    };
    let small = |n: i64| n.clamp(0, 255) as u8;
    let in_take: i64 = db.query_row(
        &format!(
            "SELECT count(*) FROM takes t JOIN jobs j ON j.id=t.job_id
             WHERE t.id IN ({HUNT_TAKES}) AND j.hunt_take=?2"
        ),
        params![root, version],
        |r| r.get(0),
    )?;
    let step = hunt_step(small(seeds), small(takes), small(seed), small(version), small(in_take));
    let (next_take, rewrite) = match step {
        HuntStep::Done => return Ok(Some(step)),
        HuntStep::Seed => (version, false),
        HuntStep::Take => (version + 1, true),
    };
    let queued = db.execute(
        "INSERT OR IGNORE INTO jobs
           (shot_id,spec,repair_of,replaces_take,shot_revision,hunt_root,hunt_seed,hunt_take,prompt_fix,priority)
         SELECT t.shot_id,json_set(t.spec,'$.seed',-1),t.id,t.id,t.shot_revision,?2,?3,?4,?5,1
         FROM takes t WHERE t.id=?1",
        params![take, root, seed + 1, next_take, rewrite],
    )?;
    Ok((queued == 1).then_some(step))
}

fn job_row(r: &Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        shot_id: r.get(1)?,
        episode_id: r.get(2)?,
        series_id: r.get(3)?,
        attempt: r.get(4)?,
        spec: json_column(r, 5)?,
        state: r.get(6)?,
        worker: r.get(7)?,
        error: r.get(8)?,
        source_take: r.get(9)?,
        derived_from: r.get(10)?,
        elapsed_ms: r.get(11)?,
        peak_vram_mib: r.get(12)?,
        shot_title: r.get(13)?,
        take_id: r.get(14)?,
        started_ms: r.get(15)?,
        blocked: r.get(16)?,
        stage: r.get(17)?,
        thumbnail: r.get(18)?,
        scene_number: r.get(19)?,
        shot_number: r.get(20)?,
        priority: r.get(21)?,
        hunt_root: r.get(22)?,
        hunt_seed: r.get(23)?,
        hunt_take: r.get(24)?,
        prompt_fix: r.get(25)?,
        repair_of: r.get(26)?,
    })
}

#[cfg(test)]
mod tests;
