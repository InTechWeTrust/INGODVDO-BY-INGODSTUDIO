-- Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
CREATE TABLE IF NOT EXISTS series (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS episodes (
    id INTEGER PRIMARY KEY,
    series_id INTEGER NOT NULL REFERENCES series(id),
    title TEXT NOT NULL,
    number INTEGER NOT NULL,
    auto_qc INTEGER NOT NULL DEFAULT 0,
    automatic_repair INTEGER NOT NULL DEFAULT 0,
    final_artifact TEXT
);
CREATE TABLE IF NOT EXISTS scenes (
    id INTEGER PRIMARY KEY,
    episode_id INTEGER NOT NULL REFERENCES episodes(id),
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    hidden INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS shots (
    id INTEGER PRIMARY KEY,
    scene_id INTEGER NOT NULL REFERENCES scenes(id),
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    spec TEXT NOT NULL,
    spec_revision INTEGER NOT NULL DEFAULT 1,
    continues_from INTEGER REFERENCES shots(id),
    selected_take INTEGER REFERENCES takes(id)
);
CREATE TABLE IF NOT EXISTS jobs (
    id INTEGER PRIMARY KEY,
    shot_id INTEGER NOT NULL REFERENCES shots(id),
    spec TEXT NOT NULL,
    shot_revision INTEGER NOT NULL,
    replaces_take INTEGER REFERENCES takes(id),
    state TEXT NOT NULL DEFAULT 'queued'
        CHECK(state IN ('queued','running','cancel_requested','succeeded','failed','cancelled')),
    attempt INTEGER NOT NULL DEFAULT 0,
    worker TEXT,
    error TEXT,
    source_take INTEGER REFERENCES takes(id),
    derived_from INTEGER REFERENCES takes(id),
    elapsed_ms INTEGER,
    peak_vram_mib INTEGER,
    priority INTEGER NOT NULL DEFAULT 0,
    repair_of INTEGER UNIQUE REFERENCES takes(id)
);
CREATE UNIQUE INDEX IF NOT EXISTS one_active_job_per_gpu ON jobs(worker)
    WHERE state IN ('running','cancel_requested');
CREATE INDEX IF NOT EXISTS queue_order ON jobs(state, priority, id);
CREATE INDEX IF NOT EXISTS jobs_by_shot ON jobs(shot_id, state);
CREATE TABLE IF NOT EXISTS takes (
    id INTEGER PRIMARY KEY,
    shot_id INTEGER NOT NULL REFERENCES shots(id),
    job_id INTEGER NOT NULL UNIQUE REFERENCES jobs(id),
    attempt INTEGER NOT NULL,
    artifact TEXT NOT NULL,
    thumbnail TEXT,
    tail TEXT,
    source_take INTEGER REFERENCES takes(id),
    derived_from INTEGER REFERENCES takes(id),
    review TEXT NOT NULL DEFAULT 'pending'
        CHECK(review IN ('pending','passed','needs_fix')),
    notes TEXT NOT NULL DEFAULT '',
    duration REAL NOT NULL,
    spec TEXT NOT NULL,
    shot_revision INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS assets (
    id INTEGER PRIMARY KEY,
    series_id INTEGER NOT NULL REFERENCES series(id),
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    version INTEGER NOT NULL,
    path TEXT NOT NULL,
    UNIQUE(series_id, title, kind, version)
);
CREATE TABLE IF NOT EXISTS settings (id INTEGER PRIMARY KEY CHECK(id=1), value TEXT NOT NULL);
CREATE VIEW IF NOT EXISTS stale_takes AS
WITH RECURSIVE stale(id) AS (
    SELECT t.id FROM takes t JOIN shots sh ON sh.id=t.shot_id
    LEFT JOIN shots previous ON previous.id=sh.continues_from
    WHERE t.shot_revision <> sh.spec_revision OR
      (t.derived_from IS NULL AND previous.id IS NOT NULL AND t.source_take IS NOT previous.selected_take)
    UNION
    SELECT t.id FROM takes t JOIN stale s ON s.id=t.source_take OR s.id=t.derived_from
)
SELECT id FROM stale;
PRAGMA user_version = 1;
