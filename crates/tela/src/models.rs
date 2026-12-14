// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
mod shards;
use ingod_contracts::{ModelFamily, ModelLicense, Precision, Sampler};
use sha2::{Digest, Sha256};
pub(super) use shards::{resolve_encoder, valid_encoder_name};
use std::path::Component;
use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};

#[derive(serde::Deserialize)]
struct ModelSource {
    repo: String,
    revision: String,
    license: String,
    #[serde(default)]
    manual_install: bool,
    files: Vec<SourceFile>,
}

#[derive(serde::Deserialize)]
struct SourceFile {
    folder: String,
    path: String,
    title: String,
    bytes: u64,
    sha256: String,
    note: Option<String>,
}

impl SourceFile {
    fn filename(&self) -> &str {
        self.path.rsplit('/').next().expect("Catalogue file name")
    }

    fn manual(&self, source: &ModelSource) -> bool {
        source.manual_install
    }

    fn license(&self, source: &ModelSource) -> ModelLicense {
        let kind = if self.folder == "text_encoders" {
            "qwen"
        } else if self.folder == "loras" && self.filename().starts_with("pika") {
            "pika"
        } else if self.filename().contains("h3-image") || self.filename().contains("h3_image") {
            "h3_image"
        } else {
            source.license.as_str()
        };
        let (name, usage, url) = match kind {
            "h3_image" => (
                "MiniMax H3 Image Community License",
                "โมเดลและผลลัพธ์ใช้ได้ภายในดินแดนที่อนุญาต (ไม่รวม EU, UK, เกาหลีใต้ และสหรัฐฯ) ตาม AUP; รายได้ต่อปีของผู้ใช้และบริษัทในเครือเกิน 1 ล้าน USD หรือให้บริการโฮสต์แก่บุคคลอื่น ต้องขออนุญาตล่วงหน้า",
                "https://huggingface.co/MiniMaxAI/MiniMax-H3-Image/blob/main/LICENSE",
            ),
            "qwen" => (
                "Apache-2.0 · Qwen3-VL",
                "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศตามไลเซนส์ การใช้ร่วมกับ H3 ยังอยู่ภายใต้ข้อตกลงของน้ำหนัก H3 ด้วย",
                "https://github.com/QwenLM/Qwen3-VL/blob/main/LICENSE",
            ),
            "apache" => (
                "Apache-2.0",
                "ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศและเงื่อนไขตามไลเซนส์",
                "https://www.apache.org/licenses/LICENSE-2.0",
            ),
            "merge" | "pika" => (
                if kind == "merge" {
                    "Community merge · สิทธิ์ส่วนประกอบต้องตรวจสอบ"
                } else {
                    "Pika Flex · ตรวจเงื่อนไข LoRA และ H3"
                },
                "น้ำหนัก H3 มีเงื่อนไขดินแดนและ AUP เพิ่มเติม ตรวจสิทธิ์ของไฟล์เสริมหรือน้ำหนักต้นทางแต่ละตัวก่อนใช้เชิงพาณิชย์หรือแจกจ่าย",
                "https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE",
            ),
            _ => (
                "MiniMax H3 Community License",
                "โมเดลและผลลัพธ์ใช้ได้ภายในดินแดนที่อนุญาต (ไม่รวม EU, UK, เกาหลีใต้ และสหรัฐฯ) ตาม AUP; ผลิตภัณฑ์หรือบริการเชิงพาณิชย์รายได้เกิน 20 ล้าน USD ต่อปีต้องขออนุญาตล่วงหน้า",
                "https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE",
            ),
        };
        ModelLicense {
            name: name.into(),
            usage: usage.into(),
            url: Some(url.into()),
        }
    }
}

pub const MODEL_FOLDERS: &[&str] = &[
    "diffusion_models",
    "text_encoders",
    "vae",
    "loras",
    "refmods",
    "adapters",
    "plato_keys",
    "dials",
    "model_patches",
    "latent_upscale_models",
];

