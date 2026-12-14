// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Smart Audit: a take is scored part by part, each part weighted, and the weighted total decides
//! whether the take passes. The hunt rules say what to render next when it does not.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What Smart Audit looks at. Each part is scored 0–10.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditPart {
    /// File, frame count, length, frame rate and audio track as requested.
    #[default]
    Technical,
    /// Exposure, frozen or broken frames, melted or blurred faces.
    Picture,
    /// The right people: faces and bodies match the character references.
    Identity,
    /// How many people, and where each stands and faces in the place.
    Blocking,
    /// Clothes, hair and make-up as the notebook gives them for this scene.
    Wardrobe,
    /// Location, set, props, time of day and light.
    Place,
    /// Picks up from the previous shot: positions, screen direction, light, state of things.
    Continuity,
    /// Action, performance and camera as the prompt asks.
    Motion,
    /// Sound track, spoken lines and lip-sync.
    Sound,
}

impl AuditPart {
    pub const ALL: [Self; 9] = [
        Self::Technical,
        Self::Picture,
        Self::Identity,
        Self::Blocking,
        Self::Wardrobe,
        Self::Place,
        Self::Continuity,
        Self::Motion,
        Self::Sound,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Technical => "technical",
            Self::Picture => "picture",
            Self::Identity => "identity",
            Self::Blocking => "blocking",
            Self::Wardrobe => "wardrobe",
            Self::Place => "place",
            Self::Continuity => "continuity",
            Self::Motion => "motion",
            Self::Sound => "sound",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.as_str() == value)
    }

    /// Default weights add up to 100.
    pub fn default_weight(self) -> u8 {
        match self {
            Self::Technical | Self::Wardrobe | Self::Place | Self::Continuity | Self::Motion => 10,
            Self::Picture | Self::Identity | Self::Blocking => 15,
            Self::Sound => 5,
        }
    }

    /// A take fails when one of these parts falls under the minimum, whatever its total.
    /// Place is one of them: a night scene rendered in daylight cannot be cut into the episode.
    pub fn critical(self) -> bool {
        matches!(self, Self::Technical | Self::Identity | Self::Blocking | Self::Place)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuditSettings {
    /// Weight of each part; a part left out keeps its default weight. 0 turns a part off.
    pub weights: BTreeMap<AuditPart, u8>,
    /// Weighted total (0–100) a take needs to pass.
    pub pass_score: u8,
    /// Lowest score (0–10) a critical part may have.
    pub critical_min: u8,
    /// Frames sent to the judge.
    pub frames: u8,
    /// Model for the picture judge; empty uses the prompt model.
    pub model: String,
    /// New episode clips speak with the characters' voices and the picture follows the sound.
    pub lipsync: bool,
}

impl Default for AuditSettings {
    fn default() -> Self {
        Self {
            weights: BTreeMap::new(),
            pass_score: 75,
            critical_min: 5,
            frames: 6,
            model: String::new(),
            lipsync: true,
        }
    }
}

impl AuditSettings {
    pub fn weight(&self, part: AuditPart) -> u8 {
        self.weights
            .get(&part)
            .copied()
            .unwrap_or_else(|| part.default_weight())
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.weights.values().any(|w| *w > 50) {
            return Err("Each Smart Audit weight is 0–50".into());
        }
        if AuditPart::ALL.iter().all(|part| self.weight(*part) == 0) {
            return Err("Give at least one Smart Audit part a weight".into());
        }
        if !(1..=100).contains(&self.pass_score) || self.critical_min > 10 {
            return Err("Smart Audit pass score is 1–100 and the critical minimum 0–10".into());
        }
        if !(2..=12).contains(&self.frames) {
            return Err("Smart Audit looks at 2–12 frames".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct PartScore {
    pub part: AuditPart,
    /// 0–10, or None when the part was not checked for this take.
    pub score: Option<u8>,
    #[serde(default)]
    pub note: String,
}

/// The result of Smart Audit for one take.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct AuditReport {
    pub parts: Vec<PartScore>,
    /// Weighted total, 0–100.
    pub total: f64,
    pub passed: bool,
    /// The picture judge ran; without it a take is never passed automatically.
    pub judged: bool,
    pub issues: Vec<String>,
    /// What the prompt should say differently, from the judge.
    pub fix: String,
    /// Which judge looked at the frames.
    pub judge: String,
}

impl AuditReport {
    /// Fill in total and passed from the part scores and the settings.
    pub fn settle(&mut self, settings: &AuditSettings) {
        let mut weighted = 0.0;
        let mut weights = 0.0;
        let mut critical_ok = true;
        for part in &self.parts {
            let Some(score) = part.score else { continue };
            let weight = f64::from(settings.weight(part.part));
            weighted += weight * f64::from(score.min(10));
            weights += weight;
            if part.part.critical() && weight > 0.0 && score < settings.critical_min {
                critical_ok = false;
            }
        }
        self.total = if weights > 0.0 {
            (weighted / weights * 10.0 * 10.0).round() / 10.0
        } else {
            0.0
        };
        self.passed = self.judged && critical_ok && self.total >= f64::from(settings.pass_score);
    }

    pub fn score(&self, part: AuditPart) -> Option<u8> {
        self.parts.iter().find(|p| p.part == part).and_then(|p| p.score)
    }

    /// The parts that pulled the take down, weakest first.
    pub fn weak_parts(&self, settings: &AuditSettings) -> Vec<AuditPart> {
        let mut weak: Vec<_> = self
            .parts
            .iter()
            .filter_map(|p| p.score.map(|s| (s, p.part)))
            .filter(|(s, part)| {
                settings.weight(*part) > 0
                    && (*s < 7 || (part.critical() && *s < settings.critical_min))
            })
            .collect();
        weak.sort();
        weak.into_iter().map(|(_, part)| part).collect()
    }
}

pub const DEFAULT_HUNT_SEEDS: u8 = 3;
pub const DEFAULT_HUNT_TAKES: u8 = 2;
pub const MAX_HUNT_SEEDS: u8 = 12;
pub const MAX_HUNT_TAKES: u8 = 6;

/// What to render after a take that did not pass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HuntStep {
    /// Same prompt, new seed.
    Seed,
    /// Rewrite the prompt from what Smart Audit found, then render it.
    Take,
    /// No renders left: keep the best take for a person to decide.
    Done,
}

/// Renders each prompt version gets. `seeds` counts every render of the shot, the first included,
/// and earlier versions get the extra renders: 3 seeds over 2 takes is 2 then 1.
pub fn seeds_for_take(seeds: u8, takes: u8, take: u8) -> u8 {
    let takes = takes.clamp(1, seeds.max(1));
    if take == 0 || take > takes {
        return 0;
    }
    seeds / takes + u8::from(take - 1 < seeds % takes)
}

/// `rendered` counts renders so far, `in_take` the renders of the current prompt version `take`.
/// Seeds come first; once a version has used its share, the prompt is rewritten.
pub fn hunt_step(seeds: u8, takes: u8, rendered: u8, take: u8, in_take: u8) -> HuntStep {
    let takes = takes.clamp(1, seeds.max(1));
    if rendered >= seeds {
        HuntStep::Done
    } else if in_take < seeds_for_take(seeds, takes, take) {
        HuntStep::Seed
    } else if take < takes {
        HuntStep::Take
    } else {
        HuntStep::Seed
    }
}

pub fn validate_hunt(seeds: u8, takes: u8) -> Result<(), String> {
    if !(1..=MAX_HUNT_SEEDS).contains(&seeds) || !(1..=MAX_HUNT_TAKES).contains(&takes) {
        return Err(format!(
            "Seeds are 1–{MAX_HUNT_SEEDS} and takes 1–{MAX_HUNT_TAKES}"
        ));
    }
    if takes > seeds {
        return Err("Each take needs at least one seed: use as many seeds as takes or more".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(scores: &[(AuditPart, u8)]) -> AuditReport {
        AuditReport {
            parts: scores
                .iter()
                .map(|(part, score)| PartScore { part: *part, score: Some(*score), note: String::new() })
                .collect(),
            judged: true,
            ..AuditReport::default()
        }
    }

    #[test]
    fn default_weights_add_up_to_one_hundred() {
        let total: u32 = AuditPart::ALL.iter().map(|p| u32::from(p.default_weight())).sum();
        assert_eq!(total, 100);
        assert!(AuditSettings::default().validate().is_ok());
    }

    #[test]
    fn weighted_total_counts_only_checked_parts() {
        let settings = AuditSettings::default();
        let mut all_eight = report(&AuditPart::ALL.map(|p| (p, 8)));
        all_eight.settle(&settings);
        assert_eq!(all_eight.total, 80.0);
        assert!(all_eight.passed);
        let mut partial = report(&[(AuditPart::Identity, 10), (AuditPart::Sound, 0)]);
        partial.parts.push(PartScore { part: AuditPart::Wardrobe, score: None, note: String::new() });
        partial.settle(&settings);
        // 15×10 + 5×0 over 20 → 75
        assert_eq!(partial.total, 75.0);
    }

    #[test]
    fn a_weak_critical_part_fails_a_high_total() {
        let settings = AuditSettings::default();
        let mut scores = AuditPart::ALL.map(|p| (p, 10));
        scores[3] = (AuditPart::Blocking, 3);
        let mut take = report(&scores);
        take.settle(&settings);
        assert!(take.total > 85.0);
        assert!(!take.passed);
        assert_eq!(take.weak_parts(&settings), vec![AuditPart::Blocking]);
    }

    #[test]
    fn a_take_is_never_passed_without_the_judge() {
        let mut take = report(&AuditPart::ALL.map(|p| (p, 10)));
        take.judged = false;
        take.settle(&AuditSettings::default());
        assert_eq!(take.total, 100.0);
        assert!(!take.passed);
    }

    #[test]
    fn changed_weights_move_the_total() {
        let mut settings = AuditSettings::default();
        settings.weights.insert(AuditPart::Sound, 0);
        let mut take = report(&[(AuditPart::Identity, 10), (AuditPart::Sound, 0)]);
        take.settle(&settings);
        assert_eq!(take.total, 100.0);
    }

    #[test]
    fn default_hunt_is_two_seeds_then_one_rewritten_take() {
        assert_eq!(seeds_for_take(3, 2, 1), 2);
        assert_eq!(seeds_for_take(3, 2, 2), 1);
        // first render (take 1, seed 1) failed → another seed
        assert_eq!(hunt_step(3, 2, 1, 1, 1), HuntStep::Seed);
        // second render failed → rewrite the prompt
        assert_eq!(hunt_step(3, 2, 2, 1, 2), HuntStep::Take);
        // third render (take 2) failed → out of renders
        assert_eq!(hunt_step(3, 2, 3, 2, 1), HuntStep::Done);
    }

    #[test]
    fn hunt_shares_spread_over_every_take() {
        for (seeds, takes) in [(1, 1), (3, 2), (6, 2), (7, 3), (12, 6), (5, 5)] {
            let sum: u8 = (1..=takes).map(|t| seeds_for_take(seeds, takes, t)).sum();
            assert_eq!(sum, seeds, "{seeds}/{takes}");
            assert!((1..=takes).all(|t| seeds_for_take(seeds, takes, t) >= 1));
        }
        assert_eq!(hunt_step(1, 1, 1, 1, 1), HuntStep::Done);
        assert_eq!(hunt_step(6, 2, 3, 1, 3), HuntStep::Take);
        assert!(validate_hunt(2, 3).is_err());
        assert!(validate_hunt(3, 2).is_ok());
    }
}
