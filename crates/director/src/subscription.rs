// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! The ChatGPT subscription: text goes through `chatgpt` (device sign-in and the Codex backend,
//! as Hermes Agent does it, no CLI needed); GPT Image runs the official Codex CLI, which reads the
//! same sign-in from the app's own Codex folder (`set_home`), apart from the person's Codex CLI,
//! so signing in or out here never touches another program's sign-in.
//! No shell or project data directory is passed to the child.

use super::MAX_BYTES;
use crate::chatgpt;
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{AccountModel, BrainProvider, BrainSettings, CodexAccount, DeviceCode, Effort};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::Duration,
};

static HOME: OnceLock<PathBuf> = OnceLock::new();

/// The folder where Codex keeps the app's own ChatGPT sign-in. Set once when the app opens its
/// data folder; the first value wins.
pub fn set_home(folder: PathBuf) {
    let _ = HOME.set(folder);
}

/// CODEX_HOME for every Codex the app starts and the store of its ChatGPT sign-in. Never falls
/// back to the person's own Codex folder: without `set_home` (tests, tools) nothing is signed in.
pub fn codex_home() -> Result<PathBuf> {
    let home = HOME
        .get()
        .cloned()
        .context("Connect a ChatGPT account in Settings → AI brain first")?;
    std::fs::create_dir_all(&home).context("Cannot create the Codex sign-in folder")?;
    Ok(home)
}

const EVENT_LIMIT: u64 = 4 * MAX_BYTES;
const EXEC_SECONDS: u64 = 600;
const DISABLED: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "shell_snapshot",
    "view_image",
    "code_mode",
    "browser_use",
    "computer_use",
    "in_app_browser",
    "apps",
    "plugins",
    "enable_mcp_apps",
    "hooks",
    "multi_agent",
    "multi_agent_v2",
    "image_generation",
    "config_tools",
    "memories",
    "skill_mcp_dependency_install",
    "tool_suggest",
    "request_permissions_tool",
    "goals",
    "sleep_tool",
    "standalone_web_search",
];

/// A structural preview only. It neither resolves executables nor checks accounts.
pub fn plan(settings: &BrainSettings) -> Result<Value> {
    settings.validate().map_err(anyhow::Error::msg)?;
    Ok(json!({
        "dry_run":true, "gpu_used":false,
        "provider": BrainProvider::Subscription,
        "model": if settings.model.is_empty() { "account-default" } else { settings.model.as_str() },
        "effort": settings.effort.as_str(),
        "sandbox": "read-only",
        "ephemeral": true,
        "auth": "chatgpt",
        "timeout_seconds": EXEC_SECONDS,
    }))
}

/// Every official codex.exe this PC has, most likely first: PATH, the npm global folder (even
/// when it is not on PATH), WinGet, Cargo and Scoop, then the copy bundled in a code editor's
/// OpenAI extension. Duplicates are removed.
pub fn find_codex() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = search_folders()
        .iter()
        .flat_map(|dir| [Some(dir.join("codex.exe")).filter(|f| f.is_file()), npm_codex(dir)])
        .flatten()
        .collect();
    for extensions in editor_folders() {
        found.extend(editor_codex(&extensions));
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|file| {
        dunce::canonicalize(file)
            .is_ok_and(|real| seen.insert(real.to_string_lossy().to_lowercase()))
    });
    found
}

/// The user folders to look in. A profile folder comes from USERPROFILE, else from the APPDATA
/// or LOCALAPPDATA it holds, so one missing variable does not hide every place.
fn profile() -> Option<PathBuf> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute());
    env("USERPROFILE")
        .or_else(|| env("APPDATA").and_then(|d| d.parent()?.parent().map(Path::to_owned)))
        .or_else(|| env("LOCALAPPDATA").and_then(|d| d.parent()?.parent().map(Path::to_owned)))
}

