// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! What a fresh install sets up by itself on first start, so nobody installs Python by hand:
//!
//! - the installer's model choice (`first-run.json` beside the program: `none`, `standard` or
//!   `all`), read once by the Models page, which then downloads that set;
//! - the speech runtime: a private Python 3.12 and the pinned packages of `speech/requirements.txt`
//!   (every file checked by its SHA-256), built with the `uv` that ships beside the program into
//!   `runtime\python` and `runtime\speech-python` of the program folder.

use crate::{
    commands::{Reply, blocking},
    desktop::Desktop,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use tauri::State;

const CHOICE_FILE: &str = "first-run.json";
const PYTHON: &str = "3.12.14";
const REQUIREMENTS: &str = include_str!("speech/requirements.txt");
const TORCH_INDEX: &str = "https://download.pytorch.org/whl/cpu";

fn program_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("Missing application folder")?
        .to_owned())
}

/// The installer's model choice, if this is the first start after it. `take` removes it, so the
/// downloads start once.
#[tauri::command]
pub fn first_run(take: bool) -> Reply<Option<String>> {
    crate::commands::reply((|| -> Result<Option<String>> {
        let file = program_dir()?.join(CHOICE_FILE);
        let Ok(text) = fs::read_to_string(&file) else { return Ok(None) };
        if take {
            let _ = fs::remove_file(&file);
        }
        let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        Ok(value["models"]
            .as_str()
            .filter(|choice| ["none", "standard", "all"].contains(choice))
            .map(str::to_owned))
    })())
}

#[derive(Serialize)]
pub struct SpeechRuntime {
    /// The settings point at a Python that exists.
    pub ready: bool,
    /// This program can build one (its `uv` is beside it).
    pub can_install: bool,
    pub python: String,
}

/// The installer's download step again (uv, Tela, Bandit v2, speech Python), for a step that
/// failed during installation.
#[tauri::command]
pub async fn setup_runtimes() -> Reply<()> {
    blocking(crate::runtime_setup::run).await
}

fn uv() -> Option<PathBuf> {
    let uv = program_dir().ok()?.join("runtime").join("uv").join("uv.exe");
    uv.is_file().then_some(uv)
}

fn venv(desktop: &Desktop) -> PathBuf {
    desktop.workspace().join("runtime").join("speech-python")
}

#[tauri::command]
pub fn speech_runtime(desktop: State<Desktop>) -> Reply<SpeechRuntime> {
    crate::commands::reply((|| -> Result<SpeechRuntime> {
        let settings = desktop.settings()?;
        let python = settings.speech.python.trim().to_owned();
        Ok(SpeechRuntime {
            ready: !python.is_empty() && Path::new(&python).is_file(),
            can_install: uv().is_some(),
            python,
        })
    })())
}

/// Build the speech runtime and point Settings at it. Takes a few minutes (about 1 GB from PyPI
/// and the PyTorch CPU index); the log is `temp\speech-runtime.log`.
#[tauri::command]
pub async fn setup_speech_runtime(desktop: State<'_, Desktop>) -> Reply<String> {
    let desktop = desktop.inner().clone();
    blocking(move || build(&desktop)).await
}

pub(crate) fn build(desktop: &Desktop) -> Result<String> {
    let uv = uv().context("This copy of INGODVDO has no runtime\\uv\\uv.exe; reinstall it")?;
    let runtime = desktop.workspace().join("runtime");
    fs::create_dir_all(&runtime)?;
    let temp = desktop.workspace().join("temp");
    fs::create_dir_all(&temp)?;
    let cache = temp.join("uv-cache");
    let requirements = temp.join("speech-requirements.txt");
    fs::write(&requirements, REQUIREMENTS)?;
    let log = temp.join("speech-runtime.log");
    let _ = fs::remove_file(&log);
    let venv = venv(desktop);
    let python = venv.join("Scripts").join("python.exe");
    let step = |args: &[&str]| -> Result<()> {
        let out = fs::OpenOptions::new().create(true).append(true).open(&log)?;
        let mut cmd = Command::new(&uv);
        cmd.args(args)
            .env("UV_PYTHON_INSTALL_DIR", runtime.join("python"))
            .env("UV_CACHE_DIR", &cache)
            .env("UV_NO_CONFIG", "1")
            .stdout(out.try_clone()?)
            .stderr(out);
        let status = ingod_process::run(&mut cmd, Duration::from_secs(3 * 60 * 60), || Ok(false))?;
        ensure!(status.success(), "uv {} failed; see {}", args.first().unwrap_or(&""), log.display());
        Ok(())
    };
    step(&["python", "install", PYTHON, "--no-bin"])?;
    if !python.is_file() {
        step(&[
            "venv",
            &venv.to_string_lossy(),
            "--python",
            PYTHON,
            "--python-preference",
            "only-managed",
        ])?;
    }
    step(&[
        "pip",
        "install",
        "--python",
        &python.to_string_lossy(),
        "--require-hashes",
        "-r",
        &requirements.to_string_lossy(),
        "--extra-index-url",
        TORCH_INDEX,
        "--index-strategy",
        "unsafe-best-match",
    ])?;
    let _ = fs::remove_dir_all(&cache);
    let _ = fs::remove_file(&requirements);
    // Only the speech Python changes; the other settings keep their stored (possibly empty) values.
    let path = python.to_string_lossy().into_owned();
    desktop.db(|store| {
        let mut settings = store.settings()?;
        if settings.speech.python.trim().is_empty() || !Path::new(settings.speech.python.trim()).is_file() {
            settings.speech.python = path.clone();
            store.save_settings(&settings)?;
        }
        Ok(())
    })?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_pinned_package_carries_a_hash() {
        let mut packages = 0;
        for line in super::REQUIREMENTS.lines() {
            if !line.starts_with(' ') && !line.starts_with('#') && !line.trim().is_empty() {
                packages += 1;
                assert!(line.contains("=="), "{line} is not pinned");
            }
        }
        assert!(packages > 100);
        assert!(super::REQUIREMENTS.matches("--hash=sha256:").count() >= packages);
    }
}
