// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! `ingodvdo.exe --setup-runtime`: run by the installer after it copies the program, so the
//! installer stays small. It downloads the runtimes from their publishers, each file pinned by size
//! and SHA-256, into the program folder, then builds the speech Python. Every step is skipped when
//! already in place; the app can run it again (Settings) when a step failed. Lines go to the
//! installer's details box.
//!
//! - uv 0.12.10 (Astral, MIT or Apache-2.0) → `runtime\uv`
//! - Tela 0.5.20 (Sfumato AI, BSL 1.1), cu134 when the driver runs CUDA 13.4, else cu128 →
//!   `runtime\Tela-0.5.20`
//! - Basalt 0.7.3 runtime (MIT, GODO's local brain) from this project's release →
//!   `runtime\basalt-v0.7.3`
//! - Bandit v2 multi ONNX (CC BY-SA 4.0) from this project's release → `bundled`
//! - the speech Python (`first_run::build`) → `runtime\python`, `runtime\speech-python` of the
//!   program folder's parent workspace

use crate::{desktop::Desktop, model_fetch};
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

const UV: Pinned = Pinned {
    url: "https://github.com/astral-sh/uv/releases/download/0.12.10/uv-x86_64-pc-windows-msvc.zip",
    bytes: 16_989_876,
    sha: "f65744f94072152b1f86ba2aace4d01f1124d9a8ecb235805039e3718c36cac2",
};
const TELA_CU134: Pinned = Pinned {
    url: "https://github.com/sfumato-ai/tela/releases/download/v0.5.20/tela-windows-x86_64-cu134.zip",
    bytes: 476_224_651,
    sha: "51f6dfc75a0fed0338b61370accd031f584ac8974571079fe7e7d9a59490e8fc",
};
const TELA_CU128: Pinned = Pinned {
    url: "https://github.com/sfumato-ai/tela/releases/download/v0.5.20/tela-windows-x86_64-cu128.zip",
    bytes: 600_650_037,
    sha: "5d75428e4c04ff92f2f535a30825bc18baa607284d01f0b460bff7813f8e86f9",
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

    let uv = runtime.join("uv");
    step(
        "uv",
        if uv.join("uv.exe").is_file() {
            Ok(())
        } else {
            archive(&uv, &UV, "uv", |_| true)
        },
    );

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

    say("Speech Python: setting up (about 1 GB, several minutes)");
    let speech = crate::desktop::data_root()
        .and_then(Desktop::open)
        .and_then(|desktop| crate::first_run::build(&desktop).map(|_| ()));
    step("Speech Python", speech);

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
    fn every_runtime_is_pinned_to_a_trusted_host() {
        for pinned in [&UV, &TELA_CU134, &TELA_CU128, &BASALT, &BANDIT] {
            assert!(model_fetch::trusted(&reqwest::Url::parse(pinned.url).unwrap()), "{}", pinned.url);
            assert_eq!(pinned.sha.len(), 64);
            assert!(pinned.bytes > 0);
        }
    }
}
