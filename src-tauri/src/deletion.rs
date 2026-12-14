// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{commands::blocking, desktop::Desktop};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{Id, Timeline};
use ingod_project::{DeleteKind, DeletionPlan};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Write},
    path::{Component, Path, PathBuf},
};
use tauri::State;
use uuid::Uuid;

const MANAGED_FOLDERS: &[&str] = &["assets", "runs", "exports", "timelines"];

/// The people-facing folders whose files the app also manages: projects, standalone studio and
/// the sound library (set when the app opens and when the projects folder changes).
static EXTRA_ROOTS: std::sync::RwLock<Vec<PathBuf>> = std::sync::RwLock::new(Vec::new());

pub(crate) fn set_extra_roots(roots: Vec<PathBuf>) {
    if let Ok(mut extra) = EXTRA_ROOTS.write() {
        *extra = roots;
    }
}

fn extra_roots() -> Vec<PathBuf> {
    EXTRA_ROOTS.read().map(|roots| roots.clone()).unwrap_or_default()
}

#[derive(Default, Serialize)]
pub struct DeleteResult {
    files_removed: usize,
    files_recycled: usize,
    retained_files: usize,
    pub(crate) recovery_path: Option<String>,
}

#[tauri::command]
pub async fn delete_project_item(
    desktop: State<'_, Desktop>,
    kind: DeleteKind,
    id: Id,
) -> Result<DeleteResult, String> {
    let desktop = desktop.inner().clone();
    blocking(move || delete(&desktop, kind, id)).await
}

pub(crate) fn delete(desktop: &Desktop, kind: DeleteKind, id: Id) -> Result<DeleteResult> {
    let _idle = desktop.idle()?;
    let _guard = media_guard(&desktop.root, false)?;
    // The project, episode or clip folder: what is left in it after its files were parked
    // (the input folder, empty sub-folders) goes to the Recycle Bin.
    let leftover = desktop.existing_folder(kind, id);
    // Episodes and clips after the deleted one are renumbered: their folders follow.
    let renumbered = match kind {
        DeleteKind::Episode => desktop.db(|store| store.episode_series(id)).ok(),
        DeleteKind::Clip => desktop.db(|store| store.shot_folders(id)).ok().map(|place| place.series),
        _ => None,
    };
    let output_dir = desktop.settings()?.export_folder;
    let batch = Uuid::new_v4().to_string();
    let mut journal = Journal::new(&desktop.root, &batch);
    let result = desktop.db(|store| {
        store.delete_project_item(kind, id, &batch, |plan| {
            let deliveries = crate::deliveries::collect(desktop, plan, &output_dir)?;
            let planned = Files::prepare(&desktop.root, plan, &deliveries.internal_extra)?;
            let files_removed = planned.paths.iter().try_fold(0, |count, path| {
                Ok::<_, anyhow::Error>(count + count_files(path)?)
            })?;
            journal.park(&desktop.root, planned.paths)?;
            Ok((files_removed, planned.retained, deliveries))
        })
    });
    match result {
        Ok((files_removed, retained, deliveries)) => {
            let mut recovery = Vec::new();
            if !journal.original_paths.is_empty() {
                recovery.push(journal.folder.display().to_string());
            } else if let Err(error) = desktop.db(|store| store.forget_deletion(&batch)) {
                eprintln!("Clean up deletion marker {batch}: {error:#}");
            }
            if let Some(folder) = leftover.filter(|folder| folder.is_dir()) {
                let empty = fs::read_dir(&folder).map(|mut d| d.next().is_none()).unwrap_or(false);
                let removed = if empty { fs::remove_dir(&folder).map_err(anyhow::Error::from) } else {
                    trash::delete(&folder).map_err(anyhow::Error::from)
                };
                if let Err(error) = removed {
                    eprintln!("Leave folder {}: {error:#}", folder.display());
                }
            }
            let parked = deliveries.park();
            if let Some(series) = renumbered {
                drop(_guard);
                desktop.refresh_folders(series);
            }
            recovery.extend(
                parked
                    .recovery_paths
                    .iter()
                    .map(|path| path.display().to_string()),
            );
            Ok(DeleteResult {
                files_removed: files_removed + parked.moved,
                retained_files: retained + parked.retained,
                recovery_path: (!recovery.is_empty()).then(|| recovery.join("\n")),
                ..DeleteResult::default()
            })
        }
        Err(error) => {
            journal.rollback(&desktop.root, &error)?;
            Err(error)
        }
    }
}

