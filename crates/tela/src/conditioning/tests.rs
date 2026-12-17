// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use serde_json::json;

fn spec(options: serde_json::Value) -> RenderSpec {
    serde_json::from_value(json!({"prompt":"scene","mode":"reference","references":["a.mp4","b.png"],"options":options})).unwrap()
}
#[test]
fn pcrg_has_typed_ranges_and_one_video_only() -> Result<()> {
    let mut job = spec(json!({"ref_tokens":{"mode":"pcrg","drop":0.65,"sigma":0.4}}));
    crate::validate(&job)?;
    assert_eq!(ref_token_arg(&job.options.ref_tokens), "pcrg:0.65:0.4");
    job.references.push("another.mp4".into());
    assert!(crate::validate(&job).is_err());
    for value in [
        json!({"mode":"pcrg","drop":1.0}),
        json!({"mode":"codec"}),
        json!({"mode":"pcrg","sigma":1.1}),
        json!({"mode":"full","drop":0.5}),
    ] {
        assert!(crate::validate(&spec(json!({"ref_tokens":value}))).is_err());
    }
    Ok(())
}
#[test]
fn codec_requires_the_reference_lora_and_rejects_windows() -> Result<()> {
    let mut job = spec(
        json!({"ref_tokens":{"mode":"codec","threshold":true},"loras":[{"file":"codecopsd_minimax_h3_ref2va.safetensors","strength":1.0,"merge":"ref"}]}),
    );
    crate::validate(&job)?;
    assert_eq!(ref_token_arg(&job.options.ref_tokens), "codec:threshold");
    job.options.window.frames = Some(39);
    assert!(crate::validate(&job).is_err());
    Ok(())
}
#[test]
fn plato_requires_an_explicit_donor_and_valid_key_path() {
    for options in [
        json!({"plato_key":"key.safetensors"}),
        json!({"plato_key":"../bad.safetensors","text_encoder":"qwen.safetensors"}),
    ] {
        assert!(crate::validate(&spec(options)).is_err());
    }
}

#[test]
fn latent_projection_validates_both_plato_schemas_and_encoder_width() -> Result<()> {
    let donor = json!({"model.language_model.embed_tokens.weight":{"shape":[151936,2048]}});
    let standard =
        json!({"weight":{"shape":[5120,2048]},"mu_x":{"shape":[2048]},"mu_y":{"shape":[5120]}});
    let procrustes = json!({"R":{"shape":[2048,5120]},"donor_mean":{"shape":[2048]},"target_mean":{"shape":[5120]}});
    for key in [&standard, &procrustes] {
        check_dimensions(key, &donor)?;
        assert!(
            check_dimensions(key, &json!({"embed_tokens.weight":{"shape":[151936,4096]}})).is_err()
        );
        assert!(check_dimensions(key, &json!({})).is_err());
    }
    assert!(check_dimensions(&json!({"weight":{"shape":[5120,2048]}}), &donor).is_err());
    Ok(())
}