const TEXT_INT8: &str = "qwen3vl_32b_minimax_h3_int8_convrot.safetensors";
const TEXT_INT4: &str = "qwen3vl_32b_minimax_h3_int4.safetensors";
const TEXT_NVFP4: &str = "qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors";
const TEXT_BF16: &str = "qwen3vl_32b_minimax_h3_bf16.safetensors";
const FL2VA_INT8: &str = "minimax_h3_fl2va_pruned_int8_convrot.safetensors";
const REF2VA_INT8: &str = "minimax_h3_ref2va_pruned_int8_convrot.safetensors";
const IMAGE_INT8: &str = "minimax_h3_image_pruned_int8_convrot.safetensors";
const PIKA_FL2VA: &str = "pika_h3_flex_fl2va_v1_bf16.safetensors";
const PIKA_REF2VA: &str = "pika_h3_flex_ref2va_v1_bf16.safetensors";

/// The catalogue files ticked by default in the install checklist: the set Auto picks first.
const DEFAULT_SET: [&str; 14] = [
    ingod_contracts::DEFAULT_VIDEO_MODEL,
    "pi_h3_1_5_4step_dwd_adapter_int8_convrot.safetensors",
    "relayvsr_x2_lightx2v_int8_convrot.safetensors",
    "relayvsr_flash_vae_x2_fp32.safetensors",
    "Seedreamstyle_H3_Resume_6K.safetensors",
    FL2VA_INT8,
    REF2VA_INT8,
    IMAGE_INT8,
    TEXT_INT8,
    "minimax_h3_audio_vae_fp32.safetensors",
    "minimax_h3_video_vae_int8_convrot.safetensors",
    "minimax_h3_image_vae_fp16.safetensors",
    PIKA_FL2VA,
    PIKA_REF2VA,
];

/// Files of models the app no longer runs (SeedVR2 was removed in 1.0.0): listed nowhere.
pub fn retired_model(name: &str) -> bool {
    name.to_ascii_lowercase().contains("seedvr2")
}

impl Tela {
    pub(super) fn resolve_model(
        &self,
        settings: &Settings,
        spec: &RenderSpec,
        device: Option<&Device>,
    ) -> Result<PathBuf> {
        let family = ModelFamily::for_mode(spec.mode).context("Select a generation mode")?;
        let (configured, defaults) = match family {
            ModelFamily::Fl2va => (
                &settings.fl2va_model[..],
                [
                    FL2VA_INT8,
                    "minimax-h3-fl2va-int4.safetensors",
                    "minimax-h3-fl2va-nvfp4.safetensors",
                ],
            ),
            ModelFamily::Ref2va => (
                &settings.ref2va_model[..],
                [
                    REF2VA_INT8,
                    "minimax-h3-ref2va-int4.safetensors",
                    "minimax-h3-ref2va-nvfp4.safetensors",
                ],
            ),
            ModelFamily::Still => (
                &settings.image_model[..],
                [
                    IMAGE_INT8,
                    "minimax-h3-image-int4.safetensors",
                    "minimax-h3-image-nvfp4.safetensors",
                ],
            ),
            ModelFamily::Remake => (
                "",
                [
                    "viggle_remake_swap_pruned_int8_convrot.safetensors",
                    "viggle-remake-swap-int4.safetensors",
                    "viggle-remake-swap-nvfp4.safetensors",
                ],
            ),
        };
        let explicit = spec.options.model.as_deref().unwrap_or(configured).trim();
        let supports_nvfp4 = device.is_some_and(Device::supports_nvfp4);
        let precision = spec.options.precision;
        let wants_nvfp4 = matches!(precision, Some(Precision::Nvfp4 | Precision::Nvfp4a8));
        ensure!(
            !(wants_nvfp4 || uses_nvfp4(explicit)) || device.is_none() || supports_nvfp4,
            "NVFP4 inference requires a supported RTX 50 / Blackwell GPU"
        );
        if !explicit.is_empty() {
            return self
                .model_file("diffusion_models", explicit)
                .with_context(|| format!("Model for {:?}: {explicit}", spec.mode));
        }
        let order = match precision {
            Some(Precision::W4a8) => [1, 0, 2],
            _ if wants_nvfp4 => [2, 0, 1],
            _ => [0, 1, 2],
        };
        let mut choices = order
            .into_iter()
            .filter(|&index| index != 2 || supports_nvfp4)
            .map(|index| defaults[index].to_owned())
            .collect::<Vec<_>>();
        // A local variant can be the only installed model. Don't guess the
        // modality of an unrecognised filename; it can still be picked manually.
        choices.extend(
            scan_models(&self.models, "diffusion_models")?
                .into_iter()
                .map(|(name, _)| name)
                .filter(|name| family.matches_file(name) && (supports_nvfp4 || !uses_nvfp4(name))),
        );
        let choices = choices.iter().map(String::as_str).collect::<Vec<_>>();
        self.models_present("diffusion_models", &choices)
            .with_context(|| format!("Auto: no suitable {family:?} model installed"))
    }

