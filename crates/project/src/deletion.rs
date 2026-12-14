// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteKind {
    Clip,
    Take,
    Episode,
    Film,
    Asset,
}

#[derive(Default)]
struct Scope {
    film: Option<Id>,
    scene: Option<Id>,
    episodes: Vec<Id>,
    episode_cover: Option<Id>,
    clips: Vec<Id>,
    take: Option<Id>,
    assets: Vec<Id>,
}

pub struct DeletionPlan {
    pub files: BTreeSet<String>,
    pub shared_files: BTreeSet<String>,
    pub referenced_files: BTreeSet<String>,
    pub episodes: Vec<Id>,
    pub retained_episodes: Vec<Id>,
    pub jobs: Vec<(Id, i64)>,
}

impl Store {
    pub fn change_cover(
        &mut self,
        kind: CoverKind,
        id: Id,
        cover: Option<&str>,
        batch: &str,
        stage: impl FnOnce(&DeletionPlan) -> Result<bool>,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (select, update, scope) = match kind {
            CoverKind::Film => (
                "SELECT cover FROM series WHERE id=?1",
                "UPDATE series SET cover=?2 WHERE id=?1",
                Scope {
                    film: Some(id),
                    ..Scope::default()
                },
            ),
            CoverKind::Episode => (
                "SELECT cover FROM episodes WHERE id=?1",
                "UPDATE episodes SET cover=?2 WHERE id=?1",
                Scope {
                    episode_cover: Some(id),
                    ..Scope::default()
                },
            ),
        };
        let previous: Option<String> = tx.query_row(select, [id], |row| row.get(0))?;
        let retire = previous
            .as_deref()
            .filter(|path| Some(*path) != cover)
            .map(|_| scope.plan(&tx))
            .transpose()?;
        changed(tx.execute(update, params![id, cover])?)?;
        if let Some(plan) = retire
            && stage(&plan)?
        {
            tx.execute("INSERT INTO deletion_batches(id) VALUES(?1)", [batch])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_project_item<T>(
        &mut self,
        kind: DeleteKind,
        id: Id,
        batch: &str,
        stage: impl FnOnce(&DeletionPlan) -> Result<T>,
    ) -> Result<T> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN ('running','cancel_requested'))",
                [],
                |row| row.get::<_, bool>(0),
            )?,
            "Wait for active rendering to finish before deleting project items"
        );
        let scope = Scope::read(&tx, kind, id)?;
        let plan = scope.plan(&tx)?;
        scope.delete(&tx)?;
        tx.execute("INSERT INTO deletion_batches(id) VALUES(?1)", [batch])?;
        let result = stage(&plan)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn deletion_committed(&self, batch: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM deletion_batches WHERE id=?1)",
            [batch],
            |row| row.get(0),
        )?)
    }

    pub fn forget_deletion(&self, batch: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM deletion_batches WHERE id=?1", [batch])?;
        Ok(())
    }
}

