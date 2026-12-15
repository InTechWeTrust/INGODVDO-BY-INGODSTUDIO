// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The Models folder: one folder per kind of model, and one way to find each sound model.
//! Order for a sound model: the path set in Settings, its environment variable, its kind folder.

use crate::{
    commands::{blocking, reply},
    desktop::Desktop,
};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{ModelKind, ModelSource, Settings, SoundModel, SoundModelStatus};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};
use tauri::State;

const STEMS_BYTES: u64 = 149_188_142;
const STEMS_SHA: &str = "319b6293f007e27b43026953ef80d88bb000cf52bbc5ffc382683c97445171e4";
const QWEN_PACK: &str = "Qwen4-35B-A3B-NVFP4-Basalt";

/// Make every kind folder in a Models folder that exists. Nothing else is touched.
pub fn ensure_layout(root: &Path, diffusion_elsewhere: bool) -> Result<()> {
    ensure!(root.is_dir(), "Models folder not found: {}", root.display());
    // Other is made when something is sorted into it; Diffusion is not made when the Tela models
    // live in a folder of their own.
    for kind in ModelKind::ALL {
        if kind == ModelKind::Other || (kind == ModelKind::Diffusion && diffusion_elsewhere) {
            continue;
        }
        let dir = root.join(kind.folder());
        if !dir.is_dir() {
            fs::create_dir(&dir).with_context(|| format!("Create {}", dir.display()))?;
        }
    }
    Ok(())
}

/// Which kind folder an item found at the top of the Models folder belongs in.
pub fn kind_for(name: &str) -> ModelKind {
    let lower = name.to_ascii_lowercase();
    if ingod_tela::MODEL_FOLDERS.contains(&lower.as_str()) || lower == "control_preprocessors" {
        ModelKind::Diffusion
    } else if lower.starts_with(&QWEN_PACK.to_ascii_lowercase()) || lower.ends_with(".basalt") {
        ModelKind::Llm
    } else if lower.contains("whisper") {
        ModelKind::Asr
    } else if lower.starts_with("voxcpm") {
        ModelKind::Tts
    } else if lower.starts_with("bandit") {
        ModelKind::Audio
    } else {
        ModelKind::Other
    }
}

/// Items at the top of the Models folder that are not a kind folder, with the kind folder each
/// would move into. Hidden files and the app's lock file are left out.
pub fn unsorted(root: &Path) -> Result<Vec<(String, ModelKind)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || ModelKind::from_folder(&name).is_some() {
            continue;
        }
        found.push((name.clone(), kind_for(&name)));
    }
    found.sort();
    Ok(found)
}

/// Move the named top-level items into their kind folders. Only names `unsorted` lists move, and
/// an item never replaces one already there.
pub fn tidy(root: &Path, names: &[String]) -> Result<Vec<String>> {
    ensure!(root.is_dir(), "Models folder not found: {}", root.display());
    let listed = unsorted(root)?;
    let mut moved = Vec::new();
    for name in names {
        let Some((_, kind)) = listed.iter().find(|(item, _)| item == name) else {
            bail!("{name} is not an unsorted item of the Models folder");
        };
        let target = root.join(kind.folder()).join(name);
        ensure!(
            !target.exists(),
            "{} already has {name}; move it yourself",
            kind.folder()
        );
        fs::create_dir_all(root.join(kind.folder()))?;
        fs::rename(root.join(name), &target)
            .with_context(|| format!("Move {name} into {}", kind.folder()))?;
        moved.push(format!("{name} → {}", kind.folder()));
    }
    Ok(moved)
}

