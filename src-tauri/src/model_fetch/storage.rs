// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::{Result, ensure};
use std::path::Path;

#[cfg(windows)]
fn wide(path: &Path) -> Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let mut utf16: Vec<u16> = path.as_os_str().encode_wide().collect();
    ensure!(!utf16.contains(&0), "Invalid path");
    utf16.push(0);
    Ok(utf16)
}

/// Both names are in the selected directory. Never replace a racing writer's file.
pub(super) fn publish(staging: &Path, target: &Path) -> Result<()> {
    ensure!(
        staging.parent() == target.parent(),
        "Cannot publish across folders"
    );
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::MoveFileW;
        let (from, to) = (wide(staging)?, wide(target)?);
        // SAFETY: both NUL-terminated UTF-16 buffers live through the call.
        if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::hard_link(staging, target)?;
        std::fs::remove_file(staging)?;
    }
    Ok(())
}
