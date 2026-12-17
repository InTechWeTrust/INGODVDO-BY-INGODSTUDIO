// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

mod status;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct WarmPool {
    active: status::Activity,
    servers: Mutex<BTreeMap<String, Arc<Mutex<Option<Server>>>>>,
}

impl WarmPool {
    pub fn stop(&self, gpu: &str) -> Result<()> {
        if let Some(slot) = self.slot(gpu, false)? {
            slot.try_lock()
                .map_err(|_| anyhow::anyhow!("Model Standby is currently rendering"))?
                .take();
        }
        Ok(())
    }

    pub fn release_other_devices(&self, current: &str) -> Result<()> {
        let ids: Vec<_> = self
            .servers
            .lock()
            .map_err(|_| anyhow::anyhow!("Cannot read Model Standby state"))?
            .keys()
            .filter(|id| id.as_str() != current)
            .cloned()
            .collect();
        for id in ids {
            self.stop(&id)?;
        }
        Ok(())
    }

    pub fn free(&self) -> Result<usize> {
        let servers: Vec<_> = self
            .servers
            .lock()
            .map_err(|_| anyhow::anyhow!("Cannot read Model Standby state"))?
            .values()
            .cloned()
            .collect();
        let mut count = 0;
        for server in servers {
            let mut server = server
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Model Standby is currently rendering"))?;
            // Stopping the process also releases the exclusive lsplug lease.
            if let Some(active) = server.take() {
                count += usize::from(!active.exited());
            }
        }
        Ok(count)
    }

    fn slot(&self, gpu: &str, insert: bool) -> Result<Option<Arc<Mutex<Option<Server>>>>> {
        let mut servers = self
            .servers
            .lock()
            .map_err(|_| anyhow::anyhow!("Cannot read Model Standby state"))?;
        if insert {
            Ok(Some(servers.entry(gpu.to_owned()).or_default().clone()))
        } else {
            Ok(servers.get(gpu).cloned())
        }
    }

    pub(super) fn render(
        &self,
        engine: &Tela,
        command: &Command,
        task: RenderTask<'_>,
        output: &Path,
        mut cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        let RenderTask {
            device, work, spec, ..
        } = task;
        let (startup, request) = request_from_cli(command)?;
        let key = ServerKey {
            binary: engine.binary.clone(),
            launcher: engine.launcher.clone(),
            models: engine.models.clone(),
            codecs: engine.codecs.iter().map(|(_, file)| file.clone()).collect(),
            startup,
        };
        let slot = self
            .slot(&device.uuid, true)?
            .context("Missing Model Standby slot")?;
        let mut slot = slot
            .lock()
            .map_err(|_| anyhow::anyhow!("Cannot open Model Standby slot"))?;
        let _activity = self.active.begin(&device.uuid, &key)?;
        if slot
            .as_ref()
            .is_none_or(|server| server.key != key || server.exited())
        {
            slot.take();
            engine.preflight(work, device, spec, &mut cancelled)?;
            *slot = Some(Server::start(engine, device, key, &mut cancelled)?);
        }
        let server = slot.as_ref().context("No Model Standby process")?;
        let result = server.render(request, work, output, &mut cancelled);
        if !matches!(result, Ok(true)) {
            slot.take(); // Confirm the process tree is gone before the GPU can accept another job.
        }
        result.map(|_| ())
    }
}

#[derive(PartialEq)]
struct ServerKey {
    binary: PathBuf,
    launcher: PathBuf,
    models: PathBuf,
    codecs: Vec<PathBuf>,
    startup: Vec<OsString>,
}

struct Server {
    key: ServerKey,
    address: String,
    token: String,
    client: Client,
    stopped: Arc<AtomicBool>,
    process: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(process) = self.process.take() {
            let _ = process.join();
        }
    }
}

