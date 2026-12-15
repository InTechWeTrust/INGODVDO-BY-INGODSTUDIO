// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The CPU half of the face-follow FaceFix: find and follow one face, cut the zoomed square Tela
//! redraws, and paste the redraw back ([`follow`], in the app itself on ONNX Runtime).

use super::*;
use sha2::{Digest, Sha256};

mod follow;
/// face_yolov8n (Bingsu/adetailer, Apache-2.0) exported to ONNX, shipped in `resources/face`.
pub const FACE_MODEL: &str = "face_yolov8n.onnx";
const MODEL_SHA: &str = "e635c540e0f67894bd1ab538d82b8c6dc6350c5b5dae7b1e2dbbbf5acdeaa4d5";
const MODEL_BYTES: u64 = 12_238_748;
/// The side of the square Tela redraws the face in.
pub const ZOOM: u16 = 768;

/// The face detector FaceFix runs with.
pub struct FaceFollow {
    model: PathBuf,
}

/// What `track` leaves in its folder.
pub struct FaceTrack {
    /// The zoomed square around the face, ZOOM × ZOOM, as many frames as asked.
    pub crop: PathBuf,
    /// The soft oval over the face inside that square.
    pub crop_mask: PathBuf,
    /// The same oval on the whole frame, for Tela's own face fix.
    pub full_mask: PathBuf,
    work: PathBuf,
}

impl FaceFollow {
    pub fn new(model: &Path) -> Result<Self> {
        let mut file = File::open(model).context("The face detector that ships with the app is missing")?;
        ensure!(file.metadata()?.len() == MODEL_BYTES, "Unexpected face detector size");
        let mut digest = Sha256::new();
        std::io::copy(&mut file, &mut digest)?;
        ensure!(
            format!("{:x}", digest.finalize()) == MODEL_SHA,
            "The face detector file does not match the one the app ships"
        );
        Ok(Self {
            model: model.to_owned(),
        })
    }
}

impl Media {
    /// Find the largest (or smallest) face and follow it through `clip`; `frames` is how many
    /// frames Tela will redraw (the last crop is held when that is more than the clip has).
    pub fn face_track(
        &self,
        follow: &FaceFollow,
        clip: &Path,
        work: &Path,
        largest: bool,
        frames: u32,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<FaceTrack> {
        fs::create_dir_all(work)?;
        let probe = self.probe(clip, work)?;
        let size = (usize::try_from(probe.width)?, usize::try_from(probe.height)?);
        follow::track(&follow.model, &self.ffmpeg, clip, work, size, largest, usize::from(ZOOM), frames as usize, cancelled)?;
        let track = FaceTrack {
            crop: work.join("crop.mp4"),
            crop_mask: work.join("crop_mask.mp4"),
            full_mask: work.join("full_mask.mp4"),
            work: work.to_owned(),
        };
        for file in [&track.crop, &track.crop_mask, &track.full_mask, &work.join("track.json")] {
            ensure!(file.is_file(), "FaceFix tracking left no {}", file.display());
        }
        Ok(track)
    }

    /// Put Tela's redraw of the square back into `clip`, keeping its sound, as `out`.
    pub fn face_paste(
        &self,
        follow: &FaceFollow,
        clip: &Path,
        track: &FaceTrack,
        redraw: &Path,
        out: &Path,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        let _ = follow;
        follow::paste(&self.ffmpeg, clip, redraw, &track.work, out, cancelled)?;
        ensure!(out.metadata().is_ok_and(|meta| meta.len() > 0), "FaceFix wrote no video");
        Ok(())
    }
}
