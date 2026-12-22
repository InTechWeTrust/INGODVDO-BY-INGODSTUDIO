// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::{Context, Result, ensure};
pub use ingod_contracts::{Clip, Kind, Timeline, VisualReport};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

mod control_map;
pub use control_map::{ControlMap, MOVE_BYTES, MOVE_SHA, pose_pictures, verify_pose};
mod face_mask;
pub use face_mask::{FaceMaskFrame, MAX_REPAIR_FRAMES};
mod metadata;
mod review;
pub use review::{ComparisonLayout, Motion};
mod visual_qc;
pub use metadata::read_png_spec;

#[derive(Clone, Copy)]
pub struct CanvasLayout {
    pub source_size: (u64, u64),
    pub aligned_size: (u16, u16),
}

pub struct Media {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
}

#[derive(Clone, Debug)]
pub struct Probe {
    pub seconds: f64,
    pub video: bool,
    pub audio: bool,
    pub width: u64,
    pub height: u64,
    pub rotation: i64,
    pub video_start: f64,
    pub video_end: f64,
    pub audio_start: f64,
    pub audio_end: f64,
    pub fps: Option<f64>,
    pub frames: Option<u32>,
}

impl Media {
    pub fn new(ffmpeg: PathBuf, ffprobe: PathBuf) -> Result<Self> {
        ensure!(
            ffmpeg.is_absolute() && ffmpeg.is_file(),
            "Choose the FFmpeg executable in settings"
        );
        ensure!(
            ffprobe.is_absolute() && ffprobe.is_file(),
            "Choose the FFprobe executable in settings"
        );
        Ok(Self { ffmpeg, ffprobe })
    }

    pub fn probe(&self, input: &Path, work: &Path) -> Result<Probe> {
        self.probe_cancellable(input, work, || Ok(false))
    }

