// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::{Context, Result, ensure};
use ingod_contracts::{Id, RenderSpec, Settings};
use ingod_media::Media;
use ingod_project::Store;
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::AtomicBool},
};
use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

#[derive(Debug)]
pub struct QueueBusy;

impl fmt::Display for QueueBusy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("queue_busy: INGODVDO's window or a background worker already renders this queue, so there is nothing to start, close or end. Send the clip (ingodvdo-cli.cmd REQUEST.json) and follow it with wait_job job=N")
    }
}

impl std::error::Error for QueueBusy {}

thread_local! {
    /// Set on a render job's thread while it holds the compute slot, so the job's own steps
    /// (voices, Smart Audit, prompt fixes, the notebook) use that slot instead of waiting for it.
    static JOB_COMPUTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Marks this thread as a render job that holds the compute slot, until dropped.
pub struct JobCompute(());

impl JobCompute {
    pub fn begin() -> Self {
        JOB_COMPUTE.set(true);
        Self(())
    }
}

impl Drop for JobCompute {
    fn drop(&mut self) {
        JOB_COMPUTE.set(false);
    }
}

/// True on a render job's thread: the job already holds the GPU and compute locks.
pub fn in_job() -> bool {
    JOB_COMPUTE.get()
}

/// The compute slot: the file lock itself, or the one the running job on this thread holds.
pub enum ComputeSlot {
    Own(#[allow(dead_code)] File),
    Job,
}

/// How long a waiting brain request keeps the queue from starting the next render.
const BRAIN_WAIT_FRESH: std::time::Duration = std::time::Duration::from_secs(20);

pub fn data_root() -> Result<PathBuf> {
    if let Some(root) = std::env::var_os("INGODVDO_DATA") {
        return Ok(root.into());
    }
    // An installed edition keeps projects, renders and its database beside the app folder
    // (<program>\\data), so nothing it makes lands on the system drive.
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_owned))
    {
        let base = program_workspace(&dir);
        if base != dir.as_path() {
            let data = base.join("data");
            if fs::create_dir_all(&data).is_ok() {
                return Ok(data);
            }
        }
    }
    let profile =
        std::env::var_os("LOCALAPPDATA").context("Set INGODVDO_DATA to an absolute path")?;
    let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json"))?;
    Ok(PathBuf::from(profile).join(
        config["identifier"]
            .as_str()
            .context("Missing Tauri identifier")?,
    ))
}

#[derive(Clone)]
pub struct Desktop {
    pub root: PathBuf,
    workspace: PathBuf,
    default_models: PathBuf,
    pub temp: PathBuf,
    /// Where each project keeps its own folder (Settings, or `projects` in the program folder).
    projects: Arc<std::sync::RwLock<PathBuf>>,
    store: Arc<Mutex<Store>>,
    pub waiting_for_worker: Arc<AtomicBool>,
    pub warm: Arc<ingod_tela::WarmPool>,
    tasks: Arc<RwLock<()>>,
}

