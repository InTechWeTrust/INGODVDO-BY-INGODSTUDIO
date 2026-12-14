// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Text-only interchange for revision proposals. Render assets never enter an LLM request.
use crate::{Id, Mode};
use serde::{Deserialize, Serialize};

pub const MAX_EDIT_SHOTS: usize = 32;
pub const MAX_EDIT_TURNS: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoryText {
    pub id: Id,
    pub title: String,
    pub prompt: String,
    pub seconds: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorySource {
    pub revision: i64,
    pub scene: Id,
    pub scene_number: i64,
    pub position: i64,
    pub mode: Mode,
    pub text: StoryText,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoryTurn {
    pub instruction: String,
    pub reply: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoryRevision {
    pub base: Vec<StorySource>,
    pub shots: Vec<StoryText>,
    pub turns: Vec<StoryTurn>,
}

impl StoryRevision {
    pub fn new(base: Vec<StorySource>) -> Self {
        let shots = base.iter().map(|s| s.text.clone()).collect();
        Self {
            base,
            shots,
            turns: Vec::new(),
        }
    }

    pub fn changed(&self) -> impl Iterator<Item = (&StorySource, &StoryText)> {
        self.base
            .iter()
            .zip(&self.shots)
            .filter(|(old, new)| old.text != **new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proposal_comparison_does_not_mutate_the_source() {
        let text = StoryText {
            id: 8,
            title: "Before".into(),
            prompt: "A lake".into(),
            seconds: 4,
        };
        let source = StorySource {
            revision: 1,
            scene: 3,
            scene_number: 1,
            position: 1,
            mode: Mode::TextVideo,
            text,
        };
        let mut proposal = StoryRevision::new(vec![source]);
        assert_eq!(proposal.changed().count(), 0);
        proposal.shots[0].seconds = 6;
        let (old, new) = proposal.changed().next().unwrap();
        assert_eq!((old.text.seconds, new.seconds), (4, 6));
    }
}
