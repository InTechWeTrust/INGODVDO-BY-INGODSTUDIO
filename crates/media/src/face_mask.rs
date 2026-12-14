// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use std::io::{BufWriter, Write};

#[cfg(test)]
mod tests;

/// A padded rectangle in the original source pixel space, in x, y, width, height order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceMaskFrame {
    pub rect: [u32; 4],
    pub strength: u8,
}

pub const MAX_REPAIR_FRAMES: u32 = 1450; // 60.3s at the upper end of the 24 fps tolerance.

impl Probe {
    /// Tela reads the true frame count from the canvas. Ignore any leading audio-only time.
    pub fn repair_frames(&self) -> Result<u32> {
        let span = self.video_end - self.video_start;
        let count = self.frames.unwrap_or_else(|| (span * 24.).round() as u32);
        ensure!(
            self.video
                && span > 0.
                && span <= 60.300_001
                && self.fps.is_some_and(|fps| (fps - 24.).abs() < 0.05)
                && (1..=MAX_REPAIR_FRAMES).contains(&count),
            "Tela video repair needs a 24 fps canvas up to 60 seconds"
        );
        Ok(count)
    }
}
const VIDEO_EDGE: u32 = 960;
const MAX_SEQUENCE_BYTES: u64 = 192 * 1024 * 1024;

impl Media {
    pub fn write_face_mask(
        &self,
        work: &Path,
        width: u32,
        height: u32,
        frames: &[Option<FaceMaskFrame>],
        still: bool,
    ) -> Result<PathBuf> {
        ensure!(
            !frames.is_empty() && frames.len() <= MAX_REPAIR_FRAMES as usize,
            "Invalid face mask length"
        );
        ensure!(
            !still || frames.len() == 1,
            "A still mask requires exactly one frame"
        );
        let raster = Raster::new(width, height, still)?;
        let staging = tempfile::tempdir_in(work)?;
        let name = if still {
            "face-mask.png"
        } else {
            "face-mask.mp4"
        };
        let staged = staging.path().join(name);
        if still {
            raster.write_png(&staged, frames[0])?;
            verify_png(&staged)?;
        } else {
            raster.write_sequence(staging.path(), frames)?;
            self.encode_mask(staging.path(), &staged, frames.len())?;
        }
        let output = work.join(name);
        tempfile::TempPath::try_from_path(staged)?.persist_noclobber(&output)?;
        staging.close()?;
        Ok(output)
    }

    fn encode_mask(&self, work: &Path, output: &Path, count: usize) -> Result<()> {
        let mut cmd = self.ffmpeg(work, "face-mask");
        cmd.args([
            "-protocol_whitelist",
            "file",
            "-hwaccel",
            "none",
            "-threads",
            "2",
            "-framerate",
            "24",
            "-start_number",
            "0",
            "-i",
            "%06d.png",
            "-map",
            "0:v:0",
            "-an",
            "-frames:v",
            &count.to_string(),
            "-c:v",
            "libx264",
            "-threads",
            "2",
            "-preset",
            "ultrafast",
            "-crf",
            "0",
            "-pix_fmt",
            "gray",
            "-color_range",
            "pc",
            "-fps_mode",
            "passthrough",
        ])
        .arg(output);
        execute(&mut cmd, work, "face-mask", 180, || Ok(false))?;
        let probe = self.probe(output, work)?;
        ensure!(
            probe.frames == Some(count as u32) && probe.fps == Some(24.0) && !probe.audio,
            "Face mask frame count or timing changed during encoding"
        );
        Ok(())
    }
}

struct Raster {
    width: u32,
    height: u32,
    source: [u32; 2],
}

impl Raster {
    fn new(width: u32, height: u32, still: bool) -> Result<Self> {
        ensure!(
            (1..=4800).contains(&width) && (1..=4800).contains(&height),
            "Invalid face mask dimensions"
        );
        let longest = width.max(height);
        let axis = |value: u32| {
            if still || longest <= VIDEO_EDGE {
                value
            } else {
                ((value * VIDEO_EDGE + longest / 2) / longest).max(1)
            }
        };
        Ok(Self {
            width: axis(width),
            height: axis(height),
            source: [width, height],
        })
    }

    fn draw(&self, frame: Option<FaceMaskFrame>) -> Result<Vec<u8>> {
        let mut bytes = vec![0; (self.width * self.height) as usize];
        let Some(frame) = frame else { return Ok(bytes) };
        let [x, y, w, h] = frame.rect;
        let [sw, sh] = self.source;
        ensure!(
            w > 0 && h > 0 && w <= sw && h <= sh && x <= sw - w && y <= sh - h,
            "Face mask rectangle is outside the source canvas"
        );
        if frame.strength == 0 {
            return Ok(bytes);
        }
        // Round towards the interior. Nearest-neighbor resizing in the worker must
        // never expand the allowed area beyond the supplied bounds.
        let left = (x * self.width).div_ceil(sw);
        let right = (x + w) * self.width / sw;
        let top = (y * self.height).div_ceil(sh);
        let bottom = (y + h) * self.height / sh;
        if left >= right || top >= bottom {
            return Ok(bytes);
        }
        let cols: Vec<_> = (left..right)
            .map(|i| radius_squared(i, left, right))
            .collect();
        for row in top..bottom {
            let y2 = radius_squared(row, top, bottom);
            let start = (row * self.width + left) as usize;
            for (pixel, x2) in bytes[start..].iter_mut().zip(&cols) {
                // Fully opaque center with a smooth taper at the ellipse edge.
                let t = ((1.0 - (x2 + y2)) / 0.55).clamp(0.0, 1.0);
                *pixel = (t * t * (3.0 - 2.0 * t) * f32::from(frame.strength)).round() as u8;
            }
        }
        Ok(bytes)
    }

    fn write_png(&self, output: &Path, frame: Option<FaceMaskFrame>) -> Result<()> {
        let pixels = self.draw(frame)?;
        let mut file = BufWriter::new(File::create_new(output)?);
        let mut encoder = png::Encoder::new(&mut file, self.width, self.height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
        file.flush()?;
        Ok(())
    }

    fn write_sequence(&self, work: &Path, frames: &[Option<FaceMaskFrame>]) -> Result<()> {
        let mut total = 0;
        for (index, frame) in frames.iter().enumerate() {
            let file = work.join(format!("{index:06}.png"));
            self.write_png(&file, *frame)?;
            total += file.metadata()?.len();
            ensure!(
                total <= MAX_SEQUENCE_BYTES,
                "Face mask sequence exceeds 192 MiB"
            );
        }
        Ok(())
    }
}

fn radius_squared(i: u32, start: u32, end: u32) -> f32 {
    let length = end - start;
    let distance = (2 * (i - start) + 1).abs_diff(length);
    let offset = distance.saturating_sub(1 - length % 2) as f32 / length as f32;
    offset * offset
}
