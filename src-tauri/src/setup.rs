// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! What this PC still needs before the first render, for a person's own agent (OpenCode, Codex,
//! Claude) and for GODO: one `setup` operation that answers with the next command to run, FFmpeg
//! found by itself, and the `AGENTS.md` those agents read when they open the program folder.

use crate::desktop::Desktop;
use anyhow::{Context, Result, ensure};
use ingod_contracts::{Audio, MemoryBudget, RenderSpec, cost};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

const GUIDE: &str = include_str!("../../resources/agents/AGENTS.md");
/// What a new chat of the person's agent sees about INGODVDO: OpenCode and Codex read `.agents\skills`,
/// Claude reads `.claude\skills`.
const SKILL: &str = include_str!("../../resources/agents/SKILL.md");
const SKILL_FOLDERS: [&str; 2] = [".agents", ".claude"];
const GUIDE_MARK: &str = "<!-- INGODVDO writes this file";
const CLAUDE: &str = "<!-- INGODVDO writes this file: Claude reads CLAUDE.md, the guide is in AGENTS.md. -->\n@AGENTS.md\n";
const CLI_NAME: &str = "ingodvdo-cli.cmd";
/// Gyan's own build on GitHub, the file winget installs. winget itself fails in a new Windows account
/// ("source data is missing") and gyan.dev gave 40 KB/s, so an agent loads this one directly.
const FFMPEG_ZIP: &str = "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip";
const FFMPEG_SHA256: &str = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";

/// One PowerShell line: download, check, unpack into the program's own runtime folder. No admin.
fn ffmpeg_get(program: &Path) -> String {
    let to = program.join("runtime").join("ffmpeg").display().to_string().replace('\'', "''");
    format!(
        "$z=\"$env:TEMP\\ffmpeg.zip\"; $n=\"$env:TEMP\\ffmpeg-new\"; curl.exe -L --fail --retry 10 -o $z {FFMPEG_ZIP}; \
         if ((Get-FileHash $z).Hash -ne '{FFMPEG_SHA256}') {{ throw 'The download is damaged: run this again' }}; \
         Expand-Archive $z $n -Force; New-Item -ItemType Directory -Force '{to}' | Out-Null; \
         Copy-Item \"$n\\*\\*\" '{to}' -Recurse -Force; Remove-Item $z, $n -Recurse -Force"
    )
}

/// FFmpeg and FFprobe side by side: where winget, scoop, choco and by-hand installs put them, and
/// PATH. A shell opened before the install has an old PATH, so the winget folders are read directly.
pub(crate) fn find_ffmpeg() -> Option<(PathBuf, PathBuf)> {
    static FOUND: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(pair) = found.as_ref().filter(|pair| pair.0.is_file() && pair.1.is_file()) {
        return Some(pair.clone());
    }
    *found = ffmpeg_folders().iter().find_map(|dir| ffmpeg_in(dir));
    found.clone()
}

fn ffmpeg_in(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let real = |name: &str| {
        let file = dunce::canonicalize(dir.join(name)).ok()?;
        file.metadata().is_ok_and(|meta| meta.is_file() && meta.len() > 0).then_some(file)
    };
    Some((real("ffmpeg.exe")?, real("ffprobe.exe")?))
}

fn ffmpeg_folders() -> Vec<PathBuf> {
    let var = |name: &str| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let mut dirs = Vec::new();
    if let Some(program) = env::current_exe().ok().as_deref().and_then(Path::parent) {
        dirs.push(program.join("runtime").join("ffmpeg").join("bin"));
    }
    dirs.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()).filter(|dir| dir.is_absolute()));
    for winget in [
        var("LOCALAPPDATA").map(|dir| dir.join("Microsoft").join("WinGet")),
        var("ProgramFiles").map(|dir| dir.join("WinGet")),
    ]
    .into_iter()
    .flatten()
    {
        let children = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()).collect::<Vec<_>>();
        for package in children(&winget.join("Packages")) {
            if package.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.to_ascii_lowercase().contains("ffmpeg")) {
                dirs.extend(children(&package).into_iter().map(|version| version.join("bin")));
            }
        }
        dirs.push(winget.join("Links"));
    }
    dirs.extend(var("ProgramFiles").map(|dir| dir.join("ffmpeg").join("bin")));
    dirs.extend(var("SystemDrive").map(|drive| PathBuf::from(format!("{}\\ffmpeg\\bin", drive.display()))));
    dirs.extend(var("ProgramData").map(|dir| dir.join("chocolatey").join("bin")));
    dirs.extend(var("USERPROFILE").map(|dir| dir.join("scoop").join("shims")));
    dirs
}

