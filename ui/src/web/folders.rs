// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Buttons that open a project's folders, its disk use, and the two clean-ups.

use super::i18n::Lang;
use super::*;

/// Open a folder in File Explorer (`place` as `reveal_folder` names it).
pub fn open_folder(place: &'static str, id: Option<Id>) -> Callback<MouseEvent> {
    Callback::from(move |_| {
        spawn_local(async move {
            if let Err(error) = invoke::<()>("reveal_folder", json!({"place":place,"id":id})).await {
                gloo_console_log(&error);
            }
        });
    })
}

fn gloo_console_log(text: &str) {
    web_sys::console::warn_1(&text.into());
}

pub fn size_label(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB", bytes / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024.0 * 1024.0 {
        format!("{:.0} MB", bytes / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB", (bytes / 1024.0).ceil())
    }
}

/// A small 📁 button.
#[derive(Properties, PartialEq)]
pub struct FolderButtonProps {
    pub place: &'static str,
    #[prop_or_default]
    pub id: Option<Id>,
    pub label: AttrValue,
    /// Show only 📁, with the label as its tooltip.
    #[prop_or_default]
    pub icon_only: bool,
}

#[function_component(FolderButton)]
pub fn folder_button(props: &FolderButtonProps) -> Html {
    html! {
        <button type="button" class={classes!("folder-button", props.icon_only.then_some("small"))} data-open-folder={props.place}
            title={props.label.clone()} aria-label={props.label.clone()}
            onclick={open_folder(props.place, props.id)}>
            <span aria-hidden="true">{if props.icon_only { "📁" } else { "📁 " }}</span>
            if !props.icon_only { {props.label.clone()} }
        </button>
    }
}

#[derive(serde::Deserialize, Clone, PartialEq)]
struct ProjectStorage {
    folder: String,
    bytes: u64,
    unused_takes: usize,
    unused_bytes: u64,
}

#[derive(Properties, PartialEq)]
pub struct ProjectFilesProps {
    pub series: Id,
    pub lang: Lang,
}

/// The project's folders, how much it uses, and "clean unused takes".
#[function_component(ProjectFiles)]
pub fn project_files(props: &ProjectFilesProps) -> Html {
    let lang = props.lang;
    let series = props.series;
    let storage = use_state(|| None::<ProjectStorage>);
    let epoch = use_state(|| 0_u32);
    let confirm = use_state(|| false);
    let status = use_state(String::new);
    {
        let storage = storage.clone();
        use_effect_with((series, *epoch), move |_| {
            spawn_local(async move {
                if let Ok(value) = invoke::<ProjectStorage>("project_storage", json!({"series":series})).await {
                    storage.set(Some(value));
                }
            });
        });
    }
    let clean = {
        let (confirm, status, epoch) = (confirm.clone(), status.clone(), epoch.clone());
        move |_| {
            if !*confirm {
                confirm.set(true);
                return;
            }
            let (confirm, status, epoch) = (confirm.clone(), status.clone(), epoch.clone());
            confirm.set(false);
            status.set(lang.t("กำลังล้าง…", "Cleaning…").into());
            spawn_local(async move {
                match invoke::<usize>("clean_unused_takes", json!({"series":series})).await {
                    Ok(count) => status.set(format!(
                        "{} {count} {}",
                        lang.t("ย้ายไปถังขยะแล้ว", "Moved to the Recycle Bin:"),
                        lang.t("เทค", "takes")
                    )),
                    Err(error) => status.set(error),
                }
                epoch.set(*epoch + 1);
            });
        }
    };
    html! {
        <div class="project-files" aria-label={lang.t("ไฟล์ของโปรเจกต์", "Project files")}>
            <FolderButton place="project" id={series} label={lang.t("โฟลเดอร์โปรเจกต์", "Project folder")}/>
            <FolderButton place="input" id={series} label={lang.t("ไฟล์นำเข้า", "Input")}/>
            <FolderButton place="refs" id={series} label={lang.t("รูปอ้างอิง", "References")}/>
            <FolderButton place="sound" id={series} label={lang.t("เสียง", "Sound")}/>
            <FolderButton place="covers" id={series} label={lang.t("ปก", "Covers")}/>
            <FolderButton place="output" id={series} label={lang.t("ส่งออก", "Output")}/>
            if let Some(info) = &*storage {
                <small class="muted project-size" title={info.folder.clone()}>
                    {format!("{} {}", lang.t("ใช้พื้นที่", "Uses"), size_label(info.bytes))}
                </small>
                if info.unused_takes > 0 {
                    <button type="button" class={classes!("clean-takes", confirm.then_some("danger"))} onclick={clean}
                        title={lang.t(
                            "เทคที่ไม่ได้เลือก ไม่ได้ติดผ่าน และไม่มีเทคอื่นต่อจากมัน จะไปอยู่ในถังขยะ",
                            "Takes that are not chosen, not marked good and not continued by another take go to the Recycle Bin",
                        )}>
                        {if *confirm {
                            format!("{} ({})", lang.t("กดอีกครั้งเพื่อยืนยัน", "Click again to confirm"), size_label(info.unused_bytes))
                        } else {
                            format!("{} ({} {} · {})", lang.t("ล้างเทคที่ไม่ใช้", "Clean unused takes"), info.unused_takes,
                                lang.t("เทค", "takes"), size_label(info.unused_bytes))
                        }}
                    </button>
                }
            }
            if !status.is_empty() { <small class="muted" role="status">{(*status).clone()}</small> }
        </div>
    }
}

