// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

impl Tela {
    pub fn create_refmod(
        &self,
        work: &Path,
        device: &Device,
        name: &str,
        files: &[String],
    ) -> Result<String> {
        ensure!(
            (1..=16).contains(&files.len()),
            "Choose 1–16 files for the RefMod"
        );
        ensure!(
            (1..=64).contains(&name.len())
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
            "Use 1–64 letters, numbers, hyphens or underscores for the RefMod name"
        );
        let name = format!("{name}.safetensors");
        self.verify_search_dirs()?;
        let work = self.workdir(work)?;
        let folder = self.models.join("refmods");
        fs::create_dir_all(&folder)?;
        ensure!(
            dunce::canonicalize(&folder)?.starts_with(&self.models),
            "RefMod folder escapes Tela models"
        );
        let target = folder.join(&name);
        ensure!(!target.exists(), "This RefMod name already exists");
        let output = work.join("refmod.safetensors");
        let mut command = self.command("refmod", device)?;
        for file in files {
            command.arg("--ref").arg(self.input(file)?);
        }
        command
            .args(["--device", "0", "--dtype", "f16", "-o"])
            .arg(&output);
        self.run_tool(&work, device, &mut command, Duration::from_secs(45 * 60))?;
        publish_model(&output, &target)?;
        Ok(name)
    }

    pub fn quantize(
        &self,
        work: &Path,
        device: &Device,
        model: &str,
        format: &str,
    ) -> Result<String> {
        ensure!(matches!(format, "int4" | "nvfp4"), "Choose INT4 or NVFP4");
        self.verify_search_dirs()?;
        let source = self.model_file("diffusion_models", model)?;
        let work = self.workdir(work)?;
        let stem = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .context("Choose a model")?;
        let name = format!("{stem}-{format}.safetensors");
        let folder = source.parent().context("No model folder")?;
        let target = folder.join(&name);
        ensure!(!target.exists(), "Converted model already exists");
        // The temporary file is on the model volume so publication needs no second copy.
        let token = work.file_name().context("No work ID")?.to_string_lossy();
        let output = folder.join(format!(".convert-{token}.safetensors"));
        ensure!(!output.exists(), "Conversion path already exists");
        let mut command = self.command("quantize", device)?;
        command
            .arg("--in")
            .arg(source)
            .args(["--format", format, "--device", "0", "-o"])
            .arg(&output);
        let result = self
            .run_tool(&work, device, &mut command, Duration::from_secs(90 * 60))
            .and_then(|()| {
                let converted = File::open(contained_file(&self.models, &output)?)?;
                ensure!(
                    converted.metadata()?.len() > 8,
                    "Tela wrote no converted model"
                );
                fs::hard_link(&output, &target)
                    .context("Cannot publish model; choose a writable NTFS model folder")
            });
        if output.is_file() {
            let _ = fs::remove_file(&output);
        }
        result?;
        Ok(target
            .strip_prefix(self.models.join("diffusion_models"))?
            .to_string_lossy()
            .replace('\\', "/"))
    }

    fn run_tool(
        &self,
        work: &Path,
        device: &Device,
        cmd: &mut Command,
        limit: Duration,
    ) -> Result<()> {
        let diagnostic = self.doctor(work, device)?;
        ensure!(
            diagnostic["gpu"]["ok"] == true,
            "Tela cannot use the selected GPU"
        );
        let stderr = work.join("tool.stderr.log");
        let mut guarded = launch::guard(&self.launcher, cmd);
        let cmd = &mut guarded;
        cmd.current_dir(work)
            .stdin(Stdio::null())
            .stdout(File::create(work.join("tool.log"))?)
            .stderr(File::create(&stderr)?);
        let result = ingod_process::run(cmd, limit, || Ok(false))?;
        ensure!(
            result.success(),
            "Tela utility failed ({result}): {}",
            log_tail(&stderr)
        );
        Ok(())
    }
}

fn publish_model(source: &Path, target: &Path) -> Result<()> {
    let mut input = File::open(source)?;
    ensure!(input.metadata()?.len() > 0, "Tela wrote an empty RefMod");
    let mut output = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(target)?;
    let result = std::io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
    drop(output);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result?;
    Ok(())
}