    pub fn probe_cancellable(
        &self,
        input: &Path,
        work: &Path,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<Probe> {
        let output = work.join("probe.json");
        let mut cmd = Command::new(&self.ffprobe);
        cmd.args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-show_entries",
            "stream=codec_type,width,height,start_time,duration,avg_frame_rate,nb_frames:stream_side_data=rotation:format=duration,start_time",
            "-of",
            "json",
        ])
        .arg(input)
        .stdout(File::create(&output)?)
        .stderr(File::create(work.join("probe.log"))?)
        .stdin(Stdio::null());
        let status = ingod_process::run(&mut cmd, Duration::from_secs(45), cancelled)?;
        ensure!(status.success(), "Cannot read media ({status})");
        let json: serde_json::Value =
            serde_json::from_str(&ingod_process::read_text(&output, 128 * 1024)?)?;
        let streams = json["streams"].as_array().context("No media streams")?;
        let picture = streams
            .iter()
            .find(|stream| stream["codec_type"] == "video");
        let sound = streams
            .iter()
            .find(|stream| stream["codec_type"] == "audio");
        let seconds = media_number(&json["format"]["duration"]).unwrap_or(0.0);
        let origin = media_number(&json["format"]["start_time"]).unwrap_or(0.0);
        let start = |stream: &serde_json::Value| {
            (media_number(&stream["start_time"]).unwrap_or(origin) - origin).max(0.0)
        };
        let end = |stream: &serde_json::Value| {
            media_number(&stream["duration"]).map_or(seconds, |duration| start(stream) + duration)
        };
        Ok(Probe {
            seconds,
            video: picture.is_some(),
            audio: sound.is_some(),
            width: picture.and_then(|s| s["width"].as_u64()).unwrap_or(0),
            height: picture.and_then(|s| s["height"].as_u64()).unwrap_or(0),
            rotation: picture
                .and_then(|s| s["side_data_list"].as_array())
                .and_then(|tags| tags.iter().find_map(|t| t["rotation"].as_i64()))
                .unwrap_or(0),
            video_start: picture.map_or(0.0, start),
            video_end: picture.map_or(0.0, end),
            audio_start: sound.map_or(0.0, start),
            audio_end: sound.map_or(0.0, end),
            fps: picture.and_then(|s| {
                let (n, d) = s["avg_frame_rate"].as_str()?.split_once('/')?;
                let rate = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
                (rate.is_finite() && rate > 0.0).then_some(rate)
            }),
            frames: picture.and_then(|s| s["nb_frames"].as_str()?.parse().ok()),
        })
    }

    pub fn previews(
        &self,
        input: &Path,
        work: &Path,
        still: bool,
    ) -> Result<(PathBuf, Option<PathBuf>)> {
        self.previews_cancellable(input, work, still, || Ok(false))
    }

    pub fn first_frame(&self, input: &Path, work: &Path) -> Result<PathBuf> {
        let preview = work.join("canvas.png");
        let mut cmd = self.ffmpeg(work, "canvas");
        cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(input)
            .args([
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
                "-vf",
                "scale=960:960:force_original_aspect_ratio=decrease",
                "-update",
                "1",
            ])
            .arg(&preview);
        execute(&mut cmd, work, "canvas", 60, || Ok(false))?;
        verify_png(&preview)?;
        Ok(preview)
    }

    /// The picture says it is BT.709 (Tela 0.5.23+ tags every MP4 so). Untagged takes from older
    /// Tela releases were converted with the BT.601 matrix.
    pub fn tagged_bt709(&self, input: &Path, work: &Path) -> Result<bool> {
        let output = work.join("color.json");
        let mut cmd = Command::new(&self.ffprobe);
        cmd.args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=color_space",
            "-of",
            "json",
        ])
        .arg(input)
        .stdout(File::create(&output)?)
        .stderr(File::create(work.join("color.log"))?)
        .stdin(Stdio::null());
        let status = ingod_process::run(&mut cmd, Duration::from_secs(45), || Ok(false))?;
        ensure!(status.success(), "Cannot read media colour ({status})");
        let json: serde_json::Value =
            serde_json::from_str(&ingod_process::read_text(&output, 16 * 1024)?)?;
        Ok(json["streams"][0]["color_space"] == "bt709")
    }

    pub fn crop_alignment(
        &self,
        input: &Path,
        work: &Path,
        size: (u64, u64),
        encoding: Option<(u8, ingod_contracts::PixelFormat)>,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        let (width, height) = size;
        // The crop keeps the picture's numbers; keep its colour tags with them.
        let bt709 = encoding.is_some() && self.tagged_bt709(input, work)?;
        let mut cmd = self.ffmpeg(work, "alignment");
        cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(input)
            .arg("-vf")
            .arg(format!("crop={width}:{height}:exact=1"));
        let cropped = if let Some((crf, pixel_format)) = encoding {
            cmd.args([
                "-map",
                "0:v:0",
                "-map",
                "0:a?",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-pix_fmt",
                pixel_format.as_str(),
                "-crf",
                &crf.to_string(),
                "-c:a",
                "copy",
                "-fps_mode",
                "passthrough",
            ]);
            if bt709 {
                cmd.args(BT709_TAGS);
            }
            work.join("aligned.mp4")
        } else {
            cmd.args(["-frames:v", "1", "-update", "1"]);
            work.join("aligned.png")
        };
        cmd.arg(&cropped);
        execute(&mut cmd, work, "alignment", 180, cancelled)?;
        fs::rename(cropped, input)?;
        Ok(())
    }

    pub fn prepare_aligned_canvas(
        &self,
        input: &Path,
        work: &Path,
        layout: CanvasLayout,
        video: bool,
        mask: bool,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<PathBuf> {
        let (width, height) = layout.source_size;
        let (aligned_width, aligned_height) = layout.aligned_size;
        let mut filter = format!("pad={aligned_width}:{aligned_height}:(ow-iw)/2:(oh-ih)/2:black");
        if mask {
            filter = format!("scale={width}:{height}:flags=neighbor,{filter}");
        }
        let label = if mask {
            "mask-aligned"
        } else {
            "canvas-aligned"
        };
        let output = work.join(format!("{label}.{}", if video { "mp4" } else { "png" }));
        let mut cmd = self.ffmpeg(work, label);
        cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(input)
            .args(["-map", "0:v:0", "-an", "-vf"])
            .arg(filter);
        if video {
            cmd.args([
                "-c:v",
                "libx264",
                "-crf",
                "0",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv444p",
                "-fps_mode",
                "passthrough",
            ]);
        } else {
            cmd.args(["-frames:v", "1", "-update", "1"]);
        }
        cmd.arg(&output);
        execute(&mut cmd, work, label, 180, cancelled)?;
        Ok(output)
    }

    pub fn previews_cancellable(
        &self,
        input: &Path,
        work: &Path,
        still: bool,
        mut cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<(PathBuf, Option<PathBuf>)> {
        let thumb = work.join("preview.png");
        let mut cmd = self.ffmpeg(work, "preview");
        cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(input)
            .args(["-frames:v", "1", "-vf", "scale=384:-2", "-update", "1"])
            .arg(&thumb);
        execute(&mut cmd, work, "preview", 90, &mut cancelled)?;
        verify_png(&thumb)?;
        let tail = if still {
            None
        } else {
            let tail = work.join("last-frame.png");
            let end = self
                .probe_cancellable(input, work, &mut cancelled)?
                .video_end;
            let mut cmd = self.ffmpeg(work, "last-frame");
            cmd.arg("-ss")
                .arg(format!("{:.6}", (end - 1.5).max(0.0)))
                .args(["-protocol_whitelist", "file,pipe", "-i"])
                .arg(input)
                .args([
                    "-map",
                    "0:v:0",
                    "-vf",
                    "reverse",
                    "-frames:v",
                    "1",
                    "-update",
                    "1",
                ])
                .arg(&tail);
            execute(&mut cmd, work, "last-frame", 90, &mut cancelled)?;
            verify_png(&tail)?;
            Some(tail)
        };
        Ok((thumb, tail))
    }

    pub fn qc_frames(
        &self,
        input: &Path,
        work: &Path,
        video_seconds: f64,
        mut cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<Vec<(f64, String)>> {
        let positions = if video_seconds > 0.5 {
            vec![0.0, video_seconds / 2.0, (video_seconds - 0.12).max(0.0)]
        } else {
            vec![0.0]
        };
        positions
            .into_iter()
            .enumerate()
            .map(|(idx, seconds)| {
                let filename = format!("frame-{}.png", idx + 1);
                let path = work.join(&filename);
                let mut cmd = self.ffmpeg(work, "qc");
                cmd.arg("-ss")
                    .arg(format!("{seconds:.6}"))
                    .args(["-protocol_whitelist", "file,pipe", "-i"])
                    .arg(input)
                    .args([
                        "-map",
                        "0:v:0",
                        "-frames:v",
                        "1",
                        "-vf",
                        "scale=640:640:force_original_aspect_ratio=decrease",
                        "-update",
                        "1",
                    ])
                    .arg(&path);
                execute(&mut cmd, work, "qc", 45, &mut cancelled)?;
                verify_png(&path)?;
                Ok((seconds, filename))
            })
            .collect()
    }

    pub fn export(&self, timeline: &Timeline, work: &Path) -> Result<PathBuf> {
        validate(timeline)?;
        let mut cmd = self.ffmpeg(work, "export");
        let total = timeline
            .clips
            .iter()
            .map(|clip| clip.start + clip.duration)
            .fold(0.0, f64::max);
        // Whole frames: a length a hair over the last one would add a black frame at the end.
        let total = ((total * EXPORT_FPS - LEAD * EXPORT_FPS).ceil() / EXPORT_FPS).max(1.0 / EXPORT_FPS);
        let mut clip_streams = Vec::new();
        let mut graph = format!(
            "color=c=black:s={}x{}:r=24:d={total:.6}[base];anullsrc=r=48000:cl=stereo,atrim=duration={total:.6}[silence]",
            timeline.width, timeline.height,
        );
        for clip in &timeline.clips {
            let path = Path::new(&clip.file);
            ensure!(
                path.is_absolute() && path.is_file(),
                "Missing timeline media"
            );
            let stream = self.probe(path, work)?;
            if clip.kind == Kind::Image {
                cmd.args(["-loop", "1", "-framerate", "24"]);
            }
            cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
                .arg(path);
            clip_streams.push(stream);
        }

        let mut video = "base".to_string();
        let mut audio = "[silence]".to_string();
        let mut ordered: Vec<_> = timeline.clips.iter().enumerate().collect();
        ordered.sort_by_key(|(_, clip)| clip.track);
        for (i, clip) in ordered {
            let Probe {
                video: picture,
                audio: sound,
                video_end,
                audio_start,
                audio_end,
                ..
            } = clip_streams[i];
            let source_duration = clip.duration * clip.speed;
            ensure!(
                clip.kind == Kind::Audio || picture,
                "Expected an image or video stream"
            );
            ensure!(
                clip.kind != Kind::Audio || sound,
                "Expected an audio stream"
            );
            let end = clip.trim + source_duration;
            ensure!(
                clip.kind != Kind::Video || end <= video_end + 0.06,
                "Timeline video trim exceeds its source duration"
            );
            ensure!(
                clip.kind != Kind::Audio || end <= audio_end + 0.06,
                "Timeline audio trim exceeds its source duration"
            );
            if clip.kind != Kind::Audio {
                // A video or picture with a fade fades in over what lies under it: over the clip
                // before it, that is a dissolve.
                let fade = clip.fade.min(clip.duration / 2.0);
                let start = (clip.start - LEAD).max(0.0);
                let end = clip.start + clip.duration - LEAD;
                let fade_in = if fade > 0.0 {
                    format!(",format=yuva420p,fade=t=in:st={start:.6}:d={fade:.6}:alpha=1")
                } else {
                    String::new()
                };
                let w = if clip.width == 0 {
                    timeline.width
                } else {
                    clip.width
                };
                let h = if clip.height == 0 {
                    timeline.height
                } else {
                    clip.height
                };
                graph.push_str(&format!(
                    ";[{i}:v]trim=start={:.6}:duration={source_duration:.6},setpts=(PTS-{:.6}/TB)/{:.6}+{start:.6}/TB,\
                     scale={w}:{h}:force_original_aspect_ratio=decrease:{TO_BT709},pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1{fade_in}[v{i}];\
                     [{video}][v{i}]overlay={}:{}:eof_action=pass:repeatlast=0:enable='gte(t,{start:.6})*lt(t,{end:.6})'[o{i}]",
                    clip.trim,clip.trim,clip.speed,clip.x,clip.y,
                ));
                video = format!("o{i}");
            }
            if clip.kind != Kind::Image
                && sound
                && clip.volume > 0.0
                && end > audio_start
                && clip.trim < audio_end
            {
                let offset = (audio_start - clip.trim).max(0.0) / clip.speed;
                let available = (end.min(audio_end) - clip.trim.max(audio_start)) / clip.speed;
                let fade = clip.fade.min(available / 2.0);
                let fade_out = available - fade;
                graph.push_str(&format!(
                    ";[{i}:a]atrim=start={:.6}:duration={source_duration:.6},asetpts=PTS-STARTPTS,atempo={:.6},volume={:.6}",
                    clip.trim, clip.speed, clip.volume,
                ));
                if fade > 0.0 {
                    graph.push_str(&format!(
                        ",afade=t=in:d={fade:.6},afade=t=out:st={fade_out:.6}:d={fade:.6}"
                    ));
                }
                graph.push_str(&format!(
                    ",adelay={}:all=1[a{i}]",
                    ((clip.start + offset) * 1000.0).round() as u64
                ));
                audio.push_str(&format!("[a{i}]"));
            }
        }
        if let Some(chain) = grade_chain(&timeline.grade, &video)? {
            graph.push_str(&chain);
            video = "graded".into();
        }
        // Without this FFmpeg 7+ writes the primaries and transfer as unknown.
        graph.push_str(&format!(
            ";[{video}]setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv[bt709]"
        ));
        let video = "bt709";
        let audio_count = audio.bytes().filter(|&ch| ch == b'[').count();
        // The peak stays at -1.5 dB: at full scale (the filter's own setting) AAC clips on phones.
        graph.push_str(&format!(
            ";{audio}amix=inputs={audio_count}:duration=first:normalize=0,alimiter=limit=0.84:level=false[aout]"
        ));
        // Subtitles are SRT text; anything without a single cue ("none", "") means none.
        let subtitles = timeline.subtitles.as_ref().filter(|content| content.contains("-->"));
        if let Some(content) = subtitles {
            ensure!(content.len() <= 256 * 1024, "Subtitles too large");
            let file = work.join("subtitles.srt");
            fs::write(&file, content)?;
            cmd.args(["-protocol_whitelist", "file,pipe", "-f", "srt", "-i"])
                .arg(file);
        }
        let output = work.join("episode.mp4");
        let graph_file = work.join("timeline.filter");
        fs::write(&graph_file, graph)?;
        cmd.args(["-filter_complex_threads", "1", "-/filter_complex"])
            .arg(graph_file)
            .arg("-map")
            .arg(format!("[{video}]"))
            .args(["-map", "[aout]"]);
        if subtitles.is_some() {
            cmd.arg("-map")
                .arg(format!("{}:s:0", timeline.clips.len()))
                .args(["-c:s", "mov_text"]);
        }
        cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-pix_fmt",
            "yuv420p",
        ])
        .args(BT709_TAGS)
        .args([
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            "-t",
        ])
        .arg(format!("{total:.6}"))
        .arg(&output);
        ensure!(
            cmd.get_args()
                .map(|arg| arg.to_string_lossy().len() + 4)
                .sum::<usize>()
                < 29_000,
            "Too many source paths for one Windows export. Split the timeline into sections."
        );
        execute(&mut cmd, work, "export", 3 * 3600, || Ok(false))?;
        let probe = self.probe(&output, work)?;
        ensure!(
            probe.video
                && probe.audio
                && probe.width == u64::from(timeline.width)
                && probe.height == u64::from(timeline.height)
                && (probe.seconds - total).abs() < 0.12,
            "Export streams, size, or duration do not match the timeline"
        );
        Ok(output)
    }

    /// Seconds to trim from a clip's head and tail where the picture holds still and no one
    /// speaks, at most `limit` each side. H3 often opens on a held frame and settles into its end
    /// pose; laid end to end, those holds make every cut stop and start. A clip that hardly moves
    /// anywhere (a locked shot) keeps all of its frames.
    pub fn still_ends(&self, input: &Path, work: &Path, limit: f64) -> Result<(f64, f64)> {
        const FPS: usize = 24;
        let (w, h) = (64usize, 112usize);
        let frames = work.join("still-ends.gray");
        let mut cmd = self.ffmpeg(work, "still-ends");
        cmd.arg("-i").arg(input).args(["-an", "-vf"]).arg(format!("fps={FPS},scale={w}:{h},format=gray"))
            .args(["-f", "rawvideo"]).arg(&frames);
        execute(&mut cmd, work, "still-ends", 120, || Ok(false))?;
        let bytes = fs::read(&frames)?;
        let pictures: Vec<&[u8]> = bytes.chunks_exact(w * h).collect();
        let motion: Vec<f64> = pictures
            .windows(2)
            .map(|pair| {
                pair[0].iter().zip(pair[1]).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / (w * h) as f64
            })
            .collect();
        let sound = work.join("still-ends.pcm");
        let mut cmd = self.ffmpeg(work, "still-ends-audio");
        cmd.arg("-i").arg(input).args(["-vn", "-ac", "1", "-ar", "9600", "-f", "s16le"]).arg(&sound);
        let loud: Vec<f64> = match execute(&mut cmd, work, "still-ends-audio", 120, || Ok(false)) {
            Ok(()) => fs::read(&sound)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| f64::from(i16::from_le_bytes(*pair)))
                .collect::<Vec<_>>()
                .chunks(9600 / FPS)
                .map(|window| (window.iter().map(|v| v * v).sum::<f64>() / window.len().max(1) as f64).sqrt())
                .collect(),
            Err(_) => Vec::new(),
        };
        Ok(still_span(&motion, &loud, FPS, limit))
    }

    fn ffmpeg(&self, work: &Path, _label: &str) -> Command {
        let mut command = Command::new(&self.ffmpeg);
        command
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n"])
            .current_dir(work)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        command
    }
}

