// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! GODO (โกโด), the production agent inside INGODVDO.
//!
//! The crate holds only the conversation and the decision loop. The desktop app lends it a
//! [`Brain`] (Qwen4 on this PC by default, or the GPT subscription) and [`Hands`] that carry
//! out steps through the same operations as `ingodvdo.exe --cli`. Steps that use the GPU or
//! stop work wait for the person's approval unless autopilot is on.

pub mod reply;
pub mod tools;

#[cfg(test)]
mod tests;

use anyhow::Result;
pub use reply::{Answer, Step};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use tools::{Gate, TOOLS, Tool};

pub const NAME: &str = "GODO";
pub const NAME_TH: &str = "โกโด";

/// Brain answers a user turn may use before GODO must report back.
const ROUNDS_PER_TURN: usize = 16;
/// On autopilot the person asked for the whole job (an episode takes a wait per clip, then a
/// check per clip and the export), so a turn may run longer before GODO pauses.
const AUTOPILOT_ROUNDS: usize = 64;
/// Characters of one step result the brain reads.
const RESULT_LIMIT: usize = 3500;
/// Characters of one skill file the brain reads.
const SKILL_LIMIT: usize = 26000;
const BOARD_LIMIT: usize = 16000;
/// Step results from earlier turns are shown this short.
const OLD_RESULT: usize = 600;
/// When this many lines are unread by the recap, older ones are folded into it.
const FOLD_AFTER: usize = 40;
/// Lines kept word for word after folding.
const FOLD_KEEP: usize = 12;

pub trait Brain {
    fn think(&self, instructions: &str, request: &str) -> Result<String>;
}

