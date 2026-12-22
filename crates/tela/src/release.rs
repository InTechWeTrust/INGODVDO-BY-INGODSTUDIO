// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::{VERSION, selected_file};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Metadata},
    io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};

mod manifest;

pub const RELEASE_URL: &str = "https://github.com/sfumato-ai/tela/releases/tag/v0.5.26";

struct Release {
    version: &'static str,
    executable: ReleaseFile,
    required: &'static [ReleaseFile],
    optional: ReleaseFile,
}

struct ReleaseFile {
    name: &'static str,
    bytes: u64,
    sha256: &'static str,
}

impl ReleaseFile {
    const fn new(name: &'static str, bytes: u64, sha256: &'static str) -> Self {
        Self {
            name,
            bytes,
            sha256,
        }
    }

    fn stamp(&self, path: PathBuf, metadata: Metadata) -> Result<FileStamp> {
        ensure!(
            metadata.is_file() && metadata.len() == self.bytes,
            "Unexpected size or file type for {}",
            self.name
        );
        Ok(FileStamp {
            path,
            modified: metadata.modified()?,
            created: metadata.created().ok(),
            sha256: self.sha256,
        })
    }
}

#[derive(PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    modified: SystemTime,
    created: Option<SystemTime>,
    sha256: &'static str,
}

// Polling the dashboard and checking the queue reuse the most recent result until a file changes.
static LAST_CHECK: Mutex<Option<Vec<FileStamp>>> = Mutex::new(None);

pub fn official_binary(value: &str) -> Result<PathBuf> {
    verified_release(value).map(|(binary, _)| binary)
}

/// Resolve a trusted binary and its exact feature version without starting Tela.
pub fn verified_release(value: &str) -> Result<(PathBuf, &'static str)> {
    let binary = selected_file(value, "Tela executable")?;
    let version = verify_release(&binary).with_context(|| {
        format!("Extract the official Tela {VERSION} Windows ZIP (cu134 or cu128) and select bin/tela.exe")
    })?;
    Ok((binary, version))
}

fn verify_release(binary: &Path) -> Result<&'static str> {
    ensure!(
        binary
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("tela.exe")),
        "Expected a file named tela.exe"
    );
    let release = manifest::for_executable(fs::metadata(binary)?.len())?;
    verify_bundle(binary, release)?;
    Ok(release.version)
}

