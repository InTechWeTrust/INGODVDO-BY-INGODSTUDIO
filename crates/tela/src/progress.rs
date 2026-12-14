// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use anyhow::Result;
use std::{
    fmt,
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct TransientRenderError(pub &'static str);
impl fmt::Display for TransientRenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for TransientRenderError {}

pub(crate) struct Watch {
    last: u64,
    changed: Instant,
    poll_after: Instant,
}

impl Watch {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            last: 0,
            changed: now,
            poll_after: now,
        }
    }

    pub fn check(&mut self, value: u64, now: Instant) -> Result<()> {
        if self.last != value {
            self.last = value;
            self.changed = now;
        } else if now.duration_since(self.changed) >= Duration::from_secs(900) {
            return Err(TransientRenderError("No Tela progress for 15 minutes").into());
        }
        Ok(())
    }

    pub fn poll(&mut self, paths: &[PathBuf]) -> Result<()> {
        let now = Instant::now();
        if now < self.poll_after {
            return Ok(());
        }
        self.poll_after = now + Duration::from_secs(3);
        let mut size = 0;
        for path in paths {
            if path.try_exists()? {
                size += path.metadata()?.len();
            }
        }
        self.check(size, now)
    }
}
