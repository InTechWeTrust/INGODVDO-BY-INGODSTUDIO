// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! A clip's reference pictures only steer the render when the prompt says who is in which picture.
//! Before a render, a project character or prop the prompt names gets its newest picture as a
//! reference when the clip has none of it yet, so does the one place it names, and each character, prop or place picture in the
//! clip's references gets its `<Picture N>` tag right after the first mention of its name.

use crate::desktop::Desktop;
use anyhow::Result;
use ingod_contracts::{Asset, Id, Mode, RenderSpec};

/// Image references a clip gets from names at most; Smart Audit compares four.
const MAX_ATTACHED: usize = 4;

/// Attach and tag the clip's reference pictures. Returns a note when anything changed.
/// True when the prompt outside the spoken lines is written in English: at most a few letters of
/// another script (a character name kept as the project spells it is fine).
pub fn directions_in_english(prompt: &str) -> bool {
    let directions = without_lines(prompt);
    let mut names: Vec<&str> = Vec::new();
    let foreign: usize = directions
        .split(|c: char| c.is_whitespace() || c.is_ascii_punctuation())
        .filter(|word| word.chars().any(|c| c.is_alphabetic() && !c.is_ascii()))
        .filter(|word| {
            // The same word again (a name) counts once.
            let new = !names.contains(word);
            names.push(word);
            new
        })
        .map(|word| word.chars().count())
        .sum();
    let total = directions.chars().filter(|c| !c.is_whitespace()).count().max(1);
    foreign * 5 <= total
}

pub fn tag(desktop: &Desktop, series: Id, spec: &mut RenderSpec) -> Result<Option<String>> {
    let assets = desktop.db(|store| store.assets(series))?;
    let mut notes = Vec::new();
    if matches!(
        spec.mode,
        Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast | Mode::Reference | Mode::LongVideo | Mode::Still
    ) {
        let attached = attach(&spec.prompt, &assets, &mut spec.references);
        if !attached.is_empty() {
            notes.push(format!("Reference pictures added for: {}", attached.join(", ")));
        }
    }
    if spec.references.is_empty() {
        return Ok(None);
    }
    let names = names_for(&spec.references, &assets);
    let (prompt, added) = tag_prompt(&spec.prompt, &names);
    if !added.is_empty() {
        spec.prompt = prompt;
        notes.push(format!("Reference pictures named in the prompt: {}", added.join(", ")));
    }
    Ok((!notes.is_empty()).then(|| notes.join("\n")))
}

/// Add the newest picture of each project character or prop the prompt names outside its spoken
/// lines, unless a picture of that name is already a reference, then the picture of the place it
/// names (the longest place name found, one place per clip). Assets come newest first.
pub(crate) fn attach(prompt: &str, assets: &[Asset], references: &mut Vec<String>) -> Vec<String> {
    let titles: Vec<&str> = assets.iter().map(|a| a.title.trim()).filter(|t| !t.is_empty()).collect();
    let mut seen = std::collections::HashSet::new();
    let mut added = Vec::new();
    for asset in assets.iter().filter(|a| matches!(a.kind.as_str(), "character" | "prop")) {
        let name = asset.title.trim();
        if name.is_empty() || !seen.insert(name.to_owned()) || !on_screen(prompt, name, &titles) {
            continue;
        }
        let already = assets
            .iter()
            .filter(|a| a.title.trim() == name)
            .any(|a| references.iter().any(|r| same_file(&a.path, r)));
        let pictures = references.iter().filter(|r| is_picture(r)).count();
        if already || pictures >= MAX_ATTACHED || !is_picture(&asset.path) {
            continue;
        }
        references.push(asset.path.clone());
        added.push(name.to_owned());
    }
    let has_place = assets
        .iter()
        .filter(|a| a.kind == "location")
        .any(|a| references.iter().any(|r| same_file(&a.path, r)));
    let place = assets
        .iter()
        .filter(|a| a.kind == "location" && is_picture(&a.path))
        .filter(|a| !a.title.trim().is_empty() && on_screen(prompt, a.title.trim(), &titles))
        .max_by_key(|a| a.title.trim().chars().count());
    let pictures = references.iter().filter(|r| is_picture(r)).count();
    if let Some(place) = place
        && !has_place
        && pictures < MAX_ATTACHED + 1
    {
        references.push(place.path.clone());
        added.push(place.title.trim().to_owned());
    }
    added
}

/// True when the prompt names `name` outside its spoken lines other than as the label of an
/// off-screen line, such as `Mae (phone voice) <d>` or `Mae (off-screen): <d>`: a voice alone does
/// not put a person in the picture.
fn on_screen(prompt: &str, name: &str, titles: &[&str]) -> bool {
    let mut from = 0;
    while let Some(found) = prompt[from..].find(name) {
        let at = from + found;
        let end = at + name.len();
        let spoken = prompt[..at].rfind("<d>").is_some_and(|open| prompt[open..at].find("</d>").is_none());
        if !spoken && !off_screen_label(&prompt[end..]) && !inside_longer(prompt, at, end, name, titles) {
            return true;
        }
        from = end;
    }
    false
}

