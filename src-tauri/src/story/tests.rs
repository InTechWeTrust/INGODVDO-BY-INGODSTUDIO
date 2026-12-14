// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[test]
fn offline_to_two_turn_preview_and_explicit_commit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let project = desktop.db(|s| s.create_series("My story", ""))?;
    let draft = ingod_director::offline_episode(
        "วันฝนตก",
        "ซีน: ฟ้า\nเอกเงยหน้า\nเอก: ฝนมาแล้ว\nฟ้าเปิด",
        "เอก: เสื้อเขียว",
        5,
        true,
    )?;
    let raw = serde_json::to_string(&draft)?;
    let ep = crate::commands::import_plan_with_audio(&desktop, project, &raw, true)?;
    let shots = desktop.db(|s| s.scenes(ep))?.remove(0).shots;
    // A clip with spoken lines gets the character's voice and lip-sync (on by default).
    assert_eq!(shots[0].spec.audio, ingod_contracts::Audio::Cast);
    assert_eq!(shots[1].spec.audio, ingod_contracts::Audio::Silent);
    let ids = shots.iter().map(|s| s.id).collect::<Vec<_>>();
    let prepare = |draft: Option<StoryRevision>, request: &str, id: Id, text: &str| {
        propose(&desktop, ep, &ids, draft, request, |data| {
            assert!(!data.to_string().contains("artifact"));
            Ok(serde_json::json!({"reply":"ตกลง","changes":[{"id":id,"title":text}]}).to_string())
        })
    };
    let first = prepare(None, "เปลี่ยนชื่อ", ids[0], "ก่อนฝน")?;
    let final_draft = prepare(Some(first), "ต่ออีกคลิป", ids[1], "แดดออก")?;
    assert_eq!(final_draft.changed().count(), 2);
    assert_ne!(desktop.db(|s| s.scenes(ep))?[0].shots[0].title, "ก่อนฝน");
    let mut forged = final_draft.clone();
    forged.shots[0].seconds = 61;
    assert!(commit(&desktop, ep, &forged).is_err());
    assert_eq!(commit(&desktop, ep, &final_draft)?, 2);
    assert!(commit(&desktop, ep, &final_draft).is_err());
    let clips = desktop.db(|s| s.scenes(ep))?.remove(0).shots;
    assert_eq!(clips[0].title, "ก่อนฝน");
    assert_eq!(clips[1].title, "แดดออก");
    assert_eq!(clips[1].continues_from, Some(ids[0]));
    assert!(desktop.db(|s| s.jobs())?.is_empty());
    Ok(())
}

#[test]
fn inline_window_cues_select_audio_only_on_request() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let project = desktop.db(|s| s.create_series("P", ""))?;
    for label in ["เสียง", "เพลง", "ดนตรี", "เสียงบรรยากาศ", "Sound", "Music"]
    {
        let prompt =
            ingod_director::offline_h3(&format!("rain || sun\n{label}: piano"), 20, false)?;
        let raw = serde_json::json!({"title":"T","scenes":[{"title":"S","shots":[
            {"title":"A","prompt":prompt,"continue_previous":false,"seconds":20}]}]})
        .to_string();
        for enabled in [true, false] {
            let ep = crate::commands::import_plan_with_audio(&desktop, project, &raw, enabled)?;
            let shots = desktop.db(|s| s.scenes(ep))?.remove(0).shots;
            assert_eq!(
                shots[0].spec.audio == ingod_contracts::Audio::Generate,
                enabled,
                "{label}"
            );
        }
    }
    assert!(has_cues("clouds || Sound: storm"));
    assert!(!has_cues(
        "clouds || Sound: N/A\noverall_soundscape: N/A\nnon_diegetic_music: N/A"
    ));
    Ok(())
}

#[test]
fn local_director_override_takes_priority_only_for_unmanaged_local() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let settings = ingod_contracts::Settings {
        director_cli: dir.path().join("missing.exe").display().to_string(),
        brain: ingod_contracts::BrainSettings {
            managed_basalt: false,
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(brain::use_director_cli(&settings));
    let err = brain::direct(
        &desktop,
        &settings,
        serde_json::json!([{"role":"user","content":"story"}]),
    )
    .unwrap_err();
    assert!(format!("{err:#}").contains("Local agent CLI not found"));
    let managed = ingod_contracts::Settings {
        brain: ingod_contracts::BrainSettings {
            managed_basalt: true,
            ..Default::default()
        },
        ..settings.clone()
    };
    let subscription = ingod_contracts::Settings {
        brain: ingod_contracts::BrainSettings {
            provider: ingod_contracts::BrainProvider::Subscription,
            ..Default::default()
        },
        ..settings
    };
    assert!(!brain::use_director_cli(&managed));
    assert!(!brain::use_director_cli(&subscription));
    assert!(!brain::use_director_cli(&Default::default()));
    Ok(())
}
