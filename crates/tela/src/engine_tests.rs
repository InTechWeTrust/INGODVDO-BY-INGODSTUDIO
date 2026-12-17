// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::MemoryBudget;

#[test]
fn dry_plan_is_cpu_only_and_respects_small_machine() -> Result<()> {
    let spec = RenderSpec {
        prompt: "a river".into(),
        ..Default::default()
    };
    let plan = dry_run(&spec, &MemoryBudget::Compact, 8192, None)?;
    assert_eq!(plan["version"], VERSION);
    assert_eq!(plan["vram_gib"], 6);
    assert_eq!(plan["ram_gib"], 10);
    assert_eq!(plan["frames"], 73);
    assert_eq!(plan["native_size"], serde_json::json!([1280, 736]));
    assert!(dry_run(&RenderSpec::default(), &MemoryBudget::Auto, 8192, None).is_err());
    Ok(())
}

#[test]
fn official_runtime_no_device_query() -> Result<()> {
    let Some(path) = std::env::var_os("INGOD_TEST_TELA") else {
        return Ok(());
    };
    let (_, version) = verified_release(Path::new(&path).to_str().unwrap())?;
    assert_eq!(version, VERSION);
    let dir = std::env::temp_dir().join(format!("tela-config-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir)?;
    let launcher = dir.join("lsplug.exe");
    fs::write(&launcher, b"never run")?;
    fs::create_dir(dir.join("Diffusion"))?;
    let settings = Settings {
        tela_binary: Path::new(&path).display().to_string(),
        lsplug_binary: launcher.display().to_string(),
        model_root: dir.display().to_string(),
        ffmpeg_binary: launcher.display().to_string(),
        ffprobe_binary: launcher.display().to_string(),
        ..Default::default()
    };
    let engine = Tela::configured(&settings, &dir, &dir)?;
    assert_eq!(engine.version, VERSION);
    assert_eq!(engine.codecs.len(), 2);
    assert!(engine.codecs.iter().all(|(_, file)| *file == dunce::canonicalize(&launcher).unwrap()));
    let spec = RenderSpec {
        prompt: "test".into(),
        ..Default::default()
    };
    let plan = dry_run(
        &spec,
        &MemoryBudget::Compact,
        8192,
        Some(&settings.tela_binary),
    )?;
    assert_eq!(plan["binary_verified"], true);
    fs::remove_file(launcher)?;
    fs::remove_dir(dir.join("tela"))?;
    fs::remove_dir(dir.join("Diffusion"))?;
    fs::remove_dir(dir)?;
    Ok(())
}

#[test]
fn inactivity_only_after_continuous_stall() {
    let mut watch = progress::Watch::new();
    let t = std::time::Instant::now();
    assert!(watch.check(1, t).is_ok());
    assert!(watch.check(2, t + Duration::from_secs(899)).is_ok());
    assert!(watch.check(2, t + Duration::from_secs(900)).is_ok());
    assert!(
        watch
            .check(2, t + Duration::from_secs(1800))
            .unwrap_err()
            .is::<TransientRenderError>()
    );
}

#[test]
fn guard_does_not_change_the_warm_payload() -> Result<()> {
    let mut direct = Command::new("tela.exe");
    direct.args(["render", "--models", "local", "--frames", "73"]);
    let guarded = launch::guard(Path::new("lsplug.exe"), &direct);
    assert_eq!(guarded.get_program(), "lsplug.exe");
    assert_eq!(
        guarded.get_args().collect::<Vec<_>>(),
        [
            "run", "--", "tela.exe", "render", "--models", "local", "--frames", "73"
        ]
    );
    assert_eq!(direct.get_args().next().unwrap(), "render");
    Ok(())
}

#[test]
fn native_controls_are_versioned_and_do_not_accept_unsupported_combinations() -> Result<()> {
    let spec: RenderSpec = serde_json::from_value(serde_json::json!({
        "prompt":"Walk along a river","options":{"native":{
            "dials":[{"file":"lighting.safetensors","strength":0.75,"hold":true}],
            "control":{"file":"pose.safetensors","source":"assets/pose.png","strength":0.7,"start":0.2,"end":0.8}
        }}
    }))?;
    validate(&spec)?;
    assert!(validate_version(&spec, "0.5.19").is_err());
    validate_version(&spec, "0.5.20")?;
    validate_version(&spec, "0.5.23")?;
    let mut changed = spec.clone();
    changed.options.native.control.as_mut().unwrap().end = 0.1;
    assert!(validate(&changed).is_err());
    let mut changed = spec.clone();
    changed.options.native.step_cache = Some(ingod_contracts::StepCache::Tea);
    assert!(validate(&changed).is_err());
    let mut changed = spec.clone();
    changed.options.native.dials[0].file = "../foreign.safetensors".into();
    assert!(validate(&changed).is_err());
    let mut changed = spec.clone();
    changed.options.window.frames = Some(141);
    assert!(validate(&changed).is_err());
    assert_eq!(spec.media_files().collect::<Vec<_>>(), ["assets/pose.png"]);
    Ok(())
}

mod validation;

#[test]
fn cold_native_flags_resolve_under_library_and_use_one_argument_each() -> Result<()> {
    let root = std::env::temp_dir().join(format!("tela-flags-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root)?;
    let root = dunce::canonicalize(root)?;
    for folder in [
        "model_patches",
        "dials",
        "assets",
        "vae",
        "diffusion_models",
        "text_encoders",
    ] {
        fs::create_dir(root.join(folder))?;
    }
    let files = [
        "model_patches/pose.safetensors",
        "dials/light.safetensors",
        "assets/a guide.png",
        "diffusion_models/minimax_h3_fl2va_pruned_int8_convrot.safetensors",
        "text_encoders/qwen3vl_32b_minimax_h3_int8_convrot.safetensors",
        "vae/minimax_h3_video_vae_int8_convrot.safetensors",
        "assets/b.png",
        "assets/guide.wav",
        "vae/minimax_h3_audio_vae_fp32.safetensors",
    ];
    for path in files {
        fs::write(root.join(path), b"cpu-only-dummy")?;
    }
    let spec: RenderSpec = serde_json::from_value(serde_json::json!({
        "prompt":"night","options":{"native":{
         "control":{"file":"pose.safetensors","source":"assets/a guide.png","strength":0.7,"start":0.0,"end":1.0},
         "dials":[{"file":"light.safetensors","strength":0.25,"hold":true}],
         "spark_reblock":false,"swiglu_quant":true
        }}
    }))?;
    let engine = Tela {
        version: VERSION,
        launcher: root.join("lsplug.exe"),
        binary: root.join("tela.exe"),
        models: root.clone(),
        cache: root.clone(),
        data: root.clone(),
        temp: root.clone(),
        inputs: Vec::new(),
        codecs: vec![],
    };
    let settings = Settings::default();
    let gpu = Device {
        id: "0".into(),
        name: "no gpu".into(),
        uuid: "virtual".into(),
        total_mib: 8192,
        used_mib: 0,
        temperature_c: None,
        gpu_percent: None,
        compute_capability: None,
        enabled: true,
    };
    let spec = MemoryBudget::Compact
        .apply(&spec, gpu.total_mib)
        .map_err(anyhow::Error::msg)?;
    let task = RenderTask {
        settings: &settings,
        spec: &spec,
        device: &gpu,
        work: &root,
        source: None,
        canvas_frames: None,
    };
    let cmd = engine.prepare_command(task, &root.join("out.mp4"))?;
    assert!(!root.join("out.mp4").exists());
    let mut guided = spec.clone();
    guided.options.native = Default::default();
    guided.options.guidance.references = vec![ingod_contracts::ReferenceGuidance {
        size: "match".into(),
        prompt_only: true,
    }];
    guided.references.push("assets/b.png".into());
    guided.audio = Audio::External;
    guided.audio_file = Some("assets/guide.wav".into());
    guided.options.guidance.audio_lock = Some(ingod_contracts::AudioLock {
        start_ms: 0,
        end_ms: 1800,
    });
    let guided_cmd = engine.prepare_command(
        RenderTask {
            spec: &guided,
            ..task
        },
        &root.join("out.mp4"),
    )?;
    assert!(
        guided_cmd
            .get_args()
            .any(|a| a.to_string_lossy().ends_with("b.png:match:prompt"))
    );
    assert!(
        guided_cmd
            .get_args()
            .any(|a| a.to_string_lossy().ends_with("guide.wav:0s-1.8s"))
    );
    assert_eq!(fs::read_to_string(root.join("prompt.txt"))?, "night");
    fs::remove_file(root.join("prompt.txt"))?;

    validate(&spec)?;
    engine.verify_search_dirs()?;
    engine.check_option_assets(&spec)?;
    engine.check_assets(&settings, &spec, Some(&gpu))?;
    let flags = cmd
        .get_args()
        .map(|s| s.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert!(
        flags
            .windows(2)
            .any(|w| w[0] == "--dial" && w[1].ends_with("light.safetensors:0.25:hold"))
    );
    assert!(
        flags
            .windows(2)
            .any(|w| w[0] == "--control" && w[1].ends_with("a guide.png"))
    );
    assert!(
        flags
            .windows(2)
            .any(|w| w[0] == "--controlnet" && w[1].ends_with("pose.safetensors:0.7:0:1"))
    );
    assert!(flags.windows(2).any(|w| w == ["--vram-budget", "6gb"]));
    assert!(flags.windows(2).any(|w| w == ["--ram-budget", "10gb"]));
    assert!(flags.windows(2).any(|w| w == ["--ref-cache", "off"]));
    // Tela 0.5.21+: no request embedded in the output, no model fetched by Tela itself.
    assert!(flags.windows(2).any(|w| w == ["--metadata", "none"]));
    // On by default; without TAEH3 Tela draws its coarse preview.
    assert!(flags.windows(2).any(|w| w == ["--preview", "on"]));
    let env = |cmd: &Command, key: &str| {
        cmd.get_envs()
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
    };
    assert_eq!(env(&cmd, "TELA_OFFLINE").as_deref(), Some("1"));
    assert_eq!(env(&cmd, "TELA_FFMPEG"), None);
    let older = Tela {
        version: "0.5.20",
        codecs: vec![
            ("TELA_FFMPEG", root.join("ffmpeg.exe")),
            ("TELA_FFPROBE", root.join("ffprobe.exe")),
        ],
        launcher: root.join("lsplug.exe"),
        binary: root.join("tela.exe"),
        models: root.clone(),
        cache: root.clone(),
        data: root.clone(),
        temp: root.clone(),
        inputs: Vec::new(),
    };
    let mut live = guided.clone();
    live.options.live_preview = true;
    fs::create_dir_all(root.join("vae_approx"))?;
    fs::write(root.join("vae_approx/taeh3.safetensors"), b"tiny")?;
    let old_cmd = older.prepare_command(RenderTask { spec: &live, ..task }, &root.join("out.mp4"))?;
    assert!(!old_cmd.get_args().any(|a| a == "--metadata"));
    assert!(old_cmd.get_args().collect::<Vec<_>>().windows(2).any(|w| w[0] == "--preview" && w[1] == "on"));
    assert_eq!(env(&old_cmd, "TELA_FFPROBE"), Some(root.join("ffprobe.exe").to_string_lossy().into_owned()));
    let path = env(&old_cmd, "PATH").unwrap();
    assert!(path.starts_with(&*root.to_string_lossy()), "{path}");
    let new_cmd = engine.prepare_command(RenderTask { spec: &live, ..task }, &root.join("out.mp4"))?;
    let new_flags: Vec<_> = new_cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert!(new_flags.windows(2).any(|w| w[0] == "--preview" && w[1].ends_with("taeh3.safetensors")));
    assert!(!new_flags.iter().any(|f| f == "--preview-tae"));
    assert!(new_flags.windows(2).any(|w| w == ["--preview-scale", "4"]));
    assert!(!old_cmd.get_args().any(|a| a == "--preview-scale"));
    fs::remove_file(root.join("vae_approx/taeh3.safetensors"))?;
    fs::remove_dir(root.join("vae_approx"))?;
    fs::remove_file(root.join("prompt.txt"))?;
    let models = model_choices(root.to_str().unwrap())?;
    assert_eq!(models.dials, ["light.safetensors"]);
    assert_eq!(models.patches, ["pose.safetensors"]);
    let mut tuned = spec.clone();
    tuned.options.native.control = None;
    tuned.options.native.step_cache = Some(ingod_contracts::StepCache::Tea);
    let mut cache = Command::new("not-launched");
    engine.native_args(&tuned, Some(&mut cache))?;
    assert!(cache.get_args().any(|a| a == "tea"));
    for path in files {
        fs::remove_file(root.join(path))?;
    }
    for folder in [
        "model_patches",
        "dials",
        "assets",
        "vae",
        "diffusion_models",
        "text_encoders",
    ] {
        fs::remove_dir(root.join(folder))?;
    }
    fs::remove_dir(root)?;
    Ok(())
}

#[test]
fn standby_policy_roundtrips_old_settings_and_never_overrides_unsupported_jobs() -> Result<()> {
    use ingod_contracts::StandbyMode;
    for (legacy, policy) in [(true, StandbyMode::On), (false, StandbyMode::Off)] {
        let settings: Settings =
            serde_json::from_value(serde_json::json!({"warm_default":legacy}))?;
        assert_eq!(settings.model_standby, policy);
        let saved = serde_json::to_value(&settings)?;
        assert_eq!(saved["model_standby"], policy.as_str());
        assert!(saved.get("warm_default").is_none());
    }
    assert!(serde_json::from_str::<Settings>(r#"{"model_standby":"bad"}"#).is_err());
    assert_eq!(Settings::default().model_standby, StandbyMode::Auto);
    for policy in [StandbyMode::On, StandbyMode::Off, StandbyMode::Auto] {
        let mut job = RenderSpec::default();
        job.options.live_preview = false;
        job.options.warm = true;
        assert_eq!(policy.apply(&job).options.warm, policy != StandbyMode::Off);
        job.mode = Mode::Still;
        assert!(!policy.apply(&job).options.warm);
    }
    Ok(())
}