impl Desktop {
    pub fn open(root: PathBuf) -> Result<Self> {
        ensure!(root.is_absolute(), "INGODVDO data folder must be absolute");
        fs::create_dir_all(&root)?;
        let root = dunce::canonicalize(root)?;
        for folder in [
            "assets",
            "runs",
            "exports",
            "agent",
            "cache",
            "timelines",
            "voices",
        ] {
            let path = root.join(folder);
            fs::create_dir_all(&path)?;
            ensure!(
                dunce::canonicalize(path)?.starts_with(&root),
                "Data folder points outside INGODVDO"
            );
        }
        let database = root.join("studio.sqlite3");
        if database.exists() {
            ensure!(
                dunce::canonicalize(&database)?.starts_with(&root),
                "Database points outside INGODVDO"
            );
        }
        let store = Store::open(database)?;
        // The app's own ChatGPT sign-in for Codex, apart from the person's Codex CLI.
        if !cfg!(test) {
            ingod_director::subscription::set_home(root.join("codex"));
        }
        // Tests keep every folder inside their own data folder.
        let isolated = cfg!(test) || std::env::var_os("INGODVDO_DATA").is_some();
        let executable_dir = if isolated {
            root.clone()
        } else {
            let executable = std::env::current_exe()?;
            executable
                .parent()
                .context("Missing application folder")?
                .to_owned()
        };
        let workspace_base = if isolated {
            &executable_dir
        } else {
            program_workspace(&executable_dir)
        };
        let (workspace, default_models) = match prepare_workspace(workspace_base, &executable_dir) {
            Ok(paths) => paths,
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                let fallback = root.join("workspace");
                prepare_workspace(&fallback, &fallback)?
            }
            Err(error) => return Err(error.into()),
        };
        let projects = projects_root(&store.settings()?.projects_folder, &workspace)?;
        for folder in ["studio", "sound"] {
            fs::create_dir_all(workspace.join(folder))?;
        }
        let desktop = Self {
            root,
            temp: workspace.join("temp"),
            projects: Arc::new(std::sync::RwLock::new(projects)),
            workspace,
            default_models,
            store: Arc::new(Mutex::new(store)),
            waiting_for_worker: Arc::new(AtomicBool::new(false)),
            warm: Arc::new(ingod_tela::WarmPool::default()),
            tasks: Arc::new(RwLock::new(())),
        };
        crate::deletion::set_extra_roots(desktop.media_roots()[1..].to_vec());
        crate::deletion::recover_interrupted_deletions(&desktop)?;
        // Files made before project folders existed move into them, once.
        #[cfg(not(test))]
        crate::layout_move::run(&desktop);
        Ok(desktop)
    }

    pub fn task(&self) -> Result<OwnedRwLockReadGuard<()>> {
        self.tasks
            .clone()
            .try_read_owned()
            .context("แอปกำลังเตรียมอัปเดต")
    }

    pub fn idle(&self) -> Result<OwnedRwLockWriteGuard<()>> {
        self.tasks
            .clone()
            .try_write_owned()
            .context("รองานเรนเดอร์ ส่งออก หรือจัดการโมเดลให้เสร็จก่อน")
    }

    pub fn own_queue(&self) -> Result<File> {
        let guard = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join("desktop.lock"))?;
        if let Err(error) = fs2::FileExt::try_lock_exclusive(&guard) {
            if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
                return Err(QueueBusy.into());
            }
            return Err(error).context("Lock the render queue");
        }
        self.db(|store| store.recover_interrupted())?;
        Ok(guard)
    }

    pub fn hold_gpu(&self, uuid: &str) -> Result<Option<File>> {
        ensure!(ingod_tela::valid_gpu_uuid(uuid), "Invalid GPU UUID");
        self.try_cache_lock(&format!("{uuid}.lock"))
    }

    // lsplug serializes across devices. Coordinate in-process and CLI workers sharing this profile
    // before they claim a job, to avoid waiting on another device's idle server.
    pub fn try_compute_slot(&self) -> Result<Option<File>> {
        self.try_cache_lock("lsplug.lock")
    }

    pub fn reserve_compute(&self) -> Result<ComputeSlot> {
        if JOB_COMPUTE.get() {
            // The render job on this thread owns the slot; free its standby model for the brain.
            self.warm.free()?;
            return Ok(ComputeSlot::Job);
        }
        let slot = self
            .try_compute_slot()?
            .context("Tela or Basalt is busy. Wait for the current request.")?;
        // No new renderer can enter between releasing a standby server and starting its successor.
        self.warm.free()?;
        Ok(ComputeSlot::Own(slot))
    }

    /// Wait until the compute slot is free, asking the queue to hold its next render meanwhile.
    /// Used by GODO's brain, which would otherwise fail while clips render.
    pub fn wait_for_compute(&self, give_up: impl Fn() -> bool, limit: std::time::Duration) -> Result<()> {
        let flag = self.data_dir("cache")?.join("brain-waiting.flag");
        let started = std::time::Instant::now();
        loop {
            fs::write(&flag, b"waiting")?;
            if let Some(slot) = self.try_compute_slot()? {
                drop(slot);
                return Ok(());
            }
            ensure!(!give_up(), "Stopped while waiting for the GPU");
            ensure!(
                started.elapsed() < limit,
                "The GPU stayed busy; ask again when the current render ends"
            );
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    }

    pub fn brain_done_waiting(&self) {
        if let Ok(dir) = self.data_dir("cache") {
            let _ = fs::remove_file(dir.join("brain-waiting.flag"));
        }
    }

    /// A brain request is waiting for the GPU; the queue lets it go first.
    pub fn brain_waiting(&self) -> bool {
        self.data_dir("cache")
            .ok()
            .and_then(|dir| fs::metadata(dir.join("brain-waiting.flag")).ok())
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age < BRAIN_WAIT_FRESH)
    }

    fn try_cache_lock(&self, name: &str) -> Result<Option<File>> {
        let file = self.data_dir("cache")?.join(name);
        let guard = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(file)?;
        match fs2::FileExt::try_lock_exclusive(&guard) {
            Ok(()) => Ok(Some(guard)),
            Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                Ok(None)
            }
            Err(error) => Err(error).context("Acquire compute lock"),
        }
    }

    pub fn db<T>(&self, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        let mut store = self
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock failed"))?;
        f(&mut store)
    }

    pub fn settings(&self) -> Result<Settings> {
        let mut settings = self.db(|store| store.settings())?;
        for (value, name) in [
            (&mut settings.input_folder, "input"),
            (&mut settings.export_folder, "output"),
        ] {
            if value.trim().is_empty() {
                *value = self.workspace.join(name).to_string_lossy().into_owned();
            }
        }
        // An empty choice, or an older Tela that the setup put in a `runtime` folder, follows the
        // Tela this version ships; a Tela the user placed elsewhere stays theirs.
        if let Some(path) = self.recommended_tela()
            && (settings.tela_binary.trim().is_empty()
                || (settings.tela_binary != path && self.runtime_tela(&settings.tela_binary)))
        {
            settings.tela_binary = path;
        }
        // FFmpeg installed on this PC (winget, scoop, by hand) needs no setting; one that moved with an
        // update is found again.
        if !cfg!(test)
            && !(Path::new(&settings.ffmpeg_binary).is_file() && Path::new(&settings.ffprobe_binary).is_file())
            && let Some((ffmpeg, ffprobe)) = crate::setup::find_ffmpeg()
        {
            settings.ffmpeg_binary = ffmpeg.to_string_lossy().into_owned();
            settings.ffprobe_binary = ffprobe.to_string_lossy().into_owned();
        }
        if settings.model_root.trim().is_empty() {
            settings.model_root = self.default_models.to_string_lossy().into_owned();
        }
        if settings.projects_folder.trim().is_empty() {
            settings.projects_folder = self.projects_root().to_string_lossy().into_owned();
        }
        Ok(settings)
    }

    /// The guide the person's own agent reads when it opens the program folder.
    pub fn write_agent_files(&self) {
        if let Err(error) = crate::setup::write_agent_files(&self.workspace, &self.root.join("skills")) {
            eprintln!("Agent guide not written: {error:#}");
        }
    }

    /// The folder that holds one folder per project.
    pub fn projects_root(&self) -> PathBuf {
        self.projects.read().map(|p| p.clone()).unwrap_or_else(|p| p.into_inner().clone())
    }

    /// Use another projects folder from now on (after the projects were moved there).
    pub(crate) fn set_projects_root(&self, folder: &str) -> Result<()> {
        let root = projects_root(folder, &self.workspace)?;
        *self.projects.write().map_err(|_| anyhow::anyhow!("Projects folder lock failed"))? = root;
        crate::deletion::set_extra_roots(self.media_roots()[1..].to_vec());
        Ok(())
    }

    /// Standalone studio takes, one folder per day.
    pub fn studio_root(&self) -> PathBuf {
        self.workspace.join("studio")
    }

    /// The shared sound library and the Voice Masters.
    pub fn sound_root(&self) -> PathBuf {
        self.workspace.join("sound")
    }

    /// The program folder (input, output, projects, studio, sound, temp …).
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// Every folder the app keeps media in: its data folder and the people-facing folders.
    pub fn media_roots(&self) -> Vec<PathBuf> {
        let mut roots = vec![self.root.clone(), self.projects_root(), self.studio_root(), self.sound_root()];
        roots.retain(|root| root.is_dir());
        roots.iter().filter_map(|root| dunce::canonicalize(root).ok()).collect()
    }

    /// The official Tela release the installer ships beside the program, else one in the
    /// program folder's `runtime`.
    pub fn recommended_tela(&self) -> Option<String> {
        let release = format!("Tela-{}", ingod_tela::VERSION);
        let beside = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("runtime")));
        beside
            .into_iter()
            .chain(std::iter::once(self.workspace.join("runtime")))
            .map(|runtime| runtime.join(&release).join("bin/tela.exe"))
            .find(|candidate| candidate.is_file())
            .map(|candidate| candidate.to_string_lossy().into_owned())
    }

    /// `path` is `runtime\Tela-<version>\bin\tela.exe` in one of the folders the setup fills.
    fn runtime_tela(&self, path: &str) -> bool {
        let path = Path::new(path);
        let release = path.parent().and_then(Path::parent);
        let named = release
            .and_then(|dir| dir.file_name())
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("Tela-"));
        let runtime = release.and_then(Path::parent);
        let program = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("runtime")));
        named
            && runtime.is_some_and(|runtime| {
                program.iter().chain(std::iter::once(&self.workspace.join("runtime"))).any(|known| {
                    dunce::canonicalize(known).ok().zip(dunce::canonicalize(runtime).ok()).is_some_and(|(a, b)| a == b)
                        || known == runtime
                })
            })
    }

    pub fn tela(&self, settings: &Settings) -> Result<ingod_tela::Tela> {
        Ok(ingod_tela::Tela::configured(settings, &self.root, &self.temp)?
            .with_input_roots(self.media_roots()))
    }

    pub fn write_output(
        &self,
        settings: &Settings,
        source: &Path,
        prefix: &str,
    ) -> Result<PathBuf> {
        let root = selected_directory(&settings.export_folder, "Folder Output")?;
        self.write_into(&root, source, prefix)
    }

    /// Voice Masters, one folder each (`sound\voices\<id>`).
    pub fn voices_dir(&self) -> Result<PathBuf> {
        let dir = self.sound_root().join("voice-masters");
        fs::create_dir_all(&dir)?;
        Ok(dunce::canonicalize(dir)?)
    }

    pub fn new_voice_dir(&self) -> Result<PathBuf> {
        let path = self.voices_dir()?.join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&path)?;
        Ok(path)
    }

    /// Voice lines and Voice Master samples made in the sound library (`sound\lines`).
    pub fn voice_lines_dir(&self) -> Result<PathBuf> {
        let dir = self.sound_root().join("voice-lines");
        fs::create_dir_all(&dir)?;
        Ok(dunce::canonicalize(dir)?)
    }

    /// Copy `source` into `root` as `<prefix>-<uuid>.<ext>`, written whole before it appears.
    pub fn write_into(&self, root: &Path, source: &Path, prefix: &str) -> Result<PathBuf> {
        let extension = source
            .extension()
            .and_then(|value| value.to_str())
            .context("Missing output format")?;
        let id = uuid::Uuid::new_v4();
        let path = root.join(format!("{prefix}-{id}.{extension}"));
        let temporary = root.join(format!(".{id}.incomplete"));
        let mut input = File::open(source)?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        let copied = std::io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
        drop(output);
        let result = copied.and_then(|_| fs::rename(&temporary, &path));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result?;
        Ok(path)
    }

    pub fn work(&self, folder: &str) -> Result<PathBuf> {
        let parent = match folder {
            "cache" | "agent" => {
                selected_directory(&self.temp.join(folder).to_string_lossy(), "App Temp")?
            }
            _ => self.data_dir(folder)?,
        };
        if matches!(folder, "cache" | "agent") {
            ensure!(
                parent.starts_with(&self.temp),
                "Temporary directory escaped INGODVDO"
            );
        }
        let path = parent.join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&path)?;
        Ok(path)
    }

    pub fn data_dir(&self, folder: &str) -> Result<PathBuf> {
        let directory = dunce::canonicalize(self.root.join(folder))?;
        ensure!(
            directory.starts_with(&self.root) && directory.is_dir(),
            "Work directory escaped INGODVDO"
        );
        Ok(directory)
    }

    /// A file the app keeps: inside the data folder or one of the project, studio and sound folders.
    pub fn file(&self, path: impl AsRef<Path>) -> Result<PathBuf> {
        let joined = self.root.join(path);
        let canonical = dunce::canonicalize(&joined);
        if let Ok(found) = &canonical
            && let Some(root) = self.media_roots().into_iter().find(|root| found.starts_with(root))
        {
            return ingod_tela::contained_file(&root, &joined);
        }
        ingod_tela::contained_file(&self.root, joined)
    }

    pub fn series_media(&self, series: Id, path: &str) -> Result<PathBuf> {
        let path = self.file(path)?;
        ensure!(
            self.db(|store| store.track_media(series, &path.to_string_lossy()))?,
            "Import this file into the series library or choose a take from this series"
        );
        Ok(path)
    }

    pub fn check_render_media(&self, series: Id, spec: &RenderSpec) -> Result<()> {
        for file in spec.media_files() {
            self.series_media(series, file)?;
        }
        Ok(())
    }
}

