// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Checks on each brain answer. Each returns plain sentences the brain can act on; empty means pass.

use super::{Bible, Brief, ClipPrompt, Memory, Names, Script};
use std::collections::BTreeSet;

const MAX_SCENES: usize = 40;
const MAX_CLIPS: usize = 100;
const MAX_PROMPT_CHARS: usize = 6000;
/// Thai base letters a person says in a second at a natural pace (marks above and below not counted).
const THAI_PER_SECOND: f32 = 10.0;
const CJK_PER_SECOND: f32 = 5.0;
const WORDS_PER_SECOND: f32 = 2.5;
/// A line ends this long before its clip does.
const SPARE_SECONDS: f32 = 1.0;

fn thai_mark(c: char) -> bool {
    matches!(c, '\u{0E31}' | '\u{0E34}'..='\u{0E3A}' | '\u{0E47}'..='\u{0E4E}')
}

fn cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}')
}

/// (Thai letters, CJK characters, other words) in a spoken line.
pub fn spoken_units(text: &str) -> (usize, usize, usize) {
    let thai = text.chars().filter(|&c| ('\u{0E01}'..='\u{0E5B}').contains(&c) && !thai_mark(c)).count();
    let east = text.chars().filter(|&c| cjk(c)).count();
    let words = text
        .split(|c: char| c.is_whitespace() || ('\u{0E00}'..='\u{0E7F}').contains(&c) || cjk(c))
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count();
    (thai, east, words)
}

/// About how long a line takes to say.
pub fn speaking_seconds(text: &str) -> f32 {
    let (thai, east, words) = spoken_units(text);
    thai as f32 / THAI_PER_SECOND + east as f32 / CJK_PER_SECOND + words as f32 / WORDS_PER_SECOND
}

fn bad_name(name: &str) -> bool {
    let name = name.trim();
    name.is_empty() || name.chars().count() > 60 || name.contains(['<', '>', '[', ']', '{', '}', '/', '\\', '"'])
}

pub(super) fn bible(brief: &Brief, bible: &Bible) -> Vec<String> {
    let mut out = Vec::new();
    for (field, value) in [("title", &bible.title), ("logline", &bible.logline), ("look", &bible.look), ("arc", &bible.arc)] {
        if value.trim().is_empty() {
            out.push(format!("`{field}` is empty"));
        }
    }
    if bible.characters.is_empty() || bible.characters.len() > 20 {
        out.push("Give 1–20 characters".into());
    }
    if bible.places.is_empty() {
        out.push("Give at least one place".into());
    }
    let saved = |name: &str| brief.saved.iter().any(|s| s.name == name);
    let mut seen = BTreeSet::new();
    let mut named = |kind: &str, name: &str, prompt: &str, out: &mut Vec<String>| {
        if bad_name(name) {
            out.push(format!("{kind} name \"{name}\" must be 1–60 characters without < > [ ] {{ }} / \\ or quotes"));
        } else if !seen.insert(name.trim().to_owned()) {
            out.push(format!("The name \"{name}\" is used twice; every character, look, place and prop needs its own name"));
        }
        if prompt.trim().is_empty() && !saved(name) {
            out.push(format!("{kind} \"{name}\" has no `picture_prompt`"));
        }
    };
    for c in &bible.characters {
        named("Character", &c.name, &c.picture_prompt, &mut out);
        if c.voice.trim().is_empty() {
            out.push(format!("Character \"{}\" has no `voice`", c.name));
        }
        for v in &c.variants {
            named("Look", &v.name, &v.picture_prompt, &mut out);
        }
    }
    for p in &bible.places {
        named("Place", &p.name, &p.picture_prompt, &mut out);
        for v in &p.variants {
            named("Place variant", &v.name, &v.picture_prompt, &mut out);
        }
    }
    for p in &bible.props {
        named("Prop", &p.name, &p.picture_prompt, &mut out);
    }
    let numbers: Vec<u16> = bible.episodes.iter().map(|e| e.number).collect();
    let wanted: Vec<u16> = (1..=brief.episodes).collect();
    if numbers != wanted {
        out.push(format!("`episodes` must list episodes 1 to {} in order, one each", brief.episodes));
    }
    for e in &bible.episodes {
        if e.title.trim().is_empty() || e.premise.trim().is_empty() || e.hook.trim().is_empty() {
            out.push(format!("Episode {} needs a title, a premise and a hook", e.number));
        }
    }
    out
}

fn person_of<'a>(names: &'a Names, name: &str) -> Option<&'a str> {
    names
        .people
        .iter()
        .find(|(main, looks)| main == name || looks.iter().any(|l| l == name))
        .map(|(main, _)| main.as_str())
}

