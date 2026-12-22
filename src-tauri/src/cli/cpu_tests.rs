// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use std::fs;

fn call(desktop: &Desktop, request: Value) -> Result<Value> {
    execute(desktop, serde_json::from_value(request)?)
}

#[test]
fn render_log_reads_receipts_and_current_or_legacy_progress_without_a_worker() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let job = call(
        &desktop,
        json!({"op":"studio_submit","spec":{"prompt":"Test fixture"}}),
    )?;
    let log = || call(&desktop, json!({"op":"render_log","job":job}));
    assert_eq!(log()?["text"], "");
    let claim = desktop
        .db(|s| s.claim_ready("fixture", None, |_, _| Ok(())))?
        .context("missing fixture job")?;
    assert_eq!(job, claim.job.id);
    let run = desktop
        .data_dir("runs")?
        .join(format!("job-{job}-attempt-{}", claim.job.attempt));
    fs::create_dir(&run)?;
    let receipt = run.join("tela-request.json");
    fs::write(
        &receipt,
        serde_json::to_vec(&json!({
            "launcher":"lsplug.exe","binary":"tela.exe","arguments":["render","--prompt","ambient sky"]
        }))?,
    )?;
    fs::write(run.join("doctor.log"), "health checked")?;
    fs::write(
        run.join("tela.log"),
        "Model Standby progress: 44%\rSTEP 2/6\rStep 12/6",
    )?;
    fs::write(run.join("tela.stderr.log"), "step 0/0\nstep 3/200\n")?;
    let report = log()?;
    assert_eq!(
        report["command"],
        json!([
            "lsplug.exe",
            "run",
            "--",
            "tela.exe",
            "render",
            "--prompt",
            "ambient sky"
        ])
    );
    assert_eq!(report["step"], 2);
    assert_eq!(report["steps"], 6);
    assert_eq!(report["progress_percent"], 44);
    assert!(
        report["text"]
            .as_str()
            .unwrap()
            .contains("[doctor.log]\nhealth checked")
    );
    fs::write(
        &receipt,
        br#"{"binary":"old.exe","arguments":["render",null]}"#,
    )?;
    fs::write(run.join("tela.log"), "Tela Warm progress: 81%")?;
    let old = log()?;
    assert_eq!(old["progress_percent"], 81);
    assert_eq!(old["command"], json!(["old.exe", "render"]));
    fs::write(receipt, b"partial json")?;
    fs::write(
        run.join("tela.log"),
        format!(
            "hidden{}\nModel Standby progress: 130%",
            "x".repeat(13 * 1024)
        ),
    )?;
    let last = log()?;
    assert_eq!(last["command"], json!([]));
    assert_eq!(last["progress_percent"], 100);
    assert!(!last["text"].as_str().unwrap().contains("hidden"));
    Ok(())
}

