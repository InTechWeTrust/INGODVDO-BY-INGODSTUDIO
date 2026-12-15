//! What the uninstaller removes besides the program, by the person's two ticks on its first page:
//! `app` (the program and the runtimes it set up), `models` (also every model the checklist lists
//! as installed), `media` (also projects, renders, sounds, the studio and the database, but no
//! model) or `all` (both). Everything goes
//! to the Windows Recycle Bin. Only items the app itself lists are taken: a shared Models folder
//! keeps every file of other programs, and a projects folder elsewhere keeps what is not a project.

use crate::desktop::{Desktop, data_root};
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    App,
    Models,
    Media,
    All,
}

impl Scope {
    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text {
            "app" => Self::App,
            "models" => Self::Models,
            "media" => Self::Media,
            "all" => Self::All,
            _ => bail!("Choose app, models, media or all"),
        })
    }
}

/// Run from the uninstaller, before it deletes the program files.
pub fn run(scope: Scope) -> Result<()> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("Missing application folder")?;
    // Only an installed copy (its uninstaller beside it) cleans up after itself.
    ensure!(
        dir.join("uninstall.exe").is_file(),
        "This copy of INGODVDO was not installed by its installer"
    );
    let desktop = Desktop::open(data_root()?)?;
    let mut failed = Vec::new();
    let take = |path: &Path, failed: &mut Vec<String>| {
        if path.exists()
            && let Err(error) = trash::delete(path)
        {
            failed.push(format!("{}: {error}", path.display()));
        }
    };
    take(&desktop.workspace().join("runtime"), &mut failed);
    // What the installer's download step put beside the program (Tela, Basalt, Bandit v2; uv from older versions): the
    // uninstaller only knows the files it copied itself.
    for folder in ["runtime", "bundled"] {
        take(&dir.join(folder), &mut failed);
    }
    let _ = std::fs::remove_file(dir.join("first-run.json"));
    if matches!(scope, Scope::Models | Scope::All) {
        let models = crate::models::inventory(&desktop, None)?;
        // A bundled model sits in the program folder and goes with it.
        for entry in models.entries.iter().filter(|entry| entry.bytes.is_some() && !entry.bundled) {
            if let Err(error) = crate::models::remove(&desktop, None, &entry.folder, &entry.file) {
                failed.push(format!("{}: {error:#}", entry.name));
            }
        }
        // The default Models folder inside the program folder goes once it holds nothing else.
        remove_empty(&desktop.workspace().join("models"));
    }
    if matches!(scope, Scope::Media | Scope::All) {
        let projects = desktop.projects_root();
        if projects.starts_with(desktop.workspace()) {
            take(&projects, &mut failed);
        } else {
            for folder in project_folders(&desktop)? {
                take(&folder, &mut failed);
            }
        }
        for folder in ["studio", "sound", "input", "output", "temp"] {
            take(&desktop.workspace().join(folder), &mut failed);
        }
        // Last, the database and render files: closed first, so Windows lets them go.
        let data = desktop.root.clone();
        drop(desktop);
        take(&data, &mut failed);
    }
    if failed.is_empty() {
        Ok(())
    } else {
        bail!("Some items stay in place:\n{}", failed.join("\n"))
    }
}

/// The folder of every project the app knows, inside the projects folder.
fn project_folders(desktop: &Desktop) -> Result<Vec<PathBuf>> {
    let root = desktop.projects_root();
    let projects = desktop.db(|store| store.board(None))?.projects;
    Ok(projects
        .iter()
        .filter_map(|series| desktop.existing_folder(ingod_project::DeleteKind::Film, series.id))
        .filter(|folder| folder.parent() == Some(root.as_path()))
        .collect())
}

/// Remove a folder tree that holds only empty folders; leave it when any file is left.
fn remove_empty(dir: &Path) -> bool {
    let Ok(children) = std::fs::read_dir(dir) else { return false };
    let mut empty = true;
    for child in children.flatten() {
        let path = child.path();
        empty &= path.is_dir() && remove_empty(&path);
    }
    empty && std::fs::remove_dir(dir).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_choices_and_only_empty_model_folders_go() -> Result<()> {
        assert_eq!(Scope::parse("app")?, Scope::App);
        assert_eq!(Scope::parse("models")?, Scope::Models);
        assert_eq!(Scope::parse("media")?, Scope::Media);
        assert_eq!(Scope::parse("all")?, Scope::All);
        assert!(Scope::parse("everything").is_err());
        let dir = tempfile::tempdir()?;
        let models = dir.path().join("models");
        std::fs::create_dir_all(models.join("LLM"))?;
        std::fs::create_dir_all(models.join("TTS/kept"))?;
        std::fs::write(models.join("TTS/kept/voice.bin"), b"x")?;
        assert!(!remove_empty(&models));
        assert!(!models.join("LLM").exists());
        assert!(models.join("TTS/kept/voice.bin").is_file());
        std::fs::remove_file(models.join("TTS/kept/voice.bin"))?;
        assert!(remove_empty(&models));
        assert!(!models.exists());
        Ok(())
    }
}
