// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Where a project's files live on disk: the folder name kept for each project, episode and clip,
//! and rewriting stored paths after files move.
//!
//! Paths in the database are absolute. When the app moves files (a project folder renamed, the
//! one-time move into project folders), every column and JSON value that holds a path is rewritten
//! in one transaction.

use super::*;

/// Who owns a clip and the folder names kept for each level (None until first used).
#[derive(Clone, Debug, PartialEq)]
pub struct ShotPlace {
    pub series: Id,
    pub series_title: String,
    pub series_folder: Option<String>,
    pub episode: Id,
    pub episode_number: i64,
    pub episode_title: String,
    pub episode_folder: Option<String>,
    pub scene_number: i64,
    pub shot: Id,
    pub shot_number: i64,
    pub shot_title: String,
    pub shot_folder: Option<String>,
    pub studio: StudioPlace,
}

/// Studio work is kept apart from the episode's clips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioPlace {
    /// An ordinary clip of an episode.
    No,
    /// The Fine-tune studio of an episode.
    Episode,
    /// The standalone studio, outside every project.
    Standalone,
}

/// Where a project, an episode or a clip keeps its files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Series,
    Episode,
    Shot,
}

impl Level {
    fn table(self) -> &'static str {
        match self {
            Self::Series => "series",
            Self::Episode => "episodes",
            Self::Shot => "shots",
        }
    }
}

/// Every column that holds a path or a JSON value with paths in it.
const PATH_COLUMNS: &[(&str, &str, &str)] = &[
    ("series", "id", "cover"),
    ("episodes", "id", "cover"),
    ("episodes", "id", "final_artifact"),
    ("takes", "id", "artifact"),
    ("takes", "id", "thumbnail"),
    ("takes", "id", "tail"),
    ("takes", "id", "spec"),
    ("jobs", "id", "spec"),
    ("shots", "id", "spec"),
    ("assets", "id", "path"),
    ("studio_presets", "name", "spec"),
    ("wardrobe_variants", "job", "base"),
    ("wardrobe_variants", "job", "original"),
];

pub(crate) fn migrate(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    for table in ["series", "episodes", "shots"] {
        let present: bool = tx.query_row(
            &format!("SELECT count(*)>0 FROM pragma_table_info('{table}') WHERE name='folder'"),
            [],
            |r| r.get(0),
        )?;
        if !present {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN folder TEXT;"))?;
        }
    }
    tx.execute_batch("PRAGMA user_version=16;")?;
    Ok(())
}

/// `text` with each old path replaced by its new one, in plain and in JSON-escaped form.
/// A folder given as `old` must end with a separator so `D:\a` never matches `D:\ab`.
pub fn replace_paths(text: &str, moves: &[(String, String)]) -> String {
    let mut out = text.to_owned();
    for (old, new) in moves {
        if old.is_empty() || old == new {
            continue;
        }
        out = out.replace(old.as_str(), new);
        let (old_json, new_json) = (escape(old), escape(new));
        if old_json != *old {
            out = out.replace(&old_json, &new_json);
        }
    }
    out
}

fn escape(text: &str) -> String {
    let quoted = serde_json::to_string(text).unwrap_or_default();
    quoted[1..quoted.len().saturating_sub(1)].to_owned()
}

