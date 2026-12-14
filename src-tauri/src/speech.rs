// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands::{blocking, reply},
    desktop::{Desktop, selected_directory},
};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Settings, SpeechDevice, Transcript, VoiceMaster};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use tauri::{AppHandle, Manager, State};
use uuid::{Uuid, Variant};
pub(crate) mod drama;
pub(crate) mod production;

#[derive(Clone, Copy)]
pub enum Pack {
    Whisper,
    VoxCpm,
}

impl Pack {
    pub const ALL: [Self; 2] = [Self::Whisper, Self::VoxCpm];

    pub fn info(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Whisper => (
                "ASR",
                "faster-whisper-large-v3",
                "Systran/faster-whisper-large-v3",
                "MIT",
            ),
            Self::VoxCpm => ("TTS", "VoxCPM2", "openbmb/VoxCPM2", "Apache-2.0"),
        }
    }

    pub fn model(self) -> ingod_contracts::SoundModel {
        match self {
            Self::Whisper => ingod_contracts::SoundModel::Asr,
            Self::VoxCpm => ingod_contracts::SoundModel::Tts,
        }
    }

    /// Settings path, then the environment variable, then Models\ASR or Models\TTS.
    pub fn path(self, settings: &Settings) -> PathBuf {
        crate::model_layout::locate(settings, self.model()).1
    }

    pub fn weights(self, dir: &Path) -> Option<u64> {
        let files: &[&str] = match self {
            Self::Whisper => &["config.json", "tokenizer.json", "model.bin"],
            Self::VoxCpm => &[
                "config.json",
                "audiovae.pth",
                "model.safetensors",
                "tokenizer.json",
            ],
        };
        files.iter().try_fold(0_u64, |size, file| {
            let metadata = fs::metadata(dir.join(file)).ok()?;
            (metadata.is_file() && metadata.len() > 0)
                .then_some(size.saturating_add(metadata.len()))
        })
    }
}