#[derive(Properties, PartialEq)]
pub struct TempFilesProps {
    pub lang: Lang,
}

/// Shared folders and "clean temporary files" for the settings page.
#[function_component(SharedFolders)]
pub fn shared_folders(props: &TempFilesProps) -> Html {
    let lang = props.lang;
    let bytes = use_state(|| None::<u64>);
    let epoch = use_state(|| 0_u32);
    let status = use_state(String::new);
    {
        let bytes = bytes.clone();
        use_effect_with(*epoch, move |_| {
            spawn_local(async move {
                bytes.set(invoke::<u64>("temp_storage", json!({})).await.ok());
            });
        });
    }
    let clean = {
        let (status, epoch) = (status.clone(), epoch.clone());
        move |_| {
            let (status, epoch) = (status.clone(), epoch.clone());
            status.set(lang.t("กำลังล้าง…", "Cleaning…").into());
            spawn_local(async move {
                match invoke::<u64>("clean_temp", json!({})).await {
                    Ok(freed) => status.set(format!("{} {}", lang.t("ย้ายไปถังขยะแล้ว", "Moved to the Recycle Bin:"), size_label(freed))),
                    Err(error) => status.set(error),
                }
                epoch.set(*epoch + 1);
            });
        }
    };
    html! {
        <div class="project-files shared-folders">
            <FolderButton place="projects" label={lang.t("โปรเจกต์ทั้งหมด", "All projects")}/>
            <FolderButton place="studio" label={lang.t("งานอิสระ", "Standalone work")}/>
            <FolderButton place="sound_library" label={lang.t("คลังเสียง", "Sound library")}/>
            if let Some(size) = *bytes {
                <button type="button" class="clean-temp" disabled={size == 0} onclick={clean}
                    title={lang.t("ไฟล์งานชั่วคราวของ AI สำเนาที่เตรียมให้ Tela และของเก่าที่ค้าง จะไปอยู่ในถังขยะ", "AI work folders, copies staged for Tela and leftovers go to the Recycle Bin")}>
                    {format!("{} ({})", lang.t("ล้างไฟล์ชั่วคราว", "Clean temporary files"), size_label(size))}
                </button>
            }
            if !status.is_empty() { <small class="muted" role="status">{(*status).clone()}</small> }
        </div>
    }
}