impl Store {
    pub fn shot_folders(&self, shot: Id) -> Result<ShotPlace> {
        let place = self.db.query_row(
            "SELECT se.id,se.title,se.folder,ep.id,ep.number,ep.title,ep.folder,sc.number,
                    sh.id,sh.number,sh.title,sh.folder,
                    EXISTS(SELECT 1 FROM studio_inbox i WHERE i.episode_id=ep.id),
                    EXISTS(SELECT 1 FROM studio_scenes s WHERE s.scene_id=sc.id)
             FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes ep ON ep.id=sc.episode_id
             JOIN series se ON se.id=ep.series_id WHERE sh.id=?1",
            [shot],
            |r| {
                let (inbox, studio): (bool, bool) = (r.get(12)?, r.get(13)?);
                Ok(ShotPlace {
                    series: r.get(0)?,
                    series_title: r.get(1)?,
                    series_folder: r.get(2)?,
                    episode: r.get(3)?,
                    episode_number: r.get(4)?,
                    episode_title: r.get(5)?,
                    episode_folder: r.get(6)?,
                    scene_number: r.get(7)?,
                    shot: r.get(8)?,
                    shot_number: r.get(9)?,
                    shot_title: r.get(10)?,
                    shot_folder: r.get(11)?,
                    studio: if inbox {
                        StudioPlace::Standalone
                    } else if studio {
                        StudioPlace::Episode
                    } else {
                        StudioPlace::No
                    },
                })
            },
        )?;
        Ok(place)
    }

    /// A full copy of the database (for the one-time move of files into project folders).
    pub fn backup(&self, file: &Path) -> Result<()> {
        self.db.execute("VACUUM INTO ?1", [file.to_string_lossy()])?;
        Ok(())
    }

