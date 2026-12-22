// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

fn cell(top: &str, bottom: &str) -> String {
    format!("\x1b[38;2;{top}m\x1b[48;2;{bottom}m▀")
}
fn hud(mock: bool) -> String {
    let (a, b) = if mock {
        ("21;18;16", "31;27;24")
    } else {
        ("255;0;0", "0;0;128")
    };
    let mut hud = String::from("\x1b[?25l");
    for _ in 0..10 {
        hud.push_str(&(cell(a, b) + &cell(b, a)).repeat(8));
        hud.push_str("\x1b[0m  step 2/5\x1b[K\n");
    }
    hud
}

#[test]
fn skips_placeholders_and_incomplete_hud_then_retains_real_pixels() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(PREVIEW_FILE);
    let mut log = Vec::new();
    capture(hud(true).as_bytes(), &mut log, dir.path())?;
    assert!(!path.exists());
    capture(
        format!(
            "before\n{}\x1b[10A\r{}\n",
            hud(false),
            cell("1;1;1", "2;2;2")
        )
        .as_bytes(),
        &mut log,
        dir.path(),
    )?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(File::open(&path)?)).read_info()?;
    let mut pixels = vec![0; 16 * 20 * 3];
    let shape = reader.next_frame(&mut pixels)?;
    assert_eq!((shape.width, shape.height), (16, 20));
    assert_eq!(&pixels[..6], &[255, 0, 0, 0, 0, 128]);
    assert_eq!(&pixels[48..54], &[0, 0, 128, 255, 0, 0]);
    assert!(
        read_live_preview(&path)
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    assert!(String::from_utf8(log)?.contains("step 2/5"));
    Ok(())
}

#[test]
fn malformed_and_oversized_input_cannot_publish_a_frame() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut log = Vec::new();
    for raw in [
        hud(false).replace("255;", "999;"),
        hud(false).replace('▀', "X"),
        String::from("a").repeat(32000),
    ] {
        capture(raw.as_bytes(), &mut log, dir.path())?;
        assert!(!dir.path().join(PREVIEW_FILE).exists());
    }
    Ok(())
}

#[test]
fn consumes_a_real_pipe_with_spinner_prefix_and_deduplicates_timing_ticks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut log = Vec::new();
    let (read, mut write) = std::io::pipe()?;
    thread::scope(|scope| -> Result<()> {
        let sink = scope.spawn(|| capture(read, &mut log, dir.path()));
        write.write_all(b"\x1b[38;2;20;20;20mloading\r")?;
        write.write_all(hud(false).as_bytes())?;
        let next = hud(false)
            .replace("\x1b[?25l", "\x1b[10A\r")
            .replace("step 2/5", "step 2/5    9.5 s");
        write.write_all(next.as_bytes())?;
        drop(write);
        sink.join().unwrap()?;
        Ok(())
    })?;
    assert!(dir.path().join(PREVIEW_FILE).exists());
    assert_eq!(String::from_utf8(log)?.matches("step 2/5").count(), 10);
    Ok(())
}

#[test]
fn cancelled_preview_does_not_launch_or_block_the_reader() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let output = dir.path().join("take.mp4");
    let result = run(
        Command::new("do-not-run"),
        dir.path(),
        &output,
        true,
        || Ok(true),
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("Cancelled before starting")
    );
    Ok(())
}

#[test]
fn progress_log_only_changes_when_the_render_advances() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut log = Vec::new();
    let first = hud(false);
    let second = first
        .replace("\x1b[?25l", "\x1b[10A\r")
        .replace("step 2/5", "step 2/5    4.5 s");
    capture((first + &second).as_bytes(), &mut log, dir.path())?;
    assert_eq!(String::from_utf8(log)?.matches("step 2/5").count(), 10);
    Ok(())
}

#[test]
fn failed_preview_rename_is_nonfatal_and_stderr_keeps_draining() -> Result<()> {
    let dir = tempfile::tempdir()?;
    fs::create_dir(dir.path().join(PREVIEW_FILE))?;
    let mut log = Vec::new();
    let stream = format!("{}{}after frame\n", hud(false), hud(false));
    capture(stream.as_bytes(), &mut log, dir.path())?;
    let text = String::from_utf8(log)?;
    assert!(text.contains("after frame"));
    assert_eq!(text.matches("Preview unavailable").count(), 1);
    Ok(())
}

#[test]
fn a_refused_turn_in_the_gpu_queue_is_a_passing_error() -> Result<()> {
    let log = std::env::temp_dir().join(format!("{}.log", uuid::Uuid::new_v4()));
    fs::write(&log, "lsplug.client.HoldError: gpu-hold refused: HTTP 500 b'group: model unloaded'")?;
    let refused = queue_refused(&log);
    fs::write(&log, "Error: out of memory")?;
    let other = queue_refused(&log);
    fs::remove_file(&log)?;
    assert_eq!((refused, other), (true, false));
    Ok(())
}
