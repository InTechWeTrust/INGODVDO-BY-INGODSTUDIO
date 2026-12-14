// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use crate::web::delete_item::{DeleteItem, DeleteKind};
use crate::web::pickers::{AssetKind, AssetLoad, asset_is_image, leaf, use_project_assets};
use web_sys::{HtmlDialogElement, HtmlInputElement, HtmlTextAreaElement};
mod sheets;
mod voice;

#[derive(Properties, PartialEq)]
pub struct AssetProps {
    pub series: Option<Id>,
    #[prop_or(AssetKind::Character)]
    pub initial_kind: AssetKind,
    pub reload: u64,
    pub fire: Fire,
    pub lang: Lang,
}

#[function_component(AssetPanel)]
pub fn asset_panel(props: &AssetProps) -> Html {
    let Some(series) = props.series else {
        return html! {<p class="story-empty">{props.lang.t("เลือกโปรเจ้คก่อนเปิดคลังอ้างอิง", "Choose a project to open its reference library.")}</p>};
    };
    html! {
        <FilmAssets key={format!("{series}-{}", props.initial_kind.key())} {series}
            initial_kind={props.initial_kind} reload={props.reload} lang={props.lang}
            fire={props.fire.clone()}/>
    }
}

#[derive(Properties, PartialEq)]
struct FilmAssetsProps {
    series: Id,
    initial_kind: AssetKind,
    reload: u64,
    lang: Lang,
    fire: Fire,
}

#[derive(Clone, PartialEq)]
enum AssetDraft {
    New,
    Edit {
        id: Id,
        title: String,
        description: String,
        path: String,
    },
}

