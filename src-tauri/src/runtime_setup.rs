// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! `ingodvdo.exe --setup-runtime`: run by the installer after it copies the program, so the
//! installer stays small. It downloads the runtimes from their publishers, each file pinned by size
//! and SHA-256, into the program folder. Every step is skipped when
//! already in place; the app can run it again (Settings) when a step failed. Lines go to the
//! installer's details box.
//!
//! - Tela 0.5.26 (Sfumato AI, BSL 1.1), cu134 when the driver runs CUDA 13.4, else cu128 →
//!   `runtime\Tela-0.5.26`; an older `runtime\Tela-*` goes to the Recycle Bin once it is ready
//! - Basalt 0.7.3 runtime (MIT, GODO's local brain) from this project's release →
//!   `runtime\basalt-v0.7.3`
//! - Bandit v2 multi ONNX (CC BY-SA 4.0) from this project's release → `bundled`
//!
//! No Python: the speech runtime that older versions built here is gone (VoxCPM2 runs on audio.cpp,
//! installed with its model from the model checklist).

use crate::model_fetch;
use anyhow::{Context, Result, ensure};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

struct Pinned {
    url: &'static str,
    bytes: u64,
    sha: &'static str,
}

const TELA_CU134: Pinned = Pinned {
    url: "https://github.com/sfumato-ai/tela/releases/download/v0.5.26/tela-windows-x86_64-cu134.zip",
    bytes: 485_257_715,
    sha: "2c7bd3c4231fe8b67dcc29606f2ab6118b900084d6b5ede31d9263126f03fd8e",
};
const TELA_CU128: Pinned = Pinned {
    url: "https://github.com/sfumato-ai/tela/releases/download/v0.5.26/tela-windows-x86_64-cu128.zip",
    bytes: 610_860_259,
    sha: "f951161e9a1dea9ba27caf9b4a82908fda457a89844a6ff51af9736aeae5a25b",
};
/// GODO's local brain engine: Basalt 0.7.3 (MIT) with its embedded Python and wheels, as
/// tools/prepare_basalt.py assembles it; every file is checked again against
/// tools/basalt-runtime.sha256 before it runs.
const BASALT: Pinned = Pinned {
    url: "https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/download/runtime-v1/basalt-runtime-v0.7.3.zip",
    bytes: 110_853_263,
    sha: "f991d7c47874ba01f21233e5feace7eca493b5d606c642d6915009d488ad29e6",
};
const BANDIT: Pinned = Pinned {
    url: "https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/download/runtime-v1/bandit-v2-multi.onnx",
    bytes: 149_188_142,
    sha: "319b6293f007e27b43026953ef80d88bb000cf52bbc5ffc382683c97445171e4",
};

fn say(line: impl AsRef<str>) {
    let mut out = io::stdout();
    let _ = writeln!(out, "{}", line.as_ref());
    let _ = out.flush();
}

fn fetch(target: &Path, pinned: &Pinned, label: &str) -> Result<()> {
    let mut shown = 0;
    model_fetch::download(target, pinned.url, pinned.bytes, pinned.sha, |got| {
        let step = got * 10 / pinned.bytes.max(1);
        if step > shown {
            shown = step;
            say(format!("  {label}: {}%", step * 10));
        }
    })
}

/// Unzip into `into` through a staging folder, refusing any path that leaves it.
fn unzip(zip: &Path, into: &Path, keep: impl Fn(&Path) -> bool) -> Result<()> {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip)?)?;
    let staging = into.with_extension("incomplete");
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let relative = entry.enclosed_name().context("The archive holds an unsafe path")?;
        if !keep(&relative) {
            continue;
        }
        let path = staging.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        fs::create_dir_all(path.parent().context("Archive entry without a folder")?)?;
        io::copy(&mut entry, &mut fs::File::create(&path)?)?;
    }
    if into.exists() {
        fs::remove_dir_all(into)?;
    }
    fs::rename(&staging, into)?;
    Ok(())
}

fn archive(dir: &Path, pinned: &Pinned, label: &str, keep: impl Fn(&Path) -> bool) -> Result<()> {
    let parent = dir.parent().context("Missing runtime folder")?;
    fs::create_dir_all(parent)?;
    let zip = parent.join(format!(
        "{}.zip.download",
        dir.file_name().and_then(|n| n.to_str()).unwrap_or("runtime")
    ));
    if zip.exists() {
        fs::remove_file(&zip)?;
    }
    say(format!("{label}: downloading {} MB", pinned.bytes / 1_000_000));
    let result = fetch(&zip, pinned, label).and_then(|()| unzip(&zip, dir, keep));
    let _ = fs::remove_file(&zip);
    result
}

/// CUDA 13.4 or newer per `nvidia-smi` (the cu134 build); anything else gets cu128.
fn cuda_134() -> bool {
    let mut cmd = std::process::Command::new("nvidia-smi");
    let Ok(out) = ingod_process::capture(&mut cmd, std::time::Duration::from_secs(20), 64 * 1024) else {
        return false;
    };
    cuda_version(&String::from_utf8_lossy(&out)).is_some_and(|version| version >= (13, 4))
}