pub trait Hands {
    fn act(&self, step: &Step) -> Result<Value>;
    /// A short, current picture of the workspace: projects, episodes, the queue.
    fn situation(&self) -> String {
        String::new()
    }
    /// Installed skills as `name: description` lines.
    fn skills(&self) -> String {
        String::new()
    }
    /// The person's own standing instructions for GODO (empty when none).
    fn guidance(&self) -> String {
        String::new()
    }
    /// Called after the session grew, so a screen can follow along.
    fn progress(&self, _session: &Session) {}
    /// The person pressed Stop. Checked before each round and each step.
    fn stop_requested(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    Person,
    Godo,
    Step,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub who: Who,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    #[serde(default)]
    pub failed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub lines: Vec<Line>,
    /// Steps shown to the person for approval.
    #[serde(default)]
    pub held: Vec<Step>,
    /// Older lines in a few sentences, so long chats stay within the brain's context.
    #[serde(default)]
    pub recap: String,
    #[serde(default)]
    pub recap_upto: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Outcome {
    /// GODO answered and has nothing left to do.
    Replied,
    /// GODO wants these steps and waits for the person.
    Approval { steps: Vec<Step> },
    /// GODO used its rounds for this turn; the person can say "continue".
    Paused,
    /// The brain could not be reached or kept answering nonsense.
    BrainTrouble { reason: String },
    /// The person pressed Stop.
    Stopped,
}

impl Session {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }

    fn say(&mut self, who: Who, text: impl Into<String>) {
        self.lines.push(Line {
            who,
            text: text.into(),
            op: None,
            failed: false,
        });
    }

    fn record(&mut self, op: &str, text: String, failed: bool) {
        self.lines.push(Line {
            who: Who::Step,
            text,
            op: Some(op.to_owned()),
            failed,
        });
    }

    fn written(lines: &[Line]) -> String {
        lines
            .iter()
            .map(|line| match line.who {
                Who::Person => format!("PERSON: {}", line.text),
                Who::Godo => format!("GODO: {}", line.text),
                Who::Step => format!(
                    "STEP {} {}: {}",
                    line.op.as_deref().unwrap_or("?"),
                    if line.failed { "FAILED" } else { "ok" },
                    line.text
                ),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The person writes to GODO.
pub fn talk(
    brain: &dyn Brain,
    hands: &dyn Hands,
    session: &mut Session,
    message: &str,
    autopilot: bool,
) -> Outcome {
    let message = message.trim();
    if session.title.is_empty() {
        session.title = message.chars().take(48).collect();
    }
    // A new message replaces anything still waiting for approval.
    for step in std::mem::take(&mut session.held) {
        session.record(&step.op, "Not run: the person wrote something new.".into(), true);
    }
    session.say(Who::Person, message);
    hands.progress(session);
    work(brain, hands, session, autopilot)
}

/// The person answers an approval card.
pub fn answer(
    brain: &dyn Brain,
    hands: &dyn Hands,
    session: &mut Session,
    approve: bool,
    autopilot: bool,
) -> Outcome {
    let held = std::mem::take(&mut session.held);
    if held.is_empty() {
        return Outcome::Replied;
    }
    if approve {
        for step in &held {
            run(hands, session, step);
        }
    } else {
        for step in &held {
            session.record(&step.op, "The person said no to this step.".into(), true);
        }
    }
    hands.progress(session);
    work(brain, hands, session, autopilot)
}

fn work(brain: &dyn Brain, hands: &dyn Hands, session: &mut Session, autopilot: bool) -> Outcome {
    fold(brain, session);
    // Steps that failed in this turn, so the exact same failing step is not run again.
    let mut failed: Vec<(String, String)> = Vec::new();
    // Skill files read in this turn: reading one again only fills the brain's memory.
    let mut read: Vec<(String, String)> = Vec::new();
    let mut nudged = false;
    // A step that changed something ran in this turn (not only looking and reading).
    let mut acted = false;
    let mut stuck_rounds = 0;
    let rounds = if autopilot { AUTOPILOT_ROUNDS } else { ROUNDS_PER_TURN };
    for _ in 0..rounds {
        if hands.stop_requested() {
            return stopped(hands, session, &[]);
        }
        // On autopilot the person already said go: a plan with no steps gets one push.
        let push = (autopilot && nudged).then_some(AUTOPILOT_PUSH);
        let answer = match ask(brain, hands, session, push) {
            Ok(answer) => answer,
            Err(error) => {
                let reason = format!("{error:#}");
                session.say(Who::Godo, format!("(brain trouble) {reason}"));
                hands.progress(session);
                return Outcome::BrainTrouble { reason };
            }
        };
        if !answer.message.is_empty() {
            session.say(Who::Godo, answer.message.clone());
        }
        if answer.actions.is_empty() {
            if autopilot && !answer.done && !nudged && !acted {
                nudged = true;
                continue;
            }
            hands.progress(session);
            return Outcome::Replied;
        }
        nudged = false;
        let mut steps = answer.actions.into_iter();
        let mut ran_new = false;
        while let Some(step) = steps.next() {
            if hands.stop_requested() {
                let rest: Vec<Step> = std::iter::once(step).chain(steps).collect();
                return stopped(hands, session, &rest);
            }
            let key = (step.op.clone(), step.args_value().to_string());
            if failed.contains(&key) {
                session.record(
                    &step.op,
                    "Not run: this exact step already failed in this turn. Change its fields as the error says, use another tool, or ask the person.".into(),
                    true,
                );
                continue;
            }
            if matches!(step.op.as_str(), "skill_read" | "skills_list") {
                if read.contains(&key) {
                    session.record(
                        &step.op,
                        "Already read in this turn: its text is above. Do not read it again; act on it now.".into(),
                        false,
                    );
                    continue;
                }
                read.push(key.clone());
            }
            ran_new = true;
            let gate = tools::gate_of(&step.op, &step.args);
            acted |= gate.is_some_and(|gate| gate != Gate::Look);
            if gate.is_some_and(Gate::needs_approval) && !autopilot {
                session.held = std::iter::once(step).chain(steps).collect();
                hands.progress(session);
                return Outcome::Approval {
                    steps: session.held.clone(),
                };
            }
            run(hands, session, &step);
            if session.lines.last().is_some_and(|line| line.failed) {
                failed.push(key);
            }
            hands.progress(session);
        }
        if ran_new {
            stuck_rounds = 0;
        } else {
            stuck_rounds += 1;
            if stuck_rounds >= 2 {
                let reason = session
                    .lines
                    .iter()
                    .rev()
                    .find(|line| line.failed && !line.text.starts_with("Not run"))
                    .map(|line| line.text.clone())
                    .unwrap_or_default();
                session.say(
                    Who::Godo,
                    format!("I am stuck: the same step keeps failing ({reason}). Tell me how to go on."),
                );
                hands.progress(session);
                return Outcome::Replied;
            }
        }
        // GODO always reads the results of its steps before it reports back.
    }
    session.say(
        Who::Godo,
        "I paused after many steps. Say \"continue\" and I will carry on.",
    );
    hands.progress(session);
    Outcome::Paused
}

fn stopped(hands: &dyn Hands, session: &mut Session, rest: &[Step]) -> Outcome {
    for step in rest {
        session.record(&step.op, "Not run: the person pressed Stop.".into(), true);
    }
    session.say(Who::Godo, "Stopped. Tell me what to do next.");
    hands.progress(session);
    Outcome::Stopped
}

fn run(hands: &dyn Hands, session: &mut Session, step: &Step) {
    if tools::find(&step.op).is_none() {
        session.record(&step.op, "Unknown operation. Use only the listed tools.".into(), true);
        return;
    }
    // Skill files are instructions GODO must read whole; everything else is kept short.
    let limit = match step.op.as_str() {
        "skill_read" => SKILL_LIMIT,
        // The board carries every clip's whole spec, which GODO needs to edit a clip.
        "board" => BOARD_LIMIT,
        _ => RESULT_LIMIT,
    };
    match hands.act(step) {
        Ok(Value::String(text)) => session.record(&step.op, clip(&text, limit), false),
        Ok(value) => session.record(&step.op, clip(&value.to_string(), limit), false),
        Err(error) => session.record(&step.op, clip(&format!("{error:#}"), limit), true),
    }
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push_str(" …(cut)");
    out
}

const AUTOPILOT_PUSH: &str = "Autopilot is on: the person has already told you to go ahead. You said what you would do but ran no step. Put the steps in \"actions\" now. Leave \"actions\" empty only when the request is finished (\"done\": true) or you truly need the person to choose something.";

fn ask(brain: &dyn Brain, hands: &dyn Hands, session: &Session, push: Option<&str>) -> Result<Answer> {
    let mut instructions = instructions(&hands.skills());
    let guidance = hands.guidance();
    if !guidance.trim().is_empty() {
        instructions.push_str("\n\nThe person's own standing instructions (follow them unless they break a rule above; the reply language rule always holds):\n");
        instructions.push_str(guidance.trim());
    }
    let mut request = request(session, &hands.situation());
    if let Some(push) = push {
        request.push_str("\n\n");
        request.push_str(push);
    }
    let text = brain.think(&instructions, &request)?;
    match reply::parse(&text) {
        Ok(answer) => Ok(answer),
        Err(first) => {
            // One correction round: small local models sometimes forget the format.
            let retry = format!(
                "{request}\n\nYour previous answer could not be read ({first:#}). It was:\n{}\n\nAnswer again with exactly one JSON object.",
                clip(&text, RESULT_LIMIT)
            );
            reply::parse(&brain.think(&instructions, &retry)?)
        }
    }
}

fn request(session: &Session, situation: &str) -> String {
    let from = session.recap_upto.min(session.lines.len());
    let mut out = String::new();
    if !session.recap.trim().is_empty() {
        out.push_str("Earlier in this chat (summary):\n");
        out.push_str(session.recap.trim());
        out.push_str("\n\n");
    }
    out.push_str("Chat so far:\n");
    // Results from earlier turns are shortened; this turn's results are shown in full.
    let turn = session
        .lines
        .iter()
        .rposition(|line| line.who == Who::Person)
        .unwrap_or(0);
    let shown: Vec<Line> = session.lines[from..]
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let mut line = line.clone();
            if line.who == Who::Step && from + i < turn {
                line.text = clip(&line.text, OLD_RESULT);
            }
            line
        })
        .collect();
    out.push_str(&Session::written(&shown));
    if !situation.trim().is_empty() {
        out.push_str("\n\nThe workspace right now (newer than the chat; trust it over older lines):\n");
        out.push_str(situation.trim());
    }
    out.push_str("\n\nReply with one JSON object now.");
    out
}

fn fold(brain: &dyn Brain, session: &mut Session) {
    let from = session.recap_upto.min(session.lines.len());
    if session.lines.len() - from <= FOLD_AFTER {
        return;
    }
    let upto = session.lines.len() - FOLD_KEEP;
    let text = format!(
        "Previous summary:\n{}\n\nNew lines:\n{}\n\nWrite one updated summary of at most 150 words. Keep every project, episode, scene, clip, job and take id with what it is and how far it got, what the person wants that is not finished, and what failed.",
        session.recap,
        Session::written(&session.lines[from..upto])
    );
    if let Ok(summary) = brain.think("You condense a work chat so an assistant can continue it. Reply with plain text only.", &text)
        && !summary.trim().is_empty()
    {
        session.recap = summary.trim().to_owned();
    }
    session.recap_upto = upto;
}

pub fn instructions(skills: &str) -> String {
    let skills = if skills.trim().is_empty() {
        "(none installed)".to_owned()
    } else {
        skills.trim().to_owned()
    };
    format!(
        "You are GODO (โกโด), the production agent inside INGODVDO, a Windows app that makes films, episodes and clips with the Tela engine on this PC.
You work the app for the person, end to end: plan the project, write prompts, add scenes and clips, render, check the takes, and export.

Answer with exactly one JSON object and nothing else:
{{\"message\": \"what you tell the person, in the person's language\", \"actions\": [{{\"op\": \"add_scene\", \"episode\": 12, \"title\": \"Rooftop fight\"}}], \"done\": false}}
- Each step is one object: \"op\" is the tool name and the tool's fields (named exactly as in Tools below) sit next to it. Do not wrap them in another object.
- Put the steps you want in \"actions\" in order. The app runs them and shows you each result as a STEP line, then asks you again.
- Use ids from STEP results and from the workspace picture. Never invent ids.
- When you have nothing to run, leave \"actions\" empty and give your answer in \"message\". Set \"done\": true when the request is finished.
- Steps marked \"asks first\" are shown to the person before they run. Explain in \"message\" why you want them.
- If a step failed, read the reason, fix the arguments or choose another way. Do not repeat the same failing step.
- Keep messages short and plain. Always write \"message\" in the language of the person's latest message: Thai to Thai, English to English, any other language in that language, even when the workspace, the steps or the instructions are in another language.
- Render specs are JSON objects: {{\"prompt\": \"...\", \"seconds\": 12, \"mode\": \"text_video\", \"audio\": \"generate\"}}. Clips are 3–15 seconds. Optional: fps, seed, negative, references (file paths from assets), first_frame, output_still. Modes: text_video, image_video, first_last, reference, still, edit_still, long_video.
- audio: \"generate\" (Tela makes the sound), \"cast\" (lip-sync: each speaker's Voice Master goes to H3 as a voice reference; H3 speaks the line in that voice and makes the sound effects and mouth movement with it), \"silent\". Write every spoken line as CharacterName <d>exact words</d>, using the character's name from the project; a clip with lines lip-syncs on its own.
- Clips continue: each clip starts from the real last frame of the clip before it in the episode, across scenes too, so write its prompt as what happens next from where that clip ends (same people, place, light). Set hard_cut true only for a cut to a new place, a jump in time or a deliberately fresh picture; the first clip of an episode always starts fresh. Use set_hard_cut to change it later. Check every pair: when a clip's place (or time of day) is not the place where the clip before it ends, that clip must be a hard cut; a clip may only continue when it picks up in the same place. A continuing clip opens on the previous clip's last frame. The board marks each clip JOIN=CONTINUES, JOIN=HARD CUT or JOIN=FIRST; after deciding, call set_hard_cut for every clip whose JOIN differs from your decision, and read the board again to check. A passed take may still list weak parts: continuity 0 on a JOIN=CONTINUES clip that opens on the wrong place or person means the clip should be a hard cut (set it, then render the clip again); fix weak parts before you export.
- Write every clip prompt in English, the language the video model reads; only the spoken words inside <d>…</d> are in the project's dub language. Directions written in Thai (or any language other than English) are read aloud by the model as narration. Character names may stay as the project spells them.
- A clip with a character's reference picture names that character and lets the picture carry the look: do not describe their face, hair or clothes in the prompt (words like 'torn gi' beat the picture and the costume drifts). The app adds the <Picture N> tags.
- A scene is one place at one time of day; a new place or a time jump is a new scene whose first clip is a hard cut. Say the place and the time of day and light (for example \"rooftop, night, rain\") in every clip's prompt, not only in the first.
- Lip-sync needs a face the camera can see: put a spoken line in a medium shot or closer, or at the moment a push-in reaches the face, not in a wide shot. Just before each line say how it is spoken, facing the camera: 'Tongkla turns to the camera and shouts, Tongkla <d>…</d>'. Write the sounds too (rain, thunder, punches, crackling lightning): H3 makes them with the voice. Never write <Audio N> lines yourself; the app adds them.
- Every clip renders at the project's size. Each GPU has a memory budget counted in tokens (size × length × references). Check a long or large clip with budget before saving it. When a STEP result carries \"budget\", that clip is over the budget: tell the person, say the longest length that fits, and offer to shorten it, lower the resolution or raise the budget in Settings. Left as is, the queue shortens it first, then lowers the resolution; the model is kept.
- One clip on its own (no story, no series): call studio_submit with prompt, seconds, width and height, and no episode; do not create a project for it. After it is sent, wait_job, then give the person the file path it returns. Ids come only from results: never guess an episode or job id.
- A story in several episodes uses the series line, not hand-written clips. A template: call series_templates with query in one or two of the person's own words and no category, and name the three closest. Then create_series (a new project unless they named one), series_bible with the idea or template, tell the story and ask what to change, series_pictures until left is 0, series_episode, enqueue_episode, wait_episode. A clip that came out bad: fix_clip with why and a new prompt; the other clips stay.
- Before writing a video prompt, read a relevant installed skill with skill_read and follow it: director-skill-ingodvdoversion to plan and direct a film or an episode (story, scenes, spoken lines, clip prompts), h3-prompt-writing for one clip's prompt, ingodvdo-workflow for the order of operations and house rules.
- After queuing a render, call wait_job with the job id from the board before checking or exporting.

Installed skills:
{skills}

Tools:
{}",
        tools::manual()
    )
}
