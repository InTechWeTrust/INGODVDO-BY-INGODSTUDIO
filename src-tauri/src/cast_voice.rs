// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Lip-sync: a clip whose audio is "the characters' voices" (Audio::Cast) speaks its lines in each
//! character's Voice Master. By default every master goes to H3 as a voice reference
//! (`<Audio N> … (S1)`) and H3 makes the speech, the sound effects and the mouth movement together.
//! With `speech.exact_voice` the lines are voiced first and that track is the whole soundtrack.
//! A character without a voice gets one made from the continuity notebook: gender, age,
//! nationality, personality and its voice line.

use crate::{desktop::Desktop, model_layout, speech};
use anyhow::{Context, Result, ensure};
use ingod_contracts::{
    Asset, Audio, CharacterNote, Job, RenderSpec, Settings, ShotNote, SoundModel, SpeechDevice,
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path, process::Command};

/// What lip-sync added to a clip.
#[derive(Default)]
pub(crate) struct Cast {
    pub note: Option<String>,
    /// Exact voice: the voice track placed in time for this clip inside `work`, used once the
    /// project's track (`spec.audio_file`) has been checked.
    pub placed: Option<String>,
    /// Voice reference: each speaker's Voice Master file, in speaker order. They are app data,
    /// not project media, so they join the references after the project files are checked.
    pub voices: Vec<String>,
}

/// Resolve Audio::Cast before Tela runs. Never fails: without lines, a speech setup or a known
/// speaker the clip falls back to sound made by Tela, and the note says why.
pub(crate) fn resolve(
    desktop: &Desktop,
    settings: &Settings,
    job: &Job,
    spec: &mut RenderSpec,
    work: &Path,
) -> Cast {
    if spec.audio != Audio::Cast {
        return Cast::default();
    }
    if spec.still_output() || spec.mode.is_upscale() {
        spec.audio = Audio::Silent;
        return Cast::default();
    }
    match voice(desktop, settings, job, spec, work) {
        Ok(cast) => cast,
        Err(error) => {
            spec.audio = Audio::Generate;
            Cast { note: Some(format!("ลิปซิงก์ไม่ได้ ใช้เสียงที่ Tela สร้างแทน · {error:#}")), ..Cast::default() }
        }
    }
}

