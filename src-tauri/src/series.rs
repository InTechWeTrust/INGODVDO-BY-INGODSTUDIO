// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The series line for the CLI (and GODO): a goal, an idea or a source text becomes a bible, then
//! each episode a script, clip prompts, an imported episode and a memory for the next one. Every
//! step's answer is kept as JSON in the project's `series` folder, so a person can read it, fix it
//! and run the next step again:
//!
//! ```text
//! projects\<project>\series\
//!   brief.json   bible.json   pictures.json (pictures still to make, with prompts)
//!   ep01\draft.json   ep01\review.json (the story editor's notes)  ep01\script.json
//!   ep01\prompts.json ep01\plan.json    ep01\memory.json
//! ```

use crate::{brain, commands as api, desktop::Desktop};
use anyhow::{Context, Result, ensure};
use ingod_contracts::Id;
use ingod_director::series::{self, Bible, Brief, Memory, Saved, Script};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, time::Instant};

mod outside;
pub(crate) mod pictures;

/// What the person gives. Minutes may have a decimal point (2.5).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Order {
    pub goal: String,
    pub idea: String,
    pub source: String,
    /// A text file to adapt (novel, script, notes), read as UTF-8.
    pub source_file: Option<String>,
    pub episodes: u16,
    pub min_minutes: f32,
    pub max_minutes: f32,
    /// Spoken language; blank is Thai.
    pub language: String,
    /// An installed film-language skill to follow (its folder name), or blank for none.
    pub film_language: String,
    /// A built-in series template to start from (its id from `series_templates`), or blank.
    pub template: String,
}

