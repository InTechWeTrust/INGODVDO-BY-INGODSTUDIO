// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The continuity notebook of a project: who is who, what each scene looks like and what each shot
//! must show. The AI writes it from the project; Smart Audit and the voice step read it.

use crate::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct ContinuityBook {
    pub series_id: Id,
    /// Milliseconds since the Unix epoch; 0 when the project has no notebook yet.
    pub updated_ms: i64,
    pub summary: String,
    pub characters: Vec<CharacterNote>,
    pub scenes: Vec<SceneNote>,
    pub shots: Vec<ShotNote>,
}

/// One row of the character bible.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct CharacterNote {
    pub name: String,
    pub gender: String,
    pub age: String,
    pub nationality: String,
    pub personality: String,
    /// Face, hair, body.
    pub look: String,
    /// Usual clothes; a scene row may change them.
    pub wardrobe: String,
    /// One line describing the voice, used to make the character's voice.
    pub voice: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct SceneNote {
    pub scene_id: Id,
    pub location: String,
    pub time_of_day: String,
    pub lighting: String,
    /// Who wears what in this scene.
    pub wardrobe: String,
    pub props: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct DialogueLine {
    pub speaker: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct ShotNote {
    pub shot_id: Id,
    pub scene_id: Id,
    /// How many people are in frame.
    pub people: u8,
    pub characters: Vec<String>,
    /// Where each one stands and faces, e.g. "Mae left foreground facing right".
    pub positions: String,
    pub wardrobe: String,
    pub action: String,
    pub camera: String,
    pub dialogue: Vec<DialogueLine>,
    /// The shot's prompt when the notebook was written, copied from the project.
    pub prompt: String,
    /// How things stand when the shot ends, for the next shot to pick up.
    pub end_state: String,
}

impl ContinuityBook {
    pub fn shot(&self, shot: Id) -> Option<&ShotNote> {
        self.shots.iter().find(|s| s.shot_id == shot)
    }

    pub fn scene(&self, scene: Id) -> Option<&SceneNote> {
        self.scenes.iter().find(|s| s.scene_id == scene)
    }

    pub fn character(&self, name: &str) -> Option<&CharacterNote> {
        let name = name.trim();
        self.characters
            .iter()
            .find(|c| c.name.trim().eq_ignore_ascii_case(name))
    }
}