// SQLite protects the rows. This also serializes timeline file replacement across windows and CLI.
pub(crate) fn media_guard(root: &Path, shared: bool) -> Result<File> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("media-changes.lock"))?;
    if shared {
        fs2::FileExt::try_lock_shared(&lock)
    } else {
        fs2::FileExt::try_lock_exclusive(&lock)
    }
    .context("Another window is changing project files. Try again when it finishes.")?;
    Ok(lock)
}

struct Files {
    paths: Vec<PathBuf>,
    retained: usize,
}

impl Files {
    fn prepare(root: &Path, plan: &DeletionPlan, extra: &[PathBuf]) -> Result<Self> {
        let shared = managed_set(root, plan.shared_files.iter().map(Path::new))?;
        let mut paths = BTreeSet::new();
        let mut retained = 0;
        for original in plan
            .files
            .iter()
            .map(Path::new)
            .chain(extra.iter().map(PathBuf::as_path))
        {
            if let Some(path) = managed_existing(root, original)? {
                ensure!(path.is_file(), "Expected an INGODVDO media file");
                if shared.contains(&path) {
                    retained += 1;
                } else {
                    paths.insert(path);
                }
            }
        }
        paths.extend(job_folders(root, &plan.jobs)?);
        for id in &plan.episodes {
            for extension in ["json", "lock"] {
                let candidate = root.join("timelines").join(format!("{id}.{extension}"));
                paths.extend(managed_existing(root, &candidate)?);
            }
        }
        let mut roots = Vec::<PathBuf>::new();
        for path in paths {
            if !roots.iter().any(|parent| path.starts_with(parent)) {
                roots.push(path);
            }
        }
        if roots.is_empty() {
            return Ok(Self {
                paths: roots,
                retained,
            });
        }
        ensure!(
            !shared.iter().any(|file| member(file, &roots)),
            "A file in this render folder is still owned by another project item"
        );
        if let Some(reason) = reference_block(root, plan, &roots)? {
            bail!("{reason}");
        }
        Ok(Self {
            paths: roots,
            retained,
        })
    }
}

pub(crate) fn retired_cover(root: &Path, plan: &DeletionPlan) -> Result<Option<PathBuf>> {
    let Some(raw) = plan.files.iter().next() else {
        return Ok(None);
    };
    let original = root.join(raw);
    let Ok(relative) = original.strip_prefix(root.join("assets")) else {
        return Ok(None);
    };
    let mut components = relative.components();
    let (Some(Component::Normal(batch)), Some(Component::Normal(file)), None) =
        (components.next(), components.next(), components.next())
    else {
        return Ok(None);
    };
    let expected_batch = batch
        .to_str()
        .and_then(|name| Uuid::parse_str(name).ok())
        .is_some_and(|id| id.get_version_num() == 4 && batch == id.to_string().as_str());
    let expected_file = matches!(
        file.to_str(),
        Some("cover.png" | "cover.jpg" | "cover.jpeg" | "cover.webp" | "cover.bmp")
    );
    if !expected_batch || !expected_file {
        return Ok(None);
    }
    let Some(path) = managed_existing(root, &original)? else {
        return Ok(None);
    };
    ensure!(path.is_file(), "Expected an INGODVDO cover image");
    let shared = managed_set(root, plan.shared_files.iter().map(Path::new))?;
    if shared.contains(&path) || reference_block(root, plan, std::slice::from_ref(&path))?.is_some()
    {
        return Ok(None);
    }
    Ok(Some(path))
}

