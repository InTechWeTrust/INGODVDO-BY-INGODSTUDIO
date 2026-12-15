// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::SoundModel;

/// Split a take or a file into speech, music and SFX. The model is found the same way as every
/// sound model (Settings path, INGOD_BANDIT_ONNX, Models\Audio) and checked by SHA-256.
pub(crate) fn split(
    d: &Desktop,
    series: Id,
    take: Option<Id>,
    file: Option<&str>,
) -> Result<Vec<(String, String)>> {
    let _task = d.task()?;
    let _media = crate::deletion::media_guard(&d.root, true)?;
    let _speech = speech_lock(d)?;
    d.db(|db| db.film(series))?;
    let input = match (take, file) {
        (Some(id), None) => take_file(d, series, id)?.1,
        (None, Some(file)) => ingod_tela::selected_file(file, "Media source")?,
        _ => anyhow::bail!("Choose one take or one local source file"),
    };
    let settings = d.settings()?;
    let model = crate::model_layout::ready(&settings, SoundModel::Stems)?;
    let decoded = scratch(d)?;
    let input = decode(decoded.path(), &settings, &input)?;
    // Bandit runs in the app itself on ONNX Runtime, on the CPU, without Python.
    let work = scratch(d)?;
    let mut bandit = ingod_asr::stems::Bandit::load(&model, ingod_onnx::threads(6))?;
    bandit.split(&input, work.path(), || Ok(false))?;
    publish(
        d,
        series,
        [
            ("Speech", "speech.wav"),
            ("Music", "music.wav"),
            ("SFX", "sfx.wav"),
        ]
        .into_iter()
        .map(|(title, file)| (title.into(), work.path().join(file)))
        .collect(),
    )
}

fn decode(cache: &Path, settings: &Settings, source: &Path) -> Result<PathBuf> {
    let probe = crate::desktop::media(settings)?.probe(source, cache)?;
    ensure!(probe.audio, "No audio stream");
    ensure!(
        probe.seconds > 0.0 && probe.seconds <= 1200.0,
        "Select up to 20 minutes per separation job"
    );
    let estimated = (probe.seconds.ceil() as u64 + 1) * 48_000 * 4 * 5;
    ensure!(
        fs2::available_space(cache)? > estimated,
        "Insufficient temporary storage"
    );
    let output = cache.join("mix.wav");
    let executable = ingod_tela::selected_file(&settings.ffmpeg_binary, "FFmpeg")?;
    let mut cmd = Command::new(executable);
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-n",
        "-protocol_whitelist",
        "file,pipe",
        "-i",
    ])
    .arg(source)
    .args([
        "-map",
        "0:a:0",
        "-vn",
        "-t",
        "1201",
        "-ar",
        "48000",
        "-ac",
        "2",
        "-c:a",
        "pcm_s16le",
    ])
    .arg(&output)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(File::create(cache.join("decode.log"))?);
    ensure!(
        ingod_process::run(&mut cmd, Duration::from_secs(240), || Ok(false))?.success(),
        "Could not decode the source audio"
    );
    verify_wav(&output)?;
    ensure!(
        output.metadata()?.len() <= 1200 * 48_000 * 4 + 4096,
        "Source exceeds 20 minutes"
    );
    Ok(output)
}
