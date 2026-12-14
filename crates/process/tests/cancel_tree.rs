// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
#![cfg(windows)]

use std::{
    env, fs,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

#[test]
fn cancelled_run_waits_for_child_and_grandchild() {
    let work = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.work/tests")
        .join(format!(
            "cancel-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
    fs::create_dir_all(&work).unwrap();
    let ids = work.join("pids");
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", "owned_process_fixture"])
        .env("INGOD_TEST_PARENT", &ids)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let start = Instant::now();
    let mut processes = Vec::new();
    let result = ingod_process::run(&mut command, Duration::from_secs(10), || {
        if !ids.is_file() {
            return Ok(false);
        }
        for pid in fs::read_to_string(&ids)?.split_whitespace() {
            let pid = pid.parse()?;
            let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            assert!(!handle.is_null(), "Cannot open fixture PID {pid}");
            processes.push((pid, unsafe { OwnedHandle::from_raw_handle(handle) }));
        }
        Ok(true)
    });
    assert_eq!(result.unwrap_err().to_string(), "Cancelled");
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(processes.len(), 2);
    for (pid, handle) in processes {
        let state = unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) };
        assert_eq!(state, WAIT_OBJECT_0, "PID {pid} remains active");
    }
}

#[test]
fn owned_process_fixture() {
    if let Some(ids) = env::var_os("INGOD_TEST_PARENT") {
        let mut grandchild = Command::new(env::current_exe().unwrap())
            .args(["--exact", "owned_process_fixture"])
            .env_remove("INGOD_TEST_PARENT")
            .env("INGOD_TEST_GRANDCHILD", "1")
            .spawn()
            .unwrap();
        let ids = PathBuf::from(ids);
        let stage = ids.with_extension("tmp");
        fs::write(
            &stage,
            format!("{} {}", std::process::id(), grandchild.id()),
        )
        .unwrap();
        fs::rename(stage, ids).unwrap();
        grandchild.wait().unwrap();
    } else if env::var_os("INGOD_TEST_GRANDCHILD").is_some() {
        thread::sleep(Duration::from_secs(30));
    }
}
