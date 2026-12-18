// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands::blocking,
    desktop::{Desktop, hold_models},
};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{ModelEntry, ModelInventory, ModelKind, ModelLicense, Settings, SoundModel};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Emitter, State};

/// Set by Stop: the download in progress ends at its next progress step.
static STOP_DOWNLOAD: AtomicBool = AtomicBool::new(false);

pub fn inventory(desktop: &Desktop, pending_root: Option<&str>) -> Result<ModelInventory> {
    let mut settings = desktop.settings()?;
    let models = ingod_tela::isolated_root(pending_root.unwrap_or(&settings.model_root))?;
    // The chosen Models folder always gets the same kind folders.
    crate::model_layout::ensure_layout(&models, settings.diffusion_elsewhere())?;
    // Files the person downloaded and dropped at the top of the saved Models folder go into place.
    let saved = !settings.model_root.trim().is_empty()
        && ingod_tela::isolated_root(&settings.model_root).is_ok_and(|saved| saved == models);
    let intake = if saved {
        crate::model_intake::intake(&settings, &models)?
    } else {
        crate::model_intake::Intake::default()
    };
    settings.model_root = models.to_string_lossy().into_owned();
    let root = ingod_tela::isolated_root(&settings.model_dir(ModelKind::Diffusion).to_string_lossy())?;
    let mut report = ingod_tela::inventory(&root, fs2::available_space(&root).ok())?;
    report.root = settings.model_root.clone();
    report.unsorted = crate::model_layout::unsorted(&models)?
        .into_iter()
        .filter(|(name, _)| !intake.claimed.contains(name))
        .map(|(name, kind)| format!("{name} → {}", kind.folder()))
        .collect();
    report.log.extend(intake.moved.iter().map(|line| format!("จัดเข้าที่: {line}")));
    report.placed = intake.moved;
    report.problems = intake.problems;
    asr_entries(&settings, &mut report);
    for pack in crate::speech::Pack::ALL {
        let (folder, name, repo, license) = pack.info();
        let state = crate::model_layout::status(&settings, pack.model());
        // The weights alone count as installed; the runtime has its own row below.
        let bytes = pack.weights(std::path::Path::new(&state.path));
        let server = Path::new(&state.path).join("runtime").join(crate::speech::voxcpm::SERVER);
        report.log.push(format!(
            "{folder}: {} · {:?} · {}",
            state.path,
            state.source,
            if bytes.is_some() {
                "พบไฟล์"
            } else {
                "ยังไม่ครบ"
            }
        ));
        let id = "tts";
        let _ = repo;
        report.entries.push(ModelEntry {
            folder: format!("extra:{id}"), file: state.path.clone(), name: format!("{name} · เสียงมาตรฐาน"),
            group: "TTS · สร้างและโคลนเสียง".into(),
            bytes, expected_bytes: crate::install_extras::bytes(id),
            source: Some(format!(
                "https://huggingface.co/{}/blob/{}/{}{}",
                crate::install_extras::VOXCPM_REPO, crate::install_extras::VOXCPM_REV,
                crate::install_extras::VOXCPM_FOLDER, crate::install_extras::VOXCPM.name
            )),
            detail: Some("ตัวสร้างเสียงมาตรฐาน · CPU หรือ NVIDIA GPU · ไทยและหลายภาษา · Voice Master · ไฟล์ voxcpm2-q8_0.gguf (VoxCPM2 ของ OpenBMB แปลงเป็น GGUF โดย audio.cpp)".into()),
            license: ModelLicense {
                name: license.into(),
                usage: "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ Apache-2.0; ข้อตกลงโมเดลห้ามแอบอ้าง สร้างข้อมูลบิดเบือน หรือฉ้อโกง".into(),
                url: Some(format!("https://huggingface.co/{repo}")),
            },
            manual_install: true, directory: true,
            needed: true, consent: false, bundled: false,
        });
        let runtime = server.is_file().then(|| folder_bytes(server.parent().unwrap_or(&server)));
        report.entries.push(ModelEntry {
            folder: if runtime.is_some() { "TTS\\VoxCPM2\\runtime".into() } else { "extra:tts-runtime".into() },
            file: server.parent().unwrap_or(&server).to_string_lossy().into_owned(),
            name: "VoxCPM2 runtime (audio.cpp)".into(),
            group: "TTS · สร้างและโคลนเสียง".into(),
            bytes: runtime, expected_bytes: crate::install_extras::bytes("tts-runtime"),
            source: Some("https://github.com/0xShug0/audio.cpp/releases/tag/v0.9.8-mr3-acemusic".into()),
            detail: Some("ตัวรันเสียง ไม่ใช่โมเดล · แอปโหลดและแตกไฟล์ให้เอง · audio.cpp ของ ShugoAI".into()),
            license: ModelLicense {
                name: "Apache-2.0".into(),
                usage: "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ Apache-2.0".into(),
                url: Some("https://github.com/0xShug0/audio.cpp/blob/main/LICENSE".into()),
            },
            manual_install: false, directory: runtime.is_some(),
            needed: true, consent: false, bundled: false,
        });
    }
    drama_entries(&settings, &mut report);
    other_entries(&settings, &mut report);
    let stems = crate::model_layout::status(&settings, SoundModel::Stems);
    report.log.push(format!("Audio: {} · {:?} · {}", stems.path, stems.source, if stems.ready { "พร้อม" } else { stems.problem.as_str() }));
    let bundled = stems.ready && stems.source == ingod_contracts::ModelSource::Bundled;
    report.entries.push(ModelEntry {
        folder: "Audio".into(), file: stems.path, name: stems.name,
        group: "Audio · แยกเสียงพูด เพลง SFX".into(),
        bytes: stems.ready.then_some(149_188_142), expected_bytes: Some(149_188_142),
        source: Some("https://github.com/kwatcharasupat/bandit-v2".into()),
        detail: Some(if bundled {
            "CPU · ONNX · มากับโปรแกรม ไม่ต้องดาวน์โหลด · Bandit v2: Karn N. Watcharasupat, Chih-Wei Wu, Iroro Orife (แปลงเป็น ONNX)".into()
        } else {
            "CPU · ONNX · มากับตัวติดตั้ง ถ้าไม่มีให้วางไฟล์ไว้ใน Models\\Audio แล้วสแกน · Bandit v2: Karn N. Watcharasupat, Chih-Wei Wu, Iroro Orife".into()
        }),
        license: ModelLicense {
            name: "CC BY-SA 4.0 (weights) · Apache-2.0 (code)".into(),
            usage: "ใช้เชิงพาณิชย์และแจกจ่ายได้เมื่อให้เครดิตผู้สร้าง และไฟล์โมเดล (รวมฉบับแปลง ONNX) แจกต่อภายใต้ CC BY-SA 4.0".into(),
            url: Some("https://zenodo.org/records/12701995".into()),
        },
        manual_install: true, directory: false,
        needed: true, consent: false, bundled,
    });
    Ok(report)
}

