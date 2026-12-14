// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Smart Audit's requests to the model: score a take part by part from its frames, rewrite a
//! prompt from what the audit found, and write the continuity notebook of a project.

use super::{bounded, decode, unfence};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{AuditPart, ContinuityBook, PartScore};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One picture for the judge, already encoded as a `data:` URL.
pub struct Picture {
    pub label: String,
    pub url: String,
}

pub struct AuditRequest<'a> {
    pub prompt: &'a str,
    pub seconds: u16,
    /// Notebook rows for this shot, its scene and the characters in it, as JSON.
    pub notebook: Option<Value>,
    /// Problems the app already measured (frame count, audio track, dark or frozen frames).
    pub measured: Vec<String>,
    /// Whether characters should be heard speaking in this clip.
    pub spoken: bool,
    pub frames: Vec<Picture>,
    /// Last frame of the previous shot in the same scene.
    pub previous: Option<Picture>,
    pub references: Vec<Picture>,
}

/// Parts the judge scores from the pictures; Technical comes from the app's own checks.
const JUDGED: [AuditPart; 8] = [
    AuditPart::Picture,
    AuditPart::Identity,
    AuditPart::Blocking,
    AuditPart::Wardrobe,
    AuditPart::Place,
    AuditPart::Continuity,
    AuditPart::Motion,
    AuditPart::Sound,
];

const RUBRIC: &str = "You are Smart Audit, the continuity and quality checker of a film production app. \
You get frames of one rendered clip in time order, the prompt it was rendered from, optional reference pictures, \
optional last frame of the previous shot, and the continuity notebook rows for this shot. \
Score each part from 0 (wrong) to 10 (exactly right) from what you can SEE. Use null when a part cannot be judged \
(for example continuity with no previous frame, wardrobe with no notebook or reference, sound when nobody should speak). \
Parts: picture = clean image: no melted or doubled faces, broken hands, flicker, smears, frozen or blank frames; \
identity = the right people: faces, hair and bodies match the references and stay the same person across frames; \
blocking = the right NUMBER of people, and each stands where the notebook or prompt puts them, facing the right way, at the right distance; \
wardrobe = clothes, hair and make-up as the notebook or references give them, unchanged between frames; \
place = the right location, set dressing, props, time of day and light; \
continuity = it picks up from the previous shot: same place, light direction, screen direction, positions and state of objects; \
motion = the action, performance and camera move the prompt asks for, in order, with nothing extra; \
sound = you cannot hear: score only whether the speaking characters visibly talk when they should (mouth movement). \
Frames labelled \"while the line is heard\" were taken while the voice plays: there the speaker's mouth must be open or moving; \
a clear, front-facing face with a closed mouth in all of them scores 0-3. \
Frames labelled \"when the line is likely spoken\" are a time guessed from the prompt: \
the mouth should be open or moving in most of them; a clear, front-facing closed mouth in all of them scores 0-4. \
Use null only if nobody speaks or if the speaker's mouth is too small, turned away or hidden in every frame (say so in the note). \
Reference pictures show a character or an object, often on a plain white, grey or coloured background: \
judge only the person or object from them and never expect their background in the clip. \
Be strict about blocking and identity. Name concrete evidence with frame numbers. \
Answer with ONLY a JSON object: {\"parts\":{\"picture\":{\"score\":0-10 or null,\"note\":\"...\"},...one entry per part...},\
\"issues\":[\"short concrete problem\",...],\"fix\":\"one or two sentences: what the prompt must state differently to get it right\"}";

pub fn audit_messages(request: &AuditRequest<'_>) -> Result<Value> {
    bounded(request.prompt, 24_000, "Clip prompt")?;
    ensure!(!request.frames.is_empty(), "Smart Audit needs at least one frame");
    let mut brief = format!(
        "Prompt ({} s):\n{}\n\nCharacters should {}be heard speaking.",
        request.seconds,
        request.prompt.trim(),
        if request.spoken { "" } else { "not " }
    );
    if let Some(notebook) = &request.notebook {
        brief.push_str(&format!("\n\nContinuity notebook:\n{notebook}"));
    }
    if !request.measured.is_empty() {
        brief.push_str(&format!(
            "\n\nAlready measured by the app:\n- {}",
            request.measured.join("\n- ")
        ));
    }
    let mut content = vec![json!({"type":"text","text":brief})];
    let mut picture = |picture: &Picture| {
        content.push(json!({"type":"text","text":picture.label}));
        content.push(json!({"type":"image_url","image_url":{"url":picture.url}}));
    };
    for reference in &request.references {
        picture(reference);
    }
    if let Some(previous) = &request.previous {
        picture(previous);
    }
    for frame in &request.frames {
        picture(frame);
    }
    Ok(json!([
        {"role":"system","content":RUBRIC},
        {"role":"user","content":content}
    ]))
}

