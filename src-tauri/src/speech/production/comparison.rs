// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

// Bound the direction matrix to ~64 MiB even if the recognizer repeats itself.
const MAX_TRANSCRIPT: usize = 16_384;

#[derive(Serialize)]
pub(super) struct LineMatch {
    expected: String,
    pub heard: String,
    pub changes: usize,
}

#[derive(Serialize)]
pub(super) struct Alignment {
    pub changes: usize,
    pub similarity: usize,
    pub lines: Vec<LineMatch>,
}

pub(super) fn extract(prompt: &str) -> String {
    prompt
        .split("<d>")
        .skip(1)
        .filter_map(|part| part.split_once("</d>"))
        .map(|(text, _)| text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn script_for(spec: &ingod_contracts::RenderSpec) -> String {
    if spec.options.storyboard.is_empty() {
        return extract(&spec.prompt);
    }
    spec.options
        .storyboard
        .iter()
        .map(|shot| extract(&shot.prompt))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn letters(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().flat_map(char::to_lowercase).filter(|c| {
        c.is_alphanumeric()
            || matches!(*c, '\u{0e31}' | '\u{0e34}'..='\u{0e3a}' | '\u{0e47}'..='\u{0e4e}' | '\u{0300}'..='\u{036f}')
    })
}

// Keep one byte of backtracking direction per Unicode character pair. This
// preserves line boundaries even when ASR combines adjacent spoken lines.
pub(super) fn align(expected: &str, heard: &str) -> Result<Alignment> {
    let mut original = Vec::new();
    let mut lines = Vec::new();
    for line in expected.lines().map(str::trim) {
        let start = original.len();
        original.extend(letters(line).map(|c| (c, lines.len())));
        if original.len() != start {
            lines.push(LineMatch {
                expected: line.into(),
                heard: String::new(),
                changes: 0,
            });
        }
    }
    let actual: Vec<_> = letters(heard).take(MAX_TRANSCRIPT + 1).collect();
    let (m, n) = (original.len(), actual.len());
    ensure!(
        (1..=4096).contains(&m),
        "Compare 1 to 4096 script characters at a time"
    );
    ensure!(
        n <= MAX_TRANSCRIPT,
        "Transcript exceeds the alignment limit"
    );
    let directions = path(&original, &actual);
    let (mut i, mut j) = (m, n);
    while i + j > 0 {
        let line = &mut lines[original[i.saturating_sub(1)].1];
        let movement = directions[i * (n + 1) + j];
        if movement != 1 {
            line.heard.push(actual[j - 1]);
        }
        if movement != 0 || original[i - 1].0 != actual[j - 1] {
            line.changes += 1;
        }
        if movement != 2 {
            i -= 1;
        }
        if movement != 1 {
            j -= 1;
        }
    }
    for line in &mut lines {
        line.heard = line.heard.chars().rev().collect();
    }
    let changes = lines.iter().map(|l| l.changes).sum::<usize>();
    Ok(Alignment {
        changes,
        similarity: 100 * (m.max(n) - changes) / m.max(n),
        lines,
    })
}

fn path(original: &[(char, usize)], actual: &[char]) -> Vec<u8> {
    let width = actual.len() + 1;
    let mut cost: Vec<usize> = (0..width).collect();
    let mut steps = vec![2; (original.len() + 1) * width];
    for (i, (letter, _)) in original.iter().enumerate() {
        let offset = (i + 1) * width;
        let mut previous = cost[0];
        cost[0] = i + 1;
        steps[offset] = 1;
        for (idx, c) in actual.iter().enumerate() {
            let j = idx + 1;
            // Bind repeated letters to the earliest matching line. Otherwise
            // a missing final line can steal a matching suffix from its neighbor.
            let diagonal = previous + usize::from(letter != c);
            let remove = cost[j] + 1;
            let insert = cost[j - 1] + 1;
            let best = if remove <= diagonal && remove <= insert {
                (remove, 1)
            } else if insert <= diagonal {
                (insert, 2)
            } else {
                (diagonal, 0)
            };
            previous = cost[j];
            cost[j] = best.0;
            steps[offset + j] = best.1;
        }
    }
    steps
}

pub(super) fn check(
    d: &Desktop,
    series: Id,
    take: Id,
    script: &str,
    language: Option<String>,
) -> Result<Value> {
    let _task = d.task()?;
    let _media = crate::deletion::media_guard(&d.root, true)?;
    let _speech = speech_lock(d)?;
    let script = checked_text(script, 4096)?;
    ensure!(letters(script).next().is_some(), "Enter the spoken words");
    ensure!(
        language
            .as_ref()
            .is_none_or(|lang| (2..=3).contains(&lang.len())
                && lang.bytes().all(|x| x.is_ascii_lowercase())),
        "Invalid language"
    );
    let (original, file) = take_file(d, series, take)?;
    ensure!(
        original.duration <= 600.0,
        "Check at most ten minutes per take"
    );
    let work = run(
        d,
        &d.settings()?,
        Pack::Whisper,
        SpeechDevice::Cpu,
        json!({"action":"transcribe","input":file,"language":language,"compare":true}),
    )?;
    let result: Value = serde_json::from_str(&ingod_process::read_text(
        &work.path().join("result.json"),
        900_000,
    )?)?;
    report(take, script, &result)
}

pub(super) fn report(take: Id, script: &str, result: &Value) -> Result<Value> {
    let transcript = result["text"].as_str().context("Missing transcript")?;
    let comparison = if letters(transcript).nth(MAX_TRANSCRIPT).is_some() {
        None
    } else {
        Some(align(script, transcript)?)
    };
    Ok(
        json!({"comparison":comparison,"transcript":transcript,"rms_dbfs":result["rms_dbfs"],"language":result["language"],"take":take}),
    )
}