/// Speech to text, both in the app on ONNX Runtime (CPU, no Python): OpenThai2.1 ASR Edge for Thai
/// and Whisper large-v3 for every other language.
fn asr_entries(settings: &ingod_contracts::Settings, report: &mut ModelInventory) {
    for (id, model) in [("asr-thai", SoundModel::ThaiAsr), ("asr", SoundModel::Asr)] {
        let state = crate::model_layout::status(settings, model);
        let bytes = state.ready.then(|| folder_bytes(Path::new(&state.path)));
        report.log.push(format!("ASR: {} · {:?} · {}", state.path, state.source, if state.ready { "พร้อม" } else { "ยังไม่ครบ" }));
        let thai = model == SoundModel::ThaiAsr;
        report.entries.push(ModelEntry {
            folder: format!("extra:{id}"), file: state.path, name: if thai {
                "OpenThai2.1 ASR Edge · iApp Technology".into()
            } else {
                "Whisper large-v3 (int8 ONNX)".into()
            },
            group: "ASR · ถอดเสียง".into(),
            bytes, expected_bytes: crate::install_extras::bytes(id),
            // The files sit in two folders of the repository: the page lists the top ones.
            source: Some(if thai {
                format!("https://huggingface.co/{}/tree/{}", crate::install_extras::OPENTHAI_REPO, crate::install_extras::OPENTHAI_REV)
            } else {
                format!("https://huggingface.co/{}/tree/{}", crate::install_extras::WHISPER_REPO, crate::install_extras::WHISPER_REV)
            }),
            detail: Some(if thai {
                "ซับไทย · CPU ไม่ใช้ GPU · ประมาณ 100 เท่าของเวลาจริง · Built on OpenThai2.1 ASR Edge by iApp Technology Co., Ltd. · โหลด 7 ไฟล์: LICENSE, NOTICE และในโฟลเดอร์ onnx: encoder.onnx, decoder_joint.onnx, frontend.npz, meta.json, tokenizer.model".into()
            } else {
                "ซับภาษาอื่นทุกภาษาและการตรวจภาษา · CPU ไม่ใช้ GPU · Whisper large-v3 ของ OpenAI แปลงเป็น int8 ONNX โดย onnx-community · โหลด 5 ไฟล์: config.json, added_tokens.json, vocab.json และในโฟลเดอร์ onnx: encoder_model_int8.onnx, decoder_model_merged_int8.onnx".into()
            }),
            license: if thai {
                ModelLicense {
                    name: "OpenThai Community License 1.1".into(),
                    usage: "ใช้ฟรีเพื่อวิจัย ส่วนตัว และทดสอบ ใช้เชิงพาณิชย์ฟรีเมื่อรายได้รวมทั้งกลุ่มไม่เกิน 10 ล้านดอลลาร์สหรัฐต่อปี (เก็บหลักฐานรายได้ไว้) องค์กรใหญ่กว่านั้นต้องขอ Enterprise License จาก iApp ก่อน".into(),
                    url: Some("https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/blob/main/LICENSE".into()),
                }
            } else {
                ModelLicense {
                    name: "Apache-2.0".into(),
                    usage: "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ Apache-2.0".into(),
                    url: Some("https://huggingface.co/openai/whisper-large-v3".into()),
                }
            },
            manual_install: true, directory: true,
            needed: true, consent: false, bundled: false,
        });
    }
}

