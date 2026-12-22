// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Skills GODO can read: folders with a `SKILL.md` (front matter `name` and `description`)
//! and optional reference files, kept in `<data>\skills`. A skill is installed from a
//! `.skill`/`.zip` archive or a folder, and uninstalled to the Recycle Bin.
//!
//! Three skills are installed by default. Two are INGODVDO's own and ship inside the app
//! (`skills/` in the source, packed to `resources/skills/*.skill`): the director and the workflow.
//! The third, MiniMax's h3-prompt-writing, is not shipped: on first start the app downloads it from
//! its publisher's repository at a fixed commit and checks every file's SHA-256 first.

use crate::{
    Desktop,
    commands::{Reply, blocking},
};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};
use tauri::State;

#[cfg(test)]
mod tests;

const MAX_FILES: usize = 200;
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const READ_LIMIT: u64 = 256 * 1024;
const OFFERED: &str = ".defaults-offered";

struct Remote {
    name: &'static str,
    base: &'static str,
    files: &'static [(&'static str, &'static str)],
}

/// INGODVDO's own skills, packed by `tools/pack_skills.py` from `skills/<name>/`.
const BUNDLED: &[(&str, &[u8])] = &[
    (
        "director-skill-ingodvdoversion",
        include_bytes!("../../resources/skills/director-skill-ingodvdoversion.skill"),
    ),
    ("ingodvdo-workflow", include_bytes!("../../resources/skills/ingodvdo-workflow.skill")),
];

/// MiniMax's H3 prompt-writing skill, from github.com/MiniMax-AI/MiniMax-H3 (skills/h3-prompt-writing).
const DEFAULTS: &[Remote] = &[Remote {
    name: "h3-prompt-writing",
    base: "https://raw.githubusercontent.com/MiniMax-AI/MiniMax-H3/199b7d0e1fd95e7b3eafa8c15eca692534142427/skills/h3-prompt-writing/",
    files: &[
        ("SKILL.md", "a7000443588ca3f145e3b3fd8900f14e0325dc460bd811268fac89a9dc8e56d0"),
        ("agents/openai.yaml", "7770c9d784b7251ab882ee29a738219a3f01811e57ba7fc7822fa83eb8438c1a"),
        ("references/base-en.txt", "2cfebc096a6e08370f288d468d90b60f7f9bcb938f94bf090816e910e48e75fc"),
        ("references/ref-en.txt", "1e574f356716ad55612247ffb7bbccbcdb484ad96599d63c7dca1af186b1fab7"),
    ],
}];

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub files: Vec<String>,
    pub bytes: u64,
    pub default: bool,
}

pub(crate) fn folder(desktop: &Desktop) -> Result<PathBuf> {
    let dir = desktop.root.join("skills");
    fs::create_dir_all(&dir)?;
    desktop.data_dir("skills")
}

pub(crate) fn list(desktop: &Desktop) -> Result<Vec<Skill>> {
    list_in(&folder(desktop)?)
}

fn list_in(root: &Path) -> Result<Vec<Skill>> {
    let mut skills = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_dir() || !path.join("SKILL.md").is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let text = fs::read_to_string(path.join("SKILL.md")).unwrap_or_default();
        let (_, description) = front_matter(&text);
        let mut files = Vec::new();
        let mut bytes = 0;
        walk(&path, &path, &mut files, &mut bytes)?;
        files.sort();
        skills.push(Skill {
            default: is_default(&name),
            name,
            description,
            files,
            bytes,
        });
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(skills)
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<String>, bytes: &mut u64) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(root, &entry.path(), files, bytes)?;
        } else if kind.is_file() {
            *bytes += entry.metadata()?.len();
            let relative = entry.path().strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            files.push(relative);
        }
    }
    Ok(())
}

/// `name` and `description` from the YAML front matter, read line by line.
fn front_matter(text: &str) -> (String, String) {
    let mut name = String::new();
    let mut description = String::new();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (name, description);
    }
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if let Some(value) = line.strip_prefix("name:") {
            name = unquote(value);
        } else if let Some(value) = line.strip_prefix("description:") {
            description = unquote(value);
        }
    }
    (name, description)
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('"').trim_matches('\'').trim().to_owned()
}

fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !name.starts_with(['-', '_'])
}

/// A safe relative path inside a skill: no drive, root, `..` or empty parts.
fn inner_path(relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative.trim_start_matches("./"));
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!clean.as_os_str().is_empty()).then_some(clean)
}

/// Files of one skill, already read into memory and checked.
struct Bundle {
    name: String,
    files: Vec<(PathBuf, Vec<u8>)>,
}

impl Bundle {
    fn new(files: Vec<(String, Vec<u8>)>) -> Result<Self> {
        ensure!(!files.is_empty(), "The skill has no files");
        ensure!(files.len() <= MAX_FILES, "A skill can hold at most {MAX_FILES} files");
        let total: u64 = files.iter().map(|(_, b)| b.len() as u64).sum();
        ensure!(total <= MAX_BYTES, "A skill can hold at most 20 MiB");
        // Archives either hold SKILL.md at the top or inside one folder.
        let skill_md = files
            .iter()
            .filter_map(|(path, _)| path.strip_suffix("SKILL.md"))
            .min_by_key(|prefix| prefix.len())
            .context("No SKILL.md in this skill")?
            .to_owned();
        ensure!(
            skill_md.is_empty() || (skill_md.ends_with('/') && !skill_md[..skill_md.len() - 1].contains('/')),
            "SKILL.md must be at the top of the skill or of its one folder"
        );
        let mut kept = Vec::new();
        let mut text = String::new();
        for (path, bytes) in files {
            let Some(rest) = path.strip_prefix(&skill_md) else {
                continue;
            };
            let inner = inner_path(rest).with_context(|| format!("Unsafe path in skill: {path}"))?;
            if rest == "SKILL.md" {
                text = String::from_utf8(bytes.clone()).context("SKILL.md must be UTF-8 text")?;
            }
            kept.push((inner, bytes));
        }
        let (declared, _) = front_matter(&text);
        let folder = skill_md.trim_end_matches('/');
        let name = if valid_name(&declared) { declared } else { folder.to_ascii_lowercase() };
        ensure!(valid_name(&name), "Skill names use a-z, 0-9, - and _ (got \"{name}\")");
        Ok(Self { name, files: kept })
    }

    fn install(self, root: &Path) -> Result<String> {
        let staging = root.join(format!(".installing-{}", self.name));
        if staging.exists() {
            fs::remove_dir_all(&staging)?;
        }
        for (path, bytes) in &self.files {
            let target = staging.join(path);
            fs::create_dir_all(target.parent().context("bad path")?)?;
            fs::write(&target, bytes)?;
        }
        let target = root.join(&self.name);
        if target.exists() {
            trash::delete(&target)
                .map_err(anyhow::Error::from)
                .or_else(|_| fs::remove_dir_all(&target).map_err(anyhow::Error::from))
                .context("Could not replace the installed copy")?;
        }
        fs::rename(&staging, &target)?;
        Ok(self.name)
    }
}

fn is_default(name: &str) -> bool {
    DEFAULTS.iter().any(|d| d.name == name) || BUNDLED.iter().any(|(n, _)| *n == name)
}

fn read_archive(file: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    read_zip(fs::File::open(file)?)
}

fn read_zip(reader: impl Read + std::io::Seek) -> Result<Vec<(String, Vec<u8>)>> {
    let mut archive = zip::ZipArchive::new(reader).context("Not a .skill or .zip archive")?;
    ensure!(archive.len() <= MAX_FILES * 2, "Too many entries in the archive");
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .enclosed_name()
            .with_context(|| format!("Unsafe path in archive entry {i}"))?
            .to_string_lossy()
            .replace('\\', "/");
        let mut bytes = Vec::new();
        (&mut entry).take(MAX_BYTES + 1 - total).read_to_end(&mut bytes)?;
        total += bytes.len() as u64;
        ensure!(total <= MAX_BYTES, "A skill can hold at most 20 MiB");
        files.push((name, bytes));
    }
    Ok(files)
}

fn read_folder(dir: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut names = Vec::new();
    let mut bytes = 0;
    walk(dir, dir, &mut names, &mut bytes)?;
    ensure!(bytes <= MAX_BYTES, "A skill can hold at most 20 MiB");
    ensure!(names.len() <= MAX_FILES, "A skill can hold at most {MAX_FILES} files");
    names
        .into_iter()
        .map(|name| Ok((name.clone(), fs::read(dir.join(&name))?)))
        .collect()
}