    pub(super) fn text_encoder(
        &self,
        settings: &Settings,
        spec: &RenderSpec,
        model: &Path,
        device: Option<&Device>,
    ) -> Result<(PathBuf, &'static str)> {
        let explicit = spec
            .options
            .text_encoder
            .as_deref()
            .unwrap_or(&settings.text_encoder)
            .trim();
        let supports_nvfp4 = device.is_some_and(Device::supports_nvfp4);
        ensure!(
            !uses_nvfp4(explicit) || device.is_none() || supports_nvfp4,
            "The selected NVFP4 Text Encoder requires RTX 50 / Blackwell"
        );
        let path = if explicit.is_empty() {
            let name = model
                .file_name()
                .context("No model name")?
                .to_string_lossy()
                .to_ascii_lowercase();
            let mut choices = Vec::new();
            if supports_nvfp4 && uses_nvfp4(&name) {
                choices.push(TEXT_NVFP4);
            }
            if name.contains("int4") || name.contains("w4a8") {
                choices.push(TEXT_INT4);
            }
            choices.extend([TEXT_INT8, TEXT_INT4]);
            if supports_nvfp4 {
                choices.push(TEXT_NVFP4);
            }
            choices.push(TEXT_BF16);
            self.models_present("text_encoders", &choices)?
        } else {
            resolve_encoder(&self.models, explicit)?.0
        };
        let quant = match path.file_name().and_then(OsStr::to_str) {
            Some(TEXT_INT8) => "text=int8",
            Some(TEXT_INT4) => "text=w4a8",
            Some(TEXT_NVFP4) => "text=nvfp4a8",
            _ => "text=auto",
        };
        Ok((path, quant))
    }

    /// The default main model for a video clip that picks none, when Settings names no FL2VA or
    /// Ref2VA model either and it is installed: 10ErosMax Turbo v1.0 (FL2VA and references in one).
    /// A pi-H3 adapter keeps the standard FL2VA it was made for.
    pub fn default_video_model(&self, settings: &Settings, spec: &RenderSpec) -> Option<String> {
        let plain = matches!(spec.mode, Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast | Mode::Reference);
        (plain
            && spec.options.model.is_none()
            && spec.options.dwd_adapter.is_none()
            && settings.fl2va_model.trim().is_empty()
            && settings.ref2va_model.trim().is_empty()
            && self.model_file("diffusion_models", ingod_contracts::DEFAULT_VIDEO_MODEL).is_ok())
        .then(|| ingod_contracts::DEFAULT_VIDEO_MODEL.to_owned())
    }

    pub(super) fn default_lora(&self, spec: &RenderSpec, model: &Path) -> Option<PathBuf> {
        if spec.options.no_lora
            || spec.options.dwd_adapter.is_some()
            || spec.mode == Mode::LongVideo
            || spec.mode.is_canvas_repair()
            || spec.options.window.frames.is_some()
            || !spec.negative.trim().is_empty()
            || !matches!(spec.steps, None | Some(6))
            || !matches!(spec.options.sampler, None | Some(Sampler::Lcm))
        {
            return None;
        }
        let file = match model.file_name()?.to_str()? {
            FL2VA_INT8 => PIKA_FL2VA,
            REF2VA_INT8 => PIKA_REF2VA,
            _ => return None,
        };
        self.model_file("loras", file).ok()
    }
}

fn uses_nvfp4(name: &str) -> bool {
    name.to_ascii_lowercase().contains("nvfp4")
}

fn reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