/// Folders that may hold codex.exe or the npm `codex.cmd` launcher, most likely first.
fn search_folders() -> Vec<PathBuf> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let user = profile();
    let roaming = env("APPDATA").or_else(|| user.as_ref().map(|u| u.join("AppData").join("Roaming")));
    let local = env("LOCALAPPDATA").or_else(|| user.as_ref().map(|u| u.join("AppData").join("Local")));
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    dirs.extend(roaming.map(|d| d.join("npm")));
    dirs.extend(env("npm_config_prefix"));
    dirs.extend(env("ProgramFiles").map(|d| d.join("nodejs")));
    if let Some(local) = &local {
        dirs.push(local.join("Microsoft").join("WinGet").join("Links"));
        dirs.push(local.join("pnpm"));
        dirs.push(local.join("Programs").join("codex"));
    }
    if let Some(user) = &user {
        dirs.push(user.join(".cargo").join("bin"));
        dirs.push(user.join("scoop").join("shims"));
        dirs.push(user.join(".bun").join("bin"));
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|dir| seen.insert(dir.to_string_lossy().to_lowercase()));
    dirs
}

fn editor_folders() -> Vec<PathBuf> {
    profile()
        .map(|home| {
            [".vscode", ".vscode-insiders", ".cursor", ".windsurf", ".antigravity"]
                .map(|editor| home.join(editor).join("extensions"))
                .to_vec()
        })
        .unwrap_or_default()
}

/// Every place the scan looks, for the message shown when nothing is found.
pub fn searched_places() -> Vec<String> {
    search_folders()
        .into_iter()
        .chain(editor_folders())
        .map(|dir| dir.display().to_string())
        .collect()
}

/// codex.exe bundled in an editor's official OpenAI extension (newest version folder first).
fn editor_codex(extensions: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(extensions) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().starts_with("openai.chatgpt-"))
        })
        .collect();
    folders.sort();
    folders.reverse();
    folders
        .into_iter()
        .flat_map(|folder| {
            ["windows-x86_64", "windows-aarch64"]
                .map(|platform| folder.join("bin").join(platform).join("codex.exe"))
        })
        .filter(|file| file.is_file())
        .collect()
}

fn resolve(configured: &str) -> Result<PathBuf> {
    let path = if configured.trim().is_empty() {
        find_codex()
            .into_iter()
            .next()
            .context("No codex.exe found on this PC. Install the official Codex CLI, then press Scan in Settings")?
    } else {
        PathBuf::from(configured)
    };
    ensure!(path.is_absolute(), "Select an absolute path to codex.exe");
    let file = dunce::canonicalize(&path).context("Cannot find codex.exe")?;
    ensure!(
        file.is_file()
            && file
                .file_name()
                .is_some_and(|s| s.eq_ignore_ascii_case("codex.exe")),
        "Select the native codex.exe"
    );
    Ok(file)
}

/// The native codex.exe inside the official npm package, when `dir` holds its `codex.cmd` launcher.
fn npm_codex(dir: &Path) -> Option<PathBuf> {
    if !dir.join("codex.cmd").is_file() {
        return None;
    }
    let package = dir.join("node_modules").join("@openai").join("codex");
    [
        ("codex-win32-x64", "x86_64-pc-windows-msvc"),
        ("codex-win32-arm64", "aarch64-pc-windows-msvc"),
    ]
    .into_iter()
    .flat_map(|(platform, triple)| {
        [
            package.join("node_modules").join("@openai").join(platform).join("vendor").join(triple).join("bin").join("codex.exe"),
            package.join("vendor").join(triple).join("codex").join("codex.exe"),
        ]
    })
    .find(|file| file.is_file())
}

// Deliberately omit inherited API keys, endpoints, desktop thread state and tool settings.
fn base(binary: &Path, work: &Path) -> Command {
    let mut cmd = Command::new(binary);
    cmd.env_clear()
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for key in [
        "SystemRoot",
        "WINDIR",
        "SystemDrive",
        "USERPROFILE",
        "HOME",
        "LOCALAPPDATA",
        "APPDATA",
        "PROGRAMDATA",
    ] {
        if let Some(value) = std::env::var_os(key).filter(|p| Path::new(p).is_absolute()) {
            cmd.env(key, value);
        }
    }
    // The app's own sign-in, or (folder not set) the empty work folder: never the person's Codex.
    cmd.env("CODEX_HOME", codex_home().unwrap_or_else(|_| work.to_path_buf()));
    if let Some(root) = std::env::var_os("SystemRoot") {
        cmd.env("PATH", PathBuf::from(root).join("System32"));
    }
    cmd.env("TEMP", work).env("TMP", work);
    cmd
}

