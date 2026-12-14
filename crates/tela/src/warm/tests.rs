// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Loopback-only fixture. Neither the launcher nor the model process is run.
use super::*;
use std::io::{BufRead, BufReader};

fn serve_request(socket: &TcpListener, response: &str, status: u16) -> Result<String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        match socket.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(e) => return Err(e.into()),
        }
    };
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut input = BufReader::new(&stream);
    let mut path = String::new();
    input.read_line(&mut path)?;
    let mut size = 0usize;
    loop {
        let mut field = String::new();
        ensure!(input.read_line(&mut field)? > 0, "Unexpected end");
        if field == "\r\n" {
            break;
        }
        if let Some(value) = field.to_ascii_lowercase().strip_prefix("content-length:") {
            size = value.trim().parse()?;
        }
    }
    ensure!(size < 65536, "Unexpected request");
    let mut body = vec![0; size];
    input.read_exact(&mut body)?;
    if path.starts_with("POST") {
        let fields: Value = serde_json::from_slice(&body)?;
        assert_eq!(fields["prompt"], "ตัวอย่าง");
        assert_eq!(fields["frames"], 73);
    }
    write!(
        stream,
        "HTTP/1.1 {status} fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
        response.len()
    )?;
    Ok(path)
}

fn fixture(
    engine: &Tela,
    startup: Vec<OsString>,
    cleanup: u16,
) -> Result<(Server, JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let address = listener.local_addr()?.to_string();
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = stopped.clone();
    let process = thread::spawn(move || {
        while !flag.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(2))
        }
    });
    let responding = thread::spawn(move || {
        for (path, body, status) in [
            ("POST /v1/videos ", r#"{"id":"vid_1"}"#, 200),
            (
                "GET /v1/videos/vid_1 ",
                r#"{"status":"completed","progress":100}"#,
                200,
            ),
            ("GET /v1/videos/vid_1/content ", "fixture-result", 200),
            ("DELETE /v1/videos/vid_1 ", "{}", cleanup),
        ] {
            let request = serve_request(&listener, body, status)?;
            ensure!(request.starts_with(path), "Unexpected request {request}");
        }
        Ok(())
    });
    let key = ServerKey {
        binary: engine.binary.clone(),
        launcher: engine.launcher.clone(),
        models: engine.models.clone(),
        codecs: vec![],
        startup,
    };
    let server = Server {
        key,
        address,
        stopped,
        token: uuid::Uuid::new_v4().to_string(),
        client: Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(4))
            .build()?,
        process: Some(process),
    };
    Ok((server, responding))
}

#[test]
fn reuse_on_success_and_retire_after_failed_cleanup_without_losing_content() -> Result<()> {
    let work = std::env::temp_dir().join(format!("standby-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&work)?;
    let work = dunce::canonicalize(work)?;
    let engine = Tela {
        binary: work.join("absent.exe"),
        launcher: work.join("absent-launcher.exe"),
        version: VERSION,
        models: work.clone(),
        cache: work.clone(),
        data: work.clone(),
        temp: work.clone(),
        inputs: Vec::new(),
        codec_dirs: vec![],
    };
    let device = Device {
        id: "0".into(),
        uuid: "fixture".into(),
        name: "cpu".into(),
        total_mib: 8192,
        used_mib: 0,
        temperature_c: None,
        gpu_percent: None,
        compute_capability: None,
        enabled: true,
    };
    let prompt = work.join("prompt.txt");
    let components = [
        (
            "diffusion_models",
            "minimax_h3_fl2va_pruned_int8_convrot.safetensors",
        ),
        (
            "text_encoders",
            "qwen3vl_32b_minimax_h3_int8_convrot.safetensors",
        ),
        ("vae", "minimax_h3_video_vae_int8_convrot.safetensors"),
    ];
    for (folder, file) in components {
        fs::create_dir(work.join(folder))?;
        fs::write(work.join(folder).join(file), b"fixture-header")?;
    }
    let spec = ingod_contracts::StandbyMode::On.apply(&RenderSpec {
        prompt: "ตัวอย่าง".into(),
        vram_gib: Some(6),
        ram_gib: Some(10),
        ..Default::default()
    });
    let settings = Settings::default();
    let task = RenderTask {
        settings: &settings,
        spec: &spec,
        device: &device,
        work: &work,
        source: None,
        canvas_frames: None,
    };
    let output = work.join("take.mp4");
    let cmd = engine.prepare_command(task, &output)?;
    for cleanup in [200, 500] {
        let pool = WarmPool::default();
        let (startup, _) = request_from_cli(&cmd)?;
        let (server, responder) = fixture(&engine, startup, cleanup)?;
        *pool.slot(&device.uuid, true)?.unwrap().lock().unwrap() = Some(server);
        assert_eq!(engine.render(task, &pool, || {}, || Ok(false))?, output);
        let receipt: Value = serde_json::from_slice(&fs::read(work.join("tela-request.json"))?)?;
        assert_eq!(receipt["transport"], "serve");
        assert_eq!(receipt["engine_version"], VERSION);
        assert_eq!(receipt["arguments"][0], "render");
        responder.join().unwrap()?;
        assert_eq!(fs::read_to_string(&output)?, "fixture-result");
        assert_eq!(pool.snapshot()?.len(), usize::from(cleanup == 200));
        assert_eq!(pool.free()?, usize::from(cleanup == 200));
        assert!(pool.snapshot()?.is_empty());
    }
    for file in [prompt, output, work.join("tela.log")] {
        fs::remove_file(file)?;
    }
    for (folder, file) in components {
        fs::remove_file(work.join(folder).join(file))?;
        fs::remove_dir(work.join(folder))?;
    }
    fs::remove_file(work.join("tela-request.json"))?;
    fs::remove_dir(work)?;
    Ok(())
}
