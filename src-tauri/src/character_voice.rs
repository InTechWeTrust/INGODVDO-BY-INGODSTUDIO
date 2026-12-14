// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands::{blocking, copy_asset, reply},
    desktop::Desktop,
    speech,
};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Id, SpeechDevice};
use tauri::State;

#[tauri::command]
pub fn character_voices(desktop: State<Desktop>, series: Id) -> Result<Vec<(Id, String)>, String> {
    reply(desktop.db(|store| store.character_voices(series)))
}

#[tauri::command]
pub async fn assign_character_voice(
    desktop: State<'_, Desktop>,
    series: Id,
    asset: Id,
    master: Option<String>,
) -> Result<(), String> {
    let desktop = desktop.inner().clone();
    blocking(move || assign(&desktop, series, asset, master.as_deref())).await
}

fn assign(desktop: &Desktop, series: Id, asset: Id, master: Option<&str>) -> Result<()> {
    let _task = desktop.task()?;
    let _speech = speech::speech_lock(desktop)?;
    if let Some(master) = master {
        speech::voice_master_dir(&desktop.voices_dir()?, master)?;
    }
    desktop.db(|store| store.bind_voice(series, asset, master))
}

pub(crate) fn ensure_unused(desktop: &Desktop, master: &str) -> Result<()> {
    ensure!(
        !desktop.db(|store| store.voice_in_use(master))?,
        "ยกเลิกการผูกเสียงกับตัวละครก่อนลบ • Unlink this voice from its characters first."
    );
    Ok(())
}

#[tauri::command]
pub async fn speak_character(
    desktop: State<'_, Desktop>,
    series: Id,
    asset: Id,
    master: String,
    text: String,
) -> Result<String, String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        produce(&desktop, series, asset, &master, |guard, id| {
            speech::clone_locked(&desktop, guard, id, &text, SpeechDevice::Cpu)
        })
    })
    .await
}

// Keep the same voice and project alive across synthesis and the managed copy.
// The returned path is under the existing assets/ scope, independent of Output.
fn produce(
    desktop: &Desktop,
    series: Id,
    asset: Id,
    expected: &str,
    synthesize: impl FnOnce(&std::fs::File, &str) -> Result<String>,
) -> Result<String> {
    let _task = desktop.task()?;
    let _media = crate::deletion::media_guard(&desktop.root, true)?;
    let guard = speech::speech_lock(desktop)?;
    let (title, master) = desktop.db(|s| s.character_voice(series, asset))?;
    ensure!(
        master == expected,
        "Voice changed. Reopen the character and try again."
    );
    speech::voice_master_dir(&desktop.voices_dir()?, &master)?;
    let output = synthesize(&guard, &master)?;
    let name = format!("{} · WAV", title.chars().take(153).collect::<String>());
    let id = copy_asset(desktop, series, &name, "media", &output).with_context(|| {
        format!("Could not add the voice to this project. Saved WAV at {output}")
    })?;
    desktop
        .db(|store| store.assets(series))?
        .into_iter()
        .find(|item| item.id == id)
        .map(|item| item.path)
        .context("Saved audio is no longer available")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ingod_contracts::VoiceMaster;
    use std::fs;

    const MASTER: &str = "1b25ff3f-78ac-4670-b6e2-1ef5e75bd1e8";
    const WAV: &[u8] = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x02\0\0\0\0\0";

    #[test]
    fn manages_project_voice_without_inference() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let desktop = Desktop::open(dir.path().to_owned())?;
        let project = desktop.db(|s| s.create_series("Example", ""))?;
        let actor = desktop.db(|s| s.add_asset(project, "A", "character", "a.png"))?;
        assert!(assign(&desktop, project, actor, Some(MASTER)).is_err());
        let folder = desktop.voices_dir()?.join(MASTER);
        fs::create_dir(&folder)?;
        let master = VoiceMaster {
            id: MASTER.into(),
            name: "First".into(),
            text: "Test".into(),
            file: "master.wav".into(),
            output: String::new(),
            version: 0,
        };
        fs::write(folder.join("master.json"), serde_json::to_vec(&master)?)?;
        fs::write(folder.join("master.wav"), WAV)?;
        assign(&desktop, project, actor, Some(MASTER))?;
        assert!(ensure_unused(&desktop, MASTER).is_err());
        assert!(
            produce(&desktop, project, actor, "wrong", |_, _| panic!(
                "stale binding"
            ))
            .is_err()
        );
        let wav = dir.path().join("line.wav");
        fs::write(&wav, WAV)?;
        let path = produce(&desktop, project, actor, MASTER, |_, id| {
            assert_eq!(id, MASTER);
            Ok(wav.to_string_lossy().into_owned())
        })?;
        assert_ne!(std::path::Path::new(&path), wav);
        assert_eq!(fs::read(&path)?, WAV);
        assert!(
            desktop
                .db(|s| s.assets(project))?
                .iter()
                .any(|a| a.path == path && a.kind == "media")
        );
        fs::remove_file(folder.join("master.wav"))?;
        assert!(speech::list_masters(&desktop)?.is_empty());
        assert!(
            produce(&desktop, project, actor, MASTER, |_, _| panic!(
                "missing master"
            ))
            .is_err()
        );
        assign(&desktop, project, actor, None)?;
        ensure_unused(&desktop, MASTER)?;
        Ok(())
    }
}
