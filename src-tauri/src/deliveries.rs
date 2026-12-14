// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::desktop::Desktop;
use anyhow::{Context, Result, ensure};
use ingod_contracts::Id;
use ingod_project::DeletionPlan;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const MANIFEST: &str = "ingodvdo-delivery.json";
const RECOVERY_FOLDER: &str = ".ingodvdo-recycle";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Owner {
    Take(Id),
    Episode(Id),
}

impl Owner {
    fn prefix(self) -> String {
        match self {
            Self::Take(job) => format!("take-{job}"),
            Self::Episode(_) => "episode".into(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Fingerprint {
    bytes: u64,
    sha256: String,
}

impl Fingerprint {
    fn read(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut digest = Sha256::new();
        let bytes = io::copy(&mut file, &mut digest)?;
        Ok(Self {
            bytes,
            sha256: format!("{:x}", digest.finalize()),
        })
    }

    fn matches(&self, path: &Path) -> bool {
        safe_leaf(path).is_some_and(|length| length == self.bytes)
            && Self::read(path).is_ok_and(|actual| actual == *self)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    owner: Owner,
    file: PathBuf,
    fingerprint: Fingerprint,
}

#[derive(Default)]
pub(crate) struct DeliveryDeletion {
    pub internal_extra: Vec<PathBuf>,
    external: BTreeMap<PathBuf, Fingerprint>,
    retained: usize,
}

#[derive(Default)]
pub(crate) struct DeliveryPark {
    pub moved: usize,
    pub retained: usize,
    pub recovery_paths: Vec<PathBuf>,
}

fn same_file_path(path: &Path) -> bool {
    path.is_absolute() && dunce::canonicalize(path).is_ok_and(|actual| actual == path)
}

fn safe_leaf(path: &Path) -> Option<u64> {
    let metadata = fs::symlink_metadata(path).ok()?;
    (metadata.is_file() && same_file_path(path)).then_some(metadata.len())
}

fn read_manifest(path: &Path) -> Option<Manifest> {
    if safe_leaf(path)? > 16 * 1024 {
        return None;
    }
    let mut buffer = Vec::new();
    File::open(path)
        .ok()?
        .take(16 * 1024 + 1)
        .read_to_end(&mut buffer)
        .ok()?;
    serde_json::from_slice(&buffer).ok()
}

fn equals_delivery_name(path: &Path, extension: &str, owner: Owner) -> bool {
    if path.extension().and_then(|ext| ext.to_str()) != Some(extension) {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    let prefix = format!("{}-", owner.prefix());
    let Some(id) = stem.strip_prefix(&prefix) else {
        return false;
    };
    Uuid::parse_str(id).is_ok_and(|uuid| uuid.get_version_num() == 4 && uuid.to_string() == id)
}

fn insert_record(
    result: &mut DeliveryDeletion,
    source: &Path,
    marker: &Path,
    manifest: Manifest,
) -> bool {
    let Some(extension) = source.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    let owned = marker != manifest.file
        && equals_delivery_name(&manifest.file, extension, manifest.owner)
        && manifest.fingerprint.matches(source);
    if !owned {
        result.retained += usize::from(manifest.file.exists());
        return false;
    }
    if manifest.file.exists() {
        if manifest.fingerprint.matches(&manifest.file) {
            result.external.insert(manifest.file, manifest.fingerprint);
        } else {
            result.retained += 1;
        }
    }
    true
}

pub(crate) fn collect(
    desktop: &Desktop,
    plan: &DeletionPlan,
    output_dir: &str,
) -> Result<DeliveryDeletion> {
    let runs = desktop.data_dir("runs")?;
    let exports = desktop.data_dir("exports")?;
    let mut result = DeliveryDeletion::default();
    let mut legacy = Vec::new();
    let mut protected: BTreeSet<PathBuf> = plan
        .shared_files
        .iter()
        .chain(&plan.referenced_files)
        .map(|file| desktop.root.join(file))
        .collect();
    for file in plan.files.difference(&plan.shared_files) {
        let source = Path::new(file);
        let Some(parent) = source.parent() else {
            continue;
        };
        let Some(extension @ ("mp4" | "png")) = source.extension().and_then(|ext| ext.to_str())
        else {
            continue;
        };
        if safe_leaf(source).is_none() {
            continue;
        }
        if parent.parent() == Some(runs.as_path()) {
            let Some((job, _)) = plan.jobs.iter().find(|(job, attempt)| {
                parent.file_name().and_then(|name| name.to_str())
                    == Some(format!("job-{job}-attempt-{attempt}").as_str())
            }) else {
                continue;
            };
            let owner = Owner::Take(*job);
            let marker = parent.join(MANIFEST);
            if let Some(manifest) = read_manifest(&marker).filter(|entry| entry.owner == owner) {
                insert_record(&mut result, source, &marker, manifest);
                result.internal_extra.push(marker);
            } else {
                legacy.push((source.to_path_buf(), extension.to_owned(), owner));
            }
        } else if parent.parent() == Some(exports.as_path()) && extension == "mp4" {
            // This file is an approved final artifact recorded in the existing database.
            // Unregistered copies of older timeline exports have no such ownership proof.
            if !parent.join(MANIFEST).exists() {
                legacy.push((
                    source.to_path_buf(),
                    extension.to_owned(),
                    Owner::Episode(0),
                ));
            }
        }
    }
    if !plan.episodes.is_empty() {
        for item in fs::read_dir(&exports)? {
            let item = item?;
            let directory = item.path();
            if !item.file_type()?.is_dir()
                || !same_file_path(&directory)
                || Uuid::parse_str(&item.file_name().to_string_lossy()).is_err()
            {
                continue;
            }
            let marker = directory.join(MANIFEST);
            let Some(manifest) = read_manifest(&marker) else {
                continue;
            };
            let Owner::Episode(episode) = manifest.owner else {
                continue;
            };
            let source = directory.join("episode.mp4");
            if plan.episodes.contains(&episode) {
                if insert_record(&mut result, &source, &marker, manifest) {
                    result.internal_extra.extend([source, marker]);
                }
            } else {
                protected.insert(manifest.file);
            }
        }
    }
    // A delivered copy can subsequently be used as media by a retained project.
    // Its fingerprint still matches, but ownership is no longer exclusive.
    let matched = result.external.len();
    result.external.retain(|path, _| !protected.contains(path));
    result.retained += matched - result.external.len();
    if let Ok(output) = dunce::canonicalize(output_dir)
        && let Err(error) = find_legacy(
            &mut result,
            &plan.shared_files,
            &output,
            &legacy,
            &protected,
        )
    {
        eprintln!(
            "Look for older deliveries in {}: {error:#}",
            output.display()
        );
    }
    Ok(result)
}

fn find_legacy(
    result: &mut DeliveryDeletion,
    shared_files: &BTreeSet<String>,
    output: &Path,
    legacy: &[(PathBuf, String, Owner)],
    protected: &BTreeSet<PathBuf>,
) -> Result<()> {
    if legacy.is_empty() || !output.is_dir() {
        return Ok(());
    }
    let candidates = fs::read_dir(output)?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let bytes = safe_leaf(&path)?;
            Some((path, bytes))
        })
        .collect::<Vec<_>>();
    for (source, extension, owner) in legacy {
        let Some(bytes) = safe_leaf(source) else {
            continue;
        };
        let available: Vec<_> = candidates
            .iter()
            .filter(|(path, length)| {
                *length == bytes
                    && !protected.contains(path)
                    && !result.external.contains_key(path)
                    && equals_delivery_name(path, extension, *owner)
            })
            .map(|(path, _)| path)
            .collect();
        if available.is_empty() {
            continue;
        }
        let Ok(fingerprint) = Fingerprint::read(source) else {
            continue;
        };
        if matches!(owner, Owner::Episode(_))
            && shared_files.iter().any(|path| {
                let candidate = Path::new(path);
                candidate.extension().and_then(|ext| ext.to_str()) == Some("mp4")
                    && fingerprint.matches(candidate)
            })
        {
            continue;
        }
        let matched: Vec<_> = available
            .into_iter()
            .filter(|path| fingerprint.matches(path))
            .collect();
        if matches!(owner, Owner::Episode(_)) && matched.len() > 1 {
            // Older episode filenames contain no episode ID. Multiple equal files are ambiguous.
            result.retained += matched.len();
            continue;
        }
        for path in matched {
            result.external.insert(path.clone(), fingerprint.clone());
        }
    }
    Ok(())
}

impl DeliveryDeletion {
    pub(crate) fn park(self) -> DeliveryPark {
        let mut result = DeliveryPark {
            retained: self.retained,
            ..DeliveryPark::default()
        };
        let mut recovery = BTreeMap::<PathBuf, PathBuf>::new();
        for (file, fingerprint) in self.external {
            let moved = (|| -> Result<()> {
                ensure!(
                    fingerprint.matches(&file),
                    "Delivery was changed before removal"
                );
                let origin = file.parent().context("Delivery has no output directory")?;
                let target = if let Some(directory) = recovery.get(origin) {
                    directory.clone()
                } else {
                    let folder = origin.join(RECOVERY_FOLDER);
                    match fs::create_dir(&folder) {
                        Ok(()) => {}
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                        Err(error) => return Err(error.into()),
                    }
                    ensure!(
                        folder.is_dir() && same_file_path(&folder),
                        "Delivery recovery folder is unsafe"
                    );
                    let batch = folder.join(Uuid::new_v4().to_string());
                    fs::create_dir(&batch)?;
                    recovery.insert(origin.to_owned(), batch.clone());
                    batch
                };
                fs::rename(
                    &file,
                    target.join(file.file_name().context("Missing delivered filename")?),
                )?;
                if !result.recovery_paths.contains(&target) {
                    result.recovery_paths.push(target);
                }
                Ok(())
            })();
            if let Err(error) = moved {
                eprintln!("Keep delivery {}: {error:#}", file.display());
                result.retained += 1;
            } else {
                result.moved += 1;
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named_copy(dir: &Path, owner: Owner) -> PathBuf {
        dir.join(format!("{}-{}.mp4", owner.prefix(), Uuid::new_v4()))
    }

    #[test]
    fn legacy_take_requires_job_number_and_identical_bytes() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = dunce::canonicalize(temp.path())?;
        let output = root.join("output");
        fs::create_dir(&output)?;
        let source = root.join("take.mp4");
        let owner = Owner::Take(7);
        let matching = named_copy(&output, owner);
        let modified = named_copy(&output, owner);
        let different_job = named_copy(&output, Owner::Take(8));
        let imported = output.join("original.mp4");
        for file in [&source, &matching, &different_job, &imported] {
            fs::write(file, b"same")?;
        }
        fs::write(&modified, b"edit")?;

        let mut plan = DeliveryDeletion::default();
        find_legacy(
            &mut plan,
            &BTreeSet::new(),
            &output,
            &[(source.clone(), "mp4".into(), owner)],
            &BTreeSet::new(),
        )?;
        let parked = plan.park();
        assert_eq!(parked.moved, 1);
        assert_eq!(parked.retained, 0);
        assert!(!matching.exists());
        assert!(
            parked.recovery_paths[0]
                .join(matching.file_name().unwrap())
                .is_file()
        );
        assert!(modified.is_file() && different_job.is_file() && imported.is_file());
        assert!(source.is_file());
        Ok(())
    }

    #[test]
    fn registered_episode_copy_can_be_parked_after_output_folder_changes() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = dunce::canonicalize(temp.path())?;
        let original_folder = root.join("original-output");
        fs::create_dir(&original_folder)?;
        let source = root.join("episode.mp4");
        let marker = root.join(MANIFEST);
        let owner = Owner::Episode(14);
        let file = named_copy(&original_folder, owner);
        fs::write(&source, b"exported")?;
        fs::write(&file, b"exported")?;
        let manifest = Manifest {
            file: file.clone(),
            fingerprint: Fingerprint::read(&source)?,
            owner,
        };

        let mut plan = DeliveryDeletion::default();
        assert!(insert_record(&mut plan, &source, &marker, manifest));
        let result = plan.park();
        assert!(!file.exists());
        assert_eq!(result.moved, 1);
        assert_eq!(result.retained, 0);
        assert!(result.recovery_paths[0].starts_with(original_folder));
        Ok(())
    }

    #[test]
    fn legacy_episode_does_not_remove_ambiguous_equal_copies() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = dunce::canonicalize(temp.path())?;
        let output = root.join("output");
        fs::create_dir(&output)?;
        let source = root.join("episode.mp4");
        let owner = Owner::Episode(5);
        let first = named_copy(&output, owner);
        let second = named_copy(&output, owner);
        for path in [&source, &first, &second] {
            fs::write(path, b"same movie")?;
        }

        let mut plan = DeliveryDeletion::default();
        find_legacy(
            &mut plan,
            &BTreeSet::new(),
            &output,
            &[(source, "mp4".into(), owner)],
            &BTreeSet::new(),
        )?;
        let result = plan.park();
        assert_eq!((result.moved, result.retained), (0, 2));
        assert!(first.is_file() && second.is_file());
        Ok(())
    }

    #[test]
    fn changing_a_verified_delivery_before_parking_preserves_it() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = dunce::canonicalize(temp.path())?;
        let source = root.join("episode.mp4");
        let marker = root.join(MANIFEST);
        let owner = Owner::Episode(14);
        let file = named_copy(&root, owner);
        fs::write(&source, b"exported")?;
        fs::write(&file, b"exported")?;
        let manifest = Manifest {
            file: file.clone(),
            fingerprint: Fingerprint::read(&source)?,
            owner,
        };

        let mut plan = DeliveryDeletion::default();
        assert!(insert_record(&mut plan, &source, &marker, manifest));
        fs::write(&file, b"replaced")?;
        let result = plan.park();
        assert_eq!(result.moved, 0);
        assert_eq!(result.retained, 1);
        assert_eq!(fs::read(file)?, b"replaced");
        Ok(())
    }
}
