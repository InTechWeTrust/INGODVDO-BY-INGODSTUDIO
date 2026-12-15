// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Developer check of the native OpenThai runner against the 6 Dec 2026 test sets (not shipped).
//!   asr_bench text MODEL manifest.jsonl out.jsonl   the words of each clip, one clip at a time
//!   asr_bench srt MODEL align_dir                    timed cues on the 12 timing scenes vs truth.json

use anyhow::Result;
use ingod_asr::{cues, openthai::OpenThai, read_audio};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path, time::Instant};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let ffmpeg = Path::new("ffmpeg");
    let threads = std::env::var("ASR_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    if args[1] == "stems" {
        // asr_bench stems MODEL input.wav out_dir
        let started = Instant::now();
        let mut model = ingod_asr::stems::Bandit::load(Path::new(&args[2]), ingod_onnx::threads(6))?;
        let loaded = started.elapsed().as_secs_f64();
        fs::create_dir_all(&args[4])?;
        model.split(Path::new(&args[3]), Path::new(&args[4]), || Ok(false))?;
        println!("loaded in {loaded:.2} s, split in {:.2} s", started.elapsed().as_secs_f64() - loaded);
        return Ok(());
    }
    if args[1] == "whisper" {
        // asr_bench whisper MODEL_DIR manifest.jsonl out.jsonl [given]
        let started = Instant::now();
        let mut model = ingod_asr::whisper::Whisper::load(Path::new(&args[2]), threads)?;
        eprintln!("loaded in {:.2} s", started.elapsed().as_secs_f64());
        let mut out = fs::File::create(&args[4])?;
        let (mut audio_s, mut busy) = (0.0, 0.0);
        for line in fs::read_to_string(&args[3])?.lines() {
            let row: Value = serde_json::from_str(line)?;
            let x = read_audio(ffmpeg, Path::new(row["wav"].as_str().unwrap_or_default()))?;
            let lang = row["lang"].as_str().map(|l| &l[..2]).map(|l| if l == "cm" { "zh" } else { l });
            let given = if args.get(5).is_some_and(|v| v == "given") { lang } else { None };
            let t0 = Instant::now();
            let heard = model.hear(&x, given)?;
            busy += t0.elapsed().as_secs_f64();
            audio_s += ingod_asr::seconds(&x);
            writeln!(out, "{}", json!({"id": row["id"], "hyp": heard.text(), "language": heard.language}))?;
        }
        println!("{audio_s:.1} s of audio in {busy:.2} s = {:.1}x real time", audio_s / busy);
        return Ok(());
    }
    let started = Instant::now();
    let mut model = OpenThai::load(Path::new(&args[2]), threads)?;
    eprintln!("loaded in {:.2} s", started.elapsed().as_secs_f64());
    match args[1].as_str() {
        "text" => {
            let mut out = fs::File::create(&args[4])?;
            let (mut audio_s, mut busy) = (0.0, 0.0);
            for line in fs::read_to_string(&args[3])?.lines() {
                let row: Value = serde_json::from_str(line)?;
                let wav = Path::new(row["wav"].as_str().unwrap_or_default());
                if !wav.is_file() {
                    continue;
                }
                let x = read_audio(ffmpeg, wav)?;
                let t0 = Instant::now();
                let heard = model.hear(&x)?;
                busy += t0.elapsed().as_secs_f64();
                audio_s += ingod_asr::seconds(&x);
                writeln!(out, "{}", json!({"id": row["id"], "hyp": heard.text}))?;
            }
            println!("{audio_s:.1} s of audio in {busy:.2} s = {:.0}x real time", audio_s / busy);
        }
        "srt" => {
            let dir = Path::new(&args[3]);
            let truth: Value = serde_json::from_str(&fs::read_to_string(dir.join("truth.json"))?)?;
            let (mut starts, mut ends, mut good, mut count, mut hit) = (vec![], vec![], 0, 0, 0);
            let mut busy = 0.0;
            for (scene, lines) in truth.as_object().unwrap() {
                let lines = lines.as_array().unwrap();
                let x = read_audio(ffmpeg, &dir.join("scenes").join(format!("{scene}.wav")))?;
                let t0 = Instant::now();
                let hearing = cues::hear(&mut model, &x)?;
                let script: Vec<String> = lines.iter().map(|l| l["text"].as_str().unwrap().to_string()).collect();
                let with = hearing.script_cues(&script);
                let without = hearing.cues();
                busy += t0.elapsed().as_secs_f64();
                assert_eq!(with.len(), lines.len());
                for (cue, line) in with.iter().zip(lines) {
                    let ds = (cue.start - line["start"].as_f64().unwrap()).abs();
                    let de = (cue.end - line["end"].as_f64().unwrap()).abs();
                    starts.push(ds);
                    ends.push(de);
                    good += usize::from(ds <= 0.2 && de <= 0.3);
                    count += 1;
                    if ds > 0.2 || de > 0.3 {
                        println!("  {scene} miss: start {:+.2} end {:+.2} {}", cue.start - line["start"].as_f64().unwrap(),
                                 cue.end - line["end"].as_f64().unwrap(), cue.text);
                    }
                    hit += usize::from(without.iter().any(|c| (c.start - line["start"].as_f64().unwrap()).abs() <= 0.2));
                }
                if scene == "scene00" {
                    println!("no script scene00: {:?}", without.iter().map(|c| (c.start, c.end, c.text.as_str())).collect::<Vec<_>>());
                }
                fs::write(std::env::temp_dir().join(format!("{scene}.native.th.srt")), cues::to_srt(&with))?;
            }
            let median = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
            println!("with script: {count} cues; start median {:.2} s, end median {:.2} s; good {good}/{count}",
                     median(&mut starts), median(&mut ends));
            println!("no script: a cue starts within 0.2 s of {hit}/{count} lines; hearing + cues {busy:.1} s");
        }
        "clip" => {
            // asr_bench clip MODEL media script.txt truth.json
            let x = read_audio(ffmpeg, Path::new(&args[3]))?;
            let script: Vec<String> = fs::read_to_string(&args[4])?.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
            let truth: Value = serde_json::from_str(&fs::read_to_string(&args[5])?)?;
            let truth = truth.as_array().cloned().or_else(|| truth["lines"].as_array().cloned()).unwrap_or_default();
            let hearing = cues::hear(&mut model, &x)?;
            for (cue, line) in hearing.script_cues(&script).iter().zip(&truth) {
                println!("{:+.2} {:+.2}  {}", cue.start - line["start"].as_f64().unwrap_or(f64::NAN), cue.end - line["end"].as_f64().unwrap_or(f64::NAN), cue.text);
            }
            println!("{}", cues::to_srt(&hearing.cues()));
        }
        other => anyhow::bail!("unknown mode {other}"),
    }
    Ok(())
}
