// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Version 13: Smart Audit scores, seed/take hunts, the project's dubbing language and the
//! continuity notebook. Notebook rows belong to their project, scene or shot and go with them.

use super::*;

pub(super) fn migrate(tx: &Connection) -> Result<()> {
    for (table, column, kind) in [
        ("series", "dub_language", "TEXT NOT NULL DEFAULT 'th'"),
        ("episodes", "hunt_seeds", "INTEGER NOT NULL DEFAULT 3"),
        ("episodes", "hunt_takes", "INTEGER NOT NULL DEFAULT 2"),
        ("jobs", "hunt_root", "INTEGER"),
        ("jobs", "hunt_seed", "INTEGER NOT NULL DEFAULT 1"),
        ("jobs", "hunt_take", "INTEGER NOT NULL DEFAULT 1"),
        ("jobs", "prompt_fix", "INTEGER NOT NULL DEFAULT 0"),
        ("takes", "score", "REAL"),
        ("takes", "audit", "TEXT"),
    ] {
        let present: bool = tx.query_row(
            &format!("SELECT count(*)>0 FROM pragma_table_info('{table}') WHERE name=?1"),
            [column],
            |r| r.get(0),
        )?;
        if !present {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind};"))?;
        }
    }
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS jobs_by_hunt ON jobs(hunt_root) WHERE hunt_root IS NOT NULL;
         CREATE TABLE IF NOT EXISTS continuity_books (
           series_id INTEGER PRIMARY KEY REFERENCES series(id) ON DELETE CASCADE,
           summary TEXT NOT NULL DEFAULT '',
           updated_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS continuity_characters (
           series_id INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
           position INTEGER NOT NULL,
           name TEXT NOT NULL,
           gender TEXT NOT NULL DEFAULT '',
           age TEXT NOT NULL DEFAULT '',
           nationality TEXT NOT NULL DEFAULT '',
           personality TEXT NOT NULL DEFAULT '',
           look TEXT NOT NULL DEFAULT '',
           wardrobe TEXT NOT NULL DEFAULT '',
           voice TEXT NOT NULL DEFAULT '',
           PRIMARY KEY(series_id, name)
         );
         CREATE TABLE IF NOT EXISTS continuity_scenes (
           scene_id INTEGER PRIMARY KEY REFERENCES scenes(id) ON DELETE CASCADE,
           series_id INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
           location TEXT NOT NULL DEFAULT '',
           time_of_day TEXT NOT NULL DEFAULT '',
           lighting TEXT NOT NULL DEFAULT '',
           wardrobe TEXT NOT NULL DEFAULT '',
           props TEXT NOT NULL DEFAULT '',
           notes TEXT NOT NULL DEFAULT ''
         );
         CREATE TABLE IF NOT EXISTS continuity_shots (
           shot_id INTEGER PRIMARY KEY REFERENCES shots(id) ON DELETE CASCADE,
           series_id INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
           scene_id INTEGER NOT NULL,
           people INTEGER NOT NULL DEFAULT 0,
           characters TEXT NOT NULL DEFAULT '[]',
           positions TEXT NOT NULL DEFAULT '',
           wardrobe TEXT NOT NULL DEFAULT '',
           action TEXT NOT NULL DEFAULT '',
           camera TEXT NOT NULL DEFAULT '',
           dialogue TEXT NOT NULL DEFAULT '[]',
           prompt TEXT NOT NULL DEFAULT '',
           end_state TEXT NOT NULL DEFAULT ''
         );
         CREATE INDEX IF NOT EXISTS continuity_shots_by_series ON continuity_shots(series_id);
         CREATE INDEX IF NOT EXISTS continuity_scenes_by_series ON continuity_scenes(series_id);
         PRAGMA user_version=13;",
    )?;
    Ok(())
}

const TEXT_LIMIT: usize = 2000;

fn cell(text: &str) -> String {
    text.trim().chars().take(TEXT_LIMIT).collect()
}

