// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The installer's runtime step, again from Settings. Models are not part of the install: the
//! person downloads each from its own page and drops it in the Models folder (`model_intake`).

use crate::commands::{Reply, blocking};

/// The installer's download step again (Tela, Basalt, Bandit v2), for a step that failed during
/// installation.
#[tauri::command]
pub async fn setup_runtimes() -> Reply<()> {
    blocking(crate::runtime_setup::run).await
}