fn voice(desktop: &Desktop, settings: &Settings, job: &Job, spec: &mut RenderSpec, work: &Path) -> Result<Cast> {
    let series = job.series_id;
    let assets = desktop.db(|store| store.assets(series))?;
    let characters = latest_characters(&assets);
    let names: Vec<String> = characters.iter().map(|asset| asset.title.clone()).collect();
    let book = desktop.db(|store| store.continuity_book(series))?;
    let lines = assign(&spoken_text(spec), &names, book.shot(job.shot_id));
    if lines.is_empty() {
        spec.audio = Audio::Generate;
        return Ok(Cast { note: Some("ไม่มีบทพูด <d>…</d> ในคลิปนี้ ใช้เสียงที่ Tela สร้าง".into()), ..Cast::default() });
    }
    // Text-to-speech is needed to voice the lines, or to make a voice for a character without one.
    let speech_ready = || -> Result<()> {
        ensure!(
            !settings.speech.python.trim().is_empty(),
            "ยังไม่ได้ตั้ง Python สำหรับเสียงพูดในตั้งค่า"
        );
        model_layout::ready(settings, SoundModel::Tts).map(|_| ())
    };
    if settings.speech.exact_voice {
        speech_ready()?;
    }
    let mut masters = BTreeMap::<String, String>::new();
    let mut speakers = Vec::<String>::new();
    let mut made = Vec::new();
    let mut track = Vec::with_capacity(lines.len());
    for (speaker, text) in &lines {
        let speaker = speaker
            .clone()
            .with_context(|| format!("ไม่รู้ว่าใครพูด “{text}” ให้เขียนชื่อตัวละครหน้า <d>"))?;
        if !masters.contains_key(&speaker) {
            let master = match master_for(desktop, series, &characters, &speaker)? {
                Some(master) => master,
                None => {
                    speech_ready()?;
                    let note = book.character(&speaker);
                    let description = characters
                        .iter()
                        .find(|asset| asset.title == speaker)
                        .map_or("", |asset| asset.description.as_str());
                    let style = style_for(note, description);
                    let sample: String = text.chars().take(380).collect();
                    let master = speech::create_master(
                        desktop,
                        &voice_name(&speaker, series),
                        &style,
                        &sample,
                        SpeechDevice::Cpu,
                    )?;
                    if let Some(asset) = characters.iter().find(|asset| asset.title == speaker) {
                        desktop.db(|store| store.bind_voice(series, asset.id, Some(&master.id)))?;
                    }
                    made.push(format!("{speaker}: {style}"));
                    master.id
                }
            };
            masters.insert(speaker.clone(), master);
            speakers.push(speaker.clone());
        }
        track.push((masters[&speaker].clone(), text.clone()));
    }
    let made = if made.is_empty() {
        String::new()
    } else {
        format!("\nสร้างเสียงตัวละครใหม่และตั้งเป็น Master: {}", made.join(" · "))
    };
    if !settings.speech.exact_voice {
        let voices = voice_references(desktop, spec, &speakers, &masters)?;
        return Ok(Cast {
            note: Some(format!(
                "ลิปซิงก์ (H3 พูดด้วยเสียง Master พร้อมสร้าง SFX): {} บรรทัด {} เสียง{made}",
                track.len(),
                voices.len()
            )),
            placed: None,
            voices,
        });
    }
    // One name per clip, so each new voice track of the clip is its next version (v1, v2 …);
    // the lines and voices it was made from are kept in its description.
    let clip = job.shot_title.chars().take(120).collect::<String>();
    let title = format!("{clip} · พากย์");
    let made_from = format!("lines {}", fingerprint(&track));
    let legacy = format!("{clip} · พากย์ {}", fingerprint(&track));
    // The same lines with the same voices are made once and reused by every seed and take.
    let reused = assets
        .iter()
        .find(|asset| {
            asset.kind == "media"
                && ((asset.title == title && asset.description == made_from) || asset.title == legacy)
        })
        .map(|asset| asset.path.clone());
    let path = match reused.clone() {
        Some(path) => path,
        None => {
            let path = speech::production::voice_track(desktop, series, &title, &track)?;
            if let Some(asset) = desktop
                .db(|s| s.assets(series))?
                .into_iter()
                .find(|a| a.path == path)
            {
                desktop.db(|s| s.update_asset(series, asset.id, &title, &made_from))?;
            }
            path
        }
    };
    // The voice track is the clip's whole soundtrack and the picture follows it, so the lines go
    // where the prompt puts them (a line at the end is spoken at the end) and the rest is silence.
    let (placed, start, length) = place(settings, &path, &spoken_text(spec), f64::from(spec.seconds), work)?;
    spec.audio = Audio::External;
    spec.audio_file = Some(path);
    // Only the line itself is locked to the cloned voice; H3 makes the sound effects around it.
    let clip_ms = ingod_contracts::audio_duration_ms(spec);
    let start_ms = (start * 1000.0).round() as u32;
    let end_ms = (((start + length) * 1000.0).round() as u32 + 150).min(clip_ms);
    spec.options.guidance.audio_lock = (end_ms > start_ms).then_some(ingod_contracts::AudioLock { start_ms, end_ms });
    let note = format!(
        "ลิปซิงก์ (เสียงโคลนตรงตัว ล็อกเสียงพูด {start:.1}–{:.1} วิ นอกนั้น H3 สร้าง SFX): {} บรรทัด {} เสียง{}{made}",
        start + length,
        track.len(),
        masters.len(),
        if reused.is_some() { " · ใช้เสียงที่ทำไว้แล้ว" } else { "" }
    );
    Ok(Cast { note: Some(note), placed: Some(placed), voices: Vec::new() })
}