/// The projects folder: the one chosen in Settings, or `projects` in the program folder.
pub(crate) fn projects_root(chosen: &str, workspace: &Path) -> Result<PathBuf> {
    let folder = if chosen.trim().is_empty() {
        workspace.join("projects")
    } else {
        ensure!(Path::new(chosen.trim()).is_absolute(), "Projects folder: choose an absolute folder");
        PathBuf::from(chosen.trim())
    };
    fs::create_dir_all(&folder)?;
    Ok(dunce::canonicalize(folder)?)
}

fn program_workspace(executable_dir: &Path) -> &Path {
    // An INGODVDO install can keep its binaries in an app subfolder.
    if executable_dir
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("app"))
        && let Some(parent) = executable_dir.parent()
        && parent
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(is_program_folder)
    {
        return parent;
    }
    executable_dir
}

/// `INGODVDO` or a named edition such as `INGODVDO-INGODSTUDIO`.
fn is_program_folder(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper == "INGODVDO" || upper.starts_with("INGODVDO-")
}

fn prepare_workspace(root: &Path, models_base: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    fs::create_dir_all(root)?;
    let root = dunce::canonicalize(root)?;
    let models_base = dunce::canonicalize(models_base)?;
    for (base, folder) in [
        (&root, "input"),
        (&root, "output"),
        (&root, "temp"),
        (&root, "temp/cache"),
        (&root, "temp/agent"),
        (&models_base, "models"),
    ] {
        let path = base.join(folder);
        fs::create_dir_all(&path)?;
        if !dunce::canonicalize(&path)?.starts_with(base) {
            return Err(std::io::Error::other(
                "Workspace directory points outside INGODVDO",
            ));
        }
    }
    let models = models_base.join("models");
    for kind in ingod_contracts::ModelKind::ALL {
        if kind != ingod_contracts::ModelKind::Other {
            fs::create_dir_all(models.join(kind.folder()))?;
        }
    }
    Ok((root, models))
}

