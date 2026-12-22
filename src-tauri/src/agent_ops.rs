// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Short operations for an agent that runs the CLI: see a clip as one picture, make a bad clip
//! again, and follow an episode's renders. Each does in one call what the app does in a few clicks.

use crate::{cli, desktop::Desktop};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Board, Id, Review, Shot, Take};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// Frames in one sheet: big enough to read a face, small enough for a model to take in at once.
const COLUMNS: usize = 4;
const ROWS: usize = 3;
const PER_SHEET: usize = COLUMNS * ROWS;
/// A sample clip longer than this is looked at in parts.
const MAX_SHEETS: usize = 6;
const SHORTEST_SHOT: f64 = 0.3;
/// A shot longer than this shows more than its middle.
const FRAME_EVERY: f64 = 4.0;
/// Sheets are for reading now; they go after this many days.
const KEEP_DAYS: u64 = 3;

/// A clip as contact sheets, with the time of every frame. A take shows even steps through the
/// clip; a file the person brought shows the middle of each of its shots, and the words if a
/// speech-to-text model is installed.
pub(crate) fn look(desktop: &Desktop, take: Option<Id>, file: Option<String>, from: f64) -> Result<Value> {
    let (input, own) = match (take, file) {
        (Some(id), None) => (desktop.file(&desktop.db(|s| s.take(id))?.artifact)?, true),
        (None, Some(file)) => (ingod_tela::selected_file(&file, "Video file")?, false),
        _ => anyhow::bail!("Give either take or file"),
    };
    let settings = desktop.settings()?;
    let probe = crate::desktop::media(&settings)?.probe(&input, &desktop.work("cache")?)?;
    ensure!(probe.video, "That file has no picture");
    let seconds = if probe.video_end > probe.video_start { probe.video_end - probe.video_start } else { probe.seconds };
    let ffmpeg = ingod_tela::selected_file(&settings.ffmpeg_binary, "FFmpeg")?;
    let shots = if own { Vec::new() } else { shots(&ffmpeg, &input, seconds)? };
    let times: Vec<f64> = if shots.is_empty() {
        steps(seconds)
    } else {
        shots.iter().flat_map(|&(start, end)| inside(start, end)).filter(|t| *t >= from).collect()
    };
    ensure!(!times.is_empty(), "Nothing after {from:.0} s; the clip is {seconds:.1} s long");

    let dir = sheets_folder(desktop)?;
    let mut sheets = Vec::new();
    for (index, part) in times.chunks(PER_SHEET).take(MAX_SHEETS).enumerate() {
        let picture = sheet(&ffmpeg, &input, part, &dir, index)?;
        sheets.push(json!({"picture": picture, "frames_at_seconds": part.iter().map(|t| round(*t)).collect::<Vec<_>>()}));
    }
    let shown = times.len().min(PER_SHEET * MAX_SHEETS);
    let mut answer = json!({
        "seconds": round(seconds), "sound": probe.audio, "sheets": sheets,
        "read_sheets": format!("Open each picture. Frames run left to right, top to bottom, {COLUMNS} in a row, at the times listed."),
    });
    if !own {
        answer["shots"] = json!(shots.iter().map(|(a, b)| json!([round(*a), round(*b)])).collect::<Vec<_>>());
        answer["words"] = match crate::speech::hear_words(&settings, &input) {
            _ if !probe.audio => json!(null),
            Ok(words) => json!(words),
            Err(error) => {
                answer["words_missing"] = json!(format!("{error:#}. Ask the person what is said, or go by the pictures."));
                json!(null)
            }
        };
    }
    if shown < times.len() {
        answer["more"] = json!(format!("Only the first {shown} frames are shown; run look again with \"from\": {:.1}", times[shown] - 0.01));
    }
    Ok(answer)
}

/// A new folder for one look, after clearing the old ones.
fn sheets_folder(desktop: &Desktop) -> Result<PathBuf> {
    let root = desktop.temp.join("look");
    fs::create_dir_all(&root)?;
    for old in fs::read_dir(&root)?.flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|age| age > Duration::from_secs(KEEP_DAYS * 86_400)) {
            fs::remove_dir_all(old.path()).ok();
        }
    }
    let dir = root.join(uuid::Uuid::new_v4().simple().to_string()[..8].to_owned());
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The moments shown of one shot: its middle, or evenly spread over a long one.
fn inside(start: f64, end: f64) -> Vec<f64> {
    let count = (((end - start) / FRAME_EVERY).ceil() as usize).clamp(1, 4);
    (0..count).map(|i| start + (end - start) * (i as f64 + 0.5) / count as f64).collect()
}

