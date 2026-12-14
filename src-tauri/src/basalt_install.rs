// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

mod runtime;
use crate::model_fetch::{self, redirected, safe_folder, storage};
use crate::{commands::blocking, desktop::Desktop};
use anyhow::{Context, Result, ensure};
pub use runtime::verified_runtime;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter, State};

const MODEL_NAME: &str = "Qwen4-35B-A3B-NVFP4.basalt";
pub const MODEL_BYTES: u64 = 34_384_266_513;
const CURRENT: &str = "fde27ca96fb02865c677d689a453ae23e826ddfb";
const SHA: &str = "09bc931b1a7b8e2544fcc2b9d8c567f72e778fd4b4cbad0d7c21f7a74e3d07c0";
// Existing installations from the publisher's 8d5b27684bcfd9c4950f443ac727a8802716aa4d.
const PRIOR_SHA: &str = "82d6bdee6ec49ecf56ba38c55265d698d0954070ca8089c368820c14bfdd9371";
const PACK: &str = "Qwen4-35B-A3B-NVFP4-Basalt";
const REPO: &str = "https://huggingface.co/jesdga/Qwen4-35B-A3B-Basalt";
static INSTALL: Mutex<()> = Mutex::new(());

/// The Qwen4 pack in the LLM folder of the Models folder.
pub fn default_model_path(llm: &Path) -> PathBuf {
    let root = llm;
    let pack = |suffix: &str| root.join(format!("{PACK}-{suffix}")).join(MODEL_NAME);
    let old = pack("8d5b276");
    let current = pack(&CURRENT[..7]);
    if !current.exists() && old.is_file() {
        old
    } else {
        current
    }
}

fn require_model_root(root: &Path) -> Result<()> {
    safe_folder(root).with_context(|| {
        format!("ไม่พบโฟลเดอร์เริ่มต้นที่ใช้งานได้ {} กรุณาเลือกโฟลเดอร์ติดตั้งบนไดรฟ์ในเครื่องที่ว่างอย่างน้อย 35 GB · Choose an existing local installation folder with at least 35 GB free.",root.display())
    })
}

pub fn verify_model(path: &Path) -> Result<()> {
    safe_folder(path.parent().context("Missing model folder")?)?;
    let meta = fs::symlink_metadata(path).context("Qwen4 NVFP4 pack not found")?;
    ensure!(
        path.extension().is_some_and(|e| e == "basalt")
            && meta.is_file()
            && !redirected(&meta)
            && meta.len() == MODEL_BYTES,
        "Choose the official Qwen4 35B A3B NVFP4 Basalt pack"
    );
    runtime::verified_file(path, &meta, &[SHA, PRIOR_SHA])
}

pub(crate) fn install(folder: Option<String>, llm: &Path, progress: impl FnMut(u64)) -> Result<PathBuf> {
    let _guard = INSTALL
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Qwen installation is already running"))?;
    let target = if let Some(folder) = folder.filter(|s| !s.trim().is_empty()) {
        PathBuf::from(folder).join(MODEL_NAME)
    } else {
        let path = default_model_path(llm);
        require_model_root(llm)?;
        let folder = path.parent().context("Missing model folder")?;
        if !folder.try_exists()? {
            fs::create_dir(folder)?;
        }
        path
    };
    let dir = target.parent().context("Missing model folder")?;
    safe_folder(dir)?;
    match fs::symlink_metadata(&target) {
        Ok(_) => verify_model(&target)?,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            storage::preflight(dir)?;
            ensure!(
                fs2::available_space(dir)? >= MODEL_BYTES + 256 * 1024 * 1024,
                "Insufficient space for the 34.38 GB Qwen4 pack"
            );
            let url = format!("{REPO}/resolve/{CURRENT}/{MODEL_NAME}");
            model_fetch::download(&target, &url, MODEL_BYTES, SHA, progress)?;
        }
        Err(err) => return Err(err.into()),
    }
    Ok(target)
}

