// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Pinned downloads for the models outside Tela's folders, so the install checklist can fetch
//! them too: speech (ASR, VoxCPM2), Drama-3 Thai and its runtime (with NVIDIA's CUDA 12 DLLs), the
//! Qwen4 brain and MoveNet. Every file has a fixed revision or version, size and SHA-256; nothing
//! else is fetched.

use crate::{desktop::Desktop, model_fetch};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{ModelKind, Settings, SoundModel};
use std::{fs, io, path::PathBuf};

pub(crate) struct Pinned {
    pub name: &'static str,
    pub bytes: u64,
    pub sha: &'static str,
}

// Whisper large-v3 (OpenAI, Apache-2.0) as int8 ONNX (onnx-community): every language but Thai.
const WHISPER_REPO: &str = "onnx-community/whisper-large-v3-ONNX";
const WHISPER_REV: &str = "3b6257ad5e67aa523c7c07f4fea04d445eecc4a6";
const WHISPER: [Pinned; 6] = [
    Pinned { name: "README.md", bytes: 332, sha: "4a232f290696978af41c66c494fb6f89226729f6b3973b130672f037ede3766b" },
    Pinned { name: "config.json", bytes: 1_288, sha: "a306bdf86d5f79595082755649214d8ba2b4e2cb2a7c124c6325c3acb7abf303" },
    Pinned { name: "added_tokens.json", bytes: 34_648, sha: "3c51f66c4c21f9e126970078f11ae77a78c74aee8df606ee9daba86e467108e0" },
    Pinned { name: "vocab.json", bytes: 1_036_558, sha: "e2aa043ef015641d363d8288e7c241c85e36a5c761fb303598e0710233344387" },
    Pinned { name: "onnx/encoder_model_int8.onnx", bytes: 644_795_252, sha: "541dac929a5fdb737be947a61557e7c4bfd7ee3802e6fa9fb533f3480e98dd1b" },
    Pinned { name: "onnx/decoder_model_merged_int8.onnx", bytes: 1_177_130_831, sha: "f0d0fd460448a18ef7835d2ba53fe40aeca244d18715e46fae68f149fb22e2d6" },
];

// OpenThai2.1 ASR Edge (iApp Technology, OpenThai Community License 1.1): Thai speech. Only the
// ONNX files the app's runner reads, with the licence, notice and model card that come with them.
const OPENTHAI_REPO: &str = "iapp/OpenThai2.1-ASR-Edge-20261205";
const OPENTHAI_REV: &str = "3791e157165e9f72d1c7010858de5228203be860";
const OPENTHAI: [Pinned; 8] = [
    Pinned { name: "LICENSE", bytes: 13_428, sha: "15addcf5cd86cc603d919446b9d67e0b64a460657b45cd017fd6faf61e72604a" },
    Pinned { name: "NOTICE", bytes: 1_430, sha: "fc2b7ab046a265ecdbaa20a35fa2aff358b5bba38f4c799c955745d3758c0ec4" },
    Pinned { name: "README.md", bytes: 18_691, sha: "3529e31e7aa0c37ba1a0656bd1a41bc9f04f2d2875c824f716a85627e6847483" },
    Pinned { name: "onnx/meta.json", bytes: 441, sha: "22a041ce7206149c640053c78f77f450bf4eea01fe0b26c244e3e8d884fa143c" },
    Pinned { name: "onnx/tokenizer.model", bytes: 41_929, sha: "c822212df292d1f21ed12733a45e5c6dc646e9cb566026f88f47ec7827b6f3a6" },
    Pinned { name: "onnx/frontend.npz", bytes: 84_342, sha: "905b756e42cb3209653588a3f2a35e0f54e7382dfc37c81154526c905742020a" },
    Pinned { name: "onnx/decoder_joint.onnx", bytes: 25_941_828, sha: "e6639872668e2707c9af28f59abca759940e5b5d308972df3fa077d25456c9e2" },
    Pinned { name: "onnx/encoder.onnx", bytes: 115_283_854, sha: "8a0ea0e3d1b840b69cbc2feeabbf00e11a7c15ca9acc5928b88788cdaa7917e1" },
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
        "asr-thai" => OPENTHAI.iter().map(|f| f.bytes).sum(),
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
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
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
        "asr" => fetch_all(&settings.model_dir(ModelKind::Asr).join(SoundModel::Asr.name()), WHISPER_REPO, WHISPER_REV, &WHISPER, &mut progress),
        "asr-thai" => {
            ensure!(settings.speech.openthai_terms, "ยอมรับเงื่อนไข OpenThai Community License 1.1 ในตั้งค่าก่อนดาวน์โหลด");
            let dir = settings.model_dir(ModelKind::Asr).join(SoundModel::ThaiAsr.name());
            fetch_all(&dir, OPENTHAI_REPO, OPENTHAI_REV, &OPENTHAI, &mut progress)
        }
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
    #[ignore = "downloads OpenThai2.1 ASR Edge (141 MB) from Hugging Face"]
    fn openthai_downloads_into_its_folder_and_is_ready() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("OpenThai2.1-ASR-Edge-20261205");
        super::fetch_all(&model, super::OPENTHAI_REPO, super::OPENTHAI_REV, &super::OPENTHAI, &mut |_, _| {}).unwrap();
        assert!(model.join("LICENSE").is_file() && model.join("NOTICE").is_file());
        assert!(ingod_asr::openthai::ready(&model));
    }

    #[test]
    fn every_id_has_a_size_and_unknown_ids_have_none() {
        for id in ["asr", "asr-thai", "tts", "drama3-anygpu", "drama3-max", "drama3-runtime", "brain", "movenet"] {
            assert!(super::bytes(id).is_some_and(|bytes| bytes > 0), "{id}");
        }
        assert!(super::bytes("drama3-pro").is_none());
    }
}
