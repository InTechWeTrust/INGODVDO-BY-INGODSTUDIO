// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use ingod_contracts::StandbyModel;
use std::sync::TryLockError;

impl ServerKey {
    // The server is started with resolved file paths, independent of the current UI draft.
    fn model(&self, gpu: &str, busy: bool) -> Result<StandbyModel> {
        let filename = |flag: &str| {
            self.startup
                .as_chunks::<2>()
                .0
                .iter()
                .find(|[key, _]| key == flag)
                .and_then(|[_, value]| Path::new(value).file_name())
                .map(|name| name.to_string_lossy().into_owned())
        };
        Ok(StandbyModel {
            gpu: gpu.to_owned(),
            checkpoint: filename("--checkpoint").context("Missing standby checkpoint")?,
            encoder: filename("--text-encoder"),
            busy,
        })
    }
}

#[derive(Default)]
pub(super) struct Activity(Mutex<BTreeMap<String, StandbyModel>>);

impl Activity {
    pub(super) fn begin(&self, gpu: &str, key: &ServerKey) -> Result<Active<'_>> {
        let entry = key.model(gpu, true)?;
        self.0
            .lock()
            .map_err(|_| anyhow::anyhow!("Standby state unavailable"))?
            .insert(gpu.to_owned(), entry);
        Ok(Active {
            activity: self,
            gpu: gpu.to_owned(),
        })
    }
}

pub(super) struct Active<'a> {
    activity: &'a Activity,
    gpu: String,
}
impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.activity
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.gpu);
    }
}

impl WarmPool {
    pub fn snapshot(&self) -> Result<Vec<StandbyModel>> {
        let servers = self
            .servers
            .lock()
            .map_err(|_| anyhow::anyhow!("Model Standby state unavailable"))?
            .clone();
        let mut models = Vec::new();
        for (gpu, slot) in servers {
            // A status poll must never wait for an in-flight video.
            match slot.try_lock() {
                Ok(current) => {
                    if let Some(s) = current.as_ref().filter(|s| !s.exited()) {
                        models.push(s.key.model(&gpu, false)?);
                    }
                }
                Err(TryLockError::WouldBlock) => {
                    let active = self
                        .active
                        .0
                        .lock()
                        .map_err(|_| anyhow::anyhow!("Standby state unavailable"))?;
                    if let Some(m) = active.get(&gpu) {
                        models.push(m.clone());
                    }
                }
                Err(TryLockError::Poisoned(_)) => anyhow::bail!("Model Standby state unavailable"),
            }
        }
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> ServerKey {
        ServerKey {
            binary: "tela.exe".into(),
            launcher: "lsplug.exe".into(),
            models: "models".into(),
            codecs: vec![],
            startup: [
                "--checkpoint",
                "models/ภาพ A.safetensors",
                "--text-encoder",
                "models/encoder 2.safetensors",
                "--vram-budget",
                "6gb",
            ]
            .map(OsString::from)
            .to_vec(),
        }
    }
    #[test]
    fn actual_checkpoint_is_shown_during_work_then_removed_after_failure() -> Result<()> {
        let pool = WarmPool::default();
        let slot = pool.slot("GPU-a", true)?.unwrap();
        assert!(pool.snapshot()?.is_empty());
        let locked = slot.lock().unwrap();
        let active = pool.active.begin("GPU-a", &key())?;
        let observed = pool.snapshot()?;
        assert_eq!(observed.len(), 1);
        assert!(observed[0].busy);
        assert_eq!(observed[0].checkpoint, "ภาพ A.safetensors");
        assert_eq!(
            observed[0].encoder.as_deref(),
            Some("encoder 2.safetensors")
        );
        assert!(pool.free().is_err());
        drop(active);
        drop(locked);
        assert!(pool.snapshot()?.is_empty());
        Ok(())
    }

    #[test]
    fn live_and_exited_servers_are_distinguished_without_launching_tela() -> Result<()> {
        let pool = WarmPool::default();
        let slot = pool.slot("GPU-b", true)?.unwrap();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let process = thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(1))
            }
        });
        *slot.lock().unwrap() = Some(Server {
            key: key(),
            address: String::new(),
            token: String::new(),
            client: Client::new(),
            stopped,
            process: Some(process),
        });
        assert_eq!(pool.snapshot()?, [key().model("GPU-b", false)?]);
        {
            let mut guard = slot.lock().unwrap();
            let server = guard.as_mut().unwrap();
            server.stopped.store(true, Ordering::Release);
            server.process.take().unwrap().join().unwrap();
        }
        assert!(pool.snapshot()?.is_empty());
        assert_eq!(pool.free()?, 0);
        let mut incomplete = key();
        incomplete.startup.clear();
        assert!(incomplete.model("GPU", false).is_err());
        Ok(())
    }
}
