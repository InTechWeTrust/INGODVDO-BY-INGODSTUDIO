// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::desktop::Desktop;
use std::{sync::atomic::Ordering, time::Duration};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::UpdaterExt;

#[derive(serde::Serialize)]
pub struct UpdateInfo {
    current: String,
    version: Option<String>,
    notes: Option<String>,
}

#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Result<UpdateInfo, String> {
    let update = app
        .updater_builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|err| err.to_string())?
        .check()
        .await
        .map_err(|err| err.to_string())?;
    Ok(UpdateInfo {
        current: app.package_info().version.to_string(),
        version: update.as_ref().map(|update| update.version.clone()),
        notes: update.and_then(|update| update.body),
    })
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    version: String,
) -> Result<(), String> {
    let _idle = desktop.idle().map_err(|err| err.to_string())?;
    if desktop.waiting_for_worker.load(Ordering::Relaxed)
        || desktop
            .db(|store| store.has_active_jobs())
            .map_err(|err| err.to_string())?
    {
        return Err("รองานในคิวที่กำลังทำให้เสร็จก่อนอัปเดต".into());
    }
    let update = app
        .updater_builder()
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|err| err.to_string())?
        .check()
        .await
        .map_err(|err| err.to_string())?
        .filter(|update| update.version == version)
        .ok_or("รุ่นบน GitHub เปลี่ยนแล้ว กดตรวจอัปเดตอีกครั้ง")?;
    let mut received = 0usize;
    let mut last = std::time::Instant::now();
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk;
                if last.elapsed() > Duration::from_millis(250) {
                    let _ = app.emit(
                        "app-update-progress",
                        serde_json::json!({"received":received,"total":total}),
                    );
                    last = std::time::Instant::now();
                }
            },
            || {},
        )
        .await
        .map_err(|err| err.to_string())?;
    // The updater verifies the release signature before returning the downloaded bytes.
    desktop.warm.free().map_err(|err| err.to_string())?;
    update.install(bytes).map_err(|err| err.to_string())
}
