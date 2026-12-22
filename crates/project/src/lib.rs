// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::*;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use std::{path::Path, time::Duration};

mod continuity;
mod deletion;
mod film;
#[cfg(test)]
mod film_tests;
mod jobs;
mod places;
pub use places::{FileKind, Level, ShotPlace, StoredFile, StudioPlace, replace_paths};
mod story;
pub use story::StoryRow;
mod studio;
pub use studio::ImportedTake;
mod voice;
#[cfg(test)]
mod voice_tests;
mod wardrobe;
#[cfg(test)]
mod wardrobe_tests;

pub use deletion::{DeleteKind, DeletionPlan};

// Keep episode statistics and approved export aligned with RenderSpec::still_output.
const VIDEO_SHOT: &str = "COALESCE(json_extract(sh.spec,'$.mode'),'text_video') NOT IN ('still','edit_still')
    AND NOT (COALESCE(json_extract(sh.spec,'$.output_still'),0)=1
             AND COALESCE(json_extract(sh.spec,'$.mode') IN ('inpaint','face_fix','relay_vsr','seed_vr2'),0))";

pub struct Store {
    db: Connection,
}

#[derive(Clone, Debug)]
pub struct Finished {
    pub artifact: String,
    pub thumbnail: Option<String>,
    pub tail: Option<String>,
    pub duration: f64,
    pub elapsed_ms: i64,
    pub peak_vram_mib: Option<i64>,
    pub qc: Option<(Review, String)>,
    pub resolved_spec: Option<RenderSpec>,
    /// Smart Audit's part scores; stored with the take and used to pick the best take of a hunt.
    pub audit: Option<AuditReport>,
}

