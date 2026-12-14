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

#[cfg(windows)]
pub(crate) fn preflight(dir: &Path) -> Result<()> {
    use std::{io, ptr::null_mut};
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    let dir = wide(dir)?;
    let mut volume = vec![0u16; 32768];
    let mut fs = [0u16; 261];
    // SAFETY: the path is NUL-terminated and lengths are UTF-16 code units.
    let ok = unsafe {
        GetVolumePathNameW(dir.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) != 0
            && GetVolumeInformationW(
                volume.as_ptr(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                fs.as_mut_ptr(),
                fs.len() as u32,
            ) != 0
    };
    if !ok {
        return Err(io::Error::last_os_error().into());
    }
    let end = fs.iter().position(|&c| c == 0).unwrap_or(fs.len());
    let kind = String::from_utf16(&fs[..end])?;
    ensure!(
        !kind.to_ascii_uppercase().starts_with("FAT"),
        "A 34.38 GB Qwen pack needs a volume supporting large files, such as NTFS or exFAT"
    );
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn preflight(_dir: &Path) -> Result<()> {
    Ok(())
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