/// Bytes of every file in a model folder (one level of sub-folders, as the ASR folders hold).
fn folder_bytes(dir: &Path) -> u64 {
    let files = |dir: &Path| -> Vec<std::fs::Metadata> {
        std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|entry| entry.metadata().ok()).collect()
    };
    let top: u64 = files(dir).iter().filter(|meta| meta.is_file()).map(std::fs::Metadata::len).sum();
    top + files(&dir.join("onnx")).iter().filter(|meta| meta.is_file()).map(std::fs::Metadata::len).sum::<u64>()
}

/// Drama-3 Thai, Built with Fish Audio: the person downloads it from its own page into
/// Models\TTS\drama-3-thai (the app downloads and ships none of it).
fn drama_entries(settings: &ingod_contracts::Settings, report: &mut ModelInventory) {
    use crate::speech::drama;
    let dir = drama::folder(settings);
    let license = || ModelLicense {
        name: "Fish Audio Community License v1.0 · Built with Fish Audio".into(),
        usage: "เสียงของตัวเองหรือเสียงที่เจ้าของยินยอมเท่านั้น ห้ามแอบอ้างเป็นบุคคลจริง ห้ามสร้างข้อมูลบิดเบือนหรือฉ้อโกง; ใช้เชิงพาณิชย์ตามเงื่อนไขใบอนุญาต (กดยอมรับในตั้งค่าก่อนใช้)".into(),
        url: Some(drama::LICENSE.into()),
    };
    // Both editions are extras (VoxCPM2 is the standard voice). The person downloads them from
    // SanookAi's page, where the terms are, and ticks them in Settings before Drama-3 speaks.
    for (id, (edition, file, need), default) in
        [("drama3-anygpu", drama::EDITIONS[3], true), ("drama3-max", drama::EDITIONS[0], false)]
    {
        let path = dir.join(file);
        let bytes = std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len());
        report.log.push(format!("TTS: {} · {}", path.display(), if bytes.is_some() { "พบไฟล์" } else { "ยังไม่มี" }));
        report.entries.push(ModelEntry {
            folder: format!("extra:{id}"), file: path.to_string_lossy().into_owned(),
            name: format!("Drama-3 Thai {edition} · Built with Fish Audio"),
            group: "TTS · สร้างและโคลนเสียง".into(),
            bytes, expected_bytes: crate::install_extras::bytes(id),
            source: Some(format!("{}/blob/{}/{file}", drama::PAGE, crate::install_extras::DRAMA_REV)),
            detail: Some(format!(
                "ตัวเสริม · เสียงไทย{} · NVIDIA GPU {}+ GB · อ่านเงื่อนไขบนหน้าโมเดลก่อนโหลด และกดยอมรับในตั้งค่าก่อนใช้",
                if default { "" } else { " รุ่นใหญ่ (เลือกในตั้งค่า)" },
                need / 1000
            )),
            license: license(),
            manual_install: true, directory: false,
            needed: false, consent: false, bundled: false,
        });
    }
    let runtime = drama::runtime(settings);
    // Remove takes the whole runtime folder, not only the server program in it.
    let runtime_dir = runtime
        .as_ref()
        .and_then(|exe| exe.parent().filter(|parent| *parent != dir).map(Path::to_path_buf));
    let runtime_ready = runtime
        .as_ref()
        .filter(|path| path.parent().is_some_and(crate::install_extras::cuda_ready))
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|m| m.len());
    report.entries.push(ModelEntry {
        // Missing: the installer for the zip and the CUDA DLLs. Installed: the folder, for Remove.
        folder: if runtime_ready.is_some() {
            format!("TTS\\{}\\runtime", drama::FOLDER)
        } else {
            "extra:drama3-runtime".into()
        },
        file: runtime_dir.clone().or_else(|| runtime.clone()).unwrap_or_else(|| dir.join("runtime").join(drama::SERVER)).to_string_lossy().into_owned(),
        name: "Drama-3 Thai runtime (audio.cpp v4 Any GPU)".into(),
        group: "TTS · สร้างและโคลนเสียง".into(),
        // Installed = the server and the CUDA 12 runtime beside it (the zip alone cannot speak on GPU).
        bytes: runtime_ready,
        expected_bytes: crate::install_extras::bytes("drama3-runtime"),
        source: Some(format!("{}/tree/main/runtime", drama::PAGE)),
        detail: Some("audio.cpp v4 Any GPU · แอปแตกไฟล์ไว้ในโฟลเดอร์ runtime ให้ พร้อม CUDA 12 DLL ของ NVIDIA (cudart, cuBLAS, cuFFT) · ไม่ต้องติดตั้ง CUDA เอง".into()),
        license: ModelLicense {
            name: "Apache-2.0".into(),
            usage: "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ Apache-2.0".into(),
            url: Some(format!("{}/blob/main/LICENSE-AUDIOCPP-APACHE2", drama::PAGE)),
        },
        manual_install: false, directory: runtime_dir.is_some(),
        needed: false, consent: false, bundled: false,
    });
}