pub(crate) fn install_from(desktop: &Desktop, source: &Path) -> Result<String> {
    let files = if source.is_dir() { read_folder(source)? } else { read_archive(source)? };
    Bundle::new(files)?.install(&folder(desktop)?)
}

pub(crate) fn uninstall(desktop: &Desktop, name: &str) -> Result<()> {
    ensure!(valid_name(name), "Unknown skill");
    let path = folder(desktop)?.join(name);
    ensure!(path.join("SKILL.md").is_file(), "Skill \"{name}\" is not installed");
    trash::delete(&path).context("Could not move the skill to the Recycle Bin")
}

/// Text of `SKILL.md` or of one file inside a skill, for GODO.
/// The skill Text to H3prompt follows.
pub(crate) const H3_PROMPT_SKILL: &str = "h3-prompt-writing";

/// The installed h3-prompt-writing skill as one text for the prompt writer: its SKILL.md, the guide for
/// text and keyframe prompts, and the full-reference guide when the brief has reference tags.
/// `None` when the skill is not installed (the writer then uses its own short rules).
pub(crate) fn h3_prompt_guide(desktop: &Desktop, references: bool) -> Option<String> {
    let main = read(desktop, H3_PROMPT_SKILL, None).ok()?;
    let mut text = format!("## SKILL.md\n{main}");
    for (file, wanted) in [("references/base-en.txt", true), ("references/ref-en.txt", references)] {
        if let Some(part) = wanted.then(|| read(desktop, H3_PROMPT_SKILL, Some(file)).ok()).flatten() {
            text.push_str(&format!("\n\n## {file}\n{part}"));
        }
    }
    Some(text)
}

pub(crate) fn read(desktop: &Desktop, name: &str, file: Option<&str>) -> Result<String> {
    ensure!(valid_name(name), "Unknown skill \"{name}\"");
    let dir = folder(desktop)?.join(name);
    ensure!(dir.join("SKILL.md").is_file(), "Skill \"{name}\" is not installed");
    let relative = inner_path(file.unwrap_or("SKILL.md")).context("Unsafe file path")?;
    let path = dir.join(relative);
    ensure!(path.is_file(), "No such file in {name}. Files: {}", list_in(&folder(desktop)?)?
        .into_iter().find(|s| s.name == name).map(|s| s.files.join(", ")).unwrap_or_default());
    let mut text = String::new();
    fs::File::open(&path)?.take(READ_LIMIT).read_to_string(&mut text).context("Not a text file")?;
    Ok(text)
}

