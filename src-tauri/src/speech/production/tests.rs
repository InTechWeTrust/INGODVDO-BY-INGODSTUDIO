// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[test]
fn voice_catalog_follows_project_identity_across_asset_versions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let master = "1b25ff3f-78ac-4670-b6e2-1ef5e75bd1e8";
    let (project, latest, other) = desktop.db(|store| {
        let project = store.create_series("A", "")?;
        let other = store.create_series("B", "")?;
        let old = store.add_asset(project, "Mira", "character", "first.png")?;
        store.add_asset(project, "Mira", "prop", "prop.png")?;
        store.add_asset(other, "Mira", "character", "other.png")?;
        store.bind_voice(project, old, Some(master))?;
        let latest = store.add_asset(project, "Mira", "character", "next.png")?;
        assert_eq!(store.character_voices(project)?.len(), 2);
        Ok((project, latest, other))
    })?;
    assert_eq!(
        inventory(&desktop, project)?["actors"],
        json!([{"id":latest,"title":"Mira","master":master}])
    );
    assert_eq!(inventory(&desktop, other)?["actors"], json!([]));
    desktop.db(|store| store.bind_voice(project, latest, None))?;
    assert_eq!(inventory(&desktop, project)?["actors"], json!([]));
    Ok(())
}

#[test]
fn scratch_is_removed_after_success_or_failure_and_does_not_touch_siblings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let sibling = desktop.work("cache")?.join("other.wav");
    fs::write(&sibling, b"keep")?;
    for fail in [false, true] {
        let mut path = PathBuf::new();
        let outcome = (|| -> Result<()> {
            let workspace = scratch(&desktop)?;
            path = workspace.path().to_owned();
            fs::write(path.join("mix.wav"), b"temporary")?;
            ensure!(!fail, "simulated worker error");
            Ok(())
        })();
        assert_eq!(outcome.is_err(), fail);
        assert!(!path.exists());
        assert_eq!(fs::read(&sibling)?, b"keep");
    }
    Ok(())
}

#[test]
fn long_asr_keeps_the_complete_transcript_and_level_without_false_scores() -> Result<()> {
    let long = "ก".repeat(4500);
    let score = comparison::align("ก", &long)?;
    assert_eq!(score.changes, 4499);
    assert_eq!(score.lines[0].heard, long);
    let huge = "เสียง".repeat(4500);
    let evidence = json!({"text":huge,"language":"th","rms_dbfs":-35.0});
    let report = comparison::report(14, "บท", &evidence)?;
    assert_eq!(report["take"], 14);
    assert_eq!(report["transcript"], huge);
    assert_eq!(report["rms_dbfs"], -35.0);
    assert!(report["comparison"].is_null());
    Ok(())
}

#[test]
fn compares_spoken_characters_without_discarding_thai_marks() -> Result<()> {
    let exact = comparison::align("เปิดประตู!\nHello, everyone.", "เปิด ประตู hello everyone")?;
    assert_eq!(exact.changes, 0);
    assert_eq!(exact.similarity, 100);
    let lost = comparison::align("ผมกลับมาแล้ว\nสวัสดี", "ผมกลับมาแล้ว")?;
    assert_eq!(lost.lines[0].changes, 0);
    assert!(lost.lines[1].changes > 0);
    assert_eq!(lost.lines[1].heard, "");
    assert_eq!(comparison::align("ม้า", "มา")?.changes, 1);
    assert_eq!(comparison::align("hello", "hello extra")?.changes, 5);
    assert!(comparison::align("!!!", "hello").is_err());
    assert!(comparison::align(&"x".repeat(4097), "test").is_err());
    assert_eq!(comparison::extract("x <d>One</d> a <d>สอง</d>"), "One\nสอง");
    Ok(())
}

#[test]
fn storyboard_uses_dialogue_in_shot_order_instead_of_the_inactive_prompt() -> Result<()> {
    let spec: ingod_contracts::RenderSpec = serde_json::from_value(json!({
        "prompt":"<d>Unused</d>","options":{"storyboard":[
            {"prompt":"Person <d>First</d>","seconds":3},
            {"prompt":"<d>Second</d>","seconds":2}
        ]}
    }))?;
    assert_eq!(comparison::script_for(&spec), "First\nSecond");
    let silent = comparison::align("hello world", "")?;
    assert_eq!(silent.similarity, 0);
    assert_eq!(silent.changes, 10);
    Ok(())
}

#[test]
fn rejects_wrong_project_and_stale_voice_before_synthesis() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let d = Desktop::open(dir.path().to_owned())?;
    let (a, b, actor) = d.db(|s| {
        let a = s.create_series("A", "")?;
        let b = s.create_series("B", "")?;
        let actor = s.add_asset(a, "Mira", "character", "a.png")?;
        s.bind_voice(a, actor, Some("1b25ff3f-78ac-4670-b6e2-1ef5e75bd1e8"))?;
        Ok((a, b, actor))
    })?;
    let line = Line {
        actor,
        master: "different".into(),
        text: "Hi".into(),
        emotion: Emotion::Joy,
        gap_ms: 50,
    };
    assert!(prepare(&d, b, std::slice::from_ref(&line)).is_err());
    assert!(prepare(&d, a, &[line]).is_err());
    assert!(prepare(&d, a, &[]).is_err());
    assert!(
        serde_json::from_value::<Line>(
            json!({"actor":actor,"master":"x","text":"hi","emotion":"unknown","gap_ms":0})
        )
        .is_err()
    );
    assert_eq!(Emotion::Joy.direction(), "cheerful, smiling");
    Ok(())
}