#[test]
fn read_legacy_render_file_and_profile_without_a_model() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    let desktop = Desktop::open(root.clone())?;
    for (legacy, expected) in [(true, "on"), (false, "off")] {
        call(
            &desktop,
            json!({"op":"save_settings","settings":{"warm_default":legacy}}),
        )?;
        let saved = call(&desktop, json!({"op":"get_settings"}))?;
        assert_eq!(saved["model_standby"], expected);
        assert!(saved.get("warm_default").is_none());
    }
    let file = root.join("legacy.JSON");
    let read = || call(&desktop, json!({"op":"read_render_file","file":file}));
    fs::write(&file, br#"{"prompt":"legacy","options":{"warm":true}}"#)?;
    let old = read()?;
    assert_eq!(old["prompt"], "legacy");
    assert_eq!(old["options"]["warm"], true);
    assert_eq!(old["fps"], 24);
    fs::write(&file, br#"{"unknown":true}"#)?;
    assert!(read().is_err());
    for name in ["bad.png", "not-supported.txt", "missing.json"] {
        let path = root.join(name);
        if name != "missing.json" {
            fs::write(&path, b"invalid")?;
        }
        assert!(call(&desktop, json!({"op":"read_render_file","file":path})).is_err());
    }
    assert!(call(&desktop, json!({"op":"inspect_take","take":1234})).is_err());
    assert!(call(&desktop, json!({"op":"render_log","job":1234})).is_err());
    assert!(desktop.db(|s| s.jobs())?.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires explicit CPU FFmpeg and FFprobe"]
fn import_tagged_png_then_inspect_it_from_cli() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let settings = Settings {
        ffmpeg_binary: std::env::var("INGOD_TEST_FFMPEG")?,
        ffprobe_binary: std::env::var("INGOD_TEST_FFPROBE")?,
        ..desktop.settings()?
    };
    desktop.db(|s| s.save_settings(&settings))?;
    let work = desktop.work("cache")?;
    let file = work.join("white.png");
    let status = std::process::Command::new(&settings.ffmpeg_binary)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "lavfi",
            "-i",
            "color=white:s=320x256",
            "-frames:v",
            "1",
            "-update",
            "1",
        ])
        .arg(&file)
        .status()?;
    assert!(status.success());
    crate::desktop::media(&settings)?.embed_render_spec(
        &file,
        &work,
        r#"{"mode":"still","prompt":"white canvas","width":320,"height":256}"#,
        || Ok(false),
    )?;
    let parsed = call(&desktop, json!({"op":"read_render_file","file":file}))?;
    assert_eq!(parsed["mode"], "still");
    let job = call(&desktop, json!({"op":"studio_import_take","file":file}))?;
    let log = call(&desktop, json!({"op":"render_log","job":job}))?;
    assert!(log["text"].as_str().unwrap().contains("นำเข้า"));
    let recent = call(&desktop, json!({"op":"studio_recent"}))?;
    let take = &recent[0]["take"]["id"];
    assert_eq!(recent[0]["job"]["shot_title"], "white canvas");
    let report = call(&desktop, json!({"op":"inspect_take","take":take}))?;
    assert_eq!(report["samples"], 1);
    assert_eq!(report["findings"][0]["kind"], "white");
    assert_eq!(
        call(&desktop, json!({"op":"take","take":take}))?["review"],
        recent[0]["take"]["review"]
    );
    Ok(())
}

#[test]
fn dry_input_is_independent_of_a_desktop_or_queued_job() -> Result<()> {
    let request = json!({"op":"dry_run","total_mib":8192,"budget":{"mode":"compact"},
        "spec":{"prompt":"ทุ่งหญ้า","seconds":3,"options":{"finish":"relay_vsr","upscaler":"relay_x4"}}});
    let value = run_request(serde_json::from_value(request)?, || {
        panic!("accessed live workspace")
    })?;
    assert_eq!(value["scale"], 4);
    assert_eq!(value["ram_gib"], 10);
    assert_eq!(value["vram_gib"], 6);
    assert_eq!(value["gpu_used"], false);
    let malformed =
        json!({"op":"dry_run","total_mib":8192,"spec":{"mode":"first_last","prompt":"a"}});
    assert!(
        run_request(serde_json::from_value(malformed)?, || panic!(
            "accessed live workspace"
        ))
        .is_err()
    );
    Ok(())
}

#[test]
fn empty_queue_budget_and_legacy_profile_are_isolated() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let mut settings = desktop.settings()?;
    settings.budget = ingod_contracts::MemoryBudget::Compact;
    api::update_settings(&desktop, &settings)?;
    assert_eq!(desktop.settings()?.budget, settings.budget);
    let result = worker::work_queue(&desktop, true)?;
    assert_eq!(serde_json::to_value(result)?["reason"], "drained");
    assert!(desktop.db(|s| s.jobs())?.is_empty());
    settings.lsplug_binary = dir
        .path()
        .join("missing.exe")
        .to_string_lossy()
        .into_owned();
    assert!(api::update_settings(&desktop, &settings).is_err());
    Ok(())
}

#[test]
fn waiting_ends_when_a_failed_clip_holds_the_rest_up() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let series = call(&desktop, json!({"op": "create_series", "title": "Drama"}))?;
    let episode = call(&desktop, json!({"op": "add_episode", "series": series, "title": "One"}))?.as_i64().unwrap();
    let (first, next) = desktop.db(|s| {
        let scene = s.add_scene(episode, "scene", "")?;
        let spec = RenderSpec { prompt: "a cat".into(), ..Default::default() };
        let first = s.add_shot(scene, "first", &spec, false)?;
        let next = s.add_shot(scene, "next", &spec, true)?;
        s.enqueue_episode(episode)?;
        let claim = s.claim_ready("gpu", None, |_, _| Ok(()))?.unwrap();
        assert_eq!(claim.job.shot_id, first);
        s.fail(&claim.job, "the card went away")?;
        Ok((first, next))
    })?;
    let answer = call(&desktop, json!({"op": "wait_episode", "episode": episode, "max_seconds": 60}))?;
    assert_eq!((&answer["finished"], &answer["renders_left"]), (&json!(false), &json!(1)));
    assert_eq!(answer["clips"][0]["clip"], first);
    assert_eq!(answer["clips"][1]["clip"], next);
    assert_eq!(answer["clips"][1]["state"], format!("waits for clip {first}"));
    assert!(answer["do"].as_str().unwrap().contains(&format!("retry_job job={}", answer["clips"][0]["job"])), "{answer}");
    Ok(())
}

