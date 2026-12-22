// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The pictures a series needs (people, places, props), made on this PC and saved in the project
//! under the names the prompts use. H3 Image draws them when its model is here; without it the
//! video model renders three still seconds and the middle frame becomes the picture, so the four
//! video files are enough for a whole series. Another look of a person (a uniform, a younger self)
//! is drawn from that person's own picture, so the face stays the same.

use super::{folder, load, save};
use crate::desktop::Desktop;
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Audio, Id, Mode, RenderSpec};
use ingod_director::series::{Bible, Brief};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, process::{Command, Stdio}, time::{Duration, Instant}};

/// A picture whose render is in the queue.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Making {
    kind: String,
    name: String,
    job: Id,
}

const STILL_SECONDS: u16 = 3;

/// Queue what is missing (and the names in `again`), then wait up to `limit` and save what is done.
pub(crate) fn make(desktop: &Desktop, series: Id, again: &[String], limit: Duration) -> Result<Value> {
    let started = Instant::now();
    let dir = folder(desktop, series)?;
    let mut brief: Brief = load(&dir.join("brief.json"))?;
    super::fill(desktop, series, &mut brief)?;
    let bible: Bible = load(&dir.join("bible.json"))?;
    let list = dir.join("making.json");
    let mut making: Vec<Making> = if list.is_file() { load(&list)? } else { Vec::new() };

    let every = bible.missing_pictures(&[]);
    let mut wanted = bible.missing_pictures(&brief.saved);
    for name in again.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        let picture = every.iter().find(|(_, n, _)| n == name).with_context(|| {
            let names: Vec<&str> = every.iter().map(|(_, n, _)| n.as_str()).collect();
            format!("No picture is called \"{name}\"; the names are: {}", names.join(" | "))
        })?;
        making.retain(|m| m.name != name);
        if !wanted.contains(picture) {
            wanted.push(picture.clone());
        }
    }
    let mut later = 0;
    for (kind, name, prompt) in wanted {
        if making.iter().any(|m| m.name == name) {
            continue;
        }
        let main = match main_look(&bible, &name) {
            None => None,
            Some(main) => match newest(desktop, series, main)? {
                Some(picture) if !again.iter().any(|n| n.trim() == main) => Some(picture),
                // Its main picture comes first; the next call queues this one.
                _ => {
                    later += 1;
                    continue;
                }
            },
        };
        ensure!(!prompt.trim().is_empty(), "\"{name}\" has no picture_prompt in bible.json; write one there, in English");
        let spec = spec(desktop, &kind, &prompt, &brief.aspect, main)?;
        let job = crate::studio::submit(desktop, None, Some(&name), &spec)?;
        making.push(Making { kind, name, job });
        save(&list, &making)?;
    }

    let (mut saved, mut failed, mut now) = (Vec::new(), Vec::new(), Value::Null);
    for item in making.clone() {
        let left = limit.saturating_sub(started.elapsed()).as_secs();
        let state = crate::godo::wait_job(desktop, &json!({"job": item.job, "max_seconds": left}))?;
        if state["blocked"].is_string() {
            return Ok(json!({"left": making.len(), "blocked": state["blocked"], "do": "Run setup and finish its steps, then run series_pictures again."}));
        }
        if state["finished"] != true {
            now = json!({"name": item.name, "state": state["state"], "stage": state["stage"]});
            break;
        }
        match state["file"].as_str() {
            Some(file) if state["state"] == "succeeded" => {
                let picture = picture(desktop, &dir, Path::new(file))?;
                crate::commands::copy_asset(desktop, series, &item.name, &item.kind, &picture.to_string_lossy())?;
                saved.push(json!({"name": item.name, "kind": item.kind, "file": picture}));
            }
            _ => failed.push(json!({"name": item.name, "job": item.job, "error": state["error"]})),
        }
        making.retain(|m| m.job != item.job);
        save(&list, &making)?;
    }
    let left = making.len() + later;
    Ok(json!({
        "saved": saved, "failed": failed, "left": left, "now": now,
        "do": if left > 0 {
            "Still rendering, nothing is stuck. One picture can take many minutes on a small card, and longer while another program uses the card; \
             left then stays the same for many calls. Run series_pictures again with the same series until left is 0. Do not stop before that: only failed or blocked means trouble."
        } else if !failed.is_empty() {
            "Read render_log of the failed job, then run series_pictures again: it makes what is missing."
        } else {
            "Show the person the pictures. To redo one: series_pictures series=N again=NAME (change its picture_prompt in bible.json first if the look is wrong). When they are happy: series_next."
        },
    }))
}

