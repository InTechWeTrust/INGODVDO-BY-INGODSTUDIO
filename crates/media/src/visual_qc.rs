// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use ingod_contracts::{VisualFinding, VisualIssue};
use std::io::Seek;

const PIXELS: usize = 96 * 54;
pub(super) const MAX_SAMPLES: usize = 242;
const MIN_STATIC_MS: u32 = 1_500;

impl Media {
    /// Downsample in one software decode pass. Omit video timing for a still.
    pub fn visual_qc(
        &self,
        input: &Path,
        work: &Path,
        video: Option<&Probe>,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<VisualReport> {
        let (duration, offset_ms) = video_timing(video)?;
        let step = sample_interval_ms(duration)?;
        let raw = self.sample_frames(input, work, step, cancelled)?;
        let mut pixels = Vec::new();
        raw.take((MAX_SAMPLES * PIXELS + 1) as u64)
            .read_to_end(&mut pixels)?;
        let mut report = analyze(&pixels, step)?;
        // Round-up sampling must cover the video, with less than one interval of overhang.
        // Allow a millisecond for decimal timestamps in container metadata.
        let overhang = f64::from(report.samples * step) - duration * 1000.0;
        ensure!(
            step == 0 || (-1.0..f64::from(step) + 1.0).contains(&overhang),
            "Clip check sample coverage differs from the reported duration"
        );
        for finding in &mut report.findings {
            finding.start_ms += offset_ms;
            finding.end_ms += offset_ms;
        }
        Ok(report)
    }

    pub(super) fn sample_frames(
        &self,
        input: &Path,
        work: &Path,
        step: u32,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<File> {
        let mut raw = scratch(work, "visual-qc.raw")?;
        let mut cmd = self.ffmpeg(work, "visual-qc");
        let scale = "scale=96:54:flags=area,format=gray";
        let fps = if step == 0 {
            String::new()
        } else {
            // Sample from the first video PTS, not the start of an earlier audio stream.
            format!("setpts=PTS-STARTPTS,fps=1000/{step}:round=up,")
        };
        let limit = if step == 0 { 1 } else { MAX_SAMPLES };
        cmd.args([
            "-protocol_whitelist",
            "file,pipe",
            "-hwaccel",
            "none",
            "-threads",
            "2",
            "-i",
        ])
        .arg(input)
        .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf"])
        .arg(format!("{fps}{scale}"))
        .arg("-frames:v")
        .arg(limit.to_string())
        .args([
            "-fps_mode",
            "passthrough",
            "-threads",
            "1",
            "-c:v",
            "rawvideo",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdout(raw.try_clone()?);
        execute(&mut cmd, work, "visual-qc", 120, cancelled)?;
        drop(cmd);
        raw.rewind()?;
        Ok(raw)
    }
}

pub(super) fn video_timing(video: Option<&Probe>) -> Result<(f64, u32)> {
    let Some(probe) = video else {
        return Ok((0.0, 0));
    };
    ensure!(
        probe.video
            && (0.0..probe.video_end).contains(&probe.video_start)
            && probe.video_end <= 3600.0,
        "Invalid video timestamp range for the clip check"
    );
    Ok((
        probe.video_end - probe.video_start,
        (probe.video_start * 1000.0).round() as u32,
    ))
}

pub(super) fn scratch(work: &Path, name: &str) -> Result<File> {
    let path = work.join(name);
    let mut options = File::options();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
        options.custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
    }
    let file = options.open(&path)?;
    #[cfg(unix)]
    fs::remove_file(path)?;
    Ok(file)
}

pub(super) fn sample_interval_ms(duration: f64) -> Result<u32> {
    ensure!(
        (0.0..=3600.0).contains(&duration),
        "Invalid duration for the clip check"
    );
    // Four samples per second for standard Tela clips, proportionally fewer on long imports.
    Ok((duration / 60.301).ceil() as u32 * 250)
}

fn analyze(pixels: &[u8], step: u32) -> Result<VisualReport> {
    let (frames, remainder) = pixels.as_chunks::<PIXELS>();
    let count = frames.len();
    ensure!(
        (1..=MAX_SAMPLES).contains(&count) && remainder.is_empty() && (step != 0 || count == 1),
        "Missing or incomplete clip check frames"
    );
    let mut findings = Vec::new();
    let mut start = 0;
    while start < frames.len() {
        let first = &frames[start];
        let kind = blank_frame(first);
        let mut end = start;
        while let Some(next) = frames.get(end + 1) {
            if kind != blank_frame(next) || (kind.is_none() && !near_identical(first, next)) {
                break;
            }
            end += 1;
        }
        let start_ms = start as u32 * step;
        let end_ms = end as u32 * step;
        if kind.is_some() || (end - start >= 2 && end_ms - start_ms >= MIN_STATIC_MS) {
            findings.push(VisualFinding {
                kind: kind.unwrap_or(VisualIssue::Static),
                start_ms,
                end_ms,
            });
        }
        start = end + 1;
    }
    Ok(VisualReport {
        samples: count as u32,
        interval_ms: step,
        findings,
    })
}

fn blank_frame(frame: &[u8]) -> Option<VisualIssue> {
    let mut dark = 0;
    let mut light = 0;
    let mut sum = 0.0;
    let mut squares = 0.0;
    for &value in frame {
        dark += usize::from(value <= 8);
        light += usize::from(value >= 247);
        let luma = f64::from(value);
        sum += luma;
        squares += luma * luma;
    }
    let n = frame.len() as f64;
    let variance = squares / n - (sum / n).powi(2);
    if dark * 100 >= frame.len() * 99 {
        Some(VisualIssue::Black)
    } else if light * 100 >= frame.len() * 99 {
        Some(VisualIssue::White)
    } else if variance < 2.25 {
        Some(VisualIssue::Flat)
    } else {
        None
    }
}

// Compare against the start of the run to avoid counting slow pans as a single frozen frame.
fn near_identical(first: &[u8], other: &[u8]) -> bool {
    let mut total = 0;
    let mut changed = 0;
    for (a, b) in first.iter().zip(other) {
        let delta = usize::from(a.abs_diff(*b));
        total += delta;
        changed += usize::from(delta > 8);
    }
    total * 10 <= first.len() * 8 && changed * 100 <= first.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(shift: u8) -> Vec<u8> {
        (0..PIXELS).map(|i| (i as u8).wrapping_add(shift)).collect()
    }

    #[test]
    fn stills_are_not_freezes() {
        for (luma, kind) in [
            (1, VisualIssue::Black),
            (254, VisualIssue::White),
            (97, VisualIssue::Flat),
        ] {
            let report = analyze(&[luma; PIXELS], 0).unwrap();
            assert_eq!(report.samples, 1);
            assert_eq!(report.findings.len(), 1);
            assert_eq!(report.findings[0].kind, kind);
            assert_eq!(report.findings[0].start_ms, 0);
            assert!(report.has_warnings());
        }
        assert!(!analyze(&gradient(0), 0).unwrap().has_warnings());
    }

    #[test]
    fn detects_drops_and_sustained_freeze_at_expected_times() {
        let mut frames = vec![gradient(10), vec![0; PIXELS], vec![0; PIXELS], gradient(70)];
        frames.extend(std::iter::repeat_n(gradient(70), 6));
        frames.push(gradient(90));
        let report = analyze(&frames.concat(), 250).unwrap();
        assert_eq!(
            report.findings,
            vec![
                VisualFinding {
                    kind: VisualIssue::Black,
                    start_ms: 250,
                    end_ms: 500
                },
                VisualFinding {
                    kind: VisualIssue::Static,
                    start_ms: 750,
                    end_ms: 2250
                },
            ]
        );
        assert!(report.summary().contains("0.25"));
        assert!(report.summary().contains("2.25"));
    }

    #[test]
    fn short_pause_and_moving_images_are_not_flagged() {
        let frames = (0..10).map(|i| gradient((i / 4) * 20)).collect::<Vec<_>>();
        let report = analyze(&frames.concat(), 250).unwrap();
        assert!(!report.has_warnings());
        assert_eq!(report.samples, 10);
        assert!(!report.summary().contains("passed"));
    }

    #[test]
    fn evidence_round_trips_but_review_note_is_bounded() {
        let frames = (0..9)
            .map(|index| vec![if index % 2 == 0 { 0 } else { 255 }; PIXELS])
            .collect::<Vec<_>>();
        let report = analyze(&frames.concat(), 250).unwrap();
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["findings"][1]["kind"], "white");
        assert_eq!(value["findings"][1]["start_ms"], 250);
        assert_eq!(
            serde_json::from_value::<VisualReport>(value).unwrap(),
            report
        );
        assert_eq!(report.findings.len(), 9);
        assert!(report.summary().contains("+3 more"));
    }

    #[test]
    fn rejects_invalid_or_incomplete_evidence() {
        assert!(analyze(&[], 250).is_err());
        assert!(analyze(&[0; PIXELS - 1], 250).is_err());
        assert!(analyze(&[0; PIXELS * 2], 0).is_err());
        assert!(sample_interval_ms(f64::NAN).is_err());
        assert!(sample_interval_ms(-1.0).is_err());
        assert_eq!(sample_interval_ms(0.0).unwrap(), 0);
        assert_eq!(sample_interval_ms(59.95).unwrap(), 250);
        assert_eq!(sample_interval_ms(120.0).unwrap(), 500);
    }

    #[test]
    #[ignore = "explicit CPU FFmpeg and scratch directory required"]
    fn audio_lead_in_does_not_shift_findings_or_break_coverage() -> anyhow::Result<()> {
        use std::{
            env,
            time::{SystemTime, UNIX_EPOCH},
        };
        let ffmpeg = PathBuf::from(env::var("INGOD_TEST_FFMPEG")?);
        let ffprobe = PathBuf::from(env::var("INGOD_TEST_FFPROBE")?);
        let media = Media::new(ffmpeg.clone(), ffprobe)?;
        let work = PathBuf::from(env::var("INGOD_TEST_WORK")?).join(format!(
            "offset-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir_all(&work)?;
        let clip = work.join("delayed.mp4");
        let status = Command::new(ffmpeg)
            .args([
                "-loglevel",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:d=4",
            ])
            .args([
                "-itsoffset",
                "0.60",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:r=25:s=160x90:d=3",
            ])
            .args(["-map", "1:v:0", "-map", "0:a:0", "-fps_mode", "passthrough"])
            .args([
                "-c:a", "aac", "-c:v", "libx264", "-threads", "1", "-pix_fmt", "yuv420p",
            ])
            .arg(&clip)
            .status()?;
        assert!(status.success());
        let probe = media.probe(&clip, &work)?;
        assert!((probe.video_end - 3.60).abs() < 0.001);
        let report = media.visual_qc(&clip, &work, Some(&probe), || Ok(false))?;
        assert_eq!(report.samples, 12);
        assert_eq!(report.findings[0].start_ms, 600);
        assert_eq!(report.findings[0].end_ms, 3350);
        let bad = Probe {
            video_end: 4.10,
            ..probe
        };
        assert!(
            media
                .visual_qc(&clip, &work, Some(&bad), || Ok(false))
                .is_err()
        );
        Ok(())
    }

    #[test]
    #[ignore = "explicit CPU FFmpeg and scratch directory required"]
    fn cpu_ffmpeg_samples_real_pixels() -> anyhow::Result<()> {
        use std::{
            env,
            time::{SystemTime, UNIX_EPOCH},
        };
        let ffmpeg = PathBuf::from(env::var("INGOD_TEST_FFMPEG")?);
        let ffprobe = PathBuf::from(env::var("INGOD_TEST_FFPROBE")?);
        let media = Media::new(ffmpeg.clone(), ffprobe)?;
        let root = PathBuf::from(env::var("INGOD_TEST_WORK")?).join(format!(
            "ตรวจภาพ-{}",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        for (name, filter, expected) in [
            ("black", "color=black", Some(VisualIssue::Black)),
            ("moving", "testsrc2=size=320x240", None),
            (
                "static",
                "smptebars=size=320x240",
                Some(VisualIssue::Static),
            ),
        ] {
            let work = root.join(name);
            fs::create_dir_all(&work)?;
            let clip = work.join("source.mp4");
            let status = Command::new(&ffmpeg)
                .args([
                    "-loglevel",
                    "error",
                    "-nostdin",
                    "-n",
                    "-f",
                    "lavfi",
                    "-i",
                    filter,
                ])
                .args([
                    "-t", "3", "-c:v", "libx264", "-threads", "1", "-pix_fmt", "yuv420p",
                ])
                .arg(&clip)
                .status()?;
            assert!(status.success());
            let probe = media.probe(&clip, &work)?;
            let report = media.visual_qc(&clip, &work, Some(&probe), || Ok(false))?;
            assert_eq!(report.samples, 12);
            assert_eq!(report.findings.first().map(|f| f.kind), expected);
            assert_eq!(report.findings.len(), usize::from(expected.is_some()));
            assert!(
                media
                    .visual_qc(&clip, &work, Some(&probe), || Ok(true))
                    .is_err()
            );
        }
        Ok(())
    }
}