/// Every clip of an episode is brought to BT.709 TV range (the matrix comes from the clip's own tag;
/// an untagged clip counts as BT.601, as older Tela releases wrote them), and the episode says so.
const TO_BT709: &str = "out_color_matrix=bt709:out_range=tv";
/// Pictures per second of every export.
const EXPORT_FPS: f64 = 24.0;
/// Clip lengths come rounded, so a start can lie a hair after the frame it belongs on, and that
/// frame stayed black. Pictures are laid a quarter of a frame early: each lands on its own frame.
const LEAD: f64 = 0.25 / EXPORT_FPS;
const BT709_TAGS: [&str; 8] = [
    "-colorspace",
    "bt709",
    "-color_primaries",
    "bt709",
    "-color_trc",
    "bt709",
    "-color_range",
    "tv",
];
/// RGB in and out of the grade with the episode's own matrix.
const GRADE_IN: &str = "scale=in_color_matrix=bt709:in_range=tv,format=gbrp";
const GRADE_OUT: &str = "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p";

/// The K-drama look: a soft glow (blurred highlights screened at 0.28), lifted blacks and a soft
/// shoulder, cool shadows, peach mids, clean cool whites, saturation 0.86. It runs in RGB: on
/// YUV the screen blend also blends the colour planes and the frame turns pink.
const KDRAMA: &str = "split[kb][kg];[kg]gblur=sigma=22,curves=all='0/0 0.55/0.4 1/0.95'[kgl];\
    [kb][kgl]blend=all_mode=screen:all_opacity=0.28,\
    curves=all='0/0.07 0.2/0.25 0.5/0.6 0.8/0.86 1/0.97',\
    colorbalance=rs=-0.04:gs=0.0:bs=0.05:rm=0.03:gm=-0.02:bm=0.0:rh=-0.01:gh=0.0:bh=0.03,\
    eq=saturation=0.86";