/// One file of the least set a video needs, as `setup` reports it.
struct Needed {
    name: String,
    bytes: u64,
    have: u64,
    installed: bool,
    page: String,
    license: String,
    license_url: Option<String>,
}

fn needed(desktop: &Desktop) -> Result<(PathBuf, Vec<Needed>)> {
    let inventory = crate::models::inventory(desktop, None)?;
    let root = PathBuf::from(&inventory.root);
    let files = inventory
        .entries
        .iter()
        .filter(|entry| entry.needed && matches!(entry.folder.as_str(), "diffusion_models" | "text_encoders" | "vae"))
        .map(|entry| {
            let dropped = root.join(&entry.file).metadata().map_or(0, |meta| meta.len());
            Needed {
                name: entry.file.clone(),
                bytes: entry.expected_bytes.unwrap_or_default(),
                have: entry.bytes.unwrap_or(dropped),
                installed: entry.bytes.is_some(),
                page: entry.source.clone().unwrap_or_default(),
                license: entry.license.name.clone(),
                license_url: entry.license.url.clone(),
            }
        })
        .collect();
    Ok((root, files))
}

fn gb(bytes: u64) -> f64 {
    (bytes as f64 / 1e8).round() / 10.0
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

/// A download in its own window that carries on where it stopped, so an agent's short command
/// timeout never cuts a 27 GB file.
fn download(root: &Path, file: &Needed) -> String {
    let to = root.join(&file.name);
    let from = file.page.replacen("/blob/", "/resolve/", 1);
    format!(
        "Start-Process curl.exe -ArgumentList '-L','--fail','--retry','20','--retry-delay','5','-C','-','-o','\"{}\"','\"{from}\"'",
        to.display()
    )
}

/// The longest clip that fits one pass at a size on this PC.
fn longest(vram_mib: u64, ram_mib: u64, budget: &MemoryBudget, weights_mib: u64, width: u16, height: u16) -> Option<u16> {
    let spec = RenderSpec { width, height, seconds: cost::MAX_SECONDS, fps: 24, audio: Audio::Generate, ..Default::default() };
    let (vram, ram) = cost::limits(budget, &spec, vram_mib, ram_mib);
    cost::estimate(&spec, vram, ram, weights_mib).max_seconds
}

/// Whether the queue could start this clip now. Downloaded files that wait at the top of the Models
/// folder are put in place first.
pub(crate) fn can_render(desktop: &Desktop, spec: &RenderSpec) -> Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let settings = desktop.settings()?;
    let engine = desktop.tela(&settings).context("The render engine is missing")?;
    crate::models::inventory(desktop, None)?;
    let devices = ingod_tela::configured_devices(&settings);
    let device = devices.iter().find(|device| device.enabled).context("No NVIDIA graphics card answered")?;
    engine.check_assets(&settings, spec, Some(device))?;
    ensure!(
        Path::new(&settings.ffmpeg_binary).is_file() && Path::new(&settings.ffprobe_binary).is_file(),
        "FFmpeg is missing"
    );
    Ok(())
}