fn verify_bundle(binary: &Path, release: &Release) -> Result<()> {
    let directory = binary.parent().context("Tela has no bin folder")?;
    let mut stamps = vec![
        release
            .executable
            .stamp(binary.to_owned(), fs::metadata(binary)?)?,
    ];
    for file in release.required {
        let path = directory.join(file.name);
        let metadata = fs::metadata(&path)
            .with_context(|| format!("Missing {} beside tela.exe", file.name))?;
        stamps.push(file.stamp(path, metadata)?);
    }
    let w4a4 = &release.optional;
    let path = directory.join(w4a4.name);
    match fs::metadata(&path) {
        Ok(metadata) => stamps.push(w4a4.stamp(path, metadata)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    let mut last = LAST_CHECK.lock().unwrap_or_else(|error| error.into_inner());
    if last.as_ref() == Some(&stamps) {
        return Ok(());
    }
    *last = None;
    if let Some(path) = first_mismatch(&stamps)? {
        anyhow::bail!(
            "Official Tela checksum does not match for {}",
            path.display()
        );
    }
    // Two writes in one filesystem timestamp tick may look identical.
    // Cache only stable, successfully verified installations.
    if stamps.iter().all(|s| {
        s.modified
            .elapsed()
            .is_ok_and(|age| age >= Duration::from_secs(2))
    }) {
        *last = Some(stamps);
    }
    Ok(())
}

fn first_mismatch(files: &[FileStamp]) -> Result<Option<PathBuf>> {
    for file in files {
        let mut input = File::open(&file.path)?;
        let mut digest = Sha256::new();
        io::copy(&mut input, &mut digest)?;
        if format!("{:x}", digest.finalize()) != file.sha256 {
            return Ok(Some(file.path.clone()));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_each_verified_windows_build_to_its_own_required_files() -> Result<()> {
        assert!(RELEASE_URL.ends_with(&format!("/v{VERSION}")));
        assert!(crate::at_least("0.5.23", "0.5.20") && crate::at_least("0.5.100", "0.5.23"));
        assert!(!crate::at_least("0.5.19", "0.5.20") && !crate::at_least("0.4.99", "0.5.0"));
        for (bytes, expected, cuda) in [
            (167_302_656, "0.5.26", "cudart64_12.dll"),
            (140_701_184, "0.5.26", "cudart64_13.dll"),
            (160_956_416, "0.5.23", "cudart64_12.dll"),
            (135_188_480, "0.5.23", "cudart64_13.dll"),
            (155_094_528, "0.5.20", "cudart64_12.dll"),
            (129_857_536, "0.5.20", "cudart64_13.dll"),
            (156_716_032, "0.5.19", "cudart64_12.dll"),
            (131_476_992, "0.5.19", "cudart64_13.dll"),
        ] {
            let release = manifest::for_executable(bytes)?;
            assert_eq!(release.version, expected);
            let names: Vec<_> = release.required.iter().map(|f| f.name).collect();
            assert!(names.contains(&"tela.dll") && names.contains(&cuda));
            assert_eq!(names.contains(&"h3.dll"), expected == "0.5.19");
            assert_eq!(release.optional.name, "tela_w4a4.dll");
        }
        assert!(manifest::for_executable(123).is_err());
        Ok(())
    }

    #[test]
    fn verifies_complete_bundle_and_rejects_mixed_or_modified_dlls() -> Result<()> {
        const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        const FIXTURE: Release = Release {
            version: "test",
            executable: ReleaseFile::new("tela.exe", 3, HASH),
            required: &[ReleaseFile::new("tela.dll", 3, HASH)],
            optional: ReleaseFile::new("tela_w4a4.dll", 3, HASH),
        };
        let dir = std::env::temp_dir().join(format!("tela-check-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir)?;
        let exe = dir.join("tela.exe");
        let dll = dir.join("tela.dll");
        let extra = dir.join("tela_w4a4.dll");
        let result = (|| -> Result<()> {
            fs::write(&exe, b"abc")?;
            assert!(verified_release(exe.to_str().unwrap()).is_err());
            assert!(verify_bundle(&exe, &FIXTURE).is_err());
            fs::write(&dll, b"abd")?;
            assert!(verify_bundle(&exe, &FIXTURE).is_err());
            fs::write(&dll, b"abc")?;
            verify_bundle(&exe, &FIXTURE)?;
            fs::write(&extra, b"abd")?;
            assert!(verify_bundle(&exe, &FIXTURE).is_err());
            fs::write(&extra, b"abc")?;
            verify_bundle(&exe, &FIXTURE)?;
            fs::write(&extra, b"abd")?;
            assert!(verify_bundle(&exe, &FIXTURE).is_err());
            fs::write(&extra, b"abc")?;
            fs::write(&dll, b"foreign")?;
            assert!(verify_bundle(&exe, &FIXTURE).is_err());
            Ok(())
        })();
        for path in [exe, dll, extra] {
            if path.exists() {
                fs::remove_file(path)?;
            }
        }
        fs::remove_dir(dir)?;
        result
    }

    #[test]
    fn rejects_same_size_modified_runtime_file() -> Result<()> {
        let path = std::env::temp_dir().join(format!("tela-check-{}", uuid::Uuid::new_v4()));
        let spec = ReleaseFile::new(
            "test.dll",
            3,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        );
        let outcome = (|| -> Result<()> {
            fs::write(&path, b"abc")?;
            let original = spec.stamp(path.clone(), fs::metadata(&path)?)?;
            assert_eq!(first_mismatch(&[original])?, None);

            fs::write(&path, b"abd")?;
            let changed = spec.stamp(path.clone(), fs::metadata(&path)?)?;
            assert_eq!(first_mismatch(&[changed])?, Some(path.clone()));
            Ok(())
        })();
        fs::remove_file(&path)?;
        outcome
    }
}
