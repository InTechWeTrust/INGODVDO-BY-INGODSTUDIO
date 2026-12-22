// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Series templates: ready starting points (premise, genre, tone, look and how each episode is
//! built) that a brief can pick by id. Written for INGODVDO in our own words; each was adapted from
//! the idea of one template in OpenTV's catalogue (Apache-2.0), named in `source`, with nothing
//! copied from it.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::OnceLock};

const BUILT_IN: &str = include_str!("templates.json");

pub const CATEGORIES: [&str; 8] = ["drama", "comic", "mv", "ad", "pet", "game", "talking", "other"];

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Template {
    pub id: String,
    /// The OpenTV template whose idea this one was adapted from.
    pub source: String,
    pub category: String,
    pub title_th: String,
    pub title_en: String,
    pub summary_th: String,
    pub aspect: String,
    pub episodes: u16,
    pub min_minutes: f32,
    pub max_minutes: f32,
    pub goal: String,
    pub idea: String,
    pub genre: String,
    pub tone: String,
    pub look: String,
    /// How each episode is built: the opening grab, how often it turns, how it ends.
    pub engine: String,
    /// Signature picture moments the series should have.
    pub moments: Vec<String>,
}

/// Every built-in template, read once.
pub fn all() -> &'static [Template] {
    static TEMPLATES: OnceLock<Vec<Template>> = OnceLock::new();
    TEMPLATES.get_or_init(|| serde_json::from_str(BUILT_IN).unwrap_or_default())
}

/// A template's text in Thai, for the person who picks one. The brain works from the English text.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Thai {
    pub idea: String,
    pub genre: String,
    pub tone: String,
    pub look: String,
    pub engine: String,
    pub moments: Vec<String>,
}

pub fn thai(id: &str) -> Option<&'static Thai> {
    static THAI: OnceLock<HashMap<String, Thai>> = OnceLock::new();
    THAI.get_or_init(|| serde_json::from_str(include_str!("templates.th.json")).unwrap_or_default()).get(id)
}

pub fn find(id: &str) -> Result<&'static Template> {
    let id = id.trim();
    all()
        .iter()
        .find(|t| t.id == id)
        .with_context(|| format!("No series template \"{id}\"; list them with series_templates"))
}

/// Templates of a category (blank = any) that hold every word of `query` in their texts (case ignored), or, when none
/// does, those that hold some of them, closest first.
pub fn search(category: &str, query: &str) -> Vec<&'static Template> {
    let words: Vec<String> = query
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '/' | '|'))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut found: Vec<(usize, &Template)> = all()
        .iter()
        .filter(|t| category.trim().is_empty() || t.category == category.trim())
        .map(|t| {
            let thai = thai(&t.id).map(|th| format!("{} {} {}", th.genre, th.tone, th.idea)).unwrap_or_default();
            let text = format!(
                "{} {} {} {} {} {} {} {thai}",
                t.id, t.title_th, t.title_en, t.summary_th, t.genre, t.tone, t.idea
            )
            .to_lowercase();
            (words.iter().filter(|w| text.contains(w.as_str())).count(), t)
        })
        .filter(|(hits, _)| words.is_empty() || *hits > 0)
        .collect();
    // Every word when a template has them all; else the closest ones first.
    let most = found.iter().map(|(hits, _)| *hits).max().unwrap_or(0);
    if most == words.len() {
        found.retain(|(hits, _)| *hits == most);
    }
    found.sort_by_key(|(hits, _)| std::cmp::Reverse(*hits));
    found.into_iter().map(|(_, t)| t).collect()
}

/// The checks every built-in template passes (also run by the tests).
pub fn problems(template: &Template) -> Vec<String> {
    let mut out = Vec::new();
    let id = &template.id;
    let parts = id.split('-').count();
    if !(3..=6).contains(&parts) || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        out.push(format!("{id}: id must be kebab-case, 3-6 words"));
    }
    if !CATEGORIES.contains(&template.category.as_str()) {
        out.push(format!("{id}: unknown category {}", template.category));
    }
    if !["vertical", "wide", "square"].contains(&template.aspect.as_str()) {
        out.push(format!("{id}: unknown aspect {}", template.aspect));
    }
    if !(1..=super::MAX_EPISODES).contains(&template.episodes) {
        out.push(format!("{id}: episodes must be 1-{}", super::MAX_EPISODES));
    }
    let (low, high) = (template.min_minutes * 60.0, template.max_minutes * 60.0);
    if !(super::EPISODE_SECONDS.0 as f32 <= low && low <= high && high <= super::EPISODE_SECONDS.1 as f32) {
        out.push(format!("{id}: minutes out of range"));
    }
    for (name, value) in [
        ("title_th", &template.title_th),
        ("title_en", &template.title_en),
        ("summary_th", &template.summary_th),
        ("goal", &template.goal),
        ("idea", &template.idea),
        ("genre", &template.genre),
        ("tone", &template.tone),
        ("look", &template.look),
        ("engine", &template.engine),
        ("source", &template.source),
    ] {
        if value.trim().is_empty() {
            out.push(format!("{id}: {name} is empty"));
        }
    }
    if !(4..=8).contains(&template.moments.len()) {
        out.push(format!("{id}: 4-8 moments"));
    }
    out
}

/// Fails when the built-in list does not parse: a broken file must not pass for an empty one.
pub fn check_built_in() -> Result<usize> {
    let parsed: Vec<Template> = serde_json::from_str(BUILT_IN).context("templates.json does not parse")?;
    let mut ids: Vec<&str> = parsed.iter().map(|t| t.id.as_str()).collect();
    ids.sort_unstable();
    let before = ids.len();
    ids.dedup();
    ensure!(ids.len() == before, "templates.json has an id twice");
    let found: Vec<String> = parsed.iter().flat_map(problems).collect();
    ensure!(found.is_empty(), "templates.json: {}", found.join("; "));
    Ok(parsed.len())
}
