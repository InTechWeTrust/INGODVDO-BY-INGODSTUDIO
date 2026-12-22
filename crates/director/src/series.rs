// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The series line: a goal, an idea or a source text (novel, script, notes) becomes a story bible,
//! then each episode becomes a script, clip prompts and a memory the next episode reads. Every step
//! is one brain request answered in JSON and checked here; a failed check is sent back to the brain
//! with the reasons, up to three times, before the step gives up. Nothing here saves or renders.

use super::{EpisodeDraft, SceneDraft, ShotDraft};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

mod check;
pub mod templates;
mod text;
#[cfg(test)]
mod tests;

pub use check::{speaking_seconds, spoken_units};

pub const MAX_EPISODES: u16 = 30;
/// Shortest and longest episode the line plans for, in seconds.
pub const EPISODE_SECONDS: (u32, u32) = (30, 1200);
const MAX_SOURCE_CHARS: usize = 150_000;
const MAX_GUIDE_CHARS: usize = 40_000;
const ATTEMPTS: usize = 3;
/// What a retry adds to the request: the last answer, then why it failed. A caller that keeps
/// answers cuts a message here to get the request itself back.
pub const PREVIOUS_ANSWER: &str = "\n\n## Your previous answer\n";
pub const FAILED_CHECKS: &str = "\n\n## It failed these checks\n";
/// Only some clips of an answer go back: what was written for them, then the same list.
pub const FIRST_PROMPTS: &str = "\n\n## Your first prompts for these clips\n";
pub const FAILED_CLIPS: &str = "\n\n## They failed these checks\n";
/// The renderer's own limit for one clip, in seconds.
pub const CLIP_SECONDS: (u16, u16) = (3, 15);
/// Clips per prompt request: small enough for a slow, careful model to answer in one go.
const PROMPT_BATCH: usize = 8;

/// What the person asked for. `film_language` holds the text of a film-language skill, if one is on.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Brief {
    /// The aim: audience, platform, purpose, feeling ("a Thai revenge microdrama for Facebook").
    pub goal: String,
    /// The idea or concept in the person's words.
    pub idea: String,
    /// A novel, a script or notes to adapt. Kept as the story; the line does not invent over it.
    pub source: String,
    pub episodes: u16,
    pub min_seconds: u32,
    pub max_seconds: u32,
    /// The longest clip this PC renders at the project's size; 0 is the renderer's own limit.
    pub clip_limit: u16,
    /// The language people speak in the film (and the language of the script notes).
    pub language: String,
    /// vertical, wide or square.
    pub aspect: String,
    pub film_language_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub film_language: String,
    /// Pictures already saved in the project; their names are used exactly.
    pub saved: Vec<Saved>,
    /// The installed MiniMax H3 prompt guide, given to the prompt step only.
    #[serde(skip)]
    pub h3_guide: String,
    /// A series template the person picked; kept whole in brief.json so later episodes read the
    /// same one even if the built-in list changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<templates::Template>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Saved {
    pub name: String,
    pub kind: String,
}

