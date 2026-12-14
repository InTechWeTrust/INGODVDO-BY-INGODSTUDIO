// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
mod sheet;

pub(super) fn migrate(tx: &Connection) -> Result<()> {
    tx.execute_batch(include_str!("wardrobe/schema.sql"))?;
    Ok(())
}

fn is_image(file: &str) -> bool {
    let ext = file
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp" | "bmp")
    )
}

fn outfits(db: &Connection, scene: Id) -> Result<Vec<Outfit>> {
    let mut query = db.prepare(
        "SELECT character,image,instruction,referenced_only
        FROM scene_wardrobe WHERE scene=?1 ORDER BY character",
    )?;
    collect(query.query_map([scene], |row| {
        Ok(Outfit {
            character: row.get(0)?,
            image: row.get(1)?,
            instruction: row.get(2)?,
            referenced_only: row.get(3)?,
        })
    })?)
}

// Resolve asset paths from the owning project only. A client cannot supply a media path.
struct Resolved {
    name: String,
    character: String,
    image: Option<String>,
    instruction: String,
    referenced_only: bool,
}
fn load(db: &Connection, project: Id, id: Id, character: bool) -> Result<(String, String)> {
    let (title,file):(String,String)=db.query_row(
        "SELECT title,path FROM assets WHERE series_id=?1 AND id=?2 AND (NOT ?3 OR kind='character')",
        params![project,id,character],|row|Ok((row.get(0)?,row.get(1)?)))
        .context("Select an existing character or outfit in this project")?;
    ensure!(is_image(&file), "Select an image asset");
    Ok((title, file))
}

fn resolve(db: &Connection, project: Id, items: &[Outfit]) -> Result<BTreeMap<Id, Resolved>> {
    ensure!(items.len() <= 8, "Use at most eight characters per scene");
    let mut result = BTreeMap::new();
    let mut names = BTreeSet::new();
    for item in items {
        let instruction = bounded_text(&item.instruction, 500, "Wardrobe instruction")?.to_string();
        ensure!(
            !instruction.contains(['<', '>', '\0']),
            "Describe the outfit without reference tags"
        );
        let (name, character) = load(db, project, item.character, true)?;
        ensure!(
            names.insert(name.clone()),
            "Choose only one version of each character"
        );
        ensure!(
            !name.contains(['<', '>', '\0']),
            "Character name cannot contain reference tags"
        );
        let image = item
            .image
            .map(|id| load(db, project, id, false).map(|(_, path)| path))
            .transpose()?;
        ensure!(
            image.is_some() || !instruction.is_empty(),
            "Choose clothing or describe an outfit"
        );
        ensure!(
            image.as_ref() != Some(&character),
            "Use a separate clothing reference"
        );
        result.insert(
            item.character,
            Resolved {
                name,
                character,
                image,
                instruction,
                referenced_only: item.referenced_only,
            },
        );
    }
    Ok(result)
}

fn picture(spec: &mut RenderSpec, path: &str) -> Result<String> {
    let slot = if let Some(index) = spec.references.iter().position(|file| file == path) {
        index
    } else {
        ensure!(
            spec.references.len() < 16,
            "Wardrobe would exceed the 16-reference limit"
        );
        if !spec.options.frame_pins.is_empty() {
            spec.options.frame_pins.push(None)
        }
        spec.references.push(path.to_string());
        spec.references.len() - 1
    };
    let number = spec.references[..=slot]
        .iter()
        .filter(|p| is_image(p))
        .count();
    Ok(format!("<Picture {number}>"))
}

fn apply(original: &RenderSpec, looks: &BTreeMap<Id, Resolved>) -> Result<RenderSpec> {
    let mut spec = original.clone();
    if spec.mode.is_canvas_repair() || spec.mode.is_upscale() {
        return Ok(spec);
    }
    let mut extra = String::new();
    for look in looks.values() {
        if look.referenced_only && !original.references.contains(&look.character) {
            continue;
        }
        let actor = picture(&mut spec, &look.character)?;
        let clothes = look
            .image
            .as_ref()
            .map(|file| picture(&mut spec, file))
            .transpose()?;
        extra.push_str(&format!("\nFor {}, use {actor} for identity, hair and build only. Scene clothing must override the character sheet and earlier outfit descriptions.",look.name));
        if let Some(image) = clothes {
            extra.push_str(&format!(
                " Use {image} only for clothing, ignoring its face and body."
            ));
        }
        if !look.instruction.is_empty() {
            extra.push_str(&format!(
                " Highest priority for clothing: {}",
                look.instruction
            ));
        }
    }
    if extra.is_empty() {
        return Ok(spec);
    }
    if matches!(
        spec.mode,
        Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast
    ) {
        ensure!(
            spec.options
                .model
                .as_deref()
                .is_none_or(|file| ModelFamily::Ref2va.matches_file(file)),
            "Set model to Auto or Ref2VA to use scene wardrobe"
        );
        spec.mode = Mode::Reference;
    }
    spec.prompt.push_str(&extra);
    for shot in &mut spec.options.storyboard {
        shot.prompt.push_str(&extra);
    }
    Ok(spec)
}

