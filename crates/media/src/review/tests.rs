// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{ComparisonLayout, Media, Motion};
use anyhow::Result;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn binary(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).expect("Set the CPU fixture binary path"))
}

fn fixture(ffmpeg: &Path, path: &Path, source: &str, audio: bool) {
    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-loglevel",
        "error",
        "-nostdin",
        "-f",
        "lavfi",
        "-i",
        source,
    ]);
    if audio {
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=500:duration=1",
            "-c:a",
            "aac",
        ]);
    }
    assert!(
        cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-threads", "2"])
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

fn rgb(ffmpeg: &Path, path: &Path, point: &str) -> [u8; 3] {
    let bytes = Command::new(ffmpeg)
        .args(["-loglevel", "error", "-hwaccel", "none", "-i"])
        .arg(path)
        .args([
            "-vf",
            &format!("crop=8:8:{point},scale=1:1"),
            "-frames:v",
            "1",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .output()
        .unwrap();
    bytes.stdout.try_into().unwrap()
}

#[test]
#[ignore = "requires INGOD_TEST_FFMPEG and INGOD_TEST_FFPROBE"]
fn cpu_comparison_and_motion_preserve_sync_and_never_touch_inputs() -> Result<()> {
    let ffmpeg = binary("INGOD_TEST_FFMPEG");
    let media = Media::new(ffmpeg.clone(), binary("INGOD_TEST_FFPROBE"))?;
    let temp = tempfile::tempdir()?;
    let path = temp.path();
    let (a, b, c) = (
        path.join("a.mp4"),
        path.join("b.mp4"),
        path.join("moving.mp4"),
    );
    fixture(&ffmpeg, &a, "color=red:s=128x72:r=24:d=1", true);
    fixture(&ffmpeg, &b, "color=blue:s=96x96:r=30:d=0.6", false);
    fixture(&ffmpeg, &c, "testsrc2=s=128x72:r=24:d=1", true);
    let original = std::fs::read(&c)?;
    for (layout, listen, point) in [
        (ComparisonLayout::Horizontal, 0, "1440:260"),
        (ComparisonLayout::Vertical, 1, "480:800"),
    ] {
        let work = tempfile::tempdir_in(path)?;
        let result = media.compare_videos([&a, &b], layout, listen, work.path())?;
        assert_eq!(result, work.path().join("episode.mp4"));
        let probe = media.probe(&result, work.path())?;
        assert_eq!(probe.audio, listen == 0);
        assert!((probe.video_end - 0.60).abs() < 0.05);
        assert!(rgb(&ffmpeg, &result, "480:260")[0] > 200);
        assert!(rgb(&ffmpeg, &result, point)[2] > 200);
    }
    for (motion, duration) in [(Motion::Smooth, 1.0), (Motion::HalfSpeed, 2.0)] {
        let work = tempfile::tempdir_in(path)?;
        let result = media.interpolate(&c, motion, work.path())?;
        assert_eq!(result, work.path().join("episode.mp4"));
        let probe = media.probe(&result, work.path())?;
        assert_eq!(probe.fps, Some(60.0));
        assert_eq!(probe.frames, Some((duration * 60.0) as u32));
        assert!((probe.video_end - duration).abs() < 0.03);
        assert!((probe.audio_end - duration).abs() < 0.04);
    }
    assert_eq!(std::fs::read(&c)?, original);
    Ok(())
}