pub fn selected_directory(path: &str, name: &str) -> Result<PathBuf> {
    ensure!(
        Path::new(path).is_absolute(),
        "{name}: choose an absolute folder"
    );
    let folder = dunce::canonicalize(path).with_context(|| format!("{name}: folder not found"))?;
    ensure!(folder.is_dir(), "{name}: choose a folder");
    Ok(folder)
}

pub fn hold_models(root: &Path, exclusive: bool) -> Result<File> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(".ingodvdo-models.lock"))?;
    let result = if exclusive {
        fs2::FileExt::try_lock_exclusive(&lock)
    } else {
        fs2::FileExt::try_lock_shared(&lock)
    };
    result.context("โฟลเดอร์โมเดลกำลังถูกใช้งาน รอให้เสร็จก่อน")?;
    Ok(lock)
}

pub fn media(settings: &Settings) -> Result<Media> {
    Media::new(
        ingod_tela::selected_file(&settings.ffmpeg_binary, "FFmpeg")?,
        ingod_tela::selected_file(&settings.ffprobe_binary, "FFprobe")?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_setup_tela_follows_the_shipped_one_but_a_chosen_tela_stays() -> Result<()> {
        let root = tempfile::tempdir()?;
        let desktop = Desktop::open(root.path().to_owned())?;
        let runtime = desktop.workspace.join("runtime");
        let exe = |release: &str| {
            let path = runtime.join(release).join("bin").join("tela.exe");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"x").unwrap();
            path.to_string_lossy().into_owned()
        };
        let old = exe("Tela-0.5.20");
        exe(&format!("Tela-{}", ingod_tela::VERSION));
        let shipped = desktop.recommended_tela().unwrap();
        let mut settings = desktop.settings()?;
        assert_eq!(settings.tela_binary, shipped);
        settings.tela_binary = old;
        desktop.db(|db| db.save_settings(&settings))?;
        assert_eq!(desktop.settings()?.tela_binary, shipped);
        // An older one the setup already moved away still follows.
        settings.tela_binary = runtime.join("Tela-0.5.19/bin/tela.exe").to_string_lossy().into_owned();
        desktop.db(|db| db.save_settings(&settings))?;
        assert_eq!(desktop.settings()?.tela_binary, shipped);
        let mine = root.path().join("my-tela").join("bin").join("tela.exe");
        fs::create_dir_all(mine.parent().unwrap())?;
        fs::write(&mine, b"x")?;
        settings.tela_binary = mine.to_string_lossy().into_owned();
        desktop.db(|db| db.save_settings(&settings))?;
        assert_eq!(desktop.settings()?.tela_binary, settings.tela_binary);
        Ok(())
    }

    #[test]
    fn workspace_uses_the_program_folder_above_a_nested_install() {
        assert_eq!(
            program_workspace(Path::new("Programs/INGODVDO/app")),
            Path::new("Programs/INGODVDO")
        );
        let flat = Path::new("Programs/INGODVDO");
        assert_eq!(program_workspace(flat), flat);
        assert_eq!(
            program_workspace(Path::new("Programs/INGODVDO-INGODSTUDIO/app")),
            Path::new("Programs/INGODVDO-INGODSTUDIO")
        );
        assert_eq!(
            program_workspace(Path::new("Programs/INGODVDOX/app")),
            Path::new("Programs/INGODVDOX/app")
        );
        let unrelated = Path::new("Programs/Portable/app");
        assert_eq!(program_workspace(unrelated), unrelated);
    }
}
