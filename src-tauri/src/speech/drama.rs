// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Drama-3 Thai, Built with Fish Audio: Thai lines spoken by the audio.cpp server the person
//! installed with the model (the app ships neither). The server runs on a free local port for one
//! batch of lines and stops right after, so its memory is back before the next render.

use crate::desktop::{ComputeSlot, Desktop, in_job};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{ModelKind, Settings};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(crate) const FOLDER: &str = "drama-3-thai";
pub(crate) const SERVER: &str = "audiocpp_server.exe";
pub(crate) const PAGE: &str = "https://huggingface.co/SanookAi/drama-3-thai";
pub(crate) const LICENSE: &str = "https://huggingface.co/SanookAi/drama-3-thai/blob/main/LICENSE";

/// The editions, best first, with the GPU memory each needs (MiB) to stay fully on the card.
pub(crate) const EDITIONS: [(&str, &str, u64); 4] = [
    ("Max", "drama3-thai-max-12gb.gguf", 12_000),
    ("Pro", "drama3-thai-pro-8gb.gguf", 7_600),
    ("Turbo", "drama3-thai-turbo-8gb.gguf", 7_600),
    ("Any GPU", "drama3-thai-anygpu-4gb.gguf", 3_500),
];

pub(crate) fn folder(settings: &Settings) -> PathBuf {
    settings.model_dir(ModelKind::Tts).join(FOLDER)
}

/// The runtime: the path set in Settings, else the model folder's runtime (or bin) folder.
pub(crate) fn runtime(settings: &Settings) -> Option<PathBuf> {
    let set = settings.speech.drama3_runtime.trim();
    let base = folder(settings);
    let candidates = if set.is_empty() {
        vec![base.join("runtime").join(SERVER), base.join("bin").join(SERVER), base.join(SERVER)]
    } else {
        vec![PathBuf::from(set)]
    };
    candidates.into_iter().find(|path| {
        path.is_absolute()
            && path.is_file()
            && path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(SERVER))
    })
}

/// The edition to use on a card with `vram_mib`: the one chosen in Settings when it is there
/// (empty = Any GPU), otherwise ("auto", or the chosen one missing) the best one that fits, else
/// the smallest there.
pub(crate) fn edition(dir: &Path, vram_mib: u64, chosen: &str) -> Option<(&'static str, PathBuf)> {
    let present: Vec<_> = EDITIONS
        .iter()
        .filter(|(_, file, _)| dir.join(file).is_file())
        .collect();
    let chosen = match chosen.trim() {
        "" => "Any GPU",
        name => name,
    };
    present
        .iter()
        .find(|(name, _, _)| name.eq_ignore_ascii_case(chosen))
        .or_else(|| present.iter().find(|(_, _, need)| *need <= vram_mib))
        .or(present.last())
        .map(|(name, file, _)| (*name, dir.join(file)))
}

/// Lines in Thai script go to Drama-3.
pub(crate) fn is_thai(text: &str) -> bool {
    text.chars().any(|c| ('\u{0E01}'..='\u{0E5B}').contains(&c))
}

pub(crate) struct Ready {
    pub edition: &'static str,
    model: PathBuf,
    server: PathBuf,
    gpu: ingod_contracts::Device,
}

/// Drama-3 can speak now: the terms are accepted, the runtime, a model and a CUDA GPU are there.
pub(crate) fn ready(settings: &Settings) -> Result<Ready> {
    ensure!(settings.speech.drama3_terms, "Drama-3 Thai: accept its terms in Settings first");
    let server = runtime(settings).context("Drama-3 Thai: the audio.cpp runtime is not installed")?;
    let gpu = ingod_tela::configured_devices(settings)
        .into_iter()
        .find(|device| device.enabled)
        .context("Drama-3 Thai needs an NVIDIA GPU")?;
    let (edition, model) = edition(&folder(settings), gpu.total_mib, &settings.speech.drama3_edition)
        .context("Drama-3 Thai: no model file in Models\\TTS\\drama-3-thai")?;
    Ok(Ready { edition, model, server, gpu })
}

