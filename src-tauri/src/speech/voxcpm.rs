// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! VoxCPM2 voices (OpenBMB, Apache-2.0) on audio.cpp (ShugoAI, Apache-2.0), with no Python. The
//! model is the q8_0 GGUF of audio-cpp/audio.cpp-gguf and the runtime is audio.cpp's portable
//! Windows build (CPU, and Vulkan for a GPU) in the model folder's `runtime` folder; both come
//! from the model checklist. The server runs on a free local port for one batch of lines and stops
//! right after.

use super::drama::{is_thai, last_line, pcm_of, write_wav};
use crate::desktop::{Desktop, in_job};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{BrainProvider, Settings, SpeechDevice};
use serde_json::{Value, json};
use std::{
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(crate) const MODEL: &str = "voxcpm2-q8_0.gguf";
pub(crate) const SERVER: &str = "audiocpp_server.exe";
/// What the model folder must hold, as `Pack::weights` checks it.
pub(crate) const FILES: [&str; 2] = [MODEL, "runtime/audiocpp_server.exe"];

/// One line to say: its words, a voice description (empty for none), the voice to copy, and the
/// pause before it in the joined file.
pub(crate) struct Line {
    pub text: String,
    pub style: String,
    pub reference: Option<PathBuf>,
    pub gap_ms: u32,
}

/// Say `lines` with the model in `dir` into `work`: speech.wav (all of them with their pauses), and
/// line-N.wav each when `each` is set.
pub(crate) fn speak(
    desktop: &Desktop,
    settings: &Settings,
    dir: &Path,
    device: SpeechDevice,
    lines: &[Line],
    work: &Path,
    each: bool,
) -> Result<()> {
    let server = dir.join("runtime").join(SERVER);
    let model = dir.join(MODEL);
    ensure!(
        server.is_file() && model.is_file(),
        "VoxCPM2 ยังติดตั้งไม่ครบ (โมเดล {MODEL} และ runtime) ติดตั้งจากคลัง Model"
    );
    let gpu = if device == SpeechDevice::Cuda {
        Some(
            ingod_tela::configured_devices(settings)
                .into_iter()
                .find(|device| device.enabled)
                .context("ไม่มี GPU ที่เลือกไว้")?,
        )
    } else {
        None
    };
    // A render job's own voices run on the GPU that job already holds.
    let _gpu = match &gpu {
        Some(gpu) if !in_job() => Some(desktop.hold_gpu(&gpu.uuid)?.context("GPU กำลังเรนเดอร์")?),
        _ => None,
    };
    let _slot = gpu.as_ref().map(|_| desktop.reserve_compute()).transpose()?;
    let log = work.join("voxcpm2.log");
    let (server, base) = match &gpu {
        Some(gpu) => start(&server, &model, Some(&gpu.name), &log).or_else(|error| {
            eprintln!("VoxCPM2 on the GPU (Vulkan) did not start, using the CPU: {error:#}");
            start(&server, &model, None, &log)
        })?,
        None => start(&server, &model, None, &log)?,
    };
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(1800))
        .build()?;
    let mut all: Vec<i16> = Vec::new();
    let mut rate = 48_000;
    for (index, line) in lines.iter().enumerate() {
        let (samples, line_rate) = say(&client, &base, line, index)
            .with_context(|| format!("VoxCPM2 line {}: {}", index + 1, last_line(&log)))?;
        ensure!(
            samples.len() > line_rate as usize / 10,
            "VoxCPM2 returned no voice on line {}",
            index + 1
        );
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

/// Start the server on a free port, on the CPU or on the named GPU through Vulkan, and wait until
/// it answers.
fn start(server: &Path, model: &Path, gpu: Option<&str>, log: &Path) -> Result<(ingod_process::Service, String)> {
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let mut command = Command::new(server);
    command
        .args(["--no-ui", "--host", "127.0.0.1", "--port", &port.to_string()])
        .arg("--model")
        .arg(model)
        .args(["--family", "voxcpm2", "--model-id", "voxcpm2", "--task", "tts", "--mode", "offline"])
        .args(["--threads", &ingod_onnx::threads(8).to_string(), "--busy-timeout-ms", "1800000"])
        .arg("--log-file")
        .arg(log)
        .current_dir(server.parent().context("VoxCPM2 runtime folder")?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match gpu {
        Some(name) => command.args(["--backend", "vulkan", "--device-name", name]),
        None => command.args(["--backend", "cpu"]),
    };
    let mut service = ingod_process::Service::spawn(&mut command)?;
    let base = format!("http://127.0.0.1:{port}");
    let client = reqwest::blocking::Client::new();
    let started = Instant::now();
    loop {
        ensure!(service.running(), "VoxCPM2 stopped while starting: {}", last_line(log));
        if client
            .get(format!("{base}/health"))
            .timeout(Duration::from_secs(2))
            .send()
            .is_ok_and(|reply| reply.status().is_success())
        {
            return Ok((service, base));
        }
        ensure!(started.elapsed() < Duration::from_secs(120), "VoxCPM2 did not start in 2 minutes");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The request for one line: the app's VoxCPM2 settings (10 flow steps, guidance 2.0), a voice
/// description in front of the words, and the voice to copy.
fn request(line: &Line, index: usize) -> Value {
    let style = line.style.trim();
    let input = if style.is_empty() { line.text.clone() } else { format!("({style}){}", line.text) };
    let mut body = json!({
        "model": "voxcpm2",
        "input": input,
        "seed": 1234 + index,
        "options": {"num_inference_steps": "10", "guidance_scale": "2.0"},
    });
    if let Some(reference) = &line.reference {
        body["voice_ref"] = json!(reference.to_string_lossy().replace('\\', "/"));
    }
    body
}

fn say(client: &reqwest::blocking::Client, base: &str, line: &Line, index: usize) -> Result<(Vec<i16>, u32)> {
    let reply = client
        .post(format!("{base}/v1/audio/speech"))
        .json(&request(line, index))
        .send()?;
    let status = reply.status();
    let bytes = reply.bytes()?;
    ensure!(
        status.is_success(),
        "HTTP {status} {}",
        String::from_utf8_lossy(&bytes).chars().take(300).collect::<String>()
    );
    let (rate, pcm) = pcm_of(&bytes)?;
    let samples = pcm.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect();
    Ok((samples, rate.context("VoxCPM2 sent sound without a WAV header")?))
}

/// The voice description in English. VoxCPM2 reads a description written in Thai out loud as part
/// of the line, so a Thai one is put into English first: by the ChatGPT account when that is the
/// brain, otherwise (or when it fails) with the word list below, which keeps the words it knows.
pub(crate) fn english_style(desktop: &Desktop, settings: &Settings, style: &str) -> String {
    if !is_thai(style) {
        return style.to_owned();
    }
    if settings.brain.provider == BrainProvider::Subscription {
        match translate(desktop, settings, style) {
            Ok(english) => return english,
            Err(error) => eprintln!("Voice description not translated by the brain, using the word list: {error:#}"),
        }
    }
    word_list(style)
}

fn translate(desktop: &Desktop, settings: &Settings, style: &str) -> Result<String> {
    let answer = crate::brain::chat(
        desktop,
        settings,
        settings.prompt_model(),
        json!([
            {"role": "system", "content": "Translate the voice description into short plain English for a text-to-speech voice designer: who speaks (gender, age), the sound of the voice, the mood and the pace. Reply with the description only, on one line, with no quotes and no brackets."},
            {"role": "user", "content": style},
        ]),
    )?;
    let english = one_line(&answer);
    ensure!(!english.is_empty() && !is_thai(&english), "the answer was not an English description");
    Ok(english)
}

/// The first line, without quotes or brackets, at most 300 characters.
fn one_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    let clean: String = line
        .chars()
        .map(|c| match c {
            '(' | ')' | '[' | ']' => ',',
            other => other,
        })
        .filter(|c| !matches!(c, '"' | '“' | '”'))
        .take(300)
        .collect();
    clean.trim_matches(|c: char| c.is_whitespace() || c == ',').to_owned()
}

/// Thai voice words and their English, longest first where one holds another.
const WORDS: &[(&str, &str)] = &[
    ("เด็กผู้หญิง", "little girl"), ("เด็กผู้ชาย", "little boy"), ("ผู้หญิง", "woman"), ("ผู้ชาย", "man"),
    ("หญิงสาว", "young woman"), ("ชายหนุ่ม", "young man"), ("หญิงชรา", "elderly woman"), ("ชายชรา", "elderly man"),
    ("หญิง", "female"), ("ชาย", "male"), ("สาว", "young woman"), ("หนุ่ม", "young man"), ("เด็ก", "child"),
    ("วัยรุ่น", "teenage"), ("วัยกลางคน", "middle-aged"), ("ผู้สูงอายุ", "elderly"), ("คนแก่", "elderly"),
    ("ชรา", "elderly"), ("แก่", "old"), ("ยาย", "grandmother"), ("ป้า", "middle-aged woman"), ("ลุง", "middle-aged man"),
    ("วัยยี่สิบ", "in their twenties"), ("วัยสามสิบ", "in their thirties"), ("วัยสี่สิบ", "in their forties"),
    ("วัยห้าสิบ", "in their fifties"), ("วัยหกสิบ", "in their sixties"), ("วัยเจ็ดสิบ", "in their seventies"),
    ("อายุ", "age"), ("ปี", "years old"),
    ("เสียงนุ่มนวล", "gentle voice"), ("เสียงนุ่ม", "soft voice"), ("เสียงทุ้มต่ำ", "deep low voice"), ("เสียงทุ้ม", "deep voice"),
    ("เสียงต่ำ", "low voice"), ("เสียงสูง", "high voice"), ("เสียงแหลม", "high-pitched voice"), ("เสียงแหบพร่า", "raspy voice"),
    ("เสียงแหบ", "husky voice"), ("เสียงใส", "clear voice"), ("เสียงหวาน", "sweet voice"), ("เสียงดัง", "loud voice"),
    ("เสียงเบา", "quiet voice"), ("นุ่มนวล", "gentle"), ("นุ่ม", "soft"), ("ทุ้ม", "deep"), ("แหลม", "high-pitched"),
    ("แหบ", "husky"), ("กังวาน", "resonant"), ("ใส", "clear"), ("หวาน", "sweet"), ("อบอุ่น", "warm"),
    ("หนักแน่น", "firm"), ("เข้มงวด", "strict"), ("เข้ม", "stern"), ("ดุดัน", "fierce"), ("ดุ", "fierce"),
    ("เย็นชา", "cold"), ("ร่าเริง", "cheerful"), ("สดใส", "bright"), ("ขี้เล่น", "playful"), ("ตลก", "funny"),
    ("ใจดี", "kind"), ("อ่อนโยน", "tender"), ("เศร้า", "sad"), ("โกรธ", "angry"), ("กลัว", "afraid"),
    ("สงบ", "calm"), ("นิ่ง", "composed"), ("จริงจัง", "serious"), ("มั่นใจ", "confident"), ("ห้าว", "tough"),
    ("ลึกลับ", "mysterious"), ("เหนื่อย", "tired"), ("ง่วง", "sleepy"), ("ตื่นเต้น", "excited"), ("ประหม่า", "nervous"),
    ("มีอำนาจ", "commanding"), ("สุภาพ", "polite"), ("กวน", "teasing"), ("หยิ่ง", "haughty"), ("เจ้าเล่ห์", "sly"),
    ("กระซิบ", "whispering"), ("ตะโกน", "shouting"), ("พูดช้า", "speaks slowly"), ("พูดเร็ว", "speaks fast"),
    ("ช้า", "slow"), ("เร็ว", "fast"), ("ชัดเจน", "clear diction"), ("ชัด", "clear diction"),
    ("คนไทย", "Thai"), ("ไทย", "Thai"), ("จีน", "Chinese"), ("ญี่ปุ่น", "Japanese"), ("เกาหลี", "Korean"),
    ("ฝรั่ง", "Western"), ("อังกฤษ", "English"), ("ผู้บรรยาย", "narrator"), ("คนเล่าเรื่อง", "narrator"),
    ("นักข่าว", "news anchor"), ("นักรบ", "warrior"), ("ราชินี", "queen"), ("กษัตริย์", "king"), ("เจ้าหญิง", "princess"),
    ("เจ้าชาย", "prince"), ("หัวหน้า", "boss"), ("ครู", "teacher"), ("แม่", "mother"), ("พ่อ", "father"),
    ("ตัวร้าย", "villain"), ("พระเอก", "leading man"), ("นางเอก", "leading lady"), ("เสียง", "voice"),
];

/// The words of `style` this list knows, in English and in their order; Thai it does not know is
/// left out so it is never read aloud, and other text stays as it is.
fn word_list(style: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut other = String::new();
    let push = |parts: &mut Vec<String>, part: &str| {
        let part = part.trim_matches(|c: char| c.is_whitespace() || c == ',');
        if !part.is_empty() && parts.last().is_none_or(|last| last != part) {
            parts.push(part.to_owned());
        }
    };
    let mut rest = style;
    while let Some(c) = rest.chars().next() {
        let found = WORDS
            .iter()
            .filter(|(thai, _)| rest.starts_with(thai))
            .max_by_key(|(thai, _)| thai.len());
        if let Some((thai, english)) = found {
            push(&mut parts, &other);
            other.clear();
            push(&mut parts, english);
            rest = &rest[thai.len()..];
            continue;
        }
        if is_thai(&c.to_string()) || c == ',' {
            push(&mut parts, &other);
            other.clear();
        } else {
            other.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    push(&mut parts, &other);
    if parts.is_empty() { "a natural, clear speaking voice".into() } else { parts.join(", ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thai_description_becomes_english_words_and_nothing_thai_is_left() {
        assert_eq!(
            word_list("หญิงสาววัยยี่สิบ เสียงนุ่ม อบอุ่น พูดช้า"),
            "young woman, in their twenties, soft voice, warm, speaks slowly"
        );
        assert_eq!(word_list("ชายวัยกลางคน เสียงทุ้ม ใจดี"), "male, middle-aged, deep voice, kind");
        assert_eq!(word_list("ยายอายุ 70 ปี ขี้บ่น"), "grandmother, age, 70, years old");
        assert_eq!(word_list("แบบนั้นแหละ"), "a natural, clear speaking voice");
        assert!(!is_thai(&word_list("นักรบหญิงที่ไม่มีใครรู้จัก")));
    }

    #[test]
    fn brain_answers_are_cut_to_one_clean_line() {
        assert_eq!(one_line("\n\"A young woman (20s), soft voice\"\nmore"), "A young woman ,20s,, soft voice");
    }

    #[test]
    fn a_line_asks_for_the_apps_settings_and_its_voice() {
        let line = Line {
            text: "สวัสดี".into(),
            style: "warm".into(),
            reference: Some(PathBuf::from(r"C:\voices\a.wav")),
            gap_ms: 0,
        };
        let body = request(&line, 2);
        assert_eq!(body["input"], "(warm)สวัสดี");
        assert_eq!(body["voice_ref"], "C:/voices/a.wav");
        assert_eq!(body["seed"], 1236);
        assert_eq!(body["options"]["num_inference_steps"], "10");
        let plain = Line { style: String::new(), reference: None, ..line };
        assert_eq!(request(&plain, 0)["input"], "สวัสดี");
        assert!(request(&plain, 0).get("voice_ref").is_none());
    }
}
