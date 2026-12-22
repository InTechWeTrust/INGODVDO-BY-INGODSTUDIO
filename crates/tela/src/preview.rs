// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Decode the official CLI's true-colour half-block HUD. Never draw synthetic frames.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    io::{BufRead, BufReader, Read, Write},
    thread,
    time::Instant,
};

#[cfg(test)]
mod tests;

pub const PREVIEW_FILE: &str = "tela-live.png";
const MAX_LINE: u64 = 16 * 1024;
const MAX_COLS: usize = 192;
const MAX_ROWS: usize = 96;

pub fn read_live_preview(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(131073)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= 131072 && bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
        .then(|| format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

pub(super) fn run(
    mut cmd: Command,
    work: &Path,
    output: &Path,
    preview: bool,
    mut cancelled: impl FnMut() -> Result<bool>,
) -> Result<()> {
    let stderr = work.join("tela.stderr.log");
    let log = File::create(&stderr)?;
    cmd.stdin(Stdio::null())
        .current_dir(work)
        .stdout(File::create(work.join("tela.log"))?);
    let mut watch = progress::Watch::new();
    let paths = [work.join("tela.log"), stderr.clone(), output.to_owned()];
    let mut wait = |cmd: &mut Command| {
        ingod_process::run(cmd, Duration::from_secs(3 * 3600), || {
            if cancelled()? {
                return Ok(true);
            }
            watch.poll(&paths)?;
            Ok(false)
        })
    };
    let status = if preview {
        let (reader, writer) = std::io::pipe()?;
        cmd.env("TELA_PREVIEW_PROTO", "ansi").stderr(writer);
        thread::scope(|scope| -> Result<_> {
            let capture = scope.spawn(move || capture(reader, log, work));
            let result = wait(&mut cmd);
            drop(cmd); // release the parent's copy of the write end before joining
            let stream = capture
                .join()
                .map_err(|_| anyhow::anyhow!("Tela preview reader stopped"))?;
            let status = result?;
            stream?;
            Ok(status)
        })?
    } else {
        wait(cmd.stderr(log))?
    };
    if !status.success() && queue_refused(&stderr) {
        return Err(TransientRenderError(QUEUE_REFUSED).into());
    }
    ensure!(
        status.success(),
        "Tela failed ({status}): {}",
        log_tail(&stderr)
    );
    Ok(())
}

pub(super) const QUEUE_REFUSED: &str = "The GPU queue gave no turn";

/// The GPU queue (llama-swap) answered with an error while it changed programs. Nothing was rendered,
/// so the job is tried once more after a short pause.
pub(super) fn queue_refused(log: &Path) -> bool {
    let refused = log_tail(log).contains("gpu-hold refused");
    if refused && !cfg!(test) {
        thread::sleep(Duration::from_secs(5));
    }
    refused
}

#[derive(Default)]
struct Hud {
    width: usize,
    rows: usize,
    pixels: Vec<u8>,
    invalid: bool,
    redraw_rows: Option<usize>,
}

impl Hud {
    fn push(&mut self, line: &str) -> Option<String> {
        if self.invalid || self.rows >= MAX_ROWS {
            self.invalid = true;
            return None;
        }
        let mut rest = line;
        let mut bottom = Vec::new();
        let mut cols = 0;
        while rest.starts_with("\x1b[38;2;") {
            let top = colour(&mut rest, "\x1b[38;2;")?;
            let low = colour(&mut rest, "\x1b[48;2;")?;
            rest = rest.strip_prefix('▀')?;
            cols += 1;
            if cols > MAX_COLS {
                return None;
            }
            self.pixels.extend_from_slice(&top);
            bottom.extend_from_slice(&low);
        }
        if cols == 0 || (self.width != 0 && self.width != cols) || !rest.contains("\x1b[K") {
            return None;
        }
        self.width = cols;
        self.rows += 1;
        self.pixels.extend(bottom);
        Some(clean_text(rest))
    }

    fn publish(&self, work: &Path) -> Result<()> {
        if self.invalid
            || self.rows < 9
            || self.redraw_rows.is_some_and(|n| n != self.rows)
            || self.pixels.len() != self.width * self.rows * 6
        {
            return Ok(());
        }
        // Tela can send its own two-colour loading checkerboard before any denoising.
        if self
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| matches!(p, [21, 18, 16] | [31, 27, 24]))
        {
            return Ok(());
        }
        let staging = work.join("tela-live.part");
        let mut bytes = Vec::new();
        let mut enc = png::Encoder::new(&mut bytes, self.width as u32, (self.rows * 2) as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_compression(png::Compression::Fast);
        let mut png = enc.write_header()?;
        png.write_image_data(&self.pixels)?;
        png.finish()?;
        fs::write(&staging, bytes)?;
        fs::rename(staging, work.join(PREVIEW_FILE))?;
        Ok(())
    }
}

fn colour(line: &mut &str, prefix: &str) -> Option<[u8; 3]> {
    let (rgb, tail) = line.strip_prefix(prefix)?.split_once('m')?;
    *line = tail;
    let mut parts = rgb.split(';');
    let values = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(values)
}

fn clean_text(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.next() == Some('[') {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if !ch.is_control() {
            out.push(ch)
        }
    }
    out.trim().to_owned()
}

/// The HUD repaints animated bars and timings even on a stalled sample. Do not
/// count those repaints as new work in the worker's inactivity watchdog.
fn milestone(text: String) -> String {
    match text.split_whitespace().next() {
        Some("step" | "done") => text
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" "),
        Some("encode" | "decode" | "calibrate") => {
            text.split_whitespace().next().unwrap_or("").into()
        }
        Some("vram" | "ram") => String::new(),
        _ => text,
    }
}

// A busy PNG in the UI is not a render error. Keep draining the same pipe so
// Tela can always finish and report any independent engine failure.
fn publish_frame(hud: &Hud, work: &Path, log: &mut impl Write, warned: &mut bool) {
    if let Err(error) = hud.publish(work)
        && !*warned
    {
        *warned = true;
        let _ = writeln!(log, "Preview unavailable: {error}");
    }
}

fn capture(input: impl Read, mut log: impl Write, work: &Path) -> Result<()> {
    let mut reader = BufReader::new(input);
    let mut hud = Hud::default();
    let mut last = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or_else(Instant::now);
    let mut line = Vec::new();
    let mut previous = vec![String::new(); MAX_ROWS];
    let mut warned = false;
    loop {
        line.clear();
        let n = reader
            .by_ref()
            .take(MAX_LINE)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        // Loading status can contain its own true-colour escape before the first row.
        let first = text.rfind("\x1b[?25l").unwrap_or(0);
        if let Some(start) = text[first..].find("\x1b[38;2;").map(|index| index + first) {
            let before = &text[..start];
            let rows = before
                .rsplit_once("\x1b[")
                .and_then(|(_, x)| x.strip_suffix("A\r"))
                .and_then(|s| s.parse::<usize>().ok());
            if rows.is_some() || before.ends_with("\x1b[?25l") {
                if hud.rows > 0 && last.elapsed() >= Duration::from_millis(350) {
                    publish_frame(&hud, work, &mut log, &mut warned);
                    last = Instant::now();
                }
                hud = Hud {
                    redraw_rows: rows,
                    ..Default::default()
                };
            }
            if let Some(status) = hud.push(&text[start..]) {
                let status = milestone(status);
                let slot = &mut previous[hud.rows - 1];
                if !status.is_empty() && status != *slot {
                    writeln!(log, "{status}")?;
                    *slot = status;
                }
            } else {
                hud.invalid = true;
            }
        } else {
            let message = clean_text(&text);
            if !message.is_empty() {
                writeln!(log, "{message}")?;
            }
        }
    }
    publish_frame(&hud, work, &mut log, &mut warned);
    Ok(())
}