impl Scope {
    fn read(db: &Connection, kind: DeleteKind, id: Id) -> Result<Self> {
        let mut scope = Self::default();
        match kind {
            DeleteKind::Film => {
                scope.film =
                    Some(
                        db.query_row("SELECT id FROM series WHERE id=?1", [id], |row| row.get(0))?,
                    );
                scope.episodes = ids(db, "SELECT id FROM episodes WHERE series_id=?1", [id])?;
                scope.assets = ids(db, "SELECT id FROM assets WHERE series_id=?1", [id])?;
            }
            DeleteKind::Episode => {
                scope.episodes.push(db.query_row(
                    "SELECT id FROM episodes WHERE id=?1",
                    [id],
                    |row| row.get(0),
                )?);
            }
            DeleteKind::Clip => {
                scope.scene = Some(db.query_row(
                    "SELECT scene_id FROM shots WHERE id=?1",
                    [id],
                    |row| row.get(0),
                )?);
                scope.clips.push(id);
            }
            DeleteKind::Take => {
                scope.take =
                    Some(db.query_row("SELECT id FROM takes WHERE id=?1", [id], |row| row.get(0))?);
            }
            DeleteKind::Asset => {
                let used: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM scene_wardrobe WHERE character=?1 OR image=?1)",
                    [id],
                    |row| row.get(0),
                )?;
                ensure!(
                    !used,
                    "ถอดเรฟออกจากชุดประจำซีนก่อนลบ · Remove the reference from scene wardrobe first"
                );
                scope.assets.push(db.query_row(
                    "SELECT id FROM assets WHERE id=?1",
                    [id],
                    |row| row.get(0),
                )?);
            }
        }
        if !scope.episodes.is_empty() {
            scope.clips = ids(
                db,
                "SELECT sh.id FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                 WHERE sc.episode_id IN (SELECT value FROM json_each(?1))",
                [serde_json::to_string(&scope.episodes)?],
            )?;
        }
        Ok(scope)
    }

    fn plan(&self, db: &Connection) -> Result<DeletionPlan> {
        let clips = serde_json::to_string(&self.clips)?;
        let episodes = serde_json::to_string(&self.episodes)?;
        let assets = serde_json::to_string(&self.assets)?;
        let jobs = collect(
            db.prepare(
                "SELECT id,attempt FROM jobs WHERE shot_id IN (SELECT value FROM json_each(?1))
                 OR id=(SELECT job_id FROM takes WHERE id=?2)",
            )?
            .query_map(params![clips, self.take], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?,
        )?;
        let retained_episodes = ids(
            db,
            "SELECT id FROM episodes WHERE id NOT IN (SELECT value FROM json_each(?1))",
            [&episodes],
        )?;
        let mut files = BTreeSet::new();
        let mut shared_files = BTreeSet::new();
        let mut owners = db.prepare(
            "WITH paths(file,target) AS (
              SELECT path,id IN (SELECT value FROM json_each(?1)) FROM assets
              UNION ALL SELECT artifact,(id IS ?5 OR shot_id IN (SELECT value FROM json_each(?2))) FROM takes
              UNION ALL SELECT thumbnail,(id IS ?5 OR shot_id IN (SELECT value FROM json_each(?2))) FROM takes
              UNION ALL SELECT tail,(id IS ?5 OR shot_id IN (SELECT value FROM json_each(?2))) FROM takes
              UNION ALL SELECT cover,(id IS ?6 OR id IN (SELECT value FROM json_each(?3))) FROM episodes
              UNION ALL SELECT final_artifact,id IN (SELECT value FROM json_each(?3)) FROM episodes
              UNION ALL SELECT cover,id IS ?4 FROM series
             ) SELECT file,target FROM paths WHERE file IS NOT NULL AND file<>''",
        )?;
        let records = owners.query_map(
            params![
                assets,
                clips,
                episodes,
                self.film,
                self.take,
                self.episode_cover
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
        )?;
        for record in records {
            let (file, target) = record?;
            if target {
                files.insert(file);
            } else {
                shared_files.insert(file);
            }
        }
        let mut referenced_files = BTreeSet::new();
        let mut specs = db.prepare(
            "SELECT spec FROM shots WHERE id NOT IN (SELECT value FROM json_each(?1))
             UNION SELECT spec FROM jobs WHERE state IN ('queued','running','cancel_requested')
               AND shot_id NOT IN (SELECT value FROM json_each(?1))
               AND (?2 IS NULL OR (derived_from IS NOT ?2 AND repair_of IS NOT ?2))
             UNION SELECT original FROM live_wardrobe_variants
               WHERE shot_id NOT IN (SELECT value FROM json_each(?1))
                 AND (?2 IS NULL OR selected_take IS NOT ?2)
             UNION SELECT spec FROM studio_presets",
        )?;
        for spec in specs.query_map(params![clips, self.take], |row| {
            json_column::<RenderSpec>(row, 0)
        })? {
            let spec = spec?;
            referenced_files.extend(spec.media_files().cloned());
        }
        Ok(DeletionPlan {
            files,
            shared_files,
            referenced_files,
            episodes: self.episodes.clone(),
            retained_episodes,
            jobs,
        })
    }

    fn delete(&self, db: &Connection) -> Result<()> {
        if let Some(take) = self.take {
            return delete_take(db, take);
        }
        let clips = serde_json::to_string(&self.clips)?;
        let episodes = serde_json::to_string(&self.episodes)?;
        let assets = serde_json::to_string(&self.assets)?;
        let takes = serde_json::to_string(&ids(
            db,
            "SELECT id FROM takes WHERE shot_id IN (SELECT value FROM json_each(?1))",
            [&clips],
        )?)?;
        let series = match (self.film, self.episodes.first()) {
            (None, Some(episode)) => Some(db.query_row(
                "SELECT series_id FROM episodes WHERE id=?1",
                [episode],
                |row| row.get::<_, Id>(0),
            )?),
            _ => None,
        };
        if !self.clips.is_empty() {
            db.execute(
                "WITH deleted_takes AS MATERIALIZED (SELECT value FROM json_each(?2))
                 UPDATE shots AS sh SET
                   spec_revision=spec_revision+1,
                   continues_from=CASE WHEN sh.continues_from IN (SELECT value FROM json_each(?1))
                       THEN NULL ELSE sh.continues_from END,
                   selected_take=CASE WHEN sh.selected_take IN deleted_takes
                       THEN NULL ELSE sh.selected_take END
                 WHERE sh.id NOT IN (SELECT value FROM json_each(?1)) AND (
                     sh.continues_from IN (SELECT value FROM json_each(?1))
                     OR sh.selected_take IN deleted_takes
                     OR EXISTS(SELECT 1 FROM takes t WHERE t.shot_id=sh.id AND
                         (t.source_take IN deleted_takes OR t.derived_from IN deleted_takes)))",
                params![clips, takes],
            )?;
            db.execute(
                "UPDATE shots SET selected_take=NULL WHERE id IN (SELECT value FROM json_each(?1))",
                [&clips],
            )?;
            db.execute(
                "WITH deleted AS MATERIALIZED (SELECT value FROM json_each(?1))
                 UPDATE takes SET
                   source_take=CASE WHEN source_take IN deleted THEN NULL ELSE source_take END,
                   derived_from=CASE WHEN derived_from IN deleted THEN NULL ELSE derived_from END
                 WHERE source_take IN deleted OR derived_from IN deleted",
                [&takes],
            )?;
            db.execute(
                "WITH deleted AS MATERIALIZED (SELECT value FROM json_each(?1))
                 UPDATE jobs SET
                   source_take=CASE WHEN source_take IN deleted THEN NULL ELSE source_take END,
                   derived_from=CASE WHEN derived_from IN deleted THEN NULL ELSE derived_from END,
                   replaces_take=CASE WHEN replaces_take IN deleted THEN NULL ELSE replaces_take END,
                   repair_of=CASE WHEN repair_of IN deleted THEN NULL ELSE repair_of END,
                   hunt_root=CASE WHEN hunt_root IN deleted THEN NULL ELSE hunt_root END
                 WHERE source_take IN deleted OR derived_from IN deleted
                   OR replaces_take IN deleted OR repair_of IN deleted OR hunt_root IN deleted",
                [&takes],
            )?;
            for table in ["takes", "jobs"] {
                db.execute(
                    &format!(
                        "DELETE FROM {table} WHERE shot_id IN (SELECT value FROM json_each(?1))"
                    ),
                    [&clips],
                )?;
            }
            db.execute(
                "DELETE FROM shots WHERE id IN (SELECT value FROM json_each(?1))",
                [&clips],
            )?;
        }
        if !self.episodes.is_empty() {
            for table in ["studio_inbox", "studio_scenes", "scenes"] {
                db.execute(
                    &format!(
                        "DELETE FROM {table} WHERE episode_id IN (SELECT value FROM json_each(?1))"
                    ),
                    [&episodes],
                )?;
            }
            db.execute(
                "DELETE FROM episodes WHERE id IN (SELECT value FROM json_each(?1))",
                [&episodes],
            )?;
        }
        if !self.assets.is_empty() {
            db.execute(
                "DELETE FROM assets WHERE id IN (SELECT value FROM json_each(?1))",
                [&assets],
            )?;
        }
        if let Some(film) = self.film {
            db.execute("DELETE FROM series WHERE id=?1", [film])?;
        }
        if let Some(series) = series {
            db.execute(
                "WITH ordered AS MATERIALIZED (
                     SELECT id,row_number() OVER(ORDER BY number,id) as position
                     FROM episodes WHERE series_id=?1
                 ) UPDATE episodes SET number=(SELECT position FROM ordered WHERE ordered.id=episodes.id)
                 WHERE series_id=?1",
                [series],
            )?;
        }
        if let Some(scene) = self.scene {
            db.execute(
                "WITH ordered AS MATERIALIZED (
                     SELECT id,row_number() OVER(ORDER BY number,id) as position
                     FROM shots WHERE scene_id=?1
                 ) UPDATE shots SET number=(SELECT position FROM ordered WHERE ordered.id=shots.id)
                 WHERE scene_id=?1",
                [scene],
            )?;
        }
        Ok(())
    }
}

