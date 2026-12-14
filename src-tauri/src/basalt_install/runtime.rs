// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use std::{collections::HashMap, sync::LazyLock, time::SystemTime};

pub(super) const RUNTIME: &str = "basalt-v0.7.3";
pub(super) const MANIFEST: &str = "INGOD-SHA256SUMS.txt";
const MANIFEST_HASH: &str = include_str!("../../../tools/basalt-runtime.sha256");

#[derive(PartialEq)]
struct Stamp {
    len: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

static VERIFIED: LazyLock<Mutex<HashMap<PathBuf, (Stamp, String)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn verified_file(path: &Path, meta: &fs::Metadata, hashes: &[&str]) -> Result<()> {
    ensure!(
        !redirected(meta) && meta.is_file(),
        "Invalid runtime file {}",
        path.display()
    );
    let stamp = Stamp {
        len: meta.len(),
        modified: meta.modified()?,
        created: meta.created().ok(),
    };
    let mut cache = VERIFIED.lock().unwrap_or_else(|e| e.into_inner());
    if cache
        .get(path)
        .is_some_and(|(old, digest)| old == &stamp && hashes.contains(&digest.as_str()))
    {
        return Ok(());
    }
    let mut hash = Sha256::new();
    let mut source = File::open(path)?;
    let len = io::copy(&mut source, &mut hash)?;
    let actual = format!("{:x}", hash.finalize());
    ensure!(
        len == stamp.len && hashes.contains(&actual.as_str()),
        "SHA-256 mismatch for {}",
        path.display()
    );
    if stamp
        .modified
        .elapsed()
        .is_ok_and(|age| age >= Duration::from_secs(2))
    {
        cache.insert(path.to_owned(), (stamp, actual));
    }
    Ok(())
}

pub(super) fn verify_engine(folder: &Path) -> Result<PathBuf> {
    let root = dunce::canonicalize(folder)?;
    safe_folder(&root)?;
    let path = root.join(MANIFEST);
    let meta = fs::symlink_metadata(&path)?;
    ensure!(
        meta.is_file() && !redirected(&meta) && meta.len() < 4 * 1024 * 1024,
        "Invalid Basalt manifest"
    );
    let bytes = fs::read(&path)?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == MANIFEST_HASH.trim(),
        "Basalt runtime manifest mismatch"
    );
    for line in std::str::from_utf8(&bytes)?.lines() {
        let (digest, name) = line.split_once("  ").context("Malformed Basalt manifest")?;
        let file = root.join(name);
        ensure!(
            dunce::canonicalize(&file)?.starts_with(&root),
            "Basalt runtime component outside installation"
        );
        verified_file(&file, &fs::symlink_metadata(&file)?, &[digest])?;
    }
    Ok(root.join("bin/basalt.exe"))
}

fn engine_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let app = exe.parent().context("Missing application directory")?;
    let local = app.join("runtime").join(RUNTIME);
    if local.is_dir() {
        return Ok(local);
    }
    if let Some(parent) = app
        .parent()
        .filter(|_| app.ends_with("app") || app.ends_with("target"))
    {
        let dir = parent.join("runtime").join(RUNTIME);
        if dir.is_dir() {
            return Ok(dir);
        }
    }
    #[cfg(debug_assertions)]
    if let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        let folder = root.join("runtime").join(RUNTIME);
        if folder.is_dir() {
            return Ok(folder);
        }
    }
    anyhow::bail!(
        "Basalt 0.7.3 runtime missing. Install the INGODVDO build with the Basalt component."
    )
}

/// Both payloads are verified from disk before the managed service is allowed to start.
pub fn verified_runtime(model: &str, llm: &Path) -> Result<(PathBuf, PathBuf)> {
    let engine = verify_engine(&engine_dir()?)?;
    let path = if model.trim().is_empty() {
        default_model_path(llm)
    } else {
        PathBuf::from(model)
    };
    verify_model(&path)?;
    Ok((engine, dunce::canonicalize(path)?))
}
