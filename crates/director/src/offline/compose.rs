// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! A deterministic script reader. The author controls scene cuts, speakers and beat lengths.
use super::offline_h3;
use crate::{EpisodeDraft, SceneDraft, ShotDraft, parse_episode};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

type Cast = BTreeMap<String, String>;

fn cast_notes(text: &str) -> Result<Cast> {
    ensure!(
        text.len() <= 24_000 && !text.contains(['\0', '<', '>']),
        "Use plain text for cast notes"
    );
    let mut names = Cast::new();
    for row in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let (name, note) = row
            .split_once([':', '：'])
            .context("Cast format is name: description, one per line")?;
        let (name, note) = (name.trim(), note.trim());
        ensure!(
            (1..=100).contains(&name.chars().count()) && (1..=400).contains(&note.chars().count()),
            "Check the character name and description"
        );
        ensure!(
            names.insert(name.to_owned(), note.to_owned()).is_none(),
            "Repeated character name"
        );
    }
    ensure!(names.len() <= 40, "Use at most 40 cast entries");
    Ok(names)
}

pub fn compose(title: &str, text: &str, cast: &str, pace: u16, link: bool) -> Result<EpisodeDraft> {
    let text = text.trim();
    ensure!(
        text.len() <= 128_000 && !text.is_empty() && !text.contains('\0'),
        "Enter a script of up to 128000 UTF-8 bytes"
    );
    ensure!(
        (2..=15).contains(&pace),
        "Choose a base pace of 2–15 seconds"
    );
    let cast = cast_notes(cast)?;
    let mut draft = if text.starts_with('{') {
        parse_episode(text)?
    } else {
        from_script(title, text, &cast, pace, link)?
    };
    for scene in &mut draft.scenes {
        for shot in &mut scene.shots {
            let brief = context(&shot.prompt, &scene.title, &draft.title, &cast);
            shot.prompt = offline_h3(&brief, shot.seconds, false)?;
        }
    }
    parse_episode(&serde_json::to_string(&draft)?)
}

fn context(prompt: &str, scene: &str, title: &str, cast: &Cast) -> String {
    let prompt = prompt.trim();
    if prompt.starts_with("integrated_multimodal_description:")
        || prompt.starts_with("subject_definitions:")
    {
        return prompt.to_owned();
    }
    let mut lines = Vec::new();
    if scene != title {
        lines.push(format!("Scene: {scene}"));
    }
    let notes = cast
        .iter()
        .filter(|(name, _)| prompt.contains(name.as_str()))
        .map(|(name, detail)| format!("{name} — {detail}"))
        .collect::<Vec<_>>();
    if !notes.is_empty() {
        lines.push(format!("Cast: {}", notes.join(" / ")));
    }
    lines.push(prompt.to_owned());
    lines.join("\n")
}

fn from_script(
    title: &str,
    text: &str,
    cast: &Cast,
    pace: u16,
    link: bool,
) -> Result<EpisodeDraft> {
    let mut scenes = Vec::<SceneDraft>::new();
    let mut count = 0;
    for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let (tag, body) = line
            .split_once([':', '：'])
            .map(|(a, b)| (a.trim(), b.trim()))
            .unwrap_or(("", line));
        let key = tag.to_ascii_lowercase();
        if matches!(key.as_str(), "scene" | "ซีน" | "ฉาก") || line.starts_with("# ") {
            ensure!(scenes.len() < 40, "Use at most 40 scenes");
            let title = line.strip_prefix("# ").unwrap_or(body).trim();
            ensure!(!title.is_empty(), "Give each scene a title");
            scenes.push(SceneDraft {
                title: title.to_owned(),
                shots: Vec::new(),
            });
            continue;
        }
        if scenes.is_empty() {
            scenes.push(SceneDraft {
                title: title.trim().to_owned(),
                shots: Vec::new(),
            });
        }
        let scene = scenes.last_mut().unwrap();
        if let Some(extra) = annotation(tag, body, line, cast)? {
            if let Some(shot) = scene.shots.last_mut() {
                shot.prompt.push('\n');
                shot.prompt.push_str(&extra);
            } else {
                ensure!(
                    extra.contains("<d>"),
                    "Add an action before camera, lighting or sound cues"
                );
                push_beat(scene, &extra, link, &mut count)?;
            }
        } else if matches!(key.as_str(), "shot" | "คลิป" | "ช็อต" | "action" | "เหตุการณ์")
        {
            push_beat(scene, body, link, &mut count)?;
        } else {
            for sentence in sentences(line) {
                push_beat(scene, sentence, link, &mut count)?;
            }
        }
    }
    for shot in scenes.iter_mut().flat_map(|s| &mut s.shots) {
        shot.seconds = timing(&shot.prompt, pace)?;
    }
    let synopsis = scenes
        .iter()
        .map(|s| s.title.as_str())
        .collect::<Vec<_>>()
        .join(" · ");
    Ok(EpisodeDraft {
        title: title.trim().to_owned(),
        synopsis,
        scenes,
    })
}

