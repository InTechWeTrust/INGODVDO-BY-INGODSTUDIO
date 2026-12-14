// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Pinned downloads for the models outside Tela's folders, so the install checklist can fetch
//! them too: speech (ASR, VoxCPM2), Drama-3 Thai and its runtime (with NVIDIA's CUDA 12 DLLs), the
//! Qwen4 brain and MoveNet. Every file has a fixed revision or version, size and SHA-256; nothing
//! else is fetched.

use crate::{desktop::Desktop, model_fetch};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{ModelKind, Settings};
use std::{fs, io, path::PathBuf};

pub(crate) struct Pinned {
    pub name: &'static str,
    pub bytes: u64,
    pub sha: &'static str,
}

const WHISPER_REPO: &str = "Systran/faster-whisper-large-v3";
const WHISPER_REV: &str = "edaa852ec7e145841d8ffdb056a99866b5f0a478";
const WHISPER: [Pinned; 5] = [
    Pinned { name: "config.json", bytes: 2394, sha: "a9306624f5ec14270a014b647e5c316b6e03a662c369758d1b90697a7b0655b9" },
    Pinned { name: "preprocessor_config.json", bytes: 340, sha: "7ccc62c6f2765af1f3b46c00c9b5894426835a05021c8b9c01eecb6dfb542711" },
    Pinned { name: "tokenizer.json", bytes: 2_480_617, sha: "6d8cbd7cd0d8d5815e478dac67b85a26bbe77c1f5e0c6d76d1ce2abc0e5f21ca" },
    Pinned { name: "vocabulary.json", bytes: 1_068_114, sha: "c69260f2ab26d659b7c398f9a2b2b48ed0df16c3b47d7326782fd9cba71690c1" },
    Pinned { name: "model.bin", bytes: 3_087_284_237, sha: "69f74147e3334731bc3a76048724833325d2ec74642fb52620eda87352e3d4f1" },
];

const VOXCPM_REPO: &str = "openbmb/VoxCPM2";
const VOXCPM_REV: &str = "7936080b41163874f38610f46f438e2c0757f9fd";
const VOXCPM: [Pinned; 6] = [
    Pinned { name: "config.json", bytes: 4336, sha: "405f0dcd92f7feba6011ed4eac5c8d4f74cba9712f07fd5cfa3063bbdd95402c" },
    Pinned { name: "special_tokens_map.json", bytes: 1632, sha: "068594063e37662c02b21acf42ebb334ef6a74fb810e68a2368f88f08351de76" },
    Pinned { name: "tokenizer.json", bytes: 3_676_772, sha: "f8984687e4a92a3503d521396d454b7d68e9fdaab2a0288eb3536c7c1aa4bc20" },
    Pinned { name: "tokenizer_config.json", bytes: 5059, sha: "e78a3ebb48a0b9437efd1823b6b726c823da89e49dd8bcc90c02419d9baa772b" },
    Pinned { name: "audiovae.pth", bytes: 376_951_122, sha: "94b5d51e107e0507d4acc976cfdadb64edd6fd06d1f751dadbf2fd1594274bf1" },
    Pinned { name: "model.safetensors", bytes: 4_580_080_592, sha: "f7f964cfa9da23653baec6e6f7750719977ad944ed9f95fe52fe3a620506891d" },
];

const DRAMA_REPO: &str = "SanookAi/drama-3-thai";
const DRAMA_REV: &str = "52952cfa63894e1fa84208f5645982bd60fab72d";
pub(crate) const DRAMA_ANYGPU: Pinned =
    Pinned { name: "drama3-thai-anygpu-4gb.gguf", bytes: 3_277_342_656, sha: "39e1737ff88b94686d64cedb5acf3002c355a381f0c51b373c3fbd0ec9bede43" };
pub(crate) const DRAMA_MAX: Pinned =
    Pinned { name: "drama3-thai-max-12gb.gguf", bytes: 12_741_560_096, sha: "edd6bf39c4b7e1b29d21dcf5ae6c7565a1a0c0db773a701743b4352db3e4985f" };
pub(crate) const DRAMA_RUNTIME: Pinned = Pinned {
    name: "runtime/audio-v0.9.7-v4-anygpu-win-x64-sm61-sm89ptx.zip",
    bytes: 81_524_776,
    sha: "13223e24cb40d146e207f4a1691d06fcd6d5c0bc8a86b3a6f24782fc4f3a78d4",
};

/// What an install id fetches, for the checklist's sizes.
/// One of NVIDIA's CUDA 12 runtime wheels and the DLLs Drama-3's runtime loads from it. The runtime
/// zip leaves these out; with them beside the server no CUDA install is needed. Version 12.9, the
/// one the runtime was built with.
struct Wheel {
    url: &'static str,
    bytes: u64,
    sha: &'static str,
    dlls: &'static [&'static str],
}