impl Store {
    /// The project's notebook; empty (updated_ms 0) when none was written yet.
    pub fn continuity_book(&self, series: Id) -> Result<ContinuityBook> {
        self.film(series)?;
        let mut book = ContinuityBook {
            series_id: series,
            ..ContinuityBook::default()
        };
        if let Some((summary, updated)) = self
            .db
            .query_row(
                "SELECT summary,updated_ms FROM continuity_books WHERE series_id=?1",
                [series],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?
        {
            book.summary = summary;
            book.updated_ms = updated;
        }
        let mut characters = self.db.prepare(
            "SELECT name,gender,age,nationality,personality,look,wardrobe,voice
             FROM continuity_characters WHERE series_id=?1 ORDER BY position,name",
        )?;
        book.characters = collect(characters.query_map([series], |r| {
            Ok(CharacterNote {
                name: r.get(0)?,
                gender: r.get(1)?,
                age: r.get(2)?,
                nationality: r.get(3)?,
                personality: r.get(4)?,
                look: r.get(5)?,
                wardrobe: r.get(6)?,
                voice: r.get(7)?,
            })
        })?)?;
        let mut scenes = self.db.prepare(
            "SELECT n.scene_id,n.location,n.time_of_day,n.lighting,n.wardrobe,n.props,n.notes
             FROM continuity_scenes n JOIN scenes sc ON sc.id=n.scene_id
             JOIN episodes ep ON ep.id=sc.episode_id
             WHERE n.series_id=?1 ORDER BY ep.number,sc.number",
        )?;
        book.scenes = collect(scenes.query_map([series], |r| {
            Ok(SceneNote {
                scene_id: r.get(0)?,
                location: r.get(1)?,
                time_of_day: r.get(2)?,
                lighting: r.get(3)?,
                wardrobe: r.get(4)?,
                props: r.get(5)?,
                notes: r.get(6)?,
            })
        })?)?;
        let mut shots = self.db.prepare(
            "SELECT n.shot_id,sh.scene_id,n.people,n.characters,n.positions,n.wardrobe,n.action,
                    n.camera,n.dialogue,n.prompt,n.end_state
             FROM continuity_shots n JOIN shots sh ON sh.id=n.shot_id
             JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes ep ON ep.id=sc.episode_id
             WHERE n.series_id=?1 ORDER BY ep.number,sc.number,sh.number",
        )?;
        book.shots = collect(shots.query_map([series], |r| {
            Ok(ShotNote {
                shot_id: r.get(0)?,
                scene_id: r.get(1)?,
                people: r.get::<_, i64>(2)?.clamp(0, 99) as u8,
                characters: json_column(r, 3)?,
                positions: r.get(4)?,
                wardrobe: r.get(5)?,
                action: r.get(6)?,
                camera: r.get(7)?,
                dialogue: json_column(r, 8)?,
                prompt: r.get(9)?,
                end_state: r.get(10)?,
            })
        })?)?;
        Ok(book)
    }

    /// Write the notebook. Characters and the summary are replaced; scene and shot rows are
    /// replaced only for the scenes and shots given, so one episode can be rewritten at a time.
    /// Rows naming a scene or shot of another project are refused.
    pub fn save_continuity(&mut self, book: &ContinuityBook) -> Result<()> {
        let series = book.series_id;
        ensure!(book.characters.len() <= 200, "Keep the notebook to 200 characters");
        ensure!(book.shots.len() <= 2000, "Keep the notebook to 2000 shots");
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.query_row("SELECT 1 FROM series WHERE id=?1", [series], |_| Ok(()))
            .context("Project not found")?;
        tx.execute(
            "INSERT INTO continuity_books(series_id,summary,updated_ms) VALUES(?1,?2,?3)
             ON CONFLICT(series_id) DO UPDATE SET summary=excluded.summary,updated_ms=excluded.updated_ms",
            params![series, cell(&book.summary), now_ms()],
        )?;
        tx.execute("DELETE FROM continuity_characters WHERE series_id=?1", [series])?;
        for (position, c) in book.characters.iter().enumerate() {
            let name = cell(&c.name);
            if name.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO continuity_characters
                   (series_id,position,name,gender,age,nationality,personality,look,wardrobe,voice)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                 ON CONFLICT(series_id,name) DO NOTHING",
                params![
                    series,
                    position as i64,
                    name,
                    cell(&c.gender),
                    cell(&c.age),
                    cell(&c.nationality),
                    cell(&c.personality),
                    cell(&c.look),
                    cell(&c.wardrobe),
                    cell(&c.voice)
                ],
            )?;
        }
        for scene in &book.scenes {
            ensure!(
                owned(&tx, "SELECT ep.series_id FROM scenes sc JOIN episodes ep ON ep.id=sc.episode_id WHERE sc.id=?1", scene.scene_id)? == Some(series),
                "Scene {} is not in this project",
                scene.scene_id
            );
            tx.execute(
                "INSERT OR REPLACE INTO continuity_scenes
                   (scene_id,series_id,location,time_of_day,lighting,wardrobe,props,notes)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    scene.scene_id,
                    series,
                    cell(&scene.location),
                    cell(&scene.time_of_day),
                    cell(&scene.lighting),
                    cell(&scene.wardrobe),
                    cell(&scene.props),
                    cell(&scene.notes)
                ],
            )?;
        }
        for shot in &book.shots {
            let (owner, scene, spec): (Id, Id, String) = tx
                .query_row(
                    "SELECT ep.series_id,sh.scene_id,sh.spec FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                     JOIN episodes ep ON ep.id=sc.episode_id WHERE sh.id=?1",
                    [shot.shot_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?
                .with_context(|| format!("Clip {} not found", shot.shot_id))?;
            ensure!(owner == series, "Clip {} is not in this project", shot.shot_id);
            // The prompt column always holds the clip's own prompt, never one the AI rewrote.
            let prompt = serde_json::from_str::<RenderSpec>(&spec)
                .map(|spec| spec.prompt)
                .unwrap_or_default();
            let characters: Vec<String> = shot.characters.iter().map(|c| cell(c)).filter(|c| !c.is_empty()).take(24).collect();
            let dialogue: Vec<DialogueLine> = shot
                .dialogue
                .iter()
                .filter(|line| !line.text.trim().is_empty())
                .take(32)
                .map(|line| DialogueLine {
                    speaker: cell(&line.speaker),
                    text: line.text.trim().chars().take(380).collect(),
                })
                .collect();
            tx.execute(
                "INSERT OR REPLACE INTO continuity_shots
                   (shot_id,series_id,scene_id,people,characters,positions,wardrobe,action,camera,dialogue,prompt,end_state)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![
                    shot.shot_id,
                    series,
                    scene,
                    i64::from(shot.people.min(99)),
                    serde_json::to_string(&characters)?,
                    cell(&shot.positions),
                    cell(&shot.wardrobe),
                    cell(&shot.action),
                    cell(&shot.camera),
                    serde_json::to_string(&dialogue)?,
                    prompt,
                    cell(&shot.end_state)
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Clips of an episode whose notebook row is missing or was written for an older prompt.
    pub fn continuity_gaps(&self, episode: Id) -> Result<Vec<Id>> {
        let mut statement = self.db.prepare(
            "SELECT sh.id FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
             LEFT JOIN continuity_shots n ON n.shot_id=sh.id
             WHERE sc.episode_id=?1 AND sc.skipped=0
               AND (n.shot_id IS NULL OR n.prompt IS NOT json_extract(sh.spec,'$.prompt'))
             ORDER BY sc.number,sh.number",
        )?;
        collect(statement.query_map([episode], |r| r.get(0))?)
    }

    /// The clip's scene, and the last frame of the take shown for the clip before it in that scene.
    pub fn shot_place(&self, shot: Id) -> Result<(Id, Option<String>)> {
        let scene: Id = self
            .db
            .query_row("SELECT scene_id FROM shots WHERE id=?1", [shot], |r| r.get(0))?;
        let tail = self
            .db
            .query_row(
                "SELECT t.tail FROM shots sh JOIN shots prev ON prev.scene_id=sh.scene_id AND prev.number<sh.number
                 JOIN takes t ON t.id=prev.selected_take
                 WHERE sh.id=?1 AND COALESCE(t.tail,'')<>'' ORDER BY prev.number DESC LIMIT 1",
                [shot],
                |r| r.get(0),
            )
            .optional()?;
        Ok((scene, tail))
    }

    pub fn set_dub_language(&self, series: Id, language: &str) -> Result<()> {
        changed(self.db.execute(
            "UPDATE series SET dub_language=?2 WHERE id=?1",
            params![series, dub_language(language)?],
        )?)
    }
}

fn owned(db: &Connection, sql: &str, id: Id) -> Result<Option<Id>> {
    Ok(db.query_row(sql, [id], |r| r.get(0)).optional()?)
}

pub(super) fn dub_language(language: &str) -> Result<&str> {
    let language = language.trim();
    ensure!(
        (2..=3).contains(&language.len()) && language.bytes().all(|b| b.is_ascii_lowercase()),
        "Use a language code such as th, en, zh, ja or ko"
    );
    Ok(language)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
