// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

mod runtime;
use crate::model_fetch::{redirected, safe_folder};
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

pub(crate) const MODEL_NAME: &str = "Qwen4-35B-A3B-NVFP4.basalt";
pub const MODEL_BYTES: u64 = 34_384_266_513;
const CURRENT: &str = "fde27ca96fb02865c677d689a453ae23e826ddfb";
pub(crate) const SHA: &str = "09bc931b1a7b8e2544fcc2b9d8c567f72e778fd4b4cbad0d7c21f7a74e3d07c0";
// Existing installations from the publisher's 8d5b27684bcfd9c4950f443ac727a8802716aa4d.
const PRIOR_SHA: &str = "82d6bdee6ec49ecf56ba38c55265d698d0954070ca8089c368820c14bfdd9371";
const PACK: &str = "Qwen4-35B-A3B-NVFP4-Basalt";
/// The pack's page: the person downloads it there and drops it in the Models folder.
pub(crate) const PAGE: &str = "https://huggingface.co/jesdga/Qwen4-35B-A3B-Basalt";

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
        let err = verify_model(&path).unwrap_err();
        assert!(err.to_string().contains("official Qwen4"));
        assert_eq!(fs::read(&path)?, b"invalid");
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
