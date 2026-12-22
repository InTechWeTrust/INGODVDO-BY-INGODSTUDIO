// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

#[cfg(windows)]
pub fn usage() -> (Option<f32>, Option<(u64, u64)>) {
    use std::sync::Mutex;
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::GetSystemTimes,
        },
    };

    static LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let mut memory = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // Both APIs write into initialized structures on this stack.
    let ram = (unsafe { GlobalMemoryStatusEx(&mut memory) } != 0).then(|| {
        (
            memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys) / 1_048_576,
            memory.ullTotalPhys / 1_048_576,
        )
    });
    let cpu = (unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0)
        .then(|| {
            let ticks =
                |v: FILETIME| u64::from(v.dwLowDateTime) | u64::from(v.dwHighDateTime) << 32;
            let now = (ticks(idle), ticks(kernel) + ticks(user));
            let mut last = LAST.lock().ok()?;
            let previous = last.replace(now)?;
            let total = now.1.checked_sub(previous.1).filter(|&ticks| ticks > 0)?;
            let idle = now.0.saturating_sub(previous.0);
            Some(100.0 * total.saturating_sub(idle) as f32 / total as f32)
        })
        .flatten();
    let ram = match (ram, ingod_tela::test_pc()) {
        (Some((used, total)), Some((_, gib))) => {
            let total = total.min(u64::from(gib) * 1024);
            Some((used.min(total), total))
        }
        (ram, _) => ram,
    };
    (cpu, ram)
}

#[cfg(not(windows))]
pub fn usage() -> (Option<f32>, Option<(u64, u64)>) {
    (None, None)
}