fn folder(desktop: &Desktop, series: Id) -> Result<PathBuf> {
    let dir = desktop.series_dir(series)?.join("series");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn episode_folder(dir: &Path, number: u16) -> Result<PathBuf> {
    let dir = dir.join(format!("ep{number:02}"));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let temp = path.with_extension("json.part");
    fs::write(&temp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&temp, path).with_context(|| format!("Could not save {}", path.display()))
}

fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path).with_context(|| format!("{} is missing; run the step before it first", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is not valid", path.display()))
}

fn say(text: &str) {
    eprintln!("series: {text}");
}

/// The project's facts the brain must respect: its shape, its saved pictures, the installed guides.
fn fill(desktop: &Desktop, series: Id, brief: &mut Brief) -> Result<()> {
    let aspect = match desktop.db(|s| s.series_aspect(series))?.as_str() {
        "vertical" => "vertical",
        "square" => "square",
        _ => "wide",
    };
    if let Some(template) = &brief.template
        && template.aspect != aspect
    {
        say(&format!("the template is {} but this project is {aspect}; the project's shape is used", template.aspect));
    }
    brief.aspect = aspect.into();
    brief.saved = desktop
        .db(|s| s.assets(series))?
        .into_iter()
        .filter(|a| matches!(a.kind.as_str(), "character" | "location" | "prop"))
        .map(|a| Saved { name: a.title, kind: a.kind })
        .fold(Vec::new(), |mut all, s| {
            if !all.contains(&s) {
                all.push(s);
            }
            all
        });
    brief.film_language = match brief.film_language_name.trim() {
        "" => String::new(),
        name => crate::skills::read(desktop, name, None).with_context(|| format!("Film-language skill \"{name}\""))?,
    };
    brief.h3_guide = crate::skills::h3_prompt_guide(desktop, false).unwrap_or_default();
    brief.clip_limit = clip_limit(desktop, series).unwrap_or(0);
    Ok(())
}

/// The longest clip, with a few pictures attached, that this PC renders at the project's size.
fn clip_limit(desktop: &Desktop, series: Id) -> Option<u16> {
    let film = desktop.db(|s| s.film(series)).ok()?;
    let (width, height) = film.resolution.render_size(film.aspect);
    let spec = ingod_contracts::RenderSpec {
        width,
        height,
        seconds: series::CLIP_SECONDS.1,
        audio: ingod_contracts::Audio::Generate,
        references: vec!["picture.png".into(); 3],
        ..Default::default()
    };
    let estimate = crate::clip_cost::estimate(desktop, &desktop.settings().ok()?, &spec, None).ok()?;
    // Nothing fits at this size: the queue goes down a size, so plan short clips.
    Some(estimate.max_seconds.unwrap_or(5))
}

fn brief_from(order: Order) -> Result<Brief> {
    let mut source = order.source;
    if let Some(file) = order.source_file.filter(|f| !f.trim().is_empty()) {
        let text = fs::read_to_string(file.trim()).with_context(|| format!("Could not read {file} as UTF-8 text"))?;
        source = if source.trim().is_empty() { text } else { format!("{source}\n\n{text}") };
    }
    let seconds = |m: f32| (m * 60.0).round().max(0.0) as u32;
    let template = match order.template.trim() {
        "" => None,
        id => Some(series::templates::find(id)?),
    };
    let mut brief = Brief {
        goal: order.goal,
        idea: order.idea,
        source,
        episodes: order.episodes,
        min_seconds: seconds(order.min_minutes),
        max_seconds: seconds(order.max_minutes),
        language: order.language,
        film_language_name: order.film_language,
        ..Brief::default()
    };
    if let Some(template) = template {
        brief.use_template(template);
    }
    Ok(brief)
}

/// The built-in series templates, filtered by category and words (both optional).
pub(crate) fn templates(category: &str, query: &str) -> Value {
    let mut found = series::templates::search(category, query);
    let mut note = "";
    if query.trim().is_empty() {
        note = "This is the whole list. To find a fitting one, pass query with one or two words of the person's idea.";
    }
    if found.is_empty() && !category.trim().is_empty() {
        found = series::templates::search("", query);
        note = "Nothing in that category; these are from the others.";
    }
    let found: Vec<Value> = found
        .into_iter()
        .take(if query.trim().is_empty() { usize::MAX } else { 12 })
        .map(|t| {
            json!({
                "id": t.id, "category": t.category, "title_th": t.title_th, "title_en": t.title_en,
                "summary_th": t.summary_th, "aspect": t.aspect, "episodes": t.episodes,
                "min_minutes": t.min_minutes, "max_minutes": t.max_minutes, "genre": t.genre,
            })
        })
        .collect();
    let mut answer = json!({"count": found.len(), "templates": found});
    if !note.is_empty() {
        answer["note"] = json!(note);
    }
    answer
}

/// Everything the Templates page shows: each template with its text in Thai and in English.
#[tauri::command]
pub fn story_templates() -> Vec<Value> {
    series::templates::all()
        .iter()
        .map(|t| {
            json!({
                "id": t.id, "category": t.category, "title_th": t.title_th, "title_en": t.title_en,
                "summary_th": t.summary_th, "aspect": t.aspect, "episodes": t.episodes,
                "min_minutes": t.min_minutes, "max_minutes": t.max_minutes,
                "th": series::templates::thai(&t.id),
                "en": {"idea": t.idea, "genre": t.genre, "tone": t.tone, "look": t.look, "engine": t.engine, "moments": t.moments},
            })
        })
        .collect()
}

/// Who writes the answers.
enum Writer {
    /// The brain chosen in the app.
    App,
    /// The agent that runs the CLI: its files, and what the person asked to change.
    Agent { dir: PathBuf, note: String },
}

/// One brain request through the writer, with the time it took on stderr.
fn brain_for<'a>(desktop: &'a Desktop, writer: &'a Writer, step: &'a str) -> impl FnMut(Value) -> Result<String> + 'a {
    let mut tries = 0;
    move |messages| {
        if let Writer::Agent { dir, note } = writer {
            return outside::answer(dir, step, note, &messages);
        }
        tries += 1;
        // A retry carries the reasons the last answer failed: show them, so a person can see why.
        let asked = messages[1]["content"].as_str().unwrap_or_default();
        if let Some(reasons) = asked.split_once("## It failed these checks\n").map(|(_, rest)| rest) {
            let reasons = reasons.split("\n\nSend the whole").next().unwrap_or_default();
            say(&format!("{step}: the last answer failed these checks:\n{reasons}"));
        }
        let settings = desktop.settings()?;
        let started = Instant::now();
        say(&format!("{step}: asking the brain (try {tries})"));
        let reply = brain::direct(desktop, &settings, messages);
        say(&format!("{step}: answer in {:.0} s", started.elapsed().as_secs_f32()));
        reply
    }
}

