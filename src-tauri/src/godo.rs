// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! The desktop side of GODO: its brain is the app's AI setting (Qwen4 by default), its hands
//! are the CLI operations, and its chats are JSON files in `<data>\godo`.

use crate::{
    Desktop, cli,
    commands::{Reply, blocking},
    skills,
};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Board, Id, Job};
use ingod_godo::{Brain, Hands, Outcome, Session, Step};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, State};

static BUSY: Mutex<()> = Mutex::new(());
static STOP: AtomicBool = AtomicBool::new(false);

const WAIT_DEFAULT: u64 = 600;
const WAIT_MAX: u64 = 900;

struct AppBrain<'a>(&'a Desktop);

impl Brain for AppBrain<'_> {
    fn think(&self, instructions: &str, request: &str) -> Result<String> {
        let mut settings = self.0.settings()?;
        settings.brain = settings.brain.with_choice(settings.godo_brain.as_ref());
        if settings.brain.provider == ingod_contracts::BrainProvider::Local {
            // Clips may be rendering: wait for the GPU between renders rather than fail.
            self.0
                .wait_for_compute(|| stopped(self.0), Duration::from_secs(WAIT_MAX * 2))?;
        }
        let answer = crate::brain::chat(
            self.0,
            &settings,
            settings.prompt_model(),
            json!([
                {"role": "system", "content": instructions},
                {"role": "user", "content": request},
            ]),
        );
        self.0.brain_done_waiting();
        answer
    }
}

struct Desk<'a> {
    desktop: &'a Desktop,
    app: Option<&'a AppHandle>,
}

impl Hands for Desk<'_> {
    fn act(&self, step: &Step) -> Result<Value> {
        let args = step.args_value();
        match step.op.as_str() {
            "board" => board(self.desktop, args["episode"].as_i64()),
            "wait_job" => wait_job(self.desktop, &args),
            "skills_list" => Ok(serde_json::to_value(skills::list(self.desktop)?)?),
            "skill_read" => {
                let name = args["name"].as_str().context("skill_read needs a name")?;
                skills::read(self.desktop, name, args["file"].as_str()).map(Value::String)
            }
            op => {
                let result = cli::execute_value(self.desktop, step.request())?;
                // Tell GODO at once when a clip it wrote or queued is over the memory budget.
                let shots: Vec<i64> = match op {
                    "add_shot" => result.as_i64().into_iter().collect(),
                    "save_shot" => args["shot"].as_i64().into_iter().collect(),
                    "import_episode" | "enqueue_episode" => result
                        .as_i64()
                        .filter(|_| op == "import_episode")
                        .or(args["episode"].as_i64())
                        .and_then(|episode| self.desktop.db(|s| s.episode_shot_ids(episode)).ok())
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                Ok(match crate::clip_cost::over_budget(self.desktop, &shots) {
                    Some(budget) => json!({"result": result, "budget": budget}),
                    None => result,
                })
            }
        }
    }

    fn situation(&self) -> String {
        situation(self.desktop).unwrap_or_else(|error| format!("(workspace unreadable: {error:#})"))
    }

    fn skills(&self) -> String {
        skills::summary(self.desktop)
    }

    fn guidance(&self) -> String {
        self.desktop.settings().map(|settings| settings.godo_instructions).unwrap_or_default()
    }

    fn progress(&self, session: &Session) {
        let _ = save(self.desktop, session);
        if let Some(app) = self.app {
            let _ = app.emit("godo-progress", session);
        }
    }

    fn stop_requested(&self) -> bool {
        stopped(self.desktop)
    }
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_owned()
    } else {
        text.chars().take(limit).chain("…".chars()).collect()
    }
}

fn job_line(job: &Job) -> Value {
    json!({
        "job": job.id, "clip": job.shot_id, "clip_title": job.shot_title, "episode": job.episode_id,
        "state": job.state, "stage": job.stage, "take": job.take_id,
        "error": job.error.as_deref().map(|e| clip(e, 300)), "blocked": job.blocked,
        "seconds": job.elapsed_ms.map(|ms| ms / 1000),
    })
}

