// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::reference_tokens;
use anyhow::{Result, ensure};
mod compose;
pub use compose::compose;
#[cfg(test)]
#[path = "offline/tests.rs"]
mod composition_tests;

const PROMPT_LIMIT: usize = 24_000;

#[derive(PartialEq)]
enum AudioCue {
    Sound,
    Music,
}

fn cue(label: &str) -> Option<AudioCue> {
    match label.trim().to_ascii_lowercase().as_str() {
        "เสียง" | "เสียงบรรยากาศ" | "sound" | "overall_soundscape" => {
            Some(AudioCue::Sound)
        }
        "เพลง" | "ดนตรี" | "music" | "non_diegetic_music" => {
            Some(AudioCue::Music)
        }
        _ => None,
    }
}

/// Window-local audio remains inline so each cue stays with its intended action.
pub fn has_cues(prompt: &str) -> bool {
    prompt.contains("<d>")
        || prompt.split("||").flat_map(str::lines).any(|line| {
            let trimmed = line.trim();
            let line = trimmed
                .strip_prefix("integrated_multimodal_description:")
                .or_else(|| trimmed.strip_prefix("detailed_description:"))
                .unwrap_or(trimmed);
            line.split_once([':', '：']).is_some_and(|(label, value)| {
                let value = value.trim();
                cue(label).is_some() && !value.is_empty() && !value.eq_ignore_ascii_case("N/A")
            })
        })
}

pub(super) fn validate_dialogue(text: &str) -> Result<()> {
    Brief::parse(text, true).map(drop)
}

/// Format only the author's directions, with no inference, translation or model I/O.
pub fn offline_h3(idea: &str, seconds: u16, still: bool) -> Result<String> {
    ensure!(
        !idea.trim().is_empty() && idea.len() <= PROMPT_LIMIT && !idea.contains('\0'),
        "Enter a prompt of up to {PROMPT_LIMIT} UTF-8 bytes"
    );
    ensure!(
        still || (2..=60).contains(&seconds),
        "Choose a duration of 2–60 seconds"
    );
    let text = idea.trim();
    let brief = Brief::parse(text, still)?;
    let result = if still {
        brief.scene.join("\n")
    } else if text.starts_with("integrated_multimodal_description:")
        || text.starts_with("subject_definitions:")
    {
        text.to_owned()
    } else {
        brief.video(seconds, text)
    };
    ensure!(
        result.len() <= PROMPT_LIMIT,
        "Formatted prompt exceeds {PROMPT_LIMIT} UTF-8 bytes. Shorten the brief."
    );
    Ok(result)
}

#[derive(Default)]
struct Brief {
    scene: Vec<String>,
    sound: Vec<String>,
    music: Vec<String>,
}

impl Brief {
    fn parse(text: &str, still: bool) -> Result<Self> {
        let mut brief = Self::default();
        let mut in_dialogue = false;
        let windowed = text.contains("||");
        for line in text.split('\n') {
            let protected = in_dialogue;
            for token in line.split('<').skip(1) {
                if token.starts_with("d>") {
                    ensure!(!in_dialogue, "Nested <d> dialogue");
                    in_dialogue = true;
                } else if token.starts_with("/d>") {
                    ensure!(in_dialogue, "Unexpected </d> tag");
                    in_dialogue = false;
                }
            }
            if protected || in_dialogue {
                brief.scene.push(line.to_owned());
            } else {
                brief.add_line(line, still, windowed);
            }
        }
        ensure!(!in_dialogue, "Missing </d> tag");
        ensure!(
            brief.scene.iter().any(|s| !s.trim().is_empty()),
            "Describe the scene first"
        );
        Ok(brief)
    }

    fn add_line(&mut self, line: &str, still: bool, windowed: bool) {
        let Some((label, value)) = line.split_once([':', '：']) else {
            self.scene.push(line.to_owned());
            return;
        };
        let value = value.trim();
        // A separator belongs to the original window. Never relocate its contents.
        if value.is_empty() || line.contains("||") {
            self.scene.push(line.to_owned());
            return;
        }
        let extract_audio = !still && !windowed && !value.contains("<d>");
        match label.trim().to_ascii_lowercase().as_str() {
            "กล้อง" | "camera" => self.scene.push(format!("Camera: {value}")),
            "แสง" | "lighting" => self.scene.push(format!("Lighting: {value}")),
            "ฉาก" | "scene" => self.scene.push(format!("Scene: {value}")),
            "บทพูด" | "dialogue" if !still && !value.contains("<d>") => {
                self.scene.push(format!("<d>{value}</d>"));
            }
            _ if extract_audio && cue(label) == Some(AudioCue::Sound) => {
                self.sound.push(value.to_owned())
            }
            _ if extract_audio && cue(label) == Some(AudioCue::Music) => {
                self.music.push(value.to_owned())
            }
            _ => self.scene.push(line.to_owned()),
        }
    }