fn candidates(settings: &Settings, model: SoundModel) -> Vec<(ModelSource, PathBuf)> {
    let set = match model {
        SoundModel::Asr => &settings.speech.asr_model,
        SoundModel::ThaiAsr => &settings.speech.thai_asr_model,
        SoundModel::Tts => &settings.speech.tts_model,
        SoundModel::Stems => &settings.speech.stems_model,
    };
    let mut list = Vec::new();
    if !set.trim().is_empty() {
        list.push((ModelSource::Setting, PathBuf::from(set.trim())));
    }
    if let Some(value) = std::env::var_os(model.env()).filter(|v| !v.is_empty()) {
        list.push((ModelSource::Env, PathBuf::from(value)));
    }
    let kind = settings.model_dir(model.kind());
    if !model.is_folder() {
        // A file model may also sit in a folder of its own name: Audio\bandit-v2-multi\bandit-v2-multi.onnx.
        let stem = Path::new(model.name()).file_stem().unwrap_or_default();
        list.push((ModelSource::Models, kind.join(stem).join(model.name())));
    }
    list.push((ModelSource::Models, kind.join(model.name())));
    // Last: the copy the installer ships beside the program (bundled\bandit-v2-multi.onnx).
    if let Some(dir) = bundled_dir() {
        list.push((ModelSource::Bundled, dir.join(model.name())));
    }
    list
}

/// `bundled\` beside ingodvdo.exe: where the installer puts the models that come with the program.
pub fn bundled_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|dir| dir.join("bundled"))
}

fn present(path: &Path, model: SoundModel) -> bool {
    path.is_absolute()
        && if model.is_folder() {
            path.is_dir()
        } else {
            path.is_file()
        }
}

/// The first place that has the model, or its kind folder when none has it.
pub fn locate(settings: &Settings, model: SoundModel) -> (ModelSource, PathBuf, bool) {
    let list = candidates(settings, model);
    list.iter()
        .find(|(_, path)| present(path, model))
        .map(|(source, path)| (*source, path.clone(), true))
        .unwrap_or_else(|| {
            let (source, path) = list
                .iter()
                .rev()
                .find(|(source, _)| *source == ModelSource::Models)
                .cloned()
                .expect("the Models folder is always listed");
            (source, path, false)
        })
}

pub fn verify(model: SoundModel, path: &Path) -> Result<()> {
    match model {
        SoundModel::Stems => verify_stems(path),
        SoundModel::Asr => ingod_asr::whisper::ready(path).then_some(()).context(
            "whisper-large-v3-onnx is missing onnx\\encoder_model_int8.onnx, onnx\\decoder_model_merged_int8.onnx, vocab.json, added_tokens.json or config.json",
        ),
        SoundModel::ThaiAsr => ingod_asr::openthai::ready(path).then_some(()).context(
            "OpenThai2.1-ASR-Edge-20261205 is missing onnx\\encoder.onnx, decoder_joint.onnx, frontend.npz, meta.json or tokenizer.model",
        ),
        SoundModel::Tts => crate::speech::Pack::VoxCpm
            .weights(path)
            .map(|_| ())
            .context("VoxCPM2 is missing voxcpm2-q8_0.gguf or runtime\\audiocpp_server.exe; install it from the model checklist"),
    }
}

pub fn verify_stems(path: &Path) -> Result<()> {
    let mut file = File::open(path).context("Select bandit-v2-multi.onnx")?;
    ensure!(
        file.metadata()?.len() == STEMS_BYTES,
        "Unexpected Bandit v2 multi model size"
    );
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash)?;
    ensure!(
        format!("{:x}", hash.finalize()) == STEMS_SHA,
        "Unexpected Bandit v2 multi model SHA-256"
    );
    Ok(())
}

pub fn status(settings: &Settings, model: SoundModel) -> SoundModelStatus {
    let looked = candidates(settings, model)
        .into_iter()
        .map(|(source, path)| format!("{source:?}: {}", path.display()))
        .collect();
    let (source, path, found) = locate(settings, model);
    let problem = if found {
        verify(model, &path).err().map(|e| format!("{e:#}")).unwrap_or_default()
    } else {
        format!("{} not found", model.name())
    };
    SoundModelStatus {
        model,
        kind: model.kind(),
        name: model.name().into(),
        path: path.to_string_lossy().into_owned(),
        source,
        found,
        ready: found && problem.is_empty(),
        looked,
        problem,
    }
}