pub(crate) fn speech_lock(desktop: &Desktop) -> Result<File> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(desktop.data_dir("cache")?.join("speech.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock).context("รองานเสียงก่อนหน้าทำเสร็จ")?;
    Ok(lock)
}

// Only the per-request subdirectory is temporary. Masters, project WAVs and
// exported subtitles are copied out before this owner is dropped.
fn scratch(desktop: &Desktop) -> Result<tempfile::TempDir> {
    let cache = selected_directory(&desktop.temp.join("cache").to_string_lossy(), "App Temp")?;
    ensure!(
        cache.starts_with(&desktop.temp),
        "Speech cache escaped App Temp"
    );
    Ok(tempfile::Builder::new()
        .prefix("speech-")
        .tempdir_in(cache)?)
}

fn run(
    desktop: &Desktop,
    settings: &Settings,
    pack: Pack,
    device: SpeechDevice,
    mut request: Value,
) -> Result<tempfile::TempDir> {
    // Thai lines in a Voice Master's voice go to Drama-3 Thai when it is installed and accepted.
    if matches!(pack, Pack::VoxCpm)
        && let Some((lines, each)) = drama_lines(&request)
        && let Ok(ready) = drama::ready(settings)
    {
        let work = scratch(desktop)?;
        match drama::speak(desktop, &ready, &lines, work.path(), each) {
            Ok(()) => return Ok(work),
            Err(error) => eprintln!("Drama-3 Thai ({}) failed, using VoxCPM2: {error:#}", ready.edition),
        }
    }
    let (_, name, _, _) = pack.info();
    let model = selected_directory(&pack.path(settings).to_string_lossy(), name)?;
    ensure!(
        pack.weights(&model).is_some(),
        "ไฟล์ {name} ยังไม่ครบ ดูวิธีติดตั้งในคลัง Model"
    );
    request["model"] = json!(model);
    run_script(
        desktop,
        settings,
        device,
        request,
        name,
        include_str!("speech.py"),
    )
}

/// The lines of a VoxCPM request when every one is Thai and spoken in a saved voice.
fn drama_lines(request: &Value) -> Option<(Vec<drama::Line>, bool)> {
    if request["action"] != "synthesize" {
        return None;
    }
    let each = request.get("lines").is_some();
    let items = request
        .get("lines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| vec![request.clone()]);
    items
        .iter()
        .map(|item| {
            let text = item["text"].as_str()?.to_owned();
            let reference = PathBuf::from(item["reference"].as_str()?);
            // A Voice Master keeps the words it says beside its voice.
            let reference_text = reference
                .parent()
                .and_then(|dir| ingod_process::read_text(&dir.join("master.json"), 24_000).ok())
                .and_then(|json| serde_json::from_str::<VoiceMaster>(&json).ok())
                .map(|master| master.text)
                .unwrap_or_default();
            let gap_ms = item["gap_ms"].as_u64().map_or(0, |gap| gap.min(10_000) as u32);
            drama::is_thai(&text).then_some(drama::Line { text, reference, reference_text, gap_ms })
        })
        .collect::<Option<Vec<_>>>()
        .map(|lines| (lines, each))
}

fn run_script(
    desktop: &Desktop,
    settings: &Settings,
    device: SpeechDevice,
    mut request: Value,
    name: &str,
    script: &str,
) -> Result<tempfile::TempDir> {
    let python = ingod_tela::selected_file(&settings.speech.python, "Python สำหรับ Speech")?;
    ensure!(
        python
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("python.exe")),
        "เลือก python.exe ของสภาพแวดล้อม Speech"
    );
    let gpu = if device == SpeechDevice::Cuda {
        Some(
            ingod_tela::configured_devices(settings)
                .into_iter()
                .find(|device| device.enabled)
                .context("ไม่มี CUDA GPU ที่เลือกไว้")?,
        )
    } else {
        None
    };
    let _gpu_guard = if let Some(gpu) = &gpu {
        // A render job's own voices run on the GPU that job already holds.
        let guard = if crate::desktop::in_job() {
            None
        } else {
            Some(desktop.hold_gpu(&gpu.uuid)?.context("GPU กำลังเรนเดอร์")?)
        };
        let slot = desktop.reserve_compute()?;
        Some((guard, slot))
    } else {
        None
    };
    let scratch = scratch(desktop)?;
    let work = scratch.path();
    request["device"] = json!(device);
    fs::write(work.join("request.json"), serde_json::to_vec(&request)?)?;
    fs::write(work.join("speech.py"), script)?;
    let log = work.join("speech.log");
    let mut command = Command::new(python);
    command
        .args(["-I", "-X", "utf8", "speech.py", "request.json"])
        .current_dir(work)
        .env("TEMP", work)
        .env("TMP", work)
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .env(
            "CUDA_VISIBLE_DEVICES",
            gpu.as_ref().map_or("", |gpu| &gpu.uuid),
        )
        .stdin(Stdio::null())
        .stdout(File::create(work.join("speech.out"))?)
        .stderr(File::create(&log)?);
    let status = ingod_process::run(&mut command, Duration::from_secs(1800), || Ok(false))?;
    if !status.success() {
        let detail = ingod_process::read_text(&log, 128 * 1024).unwrap_or_default();
        let last = detail
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        anyhow::bail!("{name}: {status} {last}");
    }
    Ok(scratch)
}

pub fn transcribe(desktop: &Desktop, file: &str, language: Option<String>) -> Result<Transcript> {
    let _task = desktop.task()?;
    let _speech = speech_lock(desktop)?;
    let language = language.filter(|value| !matches!(value.as_str(), "" | "auto"));
    ensure!(
        language
            .as_ref()
            .is_none_or(|value| (2..=3).contains(&value.len())
                && value.bytes().all(|b| b.is_ascii_lowercase())),
        "เลือก Auto หรือใส่รหัสภาษา เช่น th, en, zh"
    );
    let file = ingod_tela::selected_file(file, "ไฟล์เสียงหรือวิดีโอ")?;
    ensure!(
        file.extension().is_some_and(|ext| [
            "mp4", "mov", "mkv", "webm", "wav", "mp3", "m4a", "flac", "ogg"
        ]
        .iter()
        .any(|name| ext.eq_ignore_ascii_case(name))),
        "เลือก WAV, MP3, M4A, FLAC, OGG หรือวิดีโอ"
    );
    let settings = desktop.settings()?;
    let work = run(
        desktop,
        &settings,
        Pack::Whisper,
        SpeechDevice::Cpu,
        json!({"action":"transcribe","input":file,"language":language}),
    )?;
    let result: Value = serde_json::from_str(&ingod_process::read_text(
        &work.path().join("result.json"),
        900_000,
    )?)?;
    let text = result["text"]
        .as_str()
        .context("Missing transcript")?
        .to_owned();
    let language = result["language"].as_str().unwrap_or("").to_owned();
    let subtitle = desktop.write_output(&settings, &work.path().join("transcript.srt"), "subs")?;
    Ok(Transcript {
        text,
        language,
        subtitle: subtitle.to_string_lossy().into_owned(),
    })
}

fn checked_text(text: &str, limit: usize) -> Result<&str> {
    let text = text.trim();
    ensure!(
        !text.is_empty() && text.chars().count() <= limit,
        "กรอกข้อความ 1–{limit} ตัวอักษร"
    );
    Ok(text)
}

pub fn create_master(
    desktop: &Desktop,
    name: &str,
    style: &str,
    text: &str,
    device: SpeechDevice,
) -> Result<VoiceMaster> {
    let _task = desktop.task()?;
    let _speech = speech_lock(desktop)?;
    let name = checked_text(name, 100)?;
    let style = checked_text(style, 320)?;
    ensure!(
        !style.contains(['(', ')', '\n', '\r']),
        "บรรยายเสียงเป็นข้อความบรรทัดเดียว"
    );
    let text = checked_text(text, 380)?;
    let settings = desktop.settings()?;
    let work = run(
        desktop,
        &settings,
        Pack::VoxCpm,
        device,
        json!({"action":"synthesize","style":style,"text":text,"reference":null}),
    )?;
    let mut source = work.path().join("speech.wav");
    // VoxCPM2 makes the voice from the description; Drama-3 Thai, when ready, says the Thai words
    // again in that voice so the master (and every line copied from it) sounds Thai.
    let _again = match drama::ready(&settings) {
        Ok(ready) if drama::is_thai(text) => {
            let again = scratch(desktop)?;
            let line = drama::Line {
                text: text.to_owned(),
                reference: source.clone(),
                reference_text: text.to_owned(),
                gap_ms: 0,
            };
            match drama::speak(desktop, &ready, &[line], again.path(), false) {
                Ok(()) => {
                    source = again.path().join("speech.wav");
                    Some(again)
                }
                Err(error) => {
                    eprintln!("Drama-3 Thai master failed, keeping VoxCPM2: {error:#}");
                    None
                }
            }
        }
        _ => None,
    };
    let directory = desktop.new_voice_dir()?;
    let id = directory
        .file_name()
        .and_then(|value| value.to_str())
        .context("Missing voice ID")?
        .to_owned();
    let file = desktop.write_into(&desktop.voice_lines_dir()?, &source, "voice-master")?;
    let reference = directory.join("master.wav");
    fs::copy(&source, &reference)?;
    let master = VoiceMaster {
        id,
        name: name.to_owned(),
        text: text.to_owned(),
        file: reference.to_string_lossy().into_owned(),
        output: file.to_string_lossy().into_owned(),
        version: 0,
    };
    let pending = directory.join("master.tmp");
    fs::write(&pending, serde_json::to_vec_pretty(&master)?)?;
    fs::rename(pending, directory.join("master.json"))?;
    Ok(master)
}

pub fn list_masters(desktop: &Desktop) -> Result<Vec<VoiceMaster>> {
    let mut masters = Vec::new();
    for item in fs::read_dir(desktop.voices_dir()?)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if Uuid::parse_str(&name).is_err() || !item.file_type()?.is_dir() {
            continue;
        }
        let directory = item.path();
        if !directory.join("master.json").is_file() {
            continue;
        }
        if !directory.join("master.wav").try_exists()? {
            // Keep the remaining choices accessible so this link can be replaced.
            eprintln!("Voice Master {name} is missing master.wav");
            continue;
        }
        let metadata = desktop.file(directory.join("master.json"))?;
        let mut voice: VoiceMaster =
            serde_json::from_str(&ingod_process::read_text(&metadata, 24_000)?)?;
        ensure!(voice.id == name, "Invalid Voice Master ID");
        voice.file = desktop
            .file(directory.join("master.wav"))?
            .to_string_lossy()
            .into_owned();
        let made = fs::metadata(&metadata)
            .and_then(|m| m.created().or_else(|_| m.modified()))
            .ok();
        masters.push((made, voice));
    }
    Ok(number_versions(masters, |voice| voice.name.as_str(), |voice, n| voice.version = n))
}

