// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use crate::{Asset, Episode, Id};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outfit {
    pub character: Id,
    pub image: Option<Id>,
    pub instruction: String,
    pub referenced_only: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SceneWardrobe {
    pub assets: Vec<Asset>,
    pub outfits: Vec<Outfit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WardrobePreview {
    pub revision: i64,
    pub candidate: Option<Id>,
    pub selected_take: Option<Id>,
    pub changed: bool,
    pub shot: Id,
    pub title: String,
    pub prompt: String,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SheetArchive {
    pub episodes: Vec<Episode>,
    pub rows: Vec<SheetResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SheetResult {
    pub job: Id,
    pub episode: String,
    pub state: String,
    pub error: Option<String>,
    pub artifact: Option<String>,
    pub saved: Option<Id>,
}