#[test]
fn the_order_to_join_accepts_unjudged_clips_and_names_every_other_one() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let series = call(&desktop, json!({"op": "create_series", "title": "Drama"}))?;
    let episode = call(&desktop, json!({"op": "add_episode", "series": series, "title": "One"}))?.as_i64().unwrap();
    let make = |worker: &str| {
        desktop.db(|s| {
            s.enqueue_episode(episode)?;
            let claim = s.claim_ready(worker, None, |_, _| Ok(()))?.unwrap();
            let done = ingod_project::Finished {
                artifact: format!("{worker}.mp4"), thumbnail: None, tail: Some("tail.png".into()), duration: 3.0,
                elapsed_ms: 1, peak_vram_mib: None, qc: None, resolved_spec: None, audit: None,
            };
            Ok((claim.job.shot_id, s.finish(&claim.job, &done)?))
        })
    };
    let (bad, last) = desktop.db(|s| {
        let scene = s.add_scene(episode, "scene", "")?;
        let spec = RenderSpec { prompt: "a cat".into(), ..Default::default() };
        Ok((s.add_shot(scene, "bad", &spec, false)?, s.add_shot(scene, "last", &spec, false)?))
    })?;
    let (clip, take) = make("one")?;
    assert_eq!(clip, bad);
    call(&desktop, json!({"op": "review", "take": take, "verdict": "needs_fix", "notes": "melts"}))?;
    let error = format!("{:#}", call(&desktop, json!({"op": "export_episode", "episode": episode})).unwrap_err());
    assert!(error.contains(&format!("clip {bad} (bad) is marked bad")) && error.contains(&format!("clip {last} (last) is not made")), "{error}");
    call(&desktop, json!({"op": "review", "take": take, "verdict": "passed", "notes": "fine"}))?;
    make("two")?;
    assert_eq!(crate::agent_ops::accept_for_export(&desktop, episode)?, ["last"]);
    assert_eq!(desktop.db(|s| s.export_takes(episode))?.len(), 2);
    Ok(())
}

#[test]
fn a_clip_made_again_keeps_its_own_shape() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let spec = json!({"mode": "text_video", "prompt": "a cat rides a motorcycle", "width": 720, "height": 1280, "seconds": 3});
    call(&desktop, json!({"op": "studio_submit", "title": "cat", "spec": spec}))?;
    let recent = call(&desktop, json!({"op": "studio_recent"}))?;
    let clip = recent[0]["job"]["shot_id"].clone();
    call(&desktop, json!({"op": "fix_clip", "clip": clip, "why": "it floats", "prompt": "a cat sits firmly on a motorcycle"}))?;
    let jobs = desktop.db(|s| s.jobs())?;
    let again = jobs.iter().max_by_key(|job| job.id).unwrap();
    assert_eq!((jobs.len(), again.spec.width, again.spec.height), (2, 720, 1280));
    assert!(again.spec.prompt.contains("firmly"));
    Ok(())
}

#[test]
fn offline_cli_has_no_llm_dependency() -> Result<()> {
    let request =
        json!({"op":"studio_prompt","offline":true,"idea":"<Picture 1> ท้องฟ้า","seconds":3});
    let result = run_request(serde_json::from_value(request)?, || {
        panic!("accessed live workspace")
    })?;
    assert!(result["prompt"].as_str().is_some_and(|s| s.contains("<Picture 1>")));
    assert!(result["skill"].is_null());
    Ok(())
}

#[test]
fn dry_run_matches_standby_eligibility_without_loading_a_model() -> Result<()> {
    for (mode, source, expected) in [
        ("off", "text_video", "cli"),
        // The live preview is on by default: Auto keeps it (one-shot), On keeps the model loaded.
        ("auto", "text_video", "cli"),
        ("on", "text_video", "serve"),
        ("on", "still", "cli"),
    ] {
        let request = json!({"op":"dry_run","total_mib":8192,"model_standby":mode,"spec":{"mode":source,"prompt":"a","audio":"silent"}});
        let result = run_request(serde_json::from_value(request)?, || {
            panic!("touched profile")
        })?;
        assert_eq!(result["transport"], expected);
    }
    Ok(())
}