    /// The project a render job belongs to.
    pub fn job_series(&self, job: Id) -> Result<Option<Id>> {
        Ok(self
            .db
            .query_row(
                "SELECT ep.series_id FROM jobs j JOIN shots sh ON sh.id=j.shot_id JOIN scenes sc ON sc.id=sh.scene_id
                 JOIN episodes ep ON ep.id=sc.episode_id WHERE j.id=?1",
                [job],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn asset_title(&self, asset: Id) -> Result<String> {
        Ok(self.db.query_row("SELECT title FROM assets WHERE id=?1", [asset], |r| r.get(0))?)
    }

    /// Takes a project can do without: their clip has a chosen take, they are not it, were not
    /// marked good, and no other take continues from or was made from them. Each comes with its
    /// files (video, preview, last frame).
    pub fn unused_takes(&self, series: Id) -> Result<Vec<(Id, Vec<String>)>> {
        let mut statement = self.db.prepare(
            "SELECT t.id, t.artifact, t.thumbnail, t.tail FROM takes t
             JOIN shots sh ON sh.id=t.shot_id JOIN scenes sc ON sc.id=sh.scene_id
             JOIN episodes ep ON ep.id=sc.episode_id
             WHERE ep.series_id=?1 AND sh.selected_take IS NOT NULL AND sh.selected_take<>t.id
               AND t.review<>'passed'
               AND NOT EXISTS (SELECT 1 FROM takes o WHERE o.source_take=t.id OR o.derived_from=t.id)
               AND NOT EXISTS (SELECT 1 FROM shots s2 WHERE s2.selected_take=t.id)
             ORDER BY t.id",
        )?;
        let rows = statement.query_map([series], |r| {
            let files: Vec<String> = [r.get::<_, Option<String>>(1)?, r.get(2)?, r.get(3)?]
                .into_iter()
                .flatten()
                .collect();
            Ok((r.get(0)?, files))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The newest take a job made.
    pub fn take_for_job(&self, job: Id) -> Result<Id> {
        Ok(self.db.query_row("SELECT max(id) FROM takes WHERE job_id=?1", [job], |r| r.get(0))?)
    }

    /// True for the hidden project that holds standalone studio work.
    pub fn is_studio_series(&self, series: Id) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM studio_inbox i JOIN episodes ep ON ep.id=i.episode_id WHERE ep.series_id=?1)",
            [series],
            |r| r.get(0),
        )?)
    }

    /// The project's title and kept folder name.
    pub fn series_place(&self, series: Id) -> Result<(String, Option<String>)> {
        Ok(self.db.query_row("SELECT title,folder FROM series WHERE id=?1", [series], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?)
    }

    /// The episode's project, number, title and kept folder name.
    pub fn episode_place(&self, episode: Id) -> Result<(Id, i64, String, Option<String>)> {
        Ok(self.db.query_row(
            "SELECT series_id,number,title,folder FROM episodes WHERE id=?1",
            [episode],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?)
    }

    /// Folder names already used by the other rows at the same level under the same parent
    /// (lower case), so a new one can be made unique.
    pub fn sibling_folders(&self, level: Level, id: Id) -> Result<Vec<String>> {
        let sql = match level {
            Level::Series => "SELECT folder FROM series WHERE id<>?1 AND folder IS NOT NULL",
            Level::Episode => {
                "SELECT folder FROM episodes WHERE id<>?1 AND folder IS NOT NULL
                 AND series_id=(SELECT series_id FROM episodes WHERE id=?1)"
            }
            Level::Shot => {
                "SELECT sh.folder FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id
                 WHERE sh.id<>?1 AND sh.folder IS NOT NULL AND sc.episode_id=
                   (SELECT sc2.episode_id FROM shots s2 JOIN scenes sc2 ON sc2.id=s2.scene_id WHERE s2.id=?1)"
            }
        };
        let mut statement = self.db.prepare(sql)?;
        let rows = statement.query_map([id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().map(|f| f.to_lowercase()).collect())
    }

    /// A project's episodes and clips that already have a folder, episodes first.
    pub fn folder_rows(&self, series: Id) -> Result<Vec<(Level, Id)>> {
        let mut out = Vec::new();
        let mut episodes = self
            .db
            .prepare("SELECT id FROM episodes WHERE series_id=?1 AND folder IS NOT NULL ORDER BY number")?;
        for id in episodes.query_map([series], |r| r.get(0))? {
            out.push((Level::Episode, id?));
        }
        let mut shots = self.db.prepare(
            "SELECT sh.id FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes ep ON ep.id=sc.episode_id
             WHERE ep.series_id=?1 AND sh.folder IS NOT NULL ORDER BY ep.number, sc.number, sh.number",
        )?;
        for id in shots.query_map([series], |r| r.get(0))? {
            out.push((Level::Shot, id?));
        }
        Ok(out)
    }

    pub fn set_folder(&self, level: Level, id: Id, folder: &str) -> Result<()> {
        changed(self.db.execute(
            &format!("UPDATE {} SET folder=?2 WHERE id=?1", level.table()),
            params![id, folder],
        )?)
    }

    /// Rewrite every stored path after files moved (`old` → `new`, files or folders ending in a
    /// separator). Returns how many values changed.
    pub fn rewrite_paths(&mut self, moves: &[(String, String)]) -> Result<usize> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut changed = 0;
        for (table, key, column) in PATH_COLUMNS {
            let rows: Vec<(rusqlite::types::Value, String)> = {
                let mut statement = tx.prepare(&format!(
                    "SELECT {key},{column} FROM {table} WHERE {column} IS NOT NULL"
                ))?;
                let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            for (id, value) in rows {
                let next = replace_paths(&value, moves);
                if next != value {
                    tx.execute(
                        &format!("UPDATE {table} SET {column}=?2 WHERE {key}=?1"),
                        params![id, next],
                    )?;
                    changed += 1;
                }
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Every path the database holds for one project's files: covers, takes, references and
    /// exports. For the one-time move of old files into project folders.
    pub fn stored_files(&self) -> Result<Vec<StoredFile>> {
        let mut out = Vec::new();
        let mut push = |sql: &str, kind: FileKind| -> Result<()> {
            let mut statement = self.db.prepare(sql)?;
            let rows = statement.query_map([], |r| {
                Ok(StoredFile {
                    kind,
                    owner: r.get(0)?,
                    path: r.get(1)?,
                    title: r.get(2)?,
                    version: r.get(3)?,
                })
            })?;
            out.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
            Ok(())
        };
        push("SELECT id,cover,'',0 FROM series WHERE cover IS NOT NULL", FileKind::SeriesCover)?;
        push("SELECT id,cover,'',0 FROM episodes WHERE cover IS NOT NULL", FileKind::EpisodeCover)?;
        push(
            "SELECT id,final_artifact,'',0 FROM episodes WHERE final_artifact IS NOT NULL",
            FileKind::EpisodeExport,
        )?;
        push("SELECT id,path,title,version FROM assets", FileKind::Asset)?;
        push("SELECT id,artifact,'',0 FROM takes", FileKind::TakeArtifact)?;
        push("SELECT id,thumbnail,'',0 FROM takes WHERE thumbnail IS NOT NULL", FileKind::TakeThumbnail)?;
        push("SELECT id,tail,'',0 FROM takes WHERE tail IS NOT NULL", FileKind::TakeTail)?;
        Ok(out)
    }

    /// The take's clip, job and the mode it was made with (for naming its files).
    pub fn take_place(&self, take: Id) -> Result<(Id, Option<Id>, Mode)> {
        Ok(self.db.query_row("SELECT shot_id,job_id,spec FROM takes WHERE id=?1", [take], |r| {
            let spec: String = r.get(2)?;
            let mode = serde_json::from_str::<RenderSpec>(&spec).map(|s| s.mode).unwrap_or_default();
            Ok((r.get(0)?, r.get(1)?, mode))
        })?)
    }

    /// An asset's project and kind (character, location, prop, keyframe, media).
    pub fn asset_kind(&self, asset: Id) -> Result<(Id, String)> {
        Ok(self.db.query_row("SELECT series_id,kind FROM assets WHERE id=?1", [asset], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    SeriesCover,
    EpisodeCover,
    EpisodeExport,
    Asset,
    TakeArtifact,
    TakeThumbnail,
    TakeTail,
}

/// One stored path and what owns it (a series, episode, asset or take id).
#[derive(Clone, Debug)]
pub struct StoredFile {
    pub kind: FileKind,
    pub owner: Id,
    pub path: String,
    pub title: String,
    pub version: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_replaced_plain_and_inside_json() {
        let moves = vec![(r"D:\w\data\runs\1\".to_owned(), r"D:\w\projects\ก\ep01\".to_owned())];
        let plain = r"D:\w\data\runs\1\take.mp4";
        assert_eq!(replace_paths(plain, &moves), r"D:\w\projects\ก\ep01\take.mp4");
        let json = serde_json::to_string(&serde_json::json!({"file": plain})).unwrap();
        let next = replace_paths(&json, &moves);
        let value: serde_json::Value = serde_json::from_str(&next).unwrap();
        assert_eq!(value["file"], r"D:\w\projects\ก\ep01\take.mp4");
        // A folder ends with a separator, so a sibling with a longer name is left alone.
        assert_eq!(replace_paths(r"D:\w\data\runs\12\take.mp4", &moves), r"D:\w\data\runs\12\take.mp4");
    }

    #[test]
    fn stored_paths_are_rewritten_everywhere() -> Result<()> {
        let mut store = Store::open(":memory:")?;
        let series = store.create_series("Film", "")?;
        let old = r"D:\w\data\assets\a\hero.png".to_owned();
        let asset = store.add_asset(series, "Hero", "character", &old)?;
        let new = r"D:\w\projects\Film\refs\characters\Hero.png".to_owned();
        assert_eq!(store.rewrite_paths(&[(old.clone(), new.clone())])?, 1);
        assert!(store.assets(series)?.iter().any(|a| a.id == asset && a.path == new));
        assert_eq!(store.rewrite_paths(&[(old, new)])?, 0, "a second run changes nothing");
        Ok(())
    }

    #[test]
    fn folder_column_is_added_once() -> Result<()> {
        let mut store = Store::open(":memory:")?;
        let tx = store.db.transaction()?;
        migrate(&tx)?;
        migrate(&tx)?;
        tx.commit()?;
        Ok(())
    }
}
