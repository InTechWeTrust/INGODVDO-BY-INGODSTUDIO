// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

const A: &str = "1b25ff3f-78ac-4670-b6e2-1ef5e75bd1e8";
const B: &str = "4d55583e-9bcc-400e-b0d6-f889a7cb7621";

#[test]
fn links_only_characters_and_scopes_voice_to_project_and_versions() -> Result<()> {
    let mut db = Store::open(":memory:")?;
    let first = db.create_series("Project A", "")?;
    let second = db.create_series("Project B", "")?;
    let old = db.add_asset(first, "Mira", "character", "mira.png")?;
    let prop = db.add_asset(first, "Mira", "prop", "prop.png")?;
    let other = db.add_asset(second, "Mira", "character", "mira2.png")?;
    assert!(db.bind_voice(first, other, Some(A)).is_err());
    assert!(db.bind_voice(second, old, None).is_err());
    assert!(db.bind_voice(first, prop, Some(A)).is_err());
    assert!(db.bind_voice(first, old, Some("")).is_err());
    assert!(db.bind_voice(first, old, Some("../master.wav")).is_err());
    db.bind_voice(first, old, Some(A))?;
    assert!(db.character_voices(second)?.is_empty());
    db.bind_voice(second, other, Some(B))?;
    let new = db.add_asset(first, "Mira", "character", "new.png")?;
    assert_eq!(
        db.character_voices(first)?,
        vec![(old, A.to_owned()), (new, A.to_owned())]
    );
    db.bind_voice(first, new, Some(B))?;
    assert_eq!(db.character_voice(first, old)?, ("Mira".into(), B.into()));
    assert!(!db.voice_in_use(A)?);
    db.bind_voice(first, old, None)?;
    assert!(db.character_voice(first, new).is_err());
    assert!(db.voice_in_use(B)?);
    assert_eq!(db.character_voice(second, other)?.1, B);
    Ok(())
}

#[test]
fn rename_inherits_voice_without_overwriting_an_existing_character() -> Result<()> {
    let mut db = Store::open(":memory:")?;
    let project = db.create_series("Test", "")?;
    let first = db.add_asset(project, "A", "character", "a.png")?;
    let second = db.add_asset(project, "B", "character", "b.png")?;
    db.bind_voice(project, first, Some(A))?;
    db.bind_voice(project, second, Some(B))?;
    db.update_asset(project, first, "New A", "renamed")?;
    assert_eq!(db.character_voice(project, first)?.1, A);
    let other = db.add_asset(project, "A", "character", "other.png")?;
    assert!(db.character_voice(project, other).is_err());
    db.update_asset(project, first, "B", "merged")?;
    assert_eq!(db.character_voice(project, first)?.1, B);
    assert!(!db.voice_in_use(A)?);
    db.delete_project_item(DeleteKind::Asset, first, "one", |_| Ok(()))?;
    assert!(db.voice_in_use(B)?);
    db.delete_project_item(DeleteKind::Asset, second, "two", |_| Ok(()))?;
    assert!(!db.voice_in_use(B)?);
    Ok(())
}

#[test]
fn upgrading_v10_keeps_assets_and_bindings_survive_reopening() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tests");
    std::fs::create_dir_all(&root)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let path = root.join(format!("voices-v10-{nonce}.sqlite3"));
    let db = Store::open(&path)?;
    let project = db.create_series("Existing project", "")?;
    let actor = db.add_asset(project, "นที", "character", "actor.png")?;
    db.db.execute_batch(
        "DROP TRIGGER IF EXISTS voices_on_rename;
                         DROP TRIGGER IF EXISTS voices_on_delete;
                         DROP TABLE IF EXISTS character_voices;
                         PRAGMA user_version=10;",
    )?;
    drop(db);
    let mut db = Store::open(&path)?;
    let version: i64 = db
        .db
        .pragma_query_value(None, "user_version", |row| row.get(0))?;
    assert_eq!(version, 17);
    assert_eq!(db.assets(project)?[0].id, actor);
    assert!(db.character_voices(project)?.is_empty());
    db.bind_voice(project, actor, Some(A))?;
    drop(db);
    let mut db = Store::open(&path)?;
    assert_eq!(db.character_voice(project, actor)?, ("นที".into(), A.into()));
    db.delete_project_item(DeleteKind::Film, project, "delete-project", |_| Ok(()))?;
    assert!(!db.voice_in_use(A)?);
    drop(db);
    std::fs::remove_file(path)?;
    Ok(())
}
