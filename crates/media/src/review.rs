// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

#[cfg(test)]
mod tests;
use super::{Media, Probe, execute};
use anyhow::{Result, ensure};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy)]
pub enum ComparisonLayout {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy)]
pub enum Motion {
    Smooth,
    HalfSpeed,
    /// The same speed at this many frames a second (48 or 60).
    Rate(u16),
}

impl Media {
    fn review_input(&self, path: &Path, work: &Path) -> Result<Probe> {
        let probe = self.probe(path, work)?;
        ensure!(
            probe.video
                && probe.fps.is_some()
                && probe.video_end.is_finite()
                && probe.video_end > probe.video_start
                && probe.frames.is_none_or(|n| n > 1),
            "Expected a video take"
        );
        Ok(probe)
    }

    pub fn compare_videos(
        &self,
        files: [&Path; 2],
        layout: ComparisonLayout,
        audio: usize,
        work: &Path,
    ) -> Result<PathBuf> {
        ensure!(
            audio < 2 && files[0] != files[1],
            "Choose two different takes and one soundtrack"
        );
        let probes = [
            self.review_input(files[0], work)?,
            self.review_input(files[1], work)?,
        ];
        let duration = probes
            .iter()
            .map(|p| p.video_end - p.video_start)
            .fold(f64::INFINITY, f64::min);
        let stack = match layout {
            ComparisonLayout::Horizontal => "hstack",
            ComparisonLayout::Vertical => "vstack",
        };
        let tile = "setpts=PTS-STARTPTS,fps=24,scale=960:540:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=960:540:(ow-iw)/2:(oh-ih)/2,setsar=1";
        let graph =
            format!("[0:v:0]{tile}[a];[1:v:0]{tile}[b];[a][b]{stack}=inputs=2:shortest=1[v]");
        let mut cmd = self.ffmpeg(work, "compare");
        cmd.args(["-filter_complex_threads", "2"]);
        for file in files {
            input(&mut cmd, file);
        }
        cmd.args(["-filter_complex", &graph, "-map", "[v]"]);
        soundtrack(&mut cmd, &probes[audio], audio, false);
        export(cmd, work, "compare", duration)
    }

    pub fn interpolate(&self, file: &Path, motion: Motion, work: &Path) -> Result<PathBuf> {
        let probe = self.review_input(file, work)?;
        ensure!(
            probe.width >= 32 && probe.height >= 32,
            "Motion interpolation needs at least 32 pixels per side"
        );
        let slow = matches!(motion, Motion::HalfSpeed);
        let fps = match motion {
            Motion::Rate(fps) => fps,
            _ => 60,
        };
        ensure!((24..=120).contains(&fps), "Choose a frame rate from 24 to 120");
        let speed = if slow { 2 } else { 1 };
        let duration = (probe.video_end - probe.video_start) * f64::from(speed);
        // A cloned tail supplies lookahead for the final motion vectors. Trim to the original clock.
        let filter = format!(
            // Pad after minterpolate: ffmpeg 9 crashes when padded frames go into it.
            "tpad=stop_mode=clone:stop_duration=0.5,setpts=(PTS-STARTPTS)*{speed},minterpolate=fps={fps}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1,pad=ceil(iw/2)*2:ceil(ih/2)*2"
        );
        let bt709 = self.tagged_bt709(file, work)?;
        let mut cmd = self.ffmpeg(work, "motion");
        cmd.args(["-filter_threads", "2"]);
        input(&mut cmd, file);
        cmd.args(["-map", "0:v:0", "-vf", &filter]);
        // New frames are made from the picture's own numbers: its colour tags still hold.
        if bt709 {
            cmd.args(super::BT709_TAGS);
        }
        soundtrack(&mut cmd, &probe, 0, slow);
        export(cmd, work, if slow { "slow" } else { "smooth" }, duration)
    }
}

fn input(cmd: &mut Command, path: &Path) {
    cmd.args([
        "-hwaccel",
        "none",
        "-threads",
        "2",
        "-protocol_whitelist",
        "file,pipe",
        "-i",
    ])
    .arg(path);
}

fn soundtrack(cmd: &mut Command, probe: &Probe, index: usize, slow: bool) {
    if !probe.audio {
        cmd.arg("-an");
        return;
    }
    let tempo = if slow { ",atempo=0.5" } else { "" };
    let filter = format!(
        "asetpts=PTS-{:.9}/TB,aresample=async=1:first_pts=0{tempo},apad",
        probe.video_start
    );
    cmd.args([
        "-map",
        &format!("{index}:a:0"),
        "-af",
        &filter,
        "-c:a",
        "aac",
        "-ar",
        "48000",
    ]);
}

fn export(mut cmd: Command, work: &Path, name: &str, duration: f64) -> Result<PathBuf> {
    // One UUID work directory per export. Episode delivery ownership checks this basename.
    let output = work.join("episode.mp4");
    cmd.args([
        "-t",
        &format!("{duration:.9}"),
        "-c:v",
        "libx264",
        "-threads",
        "4",
        "-preset",
        "veryfast",
        "-pix_fmt",
        "yuv420p",
        "-crf",
        "17",
        "-movflags",
        "+faststart",
    ])
    .arg(&output);
    execute(&mut cmd, work, name, 3 * 3600, || Ok(false))?;
    Ok(output)
}
