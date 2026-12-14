// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Every version of one generated thing (a character, place, prop, keyframe, cover or voice track):
//! the newest is the one in use; an older one can be looked at, heard, used again or deleted.

use super::delete_item::{DeleteItem, DeleteKind};
use super::pickers::asset_is_image;
use super::*;
use web_sys::HtmlDialogElement;

/// The ID shown on an element: a prefix for its kind and its number, e.g. "CH-12".
pub fn asset_id(kind: &str, id: Id) -> String {
    let prefix = match kind {
        "character" => "CH",
        "location" => "PL",
        "prop" => "PR",
        "keyframe" => "KF",
        "media" => "MD",
        _ => "AS",
    };
    format!("{prefix}-{id}")
}

/// A short, stable ID for an element that has no number of its own (a file in a sound folder,
/// a spoken line): the prefix and six base-36 characters of an FNV-1a hash of `text`.
pub fn short_id(prefix: &str, text: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.to_lowercase().bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let mut out = String::new();
    for _ in 0..6 {
        out.push(char::from_digit(hash % 36, 36).unwrap_or('0').to_ascii_uppercase());
        hash /= 36;
    }
    format!("{prefix}-{out}")
}

#[derive(Properties, PartialEq)]
pub struct IdTagProps {
    pub id: AttrValue,
    pub lang: Lang,
}

/// A small ID chip; a click copies the ID so it can be pasted to GODO or a note.
#[function_component(IdTag)]
pub fn id_tag(props: &IdTagProps) -> Html {
    let copied = use_state(|| false);
    let id = props.id.clone();
    let onclick = {
        let copied = copied.clone();
        Callback::from(move |e: MouseEvent| {
            e.stop_propagation();
            if let Some(window) = web_sys::window() {
                let _ = window.navigator().clipboard().write_text(&id);
            }
            copied.set(true);
        })
    };
    html! {
        <button type="button" class={classes!("id-tag", copied.then_some("copied"))} {onclick}
            title={props.lang.t("คลิกเพื่อคัดลอก ID", "Click to copy the ID")}>
            {if *copied { props.lang.t("คัดลอกแล้ว", "Copied").to_string() } else { props.id.to_string() }}
        </button>
    }
}

pub fn is_audio(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(ext.to_ascii_lowercase().as_str(), "wav" | "mp3" | "flac" | "ogg" | "m4a" | "aac" | "opus")
    })
}

#[derive(Properties, PartialEq)]
pub struct VersionsProps {
    pub lang: Lang,
    pub title: String,
    /// Every version, any order.
    pub versions: Vec<Asset>,
    pub fire: Fire,
    /// What "use this version" does; by default the version becomes the main one.
    #[prop_or_default]
    pub use_label: Option<AttrValue>,
    pub on_use: Callback<Asset>,
    pub close: Callback<()>,
}

