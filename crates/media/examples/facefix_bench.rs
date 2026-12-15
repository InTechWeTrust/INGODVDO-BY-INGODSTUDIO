// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Dev check: run FaceFix's track and paste on a clip, pasting the crop back as its own redraw.
//!   facefix_bench FFMPEG FFPROBE MODEL CLIP WORK FRAMES
//!   facefix_bench pose MODEL DIR WIDTH HEIGHT COUNT
use anyhow::Result;
use std::{path::PathBuf, time::Instant};

fn main() -> Result<()> {
    let a: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if a[0].as_os_str() == "pose" {
        // facefix_bench pose MODEL DIR WIDTH HEIGHT COUNT (DIR holds frames.rgb)
        let n = |i: usize| a[i].to_string_lossy().parse::<usize>();
        let started = Instant::now();
        ingod_media::pose_pictures(&a[1], &a[2], n(3)?, n(4)?, n(5)?)?;
        println!("pose {:.2} s", started.elapsed().as_secs_f64());
        return Ok(());
    }
    let media = ingod_media::Media::new(a[0].clone(), a[1].clone())?;
    let follow = ingod_media::FaceFollow::new(&a[2])?;
    let frames: u32 = a[5].to_string_lossy().parse()?;
    let started = Instant::now();
    let track = media.face_track(&follow, &a[3], &a[4], true, frames, || Ok(false))?;
    let tracked = started.elapsed().as_secs_f64();
    media.face_paste(&follow, &a[3], &track, &track.crop, &a[4].join("pasted.mp4"), || Ok(false))?;
    println!("track {tracked:.2} s, paste {:.2} s", started.elapsed().as_secs_f64() - tracked);
    Ok(())
}