/// Things with the same name (case and spaces ignored) are versions of one another: the oldest is v1.
/// Returns them by name, newest version first.
pub(crate) fn number_versions<T, K: Ord + Copy>(
    mut items: Vec<(K, T)>,
    name: impl Fn(&T) -> &str,
    set: impl Fn(&mut T, u32),
) -> Vec<T> {
    let key = |item: &T| name(item).trim().to_lowercase();
    items.sort_by(|(a_time, a), (b_time, b)| key(a).cmp(&key(b)).then(a_time.cmp(b_time)));
    let mut numbered: Vec<(String, u32, T)> = Vec::with_capacity(items.len());
    for (_, mut item) in items {
        let this = key(&item);
        let n = match numbered.last() {
            Some((last, n, _)) if *last == this => n + 1,
            _ => 1,
        };
        set(&mut item, n);
        numbered.push((this, n, item));
    }
    numbered.sort_by(|(a, an, _), (b, bn, _)| a.cmp(b).then(bn.cmp(an)));
    numbered.into_iter().map(|(_, _, item)| item).collect()
}

/// Rename a character voice. Its other versions keep their own names.
pub fn rename_master(desktop: &Desktop, id: &str, name: &str) -> Result<()> {
    let _task = desktop.task()?;
    let _speech = speech_lock(desktop)?;
    let name = checked_text(name, 100)?;
    let root = desktop.voices_dir()?;
    let directory = voice_master_dir(&root, id)?;
    let metadata = desktop.file(directory.join("master.json"))?;
    let mut voice: VoiceMaster = serde_json::from_str(&ingod_process::read_text(&metadata, 24_000)?)?;
    ensure!(voice.id == id, "Invalid Voice Master ID");
    voice.name = name.to_owned();
    voice.version = 0;
    let pending = directory.join("master.tmp");
    fs::write(&pending, serde_json::to_vec_pretty(&voice)?)?;
    fs::rename(pending, directory.join("master.json"))?;
    Ok(())
}