/// Step 1: the bible. Replaces an earlier bible of this project (its episodes stay as they are).
pub(crate) fn bible(desktop: &Desktop, series: Id, order: Order) -> Result<Value> {
    bible_from(desktop, series, brief_from(order)?, &Writer::App)
}

fn bible_from(desktop: &Desktop, series: Id, mut brief: Brief, writer: &Writer) -> Result<Value> {
    fill(desktop, series, &mut brief)?;
    brief.validate()?;
    let dir = folder(desktop, series)?;
    let bible = series::write_bible(&brief, &mut brain_for(desktop, writer, "The story: people, places, episodes"))?;
    save(&dir.join("brief.json"), &brief)?;
    save(&dir.join("bible.json"), &bible)?;
    let pictures: Vec<Value> = bible
        .missing_pictures(&brief.saved)
        .into_iter()
        .map(|(kind, name, prompt)| json!({"kind": kind, "name": name, "prompt": prompt}))
        .collect();
    save(&dir.join("pictures.json"), &pictures)?;
    Ok(json!({"folder": dir, "bible": bible, "pictures_to_make": pictures}))
}

/// Steps 2-4 for one episode: script, prompts, the episode in the project (unless `import` is
/// false) and the memory the next episode reads. Episode n needs episode n-1's memory.
/// A kept step's file, used again unless `fresh`, after it passes the same checks it passed when
/// written (a person may have edited it).
fn kept<T: DeserializeOwned>(path: &Path, fresh: bool, problems: impl Fn(&T) -> Vec<String>) -> Result<Option<T>> {
    if fresh || !path.is_file() {
        return Ok(None);
    }
    let value: T = load(path)?;
    let found = problems(&value);
    ensure!(found.is_empty(), "{} fails its checks; fix it or delete it:\n- {}", path.display(), found.join("\n- "));
    say(&format!("using the kept {}", path.display()));
    Ok(Some(value))
}

pub(crate) fn episode(desktop: &Desktop, series: Id, number: u16, import: bool, fresh: bool) -> Result<Value> {
    episode_by(desktop, series, number, import, fresh, &Writer::App)
}

