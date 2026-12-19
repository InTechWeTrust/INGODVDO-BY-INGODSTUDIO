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
    Ok(())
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
    let found: Vec<Value> = series::templates::search(category, query)
        .into_iter()
        .map(|t| {
            json!({
                "id": t.id, "category": t.category, "title_th": t.title_th, "title_en": t.title_en,
                "summary_th": t.summary_th, "aspect": t.aspect, "episodes": t.episodes,
                "min_minutes": t.min_minutes, "max_minutes": t.max_minutes, "genre": t.genre,
            })
        })
        .collect();
    json!({"count": found.len(), "templates": found})
}

/// One brain request through the app's chosen brain, with the time it took on stderr.
fn brain_for<'a>(desktop: &'a Desktop, step: &'a str) -> impl FnMut(Value) -> Result<String> + 'a {
    let mut tries = 0;
    move |messages| {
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
    let mut brief = brief_from(order)?;
    fill(desktop, series, &mut brief)?;
    brief.validate()?;
    let dir = folder(desktop, series)?;
    let bible = series::write_bible(&brief, &mut brain_for(desktop, "bible"))?;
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
    let dir = folder(desktop, series)?;
    let mut brief: Brief = load(&dir.join("brief.json"))?;
    // Saved pictures, the skill text and the guide are read fresh: they may have changed.
    fill(desktop, series, &mut brief)?;
    let bible: Bible = load(&dir.join("bible.json"))?;
    let memory: Option<Memory> = match number {
        1 => None,
        n => Some(load(&dir.join(format!("ep{:02}", n - 1)).join("memory.json"))?),
    };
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
            let draft = series::write_script(&brief, &bible, memory.as_ref(), number, &mut brain_for(desktop, "script"))?;
            save(&here.join("draft.json"), &draft)?;
            let revision = series::revise_script(&brief, &bible, memory.as_ref(), &draft, &mut brain_for(desktop, "story edit"))?;
            save(&here.join("review.json"), &revision.notes)?;
            save(&script_file, &revision.script)?;
            revision.script
        }
    };
    let prompt_file = here.join("prompts.json");
    let prompts = match kept(&prompt_file, fresh || new_script, |p: &Vec<series::ClipPrompt>| {
        series::prompt_problems(&bible, &script, p)
    })? {
        Some(prompts) => prompts,
        None => {
            let prompts = series::write_prompts(&brief, &bible, &script, &mut brain_for(desktop, "prompts"))?;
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
    let next = series::write_memory(&brief, &bible, memory.as_ref(), &script, &mut brain_for(desktop, "memory"))?;
    save(&here.join("memory.json"), &next)?;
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

/// What the series folder holds so far.
pub(crate) fn status(desktop: &Desktop, series: Id) -> Result<Value> {
    let dir = folder(desktop, series)?;
    ensure!(dir.join("bible.json").is_file(), "This project has no series bible yet");
    let brief: Brief = load(&dir.join("brief.json"))?;
    let bible: Bible = load(&dir.join("bible.json"))?;
    let episodes: Vec<Value> = (1..=brief.episodes)
        .map(|n| {
            let here = dir.join(format!("ep{n:02}"));
            json!({
                "number": n,
                "script": here.join("script.json").is_file(),
                "prompts": here.join("prompts.json").is_file(),
                "plan": here.join("plan.json").is_file(),
                "memory": here.join("memory.json").is_file(),
            })
        })
        .collect();
    Ok(json!({
        "folder": dir,
        "title": bible.title,
        "episodes": episodes,
        "pictures_to_make": bible.missing_pictures(&brief.saved).len(),
    }))
}