impl Store {
    pub fn scene_wardrobe(&self, project: Id, scene: Id) -> Result<SceneWardrobe> {
        ensure!(
            self.scene_series(scene)? == project,
            "Scene belongs to a different project"
        );
        let assets = self
            .assets(project)?
            .into_iter()
            .filter(|asset| is_image(&asset.path))
            .collect();
        Ok(SceneWardrobe {
            assets,
            outfits: outfits(&self.db, scene)?,
        })
    }

    pub fn preview_wardrobe(
        &self,
        project: Id,
        scene: Id,
        edits: &[Outfit],
        validate: impl Fn(&RenderSpec, bool) -> Result<()>,
    ) -> Result<Vec<WardrobePreview>> {
        ensure!(
            self.scene_series(scene)? == project,
            "Select this project's scene"
        );
        plan(&self.db, project, scene, edits, &validate)
    }

    #[cfg(test)]
    pub fn set_scene_wardrobe(
        &mut self,
        project: Id,
        scene: Id,
        expected: &[Outfit],
        edits: &[Outfit],
        validate: impl Fn(&RenderSpec, bool) -> Result<()>,
    ) -> Result<usize> {
        self.apply_scene_wardrobe(project, scene, expected, edits, None, validate)
    }

    /// Scene edits are atomic. Keep source prompts unmodified, invalidate affected takes only.
    pub fn apply_scene_wardrobe(
        &mut self,
        project: Id,
        scene: Id,
        expected: &[Outfit],
        edits: &[Outfit],
        reviewed: Option<&[WardrobePreview]>,
        validate: impl Fn(&RenderSpec, bool) -> Result<()>,
    ) -> Result<usize> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let owns: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM scenes sc JOIN episodes e ON e.id=sc.episode_id
            WHERE sc.id=?1 AND e.series_id=?2)",
            params![scene, project],
            |row| row.get(0),
        )?;
        ensure!(owns, "Select this project's scene");
        let current = outfits(&tx, scene)?;
        ensure!(
            current == expected,
            "Wardrobe changed. Reload the scene before editing"
        );
        let planned = plan(&tx, project, scene, edits, &validate)?;
        ensure!(
            reviewed.is_none_or(|rows| rows == planned),
            "Shot or reference changed. Preview the wardrobe again"
        );
        let changed: BTreeSet<Id> = planned
            .iter()
            .filter(|row| row.changed)
            .map(|row| row.shot)
            .collect();
        for shot in &changed {
            let modified=tx.execute("UPDATE shots SET spec_revision=spec_revision+1 WHERE id=?1 AND NOT EXISTS(
                SELECT 1 FROM jobs WHERE shot_id=?1 AND state IN ('queued','running','cancel_requested'))",[shot])?;
            ensure!(
                modified == 1,
                "Wait for the affected shot to finish or cancel its queued job first"
            );
        }
        tx.execute("DELETE FROM scene_wardrobe WHERE scene=?1", [scene])?;
        for item in edits {
            tx.execute(
                "INSERT INTO scene_wardrobe(scene,character,image,instruction,referenced_only)
                VALUES (?1,?2,?3,?4,?5)",
                params![
                    scene,
                    item.character,
                    item.image,
                    item.instruction.trim(),
                    item.referenced_only
                ],
            )?;
        }
        tx.commit()?;
        Ok(changed.len())
    }
}