#[derive(Debug, PartialEq, Eq)]
enum LoginState {
    SignedOut,
    ChatGpt,
    Other,
}

fn login_state(success: bool, output: &str) -> LoginState {
    // Codex may print WARNING lines (folder notices) before the status itself.
    let lines: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("WARNING:"))
        .collect();
    match (success, lines.as_slice()) {
        (true, ["Logged in using ChatGPT"]) => LoginState::ChatGpt,
        (false, ["Not logged in"]) => LoginState::SignedOut,
        _ => LoginState::Other,
    }
}

/// The feature flags this Codex knows, from `codex features list`; None when it cannot say.
fn known_features(binary: &Path, work: &Path) -> Option<Vec<String>> {
    let mut cmd = base(binary, work);
    let mut buffer = tempfile::tempfile().ok()?;
    cmd.args(["features", "list"]).stdout(buffer.try_clone().ok()?);
    let exit = ingod_process::run(&mut cmd, Duration::from_secs(15), || Ok(false)).ok()?;
    let text = read_bounded(&mut buffer, 256 * 1024).ok()?;
    let names = feature_names(&text);
    (exit.success() && !names.is_empty()).then_some(names)
}

fn feature_names(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'))
        .map(str::to_owned)
        .collect()
}

/// `--disable` for each of `DISABLED` this Codex knows (all of them when it cannot list its
/// flags), except `keep`. An unknown flag makes Codex refuse to start.
fn disable_args(binary: &Path, work: &Path, keep: &str) -> Vec<String> {
    let known = known_features(binary, work);
    DISABLED
        .iter()
        .filter(|feature| **feature != keep)
        .filter(|feature| known.as_ref().is_none_or(|list| list.iter().any(|k| k == *feature)))
        .flat_map(|feature| ["--disable".to_owned(), (*feature).to_owned()])
        .collect()
}

fn check_login(binary: &Path, work: &Path) -> Result<LoginState> {
    let mut cmd = base(binary, work);
    // CLI 0.177.4 prints login status on stderr. Never echo diagnostics or partial keys.
    let mut buffer = tempfile::tempfile()?;
    cmd.args(["login", "status"]).stderr(buffer.try_clone()?);
    let exit = ingod_process::run(&mut cmd, Duration::from_secs(15), || Ok(false))?;
    let text = read_bounded(&mut buffer, 8192)?;
    Ok(login_state(exit.success(), &text))
}

/// Whether a ChatGPT account is connected to the app. No CLI is needed.
pub fn status(_binary: &str) -> Result<bool> {
    chatgpt::signed_in()
}

/// GPT Image can draw: an account is connected and a Codex CLI is found to run its image tool.
pub fn image_ready(binary: &str) -> Result<bool> {
    Ok(chatgpt::signed_in()? && resolve(binary).is_ok())
}

/// The ChatGPT connection (who, which plan) and the Codex CLI that GPT Image uses, when there is
/// one. Never fails for a missing codex.exe: the answer says where the app looked.
pub fn account(binary: &str) -> Result<CodexAccount> {
    let home = codex_home()?.display().to_string();
    let (email, plan) = chatgpt::identity()?.unwrap_or_default();
    let mut account = CodexAccount {
        signed_in: chatgpt::signed_in()?,
        email,
        plan,
        home,
        ..Default::default()
    };
    match resolve(binary) {
        Ok(file) => {
            let work = tempfile::tempdir()?;
            account.version = version(&file, work.path()).unwrap_or_default();
            account.binary = file.display().to_string();
        }
        Err(_) => account.searched = searched_places(),
    }
    Ok(account)
}

fn version(binary: &Path, work: &Path) -> Result<String> {
    let mut cmd = base(binary, work);
    let mut buffer = tempfile::tempfile()?;
    cmd.arg("--version").stdout(buffer.try_clone()?);
    let exit = ingod_process::run(&mut cmd, Duration::from_secs(15), || Ok(false))?;
    ensure!(exit.success(), "codex --version failed");
    let text = read_bounded(&mut buffer, 4096)?;
    Ok(text.trim().trim_start_matches("codex-cli").trim().to_owned())
}