/// Give H3 each speaker's Voice Master as a voice reference and let it make the whole soundtrack:
/// the speech in those voices, the sound effects and the mouth movement. The prompt (or every
/// storyboard shot) gains one line per speaker, `<Audio N> is the voice-timbre reference for
/// Name (S1)…`, numbered after any sound the clip already references. Returns the master files.
fn voice_references(
    desktop: &Desktop,
    spec: &mut RenderSpec,
    speakers: &[String],
    masters: &BTreeMap<String, String>,
) -> Result<Vec<String>> {
    let all = speech::list_masters(desktop)?;
    let already = spec.references.iter().filter(|file| is_sound(file)).count();
    ensure!(
        spec.references.len() + speakers.len() <= 16,
        "คลิปนี้มีไฟล์อ้างอิงเกิน 16 ไฟล์เมื่อรวมเสียงตัวละคร"
    );
    let mut files = Vec::with_capacity(speakers.len());
    let mut lines = Vec::with_capacity(speakers.len());
    for (index, speaker) in speakers.iter().enumerate() {
        let master = all
            .iter()
            .find(|master| master.id == masters[speaker])
            .with_context(|| format!("ไม่พบไฟล์เสียง Master ของ {speaker}"))?;
        ensure!(Path::new(&master.file).is_file(), "ไม่พบไฟล์เสียง Master ของ {speaker}");
        files.push(master.file.clone());
        lines.push(voice_line(already + index + 1, index + 1, speaker));
    }
    lines.push("Only the words inside <d>…</d> are spoken aloud; there is no narrator.".to_owned());
    let lines = lines.join("\n");
    if spec.options.storyboard.is_empty() {
        spec.prompt = format!("{}\n{lines}", spec.prompt.trim_end());
    } else {
        for shot in &mut spec.options.storyboard {
            shot.prompt = format!("{}\n{lines}", shot.prompt.trim_end());
        }
    }
    spec.audio = Audio::Generate;
    Ok(files)
}

/// The prompt line that ties a voice reference to its speaker (H3 reference form).
pub(crate) fn voice_line(audio: usize, speaker_number: usize, speaker: &str) -> String {
    format!(
        "<Audio {audio}> is the voice-timbre reference for {speaker} (S{speaker_number}): every line {speaker} speaks uses this voice, not a copy of the recording."
    )
}

fn is_sound(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    [".wav", ".mp3", ".m4a", ".flac", ".ogg"].iter().any(|ext| lower.ends_with(ext))
}

/// Delay the lines to their start, pad to the clip's length, then bring the voice to full level.
fn place_filter(delay_ms: u64, seconds: f64) -> String {
    format!("adelay={delay_ms}:all=1,apad=whole_dur={seconds:.3},loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000,atrim=0:{seconds:.3}")
}

/// A copy of the voice track as long as the clip, its lines starting where the prompt has them.
fn place(settings: &Settings, track: &str, prompt: &str, seconds: f64, work: &Path) -> Result<(String, f64, f64)> {
    let ffmpeg = ingod_tela::selected_file(&settings.ffmpeg_binary, "FFmpeg")?;
    let ffprobe = ingod_tela::selected_file(&settings.ffprobe_binary, "FFprobe")?;
    let probe = Command::new(&ffprobe)
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(track)
        .output()?;
    ensure!(probe.status.success(), "FFprobe could not read the voice track");
    let length: f64 = String::from_utf8_lossy(&probe.stdout).trim().parse().context("Voice track length")?;
    let start = line_start(prompt, seconds, length);
    let out = work.join("voice-placed.wav");
    {
        let delay = (start * 1000.0).round() as u64;
        // A clear, full-level voice drives the mouth; text-to-speech output is often quiet. The delay
        // and the padding come before loudnorm: after it, apad stopped short (a 15 s clip got a 7 s
        // track and Tela refused a lip-sync window past its end).
        let status = Command::new(&ffmpeg)
            .args(["-nostdin", "-loglevel", "error", "-y", "-i"])
            .arg(track)
            .arg("-af")
            .arg(place_filter(delay, seconds))
            .args(["-ar", "48000"])
            .arg(&out)
            .status()?;
        ensure!(status.success(), "FFmpeg could not place the voice track");
    }
    let placed = Command::new(&ffprobe)
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(&out)
        .output()?;
    let placed: f64 = String::from_utf8_lossy(&placed.stdout).trim().parse().context("Placed voice track length")?;
    ensure!(placed + 0.05 >= seconds, "The placed voice track is {placed:.2} s, shorter than the {seconds:.2} s clip");
    Ok((out.to_string_lossy().into_owned(), start, length.min(seconds - start)))
}

/// When the lines start in a clip of `seconds`: as far in as the first line sits in the prompt,
/// so the whole track still ends 0.4 s before the clip does; never in the first 0.3 s.
pub(crate) fn line_start(prompt: &str, seconds: f64, track: f64) -> f64 {
    let room = seconds - track - 0.4;
    if room <= 0.3 {
        return 0.0;
    }
    let total = prompt.chars().count().max(1);
    let at = prompt.find("<d>").map_or(0, |byte| prompt[..byte].chars().count());
    (seconds * at as f64 / total as f64).clamp(0.3, room)
}

