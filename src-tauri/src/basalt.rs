// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{Desktop, basalt_install};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{BrainSettings, DEFAULT_PROMPT_MODEL, Device};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{
    env,
    fs::File,
    io::Read,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

const SWAP: &str = "http://127.0.0.1:1234/v1/chat/completions";
const READY_TIMEOUT: Duration = Duration::from_secs(240);
const PROCESS_LIMIT: Duration = Duration::from_secs(600);
const CONTEXT: &str = "32768";

fn model_id(requested: &str) -> &str {
    match requested.trim() {
        "" => DEFAULT_PROMPT_MODEL,
        model => model,
    }
}

/// An offline description, including for machines without a runtime or a GPU.
pub(crate) fn dry_plan(brain: &BrainSettings, requested_model: &str) -> Result<Value> {
    brain.validate().map_err(anyhow::Error::msg)?;
    if !brain.managed_basalt {
        return Ok(json!({
            "dry_run":true,"gpu_used":false,"managed_basalt":false,
            "url":SWAP,"model":model_id(requested_model),
        }));
    }
    Ok(json!({
        "dry_run":true,"gpu_used":false,"managed_basalt":true,
        "model":DEFAULT_PROMPT_MODEL,"pack":"jesdga/Qwen4-35B-A3B-Basalt",
        "runtime_verified":false,"launch":"lsplug run --","host":"127.0.0.1",
        "device_policy":"enabled_blackwell","device_checked":false,
        "port":"ephemeral","max_context":CONTEXT,"max_running":1,"ple_io":"direct",
        "shutdown":"after_request","requires":"Blackwell, CUDA 13, cuBLAS and a separate verified model pack",
    }))
}

/// What to do on a PC whose local brain is not installed: it is big, and most people have an easier way.
pub(crate) const NO_BRAIN: &str = "เครื่องนี้ยังไม่ได้ติดตั้งสมอง AI ทางที่ง่ายกว่าคือเชื่อมบัญชี ChatGPT ที่ ตั้งค่า → สมอง AI หรือสั่งผ่าน OpenCode โดยก๊อปข้อความจากหน้าโมเดลไปวาง · This PC has no AI brain installed. The easier ways: connect ChatGPT in Settings → AI brain, or order through OpenCode with the message on the Models page.";

/// The existing service owns its own lifetime. An optional bundled server owns exactly one request.
pub(crate) fn with_model<T>(
    desktop: &Desktop,
    brain: &BrainSettings,
    requested_model: &str,
    run: impl FnOnce(&str, &str) -> Result<T>,
) -> Result<T> {
    brain.validate().map_err(anyhow::Error::msg)?;
    if !brain.managed_basalt {
        let _slot = desktop.reserve_compute()?;
        return run(SWAP, model_id(requested_model));
    }
    let settings = desktop.settings()?;
    let launcher = ingod_tela::launcher(&settings.lsplug_binary)?;
    let (exe, pack) = basalt_install::verified_runtime(
        &brain.basalt_model,
        &settings.model_dir(ingod_contracts::ModelKind::Llm),
    )
    .map_err(|error| anyhow::anyhow!("{NO_BRAIN} [{error:#}]"))?;
    let _slot = desktop.reserve_compute()?;
    // Keep the same per-device lock as a render through the supervisor's tree shutdown.
    let lease = reserve_gpu(desktop, &ingod_tela::configured_devices(&settings))?;
    let work = desktop.work("agent")?;
    let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = socket.local_addr()?.port();
    // Gate the prompt on this random alias, not just HTTP 200 from a reused port.
    let alias = format!("{DEFAULT_PROMPT_MODEL}-{}", uuid::Uuid::new_v4().simple());
    let native = serve_command(&exe, &pack, port, &alias, &work, &lease.uuid)?;
    let mut cmd = ingod_tela::guard(&launcher, &native);
    let log = work.join("basalt.stderr.log");
    cmd.current_dir(&work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&log)?);
    drop(socket);
    supervised(
        move |stop| run_tree(&mut cmd, &stop),
        |exited| {
            let base = format!("http://127.0.0.1:{port}");
            wait_ready(&base, &alias, exited)
                .with_context(|| format!("Basalt startup failed. See {}", log.display()))?;
            run(&format!("{base}/v1/chat/completions"), &alias)
        },
    )
}

struct GpuLease {
    uuid: String,
    _guard: Option<File>,
}

fn reserve_gpu(desktop: &Desktop, devices: &[Device]) -> Result<GpuLease> {
    let mut eligible = devices
        .iter()
        .filter(|gpu| gpu.enabled && gpu.supports_nvfp4())
        .peekable();
    ensure!(
        eligible.peek().is_some(),
        "Managed Basalt requires an enabled Blackwell GPU. Check the queue devices in Settings."
    );
    let mut eligible = eligible.peekable();
    if crate::desktop::in_job()
        && let Some(gpu) = eligible.peek()
    {
        // A render job's own Smart Audit or prompt fix uses the GPU that job already holds.
        return Ok(GpuLease {
            uuid: gpu.uuid.clone(),
            _guard: None,
        });
    }
    for gpu in eligible {
        if let Some(guard) = desktop.hold_gpu(&gpu.uuid)? {
            return Ok(GpuLease {
                uuid: gpu.uuid.clone(),
                _guard: Some(guard),
            });
        }
    }
    bail!("All enabled Blackwell GPUs are busy. Wait for the current jobs to finish.")
}