fn episode_by(desktop: &Desktop, series: Id, number: u16, import: bool, fresh: bool, writer: &Writer) -> Result<Value> {
    let dir = folder(desktop, series)?;
    let mut brief: Brief = load(&dir.join("brief.json"))?;
    // Saved pictures, the skill text and the guide are read fresh: they may have changed.
    fill(desktop, series, &mut brief)?;
    let bible: Bible = load(&dir.join("bible.json"))?;
    let memory = memory_before(desktop, &dir, &brief, &bible, number, writer)?;
    let here = episode_folder(&dir, number)?;
    // Run again after a failure or a hand edit, the episode goes on from the files it already has.
    let script_file = here.join("script.json");
    let kept_script = kept(&script_file, fresh, |s: &Script| {
        if s.number == number { series::script_problems(&brief, &bible, s) } else { vec![format!("it is episode {}", s.number)] }
    })?;
    let new_script = kept_script.is_none();
    let script = match kept_script {
        Some(script) => script,
        None => {
            let draft = series::write_script(&brief, &bible, memory.as_ref(), number, &mut brain_for(desktop, writer, &format!("Episode {number}: the script")))?;
            save(&here.join("draft.json"), &draft)?;
            // An outside agent reads its own script over before it answers: a second long answer
            // would double the wait on a free model.
            let script = if matches!(writer, Writer::Agent { .. }) {
                draft
            } else {
                let step = format!("Episode {number}: story edit of the script");
                let revision = series::revise_script(&brief, &bible, memory.as_ref(), &draft, &mut brain_for(desktop, writer, &step))?;
                save(&here.join("review.json"), &revision.notes)?;
                revision.script
            };
            save(&script_file, &script)?;
            script
        }
    };
    let prompt_file = here.join("prompts.json");
    let prompts = match kept(&prompt_file, fresh || new_script, |p: &Vec<series::ClipPrompt>| {
        series::prompt_problems(&bible, &script, p)
    })? {
        Some(prompts) => prompts,
        None => {
            let prompts = series::write_prompts(&brief, &bible, &script, &mut brain_for(desktop, writer, &format!("Episode {number}: the clip prompts")))?;
            save(&prompt_file, &prompts)?;
            prompts
        }
    };
    let plan = series::episode_plan(&script, &prompts)?;
    // The same plan is imported once: a second run after a later step failed adds no copy.
    let plan_file = here.join("plan.json");
    let imported_file = here.join("imported.json");
    let same_plan = plan_file.is_file() && load::<Value>(&plan_file).ok() == serde_json::to_value(&plan).ok();
    let before: Option<Id> = if same_plan && imported_file.is_file() { load(&imported_file).ok() } else { None };
    save(&plan_file, &plan)?;
    let episode = match (import, before) {
        (false, _) => None,
        (true, Some(id)) => {
            say(&format!("this plan was already imported as episode {id}"));
            Some(id)
        }
        (true, None) => {
            let id = api::import_plan_with_audio(desktop, series, &serde_json::to_string(&plan)?, true)?;
            save(&imported_file, &id)?;
            Some(id)
        }
    };
    // The agent writes the memory when the next episode begins, so this one can be rendered now.
    if matches!(writer, Writer::App) {
        let next = write_memory(desktop, &brief, &bible, memory.as_ref(), &script, writer)?;
        save(&here.join("memory.json"), &next)?;
    }
    Ok(json!({
        "number": number,
        "episode": episode,
        "title": plan.title,
        "scenes": script.scenes.len(),
        "clips": script.scenes.iter().map(|s| s.clips.len()).sum::<usize>(),
        "seconds": script.seconds(),
        "story_notes": load::<Vec<Value>>(&here.join("review.json")).map(|n| n.len()).unwrap_or(0),
        "folder": here,
    }))
}

fn write_memory(desktop: &Desktop, brief: &Brief, bible: &Bible, before: Option<&Memory>, script: &Script, writer: &Writer) -> Result<Memory> {
    let step = format!("Episode {}: what the next episode must remember", script.number);
    series::write_memory(brief, bible, before, script, &mut brain_for(desktop, writer, &step))
}

/// What the episodes before `number` left behind, written now for one that has no memory yet.
fn memory_before(desktop: &Desktop, dir: &Path, brief: &Brief, bible: &Bible, number: u16, writer: &Writer) -> Result<Option<Memory>> {
    if number <= 1 {
        return Ok(None);
    }
    let here = dir.join(format!("ep{:02}", number - 1));
    let file = here.join("memory.json");
    if !file.is_file() && matches!(writer, Writer::Agent { .. }) {
        let before = memory_before(desktop, dir, brief, bible, number - 1, writer)?;
        let script: Script = load(&here.join("script.json"))?;
        save(&file, &write_memory(desktop, brief, bible, before.as_ref(), &script, writer)?)?;
    }
    load(&file).map(Some)
}

/// The whole line: the bible, then every episode in order.
pub(crate) fn run(desktop: &Desktop, series: Id, order: Order, import: bool) -> Result<Value> {
    let made = bible(desktop, series, order)?;
    let count = load::<Brief>(&folder(desktop, series)?.join("brief.json"))?.episodes;
    let mut episodes = Vec::new();
    for number in 1..=count {
        say(&format!("episode {number} of {count}"));
        episodes.push(episode(desktop, series, number, import, true)?);
    }
    Ok(json!({"bible": made, "episodes": episodes}))
}