#[function_component(FilmAssets)]
fn film_assets(props: &FilmAssetsProps) -> Html {
    let lang = props.lang;
    let series = props.series;
    let kind = use_state_eq(|| props.initial_kind);
    let search = use_state(String::new);
    let revision = use_state_eq(|| 0_u64);
    let editor = use_state_eq(|| None::<AssetDraft>);
    let actor = use_state_eq(|| None::<(Id, String)>);
    let sheet = use_state_eq(|| None::<(Id, String, String)>);
    let zoom = use_state_eq(|| None::<(String, String)>);
    let versions_of = use_state_eq(|| None::<(String, String)>);
    let open_versions = {
        let versions_of = versions_of.clone();
        Callback::from(move |key| versions_of.set(Some(key)))
    };
    let open_zoom = {
        let zoom = zoom.clone();
        Callback::from(move |item| zoom.set(Some(item)))
    };
    let promote = {
        let revision = revision.clone();
        Callback::from(move |asset: Id| {
            let revision = revision.clone();
            spawn_local(async move {
                if invoke::<()>("promote_asset", json!({"series": series, "asset": asset})).await.is_ok() {
                    revision.set(revision.wrapping_add(1));
                }
            });
        })
    };
    let open_sheet = {
        let sheet = sheet.clone();
        Callback::from(move |item| sheet.set(Some(item)))
    };
    let close_sheet = {
        let sheet = sheet.clone();
        let revision = revision.clone();
        Callback::from(move |()| {
            sheet.set(None);
            revision.set(revision.wrapping_add(1));
        })
    };
    let open_voice = {
        let actor = actor.clone();
        Callback::from(move |item| actor.set(Some(item)))
    };
    let close_voice = {
        let actor = actor.clone();
        let revision = revision.clone();
        Callback::from(move |()| {
            actor.set(None);
            revision.set(revision.wrapping_add(1));
        })
    };
    let voices = voice::use_bindings((*kind == AssetKind::Character).then_some((
        series,
        props.reload,
        *revision,
    )));
    let saved_message = use_state_eq(|| "");
    let assets = use_project_assets(Some((series, props.reload, *revision)));
    let list = match &*assets {
        AssetLoad::Loaded(list) => list.as_slice(),
        _ => &[],
    };
    let close = {
        let editor = editor.clone();
        Callback::from(move |()| editor.set(None))
    };
    let open_editor = {
        let editor = editor.clone();
        let saved_message = saved_message.clone();
        Callback::from(move |draft| {
            saved_message.set("");
            editor.set(Some(draft));
        })
    };
    let saved = {
        let revision = revision.clone();
        let search = search.clone();
        let saved_message = saved_message.clone();
        Callback::from(move |edited| {
            search.set(String::new());
            revision.set(revision.wrapping_add(1));
            saved_message.set(if edited {
                lang.t("บันทึกการแก้ไขแล้ว", "Changes saved.")
            } else {
                lang.t("เพิ่มเข้าคลังแล้ว", "Reference added.")
            });
        })
    };
    let search_text = search.trim().to_lowercase();
    // One card per name: the newest version, which renders use; older ones sit behind its button.
    let newest_of = |item: &Asset| {
        list.iter()
            .filter(|a| a.series_id == series && a.kind == item.kind && a.title == item.title)
            .map(|a| a.version)
            .max()
            .unwrap_or(item.version)
    };
    let matches = list
        .iter()
        .filter(|item| {
            item.series_id == series
                && kind.matches(item)
                && item.version == newest_of(item)
                && (item.title.to_lowercase().contains(&search_text)
                    || item.description.to_lowercase().contains(&search_text))
        })
        .collect::<Vec<_>>();
    html! {
        <section class="story-page assets-page asset-library"
            aria-labelledby="film-asset-library-title" data-reference-category={kind.key()}>
            <header class="asset-library-title">
                <h1 id="film-asset-library-title">{lang.t("คลังอ้างอิงของโปรเจ้ค", "Project references")}</h1>
                <p>{lang.t("รายละเอียดในคลังนี้ใช้เป็นข้อมูลให้ AI วางแผนตอน และเลือกไฟล์กลับมาใช้กับคลิปได้", "AI uses these details to plan episodes. Reuse the files in your clips.")}</p>
            </header>
            <div class="asset-library-tabs" role="group" aria-label={lang.t("ประเภทไฟล์อ้างอิง", "Reference categories")}>
                {for AssetKind::ALL.into_iter().map(|category| {
                    let count = list.iter().filter(|asset| asset.series_id == series && category.matches(asset)).count();
                    let kind = kind.clone();
                    let search = search.clone();
                    let saved_message = saved_message.clone();
                    html! {
                        <button type="button" data-asset-kind={category.key()} aria-pressed={(*kind == category).to_string()}
                            onclick={move |_| if *kind != category {
                                kind.set(category);
                                search.set(String::new());
                                saved_message.set("");
                            }}>
                            {category.label(lang)} if count > 0 { <small>{count}</small> }
                        </button>
                    }
                })}
            </div>
            <div class="asset-library-actions">
                <label class="asset-library-search">
                    <span class="visually-hidden">{lang.t("ค้นหาไฟล์อ้างอิง", "Search references")}</span>
                    <input type="search" placeholder={lang.t("ค้นหาตามชื่อหรือรายละเอียด", "Search by name or details")}
                        value={(*search).clone()}
                        oninput={let search=search.clone(); move |event: InputEvent| search.set(event.target_unchecked_into::<HtmlInputElement>().value())}/>
                </label>
                <button type="button" class="primary" data-open-asset-form="true" aria-haspopup="dialog"
                    onclick={open_editor.reform(|_| AssetDraft::New)}>
                    {add_label(*kind, lang)}
                </button>
            </div>
            <p class="asset-library-status" role="status">{*saved_message}</p>
            if let Err(error) = &*voices {<p role="alert" class="error-text">{error}</p>}
            {match &*assets {
                AssetLoad::Loading => html! {<p class="story-empty muted" role="status">{lang.t("กำลังเปิดคลัง…", "Loading references…")}</p>},
                AssetLoad::Failed(error) => html! {<p class="error-text" role="alert">{error}</p>},
                AssetLoad::Loaded(_) if matches.is_empty() => html! {
                    <p class="story-empty muted" role="status">
                        {if search_text.is_empty() {lang.t("ยังไม่มีรายการในหมวดนี้", "No references in this category yet.")}
                            else {lang.t("ไม่พบรายการตรงกับคำค้น", "No references match your search.")}}
                    </p>
                },
                AssetLoad::Loaded(_) => html! {<ul class="asset-card-grid">
                    {for matches.iter().map(|asset| {
                        let count = list.iter().filter(|a| a.series_id == series && a.kind == asset.kind && a.title == asset.title).count();
                        asset_card(asset, &props.fire, &open_editor, &open_voice, &open_sheet, lang,
                            CardActions { voice: voices.as_ref().ok().and_then(|map| map.get(&asset.id)), zoom: &open_zoom, versions: &open_versions, count })
                    })}
                </ul>},
            }}
            if let Some(draft) = &*editor {
                <AssetEditor draft={draft.clone()} {series} kind={*kind} {lang} {close} {saved}/>
            }
            if let Some((character,title,file))=&*sheet {
                <sheets::SheetDialog key={*character} {series} character={*character} title={title.clone()}
                    file={file.clone()} {lang} close={close_sheet}/>
            }
            if let Some((asset_kind, title)) = &*versions_of {
                <crate::web::versions::VersionsDialog {lang} title={title.clone()} fire={props.fire.clone()}
                    versions={list.iter().filter(|a| a.series_id == series && &a.kind == asset_kind && &a.title == title).cloned().collect::<Vec<_>>()}
                    use_label={AttrValue::from(lang.t("ตั้งเป็นภาพหลัก (ไฟล์อ้างอิงที่ใช้)", "Make main (the reference in use)"))}
                    on_use={promote.reform(|asset: Asset| asset.id)}
                    close={let versions_of = versions_of.clone(); Callback::from(move |()| versions_of.set(None))}/>
            }
            if let Some((path, title)) = &*zoom {
                <ImageZoom path={path.clone()} title={title.clone()} {lang} close={let zoom = zoom.clone(); Callback::from(move |()| zoom.set(None))}/>
            }
            if let Some((asset,title)) = &*actor {
                <voice::VoiceDialog {series} asset={*asset} title={title.clone()} {lang} close={close_voice}/>
            }
        </section>
    }
}

