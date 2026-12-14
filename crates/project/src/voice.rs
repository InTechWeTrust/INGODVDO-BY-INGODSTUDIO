// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

// Asset versions already share a (project, kind, title) identity. Keep one
// assignment for all versions and never follow names across projects.
pub(super) fn migrate(tx: &Connection) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS character_voices (
           series_id INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
           title TEXT NOT NULL,
           master TEXT NOT NULL CHECK(length(master)=36),
           PRIMARY KEY(series_id,title)
         );
         CREATE INDEX IF NOT EXISTS master_usage ON character_voices(master);
         CREATE TRIGGER IF NOT EXISTS voices_on_delete AFTER DELETE ON assets
         WHEN OLD.kind='character' BEGIN
           DELETE FROM character_voices WHERE series_id=OLD.series_id AND title=OLD.title
           AND NOT EXISTS(SELECT 1 FROM assets WHERE series_id=OLD.series_id
                          AND kind='character' AND title=OLD.title);
         END;
         CREATE TRIGGER IF NOT EXISTS voices_on_rename AFTER UPDATE OF title ON assets
         WHEN OLD.kind='character' AND NEW.title<>OLD.title BEGIN
           INSERT INTO character_voices(series_id,title,master)
           SELECT OLD.series_id,NEW.title,master FROM character_voices
           WHERE series_id=OLD.series_id AND title=OLD.title AND NOT EXISTS(
             SELECT 1 FROM assets WHERE series_id=NEW.series_id AND kind='character'
             AND title=NEW.title AND id<>NEW.id);
           DELETE FROM character_voices WHERE series_id=OLD.series_id AND title=OLD.title
           AND NOT EXISTS(SELECT 1 FROM assets WHERE series_id=OLD.series_id
                          AND kind='character' AND title=OLD.title);
         END;
         PRAGMA user_version=11;",
    )?;
    Ok(())
}

impl Store {
    pub fn bind_voice(&mut self, series: Id, asset: Id, master: Option<&str>) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let title: String = tx
            .query_row(
                "SELECT title FROM assets WHERE series_id=?1 AND id=?2 AND kind='character'",
                params![series, asset],
                |r| r.get(0),
            )
            .context("Choose a character in this project")?;
        match master {
            Some(id) => {
                ensure!(
                    id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'),
                    "Invalid Voice Master ID"
                );
                tx.execute(
                    "INSERT INTO character_voices(series_id,title,master) VALUES(?1,?2,?3)
                     ON CONFLICT(series_id,title) DO UPDATE SET master=excluded.master",
                    params![series, title, id],
                )?;
            }
            None => {
                tx.execute(
                    "DELETE FROM character_voices WHERE series_id=?1 AND title=?2",
                    params![series, title],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn character_voices(&self, series: Id) -> Result<Vec<(Id, String)>> {
        let mut statement = self.db.prepare(
            "SELECT a.id,v.master FROM assets a JOIN character_voices v USING(series_id,title)
             WHERE a.series_id=?1 AND a.kind='character' ORDER BY a.id",
        )?;
        collect(statement.query_map([series], |row| Ok((row.get(0)?, row.get(1)?)))?)
    }

    pub fn character_voice(&self, series: Id, asset: Id) -> Result<(String, String)> {
        self.db.query_row(
            "SELECT a.title,v.master FROM assets a JOIN character_voices v USING(series_id,title)
             WHERE a.series_id=?1 AND a.id=?2 AND a.kind='character'",
            params![series,asset], |row| Ok((row.get(0)?,row.get(1)?)),
        ).context("Assign a Voice Master to this character first")
    }

    pub fn voice_in_use(&self, master: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM character_voices WHERE master=?1)",
            [master],
            |row| row.get(0),
        )?)
    }
}