/// What the app sees of Drama-3 Thai: terms, runtime, the editions on disk and the one it speaks with.
pub(crate) fn status(settings: &Settings) -> serde_json::Value {
    let dir = folder(settings);
    let present: Vec<_> = EDITIONS
        .iter()
        .filter(|(_, file, _)| dir.join(file).is_file())
        .map(|(name, file, _)| serde_json::json!({"edition": name, "file": dir.join(file)}))
        .collect();
    let (ready, problem, edition) = match ready(settings) {
        Ok(ready) => (true, String::new(), Some(ready.edition)),
        Err(error) => (false, format!("{error:#}"), None),
    };
    serde_json::json!({
        "terms_accepted": settings.speech.drama3_terms,
        "runtime": runtime(settings),
        "folder": dir,
        "editions": present,
        "chosen": if settings.speech.drama3_edition.trim().is_empty() { "Any GPU" } else { settings.speech.drama3_edition.trim() },
        "speaks_with": edition,
        "exact_voice": settings.speech.exact_voice,
        "ready": ready,
        "problem": problem,
    })
}

/// One line to speak: its text, the reference voice, that voice's own words, the pause before it.
pub(crate) struct Line {
    pub text: String,
    pub reference: PathBuf,
    pub reference_text: String,
    pub gap_ms: u32,
}

/// Speak `lines` into `work`: speech.wav (all of them with their pauses), and line-N.wav each when
/// `each` is set, as the VoxCPM script does.
pub(crate) fn speak(desktop: &Desktop, ready: &Ready, lines: &[Line], work: &Path, each: bool) -> Result<()> {
    let _gpu_guard = if in_job() {
        None
    } else {
        Some(desktop.hold_gpu(&ready.gpu.uuid)?.context("GPU กำลังเรนเดอร์")?)
    };
    let _slot: ComputeSlot = desktop.reserve_compute()?;
    speak_on(&ready.server, &ready.model, &ready.gpu.uuid, lines, work, each)
}

fn speak_on(server_exe: &Path, model: &Path, gpu: &str, lines: &[Line], work: &Path, each: bool) -> Result<()> {
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let log = work.join("drama3.log");
    let mut command = Command::new(server_exe);
    command
        .args(["--no-ui", "--host", "127.0.0.1", "--port", &port.to_string()])
        .arg("--model")
        .arg(model)
        .args(["--family", "fish_drama3", "--model-id", "drama-3", "--task", "clon", "--mode", "streaming"])
        .args(["--backend", "cuda", "--busy-timeout-ms", "600000"])
        .arg("--log-file")
        .arg(&log)
        .current_dir(server_exe.parent().context("Drama-3 runtime folder")?)
        .envs((!gpu.is_empty()).then_some(("CUDA_VISIBLE_DEVICES", gpu)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut server = ingod_process::Service::spawn(&mut command)?;
    let base = format!("http://127.0.0.1:{port}");
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(900))
        .build()?;
    let started = Instant::now();
    loop {
        ensure!(server.running(), "Drama-3 Thai stopped while loading: {}", last_line(&log));
        if client
            .get(format!("{base}/health"))
            .timeout(Duration::from_secs(2))
            .send()
            .is_ok_and(|reply| reply.status().is_success())
        {
            break;
        }
        ensure!(started.elapsed() < Duration::from_secs(180), "Drama-3 Thai did not start in 3 minutes");
        std::thread::sleep(Duration::from_millis(300));
    }
    let mut all: Vec<i16> = Vec::new();
    let mut rate = 44_100;
    for (index, line) in lines.iter().enumerate() {
        let (samples, line_rate) = say(&client, &base, line, index)
            .with_context(|| format!("Drama-3 Thai line {}: {}", index + 1, last_line(&log)))?;
        ensure!(samples.len() > line_rate as usize / 10, "Drama-3 Thai returned no voice on line {}", index + 1);
        rate = line_rate;
        if each {
            write_wav(&work.join(format!("line-{index}.wav")), rate, &samples)?;
            all.extend(std::iter::repeat_n(0, (u64::from(rate) * u64::from(line.gap_ms) / 1000) as usize));
        }
        all.extend(samples);
    }
    drop(server);
    write_wav(&work.join("speech.wav"), rate, &all)
}

fn say(client: &reqwest::blocking::Client, base: &str, line: &Line, index: usize) -> Result<(Vec<i16>, u32)> {
    let reference = json!([{
        "text": line.reference_text,
        "audio_path": line.reference.to_string_lossy().replace('\\', "/"),
    }]);
    let tokens = (line.text.chars().count() * 4).max(960);
    let body = json!({
        "model": "drama-3",
        "stream_format": "sse",
        "out_format": "pcm16",
        "request": {"text": line.text, "options": {
            "multi_reference_cond": reference.to_string(),
            "temperature": "0.7", "top_p": "0.9", "top_k": "4097",
            "seed": (42 + index).to_string(),
            "max_tokens": tokens.to_string(),
            "text_chunk_size": "2000",
        }},
    });
    let reply = client.post(format!("{base}/v1/tasks/stream")).json(&body).send()?;
    let status = reply.status();
    ensure!(status.is_success(), "HTTP {status}");
    let mut samples = Vec::new();
    let mut rate = 44_100_u32;
    for text in BufReader::new(reply).lines() {
        let text = text?;
        let Some(data) = text.strip_prefix("data:").map(str::trim) else { continue };
        if !data.starts_with('{') {
            continue;
        }
        let event: Value = serde_json::from_str(data)?;
        let kind = event["type"].as_str().unwrap_or_default();
        if kind.contains("error") || !event["error"].is_null() {
            bail!("{}", event["error"].to_string().chars().take(300).collect::<String>());
        }
        let audio = &event["event"]["audio"];
        let encoded = audio["data"].as_str().or(audio.as_str());
        if let Some(encoded) = encoded {
            if let Some(found) = audio["sample_rate"].as_u64() {
                rate = u32::try_from(found)?;
            }
            let bytes = decode_base64(encoded)?;
            let (found, pcm) = pcm_of(&bytes)?;
            if let Some(found) = found {
                rate = found;
            }
            samples.extend(pcm.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)));
        }
        if kind == "task.stream.done" {
            break;
        }
    }
    Ok((samples, rate))
}