fn add_label(kind: AssetKind, lang: Lang) -> &'static str {
    match kind {
        AssetKind::Character => lang.t("เพิ่มตัวละคร", "Add character"),
        AssetKind::Location => lang.t("เพิ่มฉาก", "Add location"),
        AssetKind::Prop => lang.t("เพิ่มพร็อพ", "Add prop"),
        AssetKind::Keyframe => lang.t("เพิ่มภาพคีย์เฟรม", "Add keyframe"),
        AssetKind::Media => lang.t("เพิ่มไฟล์อ้างอิง", "Add reference"),
    }
}

#[derive(Properties, PartialEq)]
struct AssetEditorProps {
    draft: AssetDraft,
    series: Id,
    kind: AssetKind,
    lang: Lang,
    close: Callback<()>,
    saved: Callback<bool>,
}

#[function_component(AssetEditor)]
fn asset_editor(props: &AssetEditorProps) -> Html {
    let lang = props.lang;
    let dialog = use_node_ref();
    let (id, initial_title, initial_description, path) = match &props.draft {
        AssetDraft::New => (None, "", "", ""),
        AssetDraft::Edit {
            id,
            title,
            description,
            path,
        } => (
            Some(*id),
            title.as_str(),
            description.as_str(),
            path.as_str(),
        ),
    };
    let title = use_state(|| initial_title.to_owned());
    let description = use_state(|| initial_description.to_owned());
    let file = use_state(String::new);
    let busy = use_state_eq(|| false);
    let error = use_state(String::new);
    // GPT Image is offered only when a ChatGPT subscription is signed in.
    let gpt = use_state_eq(|| false);
    {
        let dialog = dialog.clone();
        let gpt = gpt.clone();
        let new = id.is_none();
        use_effect_with((), move |_| {
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                let _ = dialog.show_modal();
            }
            if new {
                spawn_local(async move {
                    gpt.set(invoke::<bool>("gpt_image_ready", json!({})).await.unwrap_or(false));
                });
            }
        });
    }
    let draw = {
        let (title, description, busy, error) = (title.clone(), description.clone(), busy.clone(), error.clone());
        let (saved, series, kind) = (props.saved.clone(), props.series, props.kind.key());
        let close = props.close.clone();
        let dialog = dialog.clone();
        Callback::from(move |_: MouseEvent| {
            if *busy || title.trim().is_empty() {
                return;
            }
            busy.set(true);
            error.set(String::new());
            let args = json!({"series":series,"kind":kind,"title":title.trim(),"description":description.trim()});
            let (busy, error, saved, close, dialog) = (busy.clone(), error.clone(), saved.clone(), close.clone(), dialog.clone());
            spawn_local(async move {
                let result = invoke::<String>("gpt_image", args).await;
                busy.set(false);
                match result {
                    Ok(_) => {
                        saved.emit(false);
                        if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                            dialog.close();
                        }
                        close.emit(());
                    }
                    Err(message) => error.set(message),
                }
            });
        })
    };
    let close = {
        let dialog = dialog.clone();
        let close = props.close.clone();
        Callback::from(move |()| {
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                dialog.close();
            }
            close.emit(());
        })
    };
    let dismiss = {
        let busy = busy.clone();
        let close = close.clone();
        Callback::from(move |()| {
            if !*busy {
                close.emit(())
            }
        })
    };
    let submit = {
        let title = title.clone();
        let description = description.clone();
        let file = file.clone();
        let busy = busy.clone();
        let error = error.clone();
        let saved = props.saved.clone();
        let series = props.series;
        let kind = props.kind.key();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if *busy || title.trim().is_empty() || (id.is_none() && file.is_empty()) {
                return;
            }
            busy.set(true);
            error.set(String::new());
            let title = title.trim().to_owned();
            let description = description.trim().to_owned();
            let file = (*file).clone();
            let (busy, error, saved, close) =
                (busy.clone(), error.clone(), saved.clone(), close.clone());
            spawn_local(async move {
                let result = if let Some(asset) = id {
                    invoke("update_asset", json!({"series":series,"asset":asset,"title":title,"description":description})).await
                } else {
                    invoke::<Id>("import_asset", json!({"series":series,"kind":kind,"title":title,"description":description,"file":file})).await.map(|_| ())
                };
                busy.set(false);
                match result {
                    Ok(()) => {
                        saved.emit(id.is_some());
                        close.emit(());
                    }
                    Err(message) => error.set(message),
                }
            });
        })
    };
    html! {
        <dialog ref={dialog} class="asset-editor-dialog" aria-labelledby="asset-editor-title"
            oncancel={let dismiss=dismiss.clone(); move |event: Event| { event.prevent_default(); dismiss.emit(()); }}>
            <form class="fields asset-import-form" onsubmit={submit}>
                <h2 id="asset-editor-title">{if id.is_some() {lang.t("แก้ไขข้อมูลอ้างอิง", "Edit reference details")} else {add_label(props.kind, lang)}}</h2>
                if id.is_some() {
                    <div class="asset-editor-existing">
                        if asset_is_image(path) {
                            <img src={asset_url(path)} alt=""/>
                        }
                        <p title={path.to_owned()}>{leaf(path)}</p>
                    </div>
                }
                <label class="field">
                    {lang.t("ชื่อ", "Name")}
                    <input name="title" required=true maxlength="160" autofocus=true value={(*title).clone()} disabled={*busy}
                        oninput={let title=title.clone(); move |event: InputEvent| title.set(event.target_unchecked_into::<HtmlInputElement>().value())}/>
                </label>
                <label class="field">
                    {lang.t("รายละเอียด", "Details")}
                    <textarea name="description" maxlength="4000" rows="4" value={(*description).clone()} disabled={*busy}
                        placeholder={lang.t("ลักษณะสำคัญ หรือบทบาทในเรื่อง", "Key traits or role in the story")}
                        oninput={let description=description.clone(); move |event: InputEvent| description.set(event.target_unchecked_into::<HtmlTextAreaElement>().value())}/>
                </label>
                if id.is_none() {
                    <PathField {lang} name="file"
                        label={if props.kind == AssetKind::Keyframe {lang.t("ไฟล์ภาพ", "Image file")} else {lang.t("รูป คลิป หรือเสียง", "Image, video or audio")}}
                        kind={if props.kind == AssetKind::Keyframe {"image"} else {"media"}} disabled={*busy}
                        changed={let file=file.clone(); Callback::from(move |path: String| file.set(path))}/>
                    if *gpt {
                        <div class="gpt-image-row">
                            <button type="button" disabled={*busy || title.trim().is_empty()} onclick={draw}>
                                {if *busy {lang.t("GPT Image กำลังวาด…", "GPT Image is drawing…")} else {lang.t("หรือวาดจากชื่อและรายละเอียดด้วย GPT Image", "Or draw it from the name and details with GPT Image")}}
                            </button>
                            <small class="muted">{lang.t("ใช้สิทธิ์ ChatGPT ที่ลงชื่อไว้ · พื้นหลังสีใดก็ใช้เป็นเรฟได้", "Uses your signed-in ChatGPT plan · any background colour works as a reference")}</small>
                        </div>
                    }
                }
                if !error.is_empty() { <p class="error-text" role="alert">{&*error}</p> }
                <div class="asset-editor-actions">
                    <button type="button" disabled={*busy} onclick={dismiss.reform(|_| ())}>{lang.t("ยกเลิก", "Cancel")}</button>
                    <button type="submit" class="primary" disabled={*busy || title.trim().is_empty() || (id.is_none() && file.is_empty())}>
                        {if *busy {lang.t("กำลังบันทึก…", "Saving…")} else {lang.t("บันทึก", "Save")}}
                    </button>
                </div>
            </form>
        </dialog>
    }
}