fn annotation(tag: &str, body: &str, original: &str, cast: &Cast) -> Result<Option<String>> {
    let lower = tag.to_ascii_lowercase();
    let speech = matches!(lower.as_str(), "บทพูด" | "dialogue");
    let cue = matches!(
        lower.as_str(),
        "กล้อง"
            | "camera"
            | "แสง"
            | "lighting"
            | "เสียง"
            | "เสียงบรรยากาศ"
            | "sound"
            | "เพลง"
            | "ดนตรี"
            | "music"
    );
    let named = tag.starts_with('@') || cast.contains_key(tag);
    if !(speech || named || cue) {
        return Ok(None);
    }
    ensure!(!body.is_empty(), "Empty cue");
    if cue {
        return Ok(Some(original.into()));
    }
    let speaker = if speech {
        String::new()
    } else {
        let name = tag.trim_start_matches('@').trim();
        ensure!(
            !name.is_empty() && !name.contains(['<', '>']) && name.chars().count() <= 100,
            "Invalid speaker name"
        );
        format!("{name} ")
    };
    let spoken = if body.contains("<d>") {
        body.to_owned()
    } else {
        format!("<d>{body}</d>")
    };
    Ok(Some(format!("{speaker}{spoken}")))
}

fn push_beat(scene: &mut SceneDraft, line: &str, link: bool, count: &mut usize) -> Result<()> {
    ensure!(!line.is_empty() && *count < 100, "Use 1–100 nonempty beats");
    let title = line
        .replace("<d>", "")
        .replace("</d>", "")
        .chars()
        .take(60)
        .collect::<String>();
    scene.shots.push(ShotDraft {
        title,
        prompt: line.to_owned(),
        seconds: 0,
        // Linked beats continue from the clip before; a "Scene:" line is a new place, so its
        // first beat is a hard cut.
        continue_previous: link,
        hard_cut: scene.shots.is_empty(),
    });
    *count += 1;
    Ok(())
}

// Keep identifiers, web links and quoted text intact. Only split at sentence boundaries.
fn sentences(line: &str) -> Vec<&str> {
    if line.contains(['<', '"', '“', '”']) || line.contains("://") {
        return vec![line];
    }
    let mut result = Vec::new();
    let mut start = 0;
    for (i, c) in line.char_indices() {
        let end = i + c.len_utf8();
        if (matches!(c, '.' | '!' | '?') && line[end..].starts_with(char::is_whitespace))
            || matches!(c, '。' | '！' | '？')
        {
            result.push(line[start..end].trim());
            start = end;
        }
    }
    if !line[start..].trim().is_empty() {
        result.push(line[start..].trim())
    }
    result
}

fn timing(prompt: &str, pace: u16) -> Result<u16> {
    let speech = prompt
        .split("<d>")
        .skip(1)
        .filter_map(|s| s.split_once("</d>"))
        .map(|(d, _)| d.chars().filter(|c| !c.is_whitespace()).count())
        .sum::<usize>();
    // Reserve a beat at either end of speech. Longer action lines get more screen time.
    let action = prompt
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        .div_ceil(30)
        .min(15);
    let seconds = (pace as usize).max(speech.div_ceil(11) + 1).max(action);
    ensure!(
        seconds <= 60,
        "Split dialogue longer than 60 seconds into separate shots"
    );
    Ok(seconds as u16)
}
