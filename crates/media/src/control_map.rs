// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use sha2::{Digest, Sha256};
#[cfg(test)]
mod tests;

pub const MOVE_BYTES: u64 = 9_413_268;
pub const MOVE_SHA: &str = "1ad4f8d6c2f776a9967db3993c9ca740bc350104f9d37c151dc183fc29a464ad";
const POSE: &str = include_str!("control_map/pose.py");

pub fn verify_pose(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute() && path.is_file() && path.metadata()?.len() == MOVE_BYTES,
        "Install MoveNet Lightning in Control maps first"
    );
    let mut digest = Sha256::new();
    std::io::copy(&mut File::open(path)?.take(MOVE_BYTES + 1), &mut digest)?;
    ensure!(
        format!("{:x}", digest.finalize()) == MOVE_SHA,
        "MoveNet checksum mismatch"
    );
    Ok(())
}

#[derive(Clone, Copy)]
pub enum ControlMap<'a> {
    Edges(u8),
    Pose { python: &'a Path, model: &'a Path },
}

impl ControlMap<'_> {
    fn plan(self, width: u64, height: u64, duration: Option<f64>) -> Result<(u32, u32, u32)> {
        if let Self::Edges(threshold) = self {
            ensure!(
                (1..=100).contains(&threshold),
                "Use an edge threshold between 1 and 100"
            );
        }
        ensure!(
            (16..=8192).contains(&width)
                && (16..=8192).contains(&height)
                && width * height <= 34_000_000,
            "Unsupported control source size"
        );
        let scale = 1280. / width.max(height).max(1280) as f64;
        let even = |size: u64| ((size as f64 * scale / 2.).round() as u32 * 2).max(2);
        let frames = if let Some(s) = duration {
            ensure!(
                (0.04..=60.301).contains(&s),
                "Select a clip up to 60 seconds"
            );
            (s * 24.).round().max(1.) as u32
        } else {
            1
        };
        Ok((even(width), even(height), frames))
    }
}

impl Media {
    /// Build a guide with a black background. Decoding, inference and encoding run on CPU only.
    pub fn control_map(&self, source: &Path, work: &Path, kind: ControlMap<'_>) -> Result<PathBuf> {
        let ext = source
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let still = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp");
        ensure!(
            still || matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi"),
            "Select an image or video"
        );
        let probe = self.probe(source, work)?;
        ensure!(probe.video, "Missing image stream");
        let duration = (!still).then_some(probe.video_end - probe.video_start);
        let (w, h) = match probe.rotation.rem_euclid(180) {
            0 => (probe.width, probe.height),
            90 => (probe.height, probe.width),
            _ => anyhow::bail!("Rotate the source to a right angle before creating a control map"),
        };
        let size = kind.plan(w, h, duration)?;
        let scratch = tempfile::tempdir_in(work)?;
        let (width, height, frames) = size;
        let filter = format!("scale={width}:{height}:flags=lanczos,setsar=1");
        let mut cmd = self.ffmpeg(scratch.path(), "control");
        input(&mut cmd, source);
        let name = match kind {
            ControlMap::Edges(threshold) => {
                let high = f32::from(threshold) / 100.;
                let vf = format!(
                    "{filter},format=gray,edgedetect=low={:.4}:high={high:.4}:mode=wires",
                    high * 0.42
                );
                cmd.args(["-vf", &timed(&vf, still)]);
                "edges"
            }
            ControlMap::Pose { python, model } => {
                pose_frames(&mut cmd, scratch.path(), python, model, size, still)?;
                cmd = self.ffmpeg(scratch.path(), "pose-control");
                cmd.args([
                    "-protocol_whitelist",
                    "file",
                    "-framerate",
                    "24",
                    "-start_number",
                    "0",
                    "-i",
                    "pose-%05d.png",
                ]);
                "pose"
            }
        };
        let output = work.join(format!(
            "control-{name}.{}",
            if still { "png" } else { "mp4" }
        ));
        encode(&mut cmd, &output, frames, still);
        execute(&mut cmd, work, "control", 300, || Ok(false))?;
        if still {
            verify_png(&output)?;
        }
        let result = self.probe(&output, work)?;
        ensure!(
            (result.width, result.height) == (u64::from(width), u64::from(height))
                && !result.audio
                && (still
                    || (result.fps == Some(24.)
                        && result.frames.is_some_and(|n| (1..=frames).contains(&n)))),
            "The generated control map does not match the source"
        );
        Ok(output)
    }
}

fn input(cmd: &mut Command, source: &Path) {
    cmd.arg("-xerror");
    cmd.args([
        "-protocol_whitelist",
        "file",
        "-hwaccel",
        "none",
        "-threads",
        "2",
        "-i",
    ])
    .arg(source)
    .args(["-map", "0:v:0", "-an", "-sn", "-dn"]);
}
fn timed(filter: &str, still: bool) -> String {
    if still {
        filter.to_owned()
    } else {
        format!("setpts=PTS-STARTPTS,fps=24:round=near,{filter}")
    }
}
fn encode(cmd: &mut Command, path: &Path, frames: u32, still: bool) {
    cmd.args(["-frames:v", &frames.to_string(), "-threads", "2"]);
    if still {
        cmd.args(["-c:v", "png", "-update", "1"]);
    } else {
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "10",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ]);
    }
    cmd.arg(path);
}

fn pose_frames(
    cmd: &mut Command,
    dir: &Path,
    python: &Path,
    model: &Path,
    size: (u32, u32, u32),
    still: bool,
) -> Result<()> {
    verify_pose(model)?;
    ensure!(
        python.is_absolute() && python.is_file(),
        "Set Speech Python with CPU ONNX Runtime, Pillow and NumPy"
    );
    let (w, h, count) = size;
    let prep = format!(
        "scale={w}:{h},scale=192:192:force_original_aspect_ratio=decrease,pad=192:192:(ow-iw)/2:(oh-ih)/2,format=rgb24"
    );
    cmd.args([
        "-vf",
        &timed(&prep, still),
        "-frames:v",
        &count.to_string(),
        "-threads",
        "1",
        "-f",
        "rawvideo",
        "frames.rgb",
    ]);
    execute(cmd, dir, "pose-input", 180, || Ok(false))?;
    // Some WebM/MKV containers report the audio tail as duration. Use the decoded picture count.
    let bytes = dir.join("frames.rgb").metadata()?.len();
    let bytes_per_frame = 192 * 192 * 3;
    let observed = bytes / bytes_per_frame;
    ensure!(
        bytes.is_multiple_of(bytes_per_frame) && (1..=u64::from(count)).contains(&observed),
        "Incomplete pose input"
    );
    let count = observed;
    let mut pose = Command::new(python);
    pose.args(["-I", "-B", "-X", "utf8", "-c", POSE])
        .arg(model)
        .args([MOVE_SHA, &w.to_string(), &h.to_string(), &count.to_string()])
        .env("CUDA_VISIBLE_DEVICES", "-1")
        .env("OMP_NUM_THREADS", "2")
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    execute(&mut pose, dir, "pose", 600, || Ok(false))
}
