// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[test]
fn invalid_sources_never_open_python_or_download() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let project = desktop.db(|db| db.create_series("Map test", ""))?;
    let file = pose_file(&desktop.settings()?)?;
    assert!(!file.exists());
    let bad = MapRequest {
        series: Some(project),
        episode: None,
        source: "../unknown.png".into(),
        map: MapType::Pose,
    };
    assert!(build(&desktop, bad).is_err());
    assert!(!file.exists());
    assert!(
        serde_json::from_value::<MapRequest>(
            serde_json::json!({"source":"x","map":{"kind":"exec"}})
        )
        .is_err()
    );
    Ok(())
}
#[test]
#[ignore = "needs CPU FFmpeg, FFprobe and the local test portrait"]
fn generated_map_is_saved_only_in_the_correct_project() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let mut settings = desktop.settings()?;
    settings.ffmpeg_binary = std::env::var("INGOD_TEST_FFMPEG")?;
    settings.ffprobe_binary = std::env::var("INGOD_TEST_FFPROBE")?;
    desktop.db(|s| s.save_settings(&settings))?;
    let (series, episode) = desktop.db(|s| s.studio_target(None))?;
    let other = desktop.db(|s| s.create_series("No access", ""))?;
    let id = copy_asset(
        &desktop,
        series,
        "portrait",
        "media",
        &std::env::var("INGOD_TEST_FACE_FIXTURE")?,
    )?;
    let source = desktop.db(|s| s.asset(id))?.path;
    let task = |project| MapRequest {
        source: source.clone(),
        series: Some(project),
        episode: Some(episode),
        map: MapType::Edges { threshold: 15 },
    };
    assert!(build(&desktop, task(other)).is_err());
    let out = build(&desktop, task(series))?;
    assert_ne!(out.id, id);
    assert!(desktop.series_media(series, &out.path)?.is_file());
    assert!(desktop.series_media(other, &out.path).is_err());
    assert!(desktop.series_media(series, &source)?.is_file());
    assert!(!pose_file(&settings)?.exists());
    Ok(())
}