/// The filter that grades `[input]` into `[graded]`, or None for no grade.
fn grade_chain(look: &str, input: &str) -> Result<Option<String>> {
    let strength = match look.trim() {
        "" | "none" => return Ok(None),
        "kdrama-half" => 0.5,
        "kdrama" => 1.0,
        other => anyhow::bail!("Unknown grade {other}: use kdrama-half, kdrama or none"),
    };
    Ok(Some(if strength >= 1.0 {
        format!(";[{input}]{GRADE_IN},{KDRAMA},{GRADE_OUT}[graded]")
    } else {
        format!(
            ";[{input}]{GRADE_IN},split[go][gk];[gk]{KDRAMA}[gkd];\
             [go][gkd]blend=all_mode=normal:all_opacity={strength},{GRADE_OUT}[graded]"
        )
    }))
}

/// Head and tail seconds to trim from per-frame `motion` and per-frame sound level `loud`.
fn still_span(motion: &[f64], loud: &[f64], fps: usize, limit: f64) -> (f64, f64) {
    let median = |values: &[f64]| {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
    };
    let moving = median(motion);
    if motion.len() < fps * 3 || moving < 0.5 {
        return (0.0, 0.0);
    }
    let still = moving * 0.35;
    let voice = median(loud) * 2.0;
    let speaking = |frame: usize| loud.get(frame).is_some_and(|level| *level > voice && *level > 300.0);
    let most = (limit * fps as f64) as usize;
    let mut head = motion.iter().take(most).take_while(|m| **m < still).count();
    if let Some(first) = (0..head).find(|&frame| speaking(frame)) {
        head = first.saturating_sub(1);
    }
    let mut tail = motion.iter().rev().take(most).take_while(|m| **m < still).count();
    let end = motion.len() + 1;
    if let Some(last) = (0..tail).find(|&back| speaking(end - 1 - back)) {
        tail = last.saturating_sub(1);
    }
    (head as f64 / fps as f64, tail as f64 / fps as f64)
}