#[test]
fn ai_routing_plan_never_contacts_services() -> Result<()> {
    for (model, effort) in [
        ("gpt-6.3-astra", "high"),
        ("gpt-6.2-sol", "low"),
        ("gpt-6-luna", "max"),
    ] {
        let input = json!({"op":"brain_plan","brain":{"provider":"subscription","model":model,"effort":effort}});
        let plan = run_request(serde_json::from_value(input)?, || panic!("opened profile"))?;
        assert!(plan.to_string().contains(model));
        assert!(plan.to_string().contains(effort));
    }
    let invalid = json!({"op":"brain_plan","brain":{"provider":"subscription","model":"GPT 6 Luna","effort":"ultra"}});
    assert!(
        run_request(serde_json::from_value(invalid)?, || panic!(
            "opened profile"
        ))
        .is_err()
    );
    Ok(())
}

#[test]
fn subscription_uses_medium_when_effort_is_omitted() -> Result<()> {
    let request =
        json!({"op":"brain_plan","brain":{"provider":"subscription","model":"gpt-6.2-sol"}});
    let plan = run_request(serde_json::from_value(request)?, || {
        panic!("unexpected profile")
    })?;
    assert_eq!(plan["effort"], "medium");
    assert_eq!(plan["gpu_used"], false);
    assert_eq!(plan["dry_run"], true);
    Ok(())
}

#[test]
fn saved_subscription_binds_to_prompt_and_cannot_silently_switch_providers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = || Ok(dir.path().to_path_buf());
    let binary = dir.path().join("missing").join("codex.exe");
    let save = |model: &str, effort: &str| {
        run_request(
            serde_json::from_value(json!({
                "op":"save_settings","settings":{"brain":{"provider":"subscription","model":model,"effort":effort,"codex_binary":binary}}
            }))?,
            root,
        )
    };
    save("gpt-6.2-sol", "high")?;
    assert!(save("GPT 6 Luna", "ultra").is_err());
    let desktop = Desktop::open(root()?)?;
    let settings = desktop.settings()?;
    assert_eq!(settings.brain.model, "gpt-6.2-sol");
    assert_eq!(
        crate::brain::director_model(&settings),
        settings.prompt_model()
    );
    let other = ingod_contracts::Settings {
        director_model: " other ".into(),
        ..settings
    };
    assert_eq!(crate::brain::director_model(&other), "other");
    // Tests never set the app's sign-in folder, so no account is used (never the person's own).
    let err = crate::studio::rewrite_prompt(&desktop, "Quiet river", 4, false).unwrap_err();
    assert!(
        format!("{err:#}").contains("Connect a ChatGPT account"),
        "{err:?}"
    );
    let saved = run_request(serde_json::from_value(json!({"op":"get_settings"}))?, root)?;
    assert_eq!(saved["brain"]["effort"], "high");
    Ok(())
}

#[test]
fn local_plans_and_workspace_queries_never_require_an_account() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for managed in [true, false] {
        let request =
            serde_json::from_value(json!({"op":"brain_plan","brain":{"managed_basalt":managed}}))?;
        let result = run_request(request, || panic!("touched profile"))?;
        assert_eq!(result["managed_basalt"], managed);
    }
    let state = run_request(Request::Workspace, || Ok(dir.path().to_owned()))?;
    assert_eq!(state["database_exists"], false);
    assert!(run_request(Request::Workspace, || Ok("relative".into())).is_err());
    Ok(())
}

#[test]
fn production_plans_skip_workspace_and_network() -> Result<()> {
    let dry = |v: Value| run_request(serde_json::from_value(v)?, || panic!("opened workspace"));
    let plan = dry(
        json!({"op":"offline_episode","title":"Spring","text":"Scene: A pond\nBoat approaches\n@Mae: สวัสดี\nIt rains","cast":"Mae: wearing blue","pace":5,"link":true}),
    )?;
    assert!(plan.to_string().contains("สวัสดี"));
    let cast = json!({"op":"cast_plan","spec":{"mode":"character_swap","references":["left.png","right.png","a.mp4"],"prompt":"Keep the background"},"roles":["left","right"],"batch":false});
    let rows = dry(cast)?;
    assert_eq!(rows[0]["references"][0], "a.mp4");
    assert!(
        rows[0]["prompt"]
            .as_str()
            .unwrap()
            .contains("<Subject 2> follows the rightmost")
    );
    Ok(())
}