fn round(seconds: f64) -> f64 {
    (seconds * 10.0).round() / 10.0
}

/// Even steps through a clip, never the very first or last frame.
fn steps(seconds: f64) -> Vec<f64> {
    let count = ((seconds * 1.5).ceil() as usize).clamp(4, PER_SHEET);
    (0..count).map(|i| seconds * (i as f64 + 0.5) / count as f64).collect()
}

/// Where the picture cuts, as (start, end) of every shot.
fn shots(ffmpeg: &Path, input: &Path, seconds: f64) -> Result<Vec<(f64, f64)>> {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-nostdin", "-hide_banner", "-v", "error", "-i"])
        .arg(input)
        .args(["-an", "-vf", "scale=320:-2,select='gt(scene,0.3)',metadata=print:file=-", "-f", "null", "-"])
        .stdin(Stdio::null());
    let text = ingod_process::capture(&mut command, Duration::from_secs(600), 8 << 20)?;
    Ok(split(&String::from_utf8_lossy(&text), seconds))
}

fn split(printed: &str, seconds: f64) -> Vec<(f64, f64)> {
    let mut edges = vec![0.0];
    for time in printed.split("pts_time:").skip(1).filter_map(|rest| rest.split_whitespace().next()?.parse::<f64>().ok()) {
        if time - edges.last().copied().unwrap_or_default() >= SHORTEST_SHOT && seconds - time >= SHORTEST_SHOT {
            edges.push(time);
        }
    }
    edges.push(seconds);
    edges.windows(2).map(|pair| (pair[0], pair[1])).collect()
}

fn sheet(ffmpeg: &Path, input: &Path, times: &[f64], dir: &Path, index: usize) -> Result<PathBuf> {
    let out = dir.join(format!("sheet-{}.jpg", index + 1));
    let mut command = Command::new(ffmpeg);
    command.args(["-nostdin", "-v", "error", "-y"]);
    for time in times {
        command.args(["-ss", &format!("{time:.3}"), "-i"]).arg(input);
    }
    let cells: String = (0..times.len())
        .map(|i| format!("[{i}:v]trim=end_frame=1,setpts=PTS-STARTPTS,scale='if(gt(iw,ih),480,-2)':'if(gt(iw,ih),-2,600)',pad=iw+8:ih+8:4:4:black,setsar=1[f{i}];"))
        .collect();
    let names: String = (0..times.len()).map(|i| format!("[f{i}]")).collect();
    let rows = times.len().div_ceil(COLUMNS);
    let join = if times.len() == 1 { "[f0]null[out]".into() } else { format!("{names}concat=n={}:v=1,tile={COLUMNS}x{rows}[out]", times.len()) };
    command
        .args(["-filter_complex", &format!("{cells}{join}"), "-map", "[out]", "-frames:v", "1", "-update", "1", "-q:v", "3"])
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    let exit = ingod_process::run(&mut command, Duration::from_secs(120), || Ok(false))?;
    ensure!(exit.success() && out.is_file(), "Could not read the pictures of {}", input.display());
    Ok(out)
}

/// A prompt that says somebody talks but not what gives a made-up voice with no real words in it.
pub(crate) fn words_are_there(prompt: &str) -> Result<()> {
    if prompt.contains("<d>") || prompt.contains(['"', '“', '「']) {
        return Ok(());
    }
    let words: Vec<String> = prompt.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let talks = words.iter().enumerate().find(|(i, w)| {
        matches!(w.as_str(), "asks" | "says" | "replies") && !matches!(words.get(i + 1).map(String::as_str), Some("nothing" | "no"))
    });
    if let Some((_, word)) = talks {
        anyhow::bail!("Not sent: the prompt says somebody talks (\"{word}\") but not the words, so the voice would be noise. Put in the exact words the person asked for, in their language, like this: Grandma {word} <d>เอาเผ็ดไหมลูก</d>. If nobody talks in the clip, take \"{word}\" out.");
    }
    Ok(())
}

