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

fn color_tags(ffprobe: &Path, path: &Path) -> String {
    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=color_space,color_primaries,color_transfer,color_range",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Pure green as Tela 0.5.23 writes it (BT.709, tagged) and as older Tela wrote it (BT.601,
/// untagged): the crop keeps the tags, and the episode shows both clips as the same green.
#[test]
#[ignore = "requires explicit FFmpeg, FFprobe and test workspace paths"]
fn crop_and_episode_keep_bt709_and_convert_untagged_takes() {
    let ffmpeg = configured("INGOD_TEST_FFMPEG");
    let ffprobe = configured("INGOD_TEST_FFPROBE");
    let work = configured("INGOD_TEST_WORK").join(format!("bt709-{}", std::process::id()));
    fs::create_dir_all(&work).unwrap();
    let tagged = work.join("tela-0.5.23.mp4");
    let untagged = work.join("tela-0.5.20.mp4");
    for (path, bt709) in [(&tagged, true), (&untagged, false)] {
        let mut cmd = Command::new(&ffmpeg);
        cmd.args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", "color=c=0x00FF00:s=352x256:r=24:d=2,format=rgb24", "-vf"]);
        if bt709 {
            cmd.arg("scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv")
                .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]);
        } else {
            cmd.arg("format=yuv420p");
        }
        assert!(cmd.args(["-c:v", "libx264", "-crf", "16"]).arg(path).status().unwrap().success());
    }
    assert_eq!(color_tags(&ffprobe, &tagged), "tv,bt709,bt709,bt709");
    assert!(!color_tags(&ffprobe, &untagged).contains("bt709"));
    let media = Media::new(ffmpeg.clone(), ffprobe.clone()).unwrap();
    assert!(media.tagged_bt709(&tagged, &work).unwrap());
    assert!(!media.tagged_bt709(&untagged, &work).unwrap());

    media
        .crop_alignment(&tagged, &work, (320, 256), Some((16, ingod_contracts::PixelFormat::Yuv420p)), || Ok(false))
        .unwrap();
    assert_eq!(color_tags(&ffprobe, &tagged), "tv,bt709,bt709,bt709");
    let green = |rgb: [u8; 3]| rgb[0] < 12 && rgb[1] > 240 && rgb[2] < 12;
    assert!(green(pixel(&ffmpeg, &tagged, "1.0", 100, 100)), "{:?}", pixel(&ffmpeg, &tagged, "1.0", 100, 100));

    let plain = |file: &Path, start: f64| Clip { trim: 0.0, duration: 1.0, speed: 1.0, fade: 0.0, ..clip(file, start, 0) };
    for grade in ["none", "kdrama"] {
        let timeline = Timeline {
            revision: 0,
            grade: grade.into(),
            width: 320,
            height: 256,
            clips: vec![plain(&tagged, 0.0), plain(&untagged, 1.0)],
            subtitles: None,
        };
        let episode = media.export(&timeline, &work).unwrap();
        assert_eq!(color_tags(&ffprobe, &episode), "tv,bt709,bt709,bt709", "{grade}");
        let first = pixel(&ffmpeg, &episode, "0.5", 100, 100);
        let second = pixel(&ffmpeg, &episode, "1.5", 100, 100);
        println!("{grade}: Tela 0.5.23 clip {first:?} · older clip {second:?}");
        if grade == "none" {
            assert!(green(first) && green(second), "{first:?} {second:?}");
        }
        assert!(first.iter().zip(second).all(|(a, b)| a.abs_diff(b) <= 4), "{first:?} {second:?}");
        fs::rename(&episode, work.join(format!("episode-{grade}.mp4"))).unwrap();
    }
    let _ = fs::remove_dir_all(&work);
}

/// Clip lengths come rounded to a microsecond, so a clip's start can lie a hair past the frame it
/// belongs on. The frame there was black: one flash at some cuts of an episode.
#[test]
#[ignore = "requires explicit FFmpeg, FFprobe and test workspace paths"]
fn every_frame_of_an_episode_is_the_next_frame_of_its_clips() {
    let ffmpeg = configured("INGOD_TEST_FFMPEG");
    let work = configured("INGOD_TEST_WORK").join(format!("cuts-{}", std::process::id()));
    fs::create_dir_all(&work).unwrap();
    let take = |frames: usize| {
        let path = work.join(format!("take-{frames}.mp4"));
        // Frame n is grey 40 + 2n.
        let picture = format!("color=c=black:s=320x256:r=24,format=yuv420p,geq=lum='40+2*N':cb=128:cr=128,trim=end_frame={frames}");
        let mut cmd = Command::new(&ffmpeg);
        cmd.args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"]).arg(picture);
        assert!(cmd.args(["-c:v", "libx264", "-crf", "4"]).arg(&path).status().unwrap().success());
        (path, frames, (frames as f64 / 24.0 * 1e6).round() / 1e6)
    };
    let (short, long) = (take(73), take(90));
    let (mut start, mut clips, mut expected) = (0.0, Vec::new(), Vec::new());
    for i in 0..24 {
        let (file, frames, duration) = if i % 3 == 0 { &long } else { &short };
        clips.push(Clip { trim: 0.0, duration: *duration, speed: 1.0, fade: 0.0, ..clip(file, start, 0) });
        start += duration;
        expected.extend((0..*frames).map(|n| 40 + 2 * n as i32));
    }
    let timeline = Timeline { revision: 0, grade: "none".into(), width: 320, height: 256, clips, subtitles: None };
    let episode = Media::new(ffmpeg.clone(), configured("INGOD_TEST_FFPROBE")).unwrap().export(&timeline, &work).unwrap();
    let pictures = Command::new(&ffmpeg)
        .args(["-v", "error", "-i"]).arg(&episode)
        .args(["-vf", "crop=2:2:100:100,extractplanes=y,crop=1:1:0:0", "-fps_mode", "passthrough", "-f", "rawvideo", "-"])
        .output().unwrap().stdout;
    let wrong: Vec<_> = expected.iter().zip(&pictures).enumerate()
        .filter(|(_, (want, got))| (**want - i32::from(**got)).abs() > 1)
        .map(|(n, (want, got))| (n, *want, *got)).collect();
    assert!(wrong.is_empty(), "(frame, wanted, got) {wrong:?}");
    assert_eq!(pictures.len(), expected.len());
    let _ = fs::remove_dir_all(&work);
}
