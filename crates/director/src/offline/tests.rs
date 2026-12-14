// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use crate::parse_episode;

#[test]
fn cue_detection_follows_windowed_inline_sound_and_localized_labels() -> Result<()> {
    for label in ["เสียง", "เพลง", "ดนตรี", "เสียงบรรยากาศ", "Sound", "Music"]
    {
        let video = offline_h3(&format!("rain || clouds\n{label}: piano"), 25, false)?;
        assert!(has_cues(&video), "{label}");
    }
    assert!(has_cues("rain || Sound: storm"));
    assert!(has_cues(
        "integrated_multimodal_description: Music: piano || sky"
    ));
    assert!(has_cues("non_diegetic_music: cue"));
    assert!(has_cues("look up <d>ใช่</d>"));
    assert!(!has_cues(
        "rain || เสียง: N/A\noverall_soundscape: N/A\nnon_diegetic_music: N/A"
    ));
    assert!(!has_cues("Scene: Still life\nLighting: daylight"));
    Ok(())
}

#[test]
fn cast_dialogue_audio_cues_and_continuity() -> Result<()> {
    let source = "ซีน: ร้านกาแฟ\nเอกถือแก้ว\nเอก: คิดถึง  นะ\nเสียง: ฝน\nแก้วแตก\nซีน: ประตู\n@บี: มาแล้ว";
    let draft = compose("ต้นฝน", source, "เอก: เสื้อขาว\nบี: เสื้อฟ้า", 5, true)?;
    assert_eq!(draft.scenes.len(), 2);
    let a = &draft.scenes[0].shots;
    assert_eq!(a.len(), 2);
    assert!(a[0].prompt.contains("เสื้อขาว"));
    assert!(a[0].prompt.contains("Scene: ร้านกาแฟ"));
    assert!(!a[0].prompt.contains("เสื้อฟ้า"));
    assert!(a[0].prompt.contains("เอก <d>คิดถึง  นะ</d>"));
    assert!(a[0].prompt.contains("overall_soundscape: ฝน"));
    assert!(!a[0].continues() && a[1].continues());
    assert!(draft.scenes[1].shots[0].hard_cut && !draft.scenes[1].shots[0].continues());
    assert!(draft.scenes[1].shots[0].prompt.contains("บี <d>มาแล้ว</d>"));
    parse_episode(&serde_json::to_string(&draft)?)?;
    Ok(())
}

#[test]
fn prose_and_json_preserve_intent_and_durations() -> Result<()> {
    let draft = compose(
        "Draft",
        "A leaf falls. A bird lands! Footsteps.",
        "",
        4,
        false,
    )?;
    assert_eq!(draft.scenes[0].shots.len(), 3);
    assert_eq!(draft.scenes[0].shots[1].seconds, 4);
    let raw = r#"{"title":"T","scenes":[{"title":"S","shots":[{"title":"A","prompt":"A hand\nบทพูด: ใช่","seconds":9,"continue_previous":false}]}]}"#;
    let draft = compose("", raw, "", 5, false)?;
    assert_eq!(draft.title, "T");
    assert_eq!(draft.scenes[0].shots[0].seconds, 9);
    assert!(draft.scenes[0].shots[0].prompt.contains("<d>ใช่</d>"));
    let long = compose(
        "Talk",
        &format!("ถนน\n@ผู้บรรยาย: {}", "ฟ้า".repeat(28)),
        "",
        3,
        false,
    )?;
    assert!(long.scenes[0].shots[0].seconds > 3);
    Ok(())
}

#[test]
fn cues_do_not_break_speech_or_duplicate_formatted_json() -> Result<()> {
    let first = compose(
        "Evening",
        "# Home\nShot: A holds a book. A turns.\nCamera: Wide\nMusic: Piano\n@A: ค่ำนี้",
        "A: blue hat",
        6,
        false,
    )?;
    assert_eq!(first.scenes[0].shots.len(), 1);
    let formatted = serde_json::to_string(&first)?;
    let again = compose("", &formatted, "A: blue hat", 3, true)?;
    assert_eq!(
        first.scenes[0].shots[0].prompt,
        again.scenes[0].shots[0].prompt
    );
    assert!(compose("T", &format!("@A: {}", "ก".repeat(680)), "", 3, false).is_err());
    assert!(compose("T", "One", "", 0, false).is_err());
    Ok(())
}

#[test]
fn refuses_dropped_beats_unsafe_input_and_ambiguous_cast() {
    for bad in [
        "",
        "ซีน: ไร้เนื้อหา",
        "ฉาก 1\n<d>ค้าง",
        "{bad}",
        "แสง: แดด",
        "x\0y",
    ] {
        assert!(compose("Title", bad, "", 6, false).is_err(), "{bad}");
    }
    assert!(compose("A", "a", "a: 1\na: 2", 6, false).is_err());
    assert!(compose("A", &"walk\n".repeat(101), "", 6, false).is_err());
}