impl Server {
    fn start(
        engine: &Tela,
        device: &Device,
        key: ServerKey,
        cancelled: &mut impl FnMut() -> Result<bool>,
    ) -> Result<Self> {
        let socket = TcpListener::bind(("127.0.0.1", 0))?;
        let address = socket.local_addr()?.to_string();
        let token = uuid::Uuid::new_v4().simple().to_string();
        let work = engine
            .cache
            .join(format!("warm-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&work)?;
        let mut command = launch::guard(&engine.launcher, &engine.command("serve", device)?);
        command
            .args(["--listen", &address, "--allow-local-paths", "--work-dir"])
            .arg(&work)
            .args(&key.startup)
            .env("TELA_API_KEY", &token)
            .current_dir(&work)
            .stdin(Stdio::null())
            .stdout(File::create(work.join("serve.log"))?)
            .stderr(File::create(work.join("serve.stderr.log"))?);
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(1))
            .timeout(Duration::from_secs(10))
            .build()?;
        let stopped = Arc::new(AtomicBool::new(false));
        let ending = stopped.clone();
        drop(socket);
        let process = thread::spawn(move || {
            let _ = ingod_process::run(&mut command, Duration::from_secs(24 * 3600), || {
                Ok(ending.load(Ordering::Acquire))
            });
        });
        let server = Self {
            key,
            address,
            token,
            client,
            stopped,
            process: Some(process),
        };
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            ensure!(!cancelled()?, "Cancelled while starting Model Standby");
            ensure!(
                !server.exited(),
                "Model Standby did not start: {}",
                log_tail(&work.join("serve.stderr.log"))
            );
            let ok = |route| {
                server
                    .request(reqwest::Method::GET, route)
                    .send()
                    .is_ok_and(|response| response.status().is_success())
            };
            if ok("/readyz") && ok("/v1/models") {
                return Ok(server);
            }
            ensure!(
                Instant::now() < deadline,
                "Model Standby is not ready: {}",
                log_tail(&work.join("serve.stderr.log"))
            );
            thread::sleep(Duration::from_millis(250));
        }
    }

    fn exited(&self) -> bool {
        self.process.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn request(&self, method: reqwest::Method, route: &str) -> RequestBuilder {
        self.client
            .request(method, format!("http://{}{route}", self.address))
            .bearer_auth(&self.token)
    }

    fn call(&self, request: RequestBuilder, operation: &str) -> Result<Value> {
        let reply = request
            .send()
            .map_err(|error| {
                // A connection can disappear before the launcher reports its child's exit.
                // The pool is dropped before retry, so an ambiguous POST cannot survive.
                if error.is_connect() || error.is_timeout() || error.is_request() || error.is_body()
                {
                    anyhow::Error::new(error)
                        .context(TransientRenderError("Lost Model Standby connection"))
                } else {
                    anyhow::Error::new(error)
                }
            })
            .with_context(|| format!("Model Standby: {operation}"))?;
        let code = reply.status();
        let mut body = String::new();
        reply
            .take(512 * 1024)
            .read_to_string(&mut body)
            .context(TransientRenderError("Incomplete Model Standby reply"))?;
        ensure!(
            code.is_success(),
            "Model Standby {operation} ({code}): {body}"
        );
        Ok(serde_json::from_str(&body)?)
    }

    fn render(
        &self,
        request: Value,
        work: &Path,
        output: &Path,
        cancelled: &mut impl FnMut() -> Result<bool>,
    ) -> Result<bool> {
        let mut log = File::create(work.join("tela.log"))?;
        let job = self.call(
            self.request(reqwest::Method::POST, "/v1/videos")
                .json(&request),
            "queue video",
        )?;
        let id = job["id"]
            .as_str()
            .filter(|id| {
                id.starts_with("vid_") && id.bytes().all(|n| n.is_ascii_alphanumeric() || n == b'_')
            })
            .context("Model Standby did not return a video ID")?;
        let route = format!("/v1/videos/{id}");
        let deadline = Instant::now() + Duration::from_secs(3 * 3600);
        let mut last = None;
        let mut watch = progress::Watch::new();
        loop {
            ensure!(!cancelled()?, "Cancelled Model Standby render");
            ensure!(Instant::now() < deadline, "Model Standby render timed out");
            let job = self
                .call(self.request(reqwest::Method::GET, &route), "read progress")
                .map_err(|e| {
                    if self.exited() {
                        e.context(TransientRenderError(
                            "Model Standby process exited during render",
                        ))
                    } else {
                        e
                    }
                })?;
            watch.check(job["progress"].as_u64().unwrap_or(0), Instant::now())?;
            let progress = job["progress"].as_u64();
            if progress != last {
                if let Some(percent) = progress {
                    writeln!(log, "Model Standby progress: {percent}%")?;
                }
                last = progress;
            }
            match job["status"].as_str() {
                Some("completed") => break,
                Some("queued" | "in_progress") => {}
                _ => anyhow::bail!("Model Standby failed: {}", job["error"]),
            }
            thread::sleep(Duration::from_millis(500));
        }
        let mut reply = self
            .request(reqwest::Method::GET, &format!("{route}/content"))
            .timeout(Duration::from_secs(60))
            .send()
            .context(TransientRenderError(
                "Unable to download Model Standby output",
            ))?
            .error_for_status()?;
        let length = reply.content_length();
        let mut file = File::create(output)?;
        copy_content(&mut reply, &mut file, length)?;
        file.sync_all()?;
        // Once the file is durable, a failed cleanup should retire only the server.
        let cleaned = self
            .request(reqwest::Method::DELETE, &route)
            .send()
            .and_then(|r| r.error_for_status());
        if let Err(error) = cleaned {
            eprintln!("Stopping Model Standby server after unsuccessful cleanup: {error}");
            return Ok(false);
        }
        Ok(true)
    }
}

fn copy_content(
    source: &mut impl Read,
    target: &mut impl Write,
    length: Option<u64>,
) -> Result<()> {
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = source
            .read(&mut buffer)
            .context(TransientRenderError("Interrupted Model Standby download"))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(
            total < 2 * 1024 * 1024 * 1024,
            "Model Standby output too large"
        );
        target.write_all(&buffer[..n])?;
    }
    if total == 0 || length.is_some_and(|expected| expected != total) {
        return Err(TransientRenderError("Incomplete Model Standby output").into());
    }
    Ok(())
}