fn reference_block(
    root: &Path,
    plan: &DeletionPlan,
    paths: &[PathBuf],
) -> Result<Option<&'static str>> {
    let configured = managed_set(root, plan.referenced_files.iter().map(Path::new))?;
    if configured.iter().any(|file| member(file, paths)) {
        return Ok(Some(
            "Remove this media from other clips or render presets before deleting it",
        ));
    }
    for episode in &plan.retained_episodes {
        let path = root.join("timelines").join(format!("{episode}.json"));
        if let Some(timeline) = managed_existing(root, &path)? {
            let timeline: Timeline = serde_json::from_slice(&fs::read(timeline)?)?;
            for clip in timeline.clips {
                if let Some(file) = managed_existing(root, Path::new(&clip.file))?
                    && member(&file, paths)
                {
                    return Ok(Some(
                        "Remove this media from the saved timeline before deleting it",
                    ));
                }
            }
        }
    }
    Ok(None)
}

fn member(file: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| file.starts_with(root))
}

fn managed_set<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<BTreeSet<PathBuf>> {
    let mut result = BTreeSet::new();
    for path in paths {
        result.extend(managed_existing(root, path)?);
    }
    Ok(result)
}

fn job_folders(root: &Path, jobs: &[(Id, i64)]) -> Result<Vec<PathBuf>> {
    let attempts: BTreeMap<_, _> = jobs.iter().copied().collect();
    if attempts.is_empty() {
        return Ok(Vec::new());
    }
    let mut folders = Vec::new();
    for entry in fs::read_dir(root.join("runs"))? {
        let entry = entry?;
        let name = entry.file_name();
        let Some((job, attempt)) = name
            .to_str()
            .and_then(|name| name.strip_prefix("job-"))
            .and_then(|name| name.split_once("-attempt-"))
        else {
            continue;
        };
        let (Ok(job), Ok(attempt)) = (job.parse(), attempt.parse::<i64>()) else {
            continue;
        };
        if attempts
            .get(&job)
            .is_some_and(|last| (1..=*last).contains(&attempt))
            && let Some(path) = managed_existing(root, &entry.path())?
        {
            ensure!(path.is_dir(), "Expected an INGODVDO render folder");
            folders.push(path);
        }
    }
    Ok(folders)
}

fn managed_existing(root: &Path, file: &Path) -> Result<Option<PathBuf>> {
    let path = root.join(file);
    let Ok(relative) = path.strip_prefix(root) else {
        return extra_existing(&path);
    };
    let mut components = relative.components();
    let Some(Component::Normal(folder)) = components.next() else {
        return Ok(None);
    };
    if !MANAGED_FOLDERS.iter().any(|name| folder == *name) || components.clone().next().is_none() {
        return Ok(None);
    }
    let mut checked = root.join(folder);
    let Some(metadata) = plain_metadata(&checked)? else {
        return Ok(None);
    };
    ensure!(metadata.is_dir(), "Expected an INGODVDO media folder");
    for component in components {
        let Component::Normal(part) = component else {
            bail!("Unsafe media path")
        };
        checked.push(part);
        if plain_metadata(&checked)?.is_none() {
            return Ok(None);
        }
    }
    let canonical = dunce::canonicalize(&checked)?;
    ensure!(
        canonical.starts_with(root.join(folder)),
        "Media escaped the project workspace"
    );
    Ok(Some(canonical))
}

/// A file or folder inside one of the people-facing folders (never the folder itself), checked
/// part by part for links like the data folder's own files.
fn extra_existing(path: &Path) -> Result<Option<PathBuf>> {
    let Some(root) = extra_roots().into_iter().find(|root| path.starts_with(root)) else {
        return Ok(None);
    };
    let relative = path.strip_prefix(&root)?;
    if relative.components().next().is_none() {
        return Ok(None);
    }
    let mut checked = root.clone();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            bail!("Unsafe media path")
        };
        checked.push(part);
        if plain_metadata(&checked)?.is_none() {
            return Ok(None);
        }
    }
    let canonical = dunce::canonicalize(&checked)?;
    ensure!(canonical.starts_with(&root), "Media escaped the project folder");
    Ok(Some(canonical))
}

