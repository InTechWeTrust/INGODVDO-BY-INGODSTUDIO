// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Models the person downloads from each model's own page and drops, as they are, at the top of
//! the Models folder. The app never downloads a model: each scan moves every file it recognises
//! (by name and size, small files also by SHA-256) into the place the app reads it from, and
//! leaves everything else alone.

use crate::install_extras::{self as extras, Pinned};
use anyhow::Result;
use ingod_contracts::{ModelKind, Settings, SoundModel};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

/// Files up to this size are also checked by SHA-256 (their names, such as `config.json` or
/// `LICENSE`, are not unique); larger ones by name and size.
const HASHED_UP_TO: u64 = 64 * 1024 * 1024;

/// One file the app knows: the name it downloads under, and where it goes.
pub(crate) struct Known {
    pub name: String,
    pub bytes: u64,
    pub sha: String,
    pub target: PathBuf,
}

fn pinned(list: &[Pinned], dir: &Path) -> impl Iterator<Item = Known> {
    list.iter().filter(|file| file.name != "README.md").map(move |file| Known {
        name: file.name.rsplit('/').next().unwrap_or(file.name).to_owned(),
        bytes: file.bytes,
        sha: file.sha.to_owned(),
        target: dir.join(file.name),
    })
}

/// Every model file the app can place, with where it belongs under these settings.
pub(crate) fn known(settings: &Settings) -> Result<Vec<Known>> {
    let diffusion = settings.model_dir(ModelKind::Diffusion);
    let mut list: Vec<Known> = ingod_tela::catalogue()?
        .into_iter()
        .map(|file| Known {
            target: diffusion.join(&file.folder).join(&file.name),
            name: file.name,
            bytes: file.bytes,
            sha: file.sha256,
        })
        .collect();
    list.extend(pinned(&[extras::TAEH3], &diffusion.join(extras::TAEH3_FOLDER)));
    let asr = settings.model_dir(ModelKind::Asr);
    list.extend(pinned(&extras::WHISPER, &asr.join(SoundModel::Asr.name())));
    list.extend(pinned(&extras::OPENTHAI, &asr.join(SoundModel::ThaiAsr.name())));
    list.extend(pinned(&[extras::VOXCPM], &settings.model_dir(ModelKind::Tts).join("VoxCPM2")));
    let drama = crate::speech::drama::folder(settings);
    list.extend(pinned(&[extras::DRAMA_ANYGPU, extras::DRAMA_MAX], &drama));
    list.push(Known {
        name: crate::basalt_install::MODEL_NAME.into(),
        bytes: crate::basalt_install::MODEL_BYTES,
        sha: crate::basalt_install::SHA.into(),
        target: crate::basalt_install::default_model_path(&settings.model_dir(ModelKind::Llm)),
    });
    // MoveNet downloads as Xenova's `model.onnx`; its size and SHA-256 tell it apart.
    if let Ok(target) = crate::control_maps::pose_file(settings) {
        list.push(Known {
            name: "model.onnx".into(),
            bytes: ingod_media::MOVE_BYTES,
            sha: ingod_media::MOVE_SHA.into(),
            target,
        });
    }
    Ok(list)
}

