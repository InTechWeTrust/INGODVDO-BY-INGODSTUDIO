// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::i18n::Lang;
use super::*;

#[derive(serde::Deserialize)]
struct UpdateInfo {
    current: String,
    version: Option<String>,
    notes: Option<String>,
}

#[derive(Properties, PartialEq)]
pub struct UpdateProps {
    pub lang: Lang,
}

#[derive(Default)]
enum UpdateState {
    #[default]
    Idle,
    Checking,
    Installing,
    UpToDate,
    Installed,
    Error {
        installing: bool,
        detail: String,
    },
}

#[function_component(UpdatePanel)]
pub fn update_panel(props: &UpdateProps) -> Html {
    let lang = props.lang;
    let update = use_state(|| None::<UpdateInfo>);
    let state = use_state(UpdateState::default);
    let busy = matches!(*state, UpdateState::Checking | UpdateState::Installing);
    let progress = use_state(|| None::<(u64, u64)>);
    use_app_event("app-update-progress", {
        let progress = progress.clone();
        Callback::from(move |value: Value| {
            progress.set(value["received"].as_u64().zip(value["total"].as_u64()));
        })
    });
    let check = {
        let (update, state) = (update.clone(), state.clone());
        move |_: ()| {
            let (update, state) = (update.clone(), state.clone());
            state.set(UpdateState::Checking);
            spawn_local(async move {
                match invoke::<UpdateInfo>("check_app_update", json!({})).await {
                    Ok(info) => {
                        state.set(if info.version.is_none() {
                            UpdateState::UpToDate
                        } else {
                            UpdateState::Idle
                        });
                        update.set(Some(info));
                    }
                    Err(detail) => {
                        update.set(None);
                        state.set(UpdateState::Error {
                            installing: false,
                            detail,
                        });
                    }
                }
            });
        }
    };
    // Settings shows the answer at once: the panel checks when it opens.
    {
        let check = check.clone();
        use_effect_with((), move |()| {
            check(());
            || ()
        });
    }
    let install = {
        let version = update.as_ref().and_then(|info| info.version.clone());
        let (state, progress) = (state.clone(), progress.clone());
        move |_| {
            let Some(version) = version.clone() else {
                return;
            };
            let state = state.clone();
            state.set(UpdateState::Installing);
            progress.set(None);
            spawn_local(async move {
                state.set(
                    match invoke::<Value>("install_app_update", json!({"version":version})).await {
                        Ok(_) => UpdateState::Installed,
                        Err(detail) => UpdateState::Error {
                            installing: true,
                            detail,
                        },
                    },
                );
            });
        }
    };
    html! {
        <section class="panel update-panel">
            <div class="workspace-heading"><div>
                <h3>{lang.t("อัปเดต INGODVDO", "INGODVDO updates")}</h3>
                <p class="muted">{format!("{} v{}", lang.t("รุ่นปัจจุบัน", "Current version"),
                    update.as_ref().map_or(env!("CARGO_PKG_VERSION"),|info|info.current.as_str()))}</p>
            </div><button type="button" disabled={busy} onclick={let check = check.clone(); move |_| check(())}>{lang.t("ตรวจอัปเดต", "Check for updates")}</button></div>
            if let Some(info) = update.as_ref() {
                if let Some(version)=&info.version {
                    <div class="queue-callout update-available">
                        <div>
                            <strong>{format!("{} v{version}", lang.t("มีรุ่นใหม่", "Available update"))}</strong>
                            <p>{lang.t("บันทึกไทม์ไลน์ที่กำลังแก้ก่อนติดตั้ง", "Save your open timeline before installing.")}</p>
                        </div>
                        <button type="button" class="primary" disabled={busy || matches!(*state, UpdateState::Installed)} onclick={install}>{lang.t("ติดตั้งอัปเดต", "Install update")}</button>
                    </div>
                    if let Some(notes)=&info.notes {
                        <details class="sub-panel"><summary>{lang.t("รายละเอียดรุ่นใหม่", "Release notes")}</summary><pre class="update-notes">{notes}</pre></details>
                    }
                }
            }
            {update_status(&state, lang)}
            if matches!(*state, UpdateState::Installing) {
                <progress max={progress.map(|(_,total)|total.max(1).to_string())}
                    value={progress.map(|(received,_)|received.to_string())}
                    aria-label={lang.t("ความคืบหน้าการดาวน์โหลดอัปเดต", "Update download progress")}/>
            }
        </section>
    }
}

fn update_status(state: &UpdateState, lang: Lang) -> Html {
    let message = match state {
        UpdateState::Idle => return Html::default(),
        UpdateState::Checking => lang.t(
            "กำลังตรวจรุ่นทางการจาก GitHub…",
            "Checking GitHub for the official release…",
        ),
        UpdateState::Installing => lang.t(
            "กำลังดาวน์โหลดและตรวจลายเซ็น…",
            "Downloading and verifying the signature…",
        ),
        UpdateState::UpToDate => lang.t("กำลังใช้รุ่นล่าสุด", "You're on the latest version."),
        UpdateState::Installed => lang.t("ติดตั้งอัปเดตแล้ว", "Update installed."),
        UpdateState::Error { installing, detail } => {
            return html! {
                <div>
                    <p role="alert" class="error-text">{if *installing {
                        lang.t("ติดตั้งอัปเดตไม่ได้", "Could not install the update.")
                    } else {
                        lang.t("ตรวจอัปเดตไม่ได้", "Could not check for updates.")
                    }}</p>
                    <details><summary>{lang.t("รายละเอียด", "Details")}</summary><pre>{detail}</pre></details>
                </div>
            };
        }
    };
    html! {<p role="status">{message}</p>}
}