fn delete_take(db: &Connection, take: Id) -> Result<()> {
    let job = db.query_row("SELECT job_id FROM takes WHERE id=?1", [take], |row| {
        row.get::<_, Id>(0)
    })?;
    db.execute(
        "UPDATE shots SET selected_take=NULL WHERE selected_take=?1",
        [take],
    )?;
    // Keep completed dependent takes, marking their lineage invalid for render/export.
    db.execute(
        "UPDATE takes SET shot_revision=0,
           source_take=CASE WHEN source_take=?1 THEN NULL ELSE source_take END,
           derived_from=CASE WHEN derived_from=?1 THEN NULL ELSE derived_from END
         WHERE source_take=?1 OR derived_from=?1",
        [take],
    )?;
    db.execute(
        "UPDATE jobs SET
           state=CASE WHEN state='queued' AND (derived_from=?1 OR repair_of=?1)
               THEN 'cancelled' ELSE state END,
           error=CASE WHEN state='queued' AND (derived_from=?1 OR repair_of=?1)
               THEN 'The source take was deleted' ELSE error END,
           shot_revision=CASE WHEN derived_from=?1 OR repair_of=?1 THEN 0 ELSE shot_revision END,
           source_take=CASE WHEN source_take=?1 THEN NULL ELSE source_take END,
           derived_from=CASE WHEN derived_from=?1 THEN NULL ELSE derived_from END,
           replaces_take=CASE WHEN replaces_take=?1 THEN NULL ELSE replaces_take END,
           repair_of=CASE WHEN repair_of=?1 THEN NULL ELSE repair_of END,
           hunt_root=CASE WHEN hunt_root=?1 THEN NULL ELSE hunt_root END
         WHERE source_take=?1 OR derived_from=?1 OR replaces_take=?1 OR repair_of=?1 OR hunt_root=?1",
        [take],
    )?;
    db.execute("DELETE FROM takes WHERE id=?1", [take])?;
    db.execute("DELETE FROM jobs WHERE id=?1", [job])?;
    Ok(())
}

