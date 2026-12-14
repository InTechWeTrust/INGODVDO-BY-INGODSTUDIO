// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[test]
fn a_face_follow_fix_needs_no_mask_but_a_plain_fix_does() {
    let mut spec = RenderSpec {
        mode: Mode::FaceFix,
        input: Some("take.mp4".into()),
        ..RenderSpec::default()
    };
    assert!(validate(&spec).is_err(), "a FaceFix without a mask or a face to follow");
    spec.options.face_pick = Some(ingod_contracts::FacePick::Largest);
    let checked = validate(&spec);
    assert!(
        checked.as_ref().err().is_none_or(|error| !error.to_string().contains("mask")),
        "{checked:?}"
    );
}

#[test]
fn inputs_with_non_english_names_are_staged_under_english_names() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let thai = dir.path().join("หมัดสายฟ้า");
    std::fs::create_dir_all(&thai)?;
    let file = thai.join("ต้นกล้า_v1.png");
    std::fs::write(&file, b"png")?;
    let staging = dir.path().join("inputs");
    let staged = crate::ascii_input(&file, &staging)?;
    assert!(staged.to_string_lossy().is_ascii());
    assert_eq!(std::fs::read(&staged)?, b"png");
    assert_eq!(crate::ascii_input(&file, &staging)?, staged);
    let plain = dir.path().join("a.png");
    std::fs::write(&plain, b"x")?;
    assert_eq!(crate::ascii_input(&plain, &staging)?, plain);
    Ok(())
}