/// A model that is ready to use, or a message that says where the app looked.
pub fn ready(settings: &Settings, model: SoundModel) -> Result<PathBuf> {
    let state = status(settings, model);
    ensure!(
        state.ready,
        "{} · {}. Looked in: {}. Choose the file in Sound library or Settings.",
        model.name(),
        state.problem,
        state.looked.join(" → ")
    );
    Ok(PathBuf::from(state.path))
}

/// Copy a model file the user picked into its kind folder after checking it. Only single-file
/// models are copied; a folder model stays where it is and its path goes in Settings.
pub fn adopt(settings: &Settings, model: SoundModel, file: &str) -> Result<SoundModelStatus> {
    ensure!(
        !model.is_folder(),
        "Set the {} folder in Settings; folders are not copied",
        model.name()
    );
    let source = ingod_tela::selected_file(file, model.name())?;
    verify(model, &source)?;
    let root = ingod_tela::isolated_root(&settings.model_root)?;
    ensure_layout(&root, settings.diffusion_elsewhere())?;
    let target = root.join(model.kind().folder()).join(model.name());
    if target.exists() {
        if dunce::canonicalize(&target)? != source {
            verify(model, &target).with_context(|| {
                format!("{} already holds a different file; remove it first", target.display())
            })?;
        }
    } else {
        let part = target.with_extension("part");
        // On the same drive the model is linked, not copied: one file, no extra space.
        if fs::hard_link(&source, &part).is_err() {
            fs::copy(&source, &part).with_context(|| format!("Copy into {}", target.display()))?;
        }
        verify(model, &part).inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })?;
        fs::rename(&part, &target)?;
    }
    let mut settings = settings.clone();
    if !settings.speech.stems_model.trim().is_empty() {
        settings.speech.stems_model.clear();
    }
    Ok(status(&settings, model))
}

#[tauri::command]
pub async fn sound_models(desktop: State<'_, Desktop>) -> Result<Vec<SoundModelStatus>, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let settings = desktop.settings()?;
        Ok(SoundModel::ALL.map(|model| status(&settings, model)).to_vec())
    })
    .await
}

#[tauri::command]
pub async fn sound_model_adopt(
    desktop: State<'_, Desktop>,
    model: SoundModel,
    file: String,
) -> Result<SoundModelStatus, String> {
    let desktop = desktop.inner().clone();
    blocking(move || adopt_saved(&desktop, model, &file)).await
}

/// Adopt, then clear a Settings path that pointed elsewhere so the Models copy is the one used.
pub fn adopt_saved(desktop: &Desktop, model: SoundModel, file: &str) -> Result<SoundModelStatus> {
    let _task = desktop.task()?;
    let settings = desktop.settings()?;
    let state = adopt(&settings, model, file)?;
    if model == SoundModel::Stems && !settings.speech.stems_model.trim().is_empty() {
        desktop.db(|store| {
            let mut saved = store.settings()?;
            saved.speech.stems_model.clear();
            store.save_settings(&saved)
        })?;
    }
    Ok(state)
}

