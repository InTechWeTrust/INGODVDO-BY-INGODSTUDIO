// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

/// The GPU launcher (lsplug, from the owner's llama-swap setup), when there is one. It is
/// optional: with none set in Settings, Tela runs directly (an empty path).
pub fn launcher(configured: &str) -> Result<PathBuf> {
    let file = configured.trim();
    if file.is_empty() {
        // Where the owner's llama-swap setup keeps it; anywhere else Tela runs directly.
        return Ok([
            r"D:\Programs\Local-LLM\plugins\.venv\Scripts\lsplug.exe",
            r"G:\Programs\Local-LLM\plugins\.venv\Scripts\lsplug.exe",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file() && venv_starts(path))
        .unwrap_or_default());
    }
    let path = selected_file(file, "lsplug")?;
    ensure!(
        path.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("lsplug.exe")),
        "Expected lsplug.exe"
    );
    Ok(path)
}

/// A venv's program needs the Python the venv was made from. In another Windows account on the same
/// PC that Python can sit in a profile this account may not open; then Tela runs directly.
pub(crate) fn venv_starts(program: &Path) -> bool {
    let Some(venv) = program.parent().and_then(Path::parent) else { return false };
    std::fs::read_to_string(venv.join("pyvenv.cfg"))
        .ok()
        .and_then(|cfg| {
            cfg.lines().filter_map(|line| line.split_once('=')).find(|(key, _)| key.trim() == "home").map(|(_, home)| PathBuf::from(home.trim()))
        })
        .is_some_and(|home| home.join("python.exe").is_file())
}

// Build the wrapper only at the launch boundary. Warm payloads always see native arguments.
pub fn guard(launcher: &Path, direct: &Command) -> Command {
    if launcher.as_os_str().is_empty() {
        let mut plain = Command::new(direct.get_program());
        plain.env_clear().args(direct.get_args());
        for (key, value) in direct.get_envs() {
            if let Some(value) = value {
                plain.env(key, value);
            }
        }
        for key in ["SYSTEMROOT", "WINDIR", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "TEMP", "TMP"] {
            if direct.get_envs().all(|(set, _)| set != key)
                && let Some(value) = std::env::var_os(key)
            {
                plain.env(key, value);
            }
        }
        return plain;
    }
    let mut guarded = Command::new(launcher);
    guarded
        .env_clear()
        .args(["run", "--"])
        .arg(direct.get_program())
        .args(direct.get_args());
    for (key, value) in direct.get_envs() {
        if let Some(value) = value {
            guarded.env(key, value);
        }
    }
    // lsplug uses the shared HTTP hold, not a per-TEMP lock. Keep Windows profile paths
    // available to its venv, without forwarding Python startup configuration.
    for key in ["USERPROFILE", "LOCALAPPDATA", "APPDATA", "PROGRAMDATA"] {
        if let Some(value) = std::env::var_os(key) {
            guarded.env(key, value);
        }
    }
    guarded.env("PYTHONUTF8", "1").env("PYTHONNOUSERSITE", "1");
    guarded
}