/// Everything between a fresh install and the first clip, in the order to do it.
pub(crate) fn check(desktop: &Desktop) -> Result<Value> {
    let settings = desktop.settings()?;
    let devices = ingod_tela::configured_devices(&settings);
    let device = devices.iter().find(|device| device.enabled).or(devices.first());
    let ram_mib = crate::hardware::usage().1.map_or(0, |(_, total)| total);
    let (root, files) = needed(desktop)?;
    let free = fs2::available_space(&root).ok();
    let mut steps = Vec::new();

    steps.push(match device {
        Some(device) => json!({"id": "gpu", "ok": true, "what": format!("{} with {:.0} GB", device.name, device.total_mib as f64 / 1024.0)}),
        None => json!({"id": "gpu", "ok": false,
            "what": "No NVIDIA graphics card answered. INGODVDO needs one, with a current driver.",
            "run": "nvidia-smi", "then": "If nvidia-smi is not found, the person installs the driver from https://www.nvidia.com/drivers"}),
    });

    let tela = ingod_tela::verified_release(&settings.tela_binary);
    steps.push(match &tela {
        Ok((_, version)) => json!({"id": "tela", "ok": true, "what": format!("Tela {version}, the render engine")}),
        Err(error) => json!({"id": "tela", "ok": false,
            "what": if settings.tela_binary.trim().is_empty() {
                format!("The render engine Tela {} is missing. The download is about 0.6 GB.", ingod_tela::VERSION)
            } else {
                format!("The render engine Tela {} is damaged ({error:#}). The download is about 0.6 GB.", ingod_tela::VERSION)
            },
            "run": env::current_exe().ok().map(|exe| format!("Start-Process -Wait -NoNewWindow {} -ArgumentList '--setup-runtime'", quoted(&exe)))}),
    });

    let codecs = Path::new(&settings.ffmpeg_binary).is_file() && Path::new(&settings.ffprobe_binary).is_file();
    steps.push(if codecs {
        json!({"id": "ffmpeg", "ok": true, "what": settings.ffmpeg_binary})
    } else {
        json!({"id": "ffmpeg", "ok": false, "ask_first": true,
            "what": "FFmpeg is missing: it writes the MP4 files. Free (GPL build by Gyan, https://github.com/GyanD/codexffmpeg), about 0.1 GB. INGODVDO finds it by itself after this command.",
            "run": env::current_exe().ok().as_deref().and_then(Path::parent).map(ffmpeg_get)})
    });

    let missing: Vec<&Needed> = files.iter().filter(|file| !file.installed).collect();
    let left: u64 = missing.iter().map(|file| file.bytes.saturating_sub(file.have)).sum();
    let total: u64 = files.iter().map(|file| file.bytes).sum();
    steps.push(if missing.is_empty() {
        json!({"id": "models", "ok": true, "what": format!("{} model files for video", files.len())})
    } else {
        let mut step = json!({"id": "models", "ok": false, "ask_first": true,
            "what": format!("{} of {} model files are missing: {} GB left to download. INGODVDO does not include them; each comes from its own page and has its own license.", missing.len(), files.len(), gb(left)),
            "folder": root,
            "files": missing.iter().map(|file| json!({
                "file": file.name, "gb": gb(file.bytes), "downloaded_gb": gb(file.have),
                "page": file.page, "license": file.license, "license_url": file.license_url,
                "run": download(&root, file),
            })).collect::<Vec<_>>(),
            "then": "Run each file's command once; every one opens its own window. Run setup again later: finished files are put in place by themselves. If a window closed early, run the same command again and it carries on."});
        if free.is_some_and(|free| free < left) {
            step["problem"] = json!(format!("Only {} GB is free on that drive. Free some space, or move the Models folder to a bigger drive in Settings.", gb(free.unwrap_or_default())));
        }
        step
    });

    let next = steps.iter().find(|step| step["ok"] == false);
    let ready = next.is_none();
    let mut answer = json!({
        "ready": ready,
        "next": match next {
            None => "Everything is in place. Make a clip: see AGENTS.md, part 2.".to_owned(),
            Some(step) => format!("Do step \"{}\": {}", step["id"].as_str().unwrap_or_default(), step["what"].as_str().unwrap_or_default()),
        },
        "language": person_language(),
        "steps": steps,
        "app": env!("CARGO_PKG_VERSION"),
        "pc": {
            "gpu": device.map(|device| device.name.clone()),
            "vram_gb": device.map(|device| (device.total_mib as f64 / 1024.0).round()),
            "ram_gb": (ram_mib as f64 / 1024.0).round(),
            "free_disk_gb": free.map(gb),
            "budget": settings.budget,
        },
    });
    if let Some(device) = device {
        let weights = total / 1_048_576;
        let fits = |width, height| longest(device.total_mib, ram_mib, &settings.budget, weights, width, height);
        let (hd, sd) = (fits(1280, 720), fits(864, 480));
        answer["can_make"] = json!({
            "p720_seconds": hd, "p480_seconds": sd,
            "say": match (hd, sd) {
                (Some(hd), Some(sd)) => format!("One clip can be up to {hd} seconds at 720p or {sd} seconds at 480p on this PC."),
                (None, Some(sd)) => format!("This PC renders 480p clips up to {sd} seconds; 720p does not fit."),
                _ => "This PC is below the smallest that was tested: a graphics card with 6 GB and 16 GB of RAM.".to_owned(),
            },
        });
        if ram_mib < 48 * 1024 {
            answer["tip"] = json!("Keep the Models folder on an SSD: with this much RAM the model files are read from the disk while rendering. Close browsers and games first.");
        }
    }
    Ok(answer)
}