struct CardActions<'a> {
    voice: Option<&'a String>,
    zoom: &'a Callback<(String, String)>,
    /// Opens every version of a (kind, title).
    versions: &'a Callback<(String, String)>,
    /// Versions of this name, this one included.
    count: usize,
}

#[derive(Properties, PartialEq)]
struct ZoomProps {
    path: String,
    title: String,
    lang: Lang,
    close: Callback<()>,
}

/// A reference picture at full size.
#[function_component(ImageZoom)]
fn image_zoom(props: &ZoomProps) -> Html {
    let dialog = use_node_ref();
    {
        let dialog = dialog.clone();
        use_effect_with(props.path.clone(), move |_| {
            if let Some(d) = dialog.cast::<HtmlDialogElement>() {
                let _ = d.show_modal();
            }
        });
    }
    let close = props.close.clone();
    html! {
        <dialog ref={dialog} class="image-zoom" aria-label={props.title.clone()}
            onclose={let close = close.clone(); move |_| close.emit(())}
            onclick={let close = close.clone(); move |_| close.emit(())}>
            <figure>
                <img src={asset_url(&props.path)} alt={props.title.clone()}/>
                <figcaption>{&props.title}<small>{props.lang.t("คลิกที่ใดก็ได้เพื่อปิด","Click anywhere to close")}</small></figcaption>
            </figure>
        </dialog>
    }
}