fn plain_metadata(path: &Path) -> Result<Option<Metadata>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    ensure!(
        (metadata.is_dir() || metadata.is_file()) && !is_link(&metadata),
        "The deletion path contains a link or special file"
    );
    Ok(Some(metadata))
}

#[cfg(windows)]
fn is_link(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn count_files(path: &Path) -> Result<usize> {
    let metadata = plain_metadata(path)?.context("File changed while preparing deletion")?;
    if metadata.is_file() {
        return Ok(1);
    }
    let mut count = 0;
    for entry in fs::read_dir(path)? {
        count += count_files(&entry?.path())?;
    }
    Ok(count)
}

#[derive(Deserialize, Serialize)]
struct Manifest {
    original_paths: Vec<PathBuf>,
}

pub(crate) struct Journal {
    folder: PathBuf,
    original_paths: Vec<PathBuf>,
}

impl Journal {
    pub(crate) fn new(root: &Path, batch: &str) -> Self {
        Self {
            folder: root.join("deleted").join(batch),
            original_paths: Vec::new(),
        }
    }

    pub(crate) fn rollback(&self, root: &Path, error: &anyhow::Error) -> Result<()> {
        self.restore(root).with_context(|| {
            format!(
                "{error:#}. Some files may need recovery from {}",
                self.folder.display()
            )
        })
    }

    pub(crate) fn park(&mut self, root: &Path, paths: Vec<PathBuf>) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let parent = root.join("deleted");
        match fs::create_dir(&parent) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        ensure!(
            plain_metadata(&parent)?.is_some_and(|meta| meta.is_dir()),
            "The project recovery folder is unavailable"
        );
        fs::create_dir(&self.folder)?;
        self.original_paths = paths;
        let mut journal = File::create(self.folder.join("manifest.json"))?;
        journal.write_all(&serde_json::to_vec_pretty(&Manifest {
            original_paths: self.original_paths.clone(),
        })?)?;
        journal.sync_all()?;
        drop(journal);
        for (index, original) in self.original_paths.iter().enumerate() {
            fs::rename(original, self.entry(index, original)).with_context(|| {
                format!(
                    "Could not move {} to the recovery folder",
                    original.display()
                )
            })?;
        }
        Ok(())
    }

    fn restore(&self, root: &Path) -> Result<()> {
        for (index, original) in self.original_paths.iter().enumerate().rev() {
            let parked = self.entry(index, original);
            if plain_metadata(&parked)?.is_none() {
                continue;
            }
            ensure!(
                plain_metadata(original)?.is_none(),
                "An original location is already occupied"
            );
            let parent = original.parent().context("Missing original media folder")?;
            let direct = MANAGED_FOLDERS
                .iter()
                .any(|folder| parent == root.join(folder));
            ensure!(
                if direct {
                    plain_metadata(parent)?.is_some_and(|meta| meta.is_dir())
                } else {
                    managed_existing(root, parent)?.is_some_and(|path| path.is_dir())
                },
                "The original directory is outside the project workspace"
            );
            fs::rename(&parked, original)?;
        }
        if self.folder.exists() {
            let _ = fs::remove_file(self.folder.join("manifest.json"));
            fs::remove_dir(&self.folder)?;
        }
        Ok(())
    }

    fn entry(&self, index: usize, original: &Path) -> PathBuf {
        let mut name = std::ffi::OsString::from(format!("{index:06}-"));
        let fallback = std::ffi::OsStr::new("item");
        name.push(
            original
                .file_name()
                .filter(|name| name.len() < 100)
                .unwrap_or(fallback),
        );
        self.folder.join(name)
    }
}