fn serve_command(
    exe: &Path,
    pack: &Path,
    port: u16,
    alias: &str,
    work: &Path,
    uuid: &str,
) -> Result<Command> {
    ensure!(port != 0 && port != 1234, "Use a dedicated Basalt port");
    ensure!(ingod_tela::valid_gpu_uuid(uuid), "Invalid Basalt GPU UUID");
    let bin = exe.parent().context("Basalt executable has no directory")?;
    let root = bin.parent().context("Basalt runtime has no root")?;
    let python = root.join("python");
    let mut cmd = Command::new(exe);
    cmd.env_clear()
        // CUDA presents the single visible device as local ordinal 0.
        .env("CUDA_VISIBLE_DEVICES", uuid)
        .env("CUDA_DEVICE_ORDER", "PCI_BUS_ID")
        .arg("serve")
        .arg("--python")
        .arg(python.join("python.exe"))
        .arg("--model")
        .arg(pack)
        .args([
            "--alias",
            alias,
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
        ])
        .args(["--gpu", "0", "--kv", "int8", "--ple-io", "direct"])
        .args(["--max-context", CONTEXT, "--max-running", "1"])
        .env("TEMP", work)
        .env("TMP", work)
        .env("PYTHONDONTWRITEBYTECODE", "1");
    let mut dirs = vec![bin.to_owned(), python];
    for key in [
        "SystemRoot",
        "WINDIR",
        "SystemDrive",
        "NUMBER_OF_PROCESSORS",
        "PROCESSOR_ARCHITECTURE",
        "ComSpec",
    ] {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    for key in ["CUDA_PATH_V13_4", "CUDA_PATH"] {
        if let Some(cuda) = env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            dirs.extend([cuda.join("bin/x64"), cuda.join("bin")]);
        }
    }
    if let Some(system) = env::var_os("SystemRoot") {
        dirs.push(PathBuf::from(system).join("System32"));
    }
    cmd.env("PATH", env::join_paths(dirs)?);
    Ok(cmd)
}

/// Splitting the supervisor from the request keeps the process-tree timeout active
/// even when the model response is slow. Dropping the sender also handles unwinding.
fn supervised<T>(
    launch: impl FnOnce(Receiver<()>) -> Result<ExitStatus> + Send,
    request: impl FnOnce(&dyn Fn() -> bool) -> Result<T>,
) -> Result<T> {
    thread::scope(|scope| {
        let (lifetime, stop) = mpsc::channel();
        let child = scope.spawn(move || launch(stop));
        let result = request(&|| child.is_finished());
        drop(lifetime);
        match child
            .join()
            .map_err(|_| anyhow::anyhow!("Basalt supervisor failed"))?
        {
            Err(error) if error.is::<StopRequested>() => result,
            Err(error) => Err(error.context("Basalt process failed")),
            Ok(status) => bail!("Basalt stopped unexpectedly ({status})"),
        }
    })
}

#[derive(Debug)]
struct StopRequested;

impl std::fmt::Display for StopRequested {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Basalt request finished")
    }
}

impl std::error::Error for StopRequested {}

fn run_tree(command: &mut Command, stop: &Receiver<()>) -> Result<ExitStatus> {
    ingod_process::run(command, PROCESS_LIMIT, || match stop.try_recv() {
        Err(TryRecvError::Empty) => Ok(false),
        _ => Err(StopRequested.into()),
    })
}

fn wait_ready(base: &str, alias: &str, exited: &dyn Fn() -> bool) -> Result<()> {
    let http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_millis(400))
        .timeout(Duration::from_secs(2))
        .build()?;
    let deadline = Instant::now() + READY_TIMEOUT;
    let url = format!("{base}/health");
    while Instant::now() < deadline {
        ensure!(!exited(), "Basalt exited before becoming ready");
        match http.get(&url).send() {
            Ok(reply) if reply.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE => {}
            Ok(reply) => {
                ensure!(
                    reply.status().is_success(),
                    "Basalt health check failed ({})",
                    reply.status()
                );
                let mut body = Vec::new();
                reply.take(65_537).read_to_end(&mut body)?;
                ensure!(
                    body.len() <= 65_536,
                    "Unexpected Basalt health response size"
                );
                if check_health(&serde_json::from_slice(&body)?, alias)? {
                    ensure!(!exited(), "Basalt exited during startup");
                    return Ok(());
                }
            }
            Err(error) if error.is_connect() || error.is_timeout() => {}
            Err(error) => return Err(error.into()),
        }
        thread::sleep(Duration::from_millis(300));
    }
    bail!("Timed out starting the local Basalt server")
}

fn check_health(reply: &Value, alias: &str) -> Result<bool> {
    ensure!(
        reply["service"] == "basalt" && reply["status"] == "ok" && reply["model"] == alias,
        "The local service is not the requested Basalt session"
    );
    Ok(reply["loaded"] == true)
}