/// The models the connected account may use, from the Codex backend's catalog.
pub fn models(_binary: &str) -> Result<Vec<AccountModel>> {
    chatgpt::models()
}

/// Connect a ChatGPT account with a link and a one-time code (see `chatgpt::device_login`).
pub fn device_login(
    _binary: &str,
    on_code: impl FnMut(&DeviceCode),
    cancelled: impl FnMut() -> bool,
) -> Result<()> {
    chatgpt::device_login(on_code, cancelled)
}

pub(crate) fn parse_models(text: &str) -> Result<Vec<AccountModel>> {
    let catalog: Value = serde_json::from_str(text).context("Unreadable model list")?;
    let mut list: Vec<(i64, AccountModel)> = catalog["models"]
        .as_array()
        .context("Unreadable model list")?
        .iter()
        .filter(|m| {
            m["visibility"]
                .as_str()
                .is_none_or(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "hide" | "hidden"))
        })
        .filter_map(|m| {
            let id = m["slug"].as_str()?.trim().to_owned();
            if !ingod_contracts::valid_model_id(&id) {
                return None;
            }
            let efforts: Vec<Effort> = m["supported_reasoning_levels"]
                .as_array()
                .map(|levels| {
                    levels
                        .iter()
                        .filter_map(|l| l["effort"].as_str().or(l.as_str()))
                        .filter_map(Effort::parse)
                        .collect()
                })
                .unwrap_or_default();
            let default_effort = m["default_reasoning_level"]
                .as_str()
                .and_then(Effort::parse)
                .filter(|e| efforts.is_empty() || efforts.contains(e))
                .or_else(|| efforts.first().copied())
                .unwrap_or_default();
            let title = m["display_name"].as_str().filter(|t| !t.trim().is_empty()).unwrap_or(&id);
            let description: String = m["description"].as_str().unwrap_or("").chars().take(300).collect();
            Some((
                m["priority"].as_i64().unwrap_or(10_000),
                AccountModel {
                    title: title.trim().to_owned(),
                    id,
                    description,
                    efforts,
                    default_effort,
                },
            ))
        })
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
    list.dedup_by(|a, b| a.1.id == b.1.id);
    Ok(list.into_iter().map(|(_, model)| model).collect())
}

/// Invoked only by the explicit sign-in button, never as a chat fallback.
pub fn login(binary: &str) -> Result<()> {
    let binary = resolve(binary)?;
    let work = tempfile::tempdir()?;
    match check_login(&binary, work.path())? {
        LoginState::ChatGpt => return Ok(()),
        LoginState::SignedOut => {}
        LoginState::Other => {
            bail!("Check the existing login in Codex CLI before signing in with ChatGPT.")
        }
    }
    let mut cmd = base(&binary, work.path());
    cmd.arg("login");
    let exit = ingod_process::run(&mut cmd, Duration::from_secs(300), || Ok(false))?;
    ensure!(
        exit.success() && check_login(&binary, work.path())? == LoginState::ChatGpt,
        "ChatGPT sign-in did not complete. Sign in with the official Codex CLI."
    );
    Ok(())
}

/// Forget the app's ChatGPT sign-in (the same one GPT Image's Codex CLI reads). Invoked only
/// by the explicit sign-out button.
pub fn logout(_binary: &str) -> Result<()> {
    chatgpt::logout()
}