/// "CUDA Version: 13.4" (older drivers) or "CUDA UMD Version: 13.5" (newer ones).
fn cuda_version(text: &str) -> Option<(u32, u32)> {
    let after = &text[text.find("CUDA")?..];
    let version = after[after.find("Version:")? + "Version:".len()..].split_whitespace().next()?;
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// The other `Tela-*` folders this setup made earlier in `runtime` (an update replaces them).
fn older_telas(runtime: &Path, current: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(runtime) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path != current
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("Tela-") && !name.ends_with(".incomplete"))
        })
        .collect()
}

fn program_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("Missing application folder")?
        .to_owned())
}

pub fn run() -> Result<()> {
    let program = program_dir()?;
    let runtime = program.join("runtime");
    let mut failed = Vec::new();
    let mut step = |name: &str, result: Result<()>| match result {
        Ok(()) => say(format!("{name}: ready")),
        Err(error) => {
            say(format!("{name}: FAILED {error:#}"));
            failed.push(name.to_owned());
        }
    };

    let tela = runtime.join(format!("Tela-{}", ingod_tela::VERSION));
    step(
        "Tela",
        if tela.join("bin").join("tela.exe").is_file() {
            Ok(())
        } else {
            let pinned = if cuda_134() { &TELA_CU134 } else { &TELA_CU128 };
            archive(&tela, pinned, "Tela", |_| true)
        },
    );
    if tela.join("bin").join("tela.exe").is_file() {
        for old in older_telas(&runtime, &tela) {
            match trash::delete(&old) {
                Ok(()) => say(format!("Tela: moved {} to the Recycle Bin", old.display())),
                Err(error) => say(format!("Tela: kept {} ({error})", old.display())),
            }
        }
    }

    let basalt = runtime.join("basalt-v0.7.3");
    step(
        "Basalt (GODO)",
        if basalt.join("INGOD-SHA256SUMS.txt").is_file() {
            Ok(())
        } else {
            archive(&basalt, &BASALT, "Basalt", |_| true)
        },
    );

    let bandit = program.join("bundled").join("bandit-v2-multi.onnx");
    step(
        "Bandit v2",
        if bandit.is_file() {
            Ok(())
        } else {
            (|| {
                fs::create_dir_all(bandit.parent().context("Missing bundled folder")?)?;
                say(format!("Bandit v2: downloading {} MB", BANDIT.bytes / 1_000_000));
                fetch(&bandit, &BANDIT, "Bandit v2")
            })()
        },
    );

    // Opening the workspace writes the guide the person's own agent reads; a render can wait for it.
    match crate::desktop::data_root().and_then(crate::desktop::Desktop::open) {
        Ok(desktop) => {
            desktop.write_agent_files();
            crate::skills::offer(&desktop);
        }
        Err(error) => say(format!("Agent guide: {error:#}")),
    }

    ensure!(
        failed.is_empty(),
        "Not ready: {}. Open INGODVDO and run the setup again from Settings.",
        failed.join(", ")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_driver_banners_give_the_cuda_version() {
        assert_eq!(cuda_version("| NVIDIA-SMI 621.24  KMD Version: 621.24  CUDA UMD Version: 13.5  |"), Some((13, 5)));
        assert_eq!(cuda_version("| NVIDIA-SMI 581.15  Driver Version: 581.15  CUDA Version: 13.0  |"), Some((13, 0)));
        assert_eq!(cuda_version("no gpu"), None);
    }

    #[test]
    fn an_update_parks_only_the_older_tela_folders() {
        let runtime = std::env::temp_dir().join(format!("ingod-runtime-{}", std::process::id()));
        let current = runtime.join(format!("Tela-{}", ingod_tela::VERSION));
        for dir in ["Tela-0.5.20", "Tela-0.5.19", "basalt-v0.7.3", "Tela-0.5.24.incomplete"] {
            fs::create_dir_all(runtime.join(dir)).unwrap();
        }
        fs::create_dir_all(&current).unwrap();
        fs::write(runtime.join("Tela-notes.txt"), b"a file").unwrap();
        let mut old: Vec<_> = older_telas(&runtime, &current)
            .into_iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        old.sort();
        fs::remove_dir_all(&runtime).unwrap();
        assert_eq!(old, ["Tela-0.5.19", "Tela-0.5.20"]);
    }

    #[test]
    fn every_runtime_is_pinned_to_a_trusted_host() {
        for pinned in [&TELA_CU134, &TELA_CU128, &BASALT, &BANDIT] {
            assert!(model_fetch::trusted(&reqwest::Url::parse(pinned.url).unwrap()), "{}", pinned.url);
            assert_eq!(pinned.sha.len(), 64);
            assert!(pinned.bytes > 0);
        }
    }
}