/// The board as GODO reads it: the episode's scenes and clips first, each with everything needed
/// to edit it (spec_revision, the whole spec, how it joins the clip before), then the render queue
/// and only the newest job of each clip. Plain text, so nothing important is cut off.
fn board(desktop: &Desktop, episode: Option<Id>) -> Result<Value> {
    let board: Board = desktop.db(|store| store.board(episode))?;
    let mut out = Vec::new();
    let Some(episode) = episode else {
        for p in &board.projects {
            out.push(format!("Project #{} \"{}\" ({:?}, {:?})", p.id, p.title, p.aspect, p.resolution));
            for e in board.episodes.iter().filter(|e| e.series_id == p.id) {
                out.push(format!("  Episode #{} number {} \"{}\"", e.id, e.number, e.title));
            }
        }
        out.push("Call board with \"episode\" to see its scenes and clips.".into());
        return Ok(Value::String(out.join("\n")));
    };
    if let Some(e) = board.episodes.iter().find(|e| e.id == episode) {
        let project = board.projects.iter().find(|p| p.id == e.series_id);
        out.push(format!(
            "Episode #{} number {} \"{}\" of project #{} \"{}\"; Smart Audit {}, hunt {}",
            e.id, e.number, e.title, e.series_id,
            project.map(|p| p.title.as_str()).unwrap_or(""),
            if e.auto_qc { "on" } else { "off" },
            if e.automatic_repair { "on" } else { "off" },
        ));
    }
    let book = board
        .episodes
        .iter()
        .find(|e| e.id == episode)
        .and_then(|e| desktop.db(|store| store.continuity_book(e.series_id)).ok());
    let title_of = |id: Id| {
        board.scenes.iter().flat_map(|s| &s.shots).find(|s| s.id == id).map(|s| s.title.clone()).unwrap_or_default()
    };
    let mut first = true;
    for scene in &board.scenes {
        let place = book
            .as_ref()
            .and_then(|b| b.scene(scene.id))
            .map(|n| format!(" · place: {}, {}", n.location, n.time_of_day))
            .unwrap_or_default();
        out.push(format!(
            "Scene #{} number {} \"{}\"{}{}",
            scene.id, scene.number, scene.title, place,
            if scene.skipped { " (skipped: not in the export)" } else { "" }
        ));
        for shot in &scene.shots {
            let join = match shot.continues_from {
                Some(from) => format!("JOIN=CONTINUES (starts on the last frame of clip #{from} \"{}\")", title_of(from)),
                None if first => "JOIN=FIRST (starts fresh)".into(),
                None => "JOIN=HARD CUT (starts fresh)".into(),
            };
            first = false;
            let take = shot.selected_take.and_then(|id| shot.takes.iter().find(|t| t.id == id));
            let take = match take {
                Some(t) => format!(
                    "take #{} {:?}{}{}",
                    t.id, t.review,
                    t.audit.as_ref().filter(|a| a.judged).map(|a| {
                        // A take can pass on its total with one part at 0; GODO must see that part.
                        let weak: Vec<String> = a
                            .parts
                            .iter()
                            .filter_map(|p| p.score.filter(|s| *s < 7).map(|s| format!("{:?} {s}: {}", p.part, clip(&p.note, 160)).to_lowercase()))
                            .collect();
                        format!(
                            ", Smart Audit {:.0} {}{}",
                            a.total,
                            if a.passed { "passed" } else { "failed" },
                            if weak.is_empty() { String::new() } else { format!(" (weak: {})", weak.join("; ")) }
                        )
                    }).unwrap_or_default(),
                    if t.stale { ", out of date" } else { "" },
                ),
                None => "no take chosen".into(),
            };
            let mut spec = serde_json::to_value(&shot.spec)?;
            if let Some(map) = spec.as_object_mut() {
                // Size is always the project's; empty fields only take room.
                map.remove("width");
                map.remove("height");
                map.retain(|_, v| !(v.is_null() || v == &json!("") || v == &json!([]) || v == &json!({})));
            }
            let english = if crate::picture_tags::directions_in_english(&shot.spec.prompt) {
                ""
            } else {
                "\n    WARNING: the prompt's directions are not in English; the model reads them aloud as narration. Rewrite them in English, keep <d>…</d> as is."
            };
            out.push(format!(
                "  Clip #{} {} \"{}\" · spec_revision {} · {} · {} takes\n    spec: {}{english}",
                shot.id, join, shot.title, shot.spec_revision, take, shot.takes.len(), spec
            ));
        }
    }
    let active: Vec<String> = board
        .jobs
        .iter()
        .filter(|j| matches!(j.state.as_str(), "queued" | "running" | "cancel_requested"))
        .map(|j| {
            format!(
                "job #{} clip #{} {}{}{}",
                j.id, j.shot_id, j.state,
                j.stage.as_deref().map(|s| format!(" ({s})")).unwrap_or_default(),
                j.blocked.as_deref().map(|b| format!(" waiting: {b}")).unwrap_or_default()
            )
        })
        .collect();
    out.push(format!("Render queue: {}", if active.is_empty() { "empty".into() } else { active.join("; ") }));
    // The newest finished job of each clip; older failures were already dealt with.
    let mut seen = std::collections::HashSet::new();
    let finished: Vec<String> = board
        .jobs
        .iter()
        .filter(|j| !matches!(j.state.as_str(), "queued" | "running" | "cancel_requested"))
        .filter(|j| seen.insert(j.shot_id))
        .map(|j| {
            format!(
                "job #{} clip #{} {}{}{}",
                j.id, j.shot_id, j.state,
                j.take_id.map(|t| format!(" → take #{t}")).unwrap_or_default(),
                j.error.as_deref().map(|e| format!(": {}", clip(e, 240))).unwrap_or_default()
            )
        })
        .collect();
    if !finished.is_empty() {
        out.push(format!("Newest job of each clip: {}", finished.join("; ")));
    }
    for r in &board.reports {
        out.push(format!("Report: {}", serde_json::to_string(r)?));
    }
    Ok(Value::String(out.join("\n")))
}

