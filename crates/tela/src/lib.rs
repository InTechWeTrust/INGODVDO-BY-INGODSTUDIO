// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::{Context, Result, ensure};
use ingod_contracts::{Audio, Device, Finish, Mode, ModelChoices, RenderSpec, Settings};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

pub const VERSION: &str = "0.5.26";

/// `version` is `min` or a later Tela release (dotted numbers, as the doctor reports them).
pub fn at_least(version: &str, min: &str) -> bool {
    let parts = |text: &str| -> Vec<u64> { text.split('.').map(|part| part.parse().unwrap_or(0)).collect() };
    parts(version) >= parts(min)
}

mod latent;
pub use latent::latent_target;
mod conditioning;
#[cfg(test)]
mod facefix_tests;
pub mod fetch;
mod launch;
mod planning;
mod preview;
mod progress;
pub use launch::{guard, launcher};
pub use planning::dry_run;
pub use preview::{PREVIEW_FILE, read_live_preview};
pub use progress::TransientRenderError;

#[cfg(test)]
mod engine_tests;
mod maintenance;
mod models;
mod native;
mod options;
mod upscale;
pub use upscale::{upscale_scale, validate_upscale_version};
mod release;
mod warm;
pub use release::{RELEASE_URL, official_binary, verified_release};
pub use warm::WarmPool;

/// Shared immutable inputs for planning a cold job and for a warm server submission.
#[derive(Clone, Copy)]
pub struct RenderTask<'a> {
    pub settings: &'a Settings,
    pub spec: &'a RenderSpec,
    pub work: &'a Path,
    pub device: &'a Device,
    pub source: Option<&'a str>,
    pub canvas_frames: Option<u32>,
}

pub struct Tela {
    binary: PathBuf,
    launcher: PathBuf,
    version: &'static str,
    models: PathBuf,
    cache: PathBuf,
    data: PathBuf,
    /// Other folders the app keeps project files in; their files may be Tela inputs too.
    inputs: Vec<PathBuf>,
    temp: PathBuf,
    /// FFmpeg and FFprobe as chosen in Settings, each with the variable Tela 0.5.21+ reads it from.
    codecs: Vec<(&'static str, PathBuf)>,
}

impl Tela {
    pub fn model_root(&self) -> &Path {
        &self.models
    }

    pub fn configured(settings: &Settings, data: &Path, temp: &Path) -> Result<Self> {
        let (binary, version) = verified_release(&settings.tela_binary)?;
        let launcher = launcher(&settings.lsplug_binary)?;
        let models = isolated_root(
            &settings
                .model_dir(ingod_contracts::ModelKind::Diffusion)
                .to_string_lossy(),
        )?;
        let data = dunce::canonicalize(data)?;
        let temp = dunce::canonicalize(temp)?;
        let cache = temp.join("tela");
        ingod_process::create_dir(&cache)?;
        let cache = dunce::canonicalize(cache)?;
        ensure!(
            cache.starts_with(&temp),
            "Tela cache points outside App Temp"
        );
        let mut codecs = Vec::new();
        for (file, name, variable) in [
            (&settings.ffmpeg_binary, "FFmpeg", "TELA_FFMPEG"),
            (&settings.ffprobe_binary, "FFprobe", "TELA_FFPROBE"),
        ] {
            if !file.trim().is_empty() {
                codecs.push((variable, selected_file(file, name)?));
            }
        }
        Ok(Self {
            binary,
            version,
            launcher,
            models,
            cache,
            data,
            inputs: Vec::new(),
            temp,
            codecs,
        })
    }

    /// Let Tela read inputs from these folders as well as the data folder.
    pub fn with_input_roots(mut self, roots: impl IntoIterator<Item = PathBuf>) -> Self {
        self.inputs = roots.into_iter().filter_map(|root| dunce::canonicalize(root).ok()).collect();
        self
    }