pub(super) fn script(brief: &Brief, names: &Names, number: u16, script: &Script) -> Vec<String> {
    let mut out = Vec::new();
    if script.title.trim().is_empty() || script.cliffhanger.trim().is_empty() {
        out.push("Give the episode a `title` and a `cliffhanger`".into());
    }
    if script.number != 0 && script.number != number {
        out.push(format!("This is episode {number}, not {}", script.number));
    }
    if script.scenes.is_empty() || script.scenes.len() > MAX_SCENES {
        out.push(format!("Use 1–{MAX_SCENES} scenes"));
    }
    let clips = script.scenes.iter().map(|s| s.clips.len()).sum::<usize>();
    if clips > MAX_CLIPS {
        out.push(format!("{clips} clips is too many; an episode has at most {MAX_CLIPS}"));
    }
    let total = script.seconds();
    if total < brief.min_seconds || total > brief.max_seconds {
        out.push(format!(
            "The clips add up to {total} s; the episode must run {}–{} s. Add or cut clips (do not stretch clips past what happens in them)",
            brief.min_seconds, brief.max_seconds
        ));
    }
    for (si, scene) in script.scenes.iter().enumerate() {
        if scene.clips.is_empty() {
            out.push(format!("Scene {} has no clips", si + 1));
        }
        if !names.places.contains(&scene.place) {
            out.push(format!("Scene {}: place \"{}\" is not in the places list; use one exactly as written there", si + 1, scene.place));
        }
    }
    for (id, _, clip) in script.clips() {
        let (shortest, longest) = (super::CLIP_SECONDS.0, brief.longest_clip());
        if !(shortest..=longest).contains(&clip.seconds) {
            out.push(format!("Clip {id}: {} s; a clip runs {shortest}–{longest} s on this PC", clip.seconds));
        }
        for (field, value) in [("shot", &clip.shot), ("camera", &clip.camera), ("action", &clip.action), ("end_state", &clip.end_state)] {
            if value.trim().is_empty() {
                out.push(format!("Clip {id}: `{field}` is empty"));
            }
        }
        for name in &clip.characters {
            if !names.characters.contains(name) {
                out.push(format!("Clip {id}: \"{name}\" is not in the characters list"));
            }
        }
        let people: BTreeSet<&str> = clip.characters.iter().filter_map(|n| person_of(names, n)).collect();
        if people.len() < clip.characters.len() {
            out.push(format!("Clip {id}: list each person once, by the one look they have in this clip"));
        }
        for name in &clip.props {
            if !names.props.contains(name) {
                out.push(format!("Clip {id}: prop \"{name}\" is not in the props list"));
            }
        }
        let mut talk = 0.0;
        for line in &clip.lines {
            let text = line.text.trim();
            if text.is_empty() || text.contains(['<', '>', '{', '}']) {
                out.push(format!("Clip {id}: a line is empty or has < > {{ }} in it"));
            }
            if person_of(names, &line.speaker).is_none() {
                out.push(format!("Clip {id}: speaker \"{}\" is not a character", line.speaker));
            } else if !line.off_screen && !clip.characters.contains(&line.speaker) {
                out.push(format!(
                    "Clip {id}: \"{}\" speaks on screen, so write the speaker exactly as listed in this clip's `characters` (same look), or mark the line `off_screen`",
                    line.speaker
                ));
            }
            talk += speaking_seconds(text);
        }
        if !clip.lines.is_empty() && talk + SPARE_SECONDS > f32::from(clip.seconds) {
            out.push(format!(
                "Clip {id}: the lines take about {talk:.1} s to say, plus {SPARE_SECONDS:.0} s spare, in a {} s clip. Shorten the lines or lengthen the clip",
                clip.seconds
            ));
        }
    }
    out
}