/// "My PC freezes when it renders": the next lighter memory budget for this PC, worked out here so an
/// agent never has to guess numbers, or `auto` to go back.
pub(crate) fn tune(desktop: &Desktop, to: &str) -> Result<Value> {
    let mut settings = desktop.settings()?;
    let devices = ingod_tela::configured_devices(&settings);
    let device = devices.iter().find(|device| device.enabled).or(devices.first()).context("No NVIDIA graphics card answered")?;
    let (vram_mib, ram_mib) = (device.total_mib, crate::hardware::usage().1.map_or(0, |(_, total)| total));
    let weights = needed(desktop)?.1.iter().map(|file| file.bytes).sum::<u64>() / 1_048_576;
    let was = settings.budget;
    let now = match to {
        "auto" => MemoryBudget::Auto,
        "" | "lighter" => lighter(&was, vram_mib, ram_mib, weights)
            .context("This is already the lightest setting that can still make a clip. Close other programs, keep the Models folder on an SSD, and make 480p clips of 3 seconds")?,
        other => anyhow::bail!("\"{other}\" is not a setting: use to=lighter or to=auto"),
    };
    settings.budget = now;
    crate::commands::update_settings(desktop, &settings)?;
    let limits = |budget: &MemoryBudget| {
        let (vram, ram) = cost::limits(budget, &RenderSpec::default(), vram_mib, ram_mib);
        json!({"budget": budget, "vram_gb": (vram as f64 / 102.4).round() / 10.0, "ram_gb": (ram as f64 / 102.4).round() / 10.0})
    };
    let fits = |width, height| longest(vram_mib, ram_mib, &now, weights, width, height);
    Ok(json!({
        "saved": true,
        "was": limits(&was),
        "now": limits(&now),
        "can_make": {"p720_seconds": fits(1280, 720), "p480_seconds": fits(864, 480)},
        "do": "Saved; the next render uses it. Tell the person the old and new memory limits and how long a clip can be now, and to close browsers and games while it renders. Still freezing: tune once more. To go back: tune to=auto.",
    }))
}

/// Whole gigabytes, at least an eighth less than now; a card with 6 GB has room for one such step.
fn lighter(now: &MemoryBudget, vram_mib: u64, ram_mib: u64, weights_mib: u64) -> Option<MemoryBudget> {
    let (vram, ram) = cost::limits(now, &RenderSpec::default(), vram_mib, ram_mib);
    let less = |mib: u64, least: u16| {
        ((mib * 22 / 25 / 1024) as u16).max(least)
    };
    let next = MemoryBudget::Fixed {
        vram_gib: less(vram, MemoryBudget::MIN_VRAM).min(MemoryBudget::MAX_VRAM),
        ram_gib: less(ram, MemoryBudget::MIN_RAM).min(MemoryBudget::MAX_RAM),
    };
    let changed = cost::limits(&next, &RenderSpec::default(), vram_mib, ram_mib).0 + 256 <= vram;
    (changed && longest(vram_mib, ram_mib, &next, weights_mib, 864, 480).is_some()).then_some(next)
}