fn asset_card(
    asset: &Asset,
    fire: &Fire,
    open: &Callback<AssetDraft>,
    open_voice: &Callback<(Id, String)>,
    open_sheet: &Callback<(Id, String, String)>,
    lang: Lang,
    actions: CardActions<'_>,
) -> Html {
    let CardActions { voice, zoom, versions, count } = actions;
    let id = asset.id;
    let draft = AssetDraft::Edit {
        id,
        title: asset.title.clone(),
        description: asset.description.clone(),
        path: asset.path.clone(),
    };
    html! {
        <li key={id} class="asset-card" data-asset-id={id.to_string()}>
            <div class="asset-card-visual">
                if asset_is_image(&asset.path) {
                    <button type="button" class="asset-zoom" title={lang.t("ขยายดูภาพใหญ่","View full size")}
                        aria-label={format!("{} · {}", lang.t("ขยายดูภาพใหญ่","View full size"), asset.title)}
                        onclick={let (path, title) = (asset.path.clone(), asset.title.clone()); zoom.reform(move |_| (path.clone(), title.clone()))}>
                        <img src={asset_url(&asset.path)} alt="" loading="lazy"/>
                        <span class="asset-zoom-hint" aria-hidden="true">{"⤢"}</span>
                    </button>
                } else {
                    <span>{lang.t("ไฟล์", "File")}</span>
                }
                <DeleteItem kind={DeleteKind::Asset} {id} title={asset.title.clone()} fire={fire.clone()} {lang} icon_only=true/>
            </div>
            <div class="asset-card-description">
                <strong>{&asset.title}
                    if count > 1 { <small class="muted">{format!(" · v{}", asset.version)}</small> }
                </strong>
                <crate::web::versions::IdTag id={crate::web::versions::asset_id(&asset.kind, asset.id)} {lang}/>
                if !asset.description.is_empty() {
                    <p class="asset-card-notes">{&asset.description}</p>
                }
                <span class="asset-card-file" title={asset.path.clone()}>{leaf(&asset.path)}</span>
                if let Some(name) = voice {
                    <small>{format!("{} · {name}",lang.t("เสียง","Voice"))}</small>
                }
                <div class="asset-card-actions">
                    if count > 1 {
                        <button type="button" class="asset-versions" aria-haspopup="dialog"
                            onclick={let key = (asset.kind.clone(), asset.title.clone()); versions.reform(move |_| key.clone())}>
                            {format!("🕘 {} ({count})", lang.t("เวอร์ชันเก่า","Versions"))}
                        </button>
                    }
                    if asset.kind=="character" && asset_is_image(&asset.path) {
                        <button type="button" aria-haspopup="dialog" data-character-sheet={id.to_string()}
                            onclick={let (title,path)=(asset.title.clone(),asset.path.clone()); open_sheet.reform(move |_| (id,title.clone(),path.clone()))}>
                            {lang.t("ชีท 4 มุม","4-view sheet")}
                        </button>
                    }
                    if asset.kind == "character" {
                        <button type="button" aria-haspopup="dialog" data-character-voice={id.to_string()}
                            onclick={let title=asset.title.clone(); open_voice.reform(move |_| (id,title.clone()))}>
                            {lang.t("เสียงพากย์", "Voice")}
                        </button>
                    }
                    <button type="button" data-edit-asset={id.to_string()} aria-haspopup="dialog"
                        aria-label={format!("{} · {}", lang.t("แก้ไข", "Edit"), asset.title)}
                        onclick={let open=open.clone(); move |_| open.emit(draft.clone())}>
                        {lang.t("แก้ไข", "Edit")}
                    </button>
                </div>
            </div>
        </li>
    }
}