/// Names of the bible's people, looks and props that appear in a prompt, longest first, so
/// "มายา" inside "มายา ชุดนักเรียน" is not counted twice.
/// The prompt without its spoken lines: the app attaches no picture for a name said aloud.
fn outside_lines(prompt: &str) -> String {
    let mut out = String::new();
    let mut rest = prompt;
    while let Some(open) = rest.find("<d>") {
        out.push_str(&rest[..open]);
        out.push(' ');
        rest = match rest[open..].find("</d>") {
            Some(close) => &rest[open + close + 4..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// Every bible name in the prompt outside its spoken lines, longest first (a place such as
/// หน้าบ้านยายเพ็ญ is not ยายเพ็ญ), and what is left once they are taken out.
fn named_in(bible: &Bible, prompt: &str) -> (Vec<String>, String) {
    let names = bible.names();
    let mut all: Vec<String> = names.characters.iter().chain(&names.props).chain(&names.places).cloned().collect();
    all.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    let mut rest = outside_lines(prompt);
    let mut found = Vec::new();
    for name in all.into_iter().filter(|n| !n.trim().is_empty()) {
        if rest.contains(&name) {
            rest = rest.replace(&name, " ");
            found.push(name);
        }
    }
    (found, rest)
}

fn thai(text: &str) -> bool {
    text.chars().any(|c| ('\u{0E01}'..='\u{0E5B}').contains(&c))
}

pub(super) fn prompts(bible: &Bible, script: &Script, ids: &[String], prompts: &[ClipPrompt]) -> Vec<String> {
    let mut out = Vec::new();
    let given: Vec<&str> = prompts.iter().map(|p| p.clip.as_str()).collect();
    if given != ids.iter().map(String::as_str).collect::<Vec<_>>() {
        out.push(format!("Give exactly one prompt per clip, in this order: {}", ids.join(", ")));
    }
    for prompt in prompts {
        let Some((_, scene, clip)) = script.clips().find(|(id, _, _)| *id == prompt.clip) else { continue };
        let id = &prompt.clip;
        let text = prompt.prompt.trim();
        if text.is_empty() || text.chars().count() > MAX_PROMPT_CHARS {
            out.push(format!("Clip {id}: the prompt must be 1–{MAX_PROMPT_CHARS} characters"));
        }
        if text.contains("<Picture") || text.contains(":\\") || text.contains(".png") || text.contains(".jpg") {
            out.push(format!("Clip {id}: no <Picture N> tags or file names; name people, places and props instead"));
        }
        if ["integrated_multimodal_description", "overall_soundscape", "non_diegetic_music", "[Shot"]
            .iter()
            .any(|field| text.contains(field))
        {
            out.push(format!("Clip {id}: write one plain paragraph, without field labels or [Shot] tags"));
        }
        if text.matches("<d>").count() != clip.lines.len() || text.matches("</d>").count() != clip.lines.len() {
            out.push(format!("Clip {id}: write exactly {} spoken line(s) as Name <d>words</d>", clip.lines.len()));
        }
        for line in &clip.lines {
            let wanted = format!("<d>{}</d>", line.text.trim());
            if !text.contains(&wanted) {
                out.push(format!("Clip {id}: the line must appear word for word as {} {wanted}", line.speaker));
            } else if !text.contains(line.speaker.trim()) {
                out.push(format!("Clip {id}: name the speaker \"{}\" right before their line", line.speaker));
            }
        }
        let allowed: Vec<&String> = clip
            .characters
            .iter()
            .chain(&clip.props)
            .chain(clip.lines.iter().filter(|l| l.off_screen).map(|l| &l.speaker))
            .collect();
        let (named, rest) = named_in(bible, text);
        if !named.contains(&scene.place) {
            out.push(format!(
                "Clip {id}: name the place \"{}\" exactly once, so the app attaches its picture",
                scene.place
            ));
        }
        if thai(&rest) {
            let words: String = rest.split_whitespace().filter(|w| thai(w)).collect::<Vec<_>>().join(" ");
            out.push(format!(
                "Clip {id}: Thai outside the spoken lines and the names ({words}). Write it in English; and never ask for readable words on screens, signs or labels"
            ));
        }
        for name in clip.characters.iter().chain(&clip.props) {
            if !named.contains(name) {
                out.push(format!(
                    "Clip {id}: name \"{name}\" exactly as written (not translated or spelled in Latin letters), so the app attaches the picture"
                ));
            }
        }
        let places = bible.names().places;
        for name in named {
            if places.contains(&name) {
                if name != scene.place {
                    out.push(format!("Clip {id}: \"{name}\" is another place; this clip happens in \"{}\"", scene.place));
                }
            } else if !allowed.contains(&&name) {
                out.push(format!(
                    "Clip {id}: \"{name}\" is named but is not in this clip as that look; the app adds the picture of every name it finds. Use the clip's own names, or describe without a name"
                ));
            }
        }
    }
    out
}

pub(super) fn memory(bible: &Bible, memory: &Memory) -> Vec<String> {
    let mut out = Vec::new();
    if memory.story_so_far.trim().is_empty() {
        out.push("`story_so_far` is empty".into());
    }
    let names = bible.names();
    for state in &memory.characters {
        if person_of(&names, &state.name).is_none() {
            out.push(format!("\"{}\" is not a character in the bible", state.name));
        }
    }
    // Props may include everyday things the bible has no picture of (a phone): memory is notes.
    out
}