fn request_from_cli(command: &Command) -> Result<(Vec<OsString>, Value)> {
    let args: Vec<_> = command.get_args().skip(1).collect();
    ensure!(
        args.as_chunks::<2>().1.is_empty(),
        "This Tela operation is not supported in Model Standby"
    );
    let mut startup = Vec::new();
    let mut fields = serde_json::Map::new();
    let mut refs = Vec::new();
    let mut options = Vec::new();
    for pair in args.as_chunks::<2>().0 {
        let key = pair[0].to_str().context("Invalid Tela argument")?;
        let value = pair[1].to_str().context("Invalid UTF-8 Tela argument")?;
        match key {
            // A served take is always an MP4 whose comment the app rewrites with its own record.
            "--models" | "--device" | "--preview" | "--preview-scale" | "--metadata" | "-o" => {}
            // Tela loads a LoRA and a DWD adapter when the server starts; a request may not name one.
            "--checkpoint" | "--text-encoder" | "--quant" | "--vram-budget" | "--ram-budget"
            | "--spill-dir" | "--lora" | "--dwd-adapter" | "--image-vae" => {
                startup.extend(pair.iter().map(|arg| arg.to_os_string()));
            }
            "--prompt" | "--prompt-neg" => {
                let path = value
                    .strip_prefix('@')
                    .context("Expected a local prompt file")?;
                let text = ingod_process::read_text(Path::new(path), 24_000)?;
                fields.insert(key[2..].into(), json!(text));
            }
            "--size" | "--pix-fmt" => {
                fields.insert(key[2..].into(), json!(value));
            }
            "--frames" | "--seed" | "--crf" => {
                fields.insert(key[2..].into(), json!(value.parse::<i64>()?));
            }
            "--ref" => refs.push(value.to_owned()),
            // Over HTTP a soundtrack file is sent as a reference and `audio` says how to use it.
            "--audio" => match value {
                _ if ["generate", "none", "forced"]
                    .iter()
                    .any(|mode| value == *mode || value.starts_with(&format!("{mode}:"))) =>
                {
                    fields.insert("audio".into(), json!(value));
                }
                _ => {
                    let (path, window) = audio_window(value);
                    refs.push(path.to_owned());
                    let mode = window.map_or("forced".to_owned(), |w| format!("forced:{w}"));
                    fields.insert("audio".into(), json!(mode));
                }
            },
            _ => options.push(format!(
                "{}={value}",
                key.strip_prefix("--")
                    .context("Unsupported Model Standby argument")?
            )),
        }
    }
    fields.insert("refs".into(), json!(refs));
    fields.insert("options".into(), json!(options));
    Ok((startup, Value::Object(fields)))
}

