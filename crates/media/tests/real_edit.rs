// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use ingod_media::{Clip, Kind, Media, Timeline};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn configured(name: &str) -> PathBuf {
    PathBuf::from(env::var_os(name).unwrap_or_else(|| panic!("Set {name}")))
}

fn fixture(ffmpeg: &Path, output: &Path, color: &str, audio: bool) {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-v", "error", "-nostdin", "-n", "-f", "lavfi", "-i"])
        .arg(format!("color=c={color}:s=320x256:r=24:d=3"));
    if audio {
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=3",
            "-c:a",
            "aac",
        ]);
    }
    let status = cmd
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(output)
        .status()
        .unwrap();
    assert!(status.success());
}

fn clip(file: &Path, start: f64, track: u8) -> Clip {
    Clip {
        file: file.to_string_lossy().into(),
        kind: Kind::Video,
        track,
        start,
        trim: 0.25,
        duration: 1.5,
        speed: 1.25,
        volume: 1.0,
        fade: 0.15,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    }
}

fn pixel(ffmpeg: &Path, path: &Path, time: &str, x: u16, y: u16) -> [u8; 3] {
    let output = Command::new(ffmpeg)
        .args(["-v", "error", "-ss", time, "-i"])
        .arg(path)
        .arg("-vf")
        .arg(format!("crop=2:2:{x}:{y},format=rgb24"))
        .args(["-frames:v", "1", "-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(output.status.success());
    output.stdout[..3].try_into().unwrap()
}

#[test]
#[ignore = "requires explicit FFmpeg, FFprobe and test workspace paths"]
fn edits_two_tracks_and_proves_tail_subtitles_audio_and_pixels() {
    let ffmpeg = configured("INGOD_TEST_FFMPEG");
    let ffprobe = configured("INGOD_TEST_FFPROBE");
    let root = configured("INGOD_TEST_WORK");
    let work = root.join(format!(
        "สื่อไทย-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&work).unwrap();
    let first = work.join("a.mp4");
    let second = work.join("b.mp4");
    fixture(&ffmpeg, &first, "blue", true);
    fixture(&ffmpeg, &second, "red", false);
    let media = Media::new(ffmpeg.clone(), ffprobe.clone()).unwrap();
    assert!(media.probe(&first, &work).unwrap().audio);
    assert!(!media.probe(&second, &work).unwrap().audio);
    let overlay = Clip {
        duration: 0.75,
        x: 40,
        y: 40,
        width: 120,
        height: 96,
        volume: 0.0,
        ..clip(&second, 0.5, 1)
    };
    let timeline = Timeline {
        revision: 0,
        grade: "kdrama-half".into(),
        width: 320,
        height: 256,
        clips: vec![clip(&first, 0.0, 0), clip(&second, 1.5, 0), overlay],
        subtitles: Some(
            "1\n00:00:00,000 --> 00:00:01,500\nทดสอบ\n\n2\n00:00:01,500 --> 00:00:03,000\nตอนจบ\n"
                .into(),
        ),
    };
    let output = media.export(&timeline, &work).unwrap();
    let actual = media.probe(&output, &work).unwrap();
    assert!(
        (actual.seconds - 3.0).abs() < 0.15,
        "got {} seconds",
        actual.seconds
    );
    assert!(actual.video && actual.audio);
    assert_eq!((actual.width, actual.height), (320, 256));
    let baseline = pixel(&ffmpeg, &output, "0.2", 10, 10);
    let overlay_pixel = pixel(&ffmpeg, &output, "0.8", 70, 70);
    let outside = pixel(&ffmpeg, &output, "0.8", 10, 10);
    let ending = pixel(&ffmpeg, &output, "2.1", 10, 10);
    assert!(baseline[2] > 200 && outside[2] > 200);
    assert!(overlay_pixel[0] > 200 && ending[0] > 200);
    let (preview, tail) = media.previews(&output, &work, false).unwrap();
    assert!(preview.metadata().unwrap().len() > 0);
    assert!(tail.unwrap().metadata().unwrap().len() > 0);
    let subtitle = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "s",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&subtitle.stdout).trim(), "mov_text");
    println!(
        "Export: {} · {}x{} · {:.3}s · audio=true · subtitle=mov_text · overlay and tail checked",
        output.display(),
        actual.width,
        actual.height,
        actual.seconds
    );
}