/// `name: description` lines for GODO's instructions.
pub(crate) fn summary(desktop: &Desktop) -> String {
    list(desktop)
        .map(|skills| {
            skills
                .iter()
                .map(|s| format!("- {}: {} (files: {})", s.name, s.description, s.files.join(", ")))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn download(remote: &Remote) -> Result<Bundle> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()?;
    let mut files = Vec::new();
    for (path, sha256) in remote.files {
        let bytes = client
            .get(format!("{}{path}", remote.base))
            .send()
            .and_then(|r| r.error_for_status())
            .with_context(|| format!("Could not download {}/{path}", remote.name))?
            .bytes()?;
        let digest = format!("{:x}", Sha256::digest(&bytes));
        if digest != *sha256 {
            bail!("{}/{path} did not match its published checksum", remote.name);
        }
        files.push((format!("{}/{path}", remote.name), bytes.to_vec()));
    }
    Bundle::new(files)
}

fn bundled(name: &str, bytes: &[u8]) -> Result<Bundle> {
    let bundle = Bundle::new(read_zip(std::io::Cursor::new(bytes))?)?;
    ensure!(bundle.name == name, "Built-in skill {name} is packed under another name");
    Ok(bundle)
}

/// The `version:` line of a skill's SKILL.md (empty when it has none).
fn version_of(text: &str) -> String {
    text.lines()
        .take_while(|line| !line.is_empty())
        .find_map(|line| line.strip_prefix("version:"))
        .map(unquote)
        .unwrap_or_default()
}

/// Names of the default skills already offered once, from the marker file (an old marker holding
/// "1" means only h3-prompt-writing was offered).
fn offered(root: &Path) -> Vec<String> {
    let text = fs::read_to_string(root.join(OFFERED)).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| if line == "1" { H3_PROMPT_SKILL.to_owned() } else { line.to_owned() })
        .collect()
}

fn mark_offered(root: &Path, names: &[String]) -> Result<()> {
    let mut all = offered(root);
    for name in names {
        if !all.contains(name) {
            all.push(name.clone());
        }
    }
    fs::write(root.join(OFFERED), all.join("\n") + "\n")?;
    Ok(())
}

/// The built-in skills: install those not offered yet (`all` installs every missing one), and
/// bring an installed copy up to the version this app carries. Returns the names written.
fn install_bundled(root: &Path, all: bool) -> Result<Vec<String>> {
    let done = offered(root);
    let mut written = Vec::new();
    for (name, bytes) in BUNDLED {
        let installed = fs::read_to_string(root.join(name).join("SKILL.md")).ok();
        let bundle = bundled(name, bytes)?;
        let shipped = bundle
            .files
            .iter()
            .find(|(path, _)| path == Path::new("SKILL.md"))
            .map(|(_, text)| version_of(&String::from_utf8_lossy(text)))
            .unwrap_or_default();
        let wanted = match &installed {
            None => all || !done.iter().any(|n| n == name),
            Some(text) => version_of(text) != shipped,
        };
        if wanted {
            written.push(bundle.install(root)?);
        }
    }
    let names: Vec<String> = BUNDLED.iter().map(|(name, _)| (*name).to_owned()).collect();
    mark_offered(root, &names)?;
    Ok(written)
}

/// Install the default skills that are missing (the button in Settings). Returns the names installed.
pub(crate) fn install_defaults(desktop: &Desktop) -> Result<Vec<String>> {
    let root = folder(desktop)?;
    let mut installed = install_bundled(&root, true)?;
    for remote in DEFAULTS {
        if !root.join(remote.name).join("SKILL.md").is_file() {
            installed.push(download(remote)?.install(&root)?);
        }
    }
    let names: Vec<String> = DEFAULTS.iter().map(|d| d.name.to_owned()).collect();
    mark_offered(&root, &names)?;
    Ok(installed)
}

/// Every start: a default skill is offered once, so one the person uninstalled stays uninstalled;
/// a built-in skill that is installed is updated when this app carries another version.
pub(crate) fn first_start(desktop: Desktop) {
    std::thread::spawn(move || offer(&desktop));
}

/// The same, waited for. The installer does this too: an agent may work for weeks with the window never opened,
/// and its guide names these files.
pub(crate) fn offer(desktop: &Desktop) {
    let Ok(root) = folder(desktop) else { return };
    if let Err(error) = install_bundled(&root, false) {
        eprintln!("Built-in skills not installed: {error:#}");
    }
    let done = offered(&root);
    if DEFAULTS.iter().any(|d| !done.iter().any(|n| n == d.name)) && let Err(error) = install_defaults(desktop) {
        eprintln!("Default skills not installed yet: {error:#}");
    }
}

#[tauri::command]
pub async fn skills(desktop: State<'_, Desktop>) -> Reply<Vec<Skill>> {
    let desktop = desktop.inner().clone();
    blocking(move || list(&desktop)).await
}

#[tauri::command]
pub async fn install_skill(desktop: State<'_, Desktop>, file: String) -> Reply<String> {
    let desktop = desktop.inner().clone();
    blocking(move || {
        let path = PathBuf::from(file.trim());
        ensure!(path.is_absolute() && path.exists(), "Choose a .skill file or a skill folder");
        install_from(&desktop, &path)
    })
    .await
}

#[tauri::command]
pub async fn uninstall_skill(desktop: State<'_, Desktop>, name: String) -> Reply<()> {
    let desktop = desktop.inner().clone();
    blocking(move || uninstall(&desktop, &name)).await
}

#[tauri::command]
pub async fn install_default_skills(desktop: State<'_, Desktop>) -> Reply<Vec<String>> {
    let desktop = desktop.inner().clone();
    blocking(move || install_defaults(&desktop)).await
}