#[tauri::command]
pub async fn rename_voice_master(desktop: State<'_, Desktop>, id: String, name: String) -> Result<(), String> {
    let desktop = desktop.inner().clone();
    blocking(move || rename_master(&desktop, &id, &name)).await
}

/// Names given to spoken lines in Folder Output, by file name.
fn made_names(desktop: &Desktop) -> Result<BTreeMap<String, String>> {
    let path = desktop.voices_dir()?.join("made.json");
    if !path.is_file() {
        return Ok(BTreeMap::new());
    }
    Ok(serde_json::from_str(&ingod_process::read_text(&path, 4 * 1024 * 1024)?).unwrap_or_default())
}

fn name_made(desktop: &Desktop, file: &str, name: &str) -> Result<()> {
    let root = desktop.voices_dir()?;
    let mut names = made_names(desktop)?;
    names.insert(file.to_owned(), name.to_owned());
    let pending = root.join("made.tmp");
    fs::write(&pending, serde_json::to_vec_pretty(&names)?)?;
    fs::rename(pending, root.join("made.json"))?;
    Ok(())
}

#[tauri::command]
pub async fn rename_voice_output(desktop: State<'_, Desktop>, file: String, name: String) -> Result<(), String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let _task = desktop.task()?;
        let _speech = speech_lock(&desktop)?;
        let root = desktop.voice_lines_dir()?;
        voice_output(&root, &file)?;
        name_made(&desktop, &file, checked_text(&name, 100)?)
    })
    .await
}

pub fn clone_voice(
    desktop: &Desktop,
    master: &str,
    text: &str,
    device: SpeechDevice,
) -> Result<String> {
    let _task = desktop.task()?;
    let speech = speech_lock(desktop)?;
    clone_locked(desktop, &speech, master, text, device)
}

