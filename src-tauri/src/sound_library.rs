// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The sound library: shelves of audio (character voices, BGM, music, effects), each fed by folders the
//! person keeps on disk. The app only reads those folders; it never moves or deletes the files in them.
//! Every shelf always has its own folder under `input/sound/<shelf>` beside the program.

use crate::commands::{blocking, reply, Reply};
use crate::desktop::Desktop;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Manager, State};

pub const AUDIO: &[&str] = &["wav", "mp3", "flac", "ogg", "m4a", "aac", "opus"];
const MAX_FOLDERS: usize = 32;
const MAX_FILES: usize = 5000;
const MAX_DEPTH: usize = 6;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Shelf {
    Voice,
    Bgm,
    Music,
    Effects,
}

impl Shelf {
    pub const ALL: [Self; 4] = [Self::Voice, Self::Bgm, Self::Music, Self::Effects];

    fn folder_name(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Bgm => "bgm",
            Self::Music => "music",
            Self::Effects => "effects",
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
struct Saved {
    #[serde(default)]
    folders: BTreeMap<Shelf, Vec<String>>,
}

#[derive(Serialize)]
pub struct Folder {
    pub path: String,
    pub name: String,
    pub default: bool,
    /// Added by the app (spoken lines, a project's sound folder): shown, never unbound.
    pub auto: bool,
    pub exists: bool,
    pub files: usize,
}

#[derive(Serialize)]
pub struct SoundFile {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub kind: String,
    pub bytes: u64,
    pub modified_ms: u64,
}

#[derive(Serialize)]
pub struct ShelfView {
    pub shelf: Shelf,
    pub folders: Vec<Folder>,
    pub files: Vec<SoundFile>,
    /// More files than the app lists at once.
    pub truncated: bool,
}

#[derive(Serialize)]
pub struct Counts {
    pub shelf: Shelf,
    pub folders: usize,
}

fn saved_path(desktop: &Desktop) -> PathBuf {
    desktop.root.join("sound-library.json")
}

fn load(desktop: &Desktop) -> Result<Saved> {
    match fs::read(saved_path(desktop)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).context("sound-library.json is damaged")?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Saved::default()),
        Err(error) => Err(error.into()),
    }
}

fn save(desktop: &Desktop, saved: &Saved) -> Result<()> {
    let path = saved_path(desktop);
    let staged = path.with_extension("json.tmp");
    fs::write(&staged, serde_json::to_vec_pretty(saved)?)?;
    fs::rename(staged, path)?;
    Ok(())
}

fn default_folder(desktop: &Desktop, shelf: Shelf) -> Result<PathBuf> {
    let path = desktop.sound_root().join(shelf.folder_name());
    fs::create_dir_all(&path)?;
    Ok(dunce::canonicalize(path)?)
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Where a shelf folder comes from.
#[derive(Clone, PartialEq)]
enum Origin {
    Own,
    /// The app's own: spoken lines it made, or a project's sound folder (named here).
    Auto(String),
    Bound,
}

/// The shelf's folders: its own folder first, then (voice) the spoken lines the app made and
/// every project's sound folder by project name, then the folders the person keeps.
fn folders(desktop: &Desktop, saved: &Saved, shelf: Shelf) -> Result<Vec<(PathBuf, Origin)>> {
    let mut out = vec![(default_folder(desktop, shelf)?, Origin::Own)];
    let mut add = |path: PathBuf, origin: Origin| {
        if !out.iter().any(|(known, _)| same_path(known, &path)) {
            out.push((path, origin));
        }
    };
    if shelf == Shelf::Voice {
        add(desktop.sound_root().join("voice-lines"), Origin::Auto("บทพูดที่แอปสร้าง · Spoken lines".into()));
        let projects = desktop.db(|store| store.board(None))?.projects;
        for project in projects {
            if let Some(folder) = desktop.existing_folder(ingod_project::DeleteKind::Film, project.id) {
                let sound = folder.join("sound");
                if sound.is_dir() {
                    add(sound, Origin::Auto(format!("โปรเจ้ค · {}", project.title)));
                }
            }
        }
    }
    for path in saved.folders.get(&shelf).into_iter().flatten() {
        add(PathBuf::from(path), Origin::Bound);
    }
    Ok(out)
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn audio_kind(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    AUDIO.contains(&ext.as_str()).then_some(ext)
}

/// Count every sound file under `root` and list those whose name or path holds `query`
/// (lower case; empty lists all), at most `room` of them.
fn scan(root: &Path, depth: usize, out: &mut Vec<SoundFile>, room: &mut usize, query: &str) -> (usize, usize) {
    let Ok(entries) = fs::read_dir(root) else {
        return (0, 0);
    };
    let mut found = 0;
    let mut matched = 0;
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());
    for entry in entries {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() {
            if depth < MAX_DEPTH && !entry.file_name().to_string_lossy().starts_with('.') {
                let (all, hits) = scan(&path, depth + 1, out, room, query);
                found += all;
                matched += hits;
            }
        } else if let Some(ext) = kind.is_file().then(|| audio_kind(&path)).flatten() {
            found += 1;
            if !query.is_empty() && !path.to_string_lossy().to_lowercase().contains(query) {
                continue;
            }
            matched += 1;
            if *room == 0 {
                continue;
            }
            *room -= 1;
            let meta = entry.metadata().ok();
            out.push(SoundFile {
                name: path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: path.to_string_lossy().into_owned(),
                folder: String::new(),
                kind: ext,
                bytes: meta.as_ref().map_or(0, |m| m.len()),
                modified_ms: meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as u64),
            });
        }
    }
    (found, matched)
}