#[derive(Clone, Debug)]
pub struct Claim {
    pub job: Job,
    pub source_frame: Option<String>,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        ensure!(
            version <= 17,
            "Project requires a newer version of INGODVDO"
        );
        if version == 0 {
            tx.execute_batch(include_str!("schema.sql"))?;
        }
        if version < 2 {
            tx.execute_batch(
                "ALTER TABLE jobs ADD COLUMN started_ms INTEGER; PRAGMA user_version=2;",
            )?;
        }
        if version < 3 {
            tx.execute_batch(
                "ALTER TABLE series ADD COLUMN aspect TEXT NOT NULL DEFAULT 'wide'
                CHECK(aspect IN ('wide','vertical','scope')); PRAGMA user_version=3;",
            )?;
        }
        if version < 4 {
            tx.execute_batch("ALTER TABLE jobs ADD COLUMN stage TEXT; PRAGMA user_version=4;")?;
        }
        if version < 5 {
            tx.execute_batch(
                "CREATE TABLE studio_inbox (id INTEGER PRIMARY KEY CHECK(id=1), episode_id INTEGER NOT NULL REFERENCES episodes(id));
                 CREATE TABLE studio_scenes (episode_id INTEGER PRIMARY KEY REFERENCES episodes(id), scene_id INTEGER NOT NULL REFERENCES scenes(id));
                 PRAGMA user_version=5;",
            )?;
        }
        if version < 6 {
            tx.execute_batch(
                "CREATE TABLE studio_presets (name TEXT PRIMARY KEY COLLATE NOCASE, spec TEXT NOT NULL);
                 PRAGMA user_version=6;",
            )?;
        }
        if version < 7 {
            tx.execute_batch(
                "ALTER TABLE series RENAME COLUMN aspect TO aspect_before_square;
                 ALTER TABLE series ADD COLUMN aspect TEXT NOT NULL DEFAULT 'wide'
                   CHECK(aspect IN ('wide','vertical','square','scope'));
                 UPDATE series SET aspect=aspect_before_square;
                 ALTER TABLE series DROP COLUMN aspect_before_square;
                 PRAGMA user_version=7;",
            )?;
        }
        if version < 8 {
            tx.execute_batch(
                "ALTER TABLE series ADD COLUMN cover TEXT;
                 ALTER TABLE episodes ADD COLUMN cover TEXT;
                 PRAGMA user_version=8;",
            )?;
        }
        if version < 9 {
            tx.execute_batch(
                "CREATE TABLE deletion_batches (id TEXT PRIMARY KEY);
                 PRAGMA user_version=9;",
            )?;
        }
        if version < 10 {
            tx.execute_batch(
                "ALTER TABLE series ADD COLUMN theme TEXT NOT NULL DEFAULT '';
                 ALTER TABLE series ADD COLUMN resolution TEXT NOT NULL DEFAULT 'p720'
                   CHECK(resolution IN ('p480','p720','p1080'));
                 ALTER TABLE episodes ADD COLUMN description TEXT NOT NULL DEFAULT '';
                 ALTER TABLE assets ADD COLUMN description TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version=10;",
            )?;
        }
        if version < 11 {
            voice::migrate(&tx)?;
        }
        // A pre-release v12 installation may predate the separate cast templates.
        let ready = tx.query_row(
            "SELECT count(*)=2 FROM sqlite_master
             WHERE (type='table' AND name='wardrobe_variants')
                OR (type='view' AND name='live_wardrobe_variants' AND sql LIKE '%j.derived_from IS NULL%')",
            [],
            |r| r.get::<_, bool>(0),
        )?;
        if version < 12 || !ready {
            wardrobe::migrate(&tx)?;
        }
        if version < 13 {
            continuity::migrate(&tx)?;
        }
        if version < 15 {
            // A short-lived join that carried the previous clip's last frames into the render was
            // retired for Tela's own joins (hard cut, continue from the last frame); drop its column.
            let has_carry: bool = tx.query_row(
                "SELECT count(*)>0 FROM pragma_table_info('shots') WHERE name='carry'",
                [],
                |r| r.get(0),
            )?;
            if has_carry {
                tx.execute_batch("ALTER TABLE shots DROP COLUMN carry;")?;
            }
            tx.execute_batch("PRAGMA user_version=15;")?;
        }
        if version < 16 {
            places::migrate(&tx)?;
        }
        if version < 17 {
            film::migrate_look(&tx)?;
        }
        tx.commit()?;
        Ok(Self { db })
    }

    pub fn settings(&self) -> Result<Settings> {
        let row: Option<String> = self
            .db
            .query_row("SELECT value FROM settings WHERE id=1", [], |r| r.get(0))
            .optional()?;
        Ok(row
            .map(|value| serde_json::from_str(&value))
            .transpose()?
            .unwrap_or_default())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.db.execute(
            "INSERT INTO settings (id,value) VALUES (1,?1)
             ON CONFLICT(id) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    pub fn create_series(&self, title: &str, description: &str) -> Result<Id> {
        self.db.execute(
            "INSERT INTO series (title,description) VALUES (?1,?2)",
            params![title_text(title)?, description.trim()],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn create_workspace(&mut self, title: &str, episode: &str) -> Result<(Id, Id)> {
        let title = title_text(title)?;
        let episode = title_text(episode)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO series(title,description) VALUES(?1,'')",
            [title],
        )?;
        let series = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO episodes(series_id,title,number) VALUES(?1,?2,1)",
            params![series, episode],
        )?;
        let episode = tx.last_insert_rowid();
        tx.commit()?;
        Ok((series, episode))
    }

    pub fn set_aspect(&self, series: Id, aspect: Aspect) -> Result<()> {
        changed(self.db.execute(
            "UPDATE series SET aspect=?2 WHERE id=?1",
            params![series, aspect.as_str()],
        )?)
    }

    pub fn set_cover(&self, kind: CoverKind, id: Id, cover: Option<&str>) -> Result<()> {
        let update = match kind {
            CoverKind::Film => "UPDATE series SET cover=?2 WHERE id=?1",
            CoverKind::Episode => "UPDATE episodes SET cover=?2 WHERE id=?1",
        };
        changed(self.db.execute(update, params![id, cover])?)
    }

    pub fn episode_series(&self, episode: Id) -> Result<Id> {
        Ok(self.db.query_row(
            "SELECT series_id FROM episodes WHERE id=?1",
            [episode],
            |r| r.get(0),
        )?)
    }

    pub fn shot_episode(&self, shot: Id) -> Result<Id> {
        Ok(self.db.query_row(
            "SELECT sc.episode_id FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id WHERE sh.id=?1",
            [shot],
            |row| row.get(0),
        )?)
    }

    pub fn scene_series(&self, scene: Id) -> Result<Id> {
        Ok(self.db.query_row(
            "SELECT ep.series_id FROM scenes sc JOIN episodes ep ON ep.id=sc.episode_id
            WHERE sc.id=?1",
            [scene],
            |r| r.get(0),
        )?)
    }

    pub fn series_aspect(&self, series: Id) -> Result<Aspect> {
        Ok(self
            .db
            .query_row("SELECT aspect FROM series WHERE id=?1", [series], |r| {
                Ok(aspect_value(&r.get::<_, String>(0)?))
            })?)
    }

    pub fn add_episode(&self, series_id: Id, title: &str) -> Result<Id> {
        self.db.execute(
            "INSERT INTO episodes (series_id,title,number)
             SELECT ?1,?2,COALESCE(MAX(number),0)+1 FROM episodes WHERE series_id=?1",
            params![series_id, title_text(title)?],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn move_episode(&self, episode: Id, toward_start: bool) -> Result<()> {
        self.db.execute(
            "WITH position AS MATERIALIZED (SELECT id,series_id,number FROM episodes WHERE id=?1),
                  neighbor AS MATERIALIZED
                    (SELECT ep.id,ep.number FROM episodes ep JOIN position p ON p.series_id=ep.series_id
                      WHERE ep.number=p.number+?2)
             UPDATE episodes AS ep SET number=CASE ep.id WHEN ?1 THEN (SELECT number FROM neighbor)
                    ELSE (SELECT number FROM position) END
             WHERE EXISTS(SELECT 1 FROM neighbor) AND (ep.id=?1 OR ep.id=(SELECT id FROM neighbor))",
            params![episode, if toward_start { -1 } else { 1 }],
        )?;
        Ok(())
    }

    pub fn track_media(&self, series: Id, path: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM assets WHERE series_id=?1 AND path=?2)
                OR EXISTS(SELECT 1 FROM takes t JOIN shots sh ON sh.id=t.shot_id JOIN scenes sc ON sc.id=sh.scene_id
                           JOIN episodes ep ON ep.id=sc.episode_id
                           WHERE ep.series_id=?1 AND ?2 IN (t.artifact,t.thumbnail,t.tail))",
            params![series,path], |r|r.get(0),
        )?)
    }

    pub fn import_episode(
        &mut self,
        series_id: Id,
        title: &str,
        description: &str,
        scenes: &[SceneImport],
    ) -> Result<Id> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (aspect, resolution) = film::film_format(&tx, series_id)?;
        let (width, height) = resolution.render_size(aspect);
        let title = title_text(title)?;
        let description = bounded_text(description, 4000, "Episode synopsis")?;
        // An empty episode of the same name (added just before the plan) is filled, not doubled.
        let empty: Option<Id> = tx
            .query_row(
                "SELECT id FROM episodes e WHERE series_id=?1 AND title=?2
                   AND NOT EXISTS(SELECT 1 FROM scenes s WHERE s.episode_id=e.id)
                 ORDER BY number LIMIT 1",
                params![series_id, title],
                |r| r.get(0),
            )
            .optional()?;
        let episode = match empty {
            Some(episode) => {
                tx.execute("UPDATE episodes SET description=?2 WHERE id=?1", params![episode, description])?;
                episode
            }
            None => {
                tx.execute(
                    "INSERT INTO episodes (series_id,title,description,number)
                     SELECT ?1,?2,?3,COALESCE(MAX(number),0)+1 FROM episodes WHERE series_id=?1",
                    params![series_id, title, description],
                )?;
                tx.last_insert_rowid()
            }
        };
        // A clip continues from the clip before it in the episode, across scenes too, unless it is
        // a hard cut. The first clip, and a clip after a still, start fresh.
        let mut previous = None;
        for (index, scene) in scenes.iter().enumerate() {
            tx.execute(
                "INSERT INTO scenes (episode_id,number,title) VALUES (?1,?2,?3)",
                params![episode, index as i64 + 1, title_text(&scene.title)?],
            )?;
            let scene_id = tx.last_insert_rowid();
            for (index, shot) in scene.shots.iter().enumerate() {
                let spec = RenderSpec {
                    width,
                    height,
                    ..shot.spec.clone()
                };
                tx.execute(
                    "INSERT INTO shots (scene_id,number,title,spec,continues_from) VALUES (?1,?2,?3,?4,?5)",
                    params![scene_id, index as i64 + 1, title_text(&shot.title)?,
                        serde_json::to_string(&spec)?, previous.filter(|_| shot.continues)],
                )?;
                previous = (!spec.still_output()).then(|| tx.last_insert_rowid());
            }
        }
        tx.commit()?;
        Ok(episode)
    }

    pub fn add_scene(&self, episode_id: Id, title: &str, description: &str) -> Result<Id> {
        self.db.execute(
            "INSERT INTO scenes (episode_id,number,title,description)
             SELECT ?1,COALESCE(MAX(number),0)+1,?2,?3 FROM scenes WHERE episode_id=?1",
            params![episode_id, title_text(title)?, description.trim()],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn rename_scene(&self, scene: Id, title: &str, description: &str) -> Result<()> {
        changed(self.db.execute(
            "UPDATE scenes SET title=?2, description=?3 WHERE id=?1",
            params![scene, title_text(title)?, description.trim()],
        )?)
    }

    pub fn scene_visibility(&self, scene: Id, hidden: bool, skipped: bool) -> Result<()> {
        changed(self.db.execute(
            "UPDATE scenes SET hidden=?2, skipped=?3 WHERE id=?1",
            params![scene, hidden, skipped],
        )?)
    }

    pub fn episode_automation(&self, episode: Id, auto_qc: bool, repair: bool) -> Result<()> {
        ensure!(!repair || auto_qc, "Automatic hunting requires Smart Audit");
        changed(self.db.execute(
            "UPDATE episodes SET auto_qc=?2, automatic_repair=?3 WHERE id=?1",
            params![episode, auto_qc, repair],
        )?)
    }

    /// Most renders (seeds, the first included) and prompt versions (takes) a hunt may use.
    pub fn episode_hunt(&self, episode: Id, seeds: u8, takes: u8) -> Result<()> {
        validate_hunt(seeds, takes).map_err(anyhow::Error::msg)?;
        changed(self.db.execute(
            "UPDATE episodes SET hunt_seeds=?2, hunt_takes=?3 WHERE id=?1",
            params![episode, seeds, takes],
        )?)
    }

    pub fn move_scene(&mut self, scene: Id, toward_start: bool) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (episode, number): (Id, i64) = tx.query_row(
            "SELECT episode_id,number FROM scenes WHERE id=?1",
            [scene],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let neighbor = if toward_start { number - 1 } else { number + 1 };
        let neighbor_id: Option<Id> = tx
            .query_row(
                "SELECT id FROM scenes WHERE episode_id=?1 AND number=?2",
                params![episode, neighbor],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(neighbor_id) = neighbor_id {
            tx.execute(
                "UPDATE scenes SET number=CASE id WHEN ?1 THEN ?3 ELSE ?4 END WHERE id IN (?1,?2)",
                params![scene, neighbor_id, neighbor, number],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Move a clip to place `index` (0 = first) of `scene`, in the same episode. Clips that
    /// continue keep continuing, now from the clip that comes before them after the move.
    pub fn move_shot(&mut self, shot: Id, scene: Id, index: usize) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (from, episode): (Id, Id) = tx.query_row(
            "SELECT sh.scene_id,sc.episode_id FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id WHERE sh.id=?1",
            [shot],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let target: Id = tx.query_row("SELECT episode_id FROM scenes WHERE id=?1", [scene], |r| r.get(0))?;
        ensure!(target == episode, "A clip can only move inside its own episode");
        let order = |scene: Id| -> Result<Vec<Id>> {
            let mut query = tx.prepare("SELECT id FROM shots WHERE scene_id=?1 AND id<>?2 ORDER BY number,id")?;
            collect(query.query_map(params![scene, shot], |r| r.get(0))?)
        };
        let mut clips = order(scene)?;
        clips.insert(index.min(clips.len()), shot);
        for (number, id) in clips.iter().enumerate() {
            tx.execute(
                "UPDATE shots SET scene_id=?2,number=?3 WHERE id=?1",
                params![id, scene, number as i64 + 1],
            )?;
        }
        if from != scene {
            for (number, id) in order(from)?.iter().enumerate() {
                tx.execute("UPDATE shots SET number=?2 WHERE id=?1", params![id, number as i64 + 1])?;
            }
        }
        tx.commit()?;
        // Continuing clips now follow whichever clip is before them.
        let continuing: Vec<(Id, Id)> = {
            let mut query = self.db.prepare(
                "SELECT sh.id,sh.scene_id FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                 WHERE sc.episode_id=?1 AND sh.continues_from IS NOT NULL",
            )?;
            collect(query.query_map([episode], |r| Ok((r.get(0)?, r.get(1)?)))?)?
        };
        for (id, scene) in continuing {
            let previous = self.clip_before(scene, Some(id))?;
            self.db.execute("UPDATE shots SET continues_from=?2 WHERE id=?1", params![id, previous])?;
        }
        Ok(())
    }

    pub fn add_shot(
        &self,
        scene: Id,
        title: &str,
        spec: &RenderSpec,
        continue_previous: bool,
    ) -> Result<Id> {
        // The clip before the new one: the last clip of this scene, or of the scene before it.
        let previous = if continue_previous && !spec.still_output() {
            self.clip_before(scene, None)?
        } else {
            None
        };
        self.db.execute(
            "INSERT INTO shots (scene_id,number,title,spec,continues_from)
             SELECT ?1,COALESCE(MAX(number),0)+1,?2,?3,?4 FROM shots WHERE scene_id=?1",
            params![scene, title_text(title)?, serde_json::to_string(spec)?, previous],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// The video clip a clip continues from: the one just before it in the episode (`shot`), or
    /// before a new clip at the end of `scene` (`shot` = None). Skipped scenes are passed over.
    /// None when that clip is a still or there is none (the first clip of the episode).
    fn clip_before(&self, scene: Id, shot: Option<Id>) -> Result<Option<Id>> {
        let (episode, scene_number): (Id, i64) = self.db.query_row(
            "SELECT episode_id,number FROM scenes WHERE id=?1",
            [scene],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let shot_number: i64 = match shot {
            Some(shot) => self.db.query_row("SELECT number FROM shots WHERE id=?1", [shot], |r| r.get(0))?,
            None => i64::MAX,
        };
        let found: Option<(Id, String)> = self
            .db
            .query_row(
                "SELECT sh.id,json_extract(sh.spec,'$.mode') FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                 WHERE sc.episode_id=?1 AND NOT sc.skipped
                   AND (sc.number<?2 OR (sc.number=?2 AND sh.number<?3))
                 ORDER BY sc.number DESC,sh.number DESC,sh.id DESC LIMIT 1",
                params![episode, scene_number, shot_number],
                |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())),
            )
            .optional()?;
        Ok(found.filter(|(_, mode)| !matches!(mode.as_str(), "still" | "edit_still")).map(|(id, _)| id))
    }

    /// How a clip joins the one before it: "hard_cut" (starts fresh) or "last_frame" (opens on the
    /// previous clip's last frame). Takes already rendered keep their picture; the next render
    /// follows the new setting.
    pub fn set_join(&self, shot: Id, join: &str) -> Result<()> {
        match join {
            "hard_cut" => self.set_hard_cut(shot, true),
            "last_frame" => self.set_hard_cut(shot, false),
            _ => anyhow::bail!("Choose hard_cut or last_frame"),
        }
    }

    pub fn set_hard_cut(&self, shot: Id, hard_cut: bool) -> Result<()> {
        let (scene, still): (Id, bool) = self.db.query_row(
            "SELECT scene_id,json_extract(spec,'$.mode') IN ('still','edit_still') FROM shots WHERE id=?1",
            [shot],
            |r| Ok((r.get(0)?, r.get::<_, Option<bool>>(1)?.unwrap_or(false))),
        )?;
        let previous = if hard_cut || still { None } else { self.clip_before(scene, Some(shot))? };
        ensure!(
            hard_cut || previous.is_some(),
            "This is the first video clip of the episode; it always starts fresh"
        );
        changed(self.db.execute("UPDATE shots SET continues_from=?2 WHERE id=?1", params![shot, previous])?)
    }

    pub fn rename_shot(&self, shot: Id, title: &str) -> Result<()> {
        self.rename_shot_at(shot, title, None)
    }

    pub fn save_shot(&self, shot: Id, spec: &RenderSpec) -> Result<()> {
        self.save_shot_at(shot, spec, None)
    }

    pub fn select_take(&self, shot: Id, take: Id) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        changed(tx.execute(
            "UPDATE shots SET selected_take=?2 WHERE id=?1
             AND EXISTS(SELECT 1 FROM takes WHERE id=?2 AND shot_id=?1)",
            params![shot, take],
        )?)?;
        wardrobe::check_selection(&tx, shot, take)?;
        tx.commit()?;
        Ok(())
    }

    pub fn shot_identity(&self, shot: Id) -> Result<(Id, bool)> {
        Ok(self.db.query_row(
            "SELECT ep.series_id,sh.continues_from IS NOT NULL FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
             JOIN episodes ep ON ep.id=sc.episode_id WHERE sh.id=?1",[shot],|row|Ok((row.get(0)?,row.get(1)?)),
        )?)
    }

    /// A clip's saved render spec.
    pub fn shot_spec(&self, shot: Id) -> Result<RenderSpec> {
        let text: String =
            self.db
                .query_row("SELECT spec FROM shots WHERE id=?1", [shot], |row| row.get(0))?;
        Ok(serde_json::from_str(&text)?)
    }

    /// Every clip of an episode, in order.
    pub fn episode_shot_ids(&self, episode: Id) -> Result<Vec<Id>> {
        let mut statement = self.db.prepare(
            "SELECT sh.id FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
             WHERE sc.episode_id=?1 ORDER BY sc.number,sh.number",
        )?;
        let ids = statement
            .query_map([episode], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<Id>>>()?;
        Ok(ids)
    }

    pub fn automation_for_shot(&self, shot: Id) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT ep.auto_qc FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
             JOIN episodes ep ON ep.id=sc.episode_id WHERE sh.id=?1",
            [shot],
            |r| r.get(0),
        )?)
    }

    pub fn review_take(&self, take: Id, review: Review, notes: &str) -> Result<()> {
        changed(self.db.execute(
            "UPDATE takes SET review=?2,notes=?3 WHERE id=?1",
            params![take, review.as_str(), notes.trim()],
        )?)
    }

    pub fn add_asset(&self, series: Id, title: &str, kind: &str, path: &str) -> Result<Id> {
        self.add_asset_with_description(series, title, kind, path, "")
    }

    pub fn add_asset_with_description(
        &self,
        series: Id,
        title: &str,
        kind: &str,
        path: &str,
        description: &str,
    ) -> Result<Id> {
        ensure!(
            matches!(
                kind,
                "character" | "location" | "prop" | "keyframe" | "media"
            ),
            "Unknown asset kind"
        );
        self.db.execute(
            "INSERT INTO assets (series_id,title,kind,version,path,description)
             SELECT ?1,?2,?3,COALESCE(MAX(version),0)+1,?4,?5
             FROM assets WHERE series_id=?1 AND title=?2 AND kind=?3",
            params![
                series,
                title_text(title)?,
                kind,
                path,
                bounded_text(description, 4000, "Reference description")?
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn update_asset(
        &self,
        series: Id,
        asset: Id,
        title: &str,
        description: &str,
    ) -> Result<()> {
        changed(self.db.execute(
            "UPDATE assets SET title=?3, description=?4, version=
                CASE WHEN title=?3 THEN version ELSE (
                  SELECT COALESCE(MAX(sibling.version),0)+1 FROM assets sibling
                  WHERE sibling.series_id=?1 AND sibling.title=?3 AND sibling.kind=assets.kind
                ) END
             WHERE series_id=?1 AND id=?2",
            params![
                series,
                asset,
                title_text(title)?,
                bounded_text(description, 4000, "Reference description")?
            ],
        )?)
    }

    /// Make this version the one renders use: it becomes the newest version of its title.
    pub fn promote_asset(&self, series: Id, asset: Id) -> Result<()> {
        changed(self.db.execute(
            "UPDATE assets SET version=(
                SELECT COALESCE(MAX(s.version),0)+1 FROM assets s
                WHERE s.series_id=?1 AND s.title=assets.title AND s.kind=assets.kind)
             WHERE series_id=?1 AND id=?2",
            params![series, asset],
        )?)
    }

    pub fn assets(&self, series: Id) -> Result<Vec<Asset>> {
        let mut statement = self.db.prepare(
            "SELECT id,series_id,title,kind,version,path,description FROM assets
             WHERE series_id=?1 ORDER BY title,kind,version DESC",
        )?;
        collect(statement.query_map([series], asset_row)?)
    }

    pub fn board(&self, episode: Option<Id>) -> Result<Board> {
        Ok(Board {
            projects: self.films()?,
            episodes: self.list_episodes(None)?,
            studio_episode: self
                .db
                .query_row("SELECT episode_id FROM studio_inbox WHERE id=1", [], |r| {
                    r.get(0)
                })
                .optional()?,
            scenes: episode
                .map(|id| self.scenes(id))
                .transpose()?
                .unwrap_or_default(),
            jobs: self.jobs()?,
            reports: self.reports()?,
        })
    }

    pub fn scenes(&self, episode: Id) -> Result<Vec<Scene>> {
        let mut statement = self.db.prepare(
            "SELECT id,episode_id,number,title,description,hidden,skipped
             FROM scenes WHERE episode_id=?1 ORDER BY number,id",
        )?;
        let mut scenes: Vec<Scene> = collect(statement.query_map([episode], |r| {
            Ok(Scene {
                id: r.get(0)?,
                episode_id: r.get(1)?,
                number: r.get(2)?,
                title: r.get(3)?,
                description: r.get(4)?,
                hidden: r.get(5)?,
                skipped: r.get(6)?,
                shots: Vec::new(),
            })
        })?)?;
        for scene in &mut scenes {
            scene.shots = self.shots(scene.id)?;
        }
        Ok(scenes)
    }

    fn shots(&self, scene: Id) -> Result<Vec<Shot>> {
        let mut statement = self.db.prepare(
            "SELECT id,scene_id,number,title,spec,continues_from,selected_take,spec_revision
             FROM shots WHERE scene_id=?1 ORDER BY number,id",
        )?;
        let mut shots: Vec<Shot> = collect(statement.query_map([scene], |r| {
            Ok(Shot {
                id: r.get(0)?,
                scene_id: r.get(1)?,
                number: r.get(2)?,
                title: r.get(3)?,
                spec: json_column(r, 4)?,
                spec_revision: r.get(7)?,
                continues_from: r.get(5)?,
                selected_take: r.get(6)?,
                takes: Vec::new(),
            })
        })?)?;
        for shot in &mut shots {
            shot.takes = self.takes(shot.id)?;
        }
        Ok(shots)
    }

    fn takes(&self, shot: Id) -> Result<Vec<Take>> {
        let mut statement = self.db.prepare(
            "SELECT t.id,t.shot_id,t.job_id,t.attempt,t.artifact,t.thumbnail,t.tail,t.source_take,
                    t.derived_from,t.review,t.notes,t.duration,t.spec,stale.id IS NOT NULL,
                    t.audit,COALESCE(j.hunt_seed,1),COALESCE(j.hunt_take,1)
             FROM takes t LEFT JOIN stale_takes stale ON stale.id=t.id LEFT JOIN jobs j ON j.id=t.job_id
             WHERE t.shot_id=?1 ORDER BY t.id DESC",
        )?;
        collect(statement.query_map([shot], take_row)?)
    }

    pub fn take(&self, id: Id) -> Result<Take> {
        let shot = self
            .db
            .query_row("SELECT shot_id FROM takes WHERE id=?1", [id], |r| r.get(0))?;
        self.takes(shot)?
            .into_iter()
            .find(|take| take.id == id)
            .context("Take not found")
    }

    fn reports(&self) -> Result<Vec<EpisodeReport>> {
        let mut statement = self.db.prepare(&format!(
            "WITH clip_totals AS (
                SELECT sc.episode_id, COUNT(*) AS clips
                FROM scenes sc JOIN shots sh ON sh.scene_id=sc.id
                GROUP BY sc.episode_id
             )
             SELECT ep.id, COUNT(sh.id), COUNT(t.id),
                    SUM(CASE WHEN t.review='passed' AND stale.id IS NULL AND t.duration>0 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN t.review='needs_fix' OR stale.id IS NOT NULL THEN 1 ELSE 0 END),
                    COALESCE(SUM(t.duration),0), COALESCE(ct.clips,0)
             FROM episodes ep
             LEFT JOIN clip_totals ct ON ct.episode_id=ep.id
             LEFT JOIN scenes sc ON sc.episode_id=ep.id AND sc.skipped=0
             LEFT JOIN shots sh ON sh.scene_id=sc.id AND {VIDEO_SHOT}
             LEFT JOIN takes t ON t.id=sh.selected_take
             LEFT JOIN stale_takes stale ON stale.id=t.id
             GROUP BY ep.id ORDER BY ep.series_id,ep.number,ep.id",
        ))?;
        collect(statement.query_map([], |r| {
            Ok(EpisodeReport {
                episode_id: r.get(0)?,
                required: r.get(1)?,
                rendered: r.get(2)?,
                passed: r.get(3)?,
                needs_fix: r.get(4)?,
                seconds: r.get(5)?,
                clips: r.get(6)?,
            })
        })?)
    }

    pub fn export_clips(&self, episode: Id) -> Result<Vec<(Id, String, Option<Take>)>> {
        export_clips(&self.db, episode)
    }

    pub fn export_takes(&self, episode: Id) -> Result<Vec<Take>> {
        export_snapshot(&self.db, episode)
    }

    pub fn publish_approved_export(
        &mut self,
        episode: Id,
        ids: &[Id],
        canvas: (u16, u16),
        path: &str,
    ) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = export_snapshot(&tx, episode)?;
        let series: Id = tx.query_row(
            "SELECT series_id FROM episodes WHERE id=?1",
            [episode],
            |row| row.get(0),
        )?;
        let (aspect, resolution) = film::film_format(&tx, series)?;
        ensure!(
            resolution.export_size(aspect) == canvas,
            "Film aspect or resolution changed while exporting"
        );
        ensure!(
            current.iter().map(|take| take.id).eq(ids.iter().copied()),
            "Selected takes changed while exporting; export again"
        );
        changed(tx.execute(
            "UPDATE episodes SET final_artifact=?2 WHERE id=?1",
            params![episode, path],
        )?)?;
        tx.commit()?;
        Ok(())
    }
}

fn aspect_value(value: &str) -> Aspect {
    match value {
        "vertical" => Aspect::Vertical,
        "square" => Aspect::Square,
        "scope" => Aspect::Scope,
        _ => Aspect::Wide,
    }
}

fn asset_row(row: &Row<'_>) -> rusqlite::Result<Asset> {
    Ok(Asset {
        id: row.get(0)?,
        series_id: row.get(1)?,
        title: row.get(2)?,
        kind: row.get(3)?,
        version: row.get(4)?,
        path: row.get(5)?,
        description: row.get(6)?,
    })
}

/// Every video clip of an episode in order: its id, its title and the take chosen for it.
fn export_clips(db: &Connection, episode: Id) -> Result<Vec<(Id, String, Option<Take>)>> {
    let mut query = db.prepare(&format!(
        "SELECT t.id,t.shot_id,t.job_id,t.attempt,t.artifact,t.thumbnail,t.tail,t.source_take,
                t.derived_from,t.review,t.notes,t.duration,t.spec,stale.id IS NOT NULL,
                t.audit,COALESCE(j.hunt_seed,1),COALESCE(j.hunt_take,1),sh.title,sh.id
         FROM scenes sc JOIN shots sh ON sh.scene_id=sc.id
         LEFT JOIN takes t ON t.id=sh.selected_take AND t.shot_id=sh.id
         LEFT JOIN jobs j ON j.id=t.job_id
         LEFT JOIN stale_takes stale ON stale.id=t.id
         WHERE sc.episode_id=?1 AND sc.skipped=0 AND {VIDEO_SHOT}
         ORDER BY sc.number,sc.id,sh.number,sh.id",
    ))?;
    let mut rows = query.query([episode])?;
    let mut clips = Vec::new();
    while let Some(r) = rows.next()? {
        let take = match r.get::<_, Option<Id>>(0)? {
            Some(_) => Some(take_row(r)?),
            None => None,
        };
        clips.push((r.get(18)?, r.get(17)?, take));
    }
    Ok(clips)
}

fn export_snapshot(db: &Connection, episode: Id) -> Result<Vec<Take>> {
    let mut selected = Vec::new();
    for (_, title, take) in export_clips(db, episode)? {
        let take = take.with_context(|| format!("Shot {title} has no selected take"))?;
        ensure!(
            !take.stale && take.review == Review::Passed && take.duration > 0.0,
            "Shot {title} requires video review"
        );
        selected.push(take);
    }
    ensure!(!selected.is_empty(), "No approved video takes");
    Ok(selected)
}
fn take_row(r: &Row<'_>) -> rusqlite::Result<Take> {
    let review: String = r.get(9)?;
    Ok(Take {
        id: r.get(0)?,
        shot_id: r.get(1)?,
        job_id: r.get(2)?,
        attempt: r.get(3)?,
        artifact: r.get(4)?,
        thumbnail: r.get(5)?,
        tail: r.get(6)?,
        source_take: r.get(7)?,
        derived_from: r.get(8)?,
        review: match review.as_str() {
            "passed" => Review::Passed,
            "needs_fix" => Review::NeedsFix,
            _ => Review::Pending,
        },
        notes: r.get(10)?,
        duration: r.get(11)?,
        spec: json_column(r, 12)?,
        stale: r.get(13)?,
        accepts_latent: false,
        audit: r
            .get::<_, Option<String>>(14)?
            .and_then(|text| serde_json::from_str(&text).ok()),
        hunt_seed: r.get(15)?,
        hunt_take: r.get(16)?,
    })
}

fn title_text(title: &str) -> Result<&str> {
    let title = title.trim();
    ensure!(
        !title.is_empty() && title.chars().count() <= 160,
        "Title must be 1–160 characters"
    );
    Ok(title)
}

fn bounded_text<'a>(value: &'a str, max: usize, label: &str) -> Result<&'a str> {
    let value = value.trim();
    ensure!(
        value.chars().count() <= max,
        "{label} must be at most {max} characters"
    );
    Ok(value)
}

pub struct SceneImport {
    pub title: String,
    pub shots: Vec<ShotImport>,
}

pub struct ShotImport {
    pub title: String,
    pub spec: RenderSpec,
    pub continues: bool,
}

fn json_column<T: serde::de::DeserializeOwned>(row: &Row<'_>, index: usize) -> rusqlite::Result<T> {
    let value: String = row.get(index)?;
    serde_json::from_str(&value).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

fn collect<T>(
    rows: rusqlite::MappedRows<'_, impl FnMut(&Row<'_>) -> rusqlite::Result<T>>,
) -> Result<Vec<T>> {
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn changed(rows: usize) -> Result<()> {
    if rows != 1 {
        bail!("Object not found or no longer in the required state");
    }
    Ok(())
}