/// The line with the agent as the writer, one step per call. A `brief` starts a new story (an older
/// one is put aside); `again` writes one episode anew, with the person's `note` on what to change.
pub(crate) fn next(desktop: &Desktop, series: Id, order: Option<Order>, again: Option<u16>, note: &str) -> Result<Value> {
    let dir = folder(desktop, series)?;
    let agent = dir.join("agent");
    let asked = agent.join("brief.json");
    if let Some(order) = order {
        let mut brief = brief_from(order)?;
        fill(desktop, series, &mut brief)?;
        brief.validate()?;
        // An agent often runs the same request file again: that goes on, it does not start over.
        let kept = if asked.is_file() { asked.clone() } else { dir.join("brief.json") };
        if !load::<Brief>(&kept).is_ok_and(|kept| same_order(&kept, &brief)) {
            outside::clear(&agent)?;
            put_aside(&dir)?;
            fs::create_dir_all(&agent)?;
            save(&asked, &brief)?;
        }
    }
    if asked.is_file() {
        let writer = Writer::Agent { dir: agent.clone(), note: note.to_owned() };
        return match bible_from(desktop, series, load(&asked)?, &writer) {
            Ok(made) => {
                outside::clear(&agent)?;
                Ok(json!({
                    "waiting": false, "finished": "The story", "story_file": dir.join("bible.json"),
                    "title": made["bible"]["title"], "logline": made["bible"]["logline"], "episodes": made["bible"]["episodes"],
                    "pictures_to_make": made["pictures_to_make"].as_array().map_or(0, Vec::len),
                    "do": "Tell the person the story and each episode in a line or two and ask if they want changes. To change it, edit only the lines it touches in story_file with your edit tool, or send series_next with a new brief. Then make the pictures with series_pictures (asks first), and run series_next for episode 1.",
                }))
            }
            Err(error) => waiting(error, series),
        };
    }
    ensure!(dir.join("bible.json").is_file(), "This project has no story yet: send series_next with a brief first");
    if let Some(number) = again {
        let old = dir.join(format!("ep{number:02}"));
        ensure!(old.is_dir(), "Episode {number} is not written yet");
        // The same request sent twice goes on with the rewrite it started.
        let rewriting = !old.join("imported.json").is_file()
            && fs::read_to_string(old.join("note.txt")).unwrap_or_default() == note.trim();
        if !rewriting {
            outside::clear(&agent)?;
            shelve(&dir, &old)?;
        }
    }
    let brief: Brief = load(&dir.join("brief.json"))?;
    let Some(number) = (1..=brief.episodes).find(|n| !dir.join(format!("ep{n:02}")).join("imported.json").is_file()) else {
        return Ok(json!({"waiting": false, "finished": "Every episode is written", "do": "Render what is not rendered yet: enqueue_episode, wait_episode, look, fix_clip, export_episode."}));
    };
    let note_file = episode_folder(&dir, number)?.join("note.txt");
    if !note.trim().is_empty() {
        fs::write(&note_file, note.trim())?;
    }
    let writer = Writer::Agent { dir: agent.clone(), note: fs::read_to_string(&note_file).unwrap_or_default() };
    match episode_by(desktop, series, number, true, false, &writer) {
        Ok(made) => {
            outside::clear(&agent)?;
            Ok(json!({
                "waiting": false, "finished": format!("Episode {number} of {} is written and in the project", brief.episodes),
                "episode": made["episode"], "title": made["title"], "clips": made["clips"], "seconds": made["seconds"],
                "do": format!("Tell the person what happens in it, how many clips it has, and ask before rendering: enqueue_episode episode={0}, then wait_episode episode={0}, then look at every clip. series_next writes the next episode.", made["episode"]),
            }))
        }
        Err(error) => waiting(error, series),
    }
}

/// Whether two orders ask for the same series; saved pictures and guides may have changed since.
fn same_order(a: &Brief, b: &Brief) -> bool {
    let key = |x: &Brief| {
        json!([x.goal, x.idea, x.source, x.episodes, x.min_seconds, x.max_seconds, x.language, x.film_language_name,
            x.template.as_ref().map(|t| &t.id)])
    };
    key(a) == key(b)
}

/// A step that waits for the agent is an answer, not a failure.
fn waiting(error: anyhow::Error, series: Id) -> Result<Value> {
    let open = error.downcast::<outside::Waiting>()?;
    let again = format!("series_next series={series}");
    Ok(json!({
        "waiting": true, "step": open.step, "task_file": open.task, "answer_file": open.answer, "problems": open.problems,
        "do": if open.problems.is_empty() {
            format!("Read all of task_file (it is long: read on until its end), write your answer as JSON to answer_file, then run this command: {again}")
        } else {
            format!("Not taken yet. What you wrote is still in answer_file: fix every line in problems there (task_file says how it must look), save it, then run this command: {again}")
        },
    }))
}