pub fn model_folder(root: &Path, kind: &str) -> Result<PathBuf> {
    ensure!(MODEL_FOLDERS.contains(&kind), "Unknown model group");
    let folder = root.join(kind);
    match fs::symlink_metadata(&folder) {
        Ok(meta) => ensure!(
            meta.is_dir() && !reparse(&meta),
            "Invalid Tela model folder: {kind}"
        ),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    Ok(folder)
}

pub(super) fn valid_model_name(file: &str) -> bool {
    let name = Path::new(file);
    !file.contains(':')
        && !file.chars().any(char::is_control)
        && file
            .split(['/', '\\'])
            .all(|part| !part.is_empty() && !part.starts_with('.'))
        && name
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("safetensors"))
        && name
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

pub fn regular_model(root: &Path, folder: &str, file: &str) -> Result<PathBuf> {
    ensure!(
        valid_model_name(file),
        "Choose a .safetensors file in the Tela model folder"
    );
    checked_model_file(root, folder, file)
}

fn checked_model_file(root: &Path, folder: &str, file: &str) -> Result<PathBuf> {
    let name = Path::new(file);
    let mut path = model_folder(root, folder)?;
    for part in name.parent().into_iter().flat_map(Path::components) {
        path.push(part.as_os_str());
        let meta = fs::symlink_metadata(&path)?;
        ensure!(
            meta.is_dir() && !reparse(&meta),
            "Invalid model directory: {}",
            path.display()
        );
    }
    path.push(name.file_name().context("Missing model filename")?);
    let meta = fs::symlink_metadata(&path).with_context(|| format!("Missing {folder}/{file}"))?;
    ensure!(
        meta.is_file() && !reparse(&meta) && meta.len() > 8,
        "Invalid model: {file}"
    );
    Ok(path)
}

pub fn scan_models(root: &Path, folder: &str) -> Result<Vec<(String, u64)>> {
    let folder_path = model_folder(root, folder)?;
    if !folder_path.is_dir() {
        return Ok(Vec::new());
    }
    let mut models = Vec::new();
    let mut directories = vec![folder_path.clone()];
    while let Some(directory) = directories.pop() {
        for item in fs::read_dir(directory)? {
            let item = item?;
            let path = item.path();
            let name = path
                .strip_prefix(&folder_path)?
                .to_string_lossy()
                .replace('\\', "/");
            if name.split('/').any(|part| part.starts_with('.')) {
                continue;
            }
            let meta = fs::symlink_metadata(&path)?;
            if reparse(&meta) {
                continue;
            }
            if meta.is_dir() {
                directories.push(path);
            } else if meta.is_file() && regular_model(root, folder, &name).is_ok() {
                models.push((name, meta.len()));
            }
        }
    }
    models.sort_by_key(|(file, _)| file.to_ascii_lowercase());
    Ok(models)
}

pub fn model_choices(root: &str) -> Result<ModelChoices> {
    let root = isolated_root(root)?;
    let scan = |kind| -> Result<Vec<String>> {
        Ok(scan_models(&root, kind)?
            .into_iter()
            .map(|(file, _)| file)
            .filter(|file| !retired_model(file))
            .collect())
    };
    let mut loras = scan("loras")?;
    let mut dwd = scan("adapters")?;
    dwd.extend(loras.extract_if(.., |file| file.contains("dwd_adapter")));
    dwd.sort();
    dwd.dedup();
    Ok(ModelChoices {
        models: scan("diffusion_models")?
            .into_iter()
            .filter(|name| {
                let name = name.to_ascii_lowercase();
                !name.contains("relayvsr")
                    && !name.ends_with("_affine.safetensors")
            })
            .collect(),
        encoders: shards::choices(&root, scan("text_encoders")?)?,
        plato_keys: scan("plato_keys")?,
        loras,
        refmods: scan("refmods")?,
        dwd,
        vaes: scan("vae")?,
        latent: scan("latent_upscale_models")?,
        patches: scan("model_patches")?,
        dials: scan("dials")?,
    })
}

pub fn inventory(root: &Path, free_bytes: Option<u64>) -> Result<ingod_contracts::ModelInventory> {
    use ingod_contracts::ModelEntry;
    let sources: Vec<ModelSource> = serde_json::from_str(include_str!("model_sources.json"))?;
    let mut entries = Vec::new();
    let mut log = vec![format!("โฟลเดอร์ที่สแกน: {}", root.display())];
    for kind in MODEL_FOLDERS {
        let mut installed = scan_models(root, kind)?;
        installed.retain(|(name, _)| !retired_model(name));
        log.push(format!("{}: {} ไฟล์", kind, installed.len()));
        let available = sources
            .iter()
            .flat_map(|source| source.files.iter().map(move |file| (source, file)))
            .filter(|(_, file)| &file.folder == kind)
            .collect::<Vec<_>>();
        let known =
            |source: &ModelSource, file: &SourceFile, location: String, bytes: Option<u64>| {
                ModelEntry {
                    folder: file.folder.clone(),
                    file: location,
                    group: model_group(kind, file.filename()).into(),
                    name: file.title.clone(),
                    bytes,
                    expected_bytes: Some(file.bytes),
                    source: Some(format!("https://huggingface.co/{}", source.repo)),
                    detail: file.note.clone(),
                    license: file.license(source),
                    manual_install: file.manual(source),
                    directory: false,
                    needed: DEFAULT_SET.contains(&file.filename()),
                    consent: false, bundled: false,
                }
            };
        for (source, file) in &available {
            if !installed
                .iter()
                .any(|(path, _)| leaf(path).eq_ignore_ascii_case(file.filename()))
            {
                entries.push(known(source, file, file.filename().into(), None));
            }
        }
        for (name, size) in installed {
            log.push(format!("{kind}/{name} · {size} bytes"));
            if let Some((source, file)) = available.iter().find(|(_, model)| {
                model.filename().eq_ignore_ascii_case(leaf(&name)) && model.bytes == size
            }) {
                entries.push(known(source, file, name, Some(size)));
                continue;
            }
            entries.push(ModelEntry {
                folder: kind.to_string(),
                group: model_group(kind, &name).into(),
                file: name.clone(),
                name,
                bytes: Some(size),
                expected_bytes: None,
                source: None,
                detail: None,
                license: ModelLicense {
                    name: "ยังไม่ยืนยันไลเซนส์".into(),
                    usage: "ไฟล์ที่เพิ่มเอง ตรวจใบอนุญาตของแหล่งต้นทางก่อนใช้เชิงพาณิชย์ ดัดแปลง หรือแจกจ่าย"
                        .into(),
                    url: None,
                },
                manual_install: true,
                directory: false,
                needed: false,
                consent: false, bundled: false,
            });
        }
    }
    entries.sort_by(|a, b| {
        (&a.group, a.bytes.is_none(), &a.name).cmp(&(&b.group, b.bytes.is_none(), &b.name))
    });
    Ok(ingod_contracts::ModelInventory {
        root: root.display().to_string(),
        free_bytes,
        entries,
        log,
        unsorted: Vec::new(),
    })
}

fn leaf(file: &str) -> &str {
    file.rsplit('/').next().unwrap_or(file)
}

fn model_group(folder: &str, file: &str) -> &'static str {
    let name = file.to_ascii_lowercase();
    match folder {
        "text_encoders" => "Text Encoder",
        "vae" => "VAE",
        "refmods" => "RefMod",
        "adapters" => "Adapters · DWD",
        "plato_keys" => "Plato Keys",
        "model_patches" => "ControlNet",
        "dials" => "Dials",
        "latent_upscale_models" => "Latent Upscale",
        "loras" if name.contains("dwd_adapter") => "Adapters · DWD",
        "loras" => "LoRA",
        _ if name.contains("relayvsr") => "Upscale",
        _ if name.contains("prism") || name.contains("dmad") || name.contains("hybrid") => {
            "H3 · Hybrid"
        }
        _ if name.contains("viggle") => "Viggle Remake",
        _ if ModelFamily::Still.matches_file(&name) => "H3 · ภาพนิ่ง",
        _ if ModelFamily::Fl2va.matches_file(&name) => "H3 · FL2VA",
        _ if ModelFamily::Ref2va.matches_file(&name) => "H3 · Ref2VA",
        _ => "Video / Image Model",
    }
}

