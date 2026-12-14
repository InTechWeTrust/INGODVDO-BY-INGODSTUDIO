// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

const GPU_A: &str = "GPU-aaaaaaaa-0000-0000-0000-000000000000";
const GPU_B: &str = "GPU-bbbbbbbb-0000-0000-0000-000000000000";

fn fixture(uuid: &str, enabled: bool, capability: Option<f32>) -> ingod_contracts::Device {
    ingod_contracts::Device {
        id: "1".into(),
        uuid: uuid.into(),
        name: "CPU test fixture".into(),
        total_mib: 8192,
        used_mib: 0,
        temperature_c: None,
        gpu_percent: None,
        compute_capability: capability,
        enabled,
    }
}

#[test]
fn only_enabled_blackwell_devices_can_be_reserved() -> Result<()> {
    let root = tempfile::tempdir()?;
    let desktop = Desktop::open(root.path().to_owned())?;
    for candidates in [
        vec![],
        vec![fixture(GPU_A, false, Some(12.0))],
        vec![fixture(GPU_A, true, None)],
        vec![fixture(GPU_A, true, Some(8.9))],
        vec![fixture("GPU-invalid", true, Some(12.0))],
    ] {
        assert!(reserve_gpu(&desktop, &candidates).is_err());
    }
    let devices = [
        fixture(GPU_A, false, Some(12.0)),
        fixture(GPU_B, true, Some(12.0)),
    ];
    let lease = reserve_gpu(&desktop, &devices)?;
    assert_eq!(lease.uuid, GPU_B);
    assert!(desktop.hold_gpu(GPU_A)?.is_some());
    assert!(desktop.hold_gpu(GPU_B)?.is_none());
    drop(lease);
    assert!(desktop.hold_gpu(GPU_B)?.is_some());
    Ok(())
}

#[test]
fn active_render_lock_cannot_be_stolen_and_other_slots_remain_usable() -> Result<()> {
    let root = tempfile::tempdir()?;
    let desktop = Desktop::open(root.path().to_owned())?;
    let devices = [
        fixture(GPU_A, true, Some(12.0)),
        fixture(GPU_B, true, Some(12.0)),
    ];
    let render = desktop.hold_gpu(GPU_A)?.unwrap();
    let lease = reserve_gpu(&desktop, &devices)?;
    assert_eq!(lease.uuid, GPU_B);
    assert!(reserve_gpu(&desktop, &devices).is_err());
    drop(render);
    assert_eq!(reserve_gpu(&desktop, &devices)?.uuid, GPU_A);
    Ok(())
}

#[test]
fn dry_plan_cannot_reserve_ports_start_processes_or_download_packs() -> Result<()> {
    let existing = own_server();
    let plan = dry_plan(&existing, "local-model")?;
    assert_eq!(plan["url"], "http://127.0.0.1:1234/v1/chat/completions");
    assert_eq!(plan["model"], "local-model");
    assert_eq!(plan["gpu_used"], false);
    let managed = BrainSettings {
        managed_basalt: true,
        basalt_model: "not-installed.basalt".into(),
        ..Default::default()
    };
    let plan = dry_plan(&managed, "")?;
    assert_eq!(plan["model"], DEFAULT_PROMPT_MODEL);
    assert_eq!(plan["gpu_used"], false);
    assert_eq!(plan["port"], "ephemeral");
    assert_eq!(plan["launch"], "lsplug run --");
    assert_eq!(plan["runtime_verified"], false);
    assert!(!plan.to_string().contains("1234"));
    Ok(())
}

#[test]
fn existing_swap_uses_configured_model_without_owning_a_process() -> Result<()> {
    let root = tempfile::tempdir()?;
    let desktop = Desktop::open(root.path().to_owned())?;
    for (requested, expected) in [("custom-qwen", "custom-qwen"), ("", DEFAULT_PROMPT_MODEL)] {
        let result = with_model(
            &desktop,
            &own_server(),
            requested,
            |url, model| {
                assert!(desktop.try_compute_slot()?.is_none());
                assert_eq!(url, "http://127.0.0.1:1234/v1/chat/completions");
                assert_eq!(model, expected);
                Ok(42)
            },
        )?;
        assert_eq!(result, 42);
    }
    Ok(())
}