/// The prompt, or every storyboard shot's prompt in order.
fn spoken_text(spec: &RenderSpec) -> String {
    if spec.options.storyboard.is_empty() {
        spec.prompt.clone()
    } else {
        spec.options
            .storyboard
            .iter()
            .map(|shot| shot.prompt.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The newest picture of each character, by title.
fn latest_characters(assets: &[Asset]) -> Vec<&Asset> {
    let mut seen = std::collections::HashSet::new();
    assets
        .iter()
        .filter(|asset| asset.kind == "character" && seen.insert(asset.title.as_str()))
        .collect()
}

/// A voice the character already has: the one bound to it, or one made for it earlier.
fn master_for(desktop: &Desktop, series: i64, characters: &[&Asset], speaker: &str) -> Result<Option<String>> {
    let voices = desktop.voices_dir()?;
    if let Some(asset) = characters.iter().find(|asset| asset.title == speaker)
        && let Ok((_, master)) = desktop.db(|store| store.character_voice(series, asset.id))
        && speech::voice_master_dir(&voices, &master).is_ok()
    {
        return Ok(Some(master));
    }
    let name = voice_name(speaker, series);
    Ok(speech::list_masters(desktop)?
        .into_iter()
        .find(|master| master.name == name)
        .map(|master| master.id))
}

fn voice_name(speaker: &str, series: i64) -> String {
    format!("{} · #{series}", speaker.chars().take(80).collect::<String>())
}

/// One line describing the voice, from the notebook first, else the character's description.
pub(crate) fn style_for(note: Option<&CharacterNote>, description: &str) -> String {
    let style = match note {
        Some(note) if !note.voice.trim().is_empty() => note.voice.clone(),
        Some(note) => [
            note.gender.as_str(),
            note.age.as_str(),
            note.nationality.as_str(),
            note.personality.as_str(),
        ]
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", "),
        None => String::new(),
    };
    let style = if !style.trim().is_empty() {
        style
    } else if !description.trim().is_empty() {
        format!(
            "a voice that fits this character: {}",
            description.trim().chars().take(220).collect::<String>()
        )
    } else {
        "a natural, clear speaking voice".into()
    };
    let clean: String = style
        .chars()
        .map(|c| match c {
            '(' | ')' => ',',
            '\n' | '\r' => ' ',
            other => other,
        })
        .take(300)
        .collect();
    clean.trim().to_owned()
}

/// Each `<d>line</d>` with its speaker: the notebook's speaker for the same words, else the last
/// character name written before the tag, else the only character in the shot or project.
pub(crate) fn assign(prompt: &str, names: &[String], shot: Option<&ShotNote>) -> Vec<(Option<String>, String)> {
    let only = match shot.map(|note| note.characters.as_slice()) {
        Some([one]) => Some(one.clone()),
        _ => (names.len() == 1).then(|| names[0].clone()),
    };
    let mut lines = Vec::new();
    let mut rest = prompt;
    while let Some(start) = rest.find("<d>") {
        let before = &rest[..start];
        let after = &rest[start + 3..];
        let Some(end) = after.find("</d>") else {
            break;
        };
        let text = after[..end].trim();
        rest = &after[end + 4..];
        if text.is_empty() {
            continue;
        }
        let noted = shot.and_then(|note| {
            note.dialogue
                .iter()
                .find(|line| line.text.trim() == text && !line.speaker.trim().is_empty())
                .map(|line| canonical(&line.speaker, names))
        });
        let speaker = noted
            .or_else(|| last_name_in(before, names))
            .or_else(|| only.clone());
        lines.push((speaker, text.to_owned()));
    }
    lines
}

fn canonical(speaker: &str, names: &[String]) -> String {
    let speaker = speaker.trim();
    names
        .iter()
        .find(|name| name.eq_ignore_ascii_case(speaker))
        .cloned()
        .unwrap_or_else(|| speaker.to_owned())
}

fn last_name_in(text: &str, names: &[String]) -> Option<String> {
    let lower = text.to_lowercase();
    names
        .iter()
        .filter(|name| !name.trim().is_empty())
        .filter_map(|name| {
            lower
                .rfind(&name.to_lowercase())
                .map(|at| (at + name.len(), name.len(), name.clone()))
        })
        .max()
        .map(|(_, _, name)| name)
}

/// Raised when tracks made before a fix should not be reused: 2 = Drama-3 pieces without
/// their WAV headers (14 Dec 2026; the headers were heard as hiss).
const TRACK_MAKER: &[u8] = b"voice-track 2";

fn fingerprint(track: &[(String, String)]) -> String {
    let mut hash = Sha256::new();
    hash.update(TRACK_MAKER);
    for (master, text) in track {
        hash.update(master.as_bytes());
        hash.update([0]);
        hash.update(text.as_bytes());
        hash.update([1]);
    }
    format!("{:x}", hash.finalize())[..8].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_voice_is_delayed_and_padded_before_loudnorm() {
        let filter = place_filter(7934, 15.0);
        assert_eq!(filter, "adelay=7934:all=1,apad=whole_dur=15.000,loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000,atrim=0:15.000");
        assert!(filter.find("apad").unwrap() < filter.find("loudnorm").unwrap());
    }
    use ingod_contracts::DialogueLine;

    #[test]
    fn a_voice_reference_line_names_the_audio_and_the_speaker() {
        let line = voice_line(2, 1, "ราตรี");
        assert!(line.starts_with("<Audio 2> is the voice-timbre reference for ราตรี (S1)"));
        assert!(is_sound("D:/x/master.WAV") && !is_sound("D:/x/hero.png"));
    }

    #[test]
    fn lines_start_where_the_prompt_has_them_and_always_fit() {
        let end = "A rooftop fight in the rain, punches and dodges, the camera pushes in. Ton <d>ไปไหนมา</d>";
        let start = line_start(end, 12.0, 1.4);
        assert!((10.0..=10.2).contains(&start), "{start}");
        assert!(line_start("Ton <d>ไป</d> then he runs off across the roof", 12.0, 1.4) < 1.2);
        // A track that fills the clip starts at once.
        assert_eq!(line_start(end, 3.0, 2.8), 0.0);
    }

    fn names() -> Vec<String> {
        vec!["Mae".into(), "Ton".into(), "Mae Noi".into()]
    }

    #[test]
    fn speakers_come_from_the_notebook_then_the_name_before_the_line() {
        let shot = ShotNote {
            characters: vec!["Mae".into(), "Ton".into()],
            dialogue: vec![DialogueLine { speaker: "ton".into(), text: "ไปกัน".into() }],
            ..Default::default()
        };
        let lines = assign(
            "Mae turns to Ton and says <d>มาแล้วจ้า</d>. He nods <d>ไปกัน</d> then Mae Noi laughs <d>ฮ่าๆ</d> <d></d>",
            &names(),
            Some(&shot),
        );
        assert_eq!(
            lines,
            vec![
                (Some("Ton".into()), "มาแล้วจ้า".into()),
                (Some("Ton".into()), "ไปกัน".into()),
                (Some("Mae Noi".into()), "ฮ่าๆ".into()),
            ]
        );
    }

    #[test]
    fn a_lone_character_speaks_unnamed_lines_and_unknown_stays_unknown() {
        let lone = ShotNote { characters: vec!["Mae".into()], ..Default::default() };
        assert_eq!(assign("<d>hi</d>", &names(), Some(&lone)), vec![(Some("Mae".into()), "hi".into())]);
        assert_eq!(assign("<d>hi</d>", &names(), None), vec![(None, "hi".into())]);
        assert!(assign("no lines <d>open", &names(), None).is_empty());
    }

    #[test]
    fn voice_style_is_one_clean_line() {
        let note = CharacterNote {
            gender: "female".into(),
            age: "60s".into(),
            nationality: "Thai".into(),
            personality: "warm (but strict)\nfunny".into(),
            ..Default::default()
        };
        let style = style_for(Some(&note), "");
        assert_eq!(style, "female, 60s, Thai, warm ,but strict, funny");
        assert!(!style.contains(['(', ')', '\n']));
        assert_eq!(style_for(None, ""), "a natural, clear speaking voice");
        assert!(style_for(None, "นักรบหญิง").contains("นักรบหญิง"));
        let voiced = CharacterNote { voice: "low husky male, slow".into(), ..Default::default() };
        assert_eq!(style_for(Some(&voiced), "x"), "low husky male, slow");
    }

    #[test]
    fn the_same_lines_and_voices_reuse_one_track() {
        let a = vec![("m1".to_owned(), "hi".to_owned())];
        let b = vec![("m1".to_owned(), "hi!".to_owned())];
        assert_eq!(fingerprint(&a), fingerprint(&a.clone()));
        assert_ne!(fingerprint(&a), fingerprint(&b));
    }
}