/// True when `prompt[at..end]` (one mention of `name`) is part of a longer name from `titles`:
/// Thai writes words without spaces, so ยาย inside ผีหน้ายาย is not ยาย.
fn inside_longer(prompt: &str, at: usize, end: usize, name: &str, titles: &[&str]) -> bool {
    titles
        .iter()
        .filter(|longer| longer.len() > name.len() && longer.contains(name))
        .any(|longer| {
            prompt
                .match_indices(*longer)
                .any(|(start, found)| start <= at && end <= start + found.len())
        })
}

/// The text after a name is an off-screen note in brackets followed by a spoken line.
fn off_screen_label(rest: &str) -> bool {
    let Some(inner) = rest.trim_start().strip_prefix('(') else {
        return false;
    };
    let Some(close) = inner.find(')') else {
        return false;
    };
    let note = inner[..close].to_lowercase();
    let after = inner[close + 1..].trim_start();
    let after = after.strip_prefix(':').unwrap_or(after).trim_start();
    let marks = ["off", "o.s", "v.o", "phone", "voice", "เสียง", "โทรศัพท์", "นอกจอ", "นอกภาพ"];
    after.starts_with("<d>") && marks.iter().any(|mark| note.contains(mark))
}

fn is_picture(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".bmp"].iter().any(|ext| lower.ends_with(ext))
}