    fn command(&self, operation: &str, device: &Device) -> Result<Command> {
        let mut cmd = Command::new(&self.binary);
        cmd.env_clear();
        let system = std::env::var_os("SystemRoot").map(PathBuf::from);
        for key in [
            "SystemRoot",
            "WINDIR",
            "SystemDrive",
            "NUMBER_OF_PROCESSORS",
            "PROCESSOR_ARCHITECTURE",
            "ComSpec",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.arg(operation)
            .arg("--models")
            .arg(&self.models)
            .env("COMFYUI_MODELS", "off")
            .env("TELA_MODELS", &self.models)
            .env("TELA_CACHE", &self.cache)
            .env("TEMP", &self.cache)
            .env("TMP", &self.cache)
            .env("CUDA_DEVICE_ORDER", "PCI_BUS_ID")
            .env("CUDA_VISIBLE_DEVICES", &device.uuid)
            // The app downloads every model itself, pinned by SHA-256; Tela never fetches one.
            .env("TELA_OFFLINE", "1");
        let mut dirs: Vec<PathBuf> = Vec::new();
        for (variable, file) in &self.codecs {
            cmd.env(variable, file);
            if let Some(dir) = file.parent()
                && !dirs.iter().any(|known| known == dir)
            {
                dirs.push(dir.to_owned());
            }
        }
        let dirs = dirs
            .into_iter()
            .chain(self.binary.parent().map(PathBuf::from))
            .chain(system.map(|path| path.join("System32")));
        cmd.env("PATH", std::env::join_paths(dirs)?);
        Ok(cmd)
    }

    pub fn doctor(&self, work: &Path, device: &Device) -> Result<serde_json::Value> {
        self.diagnose(work, device, || Ok(false))
    }

    fn diagnose(
        &self,
        work: &Path,
        device: &Device,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<serde_json::Value> {
        let work = self.workdir(work)?;
        let (out, log) = (work.join("diagnostic.json"), work.join("doctor.log"));
        let mut cmd = launch::guard(&self.launcher, &self.command("doctor", device)?);
        cmd.args(["--json", "--device", "0"])
            .current_dir(&work)
            .stdin(Stdio::null())
            .stdout(File::create(&out)?)
            .stderr(File::create(&log)?);
        // Behind a GPU coordinator the check first waits its turn, however long another program renders;
        // the person can still cancel it.
        let limit = if self.launcher.as_os_str().is_empty() { 60 } else { 4 * 60 * 60 };
        let status = ingod_process::run(&mut cmd, Duration::from_secs(limit), cancelled)
            .context("Checking the graphics card")?;
        if !status.success() && preview::queue_refused(&log) {
            return Err(TransientRenderError(preview::QUEUE_REFUSED).into());
        }
        let mut info: serde_json::Value =
            serde_json::from_str(&ingod_process::read_text(&out, 512 * 1024)?)
                .context("Tela doctor did not return JSON")?;
        ensure!(
            info["version"] == self.version,
            "Expected Tela {}; found {}",
            self.version,
            info["version"]
        );
        info["process_exit_code"] = serde_json::json!(status.code());
        info["requested_gpu_uuid"] = serde_json::json!(device.uuid);
        Ok(info)
    }

    pub fn render(
        &self,
        task: RenderTask<'_>,
        warm_pool: &WarmPool,
        stage: impl FnOnce(),
        mut cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<PathBuf> {
        let RenderTask {
            spec,
            work,
            device,
            source,
            ..
        } = task;
        let mut stage = Some(stage);
        validate_with_continuity(spec, source.is_some())?;
        validate_version(spec, self.version)?;
        let work = self.workdir(work)?;
        ensure!(!cancelled()?, "Cancelled before Tela preflight");
        if !spec.options.warm {
            warm_pool.stop(&device.uuid)?;
        }
        self.verify_search_dirs()?;
        let output = work.join(if spec.still_output() {
            "take.png"
        } else {
            "take.mp4"
        });
        let task = RenderTask {
            work: &work,
            ..task
        };
        let cmd = self.prepare_command(task, &output)?;
        if !spec.options.warm {
            self.preflight(&work, device, spec, &mut cancelled)?;
        }
        let receipt = serde_json::json!({
            "engine_version": self.version, "launcher": self.launcher, "gpu_uuid": device.uuid, "source_frame": source,
            "binary": self.binary,
            "transport": if spec.options.warm { "serve" } else { "cli" },
            "arguments": cmd.get_args().map(|argument| argument.to_string_lossy()).collect::<Vec<_>>(),
        });
        fs::write(
            work.join("tela-request.json"),
            serde_json::to_vec_pretty(&receipt)?,
        )?;
        if let Some(stage) = stage.take() {
            stage();
        }
        if spec.options.warm {
            warm_pool.render(self, &cmd, task, &output, cancelled)?;
        } else {
            preview::run(
                launch::guard(&self.launcher, &cmd),
                &work,
                &output,
                spec.options.live_preview,
                cancelled,
            )?;
        }
        if !output.try_exists()? || output.metadata()?.len() == 0 {
            return Err(TransientRenderError("Tela completed without a nonempty output").into());
        }
        let output = contained_file(&work, &output)
            .context("Tela did not write an output inside this attempt")?;
        ensure!(output.metadata()?.len() > 0, "Tela wrote an empty file");
        Ok(output)
    }

    fn preflight(
        &self,
        work: &Path,
        device: &Device,
        spec: &RenderSpec,
        cancelled: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        let diagnostic = self.diagnose(work, device, cancelled)?;
        ensure!(
            diagnostic["gpu"]["ok"] == true,
            "Tela cannot use the selected CUDA device"
        );
        ensure!(
            diagnostic["cache"]["writable"] == true,
            "Tela cache is not writable"
        );
        ensure!(
            diagnostic["media"]["ffmpeg"] == true && diagnostic["media"]["ffprobe"] == true,
            "Tela cannot find FFmpeg and FFprobe; select the official executable filenames"
        );
        let missing = diagnostic["models"]["missing_components"].as_array();
        let handled_by_explicit_args = missing.is_some_and(|items| {
            !items.is_empty()
                && items.iter().all(|item| match item.as_str() {
                    Some("vae") => spec.options.dwd_adapter.is_some() || spec.mode.is_upscale(),
                    Some("text_encoders" | "diffusion_models" | "checkpoints") => {
                        spec.mode.is_upscale()
                    }
                    _ => false,
                })
        });
        ensure!(
            diagnostic["process_exit_code"] == 0
                || (diagnostic["process_exit_code"] == 1 && handled_by_explicit_args),
            "Tela preflight failed: missing model components {}",
            diagnostic["models"]["missing_components"]
        );
        Ok(())
    }

    fn prepare_command(&self, task: RenderTask<'_>, output: &Path) -> Result<Command> {
        let RenderTask { spec, device, .. } = task;
        let mut cmd = self.command("render", device)?;
        // TAEH3 (from the Models checklist) gives Tela 0.5.23 a sharp, moving live preview; it
        // takes the file as the preview mode. Without it Tela shows its coarse preview.
        let tae = self.models.join("vae_approx").join("taeh3.safetensors");
        let preview = if !spec.options.live_preview {
            "off".into()
        } else if at_least(self.version, "0.5.23") && tae.is_file() {
            tae.into_os_string()
        } else {
            "on".into()
        };
        cmd.args(["--device", "0"]).arg("--preview").arg(preview);
        // Over a pipe Tela draws a 40-column preview; the app's panel can show four times that.
        if spec.options.live_preview && at_least(self.version, "0.5.23") {
            cmd.args(["--preview-scale", "4"]);
        }
        cmd
        .arg("--spill-dir")
        .arg(&self.cache)
        .arg("-o")
        .arg(output);
        // Tela 0.5.21+ embeds the whole request (prompt, local paths) in every output by default;
        // the app writes its own record instead.
        if at_least(self.version, "0.5.21") {
            cmd.args(["--metadata", "none"]);
        }
        if let Some(vram) = spec.vram_gib {
            cmd.arg("--vram-budget").arg(format!("{vram}gb"));
        }
        if let Some(ram) = spec.ram_gib {
            cmd.arg("--ram-budget").arg(format!("{ram}gb"));
        }
        if spec.mode.is_upscale() {
            cmd.arg("-i")
                .arg(self.input(spec.input.as_deref().context("Select a source clip")?)?);
            options::encode_args(spec, &mut cmd);
        } else {
            self.generation_args(task, &mut cmd)?;
        }
        if let Some(argument) = self.upscale_argument(spec)? {
            cmd.arg("--upscaler").arg(argument);
        }
        Ok(cmd)
    }

    fn generation_args(&self, task: RenderTask<'_>, cmd: &mut Command) -> Result<()> {
        let RenderTask {
            settings,
            spec,
            device,
            work,
            source,
            canvas_frames,
        } = task;
        let model = self.generation_assets(settings, spec, Some(device))?;
        if spec.mode == Mode::Remake {
            cmd.args(["--preset", "viggle-remake"]);
        }
        cmd.arg("--checkpoint").arg(&model);
        let (encoder, quant) = self.text_encoder(settings, spec, &model, Some(device))?;
        cmd.arg("--text-encoder")
            .arg(encoder)
            .arg("--quant")
            .arg(quant);
        if spec.still_output() {
            cmd.arg("--image-vae").arg(self.image_vae(settings, spec)?);
        }

        let (width, height) = native_size(spec);
        cmd.arg("--size")
            .arg(format!("{width}x{height}"))
            .arg("--seed")
            .arg(spec.seed.to_string());
        if spec.options.storyboard.is_empty() {
            let prompt = work.join("prompt.txt");
            fs::write(&prompt, spec.prompt.trim())?;
            cmd.arg("--prompt")
                .arg(at_file(&prompt))
                .arg("--frames")
                .arg(canvas_frames.unwrap_or_else(|| frames(spec)).to_string());
        } else {
            let shotlist = work.join("storyboard.json");
            let shots: Vec<_> = spec.options.storyboard.iter().map(|shot| {
                serde_json::json!({"prompt":shot.prompt, "frames":snap_frames(shot.seconds, spec.fps)})
            }).collect();
            fs::write(&shotlist, serde_json::to_vec(&shots)?)?;
            cmd.arg("--shots").arg(at_file(&shotlist));
        }
        if let Some(steps) = spec.steps {
            cmd.arg("--steps").arg(steps.to_string());
        }
        if !spec.negative.trim().is_empty() {
            let negative = work.join("negative.txt");
            fs::write(&negative, spec.negative.trim())?;
            cmd.arg("--prompt-neg").arg(at_file(&negative));
        }
        let mut refs: Vec<_> = spec.references.iter().enumerate().collect();
        if spec.mode == Mode::Remake {
            refs.sort_by_key(|(_, file)| !is_clip(file));
        }
        for (index, reference) in refs {
            let mut arg = self.input(reference)?.into_os_string();
            arg.push(spec.options.guidance.reference_suffix(index));
            if let Some(windows) = spec
                .options
                .ref_windows
                .get(index)
                .and_then(Option::as_deref)
            {
                arg.push(format!(":w{windows}"));
            }
            cmd.arg("--ref").arg(arg);
        }
        for lora in &spec.loras {
            cmd.arg("--lora").arg(self.model_file("loras", lora)?);
        }
        if spec.loras.is_empty() && spec.options.loras.is_empty() {
            match self.default_lora(spec, &model) {
                Some(file) => cmd.arg("--lora").arg(file),
                None => cmd.args(["--lora", "none"]),
            };
        }
        if let Some(first) = source.or(spec.first_frame.as_deref()) {
            cmd.arg("--first-frame").arg(self.input(first)?);
        }
        if let Some(last) = &spec.last_frame {
            cmd.arg("--last-frame").arg(self.input(last)?);
        }
        if let Some(input) = &spec.input {
            cmd.arg("--canvas").arg(self.input(input)?);
        }
        if let Some(mask) = &spec.mask {
            let mut mask_path = self.input(mask)?.into_os_string();
            let mask_options = &spec.options.mask;
            if mask_options.invert {
                mask_path.push(":invert");
            }
            if mask_options.grow != 0 {
                mask_path.push(format!(":grow={}", mask_options.grow));
            }
            if mask_options.feather != 0 {
                mask_path.push(format!(":feather={}", mask_options.feather));
            }
            cmd.arg("--mask").arg(mask_path);
        }
        let mut audio = match spec.audio {
            Audio::Silent => OsString::from("none"),
            Audio::Generate => OsString::from("generate"),
            Audio::Guide => OsString::from("forced"),
            // The app turns Cast into a voice track before rendering; on its own Tela makes the sound.
            Audio::Cast => OsString::from("generate"),
            Audio::External => self
                .input(spec.audio_file.as_deref().context("Select an audio file")?)?
                .into_os_string(),
        };
        audio.push(spec.options.guidance.audio_suffix());
        cmd.arg("--audio").arg(audio);
        self.advanced_args(spec, cmd, canvas_frames)?;
        Ok(())
    }

    pub fn model_errors(&self, settings: &Settings, devices: &[Device]) -> Vec<(Mode, String)> {
        let device = devices
            .iter()
            .find(|device| device.enabled && device.supports_nvfp4());
        [
            Mode::TextVideo,
            Mode::ImageVideo,
            Mode::FirstLast,
            Mode::Reference,
            Mode::TalkingImage,
            Mode::CharacterSwap,
            Mode::LongVideo,
            Mode::Still,
            Mode::EditStill,
            Mode::RelayVsr,
            Mode::Inpaint,
            Mode::Remake,
        ]
        .into_iter()
        .filter_map(|mode| {
            let check = self.check_assets(
                settings,
                &RenderSpec {
                    mode,
                    audio: if mode == Mode::TalkingImage {
                        Audio::External
                    } else {
                        Audio::Silent
                    },
                    ..RenderSpec::default()
                },
                device,
            );
            check.err().map(|error| (mode, format!("{error:#}")))
        })
        .collect()
    }

    pub fn check_assets(
        &self,
        settings: &Settings,
        spec: &RenderSpec,
        device: Option<&Device>,
    ) -> Result<()> {
        validate_version(spec, self.version)?;
        self.upscale_argument(spec)?;
        if !spec.mode.is_upscale() {
            self.generation_assets(settings, spec, device)?;
            for lora in &spec.loras {
                self.model_file("loras", lora)?;
            }
            self.check_option_assets(spec)?;
        }
        Ok(())
    }

    fn generation_assets(
        &self,
        settings: &Settings,
        spec: &RenderSpec,
        device: Option<&Device>,
    ) -> Result<PathBuf> {
        let model = self.resolve_model(settings, spec, device)?;
        self.text_encoder(settings, spec, &model, device)?;
        if spec.still_output() {
            self.image_vae(settings, spec)?;
        } else {
            if spec.options.dwd_adapter.is_none()
                || spec.first_frame.is_some()
                || spec.last_frame.is_some()
            {
                self.models_present("vae", &["minimax_h3_video_vae_int8_convrot.safetensors"])?;
            }
            if spec.audio != Audio::Silent {
                self.models_present("vae", &["minimax_h3_audio_vae_fp32.safetensors"])?;
            }
        }
        Ok(model)
    }

    /// The model files one render loads (checkpoint, text encoder, LoRAs, VAEs), for the memory budget.
    pub fn weight_files(
        &self,
        settings: &Settings,
        spec: &RenderSpec,
        device: Option<&Device>,
    ) -> Result<Vec<PathBuf>> {
        let model = self.generation_assets(settings, spec, device)?;
        let (encoder, _) = self.text_encoder(settings, spec, &model, device)?;
        let mut files = vec![model.clone(), encoder];
        for lora in &spec.loras {
            files.push(self.model_file("loras", lora)?);
        }
        for lora in &spec.options.loras {
            files.push(self.model_file("loras", &lora.file)?);
        }
        if spec.loras.is_empty() && spec.options.loras.is_empty() {
            files.extend(self.default_lora(spec, &model));
        }
        let vae = self.models.join("vae");
        if spec.still_output() {
            files.push(self.image_vae(settings, spec)?);
        } else {
            files.push(vae.join("minimax_h3_video_vae_int8_convrot.safetensors"));
            if spec.audio != Audio::Silent {
                files.push(vae.join("minimax_h3_audio_vae_fp32.safetensors"));
            }
        }
        files.retain(|file| file.is_file());
        Ok(files)
    }

    fn image_vae(&self, settings: &Settings, spec: &RenderSpec) -> Result<PathBuf> {
        let explicit = spec
            .options
            .image_vae
            .as_deref()
            .unwrap_or(&settings.image_vae);
        if explicit.trim().is_empty() {
            self.models_present(
                "vae",
                &[
                    "ostris_h3_image_vae_fp16.safetensors",
                    "minimax_h3_image_vae_fp16.safetensors",
                ],
            )
        } else {
            self.model_file("vae", explicit)
        }
    }

    pub fn record_models(
        &self,
        settings: &Settings,
        spec: &mut RenderSpec,
        device: &Device,
    ) -> Result<()> {
        if !spec.mode.is_upscale() {
            let filename = |group: &str, path: &Path| {
                path.strip_prefix(self.models.join(group))
                    .ok()
                    .map(|name| name.to_string_lossy().replace('\\', "/"))
            };
            let model = self.generation_assets(settings, spec, Some(device))?;
            let encoder = self.text_encoder(settings, spec, &model, Some(device))?.0;
            if spec.loras.is_empty() && spec.options.loras.is_empty() {
                if let Some(file) = self
                    .default_lora(spec, &model)
                    .and_then(|path| filename("loras", &path))
                {
                    spec.options.loras.push(ingod_contracts::Lora {
                        file,
                        strength: 1.0,
                        merge: None,
                    });
                } else {
                    spec.options.no_lora = true;
                }
            }
            spec.options.model = filename("diffusion_models", &model);
            spec.options.text_encoder = filename("text_encoders", &encoder);
            if spec.still_output() {
                spec.options.image_vae = filename("vae", &self.image_vae(settings, spec)?);
            }
        }
        Ok(())
    }

    fn verify_search_dirs(&self) -> Result<()> {
        for &kind in models::MODEL_FOLDERS {
            let dir = self.models.join(kind);
            if !dir.exists() {
                continue;
            }
            ensure!(
                dunce::canonicalize(&dir)?.starts_with(&self.models),
                "Tela model directory escapes the selected root: {kind}"
            );
            for entry in dir.read_dir()? {
                let path = entry?.path();
                ensure!(
                    dunce::canonicalize(&path)?.starts_with(&self.models),
                    "Tela model component escapes the selected root: {}",
                    path.display()
                );
            }
        }
        Ok(())
    }

    fn models_present(&self, kind: &str, names: &[&str]) -> Result<PathBuf> {
        names
            .iter()
            .find_map(|name| self.model_file(kind, name).ok())
            .with_context(|| format!("Tela needs {kind}/{}", names.join(" or ")))
    }

    fn workdir(&self, work: &Path) -> Result<PathBuf> {
        let work = dunce::canonicalize(work)?;
        ensure!(
            work.starts_with(&self.data) || work.starts_with(&self.temp),
            "Work folder must be inside the project data folder or App Temp"
        );
        Ok(work)
    }

    fn input(&self, file: &str) -> Result<PathBuf> {
        let joined = self.data.join(file);
        let path = match self.inputs.iter().find(|root| {
            dunce::canonicalize(&joined).is_ok_and(|path| path.starts_with(root))
        }) {
            Some(root) => contained_file(root, &joined)?,
            None => contained_file(&self.data, &joined)?,
        };
        ensure!(path != self.binary, "Invalid renderer input");
        ascii_input(&path, &self.cache.join("inputs"))
    }

    fn model_file(&self, kind: &str, name: &str) -> Result<PathBuf> {
        let path = regular_model(&self.models, kind, name)?;
        contained_file(&self.models, path)
    }
}

pub fn isolated_root(value: &str) -> Result<PathBuf> {
    ensure!(
        Path::new(value).is_absolute(),
        "Choose an absolute Tela model folder"
    );
    let models = dunce::canonicalize(value).context("Tela model folder not found")?;
    ensure!(models.is_dir(), "Tela model root must be a directory");
    ensure!(
        !models.components().any(|part| part
            .as_os_str()
            .to_string_lossy()
            .to_ascii_lowercase()
            .contains("comfyui")),
        "Choose a separate Tela model folder"
    );
    Ok(models)
}

pub use models::{
    CatalogueFile, MODEL_FOLDERS, catalogue, inventory, model_choices, regular_model, retired_model,
};

mod validation;
use validation::validate_version;
pub use validation::{finish_mode, frames, native_size, validate, validate_with_continuity};
use validation::{is_clip, is_image, snap_frames};

pub fn selected_file(value: &str, what: &str) -> Result<PathBuf> {
    ensure!(
        Path::new(value).is_absolute(),
        "Choose an absolute path for {what}"
    );
    let path = dunce::canonicalize(value).with_context(|| format!("{what} not found"))?;
    ensure!(path.is_file(), "{what} must be a file");
    Ok(path)
}

/// Tela is a native program that may not open a path with letters outside English (a project folder
/// named in Thai). Such a file is hard-linked (or copied) under an English name into `staging` first.
pub fn ascii_input(path: &Path, staging: &Path) -> Result<PathBuf> {
    if path.to_string_lossy().is_ascii() {
        return Ok(path.to_owned());
    }
    use std::hash::{Hash, Hasher};
    let meta = std::fs::metadata(path)?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    meta.modified().ok().hash(&mut hasher);
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.is_ascii())
        .unwrap_or("bin");
    std::fs::create_dir_all(staging)?;
    let staged = staging.join(format!("{:016x}.{extension}", hasher.finish()));
    if !staged.to_string_lossy().is_ascii() {
        anyhow::bail!("The App Temp folder must have an English name for Tela: {}", staging.display());
    }
    if !std::fs::metadata(&staged).is_ok_and(|m| m.len() == meta.len()) {
        let _ = std::fs::remove_file(&staged);
        if std::fs::hard_link(path, &staged).is_err() {
            std::fs::copy(path, &staged)
                .with_context(|| format!("Could not prepare {} for Tela", path.display()))?;
        }
    }
    Ok(staged)
}

pub fn contained_file(root: &Path, input: impl AsRef<Path>) -> Result<PathBuf> {
    let path = dunce::canonicalize(input.as_ref())
        .with_context(|| format!("File not found: {}", input.as_ref().display()))?;
    ensure!(
        path.starts_with(root) && path.is_file(),
        "File must be inside {}",
        root.display()
    );
    Ok(path)
}

fn at_file(path: &Path) -> OsString {
    let mut arg = OsString::from("@");
    arg.push(path);
    arg
}

fn log_tail(path: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut log) = File::open(path) else {
        return "no engine log".into();
    };
    let start = log
        .metadata()
        .map_or(0, |meta| meta.len().saturating_sub(1024));
    let mut bytes = Vec::new();
    let _ = log
        .seek(SeekFrom::Start(start))
        .and_then(|_| log.take(1024).read_to_end(&mut bytes));
    String::from_utf8_lossy(&bytes).trim().to_string()
}

pub fn devices() -> Vec<Device> {
    #[cfg(windows)]
    let binary = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .map(|root| root.join("System32").join("nvidia-smi.exe"))
        .filter(|file| file.is_file())
        .or_else(|| {
            std::env::var_os("ProgramFiles")
                .map(PathBuf::from)
                .map(|root| {
                    root.join("NVIDIA Corporation")
                        .join("NVSMI")
                        .join("nvidia-smi.exe")
                })
                .filter(|file| file.is_file())
        });
    #[cfg(windows)]
    let Some(binary) = binary else {
        return Vec::new();
    };
    #[cfg(not(windows))]
    let binary = "nvidia-smi";
    let mut command = Command::new(binary);
    command.args([
        "--query-gpu=index,uuid,name,memory.total,memory.used,temperature.gpu,utilization.gpu,compute_cap",
        "--format=csv,noheader,nounits",
    ]);
    let Ok(out) = ingod_process::capture(&mut command, Duration::from_secs(2), 64 * 1024) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|line| {
            let mut values = line.split(',').map(str::trim);
            let id = values.next()?.parse::<u32>().ok()?.to_string();
            let uuid = values.next()?;
            if !valid_gpu_uuid(uuid) {
                return None;
            }
            Some(Device {
                id,
                uuid: uuid.to_string(),
                name: values.next()?.to_string(),
                total_mib: values.next()?.parse().ok()?,
                used_mib: values.next()?.parse().ok()?,
                temperature_c: values.next().and_then(|value| value.parse().ok()),
                gpu_percent: values.next().and_then(|value| value.parse().ok()),
                compute_capability: values.next().and_then(|value| value.parse().ok()),
                enabled: false,
            })
        })
        .collect()
}

pub fn valid_gpu_uuid(uuid: &str) -> bool {
    uuid.strip_prefix("GPU-").is_some_and(|value| {
        let mut parts = value.split('-');
        [8, 4, 4, 4, 12].into_iter().all(|length| {
            parts.next().is_some_and(|part| {
                part.len() == length && part.bytes().all(|b| b.is_ascii_hexdigit())
            })
        }) && parts.next().is_none()
    })
}

/// `INGODVDO_TEST_PC=6,16` runs the app on a big PC as if it had a 6 GB card and 16 GB of RAM (GiB):
/// the sizes it plans with shrink, the card's name says so, and Tela gets both as budgets.
pub fn test_pc() -> Option<(u16, u16)> {
    parse_test_pc(&std::env::var("INGODVDO_TEST_PC").ok()?)
}

fn parse_test_pc(text: &str) -> Option<(u16, u16)> {
    let (vram, ram) = text.split_once(',')?;
    let (vram, ram) = (vram.trim().parse().ok()?, ram.trim().parse().ok()?);
    ((4..=32).contains(&vram) && (8..=128).contains(&ram)).then_some((vram, ram))
}

pub fn configured_devices(settings: &Settings) -> Vec<Device> {
    let mut devices = devices();
    if let Some((vram, _)) = test_pc() {
        for device in &mut devices {
            device.total_mib = device.total_mib.min(u64::from(vram) * 1024);
            device.used_mib = device.used_mib.min(device.total_mib);
            device.name = format!("{} (tested as {vram} GB)", device.name);
        }
    }
    for (ordinal, device) in devices.iter_mut().enumerate() {
        device.enabled = if settings.gpu_ids.is_empty() {
            ordinal == 0
        } else {
            settings
                .gpu_ids
                .iter()
                .any(|id| id.eq_ignore_ascii_case(&device.uuid))
        };
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_pc_is_two_sane_sizes() {
        assert_eq!(parse_test_pc("6,16"), Some((6, 16)));
        for bad in ["", "6", "2,16", "6,4", "6,16,1", "x,y"] {
            assert_eq!(parse_test_pc(bad), None, "{bad}");
        }
    }

    #[test]
    fn video_frames_and_gpu_budgets() {
        let mut spec = RenderSpec {
            prompt: "แสงเช้าเหนือภูเขา".into(),
            ..RenderSpec::default()
        };
        assert_eq!(frames(&spec), 73);
        assert_eq!(native_size(&spec), (1280, 736));
        for budget in [8, 12, 16, 24, 32] {
            spec.vram_gib = Some(budget);
            validate(&spec).unwrap();
        }
        spec.mode = Mode::FirstLast;
        assert!(validate(&spec).is_err());
        spec.first_frame = Some("start.png".into());
        spec.last_frame = Some("end.png".into());
        validate(&spec).unwrap();
    }
}