#[test]
fn external_assets_are_resolved_and_encoded_without_launching_any_process() -> Result<()> {
    use std::io::Write;
    let tmp = tempfile::tempdir()?;
    let root = dunce::canonicalize(tmp.path())?;
    let tela = Tela {
        binary: root.join("not_launched.exe"),
        models: root.clone(),
        launcher: root.join("never.exe"),
        version: VERSION,
        cache: root.clone(),
        temp: root.clone(),
        data: root.clone(),
        inputs: Vec::new(),
        codecs: Vec::new(),
    };
    for (folder, name, metadata) in [
        (
            "plato_keys",
            "key.safetensors",
            json!({"weight":{"shape":[5120,2048]},"mu_x":{"shape":[2048]},"mu_y":{"shape":[5120]}}),
        ),
        (
            "text_encoders",
            "2b.safetensors",
            json!({"model.layers.0.input_layernorm.weight":{"shape":[2048]}}),
        ),
    ] {
        let dir = root.join(folder);
        fs::create_dir(&dir)?;
        let content = serde_json::to_vec(&metadata)?;
        let mut file = File::create_new(dir.join(name))?;
        file.write_all(&(content.len() as u64).to_le_bytes())?;
        file.write_all(&content)?;
    }
    fs::write(root.join("mask.png"), b"fake mask for argument test")?;
    let job = spec(
        json!({"plato_key":"key.safetensors","text_encoder":"2b.safetensors","ref_tokens":{"mode":"codec","vlm_drop":false,"mask":"mask.png"},
        "loras":[{"file":"codecopsd.safetensors","strength":1.0,"merge":"ref"}]}),
    );
    crate::validate(&job)?;
    assert!(!job.supports_warm());
    assert!(job.media_files().any(|p| p == "mask.png"));
    tela.conditioning(&job, None)?;
    let mut command = Command::new("never-launched");
    tela.conditioning(&job, Some(&mut command))?;
    let flags = command
        .get_args()
        .map(|v| v.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    assert!(
        flags
            .windows(2)
            .any(|w| w[0] == "--plato-key" && w[1].ends_with("key.safetensors"))
    );
    assert!(
        flags
            .windows(2)
            .any(|w| w[0] == "--ref-mask" && w[1].ends_with("mask.png"))
    );
    assert!(flags.windows(2).any(|w| w == ["--ref-tokens", "codec:0.7"]));
    assert!(flags.windows(2).any(|w| w == ["--ref-vlm-drop", "off"]));
    assert_eq!(
        model_choices(root.to_str().unwrap())?.plato_keys,
        ["key.safetensors"]
    );
    fs::write(
        root.join("plato_keys/key.safetensors"),
        u64::MAX.to_le_bytes(),
    )?;
    assert!(tela.conditioning(&job, None).is_err());
    Ok(())
}

#[test]
fn render_guides_and_masks_keep_metadata_and_force_one_shot() -> Result<()> {
    use ingod_contracts::StandbyMode;
    for o in [
        json!({"live_preview":true}),
        json!({"text_encoder":"small.safetensors","plato_key":"plato.safetensors"}),
        json!({"ref_tokens":{"mode":"pcrg","mask":"assets/keep.png"}}),
        json!({"latent":{"file":"selflift.safetensors","mode":"only"}}),
    ] {
        let preview_only = o == json!({"live_preview":true});
        let mut job = spec(o);
        let masked = job.options.ref_tokens.mask.is_some();
        let copy: RenderSpec = serde_json::from_value(serde_json::to_value(&job)?)?;
        assert_eq!(copy, job);
        for policy in [StandbyMode::Auto, StandbyMode::On, StandbyMode::Off] {
            // Standby On keeps the model loaded and drops a preview, nothing else.
            let planned = policy.apply(&job);
            assert_eq!(planned.options.warm, preview_only && policy == StandbyMode::On);
            assert_eq!(planned.options.live_preview, !planned.options.warm);
        }
        if masked {
            assert!(job.media_files().any(|f| f == "assets/keep.png"));
            for file in job.media_files_mut() {
                if file == "assets/keep.png" {
                    *file = "moved.png".into();
                }
            }
            assert_eq!(job.options.ref_tokens.mask.as_deref(), Some("moved.png"));
            job.options.ref_tokens = Default::default();
            assert!(!job.media_files().any(|f| f == "moved.png"));
            // Auto keeps the default live preview, so a one-shot render; without it, Standby.
            assert!(!StandbyMode::Auto.apply(&job).options.warm);
            job.options.live_preview = false;
            assert!(StandbyMode::Auto.apply(&job).options.warm);
        }
    }
    Ok(())
}

#[test]
fn reject_unusable_or_ambiguous_keep_masks() {
    let mut s = spec(json!({"ref_tokens":{"mode":"pcrg","mask":"keep.wav"}}));
    assert!(crate::validate(&s).is_err());
    s.options.ref_tokens.mask = Some("keep.png".into());
    s.options
        .guidance
        .update_reference(0, |r| r.prompt_only = true);
    assert!(crate::validate(&s).is_err());
    s.references.clear();
    s.options.guidance = Default::default();
    assert!(crate::validate(&s).is_err());
}

#[test]
fn sharded_donor_rejects_missing_and_escaped_parts() -> Result<()> {
    let root = tempfile::tempdir()?;
    let folder = root.path().join("text_encoders/qwen");
    fs::create_dir_all(&folder)?;
    let index = folder.join("model.safetensors.index.json");
    let part = folder.join("model-00001-of-00002.safetensors");
    let second = folder.join("model-00002-of-00002.safetensors");
    let key = "qwen/model.safetensors.index.json";
    let write_map = |path: &str| {
        fs::write(
            &index,
            serde_json::to_vec(&json!({"weight_map":{
                "model.embed_tokens.weight":"model-00001-of-00002.safetensors",
                "model.norm.weight":path
            }}))
            .unwrap(),
        )
    };
    write_map("model-00002-of-00002.safetensors")?;
    fs::write(&part, b"empty-test-weights")?;
    assert!(models::resolve_encoder(root.path(), key).is_err());
    fs::write(&second, b"empty-test-weights")?;
    let pair = models::resolve_encoder(root.path(), key)?;
    assert_eq!(pair.0, index);
    assert_eq!(pair.1, part);
    assert_eq!(
        model_choices(root.path().to_str().unwrap())?.encoders,
        [key]
    );
    assert!(models::resolve_encoder(root.path(), "qwen/model-00001-of-00002.safetensors").is_err());
    write_map("../outside.safetensors")?;
    assert!(models::resolve_encoder(root.path(), key).is_err());
    Ok(())
}

#[test]
fn token_reduction_cannot_fall_back_to_automatic_multi_window() -> Result<()> {
    let mut s = spec(json!({"ref_tokens":{"mode":"pcrg"},"window":{"frames":0}}));
    s.mode = Mode::LongVideo;
    s.seconds = 20;
    assert!(crate::validate(&s).is_err());
    s.options.window.frames = Some(141);
    assert!(crate::validate(&s).is_err());
    s.options.window.frames = None;
    for seconds in [20, 60] {
        s.seconds = seconds;
        crate::validate(&s)?;
        assert_eq!(crate::options::window_sizes(&s), (Some(frames(&s)), None));
    }
    s.options.latent = Some(ingod_contracts::LatentUpscaler {
        file: "up.safetensors".into(),
        mode: ingod_contracts::LatentMode::Split21,
        ..Default::default()
    });
    crate::validate(&s)?;
    assert_eq!(crate::options::window_sizes(&s), (None, None));
    s.options.ref_tokens.mode = RefTokenMode::Full;
    s.options.ref_tokens.mask = Some("mask.png".into());
    assert!(crate::validate(&s).is_err());
    Ok(())
}

#[test]
fn canvas_split_uses_probed_duration_and_full_denoise() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = dunce::canonicalize(tmp.path())?;
    let tela = Tela {
        version: VERSION,
        launcher: root.join("launcher"),
        binary: root.join("not-run"),
        models: root.clone(),
        temp: root.clone(),
        cache: root.clone(),
        data: root.clone(),
        inputs: Vec::new(),
        codecs: Vec::new(),
    };
    fs::create_dir(root.join("latent_upscale_models"))?;
    fs::write(
        root.join("latent_upscale_models/h3.safetensors"),
        b"test weights only",
    )?;
    for mode in [Mode::FaceFix, Mode::Inpaint] {
        let mut job = RenderSpec {
            prompt: "repair".into(),
            input: Some("clip.mp4".into()),
            mask: Some("mask.png".into()),
            mode,
            seconds: 15,
            ..Default::default()
        };
        job.options.latent = Some(ingod_contracts::LatentUpscaler {
            mode: ingod_contracts::LatentMode::Split21,
            file: "h3.safetensors".into(),
            ..Default::default()
        });
        crate::validate(&job)?;
        let mut cmd = Command::new("never-launched");
        tela.advanced_args(&job, &mut cmd, Some(500))?;
        let args = cmd
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect::<Vec<_>>();
        for (key, expected) in [
            ("--denoise", "1"),
            ("--steps", "3"),
            ("--window-frames", "500"),
        ] {
            let values = args
                .windows(2)
                .filter(|p| p[0] == key)
                .map(|p| p[1].as_str())
                .collect::<Vec<_>>();
            assert_eq!(values, [expected]);
        }
        job.options.mask.denoise = Some(0.65);
        assert!(crate::validate(&job).is_err());
    }
    Ok(())
}