/// Make one clip again: the bad take is marked, the prompt or length changes when given (the same
/// prompt gets another try with a new seed), and the render goes into the queue.
pub(crate) fn fix_clip(desktop: &Desktop, shot: Id, prompt: Option<String>, seconds: Option<u16>, why: &str) -> Result<Value> {
    let episode = desktop.db(|s| s.shot_episode(shot))?;
    // The clip keeps its own width and height: a Studio clip may be vertical in a wide project.
    let mut spec = desktop.db(|s| s.shot_spec(shot))?;
    let mut lost_line = false;
    let prompt = prompt.map(|p| p.trim().to_owned()).filter(|p| !p.is_empty());
    if let Some(prompt) = prompt {
        words_are_there(&prompt)?;
        let (before, after) = (spec.prompt.contains("<d>"), prompt.contains("<d>"));
        lost_line = before && !after;
        spec.prompt = prompt;
        // A clip that gains or loses its lines changes how its sound is made.
        spec.audio = match (before, after) {
            (false, true) => ingod_contracts::Audio::Cast,
            (true, false) => ingod_contracts::Audio::Generate,
            _ => spec.audio,
        };
    }
    if let Some(seconds) = seconds {
        spec.seconds = seconds;
    }
    crate::setup::can_render(desktop, &spec)
        .context("Not sent: this PC is not ready to render yet. Run setup, finish its steps, then send this again")?;
    let board = desktop.db(|s| s.board(Some(episode)))?;
    let clips: Vec<&Shot> = board.scenes.iter().flat_map(|s| &s.shots).collect();
    let clip = clips.iter().find(|s| s.id == shot).context("No such clip")?;
    let job = desktop.db(|s| {
        if let Some(take) = clip.selected_take {
            s.review_take(take, Review::NeedsFix, why)?;
        }
        s.save_shot(shot, &spec)?;
        s.enqueue_shot(shot)
    })?;
    let follows: Vec<Value> =
        clips.iter().filter(|s| s.continues_from == Some(shot)).map(|s| json!({"clip": s.id, "title": s.title})).collect();
    let mut answer = json!({"job": job, "clip": shot, "title": clip.title, "do": format!("Run wait_job job={job}, then look at the new take.")});
    if lost_line {
        answer["line"] = json!("The old prompt had a spoken line in <d>…</d>, the new one has none: nobody talks in the new take. If the line should stay, run fix_clip again with it.");
    }
    if !follows.is_empty() {
        answer["next_clip"] = json!(follows);
        answer["note"] = json!("The next clip opens on the last frame of this one, so it is out of date after this render: enqueue_episode makes it again.");
    }
    Ok(answer)
}

/// Whether a clip still gets a take from the jobs in the queue. A clip that opens on the last
/// picture of a failed clip waits for ever.
fn coming(board: &Board, shot: Id) -> bool {
    let Some(job) = board.jobs.iter().filter(|j| j.shot_id == shot).max_by_key(|j| j.id) else { return false };
    match job.state.as_str() {
        "running" | "cancel_requested" => true,
        "queued" if job.blocked.as_deref() == Some("source_not_selected") => waits_for(board, shot).is_none_or(|source| coming(board, source)),
        "queued" => true,
        _ => false,
    }
}

/// The clip whose last picture this one opens on.
fn waits_for(board: &Board, shot: Id) -> Option<Id> {
    let clips = || board.scenes.iter().flat_map(|s| &s.shots);
    let source = clips().find(|s| s.id == shot)?.continues_from?;
    clips().any(|s| s.id == source).then_some(source)
}

/// Queues what an episode still needs and says so in words: to a small model a bare 0 read like "done".
pub(crate) fn enqueue_episode(desktop: &Desktop, episode: Id) -> Result<Value> {
    of_a_story(desktop, episode)?;
    let queued = desktop.db(|s| s.enqueue_episode(episode))?;
    let mut answer = if queued > 0 {
        json!({"do": format!("Queued, not rendered yet. Run wait_episode episode={episode} max_seconds=50 again and again until finished is true.")})
    } else {
        let board = desktop.db(|s| s.board(Some(episode)))?;
        let open = board.jobs.iter().filter(|j| j.episode_id == episode && matches!(j.state.as_str(), "queued" | "running")).count();
        progress(desktop, &board, episode, open)
    };
    answer["queued"] = json!(queued);
    Ok(answer)
}

