// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

#[hook]
pub(super) fn use_file_drop(
    visible: bool,
    episode: Option<Id>,
    edit: &Edit,
    notice: &UseStateHandle<String>,
    lang: Lang,
) {
    let edit = edit.clone();
    let notice = notice.clone();
    let media = (edit.0.mode, edit.0.audio, edit.0.references.len());
    use_effect_with(
        (visible, episode, media, lang),
        move |&(visible, episode, (mode, audio, reference_count), lang)| {
            let active = Rc::new(Cell::new(visible));
            let unsubscribe = Rc::new(std::cell::RefCell::new(None));
            if visible {
                let listener_active = active.clone();
                let registration = unsubscribe.clone();
                spawn_local(async move {
                    let callback_active = listener_active.clone();
                    let callback = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
                        let paths = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
                            .and_then(|payload| {
                                js_sys::Reflect::get(&payload, &JsValue::from_str("paths"))
                            })
                            .ok()
                            .and_then(|paths| {
                                serde_wasm_bindgen::from_value::<Vec<String>>(paths).ok()
                            });
                        let Some(paths) = paths.filter(|paths| !paths.is_empty()) else {
                            return;
                        };
                        let (edit, notice, active) =
                            (edit.clone(), notice.clone(), callback_active.clone());
                        spawn_local(async move {
                            if let [file] = paths.as_slice() {
                                let lowercase = file.to_ascii_lowercase();
                                if lowercase.ends_with(".json")
                                    || lowercase.ends_with(".mp4")
                                    || lowercase.ends_with(".png")
                                {
                                    match invoke::<RenderSpec>(
                                        "read_render_file",
                                        json!({"file":file}),
                                    )
                                    .await
                                    {
                                        Ok(spec) if active.get() => {
                                            change(&edit, move |draft| *draft = spec);
                                            notice.set(
                                                lang.t(
                                                    "โหลดค่าเรนเดอร์จากไฟล์แล้ว",
                                                    "Render settings loaded from file.",
                                                )
                                                .into(),
                                            );
                                            return;
                                        }
                                        Err(error)
                                            if lowercase.ends_with(".json") && active.get() =>
                                        {
                                            notice.set(error);
                                            return;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            if !active.get() {
                                return;
                            }
                            let Some(target) = media::DropTarget::choose(mode, audio, &paths)
                            else {
                                notice.set(
                                    lang.t(
                                        "เลือกไฟล์สื่อที่ใช้กับโหมดนี้ได้",
                                        "Choose a media type that this mode accepts.",
                                    )
                                    .into(),
                                );
                                return;
                            };
                            if target.is_reference()
                                && paths.len() > 16_usize.saturating_sub(reference_count)
                            {
                                notice.set(
                                    lang.t(
                                        "เพิ่มได้ไม่เกิน 16 ไฟล์อ้างอิง",
                                        "You can add up to 16 reference files.",
                                    )
                                    .into(),
                                );
                                return;
                            }
                            let result = pickers::import_media(episode, None, paths).await;
                            if !active.get() {
                                return;
                            }
                            match result {
                                Ok(assets) => {
                                    let files: Vec<_> =
                                        assets.into_iter().map(|asset| asset.path).collect();
                                    change(&edit, move |draft| target.assign(draft, files));
                                    notice.set(
                                        lang.t("นำไฟล์เข้าสตูดิโอแล้ว", "Media added to the studio.")
                                            .into(),
                                    );
                                }
                                Err(error) => notice.set(error),
                            }
                        });
                    });
                    if let Ok(unlisten) =
                        tauri_listen("tauri://drag-drop", callback.as_ref().unchecked_ref()).await
                        && let Ok(unlisten) = unlisten.dyn_into::<js_sys::Function>()
                    {
                        if listener_active.get() {
                            *registration.borrow_mut() = Some((unlisten, callback));
                        } else {
                            stop_drop_listener(unlisten, callback);
                        }
                    }
                });
            }
            move || {
                active.set(false);
                if let Some((unlisten, callback)) = unsubscribe.borrow_mut().take() {
                    stop_drop_listener(unlisten, callback);
                }
            }
        },
    );
}

fn stop_drop_listener(unlisten: js_sys::Function, callback: Closure<dyn FnMut(JsValue)>) {
    spawn_local(async move {
        if let Ok(result) = unlisten.call0(&JsValue::UNDEFINED) {
            let _ = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&result)).await;
        }
        drop(callback);
    });
}
