// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The series line with an outside writer: the agent that runs the CLI (OpenCode, Codex, Claude)
//! is the brain, so a PC with a small card needs no brain of its own. Each request becomes a task
//! file; the agent writes its JSON answer next to it and calls `series_next` again. The answers go
//! through the same checks, and what fails comes back as a list of problems.
//!
//! ```text
//! series\agent\task.md      what to write now
//! series\agent\answer.json  the agent's answer
//! series\agent\kept\        answers that wait until their episode is finished
//! ```

use anyhow::{Context, Result, bail};
use ingod_director::series::{FAILED_CHECKS, FAILED_CLIPS, FIRST_PROMPTS, PREVIOUS_ANSWER};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fmt, fs, path::{Path, PathBuf}};

/// A step that waits for the agent's answer. It travels as an error, so the line stops where it is.
#[derive(Clone, Debug)]
pub(super) struct Waiting {
    pub step: String,
    pub task: PathBuf,
    pub answer: PathBuf,
    /// Why the last answer was not taken; empty the first time.
    pub problems: Vec<String>,
}

impl fmt::Display for Waiting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} waits for an answer in {}", self.step, self.answer.display())
    }
}

impl std::error::Error for Waiting {}

/// Forget the open task and every kept answer. An answer nobody read yet stays beside the folder.
pub(super) fn clear(dir: &Path) -> Result<()> {
    if dir.join("answer.json").is_file() {
        fs::rename(dir.join("answer.json"), dir.with_file_name("answer-not-used.json"))?;
    }
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("Could not clear {}", dir.display()))
        }
        _ => Ok(()),
    }
}

/// Answer one request from the agent's files, or stop with the task it has to do.
pub(super) fn answer(dir: &Path, step: &str, note: &str, messages: &Value) -> Result<String> {
    let system = messages[0]["content"].as_str().unwrap_or_default();
    let user = messages[1]["content"].as_str().unwrap_or_default();
    let (request, retry) = match user.split_once(PREVIOUS_ANSWER) {
        Some((request, rest)) => (request, Some(rest)),
        None => (user, None),
    };
    let kept_dir = dir.join("kept");
    fs::create_dir_all(&kept_dir)?;
    let key = hex(&Sha256::new().chain_update(system).chain_update([0]).chain_update(request).finalize()[..12]);
    let kept = kept_dir.join(format!("{key}.json"));
    let (task, answer, open) = (dir.join("task.md"), dir.join("answer.json"), dir.join("open"));

    if retry.is_some() {
        // The kept answer failed its checks: it goes, and the next one takes its place.
        fs::remove_file(&kept).ok();
    } else if kept.is_file() {
        return Ok(fs::read_to_string(&kept)?);
    } else if answer.is_file() && fs::read_to_string(&open).is_ok_and(|k| k == key) {
        let text = without_stray_chinese(read_answer(&answer)?, request);
        fs::write(&kept, &text)?;
        fs::remove_file(&answer)?;
        return Ok(text);
    }
    // An answer to another task is put aside, not lost: the person may have changed something meanwhile.
    if answer.is_file() {
        fs::rename(&answer, dir.join("answer-not-used.json"))?;
    }
    // Good clip prompts are kept and only the failed ones go back, as a request of their own.
    let clips = || request.split_once(FIRST_PROMPTS).and_then(|(_, rest)| rest.rsplit_once(FAILED_CLIPS));
    let failed = match retry {
        Some(rest) => rest.rsplit_once(FAILED_CHECKS).map(|(text, list)| (text.to_owned(), list)),
        None => clips().map(|(prompts, list)| (format!("{{\"prompts\": {prompts}}}"), list)),
    };
    let mut problems: Vec<String> = Vec::new();
    if let Some((text, list)) = failed {
        let list = list.split("\n\n").next().unwrap_or_default();
        problems = list.split("\n- ").map(|line| line.trim_start_matches("- ").trim().to_owned()).collect();
        // What failed stays in the file: an agent then edits one line instead of writing everything again.
        fs::write(&answer, text)?;
    }
    let note = match note.trim() {
        "" => String::new(),
        note => format!("\n**What the person asked to change:** {note}\n"),
    };
    fs::write(
        &task,
        format!(
            "Write the answer to this task yourself, as one JSON object, to this file (UTF-8):\n{}\nThen run `series_next` again.\n\n\
Everything you need is in this file. Do not search other folders or read skills first: read to the end, then write.\n\
Before you save, read your answer once as the audience will see it, clip by clip, and fix what is wrong: a prop or \
person that jumps, a beat shown twice, a dull start, a line nobody would say aloud.\n{note}\n---\n\n{system}\n\n{request}\n",
            answer.display()
        ),
    )?;
    fs::write(&open, &key)?;
    bail!(Waiting { step: step.to_owned(), task, answer, problems })
}