/// The prompt with every spoken line `<d>…</d>` taken out.
fn without_lines(prompt: &str) -> String {
    let mut out = String::new();
    let mut rest = prompt;
    while let Some(open) = rest.find("<d>") {
        out.push_str(&rest[..open]);
        match rest[open..].find("</d>") {
            Some(close) => rest = &rest[open + close + 4..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The asset name of each reference (None when the file is not a picture of the project).
fn names_for(references: &[String], assets: &[Asset]) -> Vec<Option<String>> {
    references
        .iter()
        .map(|file| {
            assets
                .iter()
                .find(|a| {
                    same_file(&a.path, file) && matches!(a.kind.as_str(), "character" | "prop" | "location")
                })
                .map(|a| a.title.trim().to_owned())
                .filter(|name| !name.is_empty())
        })
        .collect()
}

fn same_file(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.replace('/', "\\").to_lowercase();
    norm(a) == norm(b) || norm(b).ends_with(&norm(a)) || norm(a).ends_with(&norm(b))
}

/// Put `<Picture N>` after the first mention of each name that is not a dialogue label
/// (`Name <d>…`), and only when that picture is not tagged yet.
pub(crate) fn tag_prompt(prompt: &str, names: &[Option<String>]) -> (String, Vec<String>) {
    let mut text = prompt.to_owned();
    let mut added = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let Some(name) = name else { continue };
        let tag = format!("<Picture {}>", index + 1);
        if text.contains(&tag) {
            continue;
        }
        let mut from = 0;
        while let Some(found) = text[from..].find(name.as_str()) {
            let at = from + found;
            let end = at + name.len();
            // Skip a dialogue label and a name inside a spoken line.
            let label = text[end..].trim_start().starts_with("<d>") || off_screen_label(&text[end..]);
            let spoken = text[..at].rfind("<d>").is_some_and(|open| text[open..at].find("</d>").is_none());
            let titles: Vec<&str> = names.iter().flatten().map(String::as_str).collect();
            let part = inside_longer(&text, at, end, name, &titles);
            // Keep "Name (English name)" together: the tag goes after the brackets.
            let mut insert = end;
            let rest = &text[end..];
            if rest.trim_start().starts_with('(')
                && let Some(close) = rest.find(')')
            {
                insert = end + close + 1;
            }
            if !label && !spoken && !part {
                text.insert_str(insert, &format!(" {tag}"));
                added.push(format!("{name} {tag}"));
                break;
            }
            from = end;
        }
    }
    (text, added)
}

#[cfg(test)]
mod tests {
    use super::{attach, tag_prompt};
    use ingod_contracts::Asset;

    fn asset(id: i64, kind: &str, title: &str, path: &str) -> Asset {
        Asset { id, series_id: 1, title: title.into(), kind: kind.into(), version: 1, path: path.into(), description: String::new() }
    }

    #[test]
    fn named_characters_get_their_newest_picture_once() {
        // Newest first, as the project store lists them.
        let assets = vec![
            asset(3, "character", "Mali", "a/mali-v2.png"),
            asset(2, "character", "Mali", "a/mali-v1.png"),
            asset(1, "character", "Ton", "a/ton.png"),
            asset(4, "character", "Somchai", "a/somchai.png"),
        ];
        let mut refs = Vec::new();
        let prompt = "Mali runs across the roof and turns. Mali <d>Somchai!</d>";
        assert_eq!(attach(prompt, &assets, &mut refs), vec!["Mali"]);
        assert_eq!(refs, vec!["a/mali-v2.png"]);
        // A clip that already uses an older picture of Mali keeps it.
        let mut refs = vec!["a/mali-v1.png".to_owned()];
        assert!(attach(prompt, &assets, &mut refs).is_empty());
        assert_eq!(refs.len(), 1);
    }

    #[test]
    fn the_named_place_comes_after_the_people() {
        let assets = vec![
            asset(1, "character", "Mali", "a/mali.png"),
            asset(2, "location", "cafe", "a/cafe.png"),
            asset(3, "location", "cafe window table", "a/table.png"),
            asset(4, "location", "market", "a/market.png"),
        ];
        let mut refs = Vec::new();
        let prompt = "Mali sits at the cafe window table. Mali <d>market?</d>";
        assert_eq!(attach(prompt, &assets, &mut refs), vec!["Mali", "cafe window table"]);
        assert_eq!(refs, vec!["a/mali.png", "a/table.png"]);
        // A clip with a place picture already keeps it.
        let mut refs = vec!["a/market.png".to_owned()];
        assert_eq!(attach(prompt, &assets, &mut refs), vec!["Mali"]);
    }

    #[test]
    fn a_voice_off_screen_brings_no_picture() {
        let assets = vec![asset(1, "character", "Mali", "a/mali.png"), asset(2, "character", "Porn", "a/porn.png")];
        let mut refs = Vec::new();
        let prompt = "Mali answers the phone. Porn (phone voice) <d>ไข้ขึ้นนะ</d> Mali <d>ค่ะ</d> Porn(off-screen): <d>มานะ</d>";
        assert_eq!(attach(prompt, &assets, &mut refs), vec!["Mali"]);
        let names = vec![Some("Mali".to_owned()), Some("Porn".to_owned())];
        let (text, added) = tag_prompt(prompt, &names);
        assert_eq!(added, vec!["Mali <Picture 1>"]);
        assert!(text.contains("Porn (phone voice) <d>"));
        // Named on screen elsewhere, the person is attached.
        let mut refs = Vec::new();
        assert_eq!(attach("Porn waits by the door. Porn (off-screen) <d>มา</d>", &assets, &mut refs), vec!["Porn"]);
    }

    #[test]
    fn a_name_inside_a_longer_name_is_not_that_person() {
        let assets = vec![
            asset(1, "character", "ยาย", "a/yai.png"),
            asset(2, "character", "ผีหน้ายาย", "a/ghost.png"),
            asset(3, "character", "ปั๋น", "a/pan.png"),
        ];
        let mut refs = Vec::new();
        let prompt = "ปั๋น turns back to the mirror. ผีหน้ายาย is closer now. ผีหน้ายาย <d>เปิดให้ยายแล้วนี่ลูก</d>";
        assert_eq!(attach(prompt, &assets, &mut refs), vec!["ผีหน้ายาย", "ปั๋น"]);
        let names = vec![Some("ยาย".to_owned()), Some("ผีหน้ายาย".to_owned())];
        let (text, added) = tag_prompt("ผีหน้ายาย stands behind ยาย.", &names);
        assert_eq!(text, "ผีหน้ายาย <Picture 2> stands behind ยาย <Picture 1>.");
        assert_eq!(added.len(), 2);
    }

    #[test]
    fn directions_must_be_english_but_names_and_lines_may_be_thai() {
        assert!(super::directions_in_english(
            "Rooftop, night, rain. ต้นกล้า <Picture 1> turns to the camera and shouts, ต้นกล้า <d>พลังสายฟ้า ปลุกขึ้นมาเลย!</d>"
        ));
        assert!(!super::directions_in_english(
            "Rooftop. ราตรี <Picture 1>เดินออกจากเงามืดบนพื้นดาดฟ้าทันทีในเฟรมแรก กล้อง track ตามราตรี ราตรี <d>แกมาคนเดียว?</d>"
        ));
    }

    #[test]
    fn each_picture_is_named_once_and_dialogue_labels_stay_clean() {
        let prompt = "Rooftop, night. ต้นกล้า (Tongkla) throws punches at ราตรี. ต้นกล้า <d>แกไปไหนมา!</d> ราตรี <d>ต้นกล้า</d>";
        let names = vec![Some("ต้นกล้า".to_owned()), Some("ราตรี".to_owned()), None];
        let (text, added) = tag_prompt(prompt, &names);
        assert_eq!(
            text,
            "Rooftop, night. ต้นกล้า (Tongkla) <Picture 1> throws punches at ราตรี <Picture 2>. ต้นกล้า <d>แกไปไหนมา!</d> ราตรี <d>ต้นกล้า</d>"
        );
        assert_eq!(added.len(), 2);
        // Already tagged prompts and names only used as speakers are left alone.
        assert_eq!(tag_prompt(&text, &names).1.len(), 0);
        assert_eq!(tag_prompt("ต้นกล้า <d>ไป</d>", &names).1.len(), 0);
    }
}