fn media_number(value: &serde_json::Value) -> Option<f64> {
    value
        .as_str()
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|time| time.is_finite())
}

impl Media {
    /// Small JPEG pictures for a vision model: `count` frames spread over a clip, first to last.
    /// A still image gives one picture.
    pub fn audit_frames(
        &self,
        input: &Path,
        work: &Path,
        video_seconds: f64,
        count: u8,
        mut cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<Vec<(f64, PathBuf)>> {
        let count = usize::from(count.clamp(1, 12));
        let end = (video_seconds - 0.12).max(0.0);
        let positions: Vec<f64> = if video_seconds > 0.5 && count > 1 {
            (0..count).map(|i| end * i as f64 / (count - 1) as f64).collect()
        } else {
            vec![0.0]
        };
        positions
            .into_iter()
            .enumerate()
            .map(|(index, seconds)| {
                let path = self.small_jpeg(input, work, &format!("audit-{}.jpg", index + 1), seconds, &mut cancelled)?;
                Ok((seconds, path))
            })
            .collect()
    }

    /// One picture at `seconds` (0 for an image), at most 512 px on its long side.
    pub fn small_jpeg(
        &self,
        input: &Path,
        work: &Path,
        name: &str,
        seconds: f64,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<PathBuf> {
        let path = work.join(name);
        let mut cmd = self.ffmpeg(work, "audit");
        if seconds > 0.0 {
            cmd.arg("-ss").arg(format!("{seconds:.6}"));
        }
        cmd.args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(input)
            .args([
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
                "-vf",
                "scale=512:512:force_original_aspect_ratio=decrease",
                "-q:v",
                "4",
                "-update",
                "1",
            ])
            .arg(&path);
        execute(&mut cmd, work, "audit", 45, cancelled)?;
        ensure!(
            fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() > 0),
            "Could not write an audit picture"
        );
        Ok(path)
    }
}

pub fn verify_png(path: &Path) -> Result<()> {
    let mut signature = [0; 8];
    File::open(path)?.read_exact(&mut signature)?;
    ensure!(signature == *b"\x89PNG\r\n\x1a\n", "Expected a PNG preview");
    Ok(())
}

pub fn validate(timeline: &Timeline) -> Result<()> {
    ensure!(
        timeline.width >= 256
            && timeline.height >= 256
            && timeline.width <= 3840
            && timeline.height <= 3840
            && timeline.width.is_multiple_of(2)
            && timeline.height.is_multiple_of(2),
        "Invalid timeline size"
    );
    ensure!(
        (1..=100).contains(&timeline.clips.len()),
        "Use 1–100 timeline items"
    );
    ensure!(
        timeline.clips.iter().any(|clip| clip.kind != Kind::Audio),
        "Add at least one video or image"
    );
    for clip in &timeline.clips {
        ensure!(
            clip.track < 8
                && (0.0..=3600.0).contains(&clip.start)
                && (0.0..=3600.0).contains(&clip.trim)
                && (0.04..=3600.0).contains(&clip.duration)
                && (0.5..=2.0).contains(&clip.speed)
                && (0.0..=2.0).contains(&clip.volume)
                && (0.0..=3600.0).contains(&clip.fade),
            "Invalid time, track, or playback value"
        );
        ensure!(
            clip.width <= timeline.width
                && clip.height <= timeline.height
                && clip.x < timeline.width
                && clip.y < timeline.height,
            "Overlay outside timeline canvas"
        );
    }
    Ok(())
}

fn execute(
    cmd: &mut Command,
    work: &Path,
    label: &str,
    seconds: u64,
    cancelled: impl FnMut() -> Result<bool>,
) -> Result<()> {
    let log = work.join(format!("{label}.log"));
    cmd.stderr(File::create(&log)?);
    let status = ingod_process::run(cmd, Duration::from_secs(seconds), cancelled)?;
    ensure!(
        status.success(),
        "Media {label} failed: {}",
        ingod_process::read_text(&log, 8192).unwrap_or_else(|_| status.to_string())
    );
    Ok(())
}

#[cfg(test)]
mod grade_tests {
    #[test]
    fn half_kdrama_mixes_the_look_and_none_adds_nothing() -> anyhow::Result<()> {
        assert_eq!(super::grade_chain("", "o3")?, None);
        assert_eq!(super::grade_chain("none", "o3")?, None);
        let half = super::grade_chain("kdrama-half", "o3")?.unwrap();
        assert!(half.starts_with(";[o3]scale=in_color_matrix=bt709:in_range=tv,format=gbrp,split[go][gk]") && half.contains("all_opacity=0.5") && half.ends_with("[graded]"));
        let full = super::grade_chain("kdrama", "o3")?.unwrap();
        assert!(full.contains("eq=saturation=0.86,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p[graded]") && !full.contains("[go]"));
        assert!(super::grade_chain("teal-orange", "o3").is_err());
        Ok(())
    }
}

#[cfg(test)]
mod still_span_tests {
    #[test]
    fn held_heads_and_settled_tails_are_trimmed_but_not_speech_or_locked_shots() {
        let fps = 24;
        let mut motion = vec![0.1; 10];
        motion.extend(vec![3.0; 300]);
        motion.extend(vec![0.2; 30]);
        let quiet = vec![100.0; 341];
        let (head, tail) = super::still_span(&motion, &quiet, fps, 0.5);
        assert!((head - 10.0 / 24.0).abs() < 1e-9);
        assert!((tail - 0.5).abs() < 1e-9);
        // A line spoken in the last frames keeps them.
        let mut talk = quiet.clone();
        talk[336] = 5000.0;
        let (_, tail) = super::still_span(&motion, &talk, fps, 0.5);
        assert!(tail < 5.0 / 24.0);
        // A locked shot keeps everything.
        assert_eq!(super::still_span(&vec![0.2; 360], &quiet, fps, 0.5), (0.0, 0.0));
    }
}