/// MoveNet (control maps, default) and the Qwen4 brain (optional: GODO needs it or a ChatGPT /
/// Codex subscription).
fn other_entries(settings: &ingod_contracts::Settings, report: &mut ModelInventory) {
    let (file, present) = crate::control_maps::pose_status(settings);
    report.entries.push(ModelEntry {
        folder: "extra:movenet".into(), file, name: "MoveNet · จับท่าทาง".into(),
        group: "Other · ตัวช่วย".into(),
        bytes: present.then_some(ingod_media::MOVE_BYTES), expected_bytes: Some(ingod_media::MOVE_BYTES),
        source: Some(crate::control_maps::PAGE.into()),
        detail: Some("ตัวเสริม · ทำ control map ท่าทางจากคลิป · ไฟล์ชื่อ model.onnx (แอปเปลี่ยนชื่อให้เอง)".into()),
        license: ModelLicense {
            name: "Apache-2.0".into(),
            usage: "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ Apache-2.0".into(),
            url: Some("https://huggingface.co/Xenova/movenet-singlepose-lightning".into()),
        },
        manual_install: true, directory: false,
        needed: false, consent: false, bundled: false,
    });
    let taeh3 = settings
        .model_dir(ModelKind::Diffusion)
        .join(crate::install_extras::TAEH3_FOLDER)
        .join(crate::install_extras::TAEH3.name);
    let present = std::fs::metadata(&taeh3).is_ok_and(|m| m.is_file() && m.len() == crate::install_extras::TAEH3.bytes);
    report.entries.push(ModelEntry {
        folder: "extra:taeh3".into(), file: taeh3.to_string_lossy().into_owned(),
        name: "TAEH3 · พรีวิวสดคมชัด".into(),
        group: "Other · ตัวช่วย".into(),
        bytes: present.then_some(crate::install_extras::TAEH3.bytes),
        expected_bytes: Some(crate::install_extras::TAEH3.bytes),
        source: Some("https://github.com/madebyollin/taehv/blob/62f7591f59dfbb4c3c02b7a621d180a9eeaba26c/safetensors/taeh3.safetensors".into()),
        detail: Some("ตัวเสริม · Tela ใช้ถอดภาพพรีวิวสดระหว่างเรนเดอร์ให้คมและขยับได้ ไม่มีไฟล์นี้ก็ยังเห็นพรีวิวแบบหยาบ".into()),
        license: ModelLicense {
            name: "MIT".into(),
            usage: "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศลิขสิทธิ์ MIT".into(),
            url: Some("https://github.com/madebyollin/taehv/blob/main/LICENSE".into()),
        },
        manual_install: true, directory: false,
        needed: false, consent: false, bundled: false,
    });
    let brain = crate::basalt_install::default_model_path(&settings.model_dir(ModelKind::Llm));
    let present = std::fs::metadata(&brain).is_ok_and(|m| m.len() == crate::basalt_install::MODEL_BYTES);
    report.entries.push(ModelEntry {
        folder: "extra:brain".into(), file: brain.to_string_lossy().into_owned(),
        name: "Qwen4-35B-A3B Basalt · สมอง GODO ในเครื่อง".into(),
        group: "LLM · สมอง AI".into(),
        bytes: present.then_some(crate::basalt_install::MODEL_BYTES),
        expected_bytes: Some(crate::basalt_install::MODEL_BYTES),
        source: Some(format!("{}/tree/main", crate::basalt_install::PAGE)),
        detail: Some("ตัวเสริม · ไฟล์ Qwen4-35B-A3B-NVFP4.basalt · ถ้าไม่ติดตั้ง LLM ในเครื่อง และไม่มีบัญชี ChatGPT / Codex จะใช้ GODO agent ไม่ได้".into()),
        license: ModelLicense {
            name: "Apache-2.0 · Qwen4-35B-A3B".into(),
            usage: "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ Apache-2.0".into(),
            url: Some("https://huggingface.co/jesdga/Qwen4-35B-A3B-Basalt".into()),
        },
        manual_install: true, directory: false,
        needed: false, consent: false, bundled: false,
    });
}