/// `AGENTS.md`, `CLAUDE.md` and the command wrapper in the program folder. A file the person wrote
/// under one of these names stays theirs; a source checkout is left alone.
pub(crate) fn write_agent_files(workspace: &Path, skills: &Path) -> Result<()> {
    if workspace.join("Cargo.toml").exists() {
        return Ok(());
    }
    let exe = env::current_exe()?;
    let cli = workspace.join(CLI_NAME);
    let guide = filled(GUIDE, &cli, workspace, skills);
    // cmd waits for a windowed program inside a batch file, and hands its output on.
    let wrapper = format!("@echo off\r\n\"{}\" --cli %*\r\n", batch_path(&exe, workspace));
    for (path, text, mark) in [
        (workspace.join("AGENTS.md"), guide.as_str(), GUIDE_MARK),
        (workspace.join("CLAUDE.md"), CLAUDE, GUIDE_MARK),
        (cli, wrapper.as_str(), "@echo off"),
    ] {
        let old = fs::read_to_string(&path).ok();
        if old.as_deref() == Some(text) || old.is_some_and(|old| !old.starts_with(mark)) {
            continue;
        }
        fs::write(&path, text).with_context(|| format!("Cannot write {}", path.display()))?;
    }
    Ok(())
}

/// Tells the person's agents about the program once one of them has used it: a new chat knew nothing
/// of INGODVDO and sent the person to paid video sites. Only for a copy the installer put there.
pub(crate) fn tell_agents() -> Result<()> {
    let exe = dunce::canonicalize(env::current_exe()?)?;
    let program = exe.parent().context("The program has no folder")?;
    match env::var_os("USERPROFILE") {
        Some(home) if program.join("uninstall.exe").exists() => write_skill(Path::new(&home), program),
        _ => Ok(()),
    }
}

fn write_skill(home: &Path, program: &Path) -> Result<()> {
    let text = filled(SKILL, &program.join(CLI_NAME), program, program);
    for folder in SKILL_FOLDERS {
        // `.agents` is shared by several agents and is made when missing; `.claude` only when Claude is used here.
        if folder != SKILL_FOLDERS[0] && !home.join(folder).is_dir() {
            continue;
        }
        let file = home.join(folder).join("skills").join("ingodvdo").join("SKILL.md");
        let old = fs::read_to_string(&file).ok();
        if old.as_deref() == Some(&text) || old.is_some_and(|old| !old.contains(GUIDE_MARK)) {
            continue;
        }
        fs::create_dir_all(file.parent().context("The skill has no folder")?)?;
        fs::write(&file, &text).with_context(|| format!("Cannot write {}", file.display()))?;
    }
    Ok(())
}

fn remove_skill(home: &Path, program: &Path) {
    for folder in SKILL_FOLDERS {
        let dir = home.join(folder).join("skills").join("ingodvdo");
        let ours = |text: String| text.contains(GUIDE_MARK) && text.contains(&program.display().to_string());
        if fs::read_to_string(dir.join("SKILL.md")).is_ok_and(ours) {
            let _ = fs::remove_file(dir.join("SKILL.md"));
            let _ = fs::remove_dir(dir);
        }
    }
}

/// Takes the three files `write_agent_files` wrote and the skill away again (uninstall); the person's own stay.
pub(crate) fn remove_agent_files(workspace: &Path) {
    let ours = |name: &str, is_ours: fn(&str) -> bool| {
        let path = workspace.join(name);
        if fs::read_to_string(&path).is_ok_and(|text| is_ours(&text)) {
            let _ = fs::remove_file(path);
        }
    };
    ours("AGENTS.md", |text| text.starts_with(GUIDE_MARK));
    ours("CLAUDE.md", |text| text.starts_with(GUIDE_MARK));
    ours(CLI_NAME, |text| text.starts_with("@echo off") && text.contains("--cli %*"));
    if let Some(home) = env::var_os("USERPROFILE") {
        remove_skill(Path::new(&home), workspace);
    }
}

