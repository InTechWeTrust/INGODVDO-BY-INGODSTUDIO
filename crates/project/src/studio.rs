// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

pub struct ImportedTake<'a> {
    pub artifact: &'a str,
    pub preview: &'a str,
    pub tail: Option<&'a str>,
    pub duration: f64,
}

impl Store {
    pub fn studio_target(&mut self, episode: Option<Id>) -> Result<(Id, Id)> {
        if let Some(episode) = episode {
            return Ok((self.episode_series(episode)?, episode));
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(existing) = tx.query_row(
            "SELECT ep.series_id,ep.id FROM studio_inbox i JOIN episodes ep ON ep.id=i.episode_id WHERE i.id=1",
            [], |row|Ok((row.get(0)?,row.get(1)?)),
        ).optional()? {
            return Ok(existing);
        }
        tx.execute(
            "INSERT INTO series(title,description) VALUES('สตูดิโอ','งานเรนเดอร์อิสระจากหน้าสตูดิโอ')",
            [],
        )?;
        let series = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO episodes(series_id,title,number) VALUES(?1,'งานเรนเดอร์',1)",
            [series],
        )?;
        let episode = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO studio_inbox(id,episode_id) VALUES(1,?1)",
            [episode],
        )?;
        tx.commit()?;
        Ok((series, episode))
    }

    pub fn enqueue_studio(&mut self, episode: Id, title: &str, spec: &RenderSpec) -> Result<Id> {
        self.enqueue_studio_takes(episode, title, std::slice::from_ref(spec))?
            .into_iter()
            .next()
            .context("Missing Studio job")
    }

    /// One clip with separately cancellable takes. The existing selection and review
    /// policy chooses the first successful take, never replacing it with a later one.
    pub fn enqueue_studio_takes(
        &mut self,
        episode: Id,
        title: &str,
        specs: &[RenderSpec],
    ) -> Result<Vec<Id>> {
        ensure!((1..=8).contains(&specs.len()), "Choose 1–8 candidates");
        let encoded = specs
            .iter()
            .map(serde_json::to_string)
            .collect::<serde_json::Result<Vec<_>>>()?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let shot = studio_shot(&tx, episode, title, &encoded[0])?;
        let mut jobs = Vec::with_capacity(encoded.len());
        for spec in encoded {
            tx.execute(
                "INSERT INTO jobs(shot_id,spec,priority,shot_revision) VALUES(?1,?2,1,1)",
                params![shot, spec],
            )?;
            jobs.push(tx.last_insert_rowid());
        }
        tx.commit()?;
        Ok(jobs)
    }

    pub fn import_studio_take(
        &mut self,
        episode: Id,
        title: &str,
        spec: &RenderSpec,
        media: ImportedTake<'_>,
    ) -> Result<Id> {
        let ImportedTake {
            artifact,
            preview,
            tail,
            duration,
        } = media;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let encoded = serde_json::to_string(spec)?;
        let shot = studio_shot(&tx, episode, title, &encoded)?;
        tx.execute(
            "INSERT INTO jobs(shot_id,spec,shot_revision,state,stage)
             VALUES(?1,?2,1,'succeeded','imported')",
            params![shot, encoded],
        )?;
        let job = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO takes(shot_id,job_id,attempt,artifact,thumbnail,tail,duration,spec,shot_revision,notes)
             VALUES(?1,?2,0,?3,?4,?5,?6,?7,1,'นำเข้าผลงานที่เรนเดอร์ไว้แล้ว')",
            params![shot, job, artifact, preview, tail, duration, encoded],
        )?;
        let take = tx.last_insert_rowid();
        tx.execute(
            "UPDATE shots SET selected_take=?2 WHERE id=?1",
            params![shot, take],
        )?;
        tx.commit()?;
        Ok(job)
    }

    pub fn studio_recent(&self, episode: Option<Id>) -> Result<Vec<StudioJob>> {
        let episode = match episode {
            Some(id) => Some(id),
            None => self
                .db
                .query_row(
                    "SELECT episode_id FROM studio_inbox WHERE id=1",
                    [],
                    |row| row.get(0),
                )
                .optional()?,
        };
        let Some(episode) = episode else {
            return Ok(Vec::new());
        };
        self.recent_jobs(episode)?
            .into_iter()
            .map(|job| {
                let take = job.take_id.map(|id| self.take(id)).transpose()?;
                Ok(StudioJob { job, take })
            })
            .collect()
    }

    pub fn studio_presets(&self) -> Result<Vec<StudioPreset>> {
        let mut query = self
            .db
            .prepare("SELECT name,spec FROM studio_presets ORDER BY name COLLATE NOCASE")?;
        let rows = query.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (name, encoded) = row?;
            Ok(StudioPreset {
                name,
                spec: serde_json::from_str(&encoded)?,
            })
        })
        .collect()
    }

    pub fn save_studio_preset(&self, name: &str, spec: &RenderSpec) -> Result<()> {
        self.db.execute(
            "INSERT INTO studio_presets(name,spec) VALUES(?1,?2)
             ON CONFLICT(name) DO UPDATE SET spec=excluded.spec",
            params![title_text(name)?, serde_json::to_string(spec)?],
        )?;
        Ok(())
    }

    pub fn delete_studio_preset(&self, name: &str) -> Result<()> {
        changed(
            self.db
                .execute("DELETE FROM studio_presets WHERE name=?1", [name])?,
        )
    }

    pub fn asset(&self, id: Id) -> Result<Asset> {
        Ok(self.db.query_row(
            "SELECT id,series_id,title,kind,version,path,description FROM assets WHERE id=?1",
            [id],
            asset_row,
        )?)
    }
}

pub(super) fn studio_shot(
    tx: &rusqlite::Transaction<'_>,
    episode: Id,
    title: &str,
    spec: &str,
) -> Result<Id> {
    let scene: Id = if let Some(scene) = tx
        .query_row(
            "SELECT scene_id FROM studio_scenes WHERE episode_id=?1",
            [episode],
            |row| row.get(0),
        )
        .optional()?
    {
        scene
    } else {
        tx.execute(
            "INSERT INTO scenes(episode_id,number,title,description)
             SELECT ?1,COALESCE(MAX(number),0)+1,'สตูดิโอ','งานจากหน้าเรนเดอร์' FROM scenes WHERE episode_id=?1",
            [episode],
        )?;
        let scene = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO studio_scenes(episode_id,scene_id) VALUES(?1,?2)",
            params![episode, scene],
        )?;
        scene
    };
    tx.execute(
        "INSERT INTO shots(scene_id,number,title,spec)
         SELECT ?1,COALESCE(MAX(number),0)+1,?2,?3 FROM shots WHERE scene_id=?1",
        params![scene, title_text(title)?, spec],
    )?;
    Ok(tx.last_insert_rowid())
}

#[cfg(test)]
#[path = "casting_tests.rs"]
mod casting_tests;