#[test]
fn command_uses_one_local_slot_and_opaque_windows_paths() -> Result<()> {
    let root = tempfile::tempdir()?;
    let exe = root.path().join("bin/basalt.exe");
    let model = root.path().join("model folder/งาน.basalt");
    let cmd = serve_command(&exe, &model, 54321, "qwen4-test", root.path(), GPU_B)?;
    let argv: Vec<_> = cmd.get_args().map(|s| s.to_str().unwrap()).collect();
    let arg = |flag| argv.windows(2).find(|pair| pair[0] == flag).unwrap()[1];
    assert_eq!(argv[0], "serve");
    assert_eq!(arg("--model"), model.to_str().unwrap());
    assert_eq!(arg("--host"), "127.0.0.1");
    assert_eq!(arg("--port"), "54321");
    assert_eq!(arg("--alias"), "qwen4-test");
    assert_eq!(arg("--max-running"), "1");
    assert_eq!(arg("--gpu"), "0");
    let guarded = ingod_tela::guard(Path::new("lsplug.exe"), &cmd);
    assert!(
        guarded
            .get_envs()
            .any(|(k, v)| k == "CUDA_VISIBLE_DEVICES" && v == Some(GPU_B.as_ref()))
    );
    assert_eq!(arg("--ple-io"), "direct");
    assert_eq!(
        Path::new(arg("--python")),
        root.path().join("python/python.exe")
    );
    assert!(serve_command(&exe, &model, 1234, "abc", root.path(), GPU_B).is_err());
    assert!(serve_command(&exe, &model, 54321, "abc", root.path(), "0,1").is_err());
    Ok(())
}

#[test]
fn health_needs_the_owning_alias_and_loaded_flag() {
    let reply =
        |model, loaded| json!({"service":"basalt","status":"ok","model":model,"loaded":loaded});
    assert!(check_health(&reply("a", true), "a").unwrap());
    assert!(!check_health(&reply("a", false), "a").unwrap());
    assert!(check_health(&reply("foreign", true), "a").is_err());
    assert!(check_health(&json!({"loaded":true,"model":"a"}), "a").is_err());
}

#[test]
fn always_stops_supervision_after_success_or_error_without_starting_an_engine() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = AtomicUsize::new(0);
    for failed in [true, false] {
        let result = supervised(
            |stop| {
                assert_eq!(
                    stop.recv_timeout(Duration::from_secs(3)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                );
                calls.fetch_add(1, Ordering::Relaxed);
                Err(StopRequested.into())
            },
            |_| {
                ensure!(!failed, "fixture failure");
                Ok(12)
            },
        );
        assert_eq!(result.is_err(), failed);
        if let Err(error) = result {
            assert!(error.to_string().contains("fixture failure"));
        }
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    Ok(())
}

#[test]
fn concurrent_managed_sessions_do_not_share_a_process_lock() -> Result<()> {
    let root = tempfile::tempdir()?;
    let desktop = Desktop::open(root.path().to_owned())?;
    let guard = desktop.reserve_compute()?;
    assert!(desktop.reserve_compute().is_err());
    drop(guard);
    let _next = desktop.reserve_compute()?;
    Ok(())
}

#[test]
fn mock_health_requires_our_loopback_session_and_never_follows_redirects() -> Result<()> {
    use std::io::Write;
    for (status, body, ready) in [
        (
            "200 OK",
            r#"{"service":"basalt","status":"ok","model":"mine","loaded":true}"#,
            true,
        ),
        (
            "200 OK",
            r#"{"service":"basalt","status":"ok","model":"other","loaded":true}"#,
            false,
        ),
        ("302 Found\r\nLocation: /foreign", "redirect", false),
    ] {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let base = format!("http://{}", socket.local_addr()?);
        let fixture = thread::spawn(move || -> Result<()> {
            let (mut stream, _) = socket.accept()?;
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            let mut buffer = [0; 1024];
            let count = stream.read(&mut buffer)?;
            ensure!(buffer[..count].starts_with(b"GET /health "));
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )?;
            Ok(())
        });
        let result = wait_ready(&base, "mine", &|| false);
        fixture.join().unwrap()?;
        assert_eq!(result.is_ok(), ready);
    }
    Ok(())
}

#[test]
fn supervisor_never_hides_a_process_failure() {
    let failure = supervised::<()>(|_| bail!("failed to reserve GPU"), |_| Ok(()));
    assert!(format!("{:#}", failure.unwrap_err()).contains("failed to reserve GPU"));
}

#[test]
fn render_and_managed_basalt_cannot_overlap_even_on_different_devices() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let desktop = Desktop::open(folder.path().to_owned())?;
    let other = Desktop::open(folder.path().to_owned())?;
    let render = desktop.try_compute_slot()?.unwrap();
    assert!(other.reserve_compute().is_err());
    let local = with_model(&other, &own_server(), "", |_, _| Ok(()));
    assert!(local.is_err(), "A local model request raced with a render");
    assert!(other.hold_gpu(GPU_B)?.is_some());
    drop(render);
    let managed = other.reserve_compute()?;
    assert!(desktop.try_compute_slot()?.is_none());
    drop(managed);
    assert!(desktop.try_compute_slot()?.is_some());
    Ok(())
}

/// The person's own local server (llama-swap and the like), not the runtime built into the app.
fn own_server() -> BrainSettings {
    BrainSettings { managed_basalt: false, ..BrainSettings::default() }
}