/// The program relative to the batch file, so letters outside English in the folder name survive cmd.
fn batch_path(exe: &Path, workspace: &Path) -> String {
    let exe = dunce::canonicalize(exe).unwrap_or_else(|_| exe.to_owned());
    exe.strip_prefix(workspace)
        .map(|inside| format!("%~dp0{}", inside.display()))
        .unwrap_or_else(|_| exe.display().to_string())
}

fn filled(text: &str, cli: &Path, workspace: &Path, skills: &Path) -> String {
    text
        .replace("\r\n", "\n")
        .replace("{CLI}", &cli.display().to_string())
        .replace("{ROOT}", &workspace.display().to_string())
        .replace("{SKILLS}", &skills.display().to_string())
        .replace("{LANGUAGE}", person_language())
}

/// How to talk to the person, from the languages of their Windows account: Thai people often keep an
/// English Windows with a Thai keyboard. A small agent shortens its chat, forgets that the person wrote
/// Thai and answers in English, so this stands in the skill's description, which every chat keeps.
/// No colon with a space in it: the description is YAML.
fn person_language() -> &'static str {
    if windows_languages().iter().any(|tag| tag == "th" || tag.starts_with("th-")) {
        "The person at this PC reads Thai. Write everything you say to them in Thai, also when the rest of the chat is English. ตอบเป็นภาษาไทยเสมอ ใช้คำง่าย"
    } else {
        "Always write to the person in the language they write in"
    }
}

#[cfg(windows)]
fn windows_languages() -> Vec<String> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_MULTI_SZ, RegGetValueW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide("Control Panel\\International\\User Profile"), wide("Languages"));
    let mut list = [0u16; 512];
    let mut bytes = size_of_val(&list) as u32;
    // SAFETY: both names end in a zero and `bytes` is the size of `list` in bytes.
    let failed = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_MULTI_SZ, std::ptr::null_mut(), list.as_mut_ptr().cast(), &mut bytes)
    };
    if failed != 0 {
        return Vec::new();
    }
    list.split(|letter| *letter == 0).filter(|tag| !tag.is_empty()).map(|tag| String::from_utf16_lossy(tag).to_lowercase()).collect()
}