pub(crate) fn recover_interrupted_deletions(desktop: &Desktop) -> Result<()> {
    let root = &desktop.root;
    let recovery = root.join("deleted");
    let Some(metadata) = plain_metadata(&recovery)? else {
        return Ok(());
    };
    ensure!(metadata.is_dir(), "Invalid project recovery folder");
    let Ok(_guard) = media_guard(root, false) else {
        return Ok(());
    };
    for entry in fs::read_dir(recovery)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(batch) = name.to_str().filter(|name| Uuid::parse_str(name).is_ok()) else {
            continue;
        };
        if desktop.db(|store| store.deletion_committed(batch))? || !entry.file_type()?.is_dir() {
            continue;
        }
        let folder = entry.path();
        ensure!(
            plain_metadata(&folder)?.is_some_and(|meta| meta.is_dir()),
            "Invalid project recovery batch"
        );
        let Some(metadata) = plain_metadata(&folder.join("manifest.json"))? else {
            continue;
        };
        ensure!(metadata.is_file(), "Invalid project recovery manifest");
        let manifest: Manifest = serde_json::from_slice(&fs::read(folder.join("manifest.json"))?)?;
        Journal {
            folder,
            original_paths: manifest.original_paths,
        }
        .restore(root)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::CoverKind;
    use ingod_project::Store;

    #[test]
    fn replacing_a_cover_parks_only_the_owned_copy_and_rolls_back_failed_updates() -> Result<()> {
        let base = dunce::canonicalize(std::env::temp_dir())?
            .join(format!("ingodvdo-cover-recovery-{}", Uuid::new_v4()));
        let workspace = base.join("workspace");
        let directory = workspace.join("assets").join(Uuid::new_v4().to_string());
        fs::create_dir_all(&directory)?;
        let owned = directory.join("cover.png");
        let source = base.join("original.png");
        fs::write(&owned, b"app-owned copy")?;
        fs::write(&source, b"user source")?;
        let path = owned.to_str().unwrap();
        let mut store = Store::open(":memory:")?;
        let (film, episode) = store.create_workspace("Film", "Opening")?;
        store.set_cover(CoverKind::Film, film, Some(path))?;
        store.set_cover(CoverKind::Episode, episode, Some(path))?;
        store.change_cover(CoverKind::Film, film, None, "shared", |plan| {
            assert_eq!(retired_cover(&workspace, plan)?, None);
            Ok(false)
        })?;
        assert!(owned.is_file());
        assert!(!store.deletion_committed("shared")?);

        let batch = Uuid::new_v4().to_string();
        let mut journal = Journal::new(&workspace, &batch);
        let failure = store
            .change_cover(CoverKind::Episode, episode, None, &batch, |plan| {
                let file = retired_cover(&workspace, plan)?.context("Expected previous cover")?;
                journal.park(&workspace, vec![file])?;
                bail!("Simulated commit preparation failure")
            })
            .unwrap_err();
        assert!(!owned.exists());
        journal.rollback(&workspace, &failure)?;
        assert!(owned.is_file());
        assert_eq!(store.board(None)?.episodes[0].cover.as_deref(), Some(path));
        assert!(!store.deletion_committed(&batch)?);

        store.change_cover(
            CoverKind::Episode,
            episode,
            source.to_str(),
            &batch,
            |plan| {
                let file = retired_cover(&workspace, plan)?.context("Expected previous cover")?;
                journal.park(&workspace, vec![file])?;
                Ok(true)
            },
        )?;
        assert!(store.deletion_committed(&batch)?);
        assert!(!owned.exists());
        assert_eq!(fs::read(journal.entry(0, &owned))?, b"app-owned copy");
        store.change_cover(CoverKind::Episode, episode, None, "external", |plan| {
            assert_eq!(retired_cover(&workspace, plan)?, None);
            Ok(false)
        })?;
        assert_eq!(fs::read(&source)?, b"user source");
        assert!(store.board(None)?.episodes[0].cover.is_none());
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn parks_a_take_and_keeps_its_shared_reference_image() -> Result<()> {
        let base = dunce::canonicalize(std::env::temp_dir())?
            .join(format!("ingodvdo-take-deletion-{}", Uuid::new_v4()));
        let workspace = base.join("workspace");
        let assets = workspace.join("assets");
        let run = workspace.join("runs/job-7-attempt-1");
        let sibling_run = workspace.join("runs/job-8-attempt-1");
        for directory in [&assets, &run, &sibling_run] {
            fs::create_dir_all(directory)?;
        }
        let artifact = run.join("take.mp4");
        let sibling = sibling_run.join("take.mp4");
        let shared_image = assets.join("keyframe.png");
        fs::write(&artifact, b"selected take")?;
        fs::write(&sibling, b"other take")?;
        fs::write(&shared_image, b"shared image")?;
        let plan = DeletionPlan {
            files: [
                artifact.to_string_lossy().into_owned(),
                shared_image.to_string_lossy().into_owned(),
            ]
            .into(),
            shared_files: [shared_image.to_string_lossy().into_owned()].into(),
            referenced_files: BTreeSet::new(),
            episodes: Vec::new(),
            retained_episodes: Vec::new(),
            jobs: vec![(7, 1)],
        };

        let files = Files::prepare(&workspace, &plan, &[])?;
        assert_eq!(files.retained, 1);
        assert_eq!(files.paths, vec![run.clone()]);
        let mut journal = Journal {
            folder: workspace.join("deleted").join(Uuid::new_v4().to_string()),
            original_paths: Vec::new(),
        };
        journal.park(&workspace, files.paths)?;
        assert!(!artifact.exists());
        assert_eq!(fs::read(&sibling)?, b"other take");
        assert_eq!(fs::read(&shared_image)?, b"shared image");
        journal.restore(&workspace)?;
        assert_eq!(fs::read(&artifact)?, b"selected take");
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn validates_files_and_parks_only_managed_paths_then_restores() -> Result<()> {
        let base = dunce::canonicalize(std::env::temp_dir())?
            .join(format!("ingodvdo-deletion-{}", Uuid::new_v4()));
        let root = base.join("workspace");
        fs::create_dir_all(root.join("assets"))?;
        fs::create_dir_all(root.join("timelines"))?;
        let file = root.join("assets").join("clip.mp4");
        let external = base.join("original.mp4");
        fs::write(&file, b"copied clip")?;
        fs::write(&external, b"original clip")?;
        let retained_timeline = root.join("timelines").join("1.json");
        let clip = ingod_contracts::Clip::new(
            file.display().to_string(),
            ingod_contracts::Kind::Video,
            0.0,
            3.0,
        );
        fs::write(
            &retained_timeline,
            serde_json::to_vec(&Timeline {
                clips: vec![clip],
                ..Timeline::default()
            })?,
        )?;
        let mut plan = DeletionPlan {
            files: [file.display().to_string(), external.display().to_string()].into(),
            shared_files: BTreeSet::new(),
            referenced_files: BTreeSet::new(),
            episodes: Vec::new(),
            retained_episodes: vec![1],
            jobs: Vec::new(),
        };
        assert!(Files::prepare(&root, &plan, &[]).is_err());
        plan.episodes = vec![1];
        plan.retained_episodes.clear();
        let selection = Files::prepare(&root, &plan, &[])?;
        assert_eq!(selection.paths.len(), 2);
        let mut journal = Journal {
            folder: root.join("deleted").join(Uuid::new_v4().to_string()),
            original_paths: Vec::new(),
        };
        journal.park(&root, selection.paths)?;
        assert!(!file.exists() && !retained_timeline.exists());
        assert_eq!(fs::read(&external)?, b"original clip");
        journal.restore(&root)?;
        assert_eq!(fs::read(&file)?, b"copied clip");
        assert!(retained_timeline.exists() && !journal.folder.exists());
        // This test owns the UUID-scoped fixture and created all of its files.
        fs::remove_dir_all(base)?;
        Ok(())
    }
}