fn situation(desktop: &Desktop) -> Result<String> {
    let board: Board = desktop.db(|store| store.board(None))?;
    let mut out = Vec::new();
    let projects: Vec<String> = board.projects.iter().take(20).map(|p| format!("#{} {}", p.id, p.title)).collect();
    out.push(format!("Projects: {}", if projects.is_empty() { "none".into() } else { projects.join("; ") }));
    let episodes: Vec<String> = board
        .episodes
        .iter()
        .take(30)
        .map(|e| format!("#{} \"{}\" (project #{})", e.id, e.title, e.series_id))
        .collect();
    out.push(format!("Episodes: {}", if episodes.is_empty() { "none".into() } else { episodes.join("; ") }));
    let active: Vec<String> = board
        .jobs
        .iter()
        .filter(|j| matches!(j.state.as_str(), "queued" | "running" | "cancel_requested"))
        .map(|j| format!("job #{} clip #{} {}{}", j.id, j.shot_id, j.state, j.stage.as_deref().map(|s| format!(" ({s})")).unwrap_or_default()))
        .collect();
    out.push(format!("Render queue: {}", if active.is_empty() { "empty".into() } else { active.join("; ") }));
    let finished: Vec<String> = board
        .jobs
        .iter()
        .filter(|j| !matches!(j.state.as_str(), "queued" | "running" | "cancel_requested"))
        .take(4)
        .map(|j| format!("job #{} clip #{} {}{}", j.id, j.shot_id, j.state, j.take_id.map(|t| format!(" → take #{t}")).unwrap_or_default()))
        .collect();
    if !finished.is_empty() {
        out.push(format!("Latest finished: {}", finished.join("; ")));
    }
    Ok(out.join("\n"))
}