const CUDA12: [Wheel; 3] = [
    Wheel {
        url: "https://files.pythonhosted.org/packages/59/df/e7c3a360be4f7b93cee39271b792669baeb3846c58a4df6dfcf187a7ffab/nvidia_cuda_runtime_cu12-12.9.79-py3-none-win_amd64.whl",
        bytes: 3591604,
        sha: "8e018af8fa02363876860388bd10ccb89eb9ab8fb0aa749aaf58430a9f7c4891",
        dlls: &["nvidia/cuda_runtime/bin/cudart64_12.dll"],
    },
    Wheel {
        url: "https://files.pythonhosted.org/packages/45/a1/a17fade6567c57452cfc8f967a40d1035bb9301db52f27808167fbb2be2f/nvidia_cublas_cu12-12.9.1.4-py3-none-win_amd64.whl",
        bytes: 553153899,
        sha: "1e5fee10662e6e52bd71dec533fbbd4971bb70a5f24f3bc3793e5c2e9dc640bf",
        dlls: &["nvidia/cublas/bin/cublas64_12.dll", "nvidia/cublas/bin/cublasLt64_12.dll"],
    },
    Wheel {
        url: "https://files.pythonhosted.org/packages/20/ee/29955203338515b940bd4f60ffdbc073428f25ef9bfbce44c9a066aedc5c/nvidia_cufft_cu12-11.4.1.4-py3-none-win_amd64.whl",
        bytes: 200067309,
        sha: "8e5bfaac795e93f80611f807d42844e8e27e340e0cde270dcb6c65386d795b80",
        dlls: &["nvidia/cufft/bin/cufft64_11.dll"],
    },
];

fn dll_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Every CUDA 12 DLL the Drama-3 server needs is beside it (a stopped download leaves some out).
pub(crate) fn cuda_ready(runtime: &std::path::Path) -> bool {
    CUDA12.iter().flat_map(|wheel| wheel.dlls.iter()).all(|dll| runtime.join(dll_name(dll)).is_file())
}

/// Put the CUDA 12 DLLs beside the Drama-3 server: each wheel is downloaded, checked, and only its
/// named DLLs are taken out of it.
fn fetch_cuda(runtime: &std::path::Path, done: u64, total: u64, progress: &mut impl FnMut(u64, u64)) -> Result<()> {
    let mut done = done;
    for wheel in &CUDA12 {
        if wheel.dlls.iter().all(|dll| runtime.join(dll_name(dll)).is_file()) {
            done += wheel.bytes;
            progress(done, total);
            continue;
        }
        ensure!(fs2::available_space(runtime)? > wheel.bytes * 3, "พื้นที่โฟลเดอร์โมเดลไม่พอ");
        let file = runtime.join("cuda.whl.download");
        if file.exists() {
            fs::remove_file(&file)?;
        }
        model_fetch::download(&file, wheel.url, wheel.bytes, wheel.sha, |got| progress(done + got, total))?;
        let result = (|| -> Result<()> {
            let mut archive = zip::ZipArchive::new(fs::File::open(&file)?)?;
            for dll in wheel.dlls {
                let part = runtime.join(format!("{}.part", dll_name(dll)));
                io::copy(&mut archive.by_name(dll).with_context(|| format!("The CUDA wheel has no {dll}"))?, &mut fs::File::create(&part)?)?;
                fs::rename(&part, runtime.join(dll_name(dll)))?;
            }
            Ok(())
        })();
        let _ = fs::remove_file(&file);
        result?;
        done += wheel.bytes;
        progress(done, total);
    }
    Ok(())
}

pub(crate) fn bytes(id: &str) -> Option<u64> {
    Some(match id {
        "asr" => WHISPER.iter().map(|f| f.bytes).sum(),
        "tts" => VOXCPM.iter().map(|f| f.bytes).sum(),
        "drama3-anygpu" => DRAMA_ANYGPU.bytes,
        "drama3-max" => DRAMA_MAX.bytes,
        "drama3-runtime" => DRAMA_RUNTIME.bytes + CUDA12.iter().map(|wheel| wheel.bytes).sum::<u64>(),
        "brain" => crate::basalt_install::MODEL_BYTES,
        "movenet" => ingod_media::MOVE_BYTES,
        _ => return None,
    })
}

fn url(repo: &str, revision: &str, name: &str) -> String {
    format!("https://huggingface.co/{repo}/resolve/{revision}/{name}")
}