/// A small local model slips a Chinese word into a Thai or English answer, sees it, and writes the
/// whole file again and again. Such a slip is taken out here; a series that uses Chinese or Japanese
/// has these characters in its request or all over its answer, and stays as it is.
fn without_stray_chinese(text: String, request: &str) -> String {
    let han = |c: &char| matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}');
    let strays = text.chars().filter(han).count();
    if strays == 0 || strays * 20 > text.chars().count() || request.chars().any(|c| han(&c)) {
        return text;
    }
    text.chars().filter(|c| !han(c)).collect()
}

/// Editors and PowerShell may save UTF-8 with a mark in front, or UTF-16.
fn read_answer(file: &Path) -> Result<String> {
    let bytes = fs::read(file)?;
    let wide = |of: fn([u8; 2]) -> u16| -> Vec<u16> { bytes[2..].chunks_exact(2).map(|b| of([b[0], b[1]])).collect() };
    let text = match &bytes[..] {
        [0xEF, 0xBB, 0xBF, rest @ ..] => std::str::from_utf8(rest).ok().map(str::to_owned),
        [0xFF, 0xFE, ..] => String::from_utf16(&wide(u16::from_le_bytes)).ok(),
        [0xFE, 0xFF, ..] => String::from_utf16(&wide(u16::from_be_bytes)).ok(),
        all => std::str::from_utf8(all).ok().map(str::to_owned),
    };
    text.with_context(|| format!("{} is not UTF-8 text; save it again as UTF-8", file.display()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask(user: &str) -> Value {
        json!([{"role": "system", "content": "sys"}, {"role": "user", "content": user}])
    }

    #[test]
    fn a_task_waits_then_takes_the_answer_and_keeps_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let waiting = answer(dir.path(), "Bible", "", &ask("one")).unwrap_err();
        let waiting = waiting.downcast_ref::<Waiting>().expect("a waiting step");
        assert!(waiting.problems.is_empty());
        assert!(fs::read_to_string(&waiting.task)?.contains("one"));
        fs::write(&waiting.answer, [&[0xEF, 0xBB, 0xBF], "{\"ชื่อ\":1}".as_bytes()].concat())?;
        assert_eq!(answer(dir.path(), "Bible", "", &ask("one"))?, "{\"ชื่อ\":1}");
        assert!(!waiting.answer.exists());
        assert_eq!(answer(dir.path(), "Bible", "", &ask("one"))?, "{\"ชื่อ\":1}", "kept for the next run");
        Ok(())
    }

    #[test]
    fn a_failed_answer_goes_and_its_problems_come_back() -> Result<()> {
        let dir = tempfile::tempdir()?;
        answer(dir.path(), "Script", "", &ask("one")).unwrap_err();
        fs::write(dir.path().join("answer.json"), "{}")?;
        answer(dir.path(), "Script", "", &ask("one"))?;
        let retry = format!("one{PREVIOUS_ANSWER}{{}}{FAILED_CHECKS}- too short\n- no place\n\nSend the whole JSON again");
        let error = answer(dir.path(), "Script", "", &ask(&retry)).unwrap_err();
        assert_eq!(error.downcast_ref::<Waiting>().unwrap().problems, ["too short", "no place"]);
        assert_eq!(fs::read_to_string(dir.path().join("answer.json"))?, "{}", "there to be edited");
        fs::write(dir.path().join("answer.json"), "{\"fixed\":1}")?;
        assert_eq!(answer(dir.path(), "Script", "", &ask("one"))?, "{\"fixed\":1}");
        Ok(())
    }

    #[test]
    fn clips_that_go_back_say_what_is_wrong_with_them() {
        let dir = tempfile::tempdir().unwrap();
        let again = format!("clips 1.1{FIRST_PROMPTS}[1]{FAILED_CLIPS}- Clip 1.1: no line\n- Clip 1.1: no name\n\nWrite these clips again");
        let error = answer(dir.path(), "Clip prompts", "", &ask(&again)).unwrap_err();
        assert_eq!(error.downcast_ref::<Waiting>().unwrap().problems, ["Clip 1.1: no line", "Clip 1.1: no name"]);
        assert_eq!(fs::read_to_string(dir.path().join("answer.json")).unwrap(), "{\"prompts\": [1]}");
    }

    #[test]
    fn a_stray_chinese_word_goes_and_a_chinese_story_stays() {
        let thai = "{\"wardrobe\": \"ชุดสุภาพสีขาว审计 กระโปรงสีดำ รองเท้าส้นสูง กระเป๋าหนัง\"}";
        assert!(without_stray_chinese(thai.into(), "ป้าขายแกง").contains("สีขาว กระโปรง"));
        assert_eq!(without_stray_chinese(thai.into(), "市场"), thai);
        let chinese = "{\"title\": \"市场里的秘密\", \"look\": \"warm\"}";
        assert_eq!(without_stray_chinese(chinese.into(), "A market story"), chinese);
    }

    #[test]
    fn an_answer_to_an_older_task_is_not_taken() -> Result<()> {
        let dir = tempfile::tempdir()?;
        answer(dir.path(), "Script", "", &ask("one")).unwrap_err();
        fs::write(dir.path().join("answer.json"), "{}")?;
        assert!(answer(dir.path(), "Script", "", &ask("two")).is_err());
        Ok(())
    }
}