pub(crate) fn last_line(log: &Path) -> String {
    ingod_process::read_text(log, 4 << 20)
        .unwrap_or_default()
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .chars()
        .take(300)
        .collect()
}

/// The 16-bit samples of one streamed piece. The server sends each piece as a whole WAV file;
/// its header read as sound is a click every piece (heard as hiss), so only the data chunk is kept.
pub(crate) fn pcm_of(bytes: &[u8]) -> Result<(Option<u32>, &[u8])> {
    if !bytes.starts_with(b"RIFF") {
        return Ok((None, bytes));
    }
    ensure!(bytes.get(8..12) == Some(b"WAVE".as_slice()), "Drama-3 Thai sent a RIFF piece that is not WAVE");
    let (mut at, mut rate) = (12_usize, None);
    while let Some(head) = bytes.get(at..at + 8) {
        let size = u32::from_le_bytes(head[4..8].try_into()?) as usize;
        let body = at + 8;
        if &head[..4] == b"fmt " {
            let fmt = bytes.get(body..body + 16).context("Drama-3 Thai sent a short WAV header")?;
            ensure!(u16::from_le_bytes([fmt[14], fmt[15]]) == 16, "Drama-3 Thai sent audio that is not 16-bit");
            ensure!(u16::from_le_bytes([fmt[2], fmt[3]]) == 1, "Drama-3 Thai sent audio that is not mono");
            rate = Some(u32::from_le_bytes(fmt[4..8].try_into()?));
        } else if &head[..4] == b"data" {
            let end = (body + size).min(bytes.len());
            return Ok((rate, &bytes[body..end]));
        }
        at = body + size + (size & 1);
    }
    bail!("Drama-3 Thai sent a WAV piece with no sound data")
}

fn decode_base64(text: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0_u32, 0_u32);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => bail!("Drama-3 Thai sent audio that is not base64"),
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

