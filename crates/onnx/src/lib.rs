// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! ONNX Runtime (Microsoft, MIT) through the ort crate, linked into the app: no Python, no DLL.
//! Every model the app runs on the CPU opens here: speech to text, the sound split, the face
//! detector of FaceFix and MoveNet for pose maps.

pub use ort;
use anyhow::Result;
use ort::{
    environment::Environment,
    session::{Session, builder::GraphOptimizationLevel},
};
use std::{path::Path, sync::OnceLock};

fn environment() -> Result<&'static Environment> {
    static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment);
    }
    let built = ort::init().with_name("ingodvdo").with_telemetry(false).build()?;
    Ok(ENVIRONMENT.get_or_init(|| built))
}

/// A CPU session on `file` with `threads` threads that sleep when idle.
pub fn session(file: &Path, threads: usize) -> Result<Session> {
    let build = || -> ort::Result<Session> {
        Session::builder(environment().map_err(|error| ort::Error::new(error.to_string()))?)?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_intra_threads(threads.max(1))?
            .with_inter_threads(1)?
            .with_config_entry("session.intra_op.allow_spinning", "0")?
            .commit_from_file(file)
    };
    Ok(build()?)
}

/// Threads for one model: the machine's cores, at most `most`.
pub fn threads(most: usize) -> usize {
    std::thread::available_parallelism().map_or(4, |count| count.get()).clamp(1, most.max(1))
}
