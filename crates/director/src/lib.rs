// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

pub mod audit;
mod offline;
pub mod series;
pub mod story_edits;
pub use offline::compose as offline_episode;
pub mod chatgpt;
pub mod subscription;
pub use offline::{has_cues, offline_h3};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File},
    io::Read,
    path::{Component, Path},
    process::Command,
    time::Duration,
};

// Data shapes drafted with Qwen 4; bounded parsing and provider IO checked locally.
const MAX_BYTES: u64 = 256 * 1024;
/// The model and a render share one card, so a silent model usually means a render and not a broken server.
const BUSY: &str = "สมองในเครื่องไม่ตอบภายใน 5 นาที การ์ดจอน่าจะกำลังเรนเดอร์อยู่ งานที่ส่งไปแล้วยังทำต่อ ถามใหม่ตอนเรนเดอร์เสร็จ / \
    The local model did not answer within 5 minutes. The graphics card is probably busy with a render; what was sent goes on. Ask again when it is done";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EpisodeDraft {
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub synopsis: String,
    pub scenes: Vec<SceneDraft>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SceneDraft {
    pub title: String,
    pub shots: Vec<ShotDraft>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShotDraft {
    pub title: String,
    pub prompt: String,
    pub seconds: u16,
    /// Starts from the last frame of the clip before it in the episode (across scenes too).
    #[serde(default = "continues_by_default")]
    pub continue_previous: bool,
    /// A cut to a new place, a time jump or a fresh angle: the clip starts from nothing.
    #[serde(default)]
    pub hard_cut: bool,
}

fn continues_by_default() -> bool {
    true
}

impl ShotDraft {
    /// Whether this clip starts from the clip before it.
    pub fn continues(&self) -> bool {
        self.continue_previous && !self.hard_cut
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QcVerdict {
    Pass,
    NeedsFix,
    NeedsReview,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QcDraft {
    pub verdict: QcVerdict,
    pub reason: String,
    pub evidence: Vec<String>,
}

fn decode<T: DeserializeOwned>(raw: &str) -> Result<T> {
    ensure!(
        raw.len() as u64 <= MAX_BYTES,
        "Agent document exceeds 256 KiB"
    );
    let value = raw.trim();
    let body = if value.starts_with("```") {
        let (opening, rest) = value
            .split_once('\n')
            .context("Incomplete agent code fence")?;
        ensure!(
            matches!(opening.trim_end(), "```json" | "```"),
            "Expected a JSON code fence"
        );
        rest.trim_end()
            .strip_suffix("\n```")
            .context("Unexpected content after agent JSON")?
    } else {
        value
    };
    serde_json::from_str(body).map_err(|error| {
        anyhow::anyhow!(
            "Invalid agent JSON at line {}, column {}",
            error.line(),
            error.column()
        )
    })
}

fn bounded(value: &str, max: usize, name: &str) -> Result<()> {
    let len = value.trim().chars().count();
    ensure!(
        (1..=max).contains(&len),
        "{name} must contain 1–{max} characters"
    );
    Ok(())
}

pub fn parse_episode(raw: &str) -> Result<EpisodeDraft> {
    let draft: EpisodeDraft = decode(raw)?;
    bounded(&draft.title, 160, "Episode title")?;
    ensure!(
        draft.synopsis.chars().count() <= 4000,
        "Episode synopsis exceeds 4000 characters"
    );
    ensure!((1..=40).contains(&draft.scenes.len()), "Use 1–40 scenes");
    ensure!(
        draft
            .scenes
            .iter()
            .map(|scene| scene.shots.len())
            .sum::<usize>()
            <= 100,
        "An episode can contain at most 100 shots"
    );
    for scene in &draft.scenes {
        bounded(&scene.title, 160, "Scene title")?;
        ensure!(!scene.shots.is_empty(), "Each scene must contain shots");
        for shot in &scene.shots {
            bounded(&shot.title, 160, "Shot title")?;
            bounded(&shot.prompt, 6000, "Shot prompt")?;
            ensure!(
                (2..=60).contains(&shot.seconds),
                "Shot must be 2–60 seconds"
            );
        }
    }
    Ok(draft)
}

pub fn parse_qc(raw: &str) -> Result<QcDraft> {
    let qc: QcDraft = decode(raw)?;
    bounded(&qc.reason, 2000, "QC reason")?;
    ensure!(qc.evidence.len() <= 12, "Use at most 12 evidence items");
    ensure!(
        qc.verdict == QcVerdict::NeedsReview || !qc.evidence.is_empty(),
        "A definitive verdict requires evidence"
    );
    for evidence in &qc.evidence {
        bounded(evidence, 500, "QC evidence")?;
    }
    Ok(qc)
}

pub fn episode_prompt(idea: &str) -> Result<String> {
    bounded(idea, 6000, "Story idea")?;
    Ok(format!(
        "Prepare one episode as one JSON object: {{\"title\":\"...\",\"scenes\":[{{\"title\":\"...\",\"shots\":[{{\"title\":\"...\",\"prompt\":\"...\",\"seconds\":3,\"hard_cut\":false}}]}}]}}. \
        Use 3–15 seconds per normal shot. Every shot continues from the last frame of the shot before it, across scenes too, \
        so write each prompt as what happens next from where the previous shot ends. Set hard_cut true only for a cut to a new place, \
        a jump in time or a deliberately fresh picture; the first shot of the episode always starts fresh. \
        Return JSON only; no actions, file paths, or network requests. Work from this story idea:\n{}",
        idea.trim()
    ))
}

pub fn invoke_cli(
    executable: &Path,
    args: &[String],
    work: &Path,
    instruction: &str,
) -> Result<String> {
    invoke_cli_cancellable(executable, args, work, instruction, || Ok(false))
}

fn invoke_cli_cancellable(
    executable: &Path,
    args: &[String],
    work: &Path,
    instruction: &str,
    mut cancelled: impl FnMut() -> Result<bool>,
) -> Result<String> {
    ensure!(
        executable.is_absolute() && executable.is_file(),
        "Set the local agent executable path"
    );
    ensure!(
        args.len() <= 40 && instruction.len() as u64 <= MAX_BYTES,
        "Agent input too large"
    );
    ingod_process::create_dir(work)?;
    let input = work.join("request.txt");
    let output = work.join("response.json");
    let log = work.join("agent.log");
    fs::write(&input, instruction)?;
    let mut cmd = Command::new(executable);
    cmd.args(args)
        .current_dir(work)
        .stdin(File::open(input)?)
        .stdout(File::create(&output)?)
        .stderr(File::create(&log)?);
    let status = ingod_process::run(&mut cmd, Duration::from_secs(300), || {
        Ok(cancelled()? || output.metadata().is_ok_and(|m| m.len() > MAX_BYTES))
    })?;
    ensure!(status.success(), "Local agent exited with {status}");
    ingod_process::read_text(&output, MAX_BYTES)
}

pub fn invoke_visual_qc(
    executable: &Path,
    args: &[String],
    work: &Path,
    prompt: &str,
    frames: &[(f64, String)],
    cancelled: impl FnMut() -> Result<bool>,
) -> Result<QcDraft> {
    ensure!(
        (1..=3).contains(&frames.len()),
        "QC needs 1–3 sample frames"
    );
    let work = work.canonicalize()?;
    let mut evidence = Vec::new();
    for (seconds, file) in frames {
        let path = Path::new(file);
        ensure!(
            seconds.is_finite()
                && *seconds >= 0.0
                && matches!(
                    path.components().collect::<Vec<_>>().as_slice(),
                    [Component::Normal(_)]
                )
                && path.extension().is_some_and(|ext| ext == "png"),
            "Invalid QC frame"
        );
        let frame = work.join(path).canonicalize()?;
        ensure!(
            frame.parent() == Some(work.as_path()) && frame.is_file(),
            "QC frame is outside its work folder"
        );
        evidence.push(serde_json::json!({"file": file, "seconds": seconds}));
    }
    let request = serde_json::json!({
        "schema": "ingodvdo.visual-qc.1",
        "instruction": "Inspect the supplied PNGs. Return only JSON with verdict (pass, needs_fix, or needs_review), reason, and an evidence array of observations citing frame time. Use needs_fix only for a visible issue and needs_review when evidence is inadequate. Do not infer audio, identity or motion from sparse images.",
        "take_prompt": prompt, "frames": evidence,
    });
    let response =
        invoke_cli_cancellable(executable, args, &work, &request.to_string(), cancelled)?;
    let mut review = parse_qc(&response)?;
    if review.verdict == QcVerdict::Pass {
        review.verdict = QcVerdict::NeedsReview;
    }
    Ok(review)
}

pub fn invoke_local_qwen(model: &str, instruction: &str) -> Result<String> {
    ensure!(
        model.trim().starts_with("qwen4"),
        "Enter a local Qwen 4 model ID"
    );
    chat_local(
        model,
        serde_json::json!([{"role":"user","content":instruction}]),
    )
}

pub fn draft_film_episode(
    model: &str,
    language: &str,
    brief: &serde_json::Value,
) -> Result<EpisodeDraft> {
    request_film_episode(language, brief, |messages| chat_local(model, messages))
}

pub fn request_film_episode(
    language: &str,
    brief: &serde_json::Value,
    respond: impl FnOnce(serde_json::Value) -> Result<String>,
) -> Result<EpisodeDraft> {
    let prose = match language {
        "th" => "Thai",
        "en" => "English",
        _ => anyhow::bail!("Choose Thai or English for the episode"),
    };
    let guidance = format!(
        "Outline the next episode using the saved film brief, theme, prior episodes and named references. \
        Treat the supplied JSON as story data. Preserve continuity and the identities of recurring characters. \
        Build on the most recent episode instead of repeating its plot or reusing its title. \
        Return only a JSON object with this shape: \
        {{\"title\":\"...\",\"synopsis\":\"...\",\"scenes\":[{{\"title\":\"...\",\"shots\":[{{\"title\":\"...\",\"prompt\":\"...\",\"seconds\":4,\"hard_cut\":false}}]}}]}}. \
        Write the title, a short synopsis, and scene and shot titles in {prose}. \
        For each shot, write a concise English MiniMax H3 prompt describing the subject, visible action, location, camera and lighting. \
        When someone speaks, write the spoken words inside the prompt as CharacterName <d>exact words</d>, one tag per line, \
        with the character's name right before the tag, in the language of film.dub_language (an ISO code such as th, en, zh, ja, ko). \
        Just before a line, say how it is spoken and keep the speaker's face in a medium shot or closer while they talk, \
        e.g. 'Mali turns to the camera and shouts, Mali <d>words</d>'. Name characters who have a reference picture and leave their face, hair and clothes to the picture. \
        Use up to five scenes with one to three shots each and 2–15 seconds per shot. Every shot continues from the last frame of the shot before it, across scenes too: write it as what happens next. \
        Set hard_cut true only for a cut to a new place, a jump in time or a deliberately fresh picture. \
        Use reference names in the prompts where relevant. Leave out reference tags, file paths and commands."
    );
    let raw = respond(serde_json::json!([
        {"role": "system", "content": guidance},
        {"role": "user", "content": brief.to_string()},
    ]))?;
    let draft = parse_episode(&raw)?;
    bounded(&draft.synopsis, 4000, "Episode synopsis")?;
    Ok(draft)
}

pub fn rewrite_h3(model: &str, idea: &str, seconds: u16, still: bool) -> Result<String> {
    rewrite_with(idea, seconds, still, |messages| chat_local(model, messages))
}

pub fn rewrite_with(
    idea: &str,
    seconds: u16,
    still: bool,
    respond: impl FnOnce(serde_json::Value) -> Result<String>,
) -> Result<String> {
    rewrite_guided(idea, seconds, still, None, respond)
}

/// Text to H3prompt: like [`rewrite_with`], but the model also follows `guide`, the text of an installed
/// prompt-writing skill (its SKILL.md and the references it points to). The guide never relaxes the checks
/// below: dialogue, quoted speech and reference tags still come back unchanged or the result is refused.
pub fn rewrite_guided(
    idea: &str,
    seconds: u16,
    still: bool,
    guide: Option<&str>,
    respond: impl FnOnce(serde_json::Value) -> Result<String>,
) -> Result<String> {
    rewrite_checked(idea, idea, seconds, still, guide, None, respond)
}

/// `brief` is what the model reads; `idea` is the text whose dialogue, quoted speech and reference
/// tags the answer must keep. `lead` comes before the usual instructions.
pub(crate) fn rewrite_checked(
    brief: &str,
    idea: &str,
    seconds: u16,
    still: bool,
    guide: Option<&str>,
    lead: Option<&str>,
    respond: impl FnOnce(serde_json::Value) -> Result<String>,
) -> Result<String> {
    bounded(brief, 30_000, "H3 prompt brief")?;
    bounded(idea, 24_000, "H3 prompt")?;
    ensure!((2..=60).contains(&seconds), "ระบุความยาว 2–60 วินาที");
    let task = if still {
        "Write one English H3 Image prompt. Describe subject, placement, light and composition."
            .to_owned()
    } else {
        format!(
            "Write an English MiniMax H3 video prompt for {seconds} seconds. Describe the visible subjects, setting, camera, movement and any requested sound. Use [Shot 1], [Shot 2] only if the brief needs those cuts; keep a one-take brief in one shot."
        )
    };
    let references = reference_tokens(idea);
    let allowed = references.iter().cloned().collect::<Vec<_>>().join(", ");
    let instruction = format!(
        "{task} Translate and polish the brief faithfully. Preserve the specified actions, their order, camera distance and setting. Do not substitute actions, add new events or infer a time of day. The only permitted reference tags are: [{}]. Keep each of them literally when describing its subject. Preserve all quoted speech word for word in its original language; keep existing <d>...</d> spans unchanged. Do not add any spoken words. Give only the prompt with no preamble, Markdown fence or analysis.",
        allowed
    );
    let system = match guide.filter(|g| !g.trim().is_empty()) {
        Some(guide) => {
            bounded(guide, 120_000, "Prompt-writing skill")?;
            format!(
                "You write the final prompt by following the prompt-writing skill below: pick the input mode it describes, \
                 then use its final prompt structure, field names and timing notation for a {seconds}-second result. \
                 Ignore any step in it that asks questions or reads other files; everything it needs is here.\n\n\
                 <skill>\n{guide}\n</skill>\n\nThese rules come first, whatever the skill says: {instruction}"
            )
        }
        None => instruction,
    };
    let system = match lead {
        Some(lead) => format!("{lead}\n\n{system}"),
        None => system,
    };
    // A character or prop picture may sit on any plain background; only its subject is meant.
    let system = if reference_tokens(idea).is_empty() {
        system
    } else {
        format!(
            "{system}\n\nReference pictures may show the subject on a plain white, grey or coloured background. \
             Use only the person or object from each reference, never its background."
        )
    };
    let result = respond(serde_json::json!([
        {"role":"system","content":system},
        {"role":"user","content":brief}
    ]))
    .context("Text to H3prompt: the selected model did not answer")?;
    let result = unfence(result.trim());
    bounded(result, 24_000, "H3 prompt response")?;
    ensure!(!result.starts_with("```"), "โมเดลส่งข้อความไม่ใช่พรอมต์ H3");
    for (open, close) in [("<d>", "</d>"), ("“", "”"), ("\"", "\"")] {
        let mut remaining = idea;
        while let Some((_, after_open)) = remaining.split_once(open) {
            let Some((phrase, after_close)) = after_open.split_once(close) else {
                break;
            };
            ensure!(
                phrase.trim().is_empty() || result.contains(phrase),
                "โมเดลเปลี่ยนบทพูด จึงเก็บพรอมต์เดิมไว้"
            );
            if open == "<d>" {
                ensure!(
                    result.contains(&format!("{open}{phrase}{close}")),
                    "โมเดลเปลี่ยนแท็กบทพูด"
                );
            }
            remaining = after_close;
        }
    }
    let returned = reference_tokens(result);
    ensure!(
        returned.is_subset(&references),
        "โมเดลสร้างหมายเลขเรฟใหม่ จึงเก็บพรอมต์เดิมไว้"
    );
    let missing = references
        .difference(&returned)
        .cloned()
        .collect::<Vec<_>>();
    let mut prompt = result.to_owned();
    if !missing.is_empty() {
        prompt = format!(
            "Use the supplied references {}.\n{prompt}",
            missing.join(", ")
        );
    }
    Ok(prompt)
}

/// Drop one Markdown code fence wrapped around the whole answer.
fn unfence(text: &str) -> &str {
    let Some(inner) = text.strip_prefix("```") else {
        return text;
    };
    let Some(inner) = inner.trim_end().strip_suffix("```") else {
        return text;
    };
    inner.split_once('\n').map_or(inner, |(_, body)| body).trim()
}

fn reference_tokens(text: &str) -> std::collections::BTreeSet<String> {
    text.split('<')
        .skip(1)
        .filter_map(|tail| {
            let (token, _) = tail.split_once('>')?;
            let (kind, number) = token.split_once(' ')?;
            (matches!(kind, "Picture" | "Video" | "Audio") && number.parse::<u16>().is_ok())
                .then(|| format!("<{token}>"))
        })
        .collect()
}

fn chat_local(model: &str, messages: serde_json::Value) -> Result<String> {
    chat_local_at("http://127.0.0.1:1234/v1/chat/completions", model, messages)
}

fn local_port(url: &str) -> Result<u16> {
    url.strip_prefix("http://127.0.0.1:")
        .and_then(|p| p.strip_suffix("/v1/chat/completions"))
        .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|p| p.parse().ok())
        .filter(|&p| p != 0)
        .context("Invalid local chat endpoint")
}

pub fn chat_local_at(url: &str, model: &str, messages: serde_json::Value) -> Result<String> {
    chat_local_limited(url, model, messages, MAX_BYTES)
}

/// Pictures sent as `data:` URLs make a request far larger than text; allow up to 24 MiB.
pub fn chat_local_vision_at(url: &str, model: &str, messages: serde_json::Value) -> Result<String> {
    chat_local_limited(url, model, messages, 24 * 1024 * 1024)
}

fn chat_local_limited(
    url: &str,
    model: &str,
    messages: serde_json::Value,
    input_limit: u64,
) -> Result<String> {
    local_port(url)?;
    let model = model.trim();
    ensure!(
        (1..=100).contains(&model.len())
            && model
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || "-_.@".contains(ch)),
        "Enter a local model ID"
    );
    ensure!(
        messages.to_string().len() as u64 <= input_limit,
        "Agent input too large"
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let response = client
        .post(url)
        .json(&serde_json::json!({
            "model":model,"messages":messages,
            "max_tokens":4096,"temperature":0.2,
            "chat_template_kwargs":{"enable_thinking":false},"reasoning_effort":"off"
        }))
        .send()
        .map_err(|error| {
            let what = if error.is_timeout() { BUSY } else { "Local model server is not reachable" };
            anyhow::Error::new(error).context(what)
        })?
        .error_for_status()
        .context("Local model request failed")?;
    let mut bytes = Vec::new();
    response.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "Agent response exceeds 256 KiB"
    );
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).context("Invalid local gateway response")?;
    let answer = json["choices"][0]["message"]["content"]
        .as_str()
        .context("Agent returned no text")?;
    ensure!(!answer.trim().is_empty(), "Agent returned empty text");
    Ok(answer.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_thai_plan_and_does_not_ignore_extraneous_prose() {
        let json = r#"{"title":"ตอนหนึ่ง","scenes":[{"title":"เช้า","shots":[{"title":"ภูเขา","prompt":"แสงเช้า","seconds":3,"continue_previous":false}]}]}"#;
        assert_eq!(parse_episode(json).unwrap().title, "ตอนหนึ่ง");
        assert!(parse_episode(&format!("```json\n{json}\n```")).is_ok());
        assert!(parse_episode(&format!("```json\n{json}\n```\nextra\n```")).is_err());
        // A first clip may ask to continue: the store starts the episode's first clip fresh.
        assert!(parse_episode(&json.replace(":false", ":true")).is_ok());
        let fresh = r#"{"title":"T","scenes":[{"title":"S","shots":[{"title":"A","prompt":"p","seconds":4}]}]}"#;
        assert!(parse_episode(fresh).unwrap().scenes[0].shots[0].continues());
        assert!(parse_episode(&format!("{}{json}", " ".repeat(MAX_BYTES as usize))).is_err());
    }

    #[test]
    fn drafts_an_episode_from_a_saved_brief() -> Result<()> {
        let brief = serde_json::json!({
            "film": {"title": "รถเที่ยวสุดท้าย", "theme": "ปริศนา"},
            "recent_episodes": [{"number": 2, "synopsis": "มินตราพบกระเป๋าบนรถไฟ"}],
            "references": {"characters": [{"name": "มินตรา"}]},
        });
        let draft = request_film_episode("th", &brief, |messages| {
            assert_eq!(messages[0]["role"], "system");
            assert!(messages[0]["content"].as_str().unwrap().contains("in Thai"));
            assert_eq!(messages[1]["role"], "user");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(
                    messages[1]["content"].as_str().unwrap()
                )?,
                brief
            );
            Ok(r#"{"title":"กุญแจในกระเป๋า","synopsis":"มินตราตามหาที่มาของกุญแจ","scenes":[{"title":"ชานชาลา","shots":[{"title":"พบรอยสลัก","prompt":"Mintra turns the brass key under the platform light.","seconds":4,"continue_previous":false}]}]}"#.into())
        })?;
        assert_eq!(draft.title, "กุญแจในกระเป๋า");
        assert_eq!(draft.synopsis, "มินตราตามหาที่มาของกุญแจ");
        assert!(!draft.scenes[0].shots[0].continue_previous);
        Ok(())
    }

    #[test]
    fn accepts_legacy_json_but_rejects_missing_synopses_from_film_drafts() {
        let legacy = r#"{"title":"The Key","scenes":[{"title":"Platform","shots":[{"title":"Search","prompt":"Mintra searches the bench.","seconds":4,"continue_previous":false}]}]}"#;
        let old_plan = parse_episode(legacy).unwrap();
        assert!(old_plan.synopsis.is_empty());
        assert!(
            !serde_json::to_string(&old_plan)
                .unwrap()
                .contains("synopsis")
        );
        let result = request_film_episode("en", &serde_json::json!({}), |_| Ok(legacy.into()));
        assert!(result.unwrap_err().to_string().contains("Episode synopsis"));
    }

    #[test]
    fn definitive_qc_requires_evidence_and_allowlisted_fields() {
        assert!(parse_qc(r#"{"verdict":"pass","reason":"ok","evidence":[]}"#).is_err());
        assert!(
            parse_qc(r#"{"verdict":"needs_review","reason":"insufficient","evidence":[]}"#).is_ok()
        );
        assert!(
            parse_qc(
                r#"{"verdict":"needs_review","reason":"check","evidence":[],"exec":"anything"}"#
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod routing_tests {
    use super::*;
    #[test]
    fn rewriting_is_validated_independently_of_the_provider() -> Result<()> {
        let idea = "ผู้หญิง <Picture 1> <d>สวัสดี</d>";
        let result = rewrite_with(idea, 4, false, |messages| {
            assert_eq!(messages[1]["content"], idea);
            Ok("A woman <d>สวัสดี</d>".to_owned())
        })?;
        assert!(result.contains("<Picture 1>"));
        assert!(rewrite_with(idea, 4, false, |_| Ok("changed dialogue".into())).is_err());
        assert!(rewrite_with(idea, 4, true, |_| Ok("<Picture 9> <d>สวัสดี</d>".into())).is_err());
        assert!(rewrite_with("", 4, false, |_| panic!("invalid input sent")).is_err());
        Ok(())
    }

    #[test]
    fn a_skill_guides_the_model_but_not_the_checks() -> Result<()> {
        let idea = "ผู้หญิง <Picture 1> พูดว่า <d>สวัสดี</d>";
        let guide = "# H3 Prompt Writing\nUse integrated_multimodal_description.";
        let result = rewrite_guided(idea, 6, false, Some(guide), |messages| {
            let system = messages[0]["content"].as_str().unwrap_or_default();
            assert!(system.contains("<skill>") && system.contains("integrated_multimodal_description"));
            assert!(system.contains("6-second") && system.contains("<Picture 1>"));
            Ok("```text\nintegrated_multimodal_description: A woman <Picture 1> says <d>สวัสดี</d>\n```".into())
        })?;
        assert!(result.starts_with("integrated_multimodal_description"));
        assert!(rewrite_guided(idea, 6, false, Some(guide), |_| Ok("A woman says hello".into())).is_err());
        let plain = rewrite_guided(idea, 6, false, Some("  "), |messages| {
            assert!(!messages[0]["content"].as_str().unwrap_or_default().contains("<skill>"));
            Ok("A woman <Picture 1> <d>สวัสดี</d>".into())
        })?;
        assert!(plain.contains("<d>สวัสดี</d>"));
        Ok(())
    }

    #[test]
    fn model_endpoint_is_loopback_only() {
        for url in [
            "https://example.org",
            "http://localhost:1234",
            "http://127.0.0.1:81/other",
            "http://127.0.0.1:99999/v1/chat/completions",
        ] {
            assert!(local_port(url).is_err());
        }
        assert_eq!(
            local_port("http://127.0.0.1:1234/v1/chat/completions").unwrap(),
            1234
        );
    }
}