pub(crate) fn write_wav(path: &Path, rate: u32, samples: &[i16]) -> Result<()> {
    let data = u32::try_from(samples.len() * 2)?;
    let mut file = File::create(path)?;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16_u32.to_le_bytes())?;
    file.write_all(&1_u16.to_le_bytes())?;
    file.write_all(&1_u16.to_le_bytes())?;
    file.write_all(&rate.to_le_bytes())?;
    file.write_all(&(rate * 2).to_le_bytes())?;
    file.write_all(&2_u16.to_le_bytes())?;
    file.write_all(&16_u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data.to_le_bytes())?;
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    file.write_all(&bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_gpu_by_default_else_the_chosen_or_best_fitting_edition() {
        let dir = tempfile::tempdir().unwrap();
        assert!(edition(dir.path(), 32_000, "").is_none());
        std::fs::write(dir.path().join("drama3-thai-anygpu-4gb.gguf"), b"x").unwrap();
        std::fs::write(dir.path().join("drama3-thai-max-12gb.gguf"), b"x").unwrap();
        assert_eq!(edition(dir.path(), 32_000, "").unwrap().0, "Any GPU");
        assert_eq!(edition(dir.path(), 32_000, "Max").unwrap().0, "Max");
        assert_eq!(edition(dir.path(), 32_000, "auto").unwrap().0, "Max");
        assert_eq!(edition(dir.path(), 8_000, "auto").unwrap().0, "Any GPU");
        // Too small for every edition: the smallest one there still runs (partly off the card).
        assert_eq!(edition(dir.path(), 2_000, "auto").unwrap().0, "Any GPU");
        // The chosen edition is missing: the best one that fits.
        assert_eq!(edition(dir.path(), 32_000, "Pro").unwrap().0, "Max");
        std::fs::remove_file(dir.path().join("drama3-thai-anygpu-4gb.gguf")).unwrap();
        assert_eq!(edition(dir.path(), 8_000, "").unwrap().0, "Max");
    }

    /// Runs only with INGOD_TEST_DRAMA3_SERVER, INGOD_TEST_DRAMA3_MODEL, INGOD_TEST_DRAMA3_REF
    /// (a WAV) and INGOD_TEST_DRAMA3_REF_TEXT set.
    #[test]
    fn speaks_thai_lines_into_wavs() -> Result<()> {
        let Ok(server) = std::env::var("INGOD_TEST_DRAMA3_SERVER") else { return Ok(()) };
        let model = std::env::var("INGOD_TEST_DRAMA3_MODEL")?;
        let reference = PathBuf::from(std::env::var("INGOD_TEST_DRAMA3_REF")?);
        let reference_text = std::env::var("INGOD_TEST_DRAMA3_REF_TEXT")?;
        let work = tempfile::tempdir()?;
        let lines = ["เฮ้ย! ระวังข้างหลัง", "มันมาอีกตัวแล้ว รีบหนีเร็ว!"].map(|text| Line {
            text: text.into(),
            reference: reference.clone(),
            reference_text: reference_text.clone(),
            gap_ms: 250,
        });
        speak_on(Path::new(&server), Path::new(&model), "", &lines, work.path(), true)?;
        for name in ["line-0.wav", "line-1.wav", "speech.wav"] {
            let size = std::fs::metadata(work.path().join(name))?.len();
            assert!(size > 44 + 44_100, "{name} is {size} bytes");
        }
        if let Ok(keep) = std::env::var("INGOD_TEST_DRAMA3_KEEP") {
            std::fs::copy(work.path().join("speech.wav"), keep)?;
        }
        Ok(())
    }

    #[test]
    fn streamed_wav_pieces_lose_their_headers() {
        let samples: Vec<u8> = [100_i16, -200, 300].iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut piece = Vec::new();
        piece.extend(b"RIFF");
        piece.extend(u32::try_from(36 + samples.len()).unwrap().to_le_bytes());
        piece.extend(b"WAVEfmt ");
        piece.extend(16_u32.to_le_bytes());
        piece.extend(1_u16.to_le_bytes());
        piece.extend(1_u16.to_le_bytes());
        piece.extend(44_100_u32.to_le_bytes());
        piece.extend(88_200_u32.to_le_bytes());
        piece.extend(2_u16.to_le_bytes());
        piece.extend(16_u16.to_le_bytes());
        piece.extend(b"data");
        piece.extend(u32::try_from(samples.len()).unwrap().to_le_bytes());
        piece.extend(&samples);
        assert_eq!(pcm_of(&piece).unwrap(), (Some(44_100), samples.as_slice()));
        assert_eq!(pcm_of(&samples).unwrap(), (None, samples.as_slice()));
    }

    #[test]
    fn thai_lines_and_base64_audio() {
        assert!(is_thai("เฮ้ย ระวัง!"));
        assert!(!is_thai("Watch out!"));
        assert_eq!(decode_base64("AAH/fw==").unwrap(), vec![0, 1, 255, 127]);
        assert_eq!(decode_base64("aGVsbG8").unwrap(), b"hello");
    }
}