#[function_component(VersionsDialog)]
pub fn versions_dialog(props: &VersionsProps) -> Html {
    let lang = props.lang;
    let dialog = use_node_ref();
    let zoom = use_state(|| None::<String>);
    {
        let dialog = dialog.clone();
        use_effect_with((), move |_| {
            if let Some(d) = dialog.cast::<HtmlDialogElement>() {
                let _ = d.show_modal();
            }
        });
    }
    let mut versions = props.versions.clone();
    versions.sort_by_key(|a| std::cmp::Reverse(a.version));
    let newest = versions.first().map(|a| a.id);
    let close = props.close.clone();
    let use_label = props
        .use_label
        .clone()
        .unwrap_or_else(|| lang.t("ใช้เวอร์ชันนี้", "Use this version").into());
    html! {
        <dialog ref={dialog} class="versions-dialog" aria-label={props.title.clone()}
            oncancel={let close = close.clone(); move |e: Event| { e.prevent_default(); close.emit(()); }}>
            <header class="versions-head">
                <div>
                    <h2>{&props.title}</h2>
                    <small class="muted">{format!("{} {}", versions.len(), lang.t("เวอร์ชัน · อันบนสุดคืออันที่ใช้อยู่", "versions · the top one is in use"))}</small>
                </div>
                <button type="button" autofocus=true onclick={close.reform(|_| ())}>{lang.t("ปิด", "Close")}</button>
            </header>
            <ul class="versions-grid">
                {for versions.iter().map(|asset| {
                    let current = Some(asset.id) == newest;
                    let pick = { let on_use = props.on_use.clone(); let asset = asset.clone(); Callback::from(move |_: MouseEvent| on_use.emit(asset.clone())) };
                    html! {
                        <li key={asset.id} class="version-item" data-current={current.to_string()}>
                            <div class="version-media">
                                if asset_is_image(&asset.path) {
                                    <button type="button" class="asset-zoom" title={lang.t("ขยายดูภาพใหญ่","View full size")}
                                        onclick={let (zoom, path) = (zoom.clone(), asset.path.clone()); move |_| zoom.set(Some(path.clone()))}>
                                        <img src={asset_url(&asset.path)} alt="" loading="lazy"/>
                                    </button>
                                } else if is_audio(&asset.path) {
                                    <audio controls=true preload="none" src={asset_url(&asset.path)}></audio>
                                } else {
                                    <span class="muted">{lang.t("ไฟล์","File")}</span>
                                }
                                <DeleteItem kind={DeleteKind::Asset} id={asset.id} title={format!("{} · v{}", asset.title, asset.version)} fire={props.fire.clone()} {lang} icon_only=true/>
                            </div>
                            <div class="version-meta">
                                <strong>{format!("v{}", asset.version)}</strong>
                                if current { <span class="asset-main-badge inline">{lang.t("ใช้อยู่","In use")}</span> }
                                if !asset.description.is_empty() { <small class="muted" title={asset.description.clone()}>{&asset.description}</small> }
                            </div>
                            if !current {
                                <button type="button" onclick={pick}>{use_label.clone()}</button>
                            }
                        </li>
                    }
                })}
            </ul>
            if let Some(path) = &*zoom {
                <div class="versions-zoom" onclick={let zoom = zoom.clone(); move |_| zoom.set(None)}>
                    <img src={asset_url(path)} alt=""/>
                </div>
            }
        </dialog>
    }
}

#[derive(Properties, PartialEq)]
pub struct RenameProps {
    pub lang: Lang,
    pub value: String,
    pub on_save: Callback<String>,
    #[prop_or(100)]
    pub max: u32,
}

/// A ✎ button that turns into a name box with Save.
#[function_component(Rename)]
pub fn rename(props: &RenameProps) -> Html {
    let lang = props.lang;
    let open = use_state_eq(|| false);
    let text = use_state(|| props.value.clone());
    if !*open {
        let (open, text, value) = (open.clone(), text.clone(), props.value.clone());
        return html! {
            <button type="button" class="small rename-button" title={lang.t("ตั้งชื่อ", "Rename")}
                aria-label={lang.t("ตั้งชื่อ", "Rename")}
                onclick={move |_| { text.set(value.clone()); open.set(true); }}>{"✎"}</button>
        };
    }
    let save = {
        let (open, text, on_save) = (open.clone(), text.clone(), props.on_save.clone());
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            let name = text.trim().to_owned();
            if !name.is_empty() {
                on_save.emit(name);
            }
            open.set(false);
        })
    };
    html! {
        <form class="rename-form" onsubmit={save}>
            <input value={(*text).clone()} maxlength={props.max.to_string()} required=true autofocus=true
                aria-label={lang.t("ชื่อใหม่", "New name")}
                oninput={let text = text.clone(); move |e: InputEvent| text.set(e.target_unchecked_into::<web_sys::HtmlInputElement>().value())}/>
            <button class="small primary">{lang.t("บันทึก", "Save")}</button>
            <button type="button" class="small" onclick={let open = open.clone(); move |_| open.set(false)}>{lang.t("ยกเลิก", "Cancel")}</button>
        </form>
    }
}