fn ids(db: &Connection, sql: &str, values: impl rusqlite::Params) -> Result<Vec<Id>> {
    collect(db.prepare(sql)?.query_map(values, |row| row.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(store: &mut Store, shot: Id, path: &str) -> Id {
        store.enqueue_shot(shot).unwrap();
        let claim = store
            .claim_ready("gpu", None, |_, _| Ok(()))
            .unwrap()
            .unwrap();
        assert_eq!(claim.job.shot_id, shot);
        store
            .finish(
                &claim.job,
                &Finished {
                    artifact: path.into(),
                    thumbnail: None,
                    tail: Some(format!("{path}.png")),
                    duration: 3.0,
                    elapsed_ms: 1,
                    peak_vram_mib: None,
                    qc: None,
                    resolved_spec: None,
                    audit: None,
                },
            )
            .unwrap()
    }

    #[test]
    fn removes_clip_and_take_rows_and_stales_dependent_clips() {
        let mut store = Store::open(":memory:").unwrap();
        let (_, episode) = store.create_workspace("A", "A1").unwrap();
        let scene = store.add_scene(episode, "Opening", "").unwrap();
        let source = store
            .add_shot(scene, "Start", &RenderSpec::default(), false)
            .unwrap();
        let source_take = take(&mut store, source, "source.mp4");
        let next = store
            .add_shot(scene, "Continue", &RenderSpec::default(), true)
            .unwrap();
        let next_take = take(&mut store, next, "next.mp4");
        let plan_seen = store
            .delete_project_item(DeleteKind::Clip, source, "a", |plan| {
                assert_eq!(
                    plan.files,
                    BTreeSet::from(["source.mp4".into(), "source.mp4.png".into()])
                );
                assert!(plan.shared_files.contains("next.mp4"));
                assert_eq!(plan.jobs.len(), 1);
                Ok(true)
            })
            .unwrap();
        assert!(plan_seen);
        assert!(store.take(source_take).is_err());
        assert!(store.take(next_take).unwrap().stale);
        let clips = store.shots(scene).unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].number, 1);
        assert_eq!(clips[0].continues_from, None);
        assert!(store.deletion_committed("a").unwrap());
    }

    #[test]
    fn deletes_one_take_and_its_job_while_preserving_the_clip_and_shared_files() {
        let mut store = Store::open(":memory:").unwrap();
        let (film, episode) = store.create_workspace("A", "A1").unwrap();
        let scene = store.add_scene(episode, "Opening", "").unwrap();
        let shot = store
            .add_shot(scene, "Start", &RenderSpec::default(), false)
            .unwrap();
        let keep = take(&mut store, shot, "keep.mp4");
        let delete = take(&mut store, shot, "delete.mp4");
        let target_job = store.take(delete).unwrap().job_id;
        store
            .add_asset(film, "Shared still", "keyframe", "delete.mp4.png")
            .unwrap();
        store.select_take(shot, delete).unwrap();
        let continuing_clip = store
            .add_shot(scene, "Continuation", &RenderSpec::default(), true)
            .unwrap();
        let continuing_take = take(&mut store, continuing_clip, "next.mp4");
        let pending = store.enqueue_derived(delete, Mode::RelayVsr, None).unwrap();

        store
            .delete_project_item(DeleteKind::Take, delete, "take", |plan| {
                assert_eq!(
                    plan.files,
                    BTreeSet::from(["delete.mp4".into(), "delete.mp4.png".into()])
                );
                assert!(plan.shared_files.contains("delete.mp4.png"));
                assert!(plan.shared_files.contains("keep.mp4"));
                assert_eq!(plan.jobs, vec![(target_job, 1)]);
                assert!(plan.episodes.is_empty());
                Ok(())
            })
            .unwrap();

        let clip = &store.shots(scene).unwrap()[0];
        assert_eq!(clip.id, shot);
        assert_eq!(clip.selected_take, None);
        assert_eq!(
            clip.takes.iter().map(|take| take.id).collect::<Vec<_>>(),
            [keep]
        );
        assert!(!clip.takes[0].stale);
        assert!(store.job(target_job).is_err());
        assert_eq!(store.job(pending).unwrap().state, "cancelled");
        assert!(store.retry(pending).is_err());
        assert!(store.take(continuing_take).unwrap().stale);
        assert_eq!(store.shots(scene).unwrap()[1].continues_from, Some(shot));
    }

    #[test]
    fn rejects_active_render_and_rolls_back_selected_take_on_failed_file_move() {
        let mut store = Store::open(":memory:").unwrap();
        let (_, episode) = store.create_workspace("A", "A1").unwrap();
        let scene = store.add_scene(episode, "Opening", "").unwrap();
        let shot = store
            .add_shot(scene, "Start", &RenderSpec::default(), false)
            .unwrap();
        let target = take(&mut store, shot, "start.mp4");
        let job = store.enqueue_shot(shot).unwrap();
        let claim = store
            .claim_ready("gpu", None, |_, _| Ok(()))
            .unwrap()
            .unwrap();
        assert_eq!(claim.job.id, job);
        assert!(
            store
                .delete_project_item::<()>(DeleteKind::Take, target, "busy", |_| panic!(
                    "staged while busy"
                ))
                .is_err()
        );
        store.cancel(job).unwrap();
        store.acknowledge_cancel(&claim.job).unwrap();
        assert!(
            store
                .delete_project_item::<()>(DeleteKind::Take, target, "take", |_| {
                    bail!("Simulated file move failure")
                })
                .is_err()
        );
        let clip = &store.shots(scene).unwrap()[0];
        assert_eq!(clip.selected_take, Some(target));
        assert_eq!(clip.takes[0].id, target);
        assert!(!store.deletion_committed("take").unwrap());
    }

    #[test]
    fn rejects_busy_queue_and_rolls_back_if_file_staging_fails() {
        let mut store = Store::open(":memory:").unwrap();
        let (film, episode) = store.create_workspace("A", "A1").unwrap();
        let scene = store.add_scene(episode, "Opening", "").unwrap();
        let shot = store
            .add_shot(scene, "Start", &RenderSpec::default(), false)
            .unwrap();
        let next = store.add_episode(film, "A2").unwrap();
        let job = store.enqueue_shot(shot).unwrap();
        store
            .claim_ready("gpu", None, |_, _| Ok(()))
            .unwrap()
            .unwrap();
        assert!(
            store
                .delete_project_item(DeleteKind::Episode, episode, "a", |_| Ok(()))
                .is_err()
        );
        store.cancel(job).unwrap();
        let job = store.job(job).unwrap();
        store.acknowledge_cancel(&job).unwrap();
        assert!(
            store
                .delete_project_item::<()>(DeleteKind::Episode, episode, "a", |_| {
                    bail!("Simulated file move failure")
                })
                .is_err()
        );
        assert!(!store.deletion_committed("a").unwrap());
        assert_eq!(store.scenes(episode).unwrap().len(), 1);
        assert!(store.job(job.id).is_ok());
        store
            .delete_project_item(DeleteKind::Episode, episode, "b", |_| Ok(()))
            .unwrap();
        let episodes = store.board(None).unwrap().episodes;
        assert_eq!((episodes[0].id, episodes[0].number), (next, 1));
    }

    #[test]
    fn includes_film_owned_assets_and_covers_and_protects_shared_paths() {
        let mut store = Store::open(":memory:").unwrap();
        let (film, episode) = store.create_workspace("A", "A1").unwrap();
        let other = store.create_series("B", "").unwrap();
        let own = store
            .add_asset(film, "Face", "character", "face.png")
            .unwrap();
        let shared = store
            .add_asset(other, "Face", "character", "face.png")
            .unwrap();
        store
            .set_cover(CoverKind::Film, film, Some("film.png"))
            .unwrap();
        store
            .set_cover(CoverKind::Episode, episode, Some("episode.png"))
            .unwrap();
        store
            .delete_project_item(DeleteKind::Asset, own, "a", |plan| {
                assert!(plan.files.contains("face.png"));
                assert!(plan.shared_files.contains("face.png"));
                Ok(())
            })
            .unwrap();
        store
            .add_asset(film, "Elsewhere", "location", "station.jpg")
            .unwrap();
        store
            .delete_project_item(DeleteKind::Film, film, "b", |plan| {
                assert_eq!(
                    plan.files,
                    BTreeSet::from([
                        "film.png".into(),
                        "episode.png".into(),
                        "station.jpg".into()
                    ])
                );
                Ok(())
            })
            .unwrap();
        assert_eq!(store.board(None).unwrap().projects[0].id, other);
        assert_eq!(store.asset(shared).unwrap().path, "face.png");
    }
}