#[test]
fn project_commands_bind_sheet_and_outfit_with_no_gpu_or_account() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let send = |op: Value| call(&desktop, op);
    let series = send(json!({"op":"create_series","title":"Wardrobe"}))?;
    let episode = send(json!({"op":"add_episode","series":series,"title":"A"}))?;
    let scene = send(json!({"op":"add_scene","episode":episode,"title":"arrival"}))?;
    let shot = send(
        json!({"op":"add_shot","scene":scene,"title":"Walk","spec":{"prompt":"Fox in a forest"}}),
    )?;
    let image = dir.path().join("fox.png");
    fs::write(&image, b"\x89PNG\r\n\x1a\n")?;
    let actor = send(
        json!({"op":"import_asset","series":series,"kind":"character","file":image,"title":"Fox"}),
    )?;
    let sheet = send(json!({"op":"sheet_plan","series":series,"character":actor}))?;
    assert_eq!(sheet["mode"], "still");
    let looks = json!([{"character":actor,"instruction":"blue scarf","referenced_only":false}]);
    let preview =
        send(json!({"op":"preview_wardrobe","series":series,"scene":scene,"outfits":looks}))?;
    assert_eq!(preview[0]["shot"], shot);
    assert!(
        preview[0]["prompt"]
            .as_str()
            .unwrap()
            .contains("blue scarf")
    );
    let save = json!({"op":"set_scene_wardrobe","series":series,"scene":scene,"outfits":looks,"expected":[],"reviewed":preview});
    assert_eq!(send(save.clone())?, 1);
    assert!(send(save).is_err());
    let queued = send(
        json!({"op":"queue_character_sheet","series":series,"character":actor,"episode":episode}),
    )?;
    assert!(
        send(json!({"op":"save_character_sheet","series":series,"character":actor,"job":queued}))
            .is_err()
    );
    let id = episode.as_i64().unwrap();
    let mut draft = desktop.db(|store| {
        Ok(ingod_contracts::StoryRevision::new(
            store
                .story_rows(id, &[shot.as_i64().unwrap()])?
                .into_iter()
                .map(|row| row.source)
                .collect(),
        ))
    })?;
    draft.shots[0].title = "Run".into();
    let save = json!({"op":"apply_shot_edits","episode":id,"draft":draft});
    assert_eq!(send(save.clone())?, 1);
    assert!(send(save).is_err());
    assert!(
        send(json!({"op":"propose_shot_edits","episode":id,"shots":[],"instruction":"x"})).is_err()
    );
    assert!(
        send(json!({"op":"queue_cast","spec":{"prompt":"x"},"batch":true,"roles":[]})).is_err()
    );
    assert!(send(json!({"op":"create_control_map","request":{"series":series,"source":"../x.png","map":{"kind":"edges","threshold":30}}})).is_err());
    assert!(send(json!({"op":"export_review","request":{"primary":-1,"kind":"slow"}})).is_err());
    Ok(())
}

#[test]
fn studio_renders_of_a_project_take_its_shape_unless_sized() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let send = |op: Value| call(&desktop, op);
    let series = send(json!({"op":"create_series","title":"Tall","aspect":"vertical","resolution":"p480"}))?;
    let episode = send(json!({"op":"add_episode","series":series,"title":"A"}))?;
    let size = |job: Value| -> Result<(u16, u16)> {
        let job = desktop.db(|s| s.job(job.as_i64().context("job id")?))?;
        Ok((job.spec.width, job.spec.height))
    };
    let still = send(json!({"op":"studio_submit","episode":episode,"spec":{"mode":"still","prompt":"A cafe"}}))?;
    assert_eq!(size(still)?, (1088, 1920));
    let clip = send(json!({"op":"studio_submit","episode":episode,"spec":{"prompt":"A cafe"}}))?;
    assert_eq!(size(clip)?, (480, 864));
    let wide = send(json!({"op":"studio_submit","episode":episode,"spec":{"prompt":"A cafe","width":1280,"height":720}}))?;
    assert_eq!(size(wide)?, (1280, 720));
    Ok(())
}