/// The Diffusion folder (Tela's model root) of the saved Models folder.
fn selected_root(desktop: &Desktop, expected_root: Option<&str>) -> Result<PathBuf> {
    let settings = desktop.settings()?;
    let saved = ingod_tela::isolated_root(&settings.model_root)?;
    if let Some(expected) = expected_root {
        ensure!(
            ingod_tela::isolated_root(expected)? == saved,
            "บันทึกโฟลเดอร์ Models ก่อนจัดการไฟล์"
        );
    }
    crate::model_layout::ensure_layout(&saved, settings.diffusion_elsewhere())?;
    ingod_tela::isolated_root(&settings.model_dir(ModelKind::Diffusion).to_string_lossy())
}

pub fn download(
    desktop: &Desktop,
    expected_root: Option<&str>,
    folder: &str,
    file: &str,
    mut progress: impl FnMut(u64, u64),
) -> Result<()> {
    // Only the speech runtimes download here; every model comes from its own page by hand.
    let id = folder.strip_prefix("extra:").unwrap_or(folder);
    ensure!(
        matches!(id, "tts-runtime" | "drama3-runtime"),
        "{file}: แอปไม่ดาวน์โหลดโมเดล เปิดหน้าโมเดล โหลดไฟล์ แล้ววางในโฟลเดอร์ Models · download it from its page and drop it in the Models folder"
    );
    let _task = desktop.task()?;
    selected_root(desktop, expected_root)?;
    STOP_DOWNLOAD.store(false, Ordering::SeqCst);
    crate::install_extras::install(desktop, id, |received, total| {
        progress(received, total);
    })
}

