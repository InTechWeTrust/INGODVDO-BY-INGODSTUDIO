-- Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
CREATE TABLE IF NOT EXISTS scene_wardrobe(
    scene INTEGER NOT NULL REFERENCES scenes(id) ON DELETE CASCADE,
    character INTEGER NOT NULL REFERENCES assets(id),
    image INTEGER REFERENCES assets(id),
    instruction TEXT NOT NULL,
    referenced_only INTEGER NOT NULL CHECK(referenced_only IN (0,1)),
    PRIMARY KEY(scene,character)
);
CREATE TABLE IF NOT EXISTS character_sheets(
    job INTEGER PRIMARY KEY REFERENCES jobs(id) ON DELETE CASCADE,
    character INTEGER NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    saved INTEGER REFERENCES assets(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS sheets_by_character ON character_sheets(character);
CREATE TABLE IF NOT EXISTS wardrobe_variants(
    job INTEGER PRIMARY KEY REFERENCES jobs(id) ON DELETE CASCADE,
    base TEXT NOT NULL,
    original TEXT NOT NULL
);
-- Only restore unmaterialized jobs from early RC3 profiles. Never reinterpret a rendered take.
INSERT OR IGNORE INTO wardrobe_variants(job,base,original)
  SELECT j.id,sh.spec,j.spec FROM jobs j JOIN shots sh ON sh.id=j.shot_id
  WHERE j.derived_from IS NULL AND j.repair_of IS NULL AND j.state='queued'
  AND j.attempt=0 AND j.spec<>sh.spec AND json_extract(j.spec,'$.mode')='character_swap';
CREATE TRIGGER IF NOT EXISTS wardrobe_capture_candidate AFTER INSERT ON jobs
BEGIN
    -- Distinct cast takes share a single shot. Retain their pristine input before dispatch.
    INSERT INTO wardrobe_variants(job,base,original)
      SELECT NEW.id,sh.spec,NEW.spec FROM shots sh WHERE sh.id=NEW.shot_id
        AND NEW.derived_from IS NULL AND NEW.repair_of IS NULL AND NEW.replaces_take IS NULL
        AND NEW.spec<>sh.spec AND json_extract(NEW.spec,'$.mode')='character_swap';
    -- Carry candidate identity through replacements, derivatives and automatic repair.
    INSERT INTO wardrobe_variants(job,base,original)
      SELECT NEW.id,v.base,v.original FROM takes t JOIN wardrobe_variants v ON v.job=t.job_id
        JOIN shots sh ON sh.id=t.shot_id
        WHERE t.id=coalesce(NEW.derived_from,NEW.repair_of,NEW.replaces_take)
          AND t.shot_id=NEW.shot_id AND sh.spec=v.base;
END;
-- Retain dormant templates for an explicit retry, but never plan or validate their old files.
DROP VIEW IF EXISTS live_wardrobe_variants;
CREATE VIEW live_wardrobe_variants AS
SELECT v.job,v.original,j.shot_id,sh.selected_take
FROM wardrobe_variants v JOIN jobs j ON j.id=v.job
JOIN shots sh ON sh.id=j.shot_id AND sh.spec=v.base
WHERE (j.derived_from IS NULL AND j.state IN ('queued','running','cancel_requested') AND j.shot_revision=sh.spec_revision)
   OR (j.state='succeeded' AND EXISTS (
     SELECT 1 FROM takes t WHERE t.id=sh.selected_take AND t.job_id=j.id AND t.shot_id=sh.id
   ));
DROP TRIGGER IF EXISTS wardrobe_actor_renamed;
CREATE TRIGGER wardrobe_actor_renamed AFTER UPDATE OF title ON assets
WHEN OLD.title<>NEW.title AND EXISTS(SELECT 1 FROM scene_wardrobe WHERE character=OLD.id)
BEGIN
    SELECT CASE WHEN instr(NEW.title,'<') OR instr(NEW.title,'>') OR instr(NEW.title,char(0))
      OR EXISTS(SELECT 1 FROM scene_wardrobe a JOIN scene_wardrobe b ON a.scene=b.scene
        JOIN assets z ON z.id=b.character WHERE a.character=OLD.id AND b.character<>OLD.id AND z.title=NEW.title)
      THEN RAISE(ABORT,'Choose a distinct character name for the scene wardrobe') END;
    SELECT CASE WHEN EXISTS(SELECT 1 FROM jobs j JOIN shots sh ON sh.id=j.shot_id
      JOIN scene_wardrobe w ON w.scene=sh.scene_id WHERE w.character=OLD.id
      AND j.state IN ('queued','running','cancel_requested'))
      THEN RAISE(ABORT,'Finish queued wardrobe work before renaming the character') END;
    UPDATE shots SET spec_revision=spec_revision+1
      WHERE EXISTS(SELECT 1 FROM scene_wardrobe w WHERE w.scene=shots.scene_id AND w.character=OLD.id
        AND (w.referenced_only=0 OR EXISTS(SELECT 1 FROM json_each(shots.spec,'$.references') WHERE value=OLD.path)
          OR EXISTS (SELECT 1 FROM live_wardrobe_variants v
            JOIN json_each(v.original,'$.references') ref
            WHERE v.shot_id=shots.id AND ref.value=OLD.path)))
      AND NOT EXISTS(SELECT 1 FROM character_sheets c JOIN jobs j ON j.id=c.job WHERE j.shot_id=shots.id)
      AND coalesce(json_extract(spec,'$.mode'),'text_video') NOT IN ('face_fix','inpaint','relay_vsr','seed_vr2');
END;
PRAGMA user_version=12;
