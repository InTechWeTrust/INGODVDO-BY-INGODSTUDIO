// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Face-follow FaceFix on the CPU, in the app itself (no Python).
//!
//! The method follows PixelAI Labs' H3 FaceFix workflow (MIT, see THIRD_PARTY_NOTICES.md): find one
//! face on every frame, smooth its track, cut a square around it and scale it up so Tela redraws the
//! face large, then put the redraw back through a soft mask that fades out on faces that are already
//! big. Faces are found with face_yolov8n (Bingsu/adetailer, Apache-2.0) exported to ONNX.
//! Pictures are scaled the way Pillow scales them (a convolution whose support widens when it
//! shrinks), so the crops match what the former Python helper made.

use anyhow::{Context, Result, bail, ensure};
use ort::{session::Session, value::Tensor};
use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    fs,
    io::{Read, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const DETECT_SIZE: usize = 640;
const CONFIDENCE: f32 = 0.3;
/// The square is this many face sizes wide.
const CROP_FACTOR: f64 = 2.5;
/// The soft oval covers this much more than the face box.
const MASK_GROW: f64 = 1.25;
/// Frames each side averaged into the track.
const SMOOTH: usize = 5;
/// Face size in px on a 1080-high frame: fully fixed below the first, left alone above the second.
const FADE_FULL: f64 = 110.0;
const FADE_NONE: f64 = 180.0;

/// Python's round(): halves go to the even neighbour, as NumPy's round does too.
fn round_even(value: f64) -> f64 {
    value.round_ties_even()
}

fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// Every frame of a clip as RGB bytes, one at a time, through FFmpeg.
struct Frames {
    child: Child,
    out: ChildStdout,
    size: usize,
}

impl Frames {
    fn open(ffmpeg: &Path, clip: &Path, width: usize, height: usize) -> Result<Self> {
        let mut child = hidden(
            Command::new(ffmpeg)
                .args(["-v", "error", "-nostdin", "-i"])
                .arg(clip)
                .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        )
        .spawn()
        .context("Cannot start FFmpeg")?;
        let out = child.stdout.take().context("FFmpeg gave no output")?;
        Ok(Self { child, out, size: width * height * 3 })
    }

    fn next(&mut self) -> Result<Option<Vec<u8>>> {
        let mut frame = vec![0; self.size];
        let mut got = 0;
        while got < self.size {
            let n = self.out.read(&mut frame[got..])?;
            if n == 0 {
                return Ok(None);
            }
            got += n;
        }
        Ok(Some(frame))
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// An FFmpeg that encodes raw RGB or gray frames at 24 fps into an H.264 file.
struct Writer {
    child: Child,
    stdin: Option<ChildStdin>,
}

impl Writer {
    fn open(ffmpeg: &Path, path: &Path, width: usize, height: usize, gray: bool, extra: &[&OsStr]) -> Result<Self> {
        let size = format!("{width}x{height}");
        let mut child = hidden(
            Command::new(ffmpeg)
                .args(["-v", "error", "-nostdin", "-y", "-f", "rawvideo", "-pix_fmt", if gray { "gray" } else { "rgb24" }])
                .args(["-s", &size, "-r", "24", "-i", "-"])
                .args(extra)
                .args(["-c:v", "libx264", "-crf", "12", "-preset", "medium", "-pix_fmt", "yuv420p"])
                .arg(path)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .spawn()
        .context("Cannot start FFmpeg")?;
        let stdin = child.stdin.take();
        Ok(Self { child, stdin })
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.stdin.as_mut().context("FFmpeg closed")?.write_all(bytes).context("FFmpeg could not take a frame")
    }

    fn finish(mut self) -> Result<()> {
        drop(self.stdin.take());
        ensure!(self.child.wait()?.success(), "facefix: FFmpeg could not write a video");
        Ok(())
    }
}

/// Pillow's resampling filters.
#[derive(Clone, Copy)]
enum Filter {
    Bilinear,
    Lanczos,
}

impl Filter {
    fn support(self) -> f64 {
        match self {
            Self::Bilinear => 1.0,
            Self::Lanczos => 3.0,
        }
    }

    fn weight(self, x: f64) -> f64 {
        let x = x.abs();
        match self {
            Self::Bilinear => (1.0 - x).max(0.0),
            Self::Lanczos if x < 3.0 => sinc(x) * sinc(x / 3.0),
            Self::Lanczos => 0.0,
        }
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let x = x * std::f64::consts::PI;
        x.sin() / x
    }
}

/// Pillow's per-pixel weights for scaling `from` samples to `to` samples.
fn weights(from: usize, to: usize, filter: Filter) -> Vec<(usize, Vec<f64>)> {
    let scale = from as f64 / to as f64;
    let wide = scale.max(1.0);
    let support = filter.support() * wide;
    (0..to)
        .map(|i| {
            let centre = (i as f64 + 0.5) * scale;
            let first = ((centre - support).floor().max(0.0)) as usize;
            let last = ((centre + support).ceil() as usize).min(from);
            let mut taps: Vec<f64> =
                (first..last).map(|j| filter.weight((j as f64 - centre + 0.5) / wide)).collect();
            let sum: f64 = taps.iter().sum();
            if sum != 0.0 {
                taps.iter_mut().for_each(|w| *w /= sum);
            }
            (first, taps)
        })
        .collect()
}

/// Scale 8-bit pixels (`channels` per pixel) as Pillow does: across, round, then down, round.
fn resize(pixels: &[u8], width: usize, height: usize, channels: usize, to_w: usize, to_h: usize, filter: Filter) -> Vec<u8> {
    let across: Vec<(usize, Vec<f32>)> =
        weights(width, to_w, filter).into_iter().map(|(first, taps)| (first, taps.iter().map(|w| *w as f32).collect())).collect();
    let mut wide = vec![0_u8; to_w * height * channels];
    let mut sums = vec![0.0_f32; channels];
    for (row, out) in pixels.chunks_exact(width * channels).zip(wide.chunks_exact_mut(to_w * channels)) {
        for ((first, taps), pixel) in across.iter().zip(out.chunks_exact_mut(channels)) {
            sums.iter_mut().for_each(|v| *v = 0.0);
            for (w, source) in taps.iter().zip(row[first * channels..].chunks_exact(channels)) {
                for (sum, value) in sums.iter_mut().zip(source) {
                    *sum += w * f32::from(*value);
                }
            }
            for (slot, sum) in pixel.iter_mut().zip(&sums) {
                *slot = sum.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    let line = to_w * channels;
    let mut out = vec![0_u8; to_h * line];
    let mut acc = vec![0.0_f32; line];
    for ((first, taps), target) in weights(height, to_h, filter).into_iter().zip(out.chunks_exact_mut(line)) {
        acc.iter_mut().for_each(|v| *v = 0.0);
        for (k, w) in taps.iter().enumerate() {
            let w = *w as f32;
            for (sum, value) in acc.iter_mut().zip(&wide[(first + k) * line..(first + k + 1) * line]) {
                *sum += w * f32::from(*value);
            }
        }
        for (slot, sum) in target.iter_mut().zip(&acc) {
            *slot = sum.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// A soft oval over `oval` (x0, y0, x1, y1) on a `width` x `height` gray picture: filled, then
/// blurred with a Gaussian of `blur` px (as Pillow's GaussianBlur radius).
fn oval(width: usize, height: usize, oval: [f64; 4], blur: f64) -> Vec<u8> {
    let mut picture = vec![0_f32; width * height];
    let [x0, y0, x1, y1] = oval;
    let (cx, cy) = ((x0 + x1 + 1.0) / 2.0, (y0 + y1 + 1.0) / 2.0);
    let (rx, ry) = (((x1 - x0 + 1.0) / 2.0).max(0.5), ((y1 - y0 + 1.0) / 2.0).max(0.5));
    let reach = 3 * (blur.ceil() as isize + 2);
    let clampx = |v: f64| (v as isize).clamp(0, width as isize) as usize;
    let clampy = |v: f64| (v as isize).clamp(0, height as isize) as usize;
    let (bx0, bx1) = (clampx(x0.floor() - reach as f64), clampx(x1.ceil() + 2.0 + reach as f64));
    let (by0, by1) = (clampy(y0.floor() - reach as f64), clampy(y1.ceil() + 2.0 + reach as f64));
    if bx1 <= bx0 || by1 <= by0 {
        return vec![0; width * height];
    }
    for y in by0..by1 {
        for x in bx0..bx1 {
            let (dx, dy) = ((x as f64 + 0.5 - cx) / rx, (y as f64 + 0.5 - cy) / ry);
            if dx * dx + dy * dy <= 1.0 {
                picture[y * width + x] = 255.0;
            }
        }
    }
    if blur > 0.0 {
        gaussian(&mut picture, width, height, (bx0, bx1, by0, by1), blur);
    }
    picture.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect()
}

/// Pillow's GaussianBlur: three box blurs of a fractional radius each way (Gwosdek et al. 2011),
/// over the box `region` only (everything outside it is 0); the image edges repeat.
fn gaussian(picture: &mut [f32], width: usize, height: usize, region: (usize, usize, usize, usize), radius: f64) {
    const PASSES: f64 = 3.0;
    let sigma2 = radius * radius / PASSES;
    let length = (12.0 * sigma2 + 1.0).sqrt();
    let l = ((length - 1.0) / 2.0).floor();
    let a = (2.0 * l + 1.0) * (l * (l + 1.0) - 3.0 * sigma2) / (6.0 * (sigma2 - (l + 1.0) * (l + 1.0)));
    let (whole, part, norm) = (l as isize, a as f32, (2.0 * (l + a) + 1.0) as f32);
    let (x0, x1, y0, y1) = region;
    // One box pass over a padded line; beyond its ends the end value repeats.
    let pass = |line: &[f32], out: &mut Vec<f32>| {
        let at = |i: isize| line[i.clamp(0, line.len() as isize - 1) as usize];
        out.clear();
        let mut sum: f32 = (-whole..=whole).map(at).sum();
        for x in 0..line.len() as isize {
            out.push((sum + part * (at(x - whole - 1) + at(x + whole + 1))) / norm);
            sum += at(x + whole + 1) - at(x - whole);
        }
    };
    let (mut line, mut out) = (Vec::new(), Vec::new());
    for y in y0..y1 {
        line.clear();
        line.extend_from_slice(&picture[y * width + x0..y * width + x1]);
        let edges = (x0 == 0, x1 == width);
        for _ in 0..3 {
            let padded = pad(&line, edges);
            pass(&padded.0, &mut out);
            let n = line.len();
            line.copy_from_slice(&out[padded.1..padded.1 + n]);
        }
        picture[y * width + x0..y * width + x1].copy_from_slice(&line);
    }
    for x in x0..x1 {
        line.clear();
        line.extend((y0..y1).map(|y| picture[y * width + x]));
        let edges = (y0 == 0, y1 == height);
        for _ in 0..3 {
            let padded = pad(&line, edges);
            pass(&padded.0, &mut out);
            let n = line.len();
            line.copy_from_slice(&out[padded.1..padded.1 + n]);
        }
        for (k, y) in (y0..y1).enumerate() {
            picture[y * width + x] = line[k];
        }
    }
}

/// A line with zeros on the sides that lie inside the image (the region's own margin) and its edge
/// value repeated on the sides that are the image edge; returns the line and where it starts.
fn pad(line: &[f32], (left_edge, right_edge): (bool, bool)) -> (Vec<f32>, usize) {
    const MARGIN: usize = 4;
    let mut out = Vec::with_capacity(line.len() + 2 * MARGIN);
    out.extend(std::iter::repeat_n(if left_edge { line[0] } else { 0.0 }, MARGIN));
    out.extend_from_slice(line);
    out.extend(std::iter::repeat_n(if right_edge { line[line.len() - 1] } else { 0.0 }, MARGIN));
    (out, MARGIN)
}

/// Face boxes [x0, y0, x1, y1, score] on one frame (letterboxed to 640, then mapped back).
fn detect(session: &mut Session, frame: &[u8], width: usize, height: usize) -> Result<Vec<[f32; 5]>> {
    let scale = DETECT_SIZE as f64 / width.max(height) as f64;
    let (w, h) = ((round_even(width as f64 * scale) as usize).max(1), (round_even(height as f64 * scale) as usize).max(1));
    let small = resize(frame, width, height, 3, w, h, Filter::Bilinear);
    let (left, top) = ((DETECT_SIZE - w) / 2, (DETECT_SIZE - h) / 2);
    let plane = DETECT_SIZE * DETECT_SIZE;
    let mut blob = vec![114.0 / 255.0_f32; 3 * plane];
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                blob[c * plane + (top + y) * DETECT_SIZE + left + x] = f32::from(small[(y * w + x) * 3 + c]) / 255.0;
            }
        }
    }
    let input = session.inputs()[0].name().to_string();
    let outputs = session.run(ort::inputs![input => Tensor::from_array(([1_usize, 3, DETECT_SIZE, DETECT_SIZE], blob))?])?;
    let (shape, out) = outputs[0].try_extract_tensor::<f32>()?;
    ensure!(shape.len() == 3 && shape[1] == 5, "Unexpected face detector output");
    let anchors = shape[2] as usize;
    let row = |r: usize, a: usize| out[r * anchors + a];
    let mut boxes: Vec<[f32; 5]> = (0..anchors)
        .filter(|a| row(4, *a) >= CONFIDENCE)
        .map(|a| {
            let (cx, cy, bw, bh) = (row(0, a), row(1, a), row(2, a), row(3, a));
            let map = |v: f32, shift: usize| ((f64::from(v) - shift as f64) / scale) as f32;
            [map(cx - bw / 2.0, left), map(cy - bh / 2.0, top), map(cx + bw / 2.0, left), map(cy + bh / 2.0, top), row(4, a)]
        })
        .collect();
    boxes.sort_by(|a, b| b[4].total_cmp(&a[4]));
    let area = |b: &[f32; 5]| (b[2] - b[0]) * (b[3] - b[1]);
    let mut chosen: Vec<[f32; 5]> = Vec::new();
    for candidate in boxes {
        let overlaps = chosen.iter().any(|best| {
            let inter = (best[2].min(candidate[2]) - best[0].max(candidate[0])).max(0.0)
                * (best[3].min(candidate[3]) - best[1].max(candidate[1])).max(0.0);
            inter / (area(best) + area(&candidate) - inter + 1e-6) >= 0.45
        });
        if !overlaps {
            chosen.push(candidate);
        }
    }
    Ok(chosen)
}

/// One face through the clip: the largest (or smallest) face where faces first show, then on each
/// frame the face nearest the last one. Frames without it are filled in between.
fn follow(found: &[Vec<[f32; 5]>], largest: bool) -> Result<(Vec<[f64; 4]>, usize)> {
    let start = found.iter().position(|boxes| !boxes.is_empty()).context("facefix: no face found in the clip")?;
    let size = |b: &[f32; 5]| f64::from((b[2] - b[0]) * (b[3] - b[1]));
    let to4 = |b: &[f32; 5]| [f64::from(b[0]), f64::from(b[1]), f64::from(b[2]), f64::from(b[3])];
    let first = &found[start];
    // NumPy's argmax / argmin: the first of equal values.
    let mut pick = 0;
    for (i, b) in first.iter().enumerate() {
        if (largest && size(b) > size(&first[pick])) || (!largest && size(b) < size(&first[pick])) {
            pick = i;
        }
    }
    let mut track: Vec<Option<[f64; 4]>> = vec![None; found.len()];
    track[start] = Some(to4(&first[pick]));
    let order: Vec<usize> = (start + 1..found.len()).chain((0..start).rev()).collect();
    let mut last = to4(&first[pick]);
    for i in order {
        if i + 1 == start {
            last = track[start].expect("start is set");
        }
        let boxes = &found[i];
        if boxes.is_empty() {
            continue;
        }
        let here = ((last[0] + last[2]) / 2.0, (last[1] + last[3]) / 2.0);
        let reach = (last[2] - last[0]).max(last[3] - last[1]);
        let mut near = 0;
        let mut best = f64::MAX;
        for (k, b) in boxes.iter().enumerate() {
            let b = to4(b);
            let d = ((b[0] + b[2]) / 2.0 - here.0).hypot((b[1] + b[3]) / 2.0 - here.1);
            if d < best {
                best = d;
                near = k;
            }
        }
        if best <= reach {
            last = to4(&boxes[near]);
            track[i] = Some(last);
        }
    }
    let known: Vec<usize> = (0..track.len()).filter(|i| track[*i].is_some()).collect();
    let filled = (0..track.len())
        .map(|i| {
            // np.interp: straight lines between known frames, the edge value outside them.
            let after = known.iter().position(|k| *k >= i);
            let value = |k: usize| track[k].expect("known");
            match after {
                Some(0) => value(known[0]),
                None => value(*known.last().expect("one face")),
                Some(n) if known[n] == i => value(i),
                Some(n) => {
                    let (a, b) = (known[n - 1], known[n]);
                    let t = (i - a) as f64 / (b - a) as f64;
                    let (va, vb) = (value(a), value(b));
                    std::array::from_fn(|c| va[c] + (vb[c] - va[c]) * t)
                }
            }
        })
        .collect();
    Ok((filled, track.len() - known.len()))
}

/// Centre x, centre y and size of the track, each a moving average over 2 * SMOOTH + 1 frames.
fn smooth(track: &[[f64; 4]]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let average = |values: Vec<f64>| -> Vec<f64> {
        let n = values.len() as isize;
        (0..n)
            .map(|i| {
                (i - SMOOTH as isize..=i + SMOOTH as isize).map(|k| values[k.clamp(0, n - 1) as usize]).sum::<f64>()
                    / (2 * SMOOTH + 1) as f64
            })
            .collect()
    };
    (
        average(track.iter().map(|b| (b[0] + b[2]) / 2.0).collect()),
        average(track.iter().map(|b| (b[1] + b[3]) / 2.0).collect()),
        average(track.iter().map(|b| (b[2] - b[0]).max(b[3] - b[1])).collect()),
    )
}

/// The square at (x0, y0), edge pixels repeated where it leaves the frame.
fn crop_square(frame: &[u8], width: usize, height: usize, x0: i64, y0: i64, side: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(side * side * 3);
    for y in 0..side as i64 {
        let sy = (y0 + y).clamp(0, height as i64 - 1) as usize;
        for x in 0..side as i64 {
            let sx = (x0 + x).clamp(0, width as i64 - 1) as usize;
            out.extend_from_slice(&frame[(sy * width + sx) * 3..(sy * width + sx) * 3 + 3]);
        }
    }
    out
}

fn say(log: &mut fs::File, text: &str) -> Result<()> {
    writeln!(log, "facefix: {text}")?;
    Ok(())
}

/// Track one face through `clip` (width x height) and write crop.mp4, crop_mask.mp4,
/// full_mask.mp4 and track.json into `work`. `frames`: how many frames Tela redraws.
#[allow(clippy::too_many_arguments)]
pub(super) fn track(
    model: &Path,
    ffmpeg: &Path,
    clip: &Path,
    work: &Path,
    (width, height): (usize, usize),
    largest: bool,
    zoom: usize,
    frames: usize,
    mut cancelled: impl FnMut() -> Result<bool>,
) -> Result<()> {
    let mut log = fs::File::create(work.join("face-track.log"))?;
    let mut session = ingod_onnx::session(model, ingod_onnx::threads(8)).context("face detector")?;
    let mut found = Vec::new();
    let started = std::time::Instant::now();
    let mut reader = Frames::open(ffmpeg, clip, width, height)?;
    while let Some(frame) = reader.next()? {
        ensure!(!cancelled()?, "Cancelled");
        found.push(detect(&mut session, &frame, width, height)?);
    }
    drop(reader);
    ensure!(!found.is_empty(), "facefix: the clip has no frames");
    say(
        &mut log,
        &format!(
            "faces found on {} of {} frames in {:.1} s",
            found.iter().filter(|f| !f.is_empty()).count(),
            found.len(),
            started.elapsed().as_secs_f64()
        ),
    )?;
    let (path, gaps) = follow(&found, largest)?;
    let (cx, cy, size) = smooth(&path);
    let sides: Vec<i64> = size.iter().map(|s| (round_even(s * CROP_FACTOR) as i64).max(64)).collect();
    let lefts: Vec<i64> = cx.iter().zip(&sides).map(|(c, s)| round_even(c - *s as f64 / 2.0) as i64).collect();
    let tops: Vec<i64> = cy.iter().zip(&sides).map(|(c, s)| round_even(c - *s as f64 / 2.0) as i64).collect();
    let short = width.min(height) as f64;
    let fades: Vec<f64> =
        size.iter().map(|s| ((FADE_NONE - s * 1080.0 / short) / (FADE_NONE - FADE_FULL)).clamp(0.0, 1.0)).collect();
    let mut crop = Writer::open(ffmpeg, &work.join("crop.mp4"), zoom, zoom, false, &[])?;
    let mut crop_mask = Writer::open(ffmpeg, &work.join("crop_mask.mp4"), zoom, zoom, true, &[])?;
    let mut full_mask = Writer::open(ffmpeg, &work.join("full_mask.mp4"), width, height, true, &[])?;
    let mut reader = Frames::open(ffmpeg, clip, width, height)?;
    let (mut picture, mut local_mask) = (Vec::new(), Vec::new());
    let mut i = 0;
    while let Some(frame) = reader.next()? {
        if i >= found.len() {
            break;
        }
        ensure!(!cancelled()?, "Cancelled");
        let side = sides[i] as usize;
        let square = crop_square(&frame, width, height, lefts[i], tops[i], side);
        picture = resize(&square, side, side, 3, zoom, zoom, Filter::Lanczos);
        crop.write(&picture)?;
        let half = size[i] * MASK_GROW / 2.0;
        let k = zoom as f64 / side as f64;
        let (lx, ly) = (cx[i] - lefts[i] as f64, cy[i] - tops[i] as f64);
        local_mask = oval(zoom, zoom, [k * (lx - half), k * (ly - half), k * (lx + half), k * (ly + half)], zoom as f64 * 0.02);
        crop_mask.write(&local_mask)?;
        let whole = [cx[i] - half, cy[i] - half, cx[i] + half, cy[i] + half];
        full_mask.write(&oval(width, height, whole, (half * 0.15).max(2.0)))?;
        i += 1;
    }
    drop(reader);
    ensure!(i == found.len(), "facefix: the clip gave fewer frames the second time");
    // Tela redraws as many frames as the canvas has: hold the last crop to the frame count asked.
    for _ in found.len()..frames {
        crop.write(&picture)?;
        crop_mask.write(&local_mask)?;
    }
    crop.finish()?;
    crop_mask.finish()?;
    full_mask.finish()?;
    fs::write(
        work.join("track.json"),
        serde_json::to_vec(&json!({
            "width": width, "height": height, "frames": found.len(), "zoom": zoom, "filled": gaps,
            "sides": sides, "lefts": lefts, "tops": tops, "cx": cx, "cy": cy, "size": size, "fade": fades,
        }))?,
    )?;
    let (low, high) = fades.iter().fold((f64::MAX, f64::MIN), |(a, b), f| (a.min(*f), b.max(*f)));
    say(&mut log, &format!("tracked one face, {gaps} frames filled, fade {low:.2}-{high:.2}"))
}

/// Put Tela's redraw of the square back into `clip`, keeping its sound, as `out`.
pub(super) fn paste(
    ffmpeg: &Path,
    clip: &Path,
    redraw: &Path,
    work: &Path,
    out: &Path,
    mut cancelled: impl FnMut() -> Result<bool>,
) -> Result<()> {
    let track: Value = serde_json::from_slice(&fs::read(work.join("track.json"))?)?;
    let number = |key: &str| track[key].as_u64().map(|v| v as usize).with_context(|| format!("track.json has no {key}"));
    let (width, height, zoom) = (number("width")?, number("height")?, number("zoom")?);
    let list = |key: &str| -> Result<Vec<f64>> {
        track[key].as_array().with_context(|| format!("track.json has no {key}"))?.iter().map(|v| v.as_f64().context(key.to_string())).collect()
    };
    let (sides, lefts, tops, cxs, cys, sizes, fades) =
        (list("sides")?, list("lefts")?, list("tops")?, list("cx")?, list("cy")?, list("size")?, list("fade")?);
    let extra: [&OsStr; 8] = ["-i".as_ref(), clip.as_os_str(), "-map".as_ref(), "0:v:0".as_ref(), "-map".as_ref(), "1:a?".as_ref(), "-c:a".as_ref(), "copy".as_ref()];
    let mut result = Writer::open(ffmpeg, out, width, height, false, &extra)?;
    let mut redrawn = Frames::open(ffmpeg, redraw, zoom, zoom)?;
    let mut frames = Frames::open(ffmpeg, clip, width, height)?;
    let mut i = 0;
    while let Some(mut frame) = frames.next()? {
        ensure!(!cancelled()?, "Cancelled");
        let Some(face) = redrawn.next()? else { bail!("facefix: the redraw has fewer frames than the clip") };
        let at = i.min(fades.len().saturating_sub(1));
        i += 1;
        let fade = fades[at];
        if fade <= 0.0 {
            result.write(&frame)?;
            continue;
        }
        let (side, x0, y0) = (sides[at] as usize, lefts[at] as i64, tops[at] as i64);
        let half = sizes[at] * MASK_GROW / 2.0;
        let (cx, cy) = (cxs[at] - x0 as f64, cys[at] - y0 as f64);
        let alpha = oval(side, side, [cx - half, cy - half, cx + half, cy + half], (side as f64 * 0.02).max(2.0));
        let patch = resize(&face, zoom, zoom, 3, side, side, Filter::Lanczos);
        // Only the part of the square inside the frame is written back.
        let (fx0, fy0) = (x0.max(0), y0.max(0));
        let (fx1, fy1) = ((x0 + side as i64).min(width as i64), (y0 + side as i64).min(height as i64));
        if fx1 > fx0 && fy1 > fy0 {
            for fy in fy0..fy1 {
                for fx in fx0..fx1 {
                    let (px, py) = ((fx - x0) as usize, (fy - y0) as usize);
                    let a = f64::from(alpha[py * side + px]) * fade / 255.0;
                    for c in 0..3 {
                        let at = (fy as usize * width + fx as usize) * 3 + c;
                        let blended = f64::from(frame[at]) * (1.0 - a) + f64::from(patch[(py * side + px) * 3 + c]) * a + 0.5;
                        frame[at] = blended.clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        result.write(&frame)?;
    }
    drop(frames);
    drop(redrawn);
    result.finish()?;
    let mut log = fs::File::create(work.join("face-paste.log"))?;
    say(&mut log, "pasted the redrawn face back")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_keeps_a_flat_picture_flat() {
        let flat = vec![77_u8; 40 * 30 * 3];
        for filter in [Filter::Bilinear, Filter::Lanczos] {
            assert!(resize(&flat, 40, 30, 3, 13, 50, filter).iter().all(|v| *v == 77));
        }
    }

    #[test]
    fn the_oval_is_solid_inside_and_empty_far_outside() {
        let mask = oval(100, 100, [30.0, 30.0, 70.0, 70.0], 3.0);
        assert_eq!(mask[50 * 100 + 50], 255);
        assert_eq!(mask[5 * 100 + 5], 0);
    }

    #[test]
    fn a_lost_face_is_filled_in_between() -> Result<()> {
        let face = |x: f32| vec![[x, 0.0, x + 10.0, 10.0, 0.9]];
        let (track, gaps) = follow(&[vec![], face(0.0), vec![], face(4.0)], true)?;
        assert_eq!(gaps, 2);
        assert_eq!(track[0][0], 0.0);
        assert_eq!(track[2][0], 2.0);
        Ok(())
    }
}
