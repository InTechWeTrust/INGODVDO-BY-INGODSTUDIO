// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::{Effort, GptModel};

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
    for model in [GptModel::Astra, GptModel::Sol, GptModel::Luna] {
        for &effort in model.efforts() {
            let settings = BrainSettings {
                model,
                effort,
                codex_binary: r"C:\Private\codex.exe".into(),
                ..Default::default()
            };
            let report = plan(&settings)?;
            assert_eq!(report["model"], model.as_str());
            assert_eq!(report["effort"], effort.as_str());
            assert_eq!(report["sandbox"], "read-only");
            assert_eq!(report["ephemeral"], true);
            assert!(!report.to_string().contains("Private"));
        }
    }
    assert!(
        plan(&BrainSettings {
            model: GptModel::Luna,
            effort: Effort::Persistent,
            ..Default::default()
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn prompt_is_never_a_command_line_and_shell_features_are_off() -> Result<()> {
    let work = tempfile::tempdir()?;
    let command = exec_command(
        Path::new("codex.exe"),
        work.path(),
        &BrainSettings::default(),
    )?;
    let args: Vec<_> = command.get_args().map(|v| v.to_str().unwrap()).collect();
    assert_eq!(args.first(), Some(&"exec"));
    assert_eq!(args.last(), Some(&"-"));
    assert!(args.contains(&"--ignore-user-config"));
    assert!(args.contains(&"--ephemeral"));
    assert!(args.contains(&"--json"));
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--sandbox", "read-only"])
    );
    assert!(args.contains(&"web_search=\"disabled\""));
    assert!(args.contains(&"forced_login_method=\"chatgpt\""));
    for name in [
        "shell_tool",
        "browser_use",
        "apps",
        "plugins",
        "computer_use",
        "view_image",
        "hooks",
        "code_mode",
        "multi_agent",
    ] {
        assert!(
            args.windows(2).any(|pair| pair == ["--disable", name]),
            "{name}"
        );
    }
    assert_eq!(command.get_current_dir(), Some(work.path()));
    for (k, _) in command.get_envs() {
        assert!(!k.to_string_lossy().contains("TOKEN"));
        assert!(!k.to_string_lossy().contains("API_KEY"));
    }
    Ok(())
}

#[test]
fn rejects_unknown_message_forms_before_any_cli_activity() {
    for input in [
        json!([]),
        json!({}),
        json!([{"role":"tool","content":"x"}]),
        json!([{"role":"user","content":"x","path":"a"}]),
        json!([{"role":"system","content":"only system"}]),
        json!([{"role":"user","content":" "}]),
        json!([{"role":"user","content":"ก".repeat(100_000)}]),
    ] {
        assert!(encode_input(input).is_err());
    }
    let request = json!([{"role":"system","content":"Rewrite."},{"role":"user","content":"<d>สวัสดี</d> --trust"}]);
    let bytes = encode_input(request.clone()).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), request);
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
        model: GptModel::Sol,
        effort: Effort::Persistent,
        ..invalid
    };
    assert!(
        chat(&incompatible, request)
            .unwrap_err()
            .to_string()
            .contains("does not support")
    );
    assert!(status("codex.cmd").is_err());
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
fn reply_must_not_expose_internal_message_phases() {
    let hidden = json!({"type":"item.completed", "item":{"type":"agent_message","phase":"private","text":"sensitive"}});
    assert!(parse_reply(&format!("{hidden}\n{}", json!({"type":"turn.completed"}))).is_err());
}

#[test]
fn jsonl_only_returns_completed_text_and_never_private_diagnostics() -> Result<()> {
    let line = r#"{"type":"item.completed","item":{"type":"agent_message","phase":"final_answer","text":"สวัสดี"}}"#;
    let complete = r#"{"type":"turn.completed"}"#;
    let commentary = r#"{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"thinking"}}"#;
    assert_eq!(
        parse_reply(&format!("{commentary}\n{line}\n{complete}"))?,
        "สวัสดี"
    );
    for body in [
        "",
        line,
        complete,
        commentary,
        "not JSON",
        r#"{"type":"turn.failed","error":{"message":"sensitive"}}"#,
    ] {
        assert!(
            !parse_reply(body)
                .unwrap_err()
                .to_string()
                .contains("sensitive")
        );
    }
    for tool in [
        "command_execution",
        "mcp_tool_call",
        "web_search",
        "file_change",
        "collab_tool_call",
        "unknown",
    ] {
        let event = json!({"type":"item.started","item":{"type":tool}});
        assert!(parse_reply(&format!("{event}\n{line}\n{complete}")).is_err());
    }
    let oversized = json!({"type":"item.completed","item":{"type":"agent_message","text":"x".repeat(256*1024+1)}});
    assert!(parse_reply(&format!("{oversized}\n{complete}")).is_err());
    Ok(())
}

#[test]
#[ignore = "CPU test compiles a temporary CLI double with rustc, no network or real account"]
fn isolated_protocol_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let binary = dir.path().join("codex.exe");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sub_cli.rs");
    let status_code = Command::new("rustc")
        .current_dir(dir.path())
        .arg(&fixture)
        .arg("-o")
        .arg(&binary)
        .status()?;
    ensure!(status_code.success(), "Cannot build local test fixture");
    let path = binary.to_string_lossy().into_owned();
    let brain = BrainSettings {
        provider: BrainProvider::Subscription,
        codex_binary: path.clone(),
        ..Default::default()
    };
    assert!(status(&path)?);
    login(&path)?;
    let run = |text| chat(&brain, json!([{"role":"user","content":text}]));
    assert_eq!(run("ภาษาไทย")?, "ทดสอบ");
    assert!(run("tool").is_err());
    assert!(run("failed").is_err());
    assert!(status(&fixture.to_string_lossy()).is_err());
    assert!(status("relative/codex.exe").is_err());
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
