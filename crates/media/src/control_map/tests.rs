// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
#[test]
fn bad_models_and_out_of_bounds_inputs_are_rejected() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let pack = temp.path().join("bad.onnx");
    fs::write(&pack, b"not a model")?;
    assert!(verify_pose(&pack).is_err());
    assert!(verify_pose(Path::new("../missing")).is_err());
    assert!(ControlMap::Edges(0).plan(64, 64, None).is_err());
    assert!(ControlMap::Edges(101).plan(64, 64, None).is_err());
    assert!(ControlMap::Edges(30).plan(8192, 8192, None).is_err());
    assert!(ControlMap::Edges(30).plan(640, 480, Some(90.)).is_err());
    assert!(
        ControlMap::Edges(30)
            .plan(640, 480, Some(f64::NAN))
            .is_err()
    );
    assert_eq!(
        ControlMap::Edges(20).plan(1920, 1080, Some(2.))?,
        (1280, 720, 48)
    );
    assert_eq!(ControlMap::Edges(20).plan(721, 1281, None)?, (720, 1280, 1));
    Ok(())
}
#[test]
#[ignore = "requires software FFmpeg and FFprobe"]
fn edges_preserve_timing_and_input_and_drop_sound() -> Result<()> {
    let media = Media::new(
        std::env::var("INGOD_TEST_FFMPEG")?.into(),
        std::env::var("INGOD_TEST_FFPROBE")?.into(),
    )?;
    for still in [true, false] {
        let dir = tempfile::tempdir()?;
        let work = dir.path();
        let input = work.join(if still { "frame.png" } else { "source.mp4" });
        let mut create = media.ffmpeg(work, "test");
        create.args(["-f", "lavfi", "-i", "testsrc2=s=320x240:r=30:d=2"]);
        if still {
            create.args(["-frames:v", "1", "-update", "1"]);
        } else {
            create.args([
                "-f", "lavfi", "-i", "sine=d=2", "-c:v", "libx264", "-threads", "2",
            ]);
        }
        ensure!(create.arg(&input).status()?.success(), "fixture failed");
        let original = fs::read(&input)?;
        let output = media.control_map(&input, work, ControlMap::Edges(18))?;
        let result = media.probe(&output, work)?;
        assert_eq!(
            (result.width, result.height, result.audio),
            (320, 240, false)
        );
        assert_eq!(fs::read(&input)?, original);
        assert_ne!(fs::read(&output)?, original);
        if still {
            verify_png(&output)?;
        } else {
            assert_eq!(result.frames, Some(48));
            assert_eq!(result.fps, Some(24.));
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires FFmpeg and FFprobe"]
fn rotation_and_longer_audio_track_follow_visible_picture() -> Result<()> {
    let media = Media::new(
        std::env::var("INGOD_TEST_FFMPEG")?.into(),
        std::env::var("INGOD_TEST_FFPROBE")?.into(),
    )?;
    let t = tempfile::tempdir()?;
    let work = t.path();
    let mp4 = work.join("source.mp4");
    let mut cmd = media.ffmpeg(work, "test");
    ensure!(
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=24:d=2",
            "-c:v",
            "libx264",
            "-threads",
            "2"
        ])
        .arg(&mp4)
        .status()?
        .success(),
        "test source"
    );
    for rotated in [true, false] {
        let folder = tempfile::tempdir_in(work)?;
        let file = work.join(if rotated { "portrait.mov" } else { "extra.mkv" });
        let mut cmd = media.ffmpeg(work, "test");
        if rotated {
            cmd.args(["-display_rotation:v:0", "90"]);
        }
        cmd.arg("-i").arg(&mp4);
        if !rotated {
            cmd.args(["-f", "lavfi", "-i", "sine=d=2.3", "-c:a", "pcm_s16le"]);
        }
        ensure!(
            cmd.args(["-c:v", "copy"]).arg(&file).status()?.success(),
            "remux failed"
        );
        let out = media.control_map(&file, folder.path(), ControlMap::Edges(10))?;
        let result = media.probe(&out, work)?;
        assert_eq!(
            (result.width, result.height),
            if rotated { (180, 320) } else { (320, 180) }
        );
        assert_eq!(result.frames, Some(48));
    }
    Ok(())
}
