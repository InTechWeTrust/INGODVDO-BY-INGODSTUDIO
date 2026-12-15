// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::Effort;

#[test]
fn only_positive_chatgpt_status_is_accepted() {
    assert_eq!(
        login_state(true, "Logged in using ChatGPT\r\n"),
        LoginState::ChatGpt
    );
    for line in [
        "Not logged in",
        "API key configured - ...",
        "Logged in using access token",
        "Logged in using personal access token",
        "Not Logged in using ChatGPT",
        "Logged in using ChatGPT\nAPI key configured",
        "",
    ] {
        assert_ne!(login_state(true, line), LoginState::ChatGpt);
    }
    assert_ne!(
        login_state(false, "Logged in using ChatGPT"),
        LoginState::ChatGpt
    );
}

#[test]
fn an_unknown_or_alternate_cli_identity_is_never_replaced() {
    assert_eq!(
        login_state(false, "Not logged in\r\n"),
        LoginState::SignedOut
    );
    assert_eq!(
        login_state(true, "Logged in using ChatGPT"),
        LoginState::ChatGpt
    );
    for (ok, line) in [
        (true, "API key configured"),
        (true, "Logged in using access token"),
        (false, "Login status unknown"),
        (true, "Not logged in"),
    ] {
        assert_eq!(login_state(ok, line), LoginState::Other);
    }
}

#[test]
fn dry_plan_is_safe_without_an_installed_binary() -> Result<()> {
    for model in ["gpt-6-astra", "gpt-6.1-sol", "gpt-6-luna"] {
        for effort in Effort::ALL {
            let settings = BrainSettings {
                model: model.into(),
                effort,
                codex_binary: r"C:\Private\codex.exe".into(),
                ..Default::default()
            };
            let report = plan(&settings)?;
            assert_eq!(report["model"], model);
            assert_eq!(report["effort"], effort.as_str());
            assert_eq!(report["sandbox"], "read-only");
            assert_eq!(report["ephemeral"], true);
            assert!(!report.to_string().contains("Private"));
        }
    }
    assert!(
        plan(&BrainSettings {
            model: "gpt 6; rm".into(),
            ..Default::default()
        })
        .is_err()
    );
    assert_eq!(plan(&BrainSettings::default())?["model"], "account-default");
    Ok(())
}

#[test]
fn status_tolerates_codex_folder_warnings() {
    let warned = "WARNING: proceeding, even though we could not create PATH aliases: x\nNot logged in\n";
    assert_eq!(login_state(false, warned), LoginState::SignedOut);
    assert_eq!(login_state(true, "WARNING: a\r\nLogged in using ChatGPT\r\n"), LoginState::ChatGpt);
    assert_eq!(login_state(true, "WARNING: a\nLogged in using ChatGPT\nAPI key configured"), LoginState::Other);
}

#[test]
fn account_models_come_from_the_live_catalog_in_priority_order() -> Result<()> {
    let catalog = json!({"models":[
        {"slug":"gpt-6-luna","display_name":"GPT-6-Luna","visibility":"list","priority":5,
         "default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low"},{"effort":"medium"},{"effort":"max"}]},
        {"slug":"gpt-reserve","display_name":"GPT-Reserve","visibility":"hide","priority":0,
         "default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low"}]},
        {"slug":"gpt-6.1-terra","display_name":"GPT-6.1 Terra","visibility":"list","priority":1,
         "default_reasoning_level":"low","supported_reasoning_levels":[{"effort":"low"},{"effort":"ultra"},{"effort":"future-level"}]},
        {"slug":"Bad Name","visibility":"list"}
    ]});
    let models = parse_models(&catalog.to_string())?;
    let ids: Vec<_> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gpt-6.1-terra", "gpt-6-luna"]);
    assert_eq!(models[0].title, "GPT-6.1 Terra");
    assert_eq!(models[0].efforts, [Effort::Low, Effort::Ultra]);
    assert_eq!(models[0].default_effort, Effort::Low);
    assert_eq!(models[1].efforts, [Effort::Low, Effort::Medium, Effort::Max]);
    assert!(parse_models("not json").is_err());
    Ok(())
}

