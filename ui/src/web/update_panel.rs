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
    let confirming = use_state(|| false);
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
        let (state, progress, confirming) = (state.clone(), progress.clone(), confirming.clone());
        move |_| {
            let Some(version) = version.clone() else {
                return;
            };
            confirming.set(false);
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
                        if *confirming {
                            <div class="toolbar">
                                <button type="button" class="primary" disabled={busy} onclick={install}>{lang.t("ยืนยัน อัปเดตเลย", "Yes, update now")}</button>
                                <button type="button" onclick={let confirming = confirming.clone(); move |_| confirming.set(false)}>{lang.t("ยกเลิก", "Cancel")}</button>
                            </div>
                        } else {
                            <button type="button" class="primary" disabled={busy || matches!(*state, UpdateState::Installed)}
                                onclick={let confirming = confirming.clone(); move |_| confirming.set(true)}>{lang.t("ติดตั้งอัปเดต", "Install update")}</button>
                        }
                    </div>
                    if *confirming {
                        <p role="status">{restart_note(lang)}</p>
                    }
                    if let Some(notes)=&info.notes {
                        <details class="sub-panel"><summary>{lang.t("รายละเอียดรุ่นใหม่", "Release notes")}</summary><pre class="update-notes">{notes}</pre></details>
                    }
                }
            }
            {update_status(&state, lang)}
            if matches!(*state, UpdateState::Installing) {
                {progress_bar(*progress, lang)}
            }
        </section>
    }
}

fn restart_note(lang: Lang) -> &'static str {
    lang.t(
        "บันทึกงานที่แก้อยู่ก่อน แอปจะดาวน์โหลด ติดตั้ง แล้วเปิดใหม่เอง",
        "Save your open work first. The app downloads, installs and reopens by itself.",
    )
}

fn progress_bar(progress: Option<(u64, u64)>, lang: Lang) -> Html {
    let percent = progress.map(|(received, total)| (received * 100 / total.max(1)).min(100));
    html! {
        <div class="update-progress">
            <progress max={progress.map(|(_,total)|total.max(1).to_string())}
                value={progress.map(|(received,_)|received.to_string())}
                aria-label={lang.t("ความคืบหน้าการดาวน์โหลดอัปเดต", "Update download progress")}/>
            <span>{percent.map_or_else(String::new, |percent| format!("{percent}%"))}</span>
        </div>
    }
}

#[derive(Properties, PartialEq)]
pub struct BannerProps {
    pub lang: Lang,
    pub version: String,
    pub close: Callback<()>,
}

#[derive(Clone, PartialEq)]
enum BannerStep {
    Offer,
    Confirm,
    Installing,
    Failed(String),
}

/// The new-version banner: Update asks first, then downloads and installs right here with a
/// progress bar, and closes when the install starts (the app reopens on the new version).
#[function_component(UpdateBanner)]
pub fn update_banner(props: &BannerProps) -> Html {
    let lang = props.lang;
    let step = use_state(|| BannerStep::Offer);
    let progress = use_state(|| None::<(u64, u64)>);
    use_app_event("app-update-progress", {
        let progress = progress.clone();
        Callback::from(move |value: Value| {
            progress.set(value["received"].as_u64().zip(value["total"].as_u64()));
        })
    });
    let install = {
        let (step, progress, version, close) = (step.clone(), progress.clone(), props.version.clone(), props.close.clone());
        move |_| {
            let (step, version, close) = (step.clone(), version.clone(), close.clone());
            step.set(BannerStep::Installing);
            progress.set(None);
            spawn_local(async move {
                match invoke::<Value>("install_app_update", json!({"version":version})).await {
                    Ok(_) => close.emit(()),
                    Err(detail) => step.set(BannerStep::Failed(detail)),
                }
            });
        }
    };
    let set = |next: BannerStep| {
        let step = step.clone();
        move |_| step.set(next.clone())
    };
    let dismiss = {
        let close = props.close.clone();
        move |_| close.emit(())
    };
    let version = &props.version;
    html! {
        <div class="update-banner" role="status">
            {match (*step).clone() {
                BannerStep::Offer => html! {<>
                    <span>{format!("{} v{version}", lang.t("มีรุ่นใหม่", "New version"))}</span>
                    <button type="button" class="primary" onclick={set(BannerStep::Confirm)}>{lang.t("อัปเดต", "Update")}</button>
                    <button type="button" aria-label={lang.t("ปิด", "Close")} onclick={dismiss}>{"×"}</button>
                </>},
                BannerStep::Confirm => html! {<>
                    <div class="update-banner-text">
                        <strong>{format!("{} v{version}?", lang.t("อัปเดตเป็น", "Update to"))}</strong>
                        <small>{restart_note(lang)}</small>
                    </div>
                    <button type="button" class="primary" onclick={install}>{lang.t("ยืนยัน", "Update now")}</button>
                    <button type="button" onclick={set(BannerStep::Offer)}>{lang.t("ยกเลิก", "Cancel")}</button>
                </>},
                BannerStep::Installing => html! {<>
                    <div class="update-banner-text">
                        <strong>{format!("{} v{version}…", lang.t("กำลังอัปเดตเป็น", "Updating to"))}</strong>
                        {progress_bar(*progress, lang)}
                    </div>
                </>},
                BannerStep::Failed(detail) => html! {<>
                    <div class="update-banner-text">
                        <strong role="alert" class="error-text">{lang.t("อัปเดตไม่สำเร็จ", "Update failed")}</strong>
                        <small>{detail}</small>
                    </div>
                    <button type="button" class="primary" onclick={set(BannerStep::Confirm)}>{lang.t("ลองใหม่", "Try again")}</button>
                    <button type="button" aria-label={lang.t("ปิด", "Close")} onclick={dismiss}>{"×"}</button>
                </>},
            }}
        </div>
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