fn sha256(path: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

/// What one scan did with the files at the top of the Models folder.
#[derive(Default)]
pub(crate) struct Intake {
    /// "name → place" for each file moved.
    pub moved: Vec<String>,
    /// Files with a known name that could not be placed, and why.
    pub problems: Vec<String>,
    /// Names the app knows (placed or not), so they are not offered for "Other".
    pub claimed: Vec<String>,
}

/// Move every recognised file at the top of `root` into its place. A file is never replaced, and
/// one that does not match stays where it is with a note.
pub(crate) fn intake(settings: &Settings, root: &Path) -> Result<Intake> {
    let known = known(settings)?;
    let mut report = Intake::default();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !meta.is_file() || name.starts_with('.') {
            continue;
        }
        let named: Vec<&Known> = known.iter().filter(|file| file.name.eq_ignore_ascii_case(&name)).collect();
        if named.is_empty() {
            continue;
        }
        report.claimed.push(name.clone());
        let path = entry.path();
        let sized: Vec<&&Known> = named.iter().filter(|file| file.bytes == meta.len()).collect();
        let found = if sized.iter().any(|file| file.bytes <= HASHED_UP_TO) {
            let digest = sha256(&path)?;
            sized.into_iter().find(|file| file.sha.eq_ignore_ascii_case(&digest))
        } else {
            sized.into_iter().next()
        };
        let Some(file) = found else {
            report.problems.push(format!(
                "{name}: ขนาดหรือเนื้อไฟล์ไม่ตรงกับไฟล์ต้นฉบับ อาจโหลดไม่ครบ ลองโหลดใหม่ · size or content does not match; download it again"
            ));
            continue;
        };
        if file.target.exists() {
            report.problems.push(format!(
                "{name}: มีไฟล์นี้อยู่แล้วที่ {} ลบไฟล์ที่ซ้ำได้ · already in place",
                file.target.display()
            ));
            continue;
        }
        let place = file.target.parent().unwrap_or(root);
        let moved = fs::create_dir_all(place).and_then(|_| fs::rename(&path, &file.target));
        match moved {
            Ok(()) => report.moved.push(format!("{name} → {}", place.display())),
            Err(error) => report.problems.push(format!(
                "{name}: ย้ายไป {} ไม่ได้ ({error}) ย้ายเองได้ · move it there yourself",
                place.display()
            )),
        }
    }
    report.moved.sort();
    report.problems.sort();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(root: &Path) -> Settings {
        Settings { model_root: root.to_string_lossy().into_owned(), ..Settings::default() }
    }

    #[test]
    fn dropped_files_move_into_place_and_others_stay() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dunce::canonicalize(dir.path())?;
        let settings = settings(&root);
        let known = known(&settings)?;
        // A large file is placed by name and size (a sparse file of the catalogue size).
        let vae = known
            .iter()
            .find(|file| file.name == "minimax_h3_audio_vae_fp32.safetensors")
            .expect("catalogue has the audio VAE");
        File::create(root.join(&vae.name))?.set_len(vae.bytes)?;
        File::create(root.join("minimax_h3_video_vae_int8_convrot.safetensors"))?.set_len(5)?;
        fs::write(root.join("config.json"), b"{}")?;
        fs::write(root.join("notes.txt"), b"mine")?;
        let report = intake(&settings, &root)?;
        assert_eq!(report.moved.len(), 1, "{:?}", report.moved);
        assert!(vae.target.is_file() && !root.join(&vae.name).exists());
        assert!(vae.target.starts_with(root.join("Diffusion").join("vae")));
        // Wrong size, and a generic name whose SHA-256 does not match: both stay, with a note.
        assert!(root.join("minimax_h3_video_vae_int8_convrot.safetensors").is_file());
        assert!(root.join("config.json").is_file() && root.join("notes.txt").is_file());
        assert_eq!(report.problems.len(), 2, "{:?}", report.problems);
        assert!(!report.claimed.contains(&"notes.txt".to_owned()));
        // A second copy never replaces the first.
        File::create(root.join(&vae.name))?.set_len(vae.bytes)?;
        let again = intake(&settings, &root)?;
        assert!(again.moved.is_empty() && root.join(&vae.name).is_file());
        Ok(())
    }

    #[test]
    fn every_known_file_has_a_unique_place() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let known = known(&settings(dir.path()))?;
        let mut targets: Vec<_> = known.iter().map(|file| file.target.clone()).collect();
        targets.sort();
        targets.dedup();
        assert_eq!(targets.len(), known.len());
        assert!(known.iter().all(|file| file.bytes > 0 && file.sha.len() == 64));
        Ok(())
    }
}