pub fn download_model(
    root: &Path,
    folder: &str,
    name: &str,
    available: impl FnOnce() -> Result<u64>,
    mut progress: impl FnMut(u64, u64) -> Result<()>,
) -> Result<()> {
    let sources: Vec<ModelSource> = serde_json::from_str(include_str!("model_sources.json"))?;
    let (source, file) = sources
        .iter()
        .flat_map(|source| source.files.iter().map(move |file| (source, file)))
        .find(|(_, file)| file.folder == folder && file.filename() == name)
        .context("ไม่มีแหล่งดาวน์โหลดที่ตรวจสอบแล้วสำหรับโมเดลนี้")?;
    ensure!(
        !file.manual(source),
        "โมเดลเสริม: ดาวน์โหลดจากแหล่งต้นทาง วางในโฟลเดอร์ที่ระบุ แล้วสแกนโมเดล"
    );
    let dir = model_folder(root, folder)?;
    ensure!(
        fs::symlink_metadata(dir.join(name))
            .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound),
        "มีไฟล์ชื่อนี้อยู่แล้ว"
    );
    ensure!(
        available()? >= file.bytes.saturating_add(128 * 1024 * 1024),
        "พื้นที่โฟลเดอร์โมเดลไม่พอ"
    );
    fs::create_dir_all(&dir)?;
    let dir = model_folder(root, folder)?;
    let url = format!(
        "https://huggingface.co/{}/resolve/{}/{}",
        source.repo, source.revision, file.path
    );
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(8 * 3600))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 8
                && attempt.url().scheme() == "https"
                && attempt.url().host_str().is_some_and(|host| {
                    host == "huggingface.co"
                        || host.ends_with(".huggingface.co")
                        || host.ends_with(".hf.co")
                })
            {
                attempt.follow()
            } else {
                attempt.error("Untrusted model redirect")
            }
        }))
        .build()?;
    let mut response = client.get(&url).send()?.error_for_status()?;
    ensure!(
        response
            .content_length()
            .is_none_or(|length| length == file.bytes),
        "ขนาดไฟล์จาก Hugging Face ไม่ตรงกับรายการ"
    );
    let staging = dir.join(format!(".download-{}.incomplete", uuid::Uuid::new_v4()));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staging)?;
    let result = (|| -> Result<()> {
        let mut hasher = Sha256::new();
        let mut received = 0;
        let mut buffer = vec![0u8; 1024 * 1024];
        let mut last = Instant::now();
        progress(0, file.bytes)?;
        loop {
            let len = response.read(&mut buffer)?;
            if len == 0 {
                break;
            }
            received += len as u64;
            ensure!(received <= file.bytes, "ข้อมูลเกินขนาดโมเดลที่ระบุ");
            hasher.update(&buffer[..len]);
            out.write_all(&buffer[..len])?;
            if last.elapsed() >= Duration::from_millis(400) {
                progress(received, file.bytes)?;
                last = Instant::now();
            }
        }
        ensure!(
            received == file.bytes && format!("{:x}", hasher.finalize()) == file.sha256,
            "ไฟล์ดาวน์โหลดไม่ผ่านการตรวจ SHA-256 หรือขนาดไม่ครบ"
        );
        out.sync_all()?;
        let current = model_folder(root, folder)?;
        fs::hard_link(&staging, current.join(name)).context("บันทึกโมเดลไม่ได้ หรือมีไฟล์อยู่แล้ว")?;
        let _ = progress(file.bytes, file.bytes);
        Ok(())
    })();
    drop(out);
    let _ = fs::remove_file(staging);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_seedvr2_files_are_listed_nowhere_and_the_default_set_is_marked() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir_all(root.join("diffusion_models"))?;
        fs::create_dir_all(root.join("vae"))?;
        fs::write(root.join("diffusion_models").join("seedvr2_3b_int8_convrot.safetensors"), [0u8; 16])?;
        fs::write(root.join("vae").join("seedvr2_ema_vae_fp16.safetensors"), [0u8; 16])?;
        fs::write(root.join("vae").join("own_vae.safetensors"), [0u8; 16])?;
        let report = inventory(root, None)?;
        assert!(report.entries.iter().all(|e| !retired_model(&e.file) && !retired_model(&e.name)));
        assert!(report.entries.iter().any(|e| e.file == "own_vae.safetensors"));
        let choices = model_choices(&root.to_string_lossy())?;
        assert!(choices.models.is_empty());
        assert_eq!(choices.vaes, ["own_vae.safetensors"]);
        let needed: Vec<_> = report.entries.iter().filter(|e| e.needed).map(|e| e.file.as_str()).collect();
        assert_eq!(needed.len(), DEFAULT_SET.len(), "{needed:?}");
        assert!(report.entries.iter().filter(|e| e.needed).all(|e| e.expected_bytes.is_some()));
        Ok(())
    }
}