#[test]
fn a_missing_codex_is_reported_with_the_places_searched() {
    assert!(searched_places().iter().any(|p| p.to_ascii_lowercase().ends_with("npm")));
}

#[test]
fn rejects_ambiguous_or_non_native_executables() -> Result<()> {
    assert!(resolve("codex.exe").is_err());
    let root = tempfile::tempdir()?;
    for leaf in ["codex.cmd", "codex.bat", "foo.exe"] {
        let p = root.path().join(leaf);
        std::fs::write(&p, b"dummy")?;
        assert!(resolve(p.to_str().unwrap()).is_err());
    }
    Ok(())
}

#[test]
fn local_and_invalid_settings_never_reach_the_subscription_process() {
    let request = json!([{"role":"user", "content":"a little bird"}]);
    let invalid = BrainSettings {
        codex_binary: "invalid relative path".into(),
        ..Default::default()
    };
    assert!(
        chat(&invalid, request.clone())
            .unwrap_err()
            .to_string()
            .contains("Select ChatGPT")
    );
    let incompatible = BrainSettings {
        provider: BrainProvider::Subscription,
        model: "GPT 6 Sol".into(),
        effort: Effort::Persistent,
        ..invalid
    };
    assert!(
        chat(&incompatible, request)
            .unwrap_err()
            .to_string()
            .contains("Unknown GPT model")
    );
    assert!(login("codex.cmd").is_err());
}

#[test]
fn bounded_read_rejects_overflow_without_echoing_secret_text() -> Result<()> {
    let mut file = tempfile::tempfile()?;
    file.write_all(b"private")?;
    assert_eq!(read_bounded(&mut file, 7)?, "private");
    assert!(
        !read_bounded(&mut file, 6)
            .unwrap_err()
            .to_string()
            .contains("private")
    );
    Ok(())
}

#[test]
fn image_turn_gives_a_plain_thread_id_only() {
    let done = "{\"type\":\"thread.started\",\"thread_id\":\"01a27236-f80e-79b2-9ec2-0eb186ff5d60\"}\n{\"type\":\"turn.started\"}\n\
                {\"type\":\"item.completed\",\"item\":{\"id\":\"item_0\",\"type\":\"agent_message\",\"text\":\"done\"}}\n\
                {\"type\":\"turn.completed\",\"usage\":{}}";
    assert_eq!(image_thread(done).unwrap(), "01a27236-f80e-79b2-9ec2-0eb186ff5d60");
    assert!(image_thread("{\"type\":\"thread.started\",\"thread_id\":\"../../x\"}\n{\"type\":\"turn.completed\"}").is_err());
    assert!(image_thread("{\"type\":\"thread.started\",\"thread_id\":\"01a27236\"}").is_err());
    assert!(image_thread("{\"type\":\"thread.started\",\"thread_id\":\"01a27236\"}\n{\"type\":\"turn.failed\"}").is_err());
}

#[test]
fn npm_install_leads_to_the_native_codex() {
    let dir = tempfile::tempdir().unwrap();
    let npm = dir.path();
    assert!(npm_codex(npm).is_none());
    std::fs::write(npm.join("codex.cmd"), b"@echo off").unwrap();
    let native = npm.join("node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/bin");
    std::fs::create_dir_all(&native).unwrap();
    assert!(npm_codex(npm).is_none());
    std::fs::write(native.join("codex.exe"), b"MZ").unwrap();
    assert_eq!(npm_codex(npm), Some(native.join("codex.exe")));
}

#[test]
fn an_editor_extension_bundle_is_found_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    for version in ["openai.chatgpt-1.0.1", "openai.chatgpt-1.2.0", "someone.else-9.9.9"] {
        let bin = dir.path().join(version).join("bin").join("windows-x86_64");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("codex.exe"), b"").unwrap();
    }
    let found = super::editor_codex(dir.path());
    assert_eq!(found.len(), 2);
    assert!(found[0].to_string_lossy().contains("openai.chatgpt-1.2.0"));
}

#[test]
fn feature_listing_reads_names_only() {
    let listing = "apps                 stable             true\nimage_generation     stable   true\nguardianv2.thread_context  removed  false\n\nWarning: something\n";
    assert_eq!(feature_names(listing), ["apps", "image_generation", "guardianv2.thread_context"]);
}
