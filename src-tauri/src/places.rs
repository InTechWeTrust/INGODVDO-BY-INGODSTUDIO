// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! One folder per project, named so a person can find things in Explorer:
//!
//! ```text
//! projects\<project>\
//!   input\                      files the person drops in for this project
//!   refs\characters|locations|props|keyframes|clips|other\   reference pictures and clips
//!   covers\                     project_v2.png, ep01_v1.png
//!   sound\dubs|lines|stems|other\
//!   studio\                     the project's Fine-tune takes
//!   ep01 <episode>\clips\01.01 <clip>\take01.mp4 …
//!   ep01 <episode>\export\ep01_v1.mp4
//! studio\<yyyy-mm-dd>\          standalone studio takes
//! sound\voices|bgm|music|effects\   the shared sound library and Voice Masters
//! output\<project>\             what was delivered
//! ```
//!
//! Folder names are kept in the database the first time they are used, so a later rename of a
//! title never strands files. Tela still renders inside `data\runs`; finished files move here.

use crate::Desktop;
use anyhow::{Context, Result};
use ingod_contracts::Id;
use ingod_project::{Level, ShotPlace, StudioPlace, replace_paths};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Kinds of reference files, each with its own folder under `refs`.
pub(crate) fn refs_folder(kind: &str, file: &Path) -> &'static str {
    match kind {
        "character" => "characters",
        "location" => "locations",
        "prop" => "props",
        "keyframe" => "keyframes",
        _ if is_audio(file) => "",
        _ if is_video(file) => "clips",
        _ => "other",
    }
}

pub(crate) fn is_audio(file: &Path) -> bool {
    extension_in(file, &["wav", "mp3", "flac", "ogg", "m4a", "aac", "opus"])
}

fn is_video(file: &Path) -> bool {
    extension_in(file, &["mp4", "mov", "webm", "mkv", "avi"])
}

fn extension_in(file: &Path, list: &[&str]) -> bool {
    file.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A title as a Windows folder or file name: no reserved characters, no trailing dots or
/// spaces, at most 60 characters; `fallback` when nothing is left.
pub(crate) fn safe_name(title: &str, fallback: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c })
        .collect();
    let mut name = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > 60 {
        name = name.chars().take(60).collect();
    }
    let name = name.trim_end_matches(['.', ' ']).trim().to_owned();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "LPT1", "LPT2", "LPT3"];
    if name.is_empty() || reserved.iter().any(|r| name.eq_ignore_ascii_case(r)) {
        fallback.to_owned()
    } else {
        name
    }
}

/// `name`, or `name (2)`, `name (3)` … when another row at the same level has it.
fn unique(name: &str, taken: &[String]) -> String {
    let mut candidate = name.to_owned();
    let mut n = 2;
    while taken.contains(&candidate.to_lowercase()) {
        candidate = format!("{name} ({n})");
        n += 1;
    }
    candidate
}

/// The first free `stem.ext`, `stem_v2.ext`, `stem_v3.ext` … in `dir`.
pub(crate) fn versioned(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{extension}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem}_v{n}.{extension}")))
        .find(|path| !path.exists())
        .expect("a free name")
}

/// The next take number in a clip folder: one more than the highest `…take<NN>…` there.
pub(crate) fn next_take(dir: &Path, prefix: &str) -> u32 {
    let marker = format!("{prefix}take");
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix(&marker)?;
            rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0)
        + 1
}

/// Move a file, across drives too (copy, then remove the original).
pub(crate) fn move_file(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to).with_context(|| format!("Could not move {} to {}", from.display(), to.display()))?;
    fs::remove_file(from)?;
    Ok(())
}

/// Move a whole folder: a rename on the same drive, otherwise copy everything then remove the
/// original (the copy is removed again if any file fails).
pub(crate) fn move_tree(from: &Path, to: &Path) -> Result<()> {
    anyhow::ensure!(!to.exists(), "{} already exists", to.display());
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fn copy(from: &Path, to: &Path) -> Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            anyhow::ensure!(!kind.is_symlink(), "Links are not moved: {}", entry.path().display());
            if kind.is_dir() {
                copy(&entry.path(), &to.join(entry.file_name()))?;
            } else {
                fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
        Ok(())
    }
    if let Err(error) = copy(from, to) {
        let _ = fs::remove_dir_all(to);
        return Err(error.context(format!("Could not move {}", from.display())));
    }
    fs::remove_dir_all(from)?;
    Ok(())
}

