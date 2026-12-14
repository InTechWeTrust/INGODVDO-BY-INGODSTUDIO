// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

const FILM_COLUMNS: &str = "id,title,description,aspect,cover,theme,resolution,dub_language,main_model,realistic";

impl Store {
    pub fn create_film(&self, settings: &FilmSettings) -> Result<Id> {
        let [title, description, aspect, theme, resolution, dub] = film_settings_params(settings)?;
        let model = main_model(settings)?;
        self.db.execute(
            "INSERT INTO series(title,description,aspect,theme,resolution,dub_language,main_model,realistic)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![title, description, aspect, theme, resolution, dub, model, settings.realistic],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn update_film(&self, series: Id, settings: &FilmSettings) -> Result<()> {
        let [title, description, aspect, theme, resolution, dub] = film_settings_params(settings)?;
        changed(self.db.execute(
            "UPDATE series SET title=?2,description=?3,aspect=?4,theme=?5,resolution=?6,dub_language=?7,
               main_model=?8,realistic=?9
             WHERE id=?1",
            params![series, title, description, aspect, theme, resolution, dub, main_model(settings)?, settings.realistic],
        )?)
    }

    pub fn film(&self, series: Id) -> Result<Series> {
        Ok(self.db.query_row(
            &format!("SELECT {FILM_COLUMNS} FROM series WHERE id=?1"),
            [series],
            film_row,
        )?)
    }

    pub(super) fn films(&self) -> Result<Vec<Series>> {
        let mut statement = self
            .db
            .prepare(&format!("SELECT {FILM_COLUMNS} FROM series ORDER BY id"))?;
        collect(statement.query_map([], film_row)?)
    }

    pub fn episodes_for_film(&self, series: Id) -> Result<Vec<Episode>> {
        self.list_episodes(Some(series))
    }

    pub(super) fn list_episodes(&self, series: Option<Id>) -> Result<Vec<Episode>> {
        let mut statement = self.db.prepare(
            "SELECT id,series_id,title,number,automatic_repair,auto_qc,final_artifact,cover,description,
                    hunt_seeds,hunt_takes
             FROM episodes WHERE ?1 IS NULL OR series_id=?1 ORDER BY series_id,number,id",
        )?;
        collect(statement.query_map([series], |row| {
            Ok(Episode {
                id: row.get(0)?,
                series_id: row.get(1)?,
                title: row.get(2)?,
                number: row.get(3)?,
                automatic_repair: row.get(4)?,
                auto_qc: row.get(5)?,
                final_artifact: row.get(6)?,
                cover: row.get(7)?,
                description: row.get(8)?,
                hunt_seeds: row.get::<_, i64>(9)?.clamp(1, i64::from(MAX_HUNT_SEEDS)) as u8,
                hunt_takes: row.get::<_, i64>(10)?.clamp(1, i64::from(MAX_HUNT_TAKES)) as u8,
            })
        })?)
    }
}

pub(super) fn film_format(db: &Connection, series: Id) -> Result<(Aspect, FilmResolution)> {
    Ok(db.query_row(
        "SELECT aspect,resolution FROM series WHERE id=?1",
        [series],
        |row| {
            Ok((
                aspect_value(&row.get::<_, String>(0)?),
                resolution_value(&row.get::<_, String>(1)?),
            ))
        },
    )?)
}

fn film_settings_params(settings: &FilmSettings) -> Result<[&str; 6]> {
    Ok([
        title_text(&settings.title)?,
        bounded_text(&settings.description, 8000, "Film description")?,
        settings.aspect.as_str(),
        bounded_text(&settings.theme, 160, "Film theme")?,
        settings.resolution.as_str(),
        continuity::dub_language(&settings.dub_language)?,
    ])
}

fn film_row(row: &Row<'_>) -> rusqlite::Result<Series> {
    Ok(Series {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        aspect: aspect_value(&row.get::<_, String>(3)?),
        cover: row.get(4)?,
        theme: row.get(5)?,
        resolution: resolution_value(&row.get::<_, String>(6)?),
        dub_language: row.get(7)?,
        main_model: row.get(8)?,
        realistic: row.get(9)?,
    })
}

fn main_model(settings: &FilmSettings) -> Result<&str> {
    let model = settings.main_model.trim();
    ensure!(
        model.is_empty() || (crate::offered_main_model(model) && !model.contains(['/', '\\'])),
        "Choose a main model file from diffusion_models"
    );
    Ok(model)
}

pub(super) fn migrate_look(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    for (column, kind) in [("main_model", "TEXT NOT NULL DEFAULT ''"), ("realistic", "INTEGER NOT NULL DEFAULT 0")] {
        let present: bool = tx.query_row(
            "SELECT count(*)>0 FROM pragma_table_info('series') WHERE name=?1",
            [column],
            |r| r.get(0),
        )?;
        if !present {
            tx.execute_batch(&format!("ALTER TABLE series ADD COLUMN {column} {kind};"))?;
        }
    }
    tx.execute_batch("PRAGMA user_version=17;")?;
    Ok(())
}

/// The project's main model and realistic look applied to a render spec that has not chosen its
/// own: Some(spec) when anything changed. Repairs and upscales are left as they are.
pub(super) fn with_look(db: &Connection, series: Id, spec: &RenderSpec) -> Result<Option<RenderSpec>> {
    use ingod_contracts::{Lora, Mode, ModelFamily, REALISM_STILL_LORA, apply_model_recipe};
    if matches!(spec.mode, Mode::RelayVsr | Mode::FaceFix | Mode::Inpaint) {
        return Ok(None);
    }
    let (model, realistic): (String, bool) = db.query_row(
        "SELECT main_model,realistic FROM series WHERE id=?1",
        [series],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut next = spec.clone();
    let family = ModelFamily::for_mode(spec.mode);
    if next.options.model.is_none()
        && !model.is_empty()
        && family.is_some_and(|f| f != ModelFamily::Still && f.matches_file(&model))
    {
        next.options.model = Some(model);
    }
    apply_model_recipe(&mut next);
    if realistic
        && family == Some(ModelFamily::Still)
        && next.loras.is_empty()
        && next.options.loras.is_empty()
        && !next.options.no_lora
    {
        let (file, strength, trigger) = REALISM_STILL_LORA;
        next.options.loras.push(Lora { file: file.into(), strength, merge: None });
        if !next.prompt.contains(trigger) {
            next.prompt = format!("{trigger} {}", next.prompt);
        }
    }
    Ok((next != *spec).then_some(next))
}

fn resolution_value(value: &str) -> FilmResolution {
    match value {
        "p480" => FilmResolution::P480,
        "p1080" => FilmResolution::P1080,
        _ => FilmResolution::P720,
    }
}