/// `path:STARTs-ENDs` → (path, Some("STARTs-ENDs")); a Windows drive colon is not a window.
fn audio_window(value: &str) -> (&str, Option<&str>) {
    if let Some((path, window)) = value.rsplit_once(':')
        && let Some((start, end)) = window.split_once('-')
        && [start, end]
            .iter()
            .all(|n| n.strip_suffix('s').unwrap_or(n).parse::<f64>().is_ok())
    {
        return (path, Some(window));
    }
    (value, None)
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    #[test]
    fn a_soundtrack_file_is_a_forced_audio_reference() -> Result<()> {
        let mut cmd = Command::new("tela");
        cmd.args(["render", "--ref", r"D:\a\hero.png", "--audio", r"D:\a\speech.wav"]);
        let (_, request) = request_from_cli(&cmd)?;
        assert_eq!(request["audio"], "forced");
        assert_eq!(request["refs"], json!([r"D:\a\hero.png", r"D:\a\speech.wav"]));
        let mut cmd = Command::new("tela");
        cmd.args(["render", "--audio", r"D:\a\speech.wav:1.5s-6s", "--seed", "1"]);
        let (_, request) = request_from_cli(&cmd)?;
        assert_eq!(request["audio"], "forced:1.5s-6s");
        assert_eq!(request["refs"], json!([r"D:\a\speech.wav"]));
        let mut cmd = Command::new("tela");
        cmd.args(["render", "--audio", "generate"]);
        assert_eq!(request_from_cli(&cmd)?.1["audio"], "generate");
        Ok(())
    }

    #[test]
    fn a_dwd_adapter_goes_to_server_startup_not_to_the_request() -> Result<()> {
        let mut command = Command::new("tela");
        command.args(["render", "--checkpoint", "m.safetensors", "--dwd-adapter", "a.safetensors", "--steps", "4"]);
        let (startup, request) = request_from_cli(&command)?;
        assert!(startup.iter().any(|arg| arg == "--dwd-adapter"));
        assert!(!request["options"].to_string().contains("dwd"));
        Ok(())
    }

    #[test]
    fn a_lora_goes_to_server_startup_not_to_the_request() -> Result<()> {
        let mut cmd = Command::new("tela");
        cmd.args(["render", "--size", "480x864", "--lora", "pika.safetensors:1", "--seed", "7"]);
        let (startup, request) = request_from_cli(&cmd)?;
        assert_eq!(startup, ["--lora", "pika.safetensors:1"]);
        assert_eq!(request["options"], json!([]));
        assert_eq!(request["seed"], 7);
        Ok(())
    }
    #[test]
    fn interrupted_download_retries_but_write_failure_does_not() {
        let mut output = vec![];
        let result = copy_content(&mut &b"short"[..], &mut output, Some(10));
        assert!(result.unwrap_err().is::<TransientRenderError>());
        assert!(
            copy_content(&mut &b""[..], &mut output, None)
                .unwrap_err()
                .is::<TransientRenderError>()
        );
        assert!(copy_content(&mut &b"ok"[..], &mut output, Some(2)).is_ok());
        assert!(
            !copy_content(&mut &b"ok"[..], &mut &mut [0u8; 0][..], Some(2))
                .unwrap_err()
                .is::<TransientRenderError>()
        );
    }
    #[test]
    fn release_idle_slots_leaves_no_process() -> Result<()> {
        let pool = WarmPool::default();
        pool.slot("a", true)?;
        pool.slot("b", true)?;
        pool.release_other_devices("a")?;
        pool.stop("a")?;
        assert_eq!(pool.free()?, 0);
        Ok(())
    }
}