/// Today's date as yyyy-mm-dd (UTC).
pub(crate) fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Where a clip's finished takes go, and the prefix of their file names.
pub(crate) struct TakePlace {
    pub dir: PathBuf,
    pub prefix: String,
}

impl Desktop {
    /// The project's folder, made (with its standard sub-folders) the first time.
    pub(crate) fn series_dir(&self, series: Id) -> Result<PathBuf> {
        // Standalone studio work has no project: its files sit in the studio folder.
        if self.db(|store| store.is_studio_series(series))? {
            let dir = self.studio_root();
            fs::create_dir_all(&dir)?;
            return Ok(dir);
        }
        let (title, folder) = self.db(|store| store.series_place(series))?;
        let name = self.kept_name(Level::Series, series, folder, &title, &format!("project {series}"))?;
        let dir = self.projects_root().join(name);
        if !dir.is_dir() {
            for sub in ["input", "refs", "covers", "sound"] {
                fs::create_dir_all(dir.join(sub))?;
            }
        }
        Ok(dir)
    }

    /// `ep01 <title>` inside the project's folder.
    pub(crate) fn episode_dir(&self, episode: Id) -> Result<PathBuf> {
        let (series, number, title, folder) = self.db(|store| store.episode_place(episode))?;
        let label = format!("ep{number:02} {}", safe_name(&title, ""));
        let name = self.kept_name(Level::Episode, episode, folder, label.trim(), &format!("ep{number:02}"))?;
        let dir = self.series_dir(series)?.join(name);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Where a take of this clip is saved.
    pub(crate) fn take_place(&self, shot: Id) -> Result<TakePlace> {
        let place: ShotPlace = self.db(|store| store.shot_folders(shot))?;
        let clip_label = format!(
            "{:02}.{:02} {}",
            place.scene_number,
            place.shot_number,
            safe_name(&place.shot_title, "")
        );
        let (dir, prefix) = match place.studio {
            StudioPlace::Standalone => {
                let name = safe_name(&place.shot_title, "studio");
                (self.studio_root().join(today()), format!("{name} "))
            }
            StudioPlace::Episode => {
                let name = safe_name(&place.shot_title, "studio");
                (self.series_dir(place.series)?.join("studio"), format!("{name} "))
            }
            StudioPlace::No => {
                let name = self.kept_name(
                    Level::Shot,
                    shot,
                    place.shot_folder.clone(),
                    clip_label.trim(),
                    &format!("{:02}.{:02}", place.scene_number, place.shot_number),
                )?;
                (self.episode_dir(place.episode)?.join("clips").join(name), String::new())
            }
        };
        fs::create_dir_all(&dir)?;
        Ok(TakePlace { dir, prefix })
    }

    /// The project's folder in the output folder: what was delivered for it.
    pub(crate) fn output_dir(&self, settings: &ingod_contracts::Settings, series: Id) -> Result<PathBuf> {
        let root = crate::desktop::selected_directory(&settings.export_folder, "Folder Output")?;
        let name = self
            .series_dir(series)?
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .context("Missing project folder name")?;
        let dir = root.join(name);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Move a take's files (video or picture, preview, last frame) into its clip's folder as
    /// `take<NN>[-kind]…`, rewriting every stored path. Files already in a project folder stay.
    pub(crate) fn file_take(&self, take: Id) -> Result<()> {
        let take = self.db(|store| store.take(take))?;
        if Path::new(&take.artifact).starts_with(self.projects_root())
            || Path::new(&take.artifact).starts_with(self.studio_root())
        {
            return Ok(());
        }
        let place = self.take_place(take.shot_id)?;
        let number = next_take(&place.dir, &place.prefix);
        let mut stem = format!("{}take{number:02}{}", place.prefix, crate::worker::take_suffix(&take.spec));
        if take.spec.mode != ingod_contracts::Mode::RelayVsr
            && Path::new(&take.artifact).file_stem().is_some_and(|s| s == "episode")
        {
            // Older 48/60 fps takes were saved as episode.mp4.
            stem.push_str(&format!("-{}fps", take.spec.fps));
        }
        let extension = Path::new(&take.artifact).extension().and_then(|e| e.to_str()).unwrap_or("mp4").to_owned();
        for (from, to) in [
            (Some(take.artifact.clone()), format!("{stem}.{extension}")),
            (take.thumbnail.clone(), format!("{stem}-preview.png")),
            (take.tail.clone(), format!("{stem}-last.png")),
        ] {
            let Some(from) = from.filter(|f| Path::new(f).is_file()) else { continue };
            let target = place.dir.join(to);
            move_file(Path::new(&from), &target)?;
            // Each path is rewritten right after its file moved: nothing points at a missing file.
            let moved = vec![(from, dunce::canonicalize(target)?.to_string_lossy().into_owned())];
            self.db(|store| store.rewrite_paths(&moved))?;
        }
        Ok(())
    }

    /// Move every project folder to a newly chosen projects folder and rewrite stored paths.
    /// Nothing may render meanwhile; a project that cannot move stops the change.
    pub(crate) fn move_projects(&self, chosen: &str) -> Result<()> {
        let old = self.projects_root();
        let new = crate::desktop::projects_root(chosen, self.workspace())?;
        if new == old {
            return Ok(());
        }
        anyhow::ensure!(
            !new.starts_with(&old) && !old.starts_with(&new),
            "Choose a projects folder that is not inside the current one"
        );
        let _idle = self.idle()?;
        let _guard = crate::deletion::media_guard(&self.root, false)?;
        let mut moves = Vec::new();
        for entry in fs::read_dir(&old)?.flatten() {
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let to = new.join(entry.file_name());
            move_tree(&entry.path(), &to)?;
            moves.push((format!("{}\\", entry.path().display()), format!("{}\\", to.display())));
            // Paths are rewritten per project, so a stop half way leaves every path true.
            let pair = moves.last().cloned().into_iter().collect::<Vec<_>>();
            self.db(|store| store.rewrite_paths(&pair))?;
            for timeline in fs::read_dir(self.root.join("timelines")).into_iter().flatten().flatten() {
                if let Ok(text) = fs::read_to_string(timeline.path()) {
                    let next = replace_paths(&text, &pair);
                    if next != text {
                        fs::write(timeline.path(), next)?;
                    }
                }
            }
        }
        self.set_projects_root(chosen)
    }

    /// The folder a project, episode or clip already has (nothing is made or named here).
    pub(crate) fn existing_folder(&self, kind: ingod_project::DeleteKind, id: Id) -> Option<PathBuf> {
        use ingod_project::DeleteKind;
        let series = |series: Id| -> Option<PathBuf> {
            let (_, folder) = self.db(|store| store.series_place(series)).ok()?;
            Some(self.projects_root().join(folder?))
        };
        let episode = |episode: Id| -> Option<PathBuf> {
            let (owner, _, _, folder) = self.db(|store| store.episode_place(episode)).ok()?;
            Some(series(owner)?.join(folder?))
        };
        let folder = match kind {
            DeleteKind::Film => series(id),
            DeleteKind::Episode => episode(id),
            DeleteKind::Clip => {
                let place = self.db(|store| store.shot_folders(id)).ok()?;
                (place.studio == StudioPlace::No)
                    .then(|| Some(episode(place.episode)?.join("clips").join(place.shot_folder?)))
                    .flatten()
            }
            DeleteKind::Take | DeleteKind::Asset => None,
        }?;
        let root = self.projects_root();
        (folder.starts_with(&root) && folder != root).then_some(folder)
    }

    /// After a project, episode or clip got a new name or number, give its folder the matching
    /// name (stored paths follow). Best effort: a folder in use keeps its name until next time.
    pub(crate) fn refresh_folders(&self, series: Id) {
        if let Err(error) = self.try_refresh_folders(series) {
            eprintln!("Folder names stay as they are: {error:#}");
        }
    }

    fn try_refresh_folders(&self, series: Id) -> Result<()> {
        if self.db(|store| store.is_studio_series(series))? {
            return Ok(());
        }
        let _guard = crate::deletion::media_guard(&self.root, false)?;
        let (title, kept) = self.db(|store| store.series_place(series))?;
        if let Some(old) = kept {
            let wanted = safe_name(&title, &format!("project {series}"));
            let output = self
                .settings()
                .ok()
                .and_then(|s| crate::desktop::selected_directory(&s.export_folder, "Folder Output").ok());
            if let Some(name) = self.rename_folder(Level::Series, series, &self.projects_root(), &old, &wanted)?
                && let Some(output) = output
                && output.join(&old).is_dir()
                && !output.join(&name).exists()
            {
                let _ = fs::rename(output.join(&old), output.join(&name));
            }
        }
        for (level, id) in self.db(|store| store.folder_rows(series))? {
            match level {
                Level::Episode => {
                    let (owner, number, title, kept) = self.db(|store| store.episode_place(id))?;
                    let Some(old) = kept else { continue };
                    let wanted = format!("ep{number:02} {}", safe_name(&title, ""));
                    self.rename_folder(level, id, &self.series_dir(owner)?, &old, wanted.trim())?;
                }
                Level::Shot => {
                    let place = self.db(|store| store.shot_folders(id))?;
                    let Some(old) = place.shot_folder.clone() else { continue };
                    if place.studio != StudioPlace::No {
                        continue;
                    }
                    let wanted = format!(
                        "{:02}.{:02} {}",
                        place.scene_number,
                        place.shot_number,
                        safe_name(&place.shot_title, "")
                    );
                    let parent = self.episode_dir(place.episode)?.join("clips");
                    self.rename_folder(level, id, &parent, &old, wanted.trim())?;
                }
                Level::Series => {}
            }
        }
        Ok(())
    }

    /// Rename `parent\old` to a unique form of `wanted`; returns the new name when it moved.
    fn rename_folder(&self, level: Level, id: Id, parent: &Path, old: &str, wanted: &str) -> Result<Option<String>> {
        let base = safe_name(wanted, old);
        if base == old {
            return Ok(None);
        }
        let name = self.db(|store| Ok(unique(&base, &store.sibling_folders(level, id)?)))?;
        if name == old {
            return Ok(None);
        }
        let (from, to) = (parent.join(old), parent.join(&name));
        if from.is_dir() {
            if to.exists() {
                return Ok(None);
            }
            if let Err(error) = fs::rename(&from, &to) {
                // Something has a file open in it: keep the old name for now.
                eprintln!("Keep {}: {error}", from.display());
                return Ok(None);
            }
            let pair = vec![(format!("{}\\", from.display()), format!("{}\\", to.display()))];
            self.db(|store| store.rewrite_paths(&pair))?;
            for timeline in fs::read_dir(self.root.join("timelines")).into_iter().flatten().flatten() {
                if let Ok(text) = fs::read_to_string(timeline.path()) {
                    let next = replace_paths(&text, &pair);
                    if next != text {
                        fs::write(timeline.path(), next)?;
                    }
                }
            }
        }
        self.db(|store| store.set_folder(level, id, &name))?;
        Ok(Some(name))
    }

    /// The folder name kept for a row, or a new unique one made from its title and kept.
    fn kept_name(&self, level: Level, id: Id, kept: Option<String>, title: &str, fallback: &str) -> Result<String> {
        if let Some(name) = kept.filter(|n| !n.trim().is_empty()) {
            return Ok(name);
        }
        let base = safe_name(title, fallback);
        self.db(|store| {
            let name = unique(&base, &store.sibling_folders(level, id)?);
            store.set_folder(level, id, &name)?;
            Ok(name)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_for_windows() {
        assert_eq!(safe_name("ราตรี: โผล่/จากเงา?", "x"), "ราตรี โผล่ จากเงา");
        assert_eq!(safe_name("  ...  ", "fallback"), "fallback");
        assert_eq!(safe_name("CON", "fallback"), "fallback");
        assert_eq!(safe_name("end. ", "x"), "end");
        assert_eq!(safe_name(&"ก".repeat(80), "x").chars().count(), 60);
    }

    #[test]
    fn unique_and_versioned_names() {
        assert_eq!(unique("A", &["a".into(), "a (2)".into()]), "A (3)");
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(versioned(dir.path(), "ep01", "mp4"), dir.path().join("ep01.mp4"));
        fs::write(dir.path().join("ep01.mp4"), "").unwrap();
        assert_eq!(versioned(dir.path(), "ep01", "mp4"), dir.path().join("ep01_v2.mp4"));
        assert_eq!(next_take(dir.path(), ""), 1);
        fs::write(dir.path().join("take03.mp4"), "").unwrap();
        fs::write(dir.path().join("take07-upscale.mp4"), "").unwrap();
        assert_eq!(next_take(dir.path(), ""), 8);
        assert_eq!(next_take(dir.path(), "x "), 1);
    }

    #[test]
    fn today_is_a_date() {
        let date = today();
        assert_eq!(date.len(), 10);
        assert!(date.starts_with("20"));
    }

    #[test]
    fn folders_follow_new_names() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let desktop = Desktop::open(dir.path().join("data"))?;
        let (series, shot) = desktop.db(|store| {
            let (series, episode) = store.create_workspace("เรื่องเก่า", "ตอนแรก")?;
            let scene = store.add_scene(episode, "ฉาก", "")?;
            Ok((series, store.add_shot(scene, "คลิปเก่า", &ingod_contracts::RenderSpec::default(), false)?))
        })?;
        let clip = desktop.take_place(shot)?.dir;
        fs::write(clip.join("take01.mp4"), b"v")?;
        let file = dunce::canonicalize(clip.join("take01.mp4"))?.to_string_lossy().into_owned();
        desktop.db(|store| store.add_asset(series, "ไฟล์", "media", &file))?;
        desktop.db(|store| store.rename_shot_at(shot, "คลิปใหม่", None))?;
        let film = desktop.db(|store| store.film(series))?;
        let settings = ingod_contracts::FilmSettings {
            title: "เรื่องใหม่".into(),
            description: film.description,
            theme: film.theme,
            aspect: film.aspect,
            resolution: film.resolution,
            dub_language: film.dub_language,
            main_model: film.main_model,
            realistic: film.realistic,
        };
        desktop.db(|store| store.update_film(series, &settings))?;
        desktop.refresh_folders(series);
        let moved = desktop.db(|store| store.assets(series))?.remove(0).path;
        assert!(moved.contains("เรื่องใหม่") && moved.contains("01.01 คลิปใหม่"), "{moved}");
        assert!(Path::new(&moved).is_file());
        assert_eq!(desktop.take_place(shot)?.dir.file_name().unwrap(), "01.01 คลิปใหม่");
        Ok(())
    }

    #[test]
    fn a_new_projects_folder_takes_the_projects_along() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let desktop = Desktop::open(dir.path().join("data"))?;
        let series = desktop.db(|store| store.create_series("หมัดสายฟ้า", ""))?;
        let refs = desktop.series_dir(series)?.join("refs").join("characters");
        fs::create_dir_all(&refs)?;
        fs::write(refs.join("ต้นกล้า.png"), b"png")?;
        let path = dunce::canonicalize(refs.join("ต้นกล้า.png"))?.to_string_lossy().into_owned();
        desktop.db(|store| store.add_asset(series, "ต้นกล้า", "character", &path))?;
        let chosen = dir.path().join("elsewhere");
        fs::create_dir_all(&chosen)?;
        desktop.move_projects(&chosen.to_string_lossy())?;
        let moved = desktop.db(|store| store.assets(series))?.remove(0).path;
        assert!(Path::new(&moved).starts_with(dunce::canonicalize(&chosen)?), "{moved}");
        assert_eq!(fs::read(&moved)?, b"png");
        assert!(!Path::new(&path).exists());
        assert_eq!(desktop.series_dir(series)?, dunce::canonicalize(chosen.join("หมัดสายฟ้า"))?);
        // Inside the current folder is refused.
        let inner = desktop.projects_root().join("x");
        assert!(desktop.move_projects(&inner.to_string_lossy()).is_err());
        Ok(())
    }
}