/// Download the files of a folder model that are missing, each checked against its SHA-256.
fn fetch_all(dir: &PathBuf, repo: &str, revision: &str, files: &[Pinned], progress: &mut impl FnMut(u64, u64)) -> Result<()> {
    fs::create_dir_all(dir)?;
    model_fetch::safe_folder(dir)?;
    let total: u64 = files.iter().map(|f| f.bytes).sum();
    let mut done = 0;
    for file in files {
        let target = dir.join(file.name);
        if !target.try_exists()? {
            ensure!(fs2::available_space(dir)? > file.bytes + 256 * 1024 * 1024, "พื้นที่โฟลเดอร์โมเดลไม่พอ");
            model_fetch::download(&target, &url(repo, revision, file.name), file.bytes, file.sha, |got| progress(done + got, total))?;
        }
        done += file.bytes;
        progress(done, total);
    }
    Ok(())
}

/// Unzip the Drama-3 runtime into Models\TTS\drama-3-thai\runtime, refusing any path that leaves it.
fn unzip_runtime(zip: &PathBuf, into: &PathBuf) -> Result<()> {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip)?)?;
    let staging = into.with_extension("incomplete");
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let relative = entry.enclosed_name().context("The runtime archive holds an unsafe path")?;
        let path = staging.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        fs::create_dir_all(path.parent().context("Archive entry without a folder")?)?;
        io::copy(&mut entry, &mut fs::File::create(&path)?)?;
    }
    ensure!(staging.join(crate::speech::drama::SERVER).is_file(), "The runtime archive has no audiocpp_server.exe");
    if into.exists() {
        fs::remove_dir_all(into)?;
    }
    fs::rename(&staging, into)?;
    Ok(())
}

/// Install one checklist item by id.
pub(crate) fn install(desktop: &Desktop, id: &str, mut progress: impl FnMut(u64, u64)) -> Result<()> {
    let settings: Settings = desktop.settings()?;
    let drama = crate::speech::drama::folder(&settings);
    match id {
        "asr" => fetch_all(&settings.model_dir(ModelKind::Asr).join("faster-whisper-large-v3"), WHISPER_REPO, WHISPER_REV, &WHISPER, &mut progress),
        "tts" => fetch_all(&settings.model_dir(ModelKind::Tts).join("VoxCPM2"), VOXCPM_REPO, VOXCPM_REV, &VOXCPM, &mut progress),
        "drama3-anygpu" => fetch_all(&drama, DRAMA_REPO, DRAMA_REV, &[DRAMA_ANYGPU], &mut progress),
        "drama3-max" => fetch_all(&drama, DRAMA_REPO, DRAMA_REV, &[DRAMA_MAX], &mut progress),
        "drama3-runtime" => {
            fs::create_dir_all(&drama)?;
            let zip = drama.join("runtime.zip.download");
            if zip.exists() {
                fs::remove_file(&zip)?;
            }
            let total = bytes(id).unwrap_or(DRAMA_RUNTIME.bytes);
            let runtime = drama.join("runtime");
            if !runtime.join(crate::speech::drama::SERVER).is_file() {
                let url = url(DRAMA_REPO, DRAMA_REV, DRAMA_RUNTIME.name);
                model_fetch::download(&zip, &url, DRAMA_RUNTIME.bytes, DRAMA_RUNTIME.sha, |got| progress(got, total))?;
                let result = unzip_runtime(&zip, &runtime);
                let _ = fs::remove_file(&zip);
                result?;
            }
            fetch_cuda(&runtime, DRAMA_RUNTIME.bytes, total, &mut progress)
        }
        "brain" => {
            let llm = settings.model_dir(ModelKind::Llm);
            crate::basalt_install::install(None, &llm, |got| progress(got, crate::basalt_install::MODEL_BYTES)).map(|_| ())
        }
        "movenet" => crate::control_maps::install_pose(&settings),
        other => bail!("No pinned download for {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cuda_wheels_are_pinned_and_hold_the_four_runtime_dlls() {
        let names: Vec<&str> = CUDA12.iter().flat_map(|wheel| wheel.dlls.iter().map(|dll| dll_name(dll))).collect();
        assert_eq!(names, ["cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll", "cufft64_11.dll"]);
        for wheel in &CUDA12 {
            assert!(model_fetch::trusted(&reqwest::Url::parse(wheel.url).unwrap()));
            assert_eq!(wheel.sha.len(), 64);
        }
    }

    #[test]
    fn every_id_has_a_size_and_unknown_ids_have_none() {
        for id in ["asr", "tts", "drama3-anygpu", "drama3-max", "drama3-runtime", "brain", "movenet"] {
            assert!(super::bytes(id).is_some_and(|bytes| bytes > 0), "{id}");
        }
        assert!(super::bytes("drama3-pro").is_none());
    }
}