pub(crate) fn clone_locked(
    desktop: &Desktop,
    _speech_guard: &File,
    master: &str,
    text: &str,
    device: SpeechDevice,
) -> Result<String> {
    let text = checked_text(text, 1800)?;
    let id = Uuid::parse_str(master)?.to_string();
    let directory = desktop.voices_dir()?.join(id);
    desktop.file(directory.join("master.json"))?;
    let source = desktop.file(directory.join("master.wav"))?;
    let settings = desktop.settings()?;
    let work = run(
        desktop,
        &settings,
        Pack::VoxCpm,
        device,
        json!({"action":"synthesize","style":"","text":text,"reference":source}),
    )?;
    let file = desktop.write_into(&desktop.voice_lines_dir()?, &work.path().join("speech.wav"), "voice")?;
    // A line is named after the voice that spoke it, so lines of one voice count up as versions.
    let master: VoiceMaster = serde_json::from_str(&ingod_process::read_text(
        &desktop.file(directory.join("master.json"))?,
        24_000,
    )?)?;
    if let Some(name) = file.file_name().and_then(|n| n.to_str()) {
        name_made(desktop, name, &master.name)?;
    }
    Ok(file.to_string_lossy().into_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum VoiceOutputKind {
    Voice,
    VoiceMaster,
}

#[derive(Serialize)]
pub struct VoiceOutput {
    name: String,
    file: String,
    kind: VoiceOutputKind,
    /// The name the person gave it, or the voice that made it.
    label: String,
    version: u32,
}

fn is_voice_id(value: &str) -> bool {
    Uuid::parse_str(value).is_ok_and(|id| {
        id.get_version_num() == 4 && id.get_variant() == Variant::RFC4122 && id.to_string() == value
    })
}

fn output_kind(name: &str) -> Option<VoiceOutputKind> {
    let stem = name.strip_suffix(".wav")?;
    if let Some(id) = stem.strip_prefix("voice-master-") {
        return is_voice_id(id).then_some(VoiceOutputKind::VoiceMaster);
    }
    is_voice_id(stem.strip_prefix("voice-")?).then_some(VoiceOutputKind::Voice)
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn direct_child(root: &Path, path: &Path, directory: bool) -> Result<PathBuf> {
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        !is_link(&metadata)
            && if directory {
                metadata.is_dir()
            } else {
                metadata.is_file()
            },
        "Choose a regular file or folder managed by INGODVDO"
    );
    let real = dunce::canonicalize(path)?;
    ensure!(
        real.parent() == Some(root) && real.file_name() == path.file_name(),
        "The file or folder must be inside its original location"
    );
    Ok(real)
}

fn verify_wav(path: &Path) -> Result<()> {
    let mut source = File::open(path)?;
    let mut header = [0; 12];
    source
        .read_exact(&mut header)
        .context("Incomplete WAV audio")?;
    let chunk_bytes = u32::from_le_bytes(header[4..8].try_into().unwrap());
    ensure!(
        &header[..4] == b"RIFF"
            && &header[8..] == b"WAVE"
            && chunk_bytes >= 36
            && source.metadata()?.len() == u64::from(chunk_bytes) + 8,
        "Choose a valid WAV file created by INGODVDO"
    );
    Ok(())
}

fn voice_output(root: &Path, file: &str) -> Result<(PathBuf, VoiceOutputKind)> {
    let requested = Path::new(file);
    let name = requested
        .file_name()
        .and_then(|name| name.to_str())
        .context("Choose a voice file")?;
    let kind = output_kind(name).context("Choose a WAV file created by INGODVDO")?;
    let path = root.join(name);
    ensure!(
        requested == path || requested == Path::new(name),
        "The voice file must be in the current Folder Output"
    );
    let path = direct_child(root, &path, false)?;
    verify_wav(&path)?;
    Ok((path, kind))
}

pub(crate) fn voice_master_dir(root: &Path, id: &str) -> Result<PathBuf> {
    ensure!(is_voice_id(id), "Invalid Voice Master ID");
    let directory = direct_child(root, &root.join(id), true)?;
    let metadata = direct_child(&directory, &directory.join("master.json"), false)?;
    let wav = direct_child(&directory, &directory.join("master.wav"), false)?;
    for entry in fs::read_dir(&directory)? {
        let name = entry?.file_name();
        ensure!(
            name == "master.json" || name == "master.wav",
            "Voice Master folder contains other files"
        );
    }
    let master: VoiceMaster = serde_json::from_str(&ingod_process::read_text(&metadata, 24_000)?)?;
    ensure!(master.id == id, "Invalid Voice Master ID");
    verify_wav(&wav)?;
    Ok(directory)
}

fn move_voice_to_recovery(root: &Path, source: &Path) -> Result<PathBuf> {
    ensure!(
        source.parent() == Some(root),
        "The voice item must be inside its original location"
    );
    let recovery = root.join(".ingodvdo-voice-recovery");
    match fs::create_dir(&recovery) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error).context("Could not create the voice recovery folder"),
    }
    let recovery = direct_child(root, &recovery, true)?;
    let operation = recovery.join(Uuid::new_v4().to_string());
    fs::create_dir(&operation)?;
    let destination = operation.join(source.file_name().context("Missing voice item name")?);
    if let Err(error) = fs::rename(source, &destination) {
        let _ = fs::remove_dir(&operation);
        return Err(error).context("Could not move the voice item to the recovery folder");
    }
    Ok(destination)
}