pub(crate) fn wait_job(desktop: &Desktop, args: &Value) -> Result<Value> {
    let id = args["job"].as_i64().context("wait_job needs a job id")?;
    let limit = Duration::from_secs(args["max_seconds"].as_u64().unwrap_or(WAIT_DEFAULT).clamp(5, WAIT_MAX));
    let started = Instant::now();
    let job = desktop.db(|store| store.job(id)).with_context(|| format!("No job #{id}"))?;
    if job.state == "queued" && !cfg!(test) {
        if let Err(error) = crate::setup::can_render(desktop, &job.spec) {
            return Ok(json!({"job": id, "state": "queued", "finished": false, "blocked": format!("{error:#}"),
                "note": "This render has not started and waiting will not start it. Run setup, finish its steps, then wait_job again."}));
        }
        cli::start_worker(desktop)?;
    }
    loop {
        let job = desktop.db(|store| store.job(id)).with_context(|| format!("No job #{id}"))?;
        let job = &job;
        let finished = matches!(job.state.as_str(), "succeeded" | "failed" | "cancelled");
        if finished || started.elapsed() >= limit || stopped(desktop) {
            let mut line = job_line(job);
            line["finished"] = json!(finished);
            line["sound"] = json!(job.spec.audio != ingod_contracts::Audio::Silent);
            if let Some(take) = job.take_id {
                line["file"] = json!(desktop.db(|store| store.take(take)).ok().map(|take| take.artifact));
            }
            if !finished {
                line["note"] = json!("Not finished, which is normal: a render can take many minutes on a small card, longer while another program uses it. Call wait_job again until finished is true.");
            }
            return Ok(line);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn folder(desktop: &Desktop) -> Result<PathBuf> {
    fs::create_dir_all(desktop.root.join("godo"))?;
    desktop.data_dir("godo")
}

/// Stop reaches a turn in this window or in a CLI process: the flag, or a marker file.
fn stopped(desktop: &Desktop) -> bool {
    STOP.load(Ordering::Relaxed) || folder(desktop).is_ok_and(|dir| dir.join("stop.flag").is_file())
}

/// One GODO turn at a time across the app and CLI processes, so a chat file has one writer.
fn turn_lock(desktop: &Desktop) -> Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder(desktop)?.join("turn.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)
        .map_err(|_| anyhow::anyhow!("GODO is still working on the last message"))?;
    Ok(lock)
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn path(desktop: &Desktop, id: &str) -> Result<PathBuf> {
    ensure!(valid_id(id), "Unknown chat");
    Ok(folder(desktop)?.join(format!("{id}.json")))
}

fn save(desktop: &Desktop, session: &Session) -> Result<()> {
    let target = path(desktop, &session.id)?;
    let staging = target.with_extension("json.part");
    fs::write(&staging, serde_json::to_vec_pretty(session)?)?;
    fs::rename(staging, target)?;
    Ok(())
}

fn load(desktop: &Desktop, id: &str) -> Result<Session> {
    let text = fs::read(path(desktop, id)?).context("This chat no longer exists")?;
    Ok(serde_json::from_slice(&text)?)
}

fn fresh(desktop: &Desktop) -> Result<Session> {
    let session = Session::new(uuid::Uuid::new_v4().simple().to_string());
    save(desktop, &session)?;
    Ok(session)
}

#[derive(Serialize)]
pub struct ChatInfo {
    id: String,
    title: String,
    updated: u64,
    lines: usize,
}

fn chats(desktop: &Desktop) -> Result<Vec<ChatInfo>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(folder(desktop)?)? {
        let entry = entry?;
        let file = entry.path();
        if file.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Ok(session) = fs::read(&file).map_err(anyhow::Error::from).and_then(|b| Ok(serde_json::from_slice::<Session>(&b)?)) else {
            continue;
        };
        let updated = entry
            .metadata()?
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        out.push(ChatInfo { id: session.id, title: session.title, updated, lines: session.lines.len() });
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.updated));
    Ok(out)
}

#[derive(Serialize)]
pub struct Turn {
    outcome: Outcome,
    session: Session,
}

/// One person action on a chat: a message, or an answer to an approval card.
fn turn(
    desktop: &Desktop,
    app: Option<&AppHandle>,
    id: Option<&str>,
    message: Option<&str>,
    approve: Option<bool>,
    autopilot: bool,
) -> Result<Turn> {
    let _busy = BUSY.try_lock().map_err(|_| anyhow::anyhow!("GODO is still working on the last message"))?;
    let _turn = turn_lock(desktop)?;
    STOP.store(false, Ordering::Relaxed);
    let _ = fs::remove_file(folder(desktop)?.join("stop.flag"));
    let mut session = match id {
        Some(id) => load(desktop, id)?,
        None => fresh(desktop)?,
    };
    let brain = AppBrain(desktop);
    let hands = Desk { desktop, app };
    let outcome = match (message.map(str::trim).filter(|m| !m.is_empty()), approve) {
        (Some(text), _) => ingod_godo::talk(&brain, &hands, &mut session, text, autopilot),
        (None, Some(yes)) => ingod_godo::answer(&brain, &hands, &mut session, yes, autopilot),
        (None, None) => anyhow::bail!("Write a message for GODO"),
    };
    save(desktop, &session)?;
    Ok(Turn { outcome, session })
}

/// `{"op":"godo","message":"…","session":"…","autopilot":false}` or `{"op":"godo","approve":true,"session":"…"}`.
pub(crate) fn cli(
    desktop: &Desktop,
    message: Option<String>,
    session: Option<String>,
    approve: Option<bool>,
    autopilot: bool,
) -> Result<Value> {
    Ok(serde_json::to_value(turn(desktop, None, session.as_deref(), message.as_deref(), approve, autopilot)?)?)
}

/// The person's standing instructions for GODO, kept in Settings.
#[tauri::command]
pub async fn godo_instructions(desktop: State<'_, Desktop>) -> Reply<String> {
    let desktop = desktop.inner().clone();
    blocking(move || Ok(desktop.settings()?.godo_instructions)).await
}

/// Save only GODO's instructions, so the rest of Settings is never written from the chat bar.
#[tauri::command]
pub async fn godo_save_instructions(desktop: State<'_, Desktop>, text: String) -> Reply<()> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        anyhow::ensure!(text.chars().count() <= 4000, "คำสั่งยาวเกิน 4000 ตัวอักษร");
        let mut settings = desktop.settings()?;
        settings.godo_instructions = text.trim().to_owned();
        crate::commands::update_settings(&desktop, &settings)
    })
    .await
}