#[test]
fn model_must_match_the_known_three_mask_graph() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("bandit-v2-multi.onnx");
    fs::write(&path, b"wrong shape")?;
    assert!(crate::model_layout::verify_stems(&path).is_err());
    Ok(())
}

#[test]
#[ignore = "requires explicit CPU speech Python, Bandit v2 multi and FFmpeg paths"]
fn separates_generated_audio_to_three_new_project_assets() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let d = Desktop::open(dir.path().to_owned())?;
    let mut settings = d.settings()?;
    settings.speech.python = std::env::var("INGOD_TEST_SOUND_PYTHON")?;
    settings.ffmpeg_binary = std::env::var("INGOD_TEST_FFMPEG")?;
    settings.ffprobe_binary = std::env::var("INGOD_TEST_FFPROBE")?;
    settings.speech.stems_model = std::env::var("INGOD_TEST_BANDIT")?;
    let project = d.db(|db| {
        db.save_settings(&settings)?;
        db.create_series("Bandit CPU fixture", "")
    })?;
    let source = dir.path().join("test.wav");
    let status = Command::new(&settings.ffmpeg_binary)
        .args([
            "-nostdin",
            "-n",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=220:sample_rate=48000:duration=1",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&source)
        .status()?;
    ensure!(status.success(), "fixture generation failed");
    let results = stems::split(&d, project, None, source.to_str())?;
    assert_eq!(results.len(), 3);
    assert_eq!(d.db(|s| s.assets(project))?.len(), 3);
    for ((label, path), expected) in results.iter().zip(["Speech", "Music", "SFX"]) {
        assert_eq!(label, expected);
        let wav = d.series_media(project, path)?;
        let probe = crate::desktop::media(&settings)?.probe(&wav, &d.work("cache")?)?;
        assert!(probe.audio && (probe.seconds - 1.0).abs() < 1e-4);
    }
    Ok(())
}

#[test]
#[ignore = "explicit CPU Python, VoxCPM2, Whisper and FFmpeg paths, generates two synthetic voices"]
fn master_to_project_mix_to_take_verification_on_cpu() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let mut settings = desktop.settings()?;
    settings.export_folder = dir.path().to_string_lossy().into_owned();
    settings.speech.python = std::env::var("INGOD_TEST_SOUND_PYTHON")?;
    settings.speech.tts_model = std::env::var("INGOD_TEST_VOXCPM2")?;
    settings.speech.asr_model = std::env::var("INGOD_TEST_WHISPER")?;
    settings.ffmpeg_binary = std::env::var("INGOD_TEST_FFMPEG")?;
    let (project, episode) = desktop.db(|db| {
        db.save_settings(&settings)?;
        db.create_workspace("Test project", "One")
    })?;
    let mut lines = Vec::new();
    for (name, style, phrase, text, emotion) in [
        (
            "A",
            "soft female voice",
            "It is a lovely day.",
            "What a beautiful day.",
            Emotion::Joy,
        ),
        (
            "B",
            "adult male, deep",
            "I brought a camera.",
            "Let us take a photo.",
            Emotion::Calm,
        ),
    ] {
        let voice = create_master(&desktop, name, style, phrase, SpeechDevice::Cpu)?;
        let actor = desktop.db(|db| {
            let id = db.add_asset(project, name, "character", "actor.png")?;
            db.bind_voice(project, id, Some(&voice.id))?;
            Ok(id)
        })?;
        lines.push(Line {
            actor,
            master: voice.id,
            text: text.into(),
            emotion,
            gap_ms: if name == "B" { 300 } else { 0 },
        });
    }
    let audio = batch(&desktop, project, &lines)?;
    assert_eq!(audio.len(), 3);
    let video = desktop.work("runs")?.join("mix.mp4");
    let status = Command::new(&settings.ffmpeg_binary)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "lavfi",
            "-i",
            "color=c=gray:s=320x256:r=24",
            "-i",
        ])
        .arg(&audio[0].1)
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(&video)
        .status()?;
    ensure!(status.success(), "fixture generation failed");
    let spec = ingod_contracts::RenderSpec {
        prompt: "<d>What a beautiful day.</d> <d>Let us take a photo.</d>".into(),
        ..Default::default()
    };
    let id = desktop.db(|db| {
        let id = db.import_studio_take(
            episode,
            "Test",
            &spec,
            ingod_project::ImportedTake {
                artifact: &video.to_string_lossy(),
                preview: &video.to_string_lossy(),
                duration: 5.,
                tail: None,
            },
        )?;
        db.job(id)?.take_id.context("Missing take")
    })?;
    let project_data = inventory(&desktop, project)?;
    assert_eq!(project_data["actors"].as_array().unwrap().len(), 2);
    let script = project_data["takes"][0]["script"].as_str().unwrap();
    assert_eq!(script, "What a beautiful day.\nLet us take a photo.");
    assert!(take_file(&desktop, project + 1, id).is_err());
    let before = desktop.db(|db| db.take(id))?;
    let report = comparison::check(&desktop, project, id, script, Some("en".into()))?;
    println!("Synthetic dialogue fixture {report}");
    assert!(report["comparison"]["similarity"].as_u64().unwrap() >= 50);
    assert_eq!(report["comparison"]["lines"].as_array().unwrap().len(), 2);
    assert_eq!(before.review, desktop.db(|db| db.take(id))?.review);
    Ok(())
}
