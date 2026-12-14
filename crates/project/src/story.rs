// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Read the selected prompts without loading take histories. Commit the reviewed batch atomically.
use super::*;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
pub struct StoryRow {
    pub project: Id,
    pub source: StorySource,
    pub spec: RenderSpec,
    pub continues: bool,
}

impl StoryRow {
    pub fn edited(&self, text: &StoryText) -> Result<RenderSpec> {
        ensure!(text.id == self.source.text.id, "Clip selection changed");
        ensure!(
            !text.prompt.trim().is_empty()
                && text.prompt.len() <= 24_000
                && !text.prompt.contains('\0'),
            "Invalid prompt"
        );
        ensure!(
            text.seconds == self.spec.seconds
                || (!self.spec.still_output() && (2..=60).contains(&text.seconds)),
            "Invalid clip duration"
        );
        Ok(RenderSpec {
            prompt: text.prompt.clone(),
            seconds: text.seconds,
            ..self.spec.clone()
        })
    }
}

fn selected(db: &Connection, episode: Id, ids: &[Id]) -> Result<Vec<StoryRow>> {
    ensure!(
        (1..=MAX_EDIT_SHOTS).contains(&ids.len()),
        "Choose 1–{MAX_EDIT_SHOTS} clips"
    );
    let mut seen = BTreeSet::new();
    let mut query = db.prepare(
        "SELECT ep.series_id,sh.scene_id,sc.number,sh.number,sh.title,sh.spec_revision,sh.spec,sh.continues_from IS NOT NULL
         FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes ep ON ep.id=sc.episode_id
         WHERE sh.id=?1 AND ep.id=?2 AND sc.skipped=0 AND NOT EXISTS(
           SELECT 1 FROM jobs WHERE shot_id=sh.id AND state IN ('queued','running','cancel_requested'))")?;
    let mut rows = Vec::new();
    for &id in ids {
        ensure!(seen.insert(id), "Repeated clip selection");
        let item = query
            .query_row(params![id, episode], |r| {
                let spec: RenderSpec = json_column(r, 6)?;
                Ok(StoryRow {
                    project: r.get(0)?,
                    source: StorySource {
                        revision: r.get(5)?,
                        scene: r.get(1)?,
                        scene_number: r.get(2)?,
                        position: r.get(3)?,
                        mode: spec.mode,
                        text: StoryText {
                            id,
                            title: r.get(4)?,
                            prompt: spec.prompt.clone(),
                            seconds: spec.seconds,
                        },
                    },
                    spec,
                    continues: r.get(7)?,
                })
            })
            .optional()?
            .context("Clip unavailable, excluded, or busy. Refresh the selection.")?;
        ensure!(
            !item.spec.mode.is_upscale()
                && !item.spec.mode.is_canvas_repair()
                && item.spec.options.storyboard.is_empty(),
            "Select individual source clips instead of derived renders or nested storyboards"
        );
        rows.push(item);
    }
    rows.sort_by_key(|r| {
        (
            r.source.scene_number,
            r.source.scene,
            r.source.position,
            r.source.text.id,
        )
    });
    Ok(rows)
}

impl Store {
    pub fn rename_shot_at(&self, shot: Id, title: &str, expected: Option<&str>) -> Result<()> {
        changed(self.db.execute(
            "UPDATE shots SET title=?2 WHERE id=?1 AND (?3 IS NULL OR title=?3)",
            params![shot, title_text(title)?, expected],
        )?)
        .context("Clip title changed. Review the latest version.")
    }

    pub fn save_shot_at(&self, shot: Id, spec: &RenderSpec, expected: Option<i64>) -> Result<()> {
        changed(self.db.execute(
            "UPDATE shots SET spec_revision=spec_revision+(spec<>?2),spec=?2 WHERE id=?1
             AND (NOT ?3 OR NOT EXISTS(SELECT 1 FROM shots WHERE continues_from=?1))
             AND (?4 IS NULL OR spec_revision=?4)",
            params![
                shot,
                serde_json::to_string(spec)?,
                spec.still_output(),
                expected
            ],
        )?)
        .context("Clip changed or cannot be saved. Review the latest version.")
    }

    pub fn story_rows(&self, episode: Id, ids: &[Id]) -> Result<Vec<StoryRow>> {
        selected(&self.db, episode, ids)
    }

    pub fn apply_story(
        &mut self,
        episode: Id,
        before: &[StoryRow],
        after: &[StoryText],
    ) -> Result<usize> {
        ensure!(before.len() == after.len(), "Incomplete clip selection");
        let ids = before.iter().map(|r| r.source.text.id).collect::<Vec<_>>();
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            selected(&tx, episode, &ids)? == before,
            "Clips changed. Review a fresh draft."
        );
        let mut count = 0;
        for (row, text) in before.iter().zip(after) {
            if row.source.text == *text {
                continue;
            }
            let spec = row.edited(text)?;
            let title = title_text(&text.title)?;
            ensure!(!title.contains('\0'), "Invalid clip title");
            changed(tx.execute(
                "UPDATE shots SET title=?2,spec=CASE WHEN ?3 THEN ?4 ELSE spec END,spec_revision=spec_revision+?3
                 WHERE id=?1 AND spec_revision=?5",
                params![text.id,title,spec!=row.spec,serde_json::to_string(&spec)?,row.source.revision])?)?;
            count += 1;
        }
        ensure!(count > 0, "No clip changes to save");
        tx.commit()?;
        Ok(count)
    }
}
#[cfg(test)]
mod tests;
