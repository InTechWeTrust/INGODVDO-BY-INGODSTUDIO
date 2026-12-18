// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[test]
fn face_fix_is_refused() {
    let spec = RenderSpec {
        mode: Mode::FaceFix,
        prompt: "repair".into(),
        input: Some("take.mp4".into()),
        mask: Some("mask.mp4".into()),
        ..RenderSpec::default()
    };
    let error = validate(&spec).unwrap_err().to_string();
    assert!(error.contains("FaceFix was removed"), "{error}");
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