/// GPT Image with the user's own ChatGPT sign-in in the official Codex CLI. The CLI draws one
/// picture with its image tool and keeps it under CODEX_HOME\generated_images\<thread>; the
/// picture is copied to `target`. No token is read and no endpoint is called by the app itself.
pub fn image(
    settings: &BrainSettings,
    brief: &str,
    references: &[PathBuf],
    target: &Path,
) -> Result<()> {
    settings.validate().map_err(anyhow::Error::msg)?;
    let brief = brief.trim();
    ensure!(
        !brief.is_empty() && brief.chars().count() <= 8000,
        "Describe the picture in 1 to 8000 characters"
    );
    ensure!(references.len() <= 8, "Attach at most 8 reference pictures");
    let binary = resolve(&settings.codex_binary)?;
    let work = tempfile::tempdir()?;
    ensure!(
        check_login(&binary, work.path())? == LoginState::ChatGpt,
        "Sign in with ChatGPT in Settings first"
    );
    let mut cmd = base(&binary, work.path());
    cmd.args([
        "exec",
        "--ephemeral",
        "--ignore-user-config",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
        "--json",
        "--color",
        "never",
    ]);
    // No --model: the picture is drawn by the image tool, and Codex's own default model is the
    // one every ChatGPT plan can use (a text model chosen for the brain may not be).
    for config in [
        r#"model_provider="openai""#,
        r#"forced_login_method="chatgpt""#,
        r#"approval_policy="never""#,
        r#"web_search="disabled""#,
        "project_doc_max_bytes=0",
        "include_environment_context=false",
        "tools.update_plan.enabled=false",
        "features.skip_host_skill_discovery=true",
        r#"developer_instructions="Draw exactly one picture with the image generation tool from the user's brief and any attached pictures, then reply with only the word done. Do not run commands, read files or use any other tool.""#,
    ] {
        cmd.args(["-c", config]);
    }
    cmd.args(disable_args(&binary, work.path(), "image_generation"));
    for reference in references {
        let file = reference.canonicalize().context("Reference picture not found")?;
        ensure!(file.is_file(), "A reference must be a picture file");
        cmd.arg("-i").arg(file);
    }
    cmd.arg("-");
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(brief.as_bytes())?;
    stdin.rewind()?;
    let mut stdout = tempfile::tempfile()?;
    cmd.stdin(stdin).stdout(stdout.try_clone()?);
    let exit = ingod_process::run(&mut cmd, Duration::from_secs(EXEC_SECONDS), || {
        ensure!(
            stdout.metadata()?.len() <= EVENT_LIMIT,
            "Codex event limit exceeded"
        );
        Ok(false)
    })?;
    ensure!(
        exit.success(),
        "GPT Image failed. Check ChatGPT login, plan and image limits."
    );
    let thread = image_thread(&read_bounded(&mut stdout, EVENT_LIMIT)?)?;
    let home = codex_home()?;
    let folder = home.join("generated_images").join(&thread);
    let picture = std::fs::read_dir(&folder)
        .context("GPT Image made no picture. Ask again with a clearer brief.")?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .max()
        .map(|(_, path)| path)
        .context("GPT Image made no picture. Ask again with a clearer brief.")?;
    let size = picture.metadata()?.len();
    ensure!(size > 0 && size <= 64 * 1024 * 1024, "Unexpected GPT Image file size");
    std::fs::copy(&picture, target)?;
    Ok(())
}

/// The thread id of a finished image turn. Only a plain id may become a folder name.
fn image_thread(events: &str) -> Result<String> {
    let mut thread = None;
    let mut complete = false;
    for line in events.lines().filter(|s| !s.is_empty()) {
        let event: Value = serde_json::from_str(line)
            .map_err(|_| anyhow::anyhow!("Invalid event from Codex CLI"))?;
        match event["type"].as_str() {
            Some("thread.started") => thread = event["thread_id"].as_str().map(str::to_owned),
            Some("turn.completed") => complete = true,
            Some("turn.failed" | "error") => bail!("GPT Image failed. Check ChatGPT login, plan and image limits."),
            _ => {}
        }
    }
    ensure!(complete, "GPT Image did not finish");
    let thread = thread.context("Codex did not report its thread")?;
    ensure!(
        (8..=64).contains(&thread.len())
            && thread.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "Unexpected Codex thread id"
    );
    Ok(thread)
}

fn read_bounded(file: &mut File, limit: u64) -> Result<String> {
    file.rewind()?;
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= limit,
        "Codex output exceeds the size limit"
    );
    Ok(text)
}

/// One text request with the connected ChatGPT account (no CLI; see `chatgpt::chat`).
pub fn chat(settings: &BrainSettings, messages: Value) -> Result<String> {
    ensure!(
        settings.provider == BrainProvider::Subscription,
        "Select ChatGPT subscription first"
    );
    settings.validate().map_err(anyhow::Error::msg)?;
    chatgpt::chat(settings, messages)
}

#[cfg(test)]
mod tests;
