// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Only explicit installation commands can start these pinned downloads.
pub(crate) mod storage;
use anyhow::{Context, Result, ensure};
use reqwest::{Url, blocking::Client, redirect::Policy};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

pub(crate) fn safe_folder(folder: &Path) -> Result<()> {
    ensure!(
        folder.is_absolute(),
        "Choose an absolute local model folder"
    );
    #[cfg(windows)]
    ensure!(
        matches!(folder.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_))),
        "Choose a local drive"
    );
    let mut path = PathBuf::new();
    for part in folder.components() {
        path.push(part);
        match part {
            Component::Prefix(_) | Component::RootDir => continue,
            Component::Normal(_) => {}
            _ => anyhow::bail!("Choose a folder without traversal"),
        }
        let meta = fs::symlink_metadata(&path)?;
        ensure!(meta.is_dir() && !redirected(&meta), "Invalid model folder");
    }
    ensure!(
        folder.file_name().is_some(),
        "Choose a folder below the drive root"
    );
    Ok(())
}

pub(crate) fn redirected(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

pub(crate) fn trusted(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some_and(|host| {
            host == "huggingface.co"
                || host.ends_with(".huggingface.co")
                || host.ends_with(".hf.co")
                // NVIDIA's own CUDA 12 runtime wheels for Drama-3, each pinned by SHA-256.
                || host == "files.pythonhosted.org"
                // GitHub release files (uv, Tela, Basalt, Bandit v2), each pinned by size and SHA-256.
                || host == "github.com"
                || host.ends_with(".githubusercontent.com")
        })
}

pub(crate) fn download(
    target: &Path,
    url: &str,
    bytes: u64,
    sha: &str,
    progress: impl FnMut(u64),
) -> Result<()> {
    ensure!(trusted(&Url::parse(url)?), "Untrusted model host");
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(8 * 3600))
        .redirect(Policy::custom(|next| {
            if next.previous().len() < 8 && trusted(next.url()) {
                next.follow()
            } else {
                next.error("Untrusted model download redirect")
            }
        }))
        .build()?;
    let response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|error| error.without_url())?;
    ensure!(
        response.content_length().is_none_or(|len| len == bytes),
        "Published model model size changed"
    );
    save(response, target, bytes, sha, progress)
}

pub(crate) fn save(
    mut input: impl Read,
    target: &Path,
    bytes: u64,
    expected: &str,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let dir = target.parent().context("Missing model folder")?;
    safe_folder(dir)?;
    ensure!(!target.try_exists()?, "Model file already exists");
    let temp = dir.join(format!(".model-{}.incomplete", uuid::Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| -> Result<()> {
        let mut digest = Sha256::new();
        let mut buf = vec![0; 1024 * 1024];
        let mut received = 0;
        let mut last = Instant::now();
        progress(0);
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            received += n as u64;
            ensure!(received <= bytes, "File exceeds expected model pack size");
            file.write_all(&buf[..n])?;
            digest.update(&buf[..n]);
            if last.elapsed() >= Duration::from_millis(500) {
                progress(received);
                last = Instant::now();
            }
        }
        ensure!(
            received == bytes && format!("{:x}", digest.finalize()) == expected,
            "Invalid model pack size or SHA-256"
        );
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    if let Err(err) = result {
        fs::remove_file(&temp)
            .with_context(|| format!("Failed to clean up incomplete download after {err}"))?;
        return Err(err);
    }
    safe_folder(dir).and_then(|_|storage::publish(&temp,target)).with_context(|| {
        format!("Cannot publish model without replacing existing files. Verified download retained at {}",temp.display())
    })?;
    progress(bytes);
    Ok(())
}