#[tauri::command]
pub async fn voice_outputs(
    desktop: State<'_, Desktop>,
    app: AppHandle,
) -> Result<Vec<VoiceOutput>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let root = desktop.voice_lines_dir()?;
        let names = made_names(&desktop)?;
        let masters = list_masters(&desktop).unwrap_or_default();
        let mut outputs = Vec::new();
        for item in fs::read_dir(&root)? {
            let item = item?;
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            let Ok((path, kind)) = voice_output(&root, &name) else {
                continue;
            };
            app.asset_protocol_scope().allow_file(&path)?;
            let modified = item
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok();
            let file = path.to_string_lossy().into_owned();
            let label = names
                .get(&name)
                .cloned()
                .or_else(|| {
                    masters
                        .iter()
                        .find(|m| m.output == file || name.contains(&m.id))
                        .map(|m| m.name.clone())
                })
                .unwrap_or_else(|| name.trim_end_matches(".wav").to_owned());
            outputs.push((
                modified,
                VoiceOutput { name, file, kind, label, version: 0 },
            ));
        }
        Ok(number_versions(outputs, |o| o.label.as_str(), |o, n| o.version = n))
    })
    .await
}

#[tauri::command]
pub async fn delete_voice_output(desktop: State<'_, Desktop>, file: String) -> Result<(), String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let _task = desktop.task()?;
        let _speech = speech_lock(&desktop)?;
        let root = desktop.voice_lines_dir()?;
        let (path, _) = voice_output(&root, &file)?;
        move_voice_to_recovery(&root, &path)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn delete_voice_master(desktop: State<'_, Desktop>, id: String) -> Result<(), String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let _task = desktop.task()?;
        let _speech = speech_lock(&desktop)?;
        let root = desktop.voices_dir()?;
        ensure!(
            root == desktop.voices_dir()?,
            "Voice Master folder is not in its original location"
        );
        let directory = voice_master_dir(&root, &id)?;
        crate::character_voice::ensure_unused(&desktop, &id)?;
        move_voice_to_recovery(&root, &directory)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn speech_transcribe(
    desktop: State<'_, Desktop>,
    app: AppHandle,
    file: String,
    language: Option<String>,
) -> Result<Transcript, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let result = transcribe(&desktop, &file, language)?;
        app.asset_protocol_scope().allow_file(&result.subtitle)?;
        Ok(result)
    })
    .await
}

#[tauri::command]
pub fn voice_masters(desktop: State<'_, Desktop>) -> Result<Vec<VoiceMaster>, String> {
    reply(list_masters(&desktop))
}

#[tauri::command]
pub async fn voice_create_master(
    desktop: State<'_, Desktop>,
    app: AppHandle,
    name: String,
    style: String,
    text: String,
    device: Option<SpeechDevice>,
) -> Result<VoiceMaster, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let master = create_master(&desktop, &name, &style, &text, device.unwrap_or_default())?;
        app.asset_protocol_scope().allow_file(&master.output)?;
        Ok(master)
    })
    .await
}

#[tauri::command]
pub async fn voice_clone(
    desktop: State<'_, Desktop>,
    app: AppHandle,
    master: String,
    text: String,
    device: Option<SpeechDevice>,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let file = clone_voice(&desktop, &master, &text, device.unwrap_or_default())?;
        app.asset_protocol_scope().allow_file(&file)?;
        Ok(file)
    })
    .await
}

#[cfg(test)]
mod tests {

    #[test]
    fn same_names_count_up_as_versions_newest_first() {
        let items = vec![(3, "Ton".to_owned()), (1, "ton ".to_owned()), (2, "Mali".to_owned()), (5, "TON".to_owned())];
        let mut versions = Vec::new();
        let out = super::number_versions(items, |s| s.as_str(), |_, _| ());
        assert_eq!(out, vec!["Mali", "TON", "Ton", "ton "]);
        let items = vec![(3, ("Ton", 0)), (1, ("ton ", 0)), (5, ("TON", 0))];
        for (name, n) in super::number_versions(items, |s| s.0, |s, n| s.1 = n) {
            versions.push((name, n));
        }
        assert_eq!(versions, vec![("TON", 3), ("Ton", 2), ("ton ", 1)]);
    }
    use super::*;

