// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use std::io::{Seek, SeekFrom, Write};

const LIMIT: usize = 256 * 1024;
const MP4_PREFIX: &str = "INGODVDO:1:";
const PNG_KEY: &[u8] = b"INGODVDO:1\0\0\0\0\0";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

impl Media {
    pub fn embed_render_spec(
        &self,
        media: &Path,
        work: &Path,
        spec: &str,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        ensure!(spec.len() <= LIMIT, "Render data is too large to embed");
        let tagged = match media.extension().and_then(|ext| ext.to_str()) {
            Some("png") => {
                let tagged = work.join("tagged.png");
                write_png_spec(media, &tagged, spec)?;
                tagged
            }
            Some("mp4") => {
                let tagged = work.join("tagged.mp4");
                let manifest = work.join("render.ffmeta");
                let mut escaped = String::with_capacity(spec.len());
                for c in spec.chars() {
                    if matches!(c, '\\' | '=' | ';' | '#' | '\n') {
                        escaped.push('\\');
                    }
                    escaped.push(c);
                }
                fs::write(
                    &manifest,
                    format!(";FFMETADATA1\ncomment={MP4_PREFIX}{escaped}\n"),
                )?;
                let mut command = self.ffmpeg(work, "metadata");
                command
                    .args(["-protocol_whitelist", "file,pipe", "-i"])
                    .arg(media)
                    .args(["-f", "ffmetadata", "-i"])
                    .arg(manifest)
                    .args([
                        "-map",
                        "0",
                        "-map_metadata",
                        "1",
                        "-c",
                        "copy",
                        "-movflags",
                        "+faststart",
                    ])
                    .arg(&tagged);
                execute(&mut command, work, "metadata", 120, cancelled)?;
                tagged
            }
            _ => anyhow::bail!("Expected PNG or MP4 output from Tela"),
        };
        fs::rename(&tagged, media)?;
        Ok(())
    }

    /// Run the sound to the end of the picture: a voice track shorter than the clip otherwise
    /// stops the sound early in players and joins. The picture is copied as it is.
    pub fn pad_audio(
        &self,
        media: &Path,
        work: &Path,
        seconds: f64,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        let padded = work.join("padded.mp4");
        let mut command = self.ffmpeg(work, "pad-audio");
        command
            .args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(media)
            .args(["-map", "0:v:0", "-map", "0:a:0", "-c:v", "copy", "-af"])
            .arg(format!("apad=whole_dur={seconds:.3},atrim=0:{seconds:.3}"))
            .args(["-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-movflags", "+faststart"])
            .arg(&padded);
        execute(&mut command, work, "pad-audio", 120, cancelled)?;
        fs::rename(&padded, media)?;
        Ok(())
    }

    pub fn read_video_spec(&self, media: &Path, work: &Path) -> Result<String> {
        let json = work.join("tags.json");
        let mut command = Command::new(&self.ffprobe);
        command
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-show_entries",
                "format_tags=comment",
                "-of",
                "json",
            ])
            .arg(media)
            .stdin(Stdio::null())
            .stdout(File::create(&json)?)
            .stderr(Stdio::null());
        let status = ingod_process::run(&mut command, Duration::from_secs(30), || Ok(false))?;
        ensure!(status.success(), "Cannot read MP4 metadata");
        let value: serde_json::Value =
            serde_json::from_str(&ingod_process::read_text(&json, LIMIT as u64 * 6 + 1024)?)?;
        let comment = value["format"]["tags"]["comment"]
            .as_str()
            .context("ไฟล์ MP4 นี้ไม่มีค่าเรนเดอร์ INGODVDO")?;
        let spec = if let Some(spec) = comment.strip_prefix(MP4_PREFIX) {
            spec.to_owned()
        } else {
            let payload: serde_json::Value =
                serde_json::from_str(comment).context("ไฟล์ MP4 นี้ไม่มีค่าเรนเดอร์ INGODVDO")?;
            ensure!(
                payload["ingodvdo_version"] == 1 && payload["ingodvdo"].is_object(),
                "ไฟล์ MP4 นี้ไม่มีค่าเรนเดอร์ INGODVDO"
            );
            serde_json::to_string(&payload["ingodvdo"])?
        };
        ensure!(spec.len() <= LIMIT, "Render data is too large");
        Ok(spec)
    }
}

fn write_png_spec(input: &Path, output: &Path, spec: &str) -> Result<()> {
    let mut input = std::io::BufReader::new(File::open(input)?);
    let mut header = [0_u8; 33];
    input.read_exact(&mut header)?;
    ensure!(
        &header[..8] == PNG_MAGIC && &header[8..16] == b"\0\0\0\x0dIHDR",
        "Invalid PNG"
    );
    let mut output = std::io::BufWriter::new(File::create(output)?);
    output.write_all(&header)?;
    output.write_all(&((PNG_KEY.len() + spec.len()) as u32).to_be_bytes())?;
    output.write_all(b"iTXt")?;
    output.write_all(PNG_KEY)?;
    output.write_all(spec.as_bytes())?;
    let mut crc = crc32fast::Hasher::new();
    crc.update(b"iTXt");
    crc.update(PNG_KEY);
    crc.update(spec.as_bytes());
    output.write_all(&crc.finalize().to_be_bytes())?;
    std::io::copy(&mut input, &mut output)?;
    output.flush()?;
    Ok(())
}

pub fn read_png_spec(path: &Path) -> Result<String> {
    let mut file = std::io::BufReader::new(File::open(path)?);
    let mut header = [0; 8];
    file.read_exact(&mut header)?;
    ensure!(header == PNG_MAGIC, "Invalid PNG");
    for _ in 0..1024 {
        file.read_exact(&mut header)?;
        let size = u32::from_be_bytes(header[..4].try_into()?);
        let kind = &header[4..];
        if kind == b"IDAT" || kind == b"IEND" {
            break;
        }
        if kind == b"iTXt"
            && size as usize >= PNG_KEY.len()
            && size as usize <= LIMIT + PNG_KEY.len()
        {
            let mut chunk = vec![0; size as usize];
            let mut checksum = [0; 4];
            file.read_exact(&mut chunk)?;
            file.read_exact(&mut checksum)?;
            if let Some(spec) = chunk.strip_prefix(PNG_KEY) {
                let mut crc = crc32fast::Hasher::new();
                crc.update(kind);
                crc.update(&chunk);
                ensure!(
                    crc.finalize() == u32::from_be_bytes(checksum),
                    "PNG render metadata is corrupt"
                );
                return Ok(std::str::from_utf8(spec)?.to_owned());
            }
        } else {
            file.seek(SeekFrom::Current(i64::from(size) + 4))?;
        }
    }
    anyhow::bail!("ไฟล์ PNG นี้ไม่มีค่าเรนเดอร์ INGODVDO")
}
