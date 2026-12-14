// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

pub(super) fn live_preview(edit: &Edit, lang: Lang) -> Html {
    let update = edit.clone();
    let toggle = move |event: Event| {
        let enabled = event.target_unchecked_into::<HtmlInputElement>().checked();
        change(&update, move |s| {
            s.options.live_preview = enabled;
            if enabled {
                s.options.warm = false;
            }
        });
    };
    html! {
        <>
            <label class="toggle-row"><input type="checkbox" checked={edit.0.options.live_preview} onchange={toggle}/>
                {lang.t("ดูภาพพรีวิวระหว่างเรนเดอร์","Live render preview")}
            </label>
            if edit.0.options.live_preview {
                <small class="muted">{lang.t("ใช้ Tela แบบทีละงาน จะแสดงภาพร่างเมื่อเอนจินส่งภาพมา ความละเอียดต่ำกว่าผลลัพธ์จริง", "Uses one-shot Tela. Low-resolution frames appear when the engine provides them.")}</small>
            }
        </>
    }
}

pub(super) fn plato(props: &ModelProps) -> Html {
    let lang = props.lang;
    let o = &props.edit.0.options;
    let edit = props.edit.clone();
    let on_select = choose(move |file| {
        change(&edit, move |s| {
            s.options.plato_key = (!file.is_empty()).then_some(file);
            if s.options.plato_key.is_some() {
                s.options.warm = false;
            }
        })
    });
    html! {
        <>
            <label class="field">{"Plato Key"}
                <select onchange={on_select} disabled={o.text_encoder.is_none() && o.plato_key.is_none()}>
                    {file_options(&props.models.plato_keys,o.plato_key.as_deref().unwrap_or(""),lang.t("ปิด","Off"),lang)}
                </select>
            </label>
            <small class="muted">{lang.t(
                "เลือก Qwen3-VL 2B, 4B หรือ 8B ใน Text Encoder ก่อน แล้วเลือกคีย์ที่ตรงกันจาก plato_keys เมื่อเปลี่ยน encoder ต้องเลือกคีย์ใหม่",
                "Choose a 2B, 4B or 8B Qwen3-VL text encoder, then its matching key from plato_keys. A new encoder clears the previous key."
            )}</small>
        </>
    }
}