/// Single clips live in an episode of their own (often id 1), which an agent takes for episode 1 of the story.
fn of_a_story(desktop: &Desktop, episode: Id) -> Result<()> {
    let board = desktop.db(|s| s.board(None))?;
    let single = board.studio_episode == Some(episode);
    if !single && board.episodes.iter().any(|e| e.id == episode) {
        return Ok(());
    }
    let stories: Vec<String> = board
        .episodes
        .iter()
        .filter(|e| board.studio_episode != Some(e.id))
        .map(|e| format!("episode={} is \"{}\" (series {}, number {})", e.id, e.title, e.series_id, e.number))
        .collect();
    anyhow::bail!(
        "Nothing was done. {} The number after episode= is an id, not the episode's number in the story: {}",
        if single { format!("episode={episode} holds the single clips and is no story.") } else { format!("There is no episode={episode}.") },
        if stories.is_empty() { "no story has a written episode yet (series_status series=N)".to_owned() } else { stories.join("; ") }
    )
}

/// Follow an episode's renders until none is left, none can start any more, or `limit` is over.
pub(crate) fn wait_episode(desktop: &Desktop, episode: Id, limit: Duration) -> Result<Value> {
    of_a_story(desktop, episode)?;
    let started = Instant::now();
    let mut checked = false;
    loop {
        let board = desktop.db(|s| s.board(Some(episode)))?;
        let open: Vec<_> = board
            .jobs
            .iter()
            .filter(|j| j.episode_id == episode && matches!(j.state.as_str(), "queued" | "running" | "cancel_requested"))
            .collect();
        if !checked && let Some(job) = open.iter().find(|j| j.state == "queued") {
            checked = true;
            if !cfg!(test) {
                if let Err(error) = crate::setup::can_render(desktop, &job.spec) {
                    return Ok(json!({"finished": false, "blocked": format!("{error:#}"), "do": "Run setup, finish its steps, then run this again."}));
                }
                cli::start_worker(desktop)?;
            }
        }
        if open.iter().all(|j| !coming(&board, j.shot_id)) || started.elapsed() >= limit {
            return Ok(progress(desktop, &board, episode, open.len()));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn progress(desktop: &Desktop, board: &Board, episode: Id, open: usize) -> Value {
    let mut clips = Vec::new();
    let mut unmade = 0;
    let mut failed = Vec::new();
    let mut moving = false;
    for shot in board.scenes.iter().filter(|s| !s.skipped).flat_map(|s| &s.shots) {
        let job = board.jobs.iter().filter(|j| j.shot_id == shot.id).max_by_key(|j| j.id);
        let take: Option<&Take> = shot.selected_take.and_then(|id| shot.takes.iter().find(|t| t.id == id));
        let usable = take.is_some_and(|t| !t.stale && t.review != Review::NeedsFix);
        unmade += usize::from(!usable);
        let mut line = json!({
            "clip": shot.id, "title": shot.title, "seconds": shot.spec.seconds,
            "state": match (usable, job.map(|j| j.state.as_str())) {
                (_, Some(state @ ("queued" | "running" | "cancel_requested"))) => state,
                (true, _) => "made",
                (false, Some("failed")) => "failed",
                (false, _) if take.is_some() => "needs another render",
                _ => "not rendered",
            },
        });
        if job.is_some_and(|j| j.state == "queued") && !coming(board, shot.id) {
            line["state"] = json!(waits_for(board, shot.id).map_or("stuck".to_owned(), |clip| format!("waits for clip {clip}")));
        }
        moving |= coming(board, shot.id);
        if let Some(take) = take {
            line["take"] = json!(take.id);
            line["file"] = json!(desktop.file(&take.artifact).ok());
        }
        if let Some(job) = job.filter(|j| j.state == "failed") {
            failed.push(format!("retry_job job={}", job.id));
            line["job"] = json!(job.id);
            line["error"] = json!(job.error);
        }
        clips.push(line);
    }
    json!({
        "finished": open == 0, "renders_left": open, "clips": clips,
        "do": if moving {
            format!("Still rendering, nothing is stuck; a clip can take many minutes. Run wait_episode episode={episode} again until finished is true.")
        } else if open > 0 {
            format!("A clip failed and the clips after it wait for its last picture. Read its error, then run {} and wait_episode episode={episode} again.",
                if failed.is_empty() { format!("enqueue_episode episode={episode}") } else { failed.join(" and ") })
        } else if unmade > 0 {
            "Read the error of every failed clip (render_log job=N). enqueue_episode renders what is not made yet.".to_owned()
        } else {
            format!("Every clip is made. Look at each new take (look take=N), make the bad ones again with fix_clip, then export_episode episode={episode} (asks first).")
        },
    })
}

/// Joins an episode for an agent. The order to join it accepts the clips nobody has judged; a clip that is missing,
/// out of date or marked bad stops it, and the answer names all of them at once.
pub(crate) fn export_episode(desktop: &Desktop, episode: Id, subtitles: Option<String>) -> Result<Value> {
    let accepted = accept_for_export(desktop, episode)?;
    let file = crate::commands::assemble_episode(desktop, episode, subtitles)?;
    let mut answer = json!({"file": file});
    if !accepted.is_empty() {
        answer["accepted_without_review"] = json!(accepted);
        answer["do"] = json!("Give the person the file. If you have not looked at these clips yet, say so.");
    }
    Ok(answer)
}

pub(crate) fn accept_for_export(desktop: &Desktop, episode: Id) -> Result<Vec<String>> {
    let clips = desktop.db(|s| s.export_clips(episode))?;
    anyhow::ensure!(!clips.is_empty(), "Episode {episode} has no clips");
    let mut stops = Vec::new();
    let mut accept = Vec::new();
    for (clip, title, take) in clips {
        match take {
            None => stops.push(format!("clip {clip} ({title}) is not made: enqueue_episode episode={episode}, then wait_episode episode={episode}")),
            Some(t) if t.stale => stops.push(format!("clip {clip} ({title}) is out of date, because the clip before it or its text changed: enqueue_episode episode={episode} makes it again, then wait_episode episode={episode}")),
            Some(t) if t.review == Review::NeedsFix => stops.push(format!(
                "clip {clip} ({title}) is marked bad: fix_clip clip={clip}, or accept it as it is with {{\"op\": \"review\", \"take\": {}, \"verdict\": \"passed\", \"notes\": \"\"}}", t.id)),
            Some(t) if t.review == Review::Pending => accept.push((t.id, title, t.notes)),
            Some(_) => {}
        }
    }
    anyhow::ensure!(stops.is_empty(), "The episode cannot be joined yet:\n- {}", stops.join("\n- "));
    let mut names = Vec::new();
    for (take, title, notes) in accept {
        desktop.db(|s| s.review_take(take, Review::Passed, &notes))?;
        names.push(title);
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_become_shots_and_flashes_do_not() {
        let printed = "frame:0 pts:1 pts_time:2.5\nlavfi.scene_score=0.5\nframe:1 pts:2 pts_time:2.6\nframe:2 pts:3 pts_time:6\nframe:3 pts:9 pts_time:9.9\n";
        assert_eq!(split(printed, 10.0), [(0.0, 2.5), (2.5, 6.0), (6.0, 10.0)]);
        assert_eq!(split("", 4.0), [(0.0, 4.0)]);
        assert_eq!(inside(2.0, 4.0), [3.0]);
        assert_eq!(inside(0.0, 12.0), [2.0, 6.0, 10.0]);
    }

    #[test]
    fn a_talking_clip_needs_its_words() {
        assert!(words_are_there("She looks up and asks politely.").is_err());
        assert!(words_are_there("Grandma asks <d>เอาเผ็ดไหมลูก</d>").is_ok());
        assert!(words_are_there("He says \"hello\" and waves").is_ok());
        assert!(words_are_there("She smiles and says nothing").is_ok());
        assert!(words_are_there("A cat sleeps on a desk").is_ok());
    }

    #[test]
    fn a_take_is_seen_in_even_steps() {
        assert_eq!(steps(2.0).len(), 4);
        assert_eq!(steps(5.0).len(), 8);
        assert_eq!(steps(60.0).len(), PER_SHEET);
        assert!(steps(5.0).iter().all(|t| *t > 0.0 && *t < 5.0));
    }
}
