// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::{RefMod, StoryboardShot};
use std::time::Instant;

fn job(mode: Mode) -> RenderSpec {
    RenderSpec {
        mode,
        prompt: "ฝนตก".into(),
        ..Default::default()
    }
}

fn rejects(spec: RenderSpec, reason: &str) {
    let error = validate(&spec).expect_err("invalid job must not reach Tela");
    assert!(
        error.to_string().contains(reason),
        "expected {reason}, got {error}"
    );
}

#[test]
fn scalar_limits_apply_before_model_selection() -> Result<()> {
    let base = job(Mode::TextVideo);
    let boundary = RenderSpec {
        prompt: "ก".repeat(8_000),
        width: 256,
        height: 4800,
        steps: Some(100),
        seconds: 15,
        ..base.clone()
    };
    validate(&boundary)?;
    rejects(
        RenderSpec {
            prompt: "ก".repeat(8_001),
            ..boundary
        },
        "24,000",
    );
    rejects(
        RenderSpec {
            negative: "x".repeat(24_001),
            ..base.clone()
        },
        "Negative prompt",
    );
    rejects(
        RenderSpec {
            negative: "text".into(),
            ..job(Mode::LongVideo)
        },
        "context windows",
    );
    for (width, height) in [(240, 256), (256, 4816), (257, 256), (256, 383)] {
        rejects(
            RenderSpec {
                width,
                height,
                ..base.clone()
            },
            "multiples of 16",
        );
    }
    rejects(
        RenderSpec {
            fps: 30,
            ..base.clone()
        },
        "24 fps",
    );
    for seconds in [1, 301] {
        rejects(
            RenderSpec {
                seconds,
                ..job(Mode::LongVideo)
            },
            "2 seconds to 5 minutes",
        );
    }
    rejects(
        RenderSpec {
            seconds: 16,
            ..base.clone()
        },
        "long video",
    );
    validate(&RenderSpec {
        seconds: 300,
        ..job(Mode::LongVideo)
    })?;
    for steps in [0, 101] {
        rejects(
            RenderSpec {
                steps: Some(steps),
                ..base.clone()
            },
            "Steps",
        );
    }
    rejects(
        RenderSpec {
            seed: -2,
            ..base.clone()
        },
        "Seed",
    );
    rejects(
        RenderSpec {
            references: vec!["a.png".into(); 17],
            ..base.clone()
        },
        "Too many",
    );
    rejects(
        RenderSpec {
            loras: vec!["a".into(); 9],
            ..base
        },
        "Too many",
    );
    Ok(())
}

#[test]
fn keyframes_can_inherit_an_opening_but_never_a_closing_frame() -> Result<()> {
    let image = job(Mode::ImageVideo);
    validate_with_continuity(&image, true)?;
    rejects(image, "opening image");
    let clip = job(Mode::FirstLast);
    assert!(validate_with_continuity(&clip, true).is_err());
    let end = RenderSpec {
        last_frame: Some("end.png".into()),
        ..clip
    };
    validate_with_continuity(&end, true)?;
    rejects(end.clone(), "both keyframes");
    validate(&RenderSpec {
        first_frame: Some("start.png".into()),
        ..end
    })
}

#[test]
fn reference_modes_distinguish_people_guides_and_reference_modules() -> Result<()> {
    rejects(job(Mode::Reference), "at least one reference");
    let mut reference = job(Mode::Reference);
    reference.options.refmods.push(RefMod {
        file: "face.safetensors".into(),
        strength: 0.8,
        copies: 1,
    });
    validate(&reference)?;
    validate(&RenderSpec {
        mode: Mode::Remake,
        references: vec!["clip.AVI".into()],
        ..reference
    })?;
    let swap = RenderSpec {
        references: vec!["face.JPEG".into(), "clip.MkV".into()],
        ..job(Mode::CharacterSwap)
    };
    validate(&swap)?;
    validate(&RenderSpec {
        mode: Mode::Remake,
        ..swap
    })?;
    for refs in [
        vec!["face.png"],
        vec!["clip.mov", "notes"],
        vec!["face.jpg", "x.wav"],
    ] {
        rejects(
            RenderSpec {
                references: refs.into_iter().map(String::from).collect(),
                ..job(Mode::CharacterSwap)
            },
            "Character swap",
        );
    }
    rejects(
        RenderSpec {
            references: vec!["face.jpeg".into(), "one.mp4".into(), "two.mov".into()],
            ..job(Mode::Remake)
        },
        "exactly one guide",
    );
    Ok(())
}

#[test]
fn forced_audio_requires_exactly_one_audible_guide() -> Result<()> {
    let guide = RenderSpec {
        audio: Audio::Guide,
        ..job(Mode::TextVideo)
    };
    rejects(guide.clone(), "exactly one");
    for media in ["talk.M4A", "talk.webm", "talk.OGG"] {
        validate(&RenderSpec {
            references: vec!["face.png".into(), media.into()],
            ..guide.clone()
        })?;
    }
    rejects(
        RenderSpec {
            references: vec!["a.mp4".into(), "b.wav".into()],
            ..guide
        },
        "exactly one",
    );
    rejects(
        RenderSpec {
            audio: Audio::External,
            ..job(Mode::TextVideo)
        },
        "external audio file",
    );
    let portrait = RenderSpec {
        references: vec!["face.webp".into()],
        audio: Audio::External,
        ..job(Mode::TalkingImage)
    };
    rejects(portrait.clone(), "portrait reference");
    validate(&RenderSpec {
        audio_file: Some("line.wav".into()),
        ..portrait
    })
}

