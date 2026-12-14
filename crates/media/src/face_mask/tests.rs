// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

fn shape() -> FaceMaskFrame {
    FaceMaskFrame {
        rect: [12, 16, 40, 32],
        strength: 190,
    }
}

#[test]
fn no_bleed_and_soft_edges_with_original_peak() {
    let size = Raster::new(64, 64, false).unwrap();
    let pixels = size.draw(Some(shape())).unwrap();
    assert_eq!(pixels[32 * 64 + 32], 190);
    assert!(pixels.iter().any(|&v| v > 0 && v < 190));
    for (pos, &v) in pixels.iter().enumerate() {
        if !(12..52).contains(&(pos % 64)) || !(16..48).contains(&(pos / 64)) {
            assert_eq!(v, 0);
        }
    }
    assert!(size.draw(None).unwrap().iter().all(|&v| v == 0));
    let zero = FaceMaskFrame {
        strength: 0,
        ..shape()
    };
    assert_eq!(size.draw(Some(zero)).unwrap(), size.draw(None).unwrap());
}

#[test]
fn rejects_invalid_geometry_and_scales_video_only() {
    assert!(Raster::new(0, 100, false).is_err());
    assert!(Raster::new(4801, 100, true).is_err());
    let video = Raster::new(1080, 1920, false).unwrap();
    assert_eq!((video.width, video.height), (540, 960));
    let still = Raster::new(1920, 1080, true).unwrap();
    assert_eq!((still.width, still.height), (1920, 1080));
    for rect in [[0, 0, 0, 20], [u32::MAX, 0, 10, 10], [1080, 1920, 20, 20]] {
        assert!(
            video
                .draw(Some(FaceMaskFrame {
                    rect,
                    strength: 255
                }))
                .is_err()
        );
    }
    let output = video.draw(Some(shape())).unwrap();
    assert_eq!(output[16 * 540 + 16], 190);
    assert_eq!(output[16 * 540 + 26], 0);
}

#[test]
fn still_png_preserves_dimensions_and_failed_sequence_cleans_up() -> Result<()> {
    let media = Media {
        ffmpeg: PathBuf::new(),
        ffprobe: PathBuf::new(),
    };
    let work = tempfile::tempdir()?;
    let mask = media.write_face_mask(work.path(), 64, 64, &[Some(shape())], true)?;
    let mut png = png::Decoder::new(std::io::BufReader::new(File::open(&mask)?)).read_info()?;
    let mut pixels = vec![0; 64 * 64];
    let info = png.next_frame(&mut pixels)?;
    assert_eq!((info.width, info.height), (64, 64));
    assert_eq!(pixels[32 * 64 + 32], 190);
    for (frames, still) in [
        (vec![], false),
        (vec![None; 2], true),
        (vec![None; MAX_REPAIR_FRAMES as usize + 1], false),
        (
            vec![
                Some(shape()),
                Some(FaceMaskFrame {
                    rect: [0, 0, 200, 10],
                    strength: 255,
                }),
            ],
            false,
        ),
    ] {
        assert!(
            media
                .write_face_mask(work.path(), 64, 64, &frames, still)
                .is_err()
        );
    }
    assert_eq!(fs::read_dir(work.path())?.count(), 1);
    Ok(())
}

#[test]
#[ignore = "explicit CPU FFmpeg and scratch directory required"]
fn cpu_video_is_lossless_24fps_with_black_inactive_frames() -> Result<()> {
    let media = Media::new(
        std::env::var("INGOD_TEST_FFMPEG")?.into(),
        std::env::var("INGOD_TEST_FFPROBE")?.into(),
    )?;
    let work = tempfile::tempdir_in(std::env::var("INGOD_TEST_WORK")?)?;
    let frames = [
        None,
        Some(shape()),
        None,
        Some(FaceMaskFrame {
            strength: 255,
            ..shape()
        }),
        None,
    ];
    let output = media.write_face_mask(work.path(), 64, 64, &frames, false)?;
    let probe = media.probe(&output, work.path())?;
    assert_eq!(probe.frames, Some(frames.len() as u32));
    assert_eq!(probe.fps, Some(24.0));
    assert!(!probe.audio);
    let mut cmd = media.ffmpeg(work.path(), "check");
    cmd.args(["-hwaccel", "none", "-i"]).arg(&output).args([
        "-f", "rawvideo", "-pix_fmt", "gray", "-threads", "1", "pipe:1",
    ]);
    let raw = ingod_process::capture(&mut cmd, Duration::from_secs(20), 5 * 64 * 64)?;
    assert_eq!(raw.len(), 5 * 64 * 64);
    let raster = Raster::new(64, 64, false)?;
    for (image, frame) in raw.as_chunks::<{ 64 * 64 }>().0.iter().zip(frames) {
        let expected = raster.draw(frame)?;
        assert_eq!(
            image
                .iter()
                .zip(expected)
                .filter(|(a, b)| **a != *b)
                .count(),
            0
        );
    }
    assert!(fs::read_dir(work.path())?.all(|e| !e.unwrap().path().is_dir()));
    Ok(())
}

#[test]
fn canvas_uses_video_duration_and_bounded_real_frames() {
    let clip = Probe {
        rotation: 0,
        video_start: 0.6,
        video_end: 60.642,
        frames: None,
        fps: Some(24.),
        width: 1280,
        height: 720,
        video: true,
        audio: false,
        seconds: 60.642,
        audio_start: 0.,
        audio_end: 0.,
    };
    assert_eq!(clip.repair_frames().unwrap(), 1441);
    assert_eq!(
        Probe {
            frames: Some(1450),
            ..clip.clone()
        }
        .repair_frames()
        .unwrap(),
        1450
    );
    assert!(
        Probe {
            frames: Some(1451),
            ..clip.clone()
        }
        .repair_frames()
        .is_err()
    );
    assert!(
        Probe {
            video_end: 61.,
            ..clip.clone()
        }
        .repair_frames()
        .is_err()
    );
    assert!(
        Probe {
            fps: Some(30.),
            ..clip
        }
        .repair_frames()
        .is_err()
    );
}