/// The person or place that `name` is another look of.
fn main_look<'a>(bible: &'a Bible, name: &str) -> Option<&'a str> {
    let people = bible.characters.iter().map(|c| (&c.name, &c.variants));
    let places = bible.places.iter().map(|p| (&p.name, &p.variants));
    people.chain(places).find(|(_, looks)| looks.iter().any(|v| v.name == name)).map(|(main, _)| main.as_str())
}

/// The newest saved picture under this name (the list comes newest first).
fn newest(desktop: &Desktop, series: Id, name: &str) -> Result<Option<String>> {
    Ok(desktop.db(|s| s.assets(series))?.into_iter().find(|a| a.title == name).map(|a| a.path))
}

/// A description that names only a shirt and an apron came back without trousers, seen from behind.
const DRESSED: &str = "Fully and decently dressed from every side, the back too: a complete everyday outfit with a top, long \
    trousers or a long skirt, and shoes. Where the description names no trousers or skirt, they are plain dark long trousers.";

/// What to render for one picture: H3 Image when it is ready, else a still three-second clip.
/// `main` is the picture this look is drawn from.
fn spec(desktop: &Desktop, kind: &str, prompt: &str, aspect: &str, main: Option<String>) -> Result<RenderSpec> {
    let (width, height) = match (kind, aspect) {
        ("character", _) | ("location", "wide") => (1280, 720),
        ("location", "vertical") => (720, 1280),
        _ => (720, 720),
    };
    let prompt = match (&main, kind) {
        // The app sets the pose itself: from a loosely worded prompt came a picture of two profiles,
        // and a face that was never seen from the front changes from clip to clip.
        (None, "character") => format!(
            "Character reference sheet with three full-body views of the same single person side by side: on the left \
             facing the camera, in the middle from the side, on the right from behind. Standing relaxed, head to shoes \
             in the picture, plain light grey studio background, even soft light, no text. {DRESSED} {}",
            prompt.trim()
        ),
        (None, _) => prompt.trim().to_owned(),
        (Some(_), "character") => format!(
            "The person in <Picture 1>: the same face, facial structure, age and build, now with a new look. {DRESSED} {}",
            prompt.trim()
        ),
        (Some(_), _) => format!("The place in <Picture 1>, with the same walls, layout and fixed things. {}", prompt.trim()),
    };
    let still = RenderSpec { mode: Mode::Still, prompt, width, height, references: main.into_iter().collect(), ..RenderSpec::default() };
    if !cfg!(test) && crate::setup::can_render(desktop, &still).is_ok() {
        return Ok(still);
    }
    let clip = RenderSpec {
        mode: Mode::TextVideo,
        prompt: format!("{} The picture holds perfectly still like a photograph: locked-off camera, nobody moves, nothing changes.", still.prompt),
        seconds: STILL_SECONDS,
        audio: Audio::Silent,
        ..still
    };
    crate::setup::can_render(desktop, &clip)
        .context("Not sent: this PC is not ready to render yet. Run setup, finish its steps, then try again")?;
    Ok(clip)
}

/// The rendered picture, or the middle frame of a rendered clip.
fn picture(desktop: &Desktop, dir: &Path, file: &Path) -> Result<PathBuf> {
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) {
        return Ok(file.to_owned());
    }
    let out = dir.join("pictures");
    fs::create_dir_all(&out)?;
    let png = out.join(format!("{}.png", file.file_stem().and_then(|s| s.to_str()).unwrap_or("picture")));
    let ffmpeg = ingod_tela::selected_file(&desktop.settings()?.ffmpeg_binary, "FFmpeg")?;
    let mut command = Command::new(ffmpeg);
    command
        .args(["-nostdin", "-v", "error", "-y", "-ss", "1.5", "-i"])
        .arg(file)
        .args(["-frames:v", "1", "-update", "1"])
        .arg(&png)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    let exit = ingod_process::run(&mut command, Duration::from_secs(60), || Ok(false))?;
    ensure!(exit.success() && png.is_file(), "Could not take a picture from {}", file.display());
    Ok(png)
}