fn plan(
    db: &Connection,
    project: Id,
    scene: Id,
    edits: &[Outfit],
    validate: &impl Fn(&RenderSpec, bool) -> Result<()>,
) -> Result<Vec<WardrobePreview>> {
    let looks = resolve(db, project, edits)?;
    let prior = resolve(db, project, &outfits(db, scene)?)?;
    let mut result = Vec::new();
    let mut stmt = db.prepare(
        "WITH clips AS (
           SELECT sh.id,sh.title,sh.spec,sh.continues_from IS NOT NULL AS source,sh.spec_revision,
                  sh.number,sh.selected_take
           FROM shots sh WHERE sh.scene_id=?1 AND NOT EXISTS (
             SELECT 1 FROM character_sheets c JOIN jobs j ON j.id=c.job WHERE j.shot_id=sh.id)
         ), variants AS (
           SELECT sh.*,NULL AS candidate FROM clips sh
           UNION ALL
           SELECT sh.id,sh.title,v.original,sh.source,sh.spec_revision,sh.number,sh.selected_take,min(v.job)
           FROM clips sh JOIN live_wardrobe_variants v ON v.shot_id=sh.id
           WHERE v.original<>sh.spec GROUP BY sh.id,v.original
         ) SELECT id,title,spec,source,spec_revision,candidate,selected_take FROM variants
           ORDER BY number,id,candidate",
    )?;
    let mut rows = stmt.query([scene])?;
    while let Some(row) = rows.next()? {
        let original: RenderSpec = json_column(row, 2)?;
        let spec = apply(&original, &looks)?;
        let changed = apply(&original, &prior).as_ref().ok() != Some(&spec);
        if !changed && spec == original {
            continue;
        }
        if spec != original {
            validate(&spec, row.get(3)?)?;
        }
        let prompt = if spec.options.storyboard.is_empty() {
            spec.prompt
        } else {
            spec.options
                .storyboard
                .into_iter()
                .map(|part| part.prompt)
                .collect::<Vec<_>>()
                .join("\n")
        };
        result.push(WardrobePreview {
            shot: row.get(0)?,
            title: row.get(1)?,
            revision: row.get(4)?,
            candidate: row.get(5)?,
            selected_take: row.get(6)?,
            changed,
            prompt,
            references: spec.references,
        });
    }
    Ok(result)
}

/// A retried cast variant can become active after its scene wardrobe changed. Reapply the
/// current wardrobe to its pristine template, never to the previous attempt's dressed prompt.
/// Other retries, automatic repairs and derivatives retain their already-resolved appearance.
pub(super) fn prepare(db: &Connection, job: &Job) -> Result<Option<RenderSpec>> {
    if job.derived_from.is_some() {
        return Ok(None);
    }
    let context: Option<(Id,Option<String>)> = db.query_row(
        "SELECT sh.scene_id,v.original FROM shots sh JOIN jobs j ON j.shot_id=sh.id
          LEFT JOIN wardrobe_variants v ON v.job=j.id AND v.base=sh.spec
          WHERE j.id=?1 AND j.repair_of IS NULL AND NOT EXISTS (
            SELECT 1 FROM character_sheets c JOIN jobs s ON s.id=c.job WHERE s.shot_id=sh.id)
          AND (v.job IS NOT NULL OR (j.attempt=0 AND EXISTS (SELECT 1 FROM scene_wardrobe w WHERE w.scene=sh.scene_id)))",
        [job.id],
        |r| Ok((r.get(0)?,r.get(1)?)),
    ).optional()?;
    let Some((scene, template)) = context else {
        return Ok(None);
    };
    let looks = resolve(db, job.series_id, &outfits(db, scene)?)?;
    let variant = template
        .as_deref()
        .map(serde_json::from_str::<RenderSpec>)
        .transpose()?;
    let spec = apply(variant.as_ref().unwrap_or(&job.spec), &looks)?;
    Ok((spec != job.spec).then_some(spec))
}

/// A dormant cast candidate was intentionally excluded from scene edits. Compare its original
/// request on selection, not the resolved GPU settings. Preserve the stored render and job specs.
pub(super) fn check_selection(db: &Connection, shot: Id, take: Id) -> Result<()> {
    let mut query = db.prepare(
        "WITH RECURSIVE lineage(id) AS (
            SELECT ?2 UNION SELECT t.derived_from FROM takes t JOIN lineage l ON l.id=t.id
            WHERE t.derived_from IS NOT NULL AND t.shot_id=?1
         )
         SELECT e.series_id,sh.scene_id,v.original,j.spec
         FROM shots sh JOIN scenes sc ON sc.id=sh.scene_id JOIN episodes e ON e.id=sc.episode_id
         JOIN takes t ON t.shot_id=sh.id JOIN jobs j ON t.job_id=j.id
         JOIN wardrobe_variants v ON v.job=j.id AND v.base=sh.spec
         WHERE sh.id=?1 AND t.id IN lineage AND t.derived_from IS NULL
           AND t.shot_revision=sh.spec_revision AND ?2 NOT IN (SELECT id FROM stale_takes)",
    )?;
    let data = query
        .query_row(params![shot, take], |row| {
            Ok((
                row.get::<_, Id>(0)?,
                row.get::<_, Id>(1)?,
                json_column::<RenderSpec>(row, 2)?,
                json_column::<RenderSpec>(row, 3)?,
            ))
        })
        .optional()?;
    let Some((project, scene, original, rendered)) = data else {
        return Ok(());
    };
    let looks = resolve(db, project, &outfits(db, scene)?)?;
    let matches = apply(&original, &looks).is_ok_and(|current| {
        current.prompt == rendered.prompt && current.references == rendered.references
    });
    if !matches {
        // Use the existing stale sentinel for this selection only. Other takes remain valid.
        db.execute("UPDATE takes SET shot_revision=0 WHERE id=?1", [take])?;
    }
    Ok(())
}