#[test]
fn still_and_repair_modes_do_not_take_continuation_frames() -> Result<()> {
    let still = job(Mode::Still);
    validate(&still)?;
    assert_eq!(frames(&still), 1);
    rejects(
        RenderSpec {
            audio: Audio::Generate,
            ..still.clone()
        },
        "cannot have audio",
    );
    rejects(
        RenderSpec {
            first_frame: Some("a.png".into()),
            ..still
        },
        "continuation",
    );
    rejects(job(Mode::EditStill), "image to edit");
    validate(&RenderSpec {
        input: Some("source.jpg".into()),
        ..job(Mode::EditStill)
    })?;
    {
        let mode = Mode::Inpaint;
        let source = RenderSpec {
            input: Some("input.mp4".into()),
            ..job(mode)
        };
        rejects(source.clone(), "source and mask");
        let repair = RenderSpec {
            mask: Some("mask.png".into()),
            ..source
        };
        validate(&repair)?;
        assert!(validate_with_continuity(&repair, true).is_err());
    }
    Ok(())
}

#[test]
fn frame_grid_snaps_each_shot_before_summing() -> Result<()> {
    let mut spec = RenderSpec::default();
    spec.options.storyboard = [2, 3]
        .map(|seconds| StoryboardShot {
            seconds,
            prompt: "Rain".into(),
        })
        .to_vec();
    validate(&spec)?;
    assert_eq!(frames(&spec), 56 + 73);
    assert_eq!(
        native_size(&RenderSpec {
            width: 272,
            height: 4800,
            ..spec
        }),
        (288, 4800)
    );
    Ok(())
}

#[test]
fn upscale_requires_an_input_and_cannot_be_a_continuation() -> Result<()> {
    let mode = Mode::RelayVsr;
    let mut spec = job(Mode::TextVideo);
    spec.options.finish = Some(Finish::RelayVsr);
    assert_eq!(finish_mode(&spec), Some(mode));
    rejects(job(mode), "source clip");
    let input = RenderSpec {
        input: Some("take.mp4".into()),
        ..job(mode)
    };
    validate(&input)?;
    assert!(validate_with_continuity(&input, true).is_err());
    Ok(())
}

#[test]
fn watchdog_uses_combined_log_lengths_and_throttles_repeated_polls() -> Result<()> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let missing = path.with_extension("missing-fixture");
    let size = path.metadata()?.len();
    let mut watch = progress::Watch::new();
    watch.poll(&[path.clone(), missing, path])?;
    watch.poll(&[])?;
    let error = watch
        .check(2 * size, Instant::now() + Duration::from_secs(900))
        .unwrap_err();
    assert!(error.is::<TransientRenderError>());
    assert!(error.to_string().contains("15 minutes"));
    Ok(())
}

#[test]
fn a_queue_program_whose_python_is_out_of_reach_is_left_out() -> Result<()> {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let (venv, home) = (dir.join("venv"), dir.join("python"));
    fs::create_dir_all(venv.join("Scripts"))?;
    fs::create_dir_all(&home)?;
    let program = venv.join("Scripts").join("lsplug.exe");
    fs::write(&program, b"never run")?;
    let without_cfg = launch::venv_starts(&program);
    fs::write(venv.join("pyvenv.cfg"), format!("home = {}\nversion = 3.14\n", home.display()))?;
    let without_python = launch::venv_starts(&program);
    fs::write(home.join("python.exe"), b"never run")?;
    let complete = launch::venv_starts(&program);
    fs::remove_dir_all(&dir)?;
    assert_eq!((without_cfg, without_python, complete), (false, false, true));
    Ok(())
}

#[test]
fn launcher_accepts_a_canonical_named_file_without_running_it() -> Result<()> {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir)?;
    let file = dir.join("lsplug.exe");
    fs::write(&file, b"not executable")?;
    let result = launcher(file.to_str().unwrap());
    let canonical = dunce::canonicalize(&file)?;
    fs::remove_file(&file)?;
    fs::remove_dir(&dir)?;
    assert_eq!(result?, canonical);
    assert!(launcher(file.to_str().unwrap()).is_err());
    assert!(launcher("lsplug.exe").is_err());
    let wrong = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert!(
        launcher(wrong.to_str().unwrap())
            .unwrap_err()
            .to_string()
            .contains("Expected lsplug.exe")
    );
    // None set: Tela runs directly, without the launcher.
    let found = launcher(" ")?;
    assert!(found.as_os_str().is_empty() || found.file_name().unwrap() == "lsplug.exe");
    let mut direct = Command::new("tela.exe");
    direct.env_clear().env("TELA_MODELS", "m").arg("render");
    let plain = launch::guard(Path::new(""), &direct);
    assert_eq!(plain.get_program(), "tela.exe");
    assert_eq!(plain.get_args().collect::<Vec<_>>(), ["render"]);
    Ok(())
}

#[test]
fn wrapper_forwards_explicit_engine_variables_and_separates_spaced_arguments() {
    let mut direct = Command::new("engine folder/tela.exe");
    direct
        .env_clear()
        .env("TELA_MODELS", "model root")
        .args(["render", "--ref", "actor one.png"]);
    let wrapped = launch::guard(Path::new("lsplug.exe"), &direct);
    assert_eq!(
        wrapped.get_args().collect::<Vec<_>>(),
        [
            "run",
            "--",
            "engine folder/tela.exe",
            "render",
            "--ref",
            "actor one.png"
        ]
    );
    let vars: std::collections::BTreeMap<_, _> = wrapped.get_envs().collect();
    for (key, expected) in [
        ("TELA_MODELS", "model root"),
        ("PYTHONNOUSERSITE", "1"),
        ("PYTHONUTF8", "1"),
    ] {
        assert_eq!(vars[OsStr::new(key)], Some(OsStr::new(expected)));
    }
    assert!(!vars.contains_key(OsStr::new("PYTHONPATH")));
}