/// The shelf's folders and its files. With a `query`, every file is searched on disk and the
/// matches are listed, so a shelf of any size can be searched.
pub fn view(desktop: &Desktop, shelf: Shelf, query: &str) -> Result<ShelfView> {
    let saved = load(desktop)?;
    let query = query.trim().to_lowercase();
    let mut files = Vec::new();
    let mut room = MAX_FILES;
    let mut matched = 0;
    let mut shown = Vec::new();
    for (path, origin) in folders(desktop, &saved, shelf)? {
        let exists = path.is_dir();
        let before = files.len();
        let (found, hits) = if exists { scan(&path, 0, &mut files, &mut room, &query) } else { (0, 0) };
        let folder = path.to_string_lossy().into_owned();
        for file in &mut files[before..] {
            file.folder = folder.clone();
        }
        matched += hits;
        let name = match &origin {
            Origin::Auto(name) => name.clone(),
            _ => display_name(&path),
        };
        shown.push(Folder {
            name,
            path: folder,
            default: origin == Origin::Own,
            auto: matches!(origin, Origin::Auto(_)),
            exists,
            files: found,
        });
    }
    Ok(ShelfView { shelf, folders: shown, truncated: matched > files.len(), files })
}

pub fn bind(desktop: &Desktop, shelf: Shelf, folder: &str) -> Result<()> {
    let path = Path::new(folder.trim());
    ensure!(path.is_absolute(), "Choose a full folder path");
    ensure!(path.is_dir(), "That folder does not exist");
    let path = dunce::canonicalize(path)?;
    let mut saved = load(desktop)?;
    let known = folders(desktop, &saved, shelf)?;
    if known.iter().any(|(p, _)| same_path(p, &path)) {
        return Ok(());
    }
    let list = saved.folders.entry(shelf).or_default();
    ensure!(list.len() < MAX_FOLDERS, "A shelf can keep up to {MAX_FOLDERS} folders");
    list.push(path.to_string_lossy().into_owned());
    save(desktop, &saved)
}

pub fn unbind(desktop: &Desktop, shelf: Shelf, folder: &str) -> Result<()> {
    let mut saved = load(desktop)?;
    let path = Path::new(folder);
    ensure!(
        !same_path(&default_folder(desktop, shelf)?, path),
        "The shelf's own folder stays; empty it in Explorer instead"
    );
    if let Some(list) = saved.folders.get_mut(&shelf) {
        list.retain(|p| !same_path(Path::new(p), path));
    }
    save(desktop, &saved)
}

/// Is `path` one of the library's folders or inside one?
fn in_library(desktop: &Desktop, path: &Path) -> Result<bool> {
    let saved = load(desktop)?;
    let wanted = path.to_string_lossy().to_lowercase();
    for shelf in Shelf::ALL {
        for (folder, _) in folders(desktop, &saved, shelf)? {
            let folder = folder.to_string_lossy().to_lowercase();
            if wanted == folder || wanted.starts_with(&format!("{}\\", folder.trim_end_matches('\\'))) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[tauri::command]
pub async fn sound_shelf(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    shelf: Shelf,
    query: Option<String>,
) -> Reply<ShelfView> {
    let desktop = desktop.inner().clone();
    let shelf_view = blocking(move || view(&desktop, shelf, query.as_deref().unwrap_or(""))).await?;
    for folder in shelf_view.folders.iter().filter(|f| f.exists) {
        app.asset_protocol_scope()
            .allow_directory(&folder.path, true)
            .map_err(|error| error.to_string())?;
    }
    Ok(shelf_view)
}

#[tauri::command]
pub fn sound_counts(desktop: State<Desktop>) -> Reply<Vec<Counts>> {
    reply((|| {
        let saved = load(&desktop)?;
        Shelf::ALL
            .into_iter()
            .map(|shelf| Ok(Counts { shelf, folders: folders(&desktop, &saved, shelf)?.len() }))
            .collect()
    })())
}

#[tauri::command]
pub fn sound_bind(desktop: State<Desktop>, shelf: Shelf, folder: String) -> Reply<()> {
    reply(bind(&desktop, shelf, &folder))
}

#[tauri::command]
pub fn sound_unbind(desktop: State<Desktop>, shelf: Shelf, folder: String) -> Reply<()> {
    reply(unbind(&desktop, shelf, &folder))
}

/// Show a library file or folder in Explorer.
#[tauri::command]
pub fn sound_reveal(desktop: State<Desktop>, path: String) -> Reply<()> {
    reply((|| {
        let path = PathBuf::from(&path);
        ensure!(path.is_absolute() && in_library(&desktop, &path)?, "That path is not in the sound library");
        let mut explorer = std::process::Command::new("explorer.exe");
        if path.is_dir() {
            explorer.arg(&path);
        } else {
            explorer.arg(format!("/select,{}", path.display()));
        }
        explorer.spawn()?;
        Ok(())
    })())
}

#[cfg(test)]
mod tests;