/// What Remove may take away: a Tela file named by its group folder, or a model file or folder
/// inside one of the kind folders. Never a kind folder itself, a folder that holds one, a Tela
/// group folder or the Models lock file.
pub(crate) fn removable(settings: &Settings, folder: &str, file: &str) -> Result<PathBuf> {
    let tela = settings.model_dir(ModelKind::Diffusion);
    if ingod_tela::MODEL_FOLDERS.contains(&folder) {
        let root = ingod_tela::isolated_root(&tela.to_string_lossy())?;
        return ingod_tela::regular_model(&root, folder, file);
    }
    let path = Path::new(file);
    ensure!(path.is_absolute(), "เลือกไฟล์หรือโฟลเดอร์โมเดลในโฟลเดอร์ Models");
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        bail!("เลือกไฟล์หรือโฟลเดอร์โมเดลในโฟลเดอร์ Models");
    };
    std::fs::symlink_metadata(path).with_context(|| format!("ไม่พบ {file}"))?;
    // The item itself is not resolved: a link goes to the Recycle Bin, never what it points to.
    let parent = dunce::canonicalize(parent).with_context(|| format!("ไม่พบ {file}"))?;
    let target = parent.join(name);
    let kinds: Vec<PathBuf> = ModelKind::ALL
        .into_iter()
        .filter_map(|kind| dunce::canonicalize(settings.model_dir(kind)).ok())
        .collect();
    let tela = dunce::canonicalize(&tela).ok();
    let lowered = name.to_string_lossy().to_ascii_lowercase();
    ensure!(
        !kinds.iter().any(|kind| kind.starts_with(&target)),
        "นำโฟลเดอร์ประเภทโมเดลออกไม่ได้"
    );
    ensure!(
        !(tela.as_deref() == Some(parent.as_path()) && ingod_tela::MODEL_FOLDERS.contains(&lowered.as_str())),
        "นำโฟลเดอร์กลุ่มของ Tela ออกไม่ได้"
    );
    ensure!(!lowered.starts_with('.'), "ไฟล์นี้เป็นของแอป");
    ensure!(
        kinds.iter().any(|kind| parent.starts_with(kind)),
        "นำออกได้เฉพาะโมเดลในโฟลเดอร์ Models"
    );
    Ok(target)
}

/// Move a model to the Windows Recycle Bin (never a permanent delete).
pub fn remove(
    desktop: &Desktop,
    expected_root: Option<&str>,
    folder: &str,
    file: &str,
) -> Result<()> {
    let _task = desktop.idle()?;
    let root = selected_root(desktop, expected_root)?;
    let _models = hold_models(&root, true)?;
    desktop.warm.free()?;
    let path = removable(&desktop.settings()?, folder, file)?;
    trash::delete(&path)
        .with_context(|| format!("ย้ายไปถังรีไซเคิลไม่ได้: {}", path.display()))
}

