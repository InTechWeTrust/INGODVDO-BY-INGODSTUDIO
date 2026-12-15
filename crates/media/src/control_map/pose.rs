// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! MoveNet SinglePose Lightning (Google, Apache-2.0; ONNX by Xenova) on the CPU, in the app itself:
//! one person's 17 joints per frame, drawn as a coloured skeleton on black, one PNG per frame.

use anyhow::{Context, Result, ensure};
use ort::value::Tensor;
use std::{fs, io::BufWriter, path::Path};

const SIDE: usize = 192;
/// Indices follow the 17 COCO landmarks. The extra index 17 is the midpoint of the shoulders.
const BONES: [(usize, usize); 17] = [
    (17, 6), (17, 5), (6, 8), (8, 10), (5, 7), (7, 9),
    (17, 12), (12, 14), (14, 16), (17, 11), (11, 13), (13, 15),
    (17, 0), (0, 2), (2, 4), (0, 1), (1, 3),
];
const COLORS: [[u8; 3]; 17] = [
    [0xff, 0x00, 0x00], [0xff, 0x55, 0x00], [0xff, 0xaa, 0x00], [0xff, 0xff, 0x00], [0xaa, 0xff, 0x00], [0x55, 0xff, 0x00],
    [0x00, 0xff, 0x00], [0x00, 0xff, 0x55], [0x00, 0xff, 0xaa], [0x00, 0xff, 0xff], [0x00, 0xaa, 0xff], [0x00, 0x55, 0xff],
    [0x00, 0x00, 0xff], [0x55, 0x00, 0xff], [0xaa, 0x00, 0xff], [0xff, 0x00, 0xff], [0xff, 0x00, 0xaa],
];

/// Joint pixels on the full picture: (y, x, confidence) from the letterboxed 192 square.
fn project(points: &[f32], width: usize, height: usize) -> Vec<Option<(i64, i64)>> {
    let scale = width.max(height) as f64;
    let mut joints: Vec<Option<(i64, i64)>> = points
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            let (y, x, confidence) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
            let px = (x - 0.5) * scale + width as f64 / 2.0;
            let py = (y - 0.5) * scale + height as f64 / 2.0;
            ((0.25..=1.0).contains(&confidence) && (0.0..width as f64).contains(&px) && (0.0..height as f64).contains(&py))
                .then(|| (px.round_ties_even() as i64, py.round_ties_even() as i64))
        })
        .collect();
    let neck = match (joints[5], joints[6]) {
        (Some(a), Some(b)) => Some(((a.0 + b.0).div_euclid(2), (a.1 + b.1).div_euclid(2))),
        _ => None,
    };
    joints.push(neck);
    joints
}

struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    fn put(&mut self, x: i64, y: i64, color: [u8; 3]) {
        if (0..self.width as i64).contains(&x) && (0..self.height as i64).contains(&y) {
            let at = (y as usize * self.width + x as usize) * 3;
            self.pixels[at..at + 3].copy_from_slice(&color);
        }
    }

    /// A straight band `thick` px wide from a to b, square ends (as Pillow's wide line).
    fn line(&mut self, a: (i64, i64), b: (i64, i64), thick: i64, color: [u8; 3]) {
        let (ax, ay, bx, by) = (a.0 as f64, a.1 as f64, b.0 as f64, b.1 as f64);
        let (dx, dy) = (bx - ax, by - ay);
        let length = dx.hypot(dy);
        let half = thick as f64 / 2.0;
        let reach = thick + 1;
        for y in a.1.min(b.1) - reach..=a.1.max(b.1) + reach {
            for x in a.0.min(b.0) - reach..=a.0.max(b.0) + reach {
                let (px, py) = (x as f64 - ax, y as f64 - ay);
                let inside = if length == 0.0 {
                    px.abs() <= half && py.abs() <= half
                } else {
                    let along = (px * dx + py * dy) / length;
                    let across = (px * dy - py * dx).abs() / length;
                    (0.0..=length).contains(&along) && across <= half
                };
                if inside {
                    self.put(x, y, color);
                }
            }
        }
    }

    /// A filled dot of `radius` around (x, y): Pillow's ellipse in the box x±radius, y±radius.
    fn dot(&mut self, (x, y): (i64, i64), radius: i64, color: [u8; 3]) {
        let r = radius as f64 + 0.5;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if ((dx * dx + dy * dy) as f64) <= r * r - 0.25 {
                    self.put(x + dx, y + dy, color);
                }
            }
        }
    }
}

/// The skeleton picture of one frame's joints, and how many bones it has.
fn skeleton(points: &[f32], width: usize, height: usize) -> (Vec<u8>, usize) {
    let joints = project(points, width, height);
    let mut canvas = Canvas { width, height, pixels: vec![0; width * height * 3] };
    let radius = ((width.min(height) as f64 * 0.007).round_ties_even() as i64).max(2);
    let mut links = 0;
    for ((start, end), color) in BONES.iter().zip(COLORS) {
        if let (Some(a), Some(b)) = (joints[*start], joints[*end]) {
            canvas.line(a, b, radius, color);
            links += 1;
        }
    }
    for (i, joint) in joints.iter().enumerate() {
        if let Some(joint) = joint {
            canvas.dot(*joint, radius, COLORS[i % COLORS.len()]);
        }
    }
    (canvas.pixels, links)
}

fn save_png(path: &Path, width: usize, height: usize, pixels: &[u8]) -> Result<()> {
    let file = BufWriter::new(fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, u32::try_from(width)?, u32::try_from(height)?);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(pixels)?;
    Ok(())
}

/// Read `count` 192 x 192 RGB frames from `dir/frames.rgb` and write `dir/pose-00000.png` and on,
/// each `width` x `height`. Fails when no frame shows a reliable pose.
pub(super) fn render(model: &Path, dir: &Path, width: usize, height: usize, count: usize) -> Result<()> {
    let mut session = ingod_onnx::session(model, 2).context("MoveNet")?;
    let input = session.inputs().first().context("MoveNet has no input")?.name().to_string();
    let data = fs::read(dir.join("frames.rgb"))?;
    ensure!(data.len() >= count * SIDE * SIDE * 3, "Incomplete pose input");
    let mut found = 0;
    for (i, frame) in data.as_chunks::<{ SIDE * SIDE * 3 }>().0.iter().take(count).enumerate() {
        let pixels: Vec<i32> = frame.iter().map(|v| i32::from(*v)).collect();
        let outputs = session.run(ort::inputs![input.as_str() => Tensor::from_array(([1_usize, SIDE, SIDE, 3], pixels))?])?;
        let (_, points) = outputs[0].try_extract_tensor::<f32>()?;
        ensure!(points.len() == 17 * 3, "Unexpected MoveNet output");
        let (picture, links) = skeleton(points, width, height);
        found += usize::from(links >= 2);
        save_png(&dir.join(format!("pose-{i:05}.png")), width, height, &picture)?;
    }
    ensure!(found > 0, "No reliable pose detected. Choose a clear single person.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_standing_person_gets_bones_and_a_neck() {
        let mut points = vec![0.0_f32; 51];
        for (joint, (y, x)) in [(5, (0.4, 0.45)), (6, (0.4, 0.55)), (11, (0.6, 0.45)), (12, (0.6, 0.55))] {
            points[joint * 3..joint * 3 + 3].copy_from_slice(&[y, x, 0.9]);
        }
        let joints = project(&points, 100, 100);
        assert_eq!(joints[17], Some((50, 40)));
        let (picture, links) = skeleton(&points, 100, 100);
        assert_eq!(links, 4);
        assert!(picture.iter().any(|v| *v > 0));
    }
}