    const TEST_ID: &str = "1b25ff3f-78ac-4670-b6e2-1ef5e75bd1e8";
    const PCM_WAV: &[u8] = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x02\0\0\0\0\0";

    fn fixture_dir() -> PathBuf {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../.work/tests")
            .join(format!("voice-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        dunce::canonicalize(folder).unwrap()
    }

    #[test]
    fn limits_voice_output_to_the_current_folder_and_generated_wav_names() {
        let root = fixture_dir();
        let name = format!("voice-{TEST_ID}.wav");
        let path = root.join(&name);
        fs::write(&path, PCM_WAV).unwrap();
        assert_eq!(
            voice_output(&root, &name).unwrap(),
            (path.clone(), VoiceOutputKind::Voice)
        );
        assert_eq!(
            voice_output(&root, path.to_str().unwrap()).unwrap(),
            (path, VoiceOutputKind::Voice)
        );
        let outside = root.parent().unwrap().join(&name);
        assert!(voice_output(&root, outside.to_str().unwrap()).is_err());

        fs::write(root.join("personal-recording.wav"), PCM_WAV).unwrap();
        assert!(voice_output(&root, "personal-recording.wav").is_err());
        let not_wav = format!("voice-master-{TEST_ID}.wav");
        fs::write(root.join(&not_wav), b"unrelated bytes").unwrap();
        assert!(voice_output(&root, &not_wav).is_err());
        fs::write(root.join(&not_wav), PCM_WAV).unwrap();
        assert_eq!(
            voice_output(&root, &not_wav).unwrap().1,
            VoiceOutputKind::VoiceMaster
        );
        assert!(!is_voice_id(&TEST_ID.to_uppercase()));
        assert!(!is_voice_id("00000000-0000-0000-0000-000000000000"));
    }

    #[test]
    fn verifies_managed_master_pair_and_preserves_other_files() {
        let root = fixture_dir();
        let directory = root.join(TEST_ID);
        fs::create_dir(&directory).unwrap();
        let wav = directory.join("master.wav");
        fs::write(&wav, PCM_WAV).unwrap();
        let master = VoiceMaster {
            id: TEST_ID.to_owned(),
            name: "Fixture master".to_owned(),
            text: "Fixture audio".to_owned(),
            file: wav.to_string_lossy().into_owned(),
            output: "unrelated.wav".to_owned(),
            version: 0,
        };
        fs::write(
            directory.join("master.json"),
            serde_json::to_vec(&master).unwrap(),
        )
        .unwrap();
        assert_eq!(voice_master_dir(&root, TEST_ID).unwrap(), directory);
        let unrelated = directory.join("unrelated.wav");
        fs::write(&unrelated, PCM_WAV).unwrap();
        assert!(voice_master_dir(&root, TEST_ID).is_err());
        assert!(unrelated.is_file());
        let recording = root.join("personal.wav");
        fs::rename(&unrelated, &recording).unwrap();
        let recovered =
            move_voice_to_recovery(&root, &voice_master_dir(&root, TEST_ID).unwrap()).unwrap();
        assert!(!directory.exists());
        assert!(recovered.join("master.json").is_file());
        assert_eq!(fs::read(recovered.join("master.wav")).unwrap(), PCM_WAV);
        assert_eq!(fs::read(recording).unwrap(), PCM_WAV);
    }

    #[test]
    fn moves_generated_voice_without_removing_neighboring_recordings() {
        let root = fixture_dir();
        let filename = format!("voice-{TEST_ID}.wav");
        let original = root.join(&filename);
        let recording = root.join("personal.wav");
        fs::write(&original, PCM_WAV).unwrap();
        fs::write(&recording, PCM_WAV).unwrap();
        let (target, _) = voice_output(&root, &filename).unwrap();
        let recovery = move_voice_to_recovery(&root, &target).unwrap();
        assert!(!original.exists());
        assert!(recovery.starts_with(root.join(".ingodvdo-voice-recovery")));
        assert_eq!(fs::read(recovery).unwrap(), PCM_WAV);
        assert_eq!(fs::read(recording).unwrap(), PCM_WAV);
    }
}
