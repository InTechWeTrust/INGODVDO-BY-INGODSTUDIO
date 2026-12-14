// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

impl Store {
    pub fn sheet_spec(&self, project: Id, character: Id, notes: &str) -> Result<RenderSpec> {
        let (_, path) = load(&self.db, project, character, true)?;
        let notes = bounded_text(notes, 600, "Sheet notes")?;
        ensure!(
            !notes.contains(['<', '>', '\0']),
            "Enter notes without reference tags"
        );
        let prompt = format!(
            "Character turnaround sheet using <Picture 1> as the only identity reference. \
            One wide canvas with four full-length views in separate equal columns, left to right: \
            front view, three-quarter view, right profile and back view. \
            Use the same person, facial structure, hairstyle, build, outfit, palette and rendering style in all four columns. \
            Neutral standing pose, hands visible, matching scale, head and feet in frame, aligned feet. \
            Soft studio light, plain light grey background. No typography, captions, dividers or extra figures. {notes}"
        );
        Ok(RenderSpec {
            mode: Mode::Still,
            references: vec![path],
            prompt: prompt.trim().to_owned(),
            width: 1536,
            height: 768,
            ..Default::default()
        })
    }

    pub fn enqueue_sheet(
        &mut self,
        project: Id,
        character: Id,
        episode: Id,
        plan: &RenderSpec,
    ) -> Result<Id> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (title, path) = load(&tx, project, character, true)?;
        ensure!(
            plan.mode == Mode::Still && plan.references == [path],
            "Character reference changed"
        );
        let series: Id = tx.query_row(
            "SELECT series_id FROM episodes WHERE id=?1",
            [episode],
            |r| r.get(0),
        )?;
        ensure!(series == project, "Choose an episode in this project");
        let active: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM character_sheets c JOIN jobs j ON j.id=c.job
            WHERE c.character=?1 AND j.state IN ('queued','running','cancel_requested'))",
            [character],
            |row| row.get(0),
        )?;
        ensure!(!active, "This character already has a pending sheet");
        let title = format!("4 views · {}", title.chars().take(145).collect::<String>());
        let encoded = serde_json::to_string(plan)?;
        let shot = studio::studio_shot(&tx, episode, &title, &encoded)?;
        tx.execute(
            "INSERT INTO jobs(shot_id,spec,priority,shot_revision) VALUES(?1,?2,1,1)",
            params![shot, encoded],
        )?;
        let job = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO character_sheets(job,character) VALUES(?1,?2)",
            params![job, character],
        )?;
        tx.commit()?;
        Ok(job)
    }

    pub fn character_sheets(&self, project: Id, character: Id) -> Result<SheetArchive> {
        load(&self.db, project, character, true)?;
        let episodes = self.episodes_for_film(project)?;
        let mut query=self.db.prepare("SELECT j.id,e.title,j.state,j.error,t.artifact,c.saved
            FROM character_sheets c JOIN jobs j ON j.id=c.job
            JOIN shots sh ON sh.id=j.shot_id JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes e ON e.id=sc.episode_id
            LEFT JOIN takes t ON t.job_id=j.id WHERE c.character=?1 AND e.series_id=?2
            ORDER BY j.id DESC LIMIT 30")?;
        let rows = collect(query.query_map(params![character, project], |r| {
            Ok(SheetResult {
                job: r.get(0)?,
                episode: r.get(1)?,
                state: r.get(2)?,
                error: r.get(3)?,
                artifact: r.get(4)?,
                saved: r.get(5)?,
            })
        })?)?;
        Ok(SheetArchive { episodes, rows })
    }

    pub fn sheet_to_save(&self, project: Id, character: Id, job: Id) -> Result<String> {
        pending(&self.db, project, character, job)
    }

    pub fn store_sheet(
        &mut self,
        project: Id,
        character: Id,
        job: Id,
        original: &str,
        copy: &str,
    ) -> Result<Id> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            pending(&tx, project, character, job)? == original,
            "Refresh the character's sheet first"
        );
        let (title, _) = load(&tx, project, character, true)?;
        tx.execute(
            "INSERT INTO assets(series_id,title,kind,version,path,description)
             SELECT ?1,?2,'character',COALESCE(MAX(version),0)+1,?3,'4 views · Tela'
             FROM assets WHERE series_id=?1 AND kind='character' AND title=?2",
            params![project, title, copy],
        )?;
        let id = tx.last_insert_rowid();
        changed(tx.execute(
            "UPDATE character_sheets SET saved=?2 WHERE job=?1 AND saved IS NULL",
            params![job, id],
        )?)?;
        tx.commit()?;
        Ok(id)
    }
}

fn pending(db: &Connection, project: Id, character: Id, job: Id) -> Result<String> {
    db.query_row(
        "SELECT t.artifact FROM character_sheets c JOIN jobs j ON j.id=c.job JOIN takes t ON t.job_id=j.id
         JOIN shots sh ON sh.id=j.shot_id JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes e ON e.id=sc.episode_id
         WHERE c.character=?1 AND j.id=?2 AND c.saved IS NULL AND e.series_id=?3 AND j.state='succeeded' AND t.duration=0",
        params![character,job,project],|r|r.get(0))
        .context("Choose a completed, unsaved character sheet")
}