#[tauri::command]
pub fn models_tidy(desktop: State<'_, Desktop>, root: String, names: Vec<String>) -> Result<Vec<String>, String> {
    reply((|| {
        let _idle = desktop.idle()?;
        ensure!(
            ingod_tela::isolated_root(&desktop.settings()?.model_root)? == ingod_tela::isolated_root(&root)?,
            "Save the Models folder before sorting it"
        );
        tidy(&ingod_tela::isolated_root(&root)?, &names)
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_sort_into_kind_folders_and_never_replace() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for folder in ["diffusion_models", "whisper-large-v3-onnx", "Qwen4-35B-A3B-NVFP4-Basalt-fde27ca", "MyStuff"] {
            fs::create_dir(root.join(folder))?;
        }
        fs::write(root.join("bandit-v2-multi.onnx"), b"x")?;
        fs::write(root.join(".ingodvdo-models.lock"), b"")?;
        ensure_layout(root, false)?;
        let items = unsorted(root)?;
        assert_eq!(items.len(), 5);
        assert!(items.contains(&("MyStuff".into(), ModelKind::Other)));
        assert!(items.contains(&("diffusion_models".into(), ModelKind::Diffusion)));
        let names: Vec<String> = items.iter().map(|(n, _)| n.clone()).collect();
        let moved = tidy(root, &names)?;
        assert_eq!(moved.len(), 5);
        assert!(root.join("Diffusion/diffusion_models").is_dir());
        assert!(root.join("LLM/Qwen4-35B-A3B-NVFP4-Basalt-fde27ca").is_dir());
        assert!(root.join("ASR/whisper-large-v3-onnx").is_dir());
        assert!(root.join("Audio/bandit-v2-multi.onnx").is_file());
        assert!(root.join("Other/MyStuff").is_dir());
        assert!(unsorted(root)?.is_empty());
        fs::create_dir(root.join("MyStuff"))?;
        assert!(tidy(root, &["MyStuff".into()]).is_err());
        assert!(tidy(root, &["../outside".into()]).is_err());
        Ok(())
    }

    #[test]
    fn sound_models_look_in_settings_then_env_then_models() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        ensure_layout(root, false)?;
        let mut settings = Settings {
            model_root: root.display().to_string(),
            ..Default::default()
        };
        let (source, path, found) = locate(&settings, SoundModel::Tts);
        assert_eq!((source, found), (ModelSource::Models, false));
        assert_eq!(path, root.join("TTS").join("VoxCPM2"));
        fs::create_dir(root.join("TTS/VoxCPM2"))?;
        assert_eq!(locate(&settings, SoundModel::Tts).0, ModelSource::Models);
        let elsewhere = root.join("Other/VoxCPM2-copy");
        fs::create_dir_all(&elsewhere)?;
        settings.speech.tts_model = elsewhere.display().to_string();
        assert_eq!(locate(&settings, SoundModel::Tts), (ModelSource::Setting, elsewhere, true));
        settings.speech.tts_model = root.join("missing").display().to_string();
        assert_eq!(locate(&settings, SoundModel::Tts).0, ModelSource::Models);
        let state = status(&settings, SoundModel::Tts);
        assert!(state.found && !state.ready && state.looked.len() >= 2);
        Ok(())
    }

    #[test]
    fn a_wrong_stems_file_is_never_copied_in() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("Models");
        fs::create_dir(&root)?;
        let picked = dir.path().join("bandit-v2-multi.onnx");
        fs::write(&picked, b"not the model")?;
        let settings = Settings {
            model_root: root.display().to_string(),
            ..Default::default()
        };
        assert!(adopt(&settings, SoundModel::Stems, &picked.to_string_lossy()).is_err());
        assert!(!root.join("Audio/bandit-v2-multi.onnx").exists());
        assert!(adopt(&settings, SoundModel::Tts, &picked.to_string_lossy()).is_err());
        Ok(())
    }

    #[test]
    fn an_existing_collection_keeps_its_own_folders() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("Models");
        let tela = dir.path().join("Vision/MiniMax-H3");
        fs::create_dir_all(root.join("Audio/bandit-v2-multi"))?;
        fs::create_dir_all(&tela)?;
        let settings = Settings {
            model_root: root.display().to_string(),
            diffusion_folder: tela.display().to_string(),
            ..Default::default()
        };
        ensure_layout(&root, settings.diffusion_elsewhere())?;
        assert!(!root.join("Diffusion").exists() && !root.join("Other").exists());
        assert!(root.join("LLM").is_dir() && root.join("ASR").is_dir());
        assert_eq!(settings.model_dir(ModelKind::Diffusion), tela);
        // A file model in a folder of its own name is found too.
        let own = root.join("Audio/bandit-v2-multi/bandit-v2-multi.onnx");
        fs::write(&own, b"x")?;
        assert_eq!(locate(&settings, SoundModel::Stems), (ModelSource::Models, own, true));
        Ok(())
    }
}