    fn video(&self, seconds: u16, original: &str) -> String {
        let scene = self.scene.join("\n");
        let refs = reference_tokens(original);
        let description = if refs.is_empty() {
            format!("integrated_multimodal_description: {scene}")
        } else {
            let labels = refs.into_iter().collect::<Vec<_>>().join(", ");
            format!(
                "subject_definitions: {labels}\nsummary: {seconds}-second video.\n\
                 retention_analysis: Retain the reference roles specified in the brief.\n\
                 detailed_description: {scene}"
            )
        };
        let field = |lines: &[String]| {
            if lines.is_empty() {
                "N/A".to_owned()
            } else {
                lines.join("\n")
            }
        };
        format!(
            "{description}\noverall_soundscape: {}\nnon_diegetic_music: {}",
            field(&self.sound),
            field(&self.music)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thai_brief_preserves_sequence_and_only_labels_explicit_speech() {
        let original =
            "แมวเดินผ่านป้าย “ตลาด”\nกล้อง: ระยะใกล้\nบทพูด: สวัสดี  ครับ\nเสียง: ฝนตก\nเพลง: เปียโน";
        let result = offline_h3(original, 8, false).unwrap();
        assert!(result.starts_with("integrated_multimodal_description:"));
        assert!(result.contains("แมวเดินผ่านป้าย “ตลาด”\nCamera: ระยะใกล้\n<d>สวัสดี  ครับ</d>"));
        assert!(result.ends_with("overall_soundscape: ฝนตก\nnon_diegetic_music: เปียโน"));
        assert_eq!(result.matches("<d>").count(), 1);
        assert_eq!(offline_h3(&result, 8, false).unwrap(), result);
    }

    #[test]
    fn references_and_existing_dialogue_are_never_renumbered_or_repeated_as_speech() {
        let original = "<Picture 4> follows <Video 2> || <Audio 3> <d>ไม่เปลี่ยน\nเสียง: ในประโยค</d>";
        let result = offline_h3(original, 25, false).unwrap();
        assert!(result.starts_with("subject_definitions:"));
        assert!(result.contains("detailed_description:"));
        assert!(result.contains(original));
        assert_eq!(
            super::super::reference_tokens(original),
            super::super::reference_tokens(&result)
        );
        assert_eq!(result.matches("ไม่เปลี่ยน").count(), 1);
        assert_eq!(offline_h3(&result, 25, false).unwrap(), result);
    }

    #[test]
    fn still_prompts_have_no_video_or_invented_sound_instructions() {
        let result = offline_h3("เด็กถือร่ม\nกล้อง： มุมสูง", 0, true).unwrap();
        assert_eq!(result, "เด็กถือร่ม\nCamera: มุมสูง");
    }

    #[test]
    fn labelled_existing_speech_and_repeated_sound_lines() {
        let result =
            offline_h3("Dialogue: <d>ตกลง</d>\nSound: Birds\nSound: Wind", 4, false).unwrap();
        assert_eq!(result.matches("<d>").count(), 1);
        assert!(result.contains("overall_soundscape: Birds\nWind"));
        assert!(result.contains("non_diegetic_music: N/A"));
    }

    #[test]
    fn long_take_sound_cues_remain_in_their_own_window() {
        let result = offline_h3("ฉาก: บ้าน\nเสียง: ไก่ขัน\n||\nฉาก: ถนน\nเสียง: รถ", 25, false).unwrap();
        let (first, second) = result.split_once("||").unwrap();
        assert!(first.contains("ไก่ขัน") && !first.contains("รถ"));
        assert!(second.contains("รถ") && !second.contains("ไก่ขัน"));
    }

    #[test]
    fn rejects_invalid_or_overlong_prompts_and_malformed_dialogue() {
        for input in [
            " ",
            "abc\0",
            "<d>oops",
            "</d>",
            "<d><d>x</d></d>",
            "เพลง: ฝน",
        ] {
            assert!(offline_h3(input, 4, false).is_err(), "{input}");
        }
        for seconds in [0, 1, 61] {
            assert!(offline_h3("ช็อต", seconds, false).is_err());
        }
        assert!(offline_h3(&"ก".repeat(8_000), 2, false).is_err());
        assert!(offline_h3(&"ก".repeat(8_001), 2, true).is_err());
    }
}