#[test]
fn simple_fields_become_a_request_and_json_on_the_line_is_refused() {
    let words = |list: &[&str]| list.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
    assert_eq!(
        operation("wait_job", &words(&["job=3", "max_seconds=90"])).unwrap(),
        json!({"op": "wait_job", "job": 3, "max_seconds": 90})
    );
    assert_eq!(operation("skill_read", &words(&["name=a=b"])).unwrap()["name"], "a=b");
    assert!(operation("wait_job", &words(&["3"])).is_err());
    let error = run(false, &words(&["{op:setup}"])).unwrap_err().to_string();
    assert!(error.contains("file"), "{error}");
}

#[test]
fn a_request_file_may_be_utf8_with_a_mark_or_utf16() {
    let text = "{\"op\":\"setup\",\"x\":\"แมว\"}";
    assert_eq!(request_text(text.as_bytes()).unwrap(), text);
    assert_eq!(request_text(&[b"\xef\xbb\xbf", text.as_bytes()].concat()).unwrap(), text);
    let wide: Vec<u8> = [0xfeff].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    assert_eq!(request_text(&wide).unwrap(), text);
}

#[test]
fn the_forms_small_models_write_are_all_understood() -> Result<()> {
    let words = |list: &[&str]| list.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
    let pictures = |value: serde_json::Value| match serde_json::from_value::<Request>(value) {
        Ok(Request::SeriesPictures { series, again, .. }) => Ok((series, again)),
        Ok(_) => panic!("another operation"),
        Err(error) => Err(error.to_string()),
    };
    let one = Ok((2, vec!["ป้าสมจิตร".to_owned()]));
    assert_eq!(pictures(operation("series_pictures", &words(&["series=2", "again=ป้าสมจิตร"]))?), one);

    let dir = tempfile::tempdir()?;
    let file = dir.path().join("redo picture.json").display().to_string();
    std::fs::write(&file, r#"{"op": "series_pictures", "series": 2, "again": ["ป้าสมจิตร"]}"#)?;
    assert_eq!(pictures(operation("series_pictures", &words(&[&file]))?), one);
    assert_eq!(pictures(operation("series_pictures", &words(&[&format!("file={file}")]))?), one);

    let help = pictures(operation("series_pictures", &words(&["--help"]))?).unwrap_err();
    assert!(help.contains("`series`, `again`, `max_seconds`"), "{help}");
    let command = words(&["run", &file]);
    assert_eq!(without_verb(&command), &command[1..]);
    assert_eq!(without_verb(&command[..1]), &command[..1]);
    let title = typed("fix_clip", operation("fix_clip", &words(&["clip=1.9", "prompt=a shirt"]))?).err().unwrap().to_string();
    assert!(title.contains("wait_episode episode=ID lists every clip with its id"), "{title}");
    assert!(operation("series_pictures", &words(&["{op: series_pictures}"])).unwrap_err().to_string().contains("save the JSON in a file"));
    Ok(())
}

#[test]
fn the_single_clips_are_never_taken_for_episode_one_of_a_story() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let desktop = Desktop::open(dir.path().to_owned())?;
    let (_, singles) = desktop.db(|s| s.studio_target(None).map(|(scene, _)| (scene, s.board(None).unwrap().studio_episode.unwrap())))?;
    let series = call(&desktop, json!({"op": "create_series", "title": "Drama"}))?;
    let episode = call(&desktop, json!({"op": "add_episode", "series": series, "title": "Curry"}))?.as_i64().unwrap();
    desktop.db(|s| {
        let scene = s.add_scene(episode, "scene", "")?;
        s.add_shot(scene, "first", &RenderSpec { prompt: "a cat".into(), ..Default::default() }, false)
    })?;
    for op in ["enqueue_episode", "wait_episode"] {
        for wrong in [singles, 999] {
            let error = call(&desktop, json!({"op": op, "episode": wrong})).unwrap_err().to_string();
            assert!(error.contains("Nothing was done") && error.contains(&format!("episode={episode} is \"Curry\"")), "{error}");
        }
    }
    let answer = call(&desktop, json!({"op": "enqueue_episode", "episode": episode}))?;
    assert_eq!(answer["queued"], 1);
    let again = call(&desktop, json!({"op": "enqueue_episode", "episode": episode}))?;
    assert_eq!((&again["queued"], &again["finished"], &again["renders_left"]), (&json!(0), &json!(false), &json!(1)));
    Ok(())
}