#[tauri::command]
pub async fn install_qwen4(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    folder: Option<String>,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let _task = desktop.task()?;
        let llm = desktop.settings()?.model_dir(ingod_contracts::ModelKind::Llm);
        let path = install(folder, &llm, |received| {
            let _ = app.emit(
                "model-download",
                serde_json::json!({
                    "file":MODEL_NAME,"received":received,"total":MODEL_BYTES
                }),
            );
        })?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::runtime::{MANIFEST, RUNTIME, verify_engine};
    use super::*;
    use crate::model_fetch::{save, trusted};
    use std::io::Cursor;

    const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn dry_transfer_verifies_size_digest_and_never_overwrites() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let target = temp.path().join(MODEL_NAME);
        for bytes in [b"ab".as_slice(), b"abcd", b"abd"] {
            assert!(save(Cursor::new(bytes), &target, 3, SHA_ABC, |_| {}).is_err());
            assert!(!target.exists());
        }
        save(Cursor::new(b"abc"), &target, 3, SHA_ABC, |_| {})?;
        assert_eq!(fs::read(&target)?, b"abc");
        assert!(save(Cursor::new(b"abc"), &target, 3, SHA_ABC, |_| {}).is_err());
        assert!(verify_model(&target).is_err());
        assert_eq!(fs::read_dir(temp.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn concurrent_target_is_preserved_alongside_complete_verified_download() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let target = temp.path().join(MODEL_NAME);
        let err = save(Cursor::new(b"abc"), &target, 3, SHA_ABC, |progress| {
            if progress == 0 {
                fs::write(&target, b"existing").unwrap();
            }
        })
        .unwrap_err();
        assert_eq!(fs::read(&target)?, b"existing");
        let staged = fs::read_dir(temp.path())?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .find(|file| file != &target)
            .context("Verified payload lost after a conflicting publication")?;
        assert_eq!(fs::read(&staged)?, b"abc");
        assert!(format!("{err:#}").contains(&staged.display().to_string()));
        Ok(())
    }

    #[test]
    fn missing_default_is_actionable_before_network_and_volume_check_is_local() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let missing = temp.path().join("no-drive");
        let err = require_model_root(&missing).unwrap_err().to_string();
        assert!(err.contains("Choose an existing local installation folder"));
        assert!(!missing.exists());
        storage::preflight(temp.path())?;
        Ok(())
    }

    #[test]
    fn rejects_traversal_unsafe_redirects_and_foreign_hosts() {
        for invalid in ["../model", "./relative", "folder", ""] {
            assert!(safe_folder(Path::new(invalid)).is_err());
        }
        for url in [
            "http://huggingface.co",
            "https://example.org",
            "https://not-hf.co",
            "https://hf.co.other.test",
        ] {
            assert!(!trusted(&url.parse().unwrap()));
        }
        assert!(trusted(
            &"https://cas-bridge.xethub.hf.co/".parse().unwrap()
        ));
    }

    #[test]
    fn bad_pack_is_rejected_locally_without_overwrite_or_retry() -> Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path();
        let path = folder.join(MODEL_NAME);
        fs::write(&path, b"invalid")?;
        let existing = folder.display().to_string();
        let err = install(Some(existing), folder, |_| panic!("unexpected transfer")).unwrap_err();
        assert!(err.to_string().contains("official Qwen4"));
        assert_eq!(fs::read(&path)?, b"invalid");
        let invalid = folder.join("..").join("other").display().to_string();
        assert!(install(Some(invalid), folder, |_| panic!("unexpected transfer")).is_err());
        assert_eq!(default_model_path(folder).file_name().unwrap(), MODEL_NAME);
        Ok(())
    }

    #[test]
    fn bound_engine_rejects_invalid_explicit_weights_before_run() -> Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join(MODEL_NAME);
        fs::write(&file, b"bad")?;
        let error = verified_runtime(&file.to_string_lossy(), root.path()).unwrap_err();
        if cfg!(debug_assertions)
            && Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../runtime")
                .join(RUNTIME)
                .is_dir()
        {
            assert!(error.to_string().contains("official Qwen4"), "{error:?}");
        }
        Ok(())
    }

    #[test]
    fn staged_runtime_checks_all_hashes_without_launching() -> Result<()> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../runtime")
            .join(RUNTIME);
        if folder.exists() {
            verify_engine(&folder)?;
        }
        let temp = tempfile::tempdir()?;
        fs::write(temp.path().join(MANIFEST), "invalid")?;
        assert!(verify_engine(temp.path()).is_err());
        Ok(())
    }
}