#[test]
fn forced_one_window_preserves_negative_cfg_keyframe_release_and_storyboard() -> Result<()> {
    use ingod_contracts::StoryboardShot;
    let mut job = spec(json!({"ref_tokens":{"mode":"pcrg"}}));
    job.seconds = 5;
    job.negative = "blurry".into();
    crate::validate(&job)?;
    job.options.cfg = Some(4.5);
    job.options.keyframe_until = Some(0.65);
    crate::validate(&job)?;
    job.options.storyboard = vec![
        StoryboardShot {
            prompt: "walk".into(),
            seconds: 5
        };
        12
    ];
    crate::validate(&job)?;
    assert_eq!(
        crate::options::window_sizes(&job),
        (Some(crate::snap_frames(5, 24)), None)
    );
    job.options.storyboard.clear();
    job.mode = Mode::LongVideo;
    job.seconds = 60;
    crate::validate(&job)?;
    job.options.window.frames = Some(141);
    assert!(crate::validate(&job).is_err());
    job.options.ref_tokens = Default::default();
    assert!(crate::validate(&job).is_err());
    job.negative.clear();
    assert!(crate::validate(&job).is_err());
    job.options.cfg = None;
    assert!(crate::validate(&job).is_err());
    job.options.keyframe_until = None;
    crate::validate(&job)?;
    Ok(())
}

#[test]
fn reference_pruning_uses_probe_frames_for_canvas_requests() {
    let mut job = spec(json!({"ref_tokens":{"mode":"pcrg"}}));
    job.mode = Mode::Inpaint;
    job.seconds = 3;
    job.input = Some("take.mp4".into());
    job.mask = Some("roi.png".into());
    assert_eq!(
        crate::options::render_window(&job, Some(243)).unwrap().0,
        Some(243)
    );
    job.options.window.frames = Some(120);
    assert!(crate::options::render_window(&job, Some(243)).is_err());
    job.options.window.frames = Some(246);
    assert_eq!(
        crate::options::render_window(&job, Some(243)).unwrap().0,
        Some(246)
    );
}