impl Brief {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            [&self.goal, &self.idea, &self.source].iter().any(|t| !t.trim().is_empty()) || self.template.is_some(),
            "Give a goal, an idea, a source text or a template"
        );
        ensure!((1..=MAX_EPISODES).contains(&self.episodes), "Choose 1–{MAX_EPISODES} episodes");
        let (low, high) = EPISODE_SECONDS;
        ensure!(
            low <= self.min_seconds && self.min_seconds <= self.max_seconds && self.max_seconds <= high,
            "Episode length must be a range within {low} s–{} min",
            high / 60
        );
        ensure!(self.source.chars().count() <= MAX_SOURCE_CHARS, "The source text is longer than {MAX_SOURCE_CHARS} characters; split it");
        ensure!(self.film_language.chars().count() <= MAX_GUIDE_CHARS, "The film-language skill text is too long");
        ensure!(["vertical", "wide", "square"].contains(&self.aspect.as_str()), "Unknown shape {}", self.aspect);
        Ok(())
    }

    /// Take a template: its order (episodes, length) fills what the person left at zero.
    pub fn use_template(&mut self, template: &templates::Template) {
        if self.episodes == 0 {
            self.episodes = template.episodes;
        }
        if self.min_seconds == 0 && self.max_seconds == 0 {
            self.min_seconds = (template.min_minutes * 60.0).round() as u32;
            self.max_seconds = (template.max_minutes * 60.0).round() as u32;
        }
        self.template = Some(template.clone());
    }

    /// The longest clip a script may ask for.
    pub fn longest_clip(&self) -> u16 {
        match self.clip_limit {
            0 => CLIP_SECONDS.1,
            seconds => seconds.clamp(CLIP_SECONDS.0, CLIP_SECONDS.1),
        }
    }

    pub fn language(&self) -> &str {
        match self.language.trim() {
            "" => "Thai",
            other => other,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Bible {
    pub title: String,
    pub logline: String,
    pub genre: String,
    pub tone: String,
    pub audience: String,
    pub world: String,
    /// One palette, one kind of light, one motif for the whole series.
    pub look: String,
    /// What the whole series is about and how it ends.
    pub arc: String,
    pub characters: Vec<Character>,
    pub places: Vec<Place>,
    pub props: Vec<Prop>,
    pub episodes: Vec<EpisodeBeat>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Character {
    pub name: String,
    pub role: String,
    pub age: String,
    pub gender: String,
    pub look: String,
    pub wardrobe: String,
    pub voice: String,
    pub personality: String,
    pub want: String,
    /// Other looks of the same person (younger self, a uniform, a disguise), each saved as its own picture.
    pub variants: Vec<Variant>,
    /// English picture prompt for the character sheet when no picture is saved.
    pub picture_prompt: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Variant {
    pub name: String,
    /// Only what differs from the main look.
    pub change: String,
    pub picture_prompt: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Place {
    pub name: String,
    pub look: String,
    /// Fixed things that stay put in every shot here (doors, windows, the counter, where light comes from).
    pub layout: String,
    pub variants: Vec<Variant>,
    pub picture_prompt: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Prop {
    pub name: String,
    pub look: String,
    pub picture_prompt: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct EpisodeBeat {
    pub number: u16,
    pub title: String,
    pub premise: String,
    pub turn: String,
    /// The open question the episode ends on.
    pub hook: String,
}

impl Bible {
    /// Every name a clip may use: characters and their looks, places and their variants, props.
    pub fn names(&self) -> Names {
        let mut names = Names::default();
        for c in &self.characters {
            names.characters.push(c.name.clone());
            names.characters.extend(c.variants.iter().map(|v| v.name.clone()));
            names.people.push((c.name.clone(), c.variants.iter().map(|v| v.name.clone()).collect()));
        }
        for p in &self.places {
            names.places.push(p.name.clone());
            names.places.extend(p.variants.iter().map(|v| v.name.clone()));
        }
        names.props.extend(self.props.iter().map(|p| p.name.clone()));
        names
    }

    /// Pictures the series needs that the project does not have yet, with their prompts.
    pub fn missing_pictures(&self, saved: &[Saved]) -> Vec<(String, String, String)> {
        let have = |name: &str| saved.iter().any(|s| s.name == name);
        let mut out = Vec::new();
        for c in &self.characters {
            if !have(&c.name) {
                out.push(("character".into(), c.name.clone(), c.picture_prompt.clone()));
            }
            for v in c.variants.iter().filter(|v| !have(&v.name)) {
                out.push(("character".into(), v.name.clone(), v.picture_prompt.clone()));
            }
        }
        for p in &self.places {
            if !have(&p.name) {
                out.push(("location".into(), p.name.clone(), p.picture_prompt.clone()));
            }
            for v in p.variants.iter().filter(|v| !have(&v.name)) {
                out.push(("location".into(), v.name.clone(), v.picture_prompt.clone()));
            }
        }
        for p in self.props.iter().filter(|p| !have(&p.name)) {
            out.push(("prop".into(), p.name.clone(), p.picture_prompt.clone()));
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct Names {
    pub characters: Vec<String>,
    pub places: Vec<String>,
    pub props: Vec<String>,
    /// Each person with the names of their other looks.
    pub people: Vec<(String, Vec<String>)>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Script {
    pub number: u16,
    pub title: String,
    pub synopsis: String,
    /// The last moment, the question left open.
    pub cliffhanger: String,
    pub scenes: Vec<Scene>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Scene {
    pub title: String,
    pub place: String,
    pub time: String,
    /// What changes in this scene; a scene that changes nothing is cut.
    pub purpose: String,
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Clip {
    pub title: String,
    /// hook, dialogue, action, insert, reveal or payoff.
    pub beat: String,
    pub seconds: u16,
    /// A fresh picture (new place, time jump, new angle); otherwise it opens on the last frame before it.
    pub hard_cut: bool,
    pub characters: Vec<String>,
    pub props: Vec<String>,
    /// Size, angle and lens, e.g. "medium close-up, eye level, 50 mm".
    pub shot: String,
    /// One camera move.
    pub camera: String,
    /// What happens, in the script's language.
    pub action: String,
    pub lines: Vec<Line>,
    pub sound: String,
    /// Where people stand, what they hold and which way they face when the clip ends.
    pub end_state: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Line {
    pub speaker: String,
    /// How it is said (low, shaking, through a smile).
    pub delivery: String,
    pub text: String,
    /// Heard but not seen: phone, behind a door, a thought.
    pub off_screen: bool,
}

/// The story editor's pass over a script: what was wrong and the whole fixed script.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Revision {
    pub notes: Vec<Note>,
    pub script: Script,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Note {
    /// "scene.clip" of the draft, or blank for the whole episode.
    pub clip: String,
    pub problem: String,
    pub fix: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct ClipPrompt {
    /// "scene.clip", both counted from 1.
    pub clip: String,
    pub prompt: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Memory {
    /// Episodes this memory covers.
    pub through_episode: u16,
    pub story_so_far: String,
    pub characters: Vec<State>,
    pub props: Vec<State>,
    /// Questions, promises and threats still open.
    pub open_threads: Vec<String>,
    /// What has been settled and must not be undone.
    pub settled: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct State {
    pub name: String,
    /// Where they are, what they wear and hold, injuries, what they know, how they feel.
    pub now: String,
}

impl Script {
    pub fn seconds(&self) -> u32 {
        self.scenes.iter().flat_map(|s| &s.clips).map(|c| u32::from(c.seconds)).sum()
    }

    pub fn clips(&self) -> impl Iterator<Item = (String, &Scene, &Clip)> {
        self.scenes.iter().enumerate().flat_map(|(si, scene)| {
            scene.clips.iter().enumerate().map(move |(ci, clip)| (format!("{}.{}", si + 1, ci + 1), scene, clip))
        })
    }
}

/// One brain request: a system brief and one user message.
pub type Respond<'a> = dyn FnMut(Value) -> Result<String> + 'a;

fn ask<T: DeserializeOwned>(
    system: &str,
    user: &str,
    respond: &mut Respond<'_>,
    check: impl Fn(&T) -> Vec<String>,
) -> Result<T> {
    let mut message = user.to_owned();
    let mut problems = Vec::new();
    for _ in 0..ATTEMPTS {
        let reply = respond(json!([{"role": "system", "content": system}, {"role": "user", "content": message}]))?;
        problems = match super::decode::<T>(&reply) {
            Ok(value) => {
                let found = check(&value);
                if found.is_empty() {
                    return Ok(value);
                }
                found
            }
            Err(error) => vec![format!("{error:#}")],
        };
        // The ChatGPT path takes one user message, so the retry carries the last answer itself.
        message = format!(
            "{user}{PREVIOUS_ANSWER}{reply}{FAILED_CHECKS}- {}\n\nSend the whole JSON again with every problem fixed. JSON only.",
            problems.join("\n- ")
        );
    }
    bail!("The brain's answer failed its checks {ATTEMPTS} times: {}", problems.join("; "))
}

/// Step 1: the story bible.
pub fn write_bible(brief: &Brief, respond: &mut Respond<'_>) -> Result<Bible> {
    brief.validate()?;
    let user = text::bible_request(brief);
    ask(&text::system(brief), &user, respond, |bible: &Bible| check::bible(brief, bible))
}

/// Step 2: one episode's script, from the bible and what the earlier episodes left.
pub fn write_script(
    brief: &Brief,
    bible: &Bible,
    memory: Option<&Memory>,
    number: u16,
    respond: &mut Respond<'_>,
) -> Result<Script> {
    brief.validate()?;
    ensure!(
        bible.episodes.iter().any(|e| e.number == number),
        "The bible has no episode {number}"
    );
    let user = text::script_request(brief, bible, memory, number);
    let names = bible.names();
    let mut script: Script = ask(&text::system(brief), &user, respond, |script: &Script| {
        check::script(brief, &names, number, script)
    })?;
    script.number = number;
    // The first clip of an episode starts from nothing.
    if let Some(first) = script.scenes.first_mut().and_then(|s| s.clips.first_mut()) {
        first.hard_cut = true;
    }
    Ok(script)
}

/// The checks a kept (perhaps hand-edited) script must still pass; empty when it is fine.
pub fn script_problems(brief: &Brief, bible: &Bible, script: &Script) -> Vec<String> {
    check::script(brief, &bible.names(), script.number, script)
}

/// The checks kept prompts must still pass against their script; empty when they are fine.
pub fn prompt_problems(bible: &Bible, script: &Script, prompts: &[ClipPrompt]) -> Vec<String> {
    let ids: Vec<String> = script.clips().map(|(id, _, _)| id).collect();
    check::prompts(bible, script, &ids, prompts)
}

/// Step 2b: the story editor reads the draft as a whole (props in hand, places, repeats, pace,
/// spoken lines) and returns the notes with the fixed script, which passes the same checks.
pub fn revise_script(
    brief: &Brief,
    bible: &Bible,
    memory: Option<&Memory>,
    draft: &Script,
    respond: &mut Respond<'_>,
) -> Result<Revision> {
    let number = draft.number;
    let user = text::revise_request(brief, bible, memory, draft);
    let names = bible.names();
    let mut revision: Revision = ask(&text::system(brief), &user, respond, |r: &Revision| {
        check::script(brief, &names, number, &r.script)
    })?;
    revision.script.number = number;
    if let Some(first) = revision.script.scenes.first_mut().and_then(|s| s.clips.first_mut()) {
        first.hard_cut = true;
    }
    Ok(revision)
}

/// Step 3: English clip prompts for the renderer, a few clips per request.
pub fn write_prompts(
    brief: &Brief,
    bible: &Bible,
    script: &Script,
    respond: &mut Respond<'_>,
) -> Result<Vec<ClipPrompt>> {
    let clips: Vec<_> = script.clips().collect();
    let mut prompts: Vec<ClipPrompt> = Vec::with_capacity(clips.len());
    for batch in clips.chunks(PROMPT_BATCH) {
        let ids: Vec<String> = batch.iter().map(|(id, _, _)| id.clone()).collect();
        let previous = prompts.last().map(|p| p.prompt.as_str());
        let user = text::prompt_request(brief, bible, script, &ids, previous);
        #[derive(Deserialize)]
        struct Reply {
            prompts: Vec<ClipPrompt>,
        }
        // The first answer only has to cover the right clips; good prompts are kept and only the
        // clips that fail go back, so fixing one clip cannot break another.
        let first: Reply = ask(&text::system(brief), &user, respond, |reply: &Reply| {
            let given: Vec<&str> = reply.prompts.iter().map(|p| p.clip.as_str()).collect();
            if given == ids.iter().map(String::as_str).collect::<Vec<_>>() {
                Vec::new()
            } else {
                vec![format!("Give exactly one prompt per clip, in this order: {}", ids.join(", "))]
            }
        })?;
        let problems = check::prompts(bible, script, &ids, &first.prompts);
        let mut bad: Vec<String> =
            ids.iter().filter(|id| problems.iter().any(|p| p.starts_with(&format!("Clip {id}:")))).cloned().collect();
        if bad.is_empty() && !problems.is_empty() {
            bad = ids.clone();
        }
        let mut fixed: Vec<ClipPrompt> = Vec::new();
        if !bad.is_empty() {
            let reasons: Vec<&String> =
                problems.iter().filter(|p| bad.iter().any(|id| p.starts_with(&format!("Clip {id}:")))).collect();
            let shown: Vec<&ClipPrompt> = first.prompts.iter().filter(|p| bad.contains(&p.clip)).collect();
            let again = format!(
                "{}{FIRST_PROMPTS}{}{FAILED_CLIPS}- {}\n\nWrite these clips again with every problem fixed. JSON only.",
                text::prompt_request(brief, bible, script, &bad, previous),
                serde_json::to_string_pretty(&shown).unwrap_or_default(),
                reasons.iter().map(|r| r.as_str()).collect::<Vec<_>>().join("\n- ")
            );
            let reply: Reply = ask(&text::system(brief), &again, respond, |reply: &Reply| {
                check::prompts(bible, script, &bad, &reply.prompts)
            })?;
            fixed = reply.prompts;
        }
        for prompt in first.prompts {
            match fixed.iter().position(|f| f.clip == prompt.clip) {
                Some(at) => prompts.push(fixed.remove(at)),
                None => prompts.push(prompt),
            }
        }
    }
    Ok(prompts)
}

/// Step 4: what the next episode must remember.
pub fn write_memory(
    brief: &Brief,
    bible: &Bible,
    memory: Option<&Memory>,
    script: &Script,
    respond: &mut Respond<'_>,
) -> Result<Memory> {
    let user = text::memory_request(brief, bible, memory, script);
    let mut next: Memory = ask(&text::system(brief), &user, respond, |m: &Memory| check::memory(bible, m))?;
    next.through_episode = script.number;
    Ok(next)
}

/// The episode as an INGODVDO episode plan, ready for `import_episode`.
pub fn episode_plan(script: &Script, prompts: &[ClipPrompt]) -> Result<EpisodeDraft> {
    let mut scenes = Vec::new();
    for (si, scene) in script.scenes.iter().enumerate() {
        let mut shots = Vec::new();
        for (ci, clip) in scene.clips.iter().enumerate() {
            let id = format!("{}.{}", si + 1, ci + 1);
            let Some(prompt) = prompts.iter().find(|p| p.clip == id) else {
                bail!("No prompt for clip {id}");
            };
            shots.push(ShotDraft {
                title: format!("{id} {}", clip.title.trim()).chars().take(160).collect(),
                prompt: prompt.prompt.trim().to_owned(),
                seconds: clip.seconds,
                continue_previous: !clip.hard_cut,
                hard_cut: clip.hard_cut,
            });
        }
        let title = match scene.time.trim() {
            "" => scene.title.trim().to_owned(),
            time => format!("{} · {time}", scene.title.trim()),
        };
        scenes.push(SceneDraft { title: title.chars().take(160).collect(), shots });
    }
    let title = format!("EP{:02} {}", script.number, script.title.trim());
    Ok(EpisodeDraft {
        title: title.chars().take(160).collect(),
        synopsis: script.synopsis.chars().take(4000).collect(),
        scenes,
    })
}