/// Move an older story out of the way; nothing is deleted.
fn put_aside(dir: &Path) -> Result<()> {
    if !dir.join("bible.json").is_file() {
        return Ok(());
    }
    let older = (1..).map(|n| dir.join(format!("older-{n}"))).find(|p| !p.exists()).context("No free folder name")?;
    fs::create_dir(&older)?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with("older-") {
            fs::rename(entry.path(), older.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn shelve(dir: &Path, episode: &Path) -> Result<()> {
    let name = episode.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let to = (1..).map(|n| dir.join(format!("{name}-older-{n}"))).find(|p| !p.exists()).context("No free folder name")?;
    Ok(fs::rename(episode, to)?)
}

/// What the series folder holds so far.
pub(crate) fn status(desktop: &Desktop, series: Id) -> Result<Value> {
    let dir = folder(desktop, series)?;
    ensure!(dir.join("bible.json").is_file(), "This project has no series bible yet");
    let mut brief: Brief = load(&dir.join("brief.json"))?;
    fill(desktop, series, &mut brief)?; // the pictures saved since the story was written
    let bible: Bible = load(&dir.join("bible.json"))?;
    let written = desktop.db(|s| s.board(None))?.episodes;
    let id = |n: u16| written.iter().filter(|e| e.series_id == series && e.number == i64::from(n)).map(|e| e.id).max();
    let episodes: Vec<Value> = (1..=brief.episodes)
        .map(|n| {
            let here = dir.join(format!("ep{n:02}"));
            json!({
                "number": n,
                "episode": id(n),
                "script": here.join("script.json").is_file(),
                "prompts": here.join("prompts.json").is_file(),
                "plan": here.join("plan.json").is_file(),
                "in_project": here.join("imported.json").is_file(),
            })
        })
        .collect();
    let pictures = bible.missing_pictures(&brief.saved).len();
    let next = episodes.iter().position(|e| e["in_project"] == false).map(|n| n + 1);
    Ok(json!({
        "folder": dir,
        "title": bible.title,
        "episodes": episodes,
        "pictures_to_make": pictures,
        "do": match next {
            _ if pictures > 0 => format!("Make the {pictures} missing pictures: series_pictures series={series} (asks first)."),
            Some(n) => format!("For a written episode, with its id from `episode` above: enqueue_episode episode=ID renders it, wait_episode episode=ID shows its clips, export_episode episode=ID gives its video. To write episode {n}: series_next series={series}."),
            None => "Every episode is written. With its id from `episode` above: enqueue_episode episode=ID renders it, wait_episode episode=ID shows its clips, export_episode episode=ID gives its video.".to_owned(),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_request_sent_twice_goes_on_and_a_new_one_starts_over() -> Result<()> {
        let root = tempfile::tempdir()?;
        let desktop = Desktop::open(root.path().to_owned())?;
        let project = desktop.db(|s| s.create_series("ตลาด", ""))?;
        let order = |idea: &str| Order { idea: idea.into(), episodes: 2, min_minutes: 0.5, max_minutes: 0.75, ..Order::default() };
        let first = next(&desktop, project, Some(order("แมวหาย")), None, "")?;
        assert_eq!(first["waiting"], true);
        assert_eq!(first["problems"], json!([]));
        assert!(first["do"].as_str().unwrap().contains(&format!("series_next series={project}")));
        let answer = PathBuf::from(first["answer_file"].as_str().unwrap());

        fs::write(&answer, "{}")?;
        let second = next(&desktop, project, Some(order("แมวหาย")), None, "")?;
        assert!(!second["problems"].as_array().unwrap().is_empty(), "the answer was read, not thrown away");

        fs::write(&answer, "{}")?;
        let other = next(&desktop, project, Some(order("หมาหาย")), None, "")?;
        assert_eq!(other["problems"], json!([]), "a new story starts from its own task");
        assert!(folder(&desktop, project)?.join("answer-not-used.json").is_file(), "the unread answer is kept");
        Ok(())
    }
}