#[tauri::command]
pub async fn scan_model_library(
    desktop: State<'_, Desktop>,
    root: Option<String>,
) -> Result<ModelInventory, String> {
    let desktop = desktop.inner().clone();
    blocking(move || inventory(&desktop, root.as_deref())).await
}

#[tauri::command]
pub async fn download_model_file(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    root: String,
    folder: String,
    file: String,
) -> Result<(), String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        download(&desktop, Some(&root), &folder, &file, |received, total| {
            let _ = app.emit(
                "model-download",
                serde_json::json!({
                    "file": file, "received": received, "total": total
                }),
            );
        })
    })
    .await
}

#[tauri::command]
pub async fn remove_model_file(
    desktop: State<'_, Desktop>,
    root: String,
    folder: String,
    file: String,
) -> Result<(), String> {
    // Off the window thread, like the skill uninstall: the shell's Recycle Bin call can take a while.
    let desktop = desktop.inner().clone();
    blocking(move || remove(&desktop, Some(&root), &folder, &file)).await
}

/// Stop the model download in progress.
#[tauri::command]
pub fn stop_model_download() {
    STOP_DOWNLOAD.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// The Remove button sent the Drama-3 rows (folder `TTS\drama-3-thai`, an absolute file) and
    /// would send speech packs to a Tela-only check, which refused them as an unknown group.
    #[test]
    fn remove_takes_tela_files_and_kind_folder_models_but_nothing_else() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let models = dunce::canonicalize(dir.path())?;
        let settings = Settings {
            model_root: models.to_string_lossy().into_owned(),
            ..Settings::default()
        };
        let tela = models.join("Diffusion");
        fs::create_dir_all(tela.join("diffusion_models"))?;
        fs::write(tela.join("diffusion_models").join("own.safetensors"), [0u8; 16])?;
        fs::write(tela.join(".ingodvdo-models.lock"), b"")?;
        let drama = models.join("TTS").join("drama-3-thai");
        fs::create_dir_all(drama.join("runtime"))?;
        fs::write(drama.join("drama3-thai-max-12gb.gguf"), [0u8; 16])?;
        let whisper = models.join("ASR").join("whisper-large-v3-onnx");
        fs::create_dir_all(&whisper)?;
        let outside = tempfile::tempdir()?;
        fs::write(outside.path().join("x.gguf"), b"x")?;
        let text = |path: &Path| path.to_string_lossy().into_owned();

        assert_eq!(
            removable(&settings, "diffusion_models", "own.safetensors")?,
            tela.join("diffusion_models").join("own.safetensors")
        );
        let gguf = drama.join("drama3-thai-max-12gb.gguf");
        assert_eq!(removable(&settings, "TTS\\drama-3-thai", &text(&gguf))?, gguf);
        assert_eq!(removable(&settings, "", &text(&drama.join("runtime")))?, drama.join("runtime"));
        assert_eq!(removable(&settings, "ASR", &text(&whisper))?, whisper);

        for refused in [
            models.clone(),
            models.join("ASR"),
            tela.clone(),
            tela.join("diffusion_models"),
            tela.join(".ingodvdo-models.lock"),
            outside.path().join("x.gguf"),
            models.join("ASR").join("missing"),
        ] {
            assert!(removable(&settings, "", &text(&refused)).is_err(), "{}", refused.display());
        }
        assert!(removable(&settings, "", "ASR\\whisper-large-v3-onnx").is_err());
        assert!(removable(&settings, "diffusion_models", "..\\..\\ASR\\x.safetensors").is_err());
        assert!(removable(&settings, "", &text(&whisper.join("..").join("..").join("ASR"))).is_err());

        Ok(())
    }
}