/// GODO's own brain choice (None: the AI setting) and the AI setting itself.
#[tauri::command]
pub async fn godo_brain(desktop: State<'_, Desktop>) -> Reply<Value> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let settings = desktop.settings()?;
        Ok(json!({"choice": settings.godo_brain, "app": settings.brain}))
    })
    .await
}

#[tauri::command]
pub async fn godo_set_brain(
    desktop: State<'_, Desktop>,
    choice: Option<ingod_contracts::BrainChoice>,
) -> Reply<()> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        if let Some(choice) = &choice {
            choice.validate().map_err(anyhow::Error::msg)?;
        }
        let mut settings = desktop.settings()?;
        settings.godo_brain = choice;
        crate::commands::update_settings(&desktop, &settings)
    })
    .await
}

#[tauri::command]
pub async fn godo_chats(desktop: State<'_, Desktop>) -> Reply<Vec<ChatInfo>> {
    let desktop = desktop.inner().clone();
    blocking(move || chats(&desktop)).await
}

#[tauri::command]
pub async fn godo_open(desktop: State<'_, Desktop>, id: Option<String>) -> Reply<Session> {
    let desktop = desktop.inner().clone();
    blocking(move || match id {
        Some(id) => load(&desktop, &id),
        None => match chats(&desktop)?.first() {
            Some(latest) => load(&desktop, &latest.id),
            None => fresh(&desktop),
        },
    })
    .await
}

#[tauri::command]
pub async fn godo_new(desktop: State<'_, Desktop>) -> Reply<Session> {
    let desktop = desktop.inner().clone();
    blocking(move || fresh(&desktop)).await
}

#[tauri::command]
pub async fn godo_delete(desktop: State<'_, Desktop>, id: String) -> Reply<()> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let file = path(&desktop, &id)?;
        ensure!(BUSY.try_lock().is_ok(), "Wait until GODO finishes before deleting a chat");
        let _turn = turn_lock(&desktop).context("Wait until GODO finishes before deleting a chat")?;
        if file.is_file() {
            fs::remove_file(file)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn godo_say(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    id: String,
    message: String,
    autopilot: bool,
) -> Reply<Turn> {
    let desktop = desktop.inner().clone();
    blocking(move || turn(&desktop, Some(&app), Some(&id), Some(&message), None, autopilot)).await
}

#[tauri::command]
pub async fn godo_answer(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    id: String,
    approve: bool,
    autopilot: bool,
) -> Reply<Turn> {
    let desktop = desktop.inner().clone();
    blocking(move || turn(&desktop, Some(&app), Some(&id), None, Some(approve), autopilot)).await
}

#[tauri::command]
pub fn godo_stop(desktop: State<'_, Desktop>) {
    STOP.store(true, Ordering::Relaxed);
    // A turn running in a CLI process sees the marker file.
    if let Ok(dir) = folder(&desktop) {
        let _ = fs::write(dir.join("stop.flag"), b"stop");
    }
}