#[derive(Deserialize)]
struct RawPart {
    #[serde(default)]
    score: Option<f64>,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize)]
struct RawAudit {
    #[serde(default)]
    parts: BTreeMap<String, RawPart>,
    #[serde(default)]
    issues: Vec<String>,
    #[serde(default)]
    fix: String,
}

pub struct Verdict {
    pub parts: Vec<PartScore>,
    pub issues: Vec<String>,
    pub fix: String,
}

pub fn parse_audit(raw: &str) -> Result<Verdict> {
    let raw: RawAudit = decode(json_object(raw)).context("Smart Audit: the model did not return its scores")?;
    let parts: Vec<PartScore> = JUDGED
        .into_iter()
        .map(|part| {
            let found = raw.parts.get(part.as_str());
            PartScore {
                part,
                score: found
                    .and_then(|p| p.score)
                    .filter(|s| s.is_finite())
                    .map(|s| s.round().clamp(0.0, 10.0) as u8),
                note: found
                    .map(|p| p.note.trim().chars().take(400).collect())
                    .unwrap_or_default(),
            }
        })
        .collect();
    ensure!(
        parts.iter().any(|p| p.score.is_some()),
        "Smart Audit: the model scored nothing"
    );
    Ok(Verdict {
        parts,
        issues: raw
            .issues
            .into_iter()
            .map(|issue| issue.trim().chars().take(300).collect::<String>())
            .filter(|issue| !issue.is_empty())
            .take(12)
            .collect(),
        fix: raw.fix.trim().chars().take(800).collect(),
    })
}

/// Cut a JSON object out of an answer that may wrap it in prose or a fence.
fn json_object(raw: &str) -> &str {
    let text = unfence(raw.trim());
    match (text.find('{'), text.rfind('}')) {
        (Some(start), Some(end)) if end > start => &text[start..=end],
        _ => text,
    }
}

/// Rewrite a prompt so the next take fixes what Smart Audit found. Dialogue, quoted speech and
/// reference tags must come back unchanged, as in Text to H3prompt.
pub fn fix_prompt(
    prompt: &str,
    seconds: u16,
    issues: &[String],
    fix: &str,
    notebook: Option<&Value>,
    guide: Option<&str>,
    respond: impl FnOnce(Value) -> Result<String>,
) -> Result<String> {
    bounded(prompt, 24_000, "Clip prompt")?;
    ensure!(
        !issues.is_empty() || !fix.trim().is_empty(),
        "Smart Audit gave nothing to fix"
    );
    let mut brief = format!(
        "{prompt}\n\n---\nThe last render of this prompt failed review. Problems:\n- {}",
        issues.join("\n- ")
    );
    if !fix.trim().is_empty() {
        brief.push_str(&format!("\nReviewer's advice: {}", fix.trim()));
    }
    if let Some(notebook) = notebook {
        brief.push_str(&format!("\nContinuity notebook for this shot: {notebook}"));
    }
    let task = format!(
        "Rewrite the prompt above (the text before ---) so the next {seconds}-second render fixes these problems. \
         State explicitly what was wrong: the exact number of people, who stands where and faces which way, clothes, \
         place, props and the camera move. A character tagged with <Picture N> keeps the tag and takes their look from \
         that picture: name them, do not describe their face or costume. Keep everything that was right, the same story \
         beats and order. Return only the new prompt."
    );
    super::rewrite_checked(&brief, prompt, seconds, false, guide, Some(&task), |messages| {
        respond(messages).map(|answer| strip_brief(&answer).to_owned())
    })
}

/// The model may echo the review part of the brief; keep only the prompt.
fn strip_brief(text: &str) -> &str {
    text.split("\n---").next().unwrap_or(text).trim()
}

/// Ask for the continuity notebook of one episode. `project` holds the film brief, characters
/// with their descriptions and every scene and clip (ids, titles, prompts) of the episode.
pub fn continuity_messages(project: &Value, language: &str) -> Value {
    let system = format!(
        "You keep the continuity notebook of a film production. From the project data, write clear tables a script \
         supervisor would keep. Use the ids given; never invent clips or scenes. Infer gender, age, nationality and \
         personality of each character from its description and story; leave a field empty rather than guess wildly. \
         For each clip, list who is in frame, how many people, where each stands and faces, what they wear, the action, \
         the camera, the spoken lines with the speaker's exact character name, and how things stand when the clip ends. \
         Spoken lines are the <d>...</d> spans and quoted speech in the prompt, copied word for word. \
         Write notes in the language with code '{language}' except names and the voice line, which is English. \
         Answer with ONLY JSON: {{\"summary\":\"...\",\"characters\":[{{\"name\":\"\",\"gender\":\"\",\"age\":\"\",\
         \"nationality\":\"\",\"personality\":\"\",\"look\":\"\",\"wardrobe\":\"\",\"voice\":\"one English line: pitch, \
         age, accent, pace, mood\"}}],\"scenes\":[{{\"scene_id\":0,\"location\":\"\",\"time_of_day\":\"\",\"lighting\":\"\",\
         \"wardrobe\":\"\",\"props\":\"\",\"notes\":\"\"}}],\"shots\":[{{\"shot_id\":0,\"people\":0,\"characters\":[\"\"],\
         \"positions\":\"\",\"wardrobe\":\"\",\"action\":\"\",\"camera\":\"\",\"dialogue\":[{{\"speaker\":\"\",\"text\":\"\"}}],\
         \"end_state\":\"\"}}]}}"
    );
    json!([
        {"role":"system","content":system},
        {"role":"user","content":project.to_string()}
    ])
}