#[cfg(not(windows))]
fn windows_languages() -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ffmpeg_command_lands_where_the_app_looks() {
        let run = ffmpeg_get(Path::new("C:\\Users\\O'Neil\\INGODVDO\\app"));
        assert!(run.contains("'C:\\Users\\O''Neil\\INGODVDO\\app\\runtime\\ffmpeg'") && run.contains(FFMPEG_SHA256) && !run.contains('\n'));
    }

    #[test]
    fn agent_files_are_written_once_and_never_over_the_persons_own() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::write(root.join("CLAUDE.md"), "my own notes")?;
        write_agent_files(root, &root.join("data").join("skills"))?;
        let guide = fs::read_to_string(root.join("AGENTS.md"))?;
        assert!(guide.starts_with(GUIDE_MARK) && !guide.contains("{CLI}") && !guide.contains("{ROOT}") && !guide.contains("{SKILLS}"));
        assert!(guide.contains(CLI_NAME));
        // A colon and a space inside the description would break the skill's YAML.
        let skill = filled(SKILL, root, root, root);
        let about = skill.lines().find_map(|line| line.strip_prefix("description: ")).unwrap();
        assert!(!about.contains(": ") && about.contains(person_language()) && about.len() < 1024, "{} {about}", about.len());
        #[cfg(windows)]
        assert!(!windows_languages().is_empty());
        assert_eq!(fs::read_to_string(root.join("CLAUDE.md"))?, "my own notes");
        assert!(fs::read_to_string(root.join(CLI_NAME))?.contains("--cli %*"));
        fs::write(root.join("AGENTS.md"), format!("{GUIDE_MARK} older"))?;
        write_agent_files(root, &root.join("skills"))?;
        assert_eq!(fs::read_to_string(root.join("AGENTS.md"))?.lines().count(), GUIDE.lines().count());
        remove_agent_files(root);
        assert!(!root.join("AGENTS.md").exists() && !root.join(CLI_NAME).exists());
        assert_eq!(fs::read_to_string(root.join("CLAUDE.md"))?, "my own notes");

        let source = tempfile::tempdir()?;
        fs::write(source.path().join("Cargo.toml"), "")?;
        write_agent_files(source.path(), source.path())?;
        assert!(!source.path().join("AGENTS.md").exists());
        Ok(())
    }

    #[test]
    fn a_new_chat_finds_the_program_and_an_uninstall_takes_that_away() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (home, program) = (dir.path().join("home"), dir.path().join("INGODVDO"));
        let skill = |folder: &str| home.join(folder).join("skills").join("ingodvdo").join("SKILL.md");
        write_skill(&home, &program)?;
        let text = fs::read_to_string(skill(".agents"))?;
        assert!(text.starts_with("---\nname: ingodvdo\n") && text.contains(CLI_NAME) && !text.contains('{'));
        assert!(!skill(".claude").exists());

        fs::create_dir_all(home.join(".claude"))?;
        write_skill(&home, &program)?;
        assert!(skill(".claude").exists());
        remove_skill(&home, &dir.path().join("another copy"));
        assert!(skill(".agents").exists());
        fs::write(skill(".claude"), "my own")?;
        write_skill(&home, &program)?;
        remove_skill(&home, &program);
        assert!(!skill(".agents").exists());
        assert_eq!(fs::read_to_string(skill(".claude"))?, "my own");
        Ok(())
    }

    #[test]
    fn a_download_resumes_and_points_at_the_file_itself() {
        let file = Needed {
            name: "a.safetensors".into(), bytes: 10, have: 0, installed: false,
            page: "https://huggingface.co/x/y/blob/abc/a.safetensors".into(), license: String::new(), license_url: None,
        };
        let run = download(Path::new("D:\\INGODVDO test\\models"), &file);
        assert!(run.contains("'-C','-'") && run.contains("/resolve/abc/a.safetensors"));
        assert!(run.contains("'\"D:\\INGODVDO test\\models\\a.safetensors\"'"));
    }

    #[test]
    fn a_pc_that_freezes_gets_less_than_automatic_takes() {
        let auto = MemoryBudget::Auto;
        for (vram, ram) in [(6_144, 16_200), (8_188, 16_200), (12_282, 32_400), (32_607, 130_000)] {
            let mut now = auto;
            let mut steps = 0;
            while let Some(next) = lighter(&now, vram, ram, 48_400) {
                let (a, b) = (cost::limits(&now, &RenderSpec::default(), vram, ram), cost::limits(&next, &RenderSpec::default(), vram, ram));
                assert!(b.0 < a.0 && b.1 <= a.1.max(8_192), "{now:?} -> {next:?}");
                now = next;
                steps += 1;
            }
            assert!(steps >= 1, "{vram}");
            assert_eq!(steps == 1, vram == 6_144);
        }
    }

    #[test]
    fn a_6_gb_card_with_16_gb_is_told_5_seconds_of_720p() {
        let auto = MemoryBudget::Auto;
        assert_eq!(longest(6_144, 16_200, &auto, 48_400, 1280, 720), Some(5));
        assert!(longest(6_144, 16_200, &auto, 48_400, 864, 480) >= Some(10));
        assert_eq!(longest(6_144, 8_100, &auto, 48_400, 864, 480), None);
    }

    #[test]
    fn ffmpeg_needs_both_programs() -> Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("ffmpeg.exe"), b"x")?;
        assert!(ffmpeg_in(dir.path()).is_none());
        fs::write(dir.path().join("ffprobe.exe"), b"x")?;
        assert!(ffmpeg_in(dir.path()).is_some());
        Ok(())
    }
}