pub fn parse_continuity(raw: &str) -> Result<ContinuityBook> {
    decode(json_object(raw)).context("Continuity notebook: the model did not return the tables")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_answer_is_read_part_by_part_and_bounded() {
        let raw = "Here you go:\n```json\n{\"parts\":{\"identity\":{\"score\":8.6,\"note\":\"Mae matches\"},\
                   \"blocking\":{\"score\":3,\"note\":\"three people, the notebook says two\"},\
                   \"sound\":{\"score\":null},\"made_up\":{\"score\":10}},\
                   \"issues\":[\" an extra man stands left \",\"\"],\"fix\":\"Say exactly two people.\"}\n```";
        let verdict = parse_audit(raw).unwrap();
        let score = |part| verdict.parts.iter().find(|p| p.part == part).unwrap().score;
        assert_eq!(score(AuditPart::Identity), Some(9));
        assert_eq!(score(AuditPart::Blocking), Some(3));
        assert_eq!(score(AuditPart::Sound), None);
        assert_eq!(score(AuditPart::Wardrobe), None);
        assert_eq!(verdict.issues, vec!["an extra man stands left"]);
        assert_eq!(verdict.fix, "Say exactly two people.");
        assert!(parse_audit("{\"parts\":{}}").is_err());
        assert!(parse_audit("not json").is_err());
    }

    #[test]
    fn audit_request_sends_pictures_after_the_brief() {
        let request = AuditRequest {
            prompt: "Mae <d>มาแล้วจ้า</d>",
            seconds: 5,
            notebook: Some(json!({"people":1})),
            measured: vec!["dark frames at 1.2 s".into()],
            spoken: true,
            frames: vec![Picture { label: "Frame 1 at 0.0 s".into(), url: "data:image/jpeg;base64,AA==".into() }],
            previous: Some(Picture { label: "Previous shot, last frame".into(), url: "data:image/jpeg;base64,AQ==".into() }),
            references: vec![],
        };
        let messages = audit_messages(&request).unwrap();
        let content = messages[1]["content"].as_array().unwrap();
        assert!(content[0]["text"].as_str().unwrap().contains("dark frames"));
        assert_eq!(content.len(), 5);
        assert_eq!(content[4]["image_url"]["url"], "data:image/jpeg;base64,AA==");
    }

    #[test]
    fn fixed_prompt_keeps_dialogue_and_drops_the_echoed_review() {
        let fixed = fix_prompt(
            "Two women talk. Mae <d>มาแล้วจ้า</d>",
            5,
            &["three people instead of two".into()],
            "State exactly two women.",
            None,
            None,
            |messages| {
                assert!(messages[0]["content"].as_str().unwrap().starts_with("Rewrite the prompt"));
                Ok("Exactly two women stand at the pier. Mae <d>มาแล้วจ้า</d>\n---\nProblems: ...".into())
            },
        )
        .unwrap();
        assert_eq!(fixed, "Exactly two women stand at the pier. Mae <d>มาแล้วจ้า</d>");
        let changed_line = fix_prompt(
            "Mae <d>มาแล้วจ้า</d>",
            5,
            &["x".into()],
            "",
            None,
            None,
            |_| Ok("Mae <d>มาแล้ว</d>".into()),
        );
        assert!(changed_line.is_err());
    }

    #[test]
    fn continuity_answer_reads_ids_and_lines() {
        let book = parse_continuity(
            "{\"summary\":\"s\",\"characters\":[{\"name\":\"Mae\",\"gender\":\"female\"}],\
             \"scenes\":[{\"scene_id\":4,\"location\":\"pier\"}],\
             \"shots\":[{\"shot_id\":9,\"people\":2,\"characters\":[\"Mae\",\"Ton\"],\
             \"dialogue\":[{\"speaker\":\"Mae\",\"text\":\"มาแล้วจ้า\"}]}]}",
        )
        .unwrap();
        assert_eq!(book.characters[0].gender, "female");
        assert_eq!(book.scenes[0].scene_id, 4);
        assert_eq!(book.shots[0].people, 2);
        assert_eq!(book.shots[0].dialogue[0].speaker, "Mae");
    }
}
