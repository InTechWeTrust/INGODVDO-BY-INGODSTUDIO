// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

/// A loop uses the normal two-frame contract, so saved takes still open on older builds.
pub(super) fn loop_enabled(spec: &RenderSpec) -> bool {
    spec.mode == Mode::FirstLast
        && spec.first_frame.is_some()
        && spec.first_frame == spec.last_frame
}

pub(super) fn loop_switch(edit: &Edit, lang: Lang) -> Html {
    let sync = edit.clone();
    let toggle = move |e: Event| {
        let checked = e.target_unchecked_into::<HtmlInputElement>().checked();
        change(&sync, move |s| {
            s.last_frame = if checked { s.first_frame.clone() } else { None };
        });
    };
    html! {
        <label class="toggle-row">
            <input type="checkbox" checked={loop_enabled(&edit.0)} disabled={edit.0.first_frame.is_none()} onchange={toggle}/>
            {lang.t("วนลูป • ให้เฟรมท้ายเปลี่ยนตามเฟรมแรก", "Loop • keep the closing frame linked to the opening frame")}
        </label>
    }
}

pub(super) fn reference_fields(
    edit: &Edit,
    lang: Lang,
    index: usize,
    image: bool,
    pinned: bool,
) -> Html {
    let reference = edit
        .0
        .options
        .guidance
        .references
        .get(index)
        .cloned()
        .unwrap_or_default();
    let size_edit = edit.clone();
    let on_size = input_text(move |value| {
        change(&size_edit, move |s| {
            s.options.guidance.update_reference(index, |entry| {
                entry.size = value.trim().to_ascii_lowercase();
            });
        });
    });
    let prompt_edit = edit.clone();
    let on_prompt = move |e: Event| {
        let enabled = e.target_unchecked_into::<HtmlInputElement>().checked();
        change(&prompt_edit, move |s| {
            if enabled && !image {
                s.options.ref_tokens = RefTokens::default();
            }
            s.options
                .guidance
                .update_reference(index, |entry| entry.prompt_only = enabled);
        });
    };
    let sizes = format!("ref-sizes-{index}");
    html! {
        <details class="sub-panel">
            <summary>{lang.t("ขนาดและบทบาทของเรฟ", "Reference size and role")}{edit.0.options.guidance.reference_suffix(index)}</summary>
            <label class="field">
                {if image { lang.t("ขนาดภาพอ้างอิง", "Reference image size") } else { lang.t("ขนาดวิดีโออ้างอิง", "Reference video size") }}
                <input type="text" value={reference.size} list={sizes.clone()} maxlength="16" placeholder={if image {"Auto • match, max, 1280x720, 1mp"} else {"Auto • 0.5mp, 1mp"}} oninput={on_size}/>
                <datalist id={sizes}>
                    if image { <option value="match"/><option value="max"/><option value="1280x720"/> }
                    {for ["0.25mp","0.5mp","1mp","2mp","4mp"].into_iter().map(|size|html!{<option value={size}/>})}
                </datalist>
            </label>
            if edit.0.mode != Mode::Remake && !pinned {
                <label class="toggle-row">
                    <input type="checkbox" checked={reference.prompt_only} onchange={on_prompt}/>
                    {lang.t("ให้เรฟช่วยตีความพรอมต์เท่านั้น", "Use this reference only for prompt interpretation")}
                </label>
            }
            <small class="muted">{lang.t("ตัวเลือก match, max และการใช้เฉพาะพรอมต์ต้องใช้ Tela 0.5.20 ขึ้นไป", "Match, max and prompt-only require Tela 0.5.20 or newer.")}</small>
        </details>
    }
}

pub(super) fn audio_fields(edit: &Edit, lang: Lang) -> Html {
    let lock = edit.0.options.guidance.audio_lock;
    let toggle_edit = edit.clone();
    let toggle = move |e: Event| {
        let enabled = e.target_unchecked_into::<HtmlInputElement>().checked();
        change(&toggle_edit, move |s| {
            s.options.guidance.audio_lock = enabled.then(|| AudioLock {
                start_ms: 0,
                end_ms: audio_duration_ms(s),
            });
        });
    };
    let max = audio_duration_ms(&edit.0);
    html! {
        <div class="media-field">
            <label class="toggle-row">
                <input type="checkbox" checked={lock.is_some()} onchange={toggle}/>
                {lang.t("ล็อกเสียงต้นฉบับเฉพาะช่วง", "Lock a section of the original audio")}
            </label>
            if let Some(lock) = lock {
                <div class="pair-fields">
                    {audio_time(edit, lang.t("เริ่ม (ms)", "Start (ms)"), lock.start_ms, max, true)}
                    {audio_time(edit, lang.t("สิ้นสุด (ms)", "End (ms)"), lock.end_ms, max, false)}
                </div>
                if lock.start_ms >= lock.end_ms || lock.end_ms > max {
                    <small class="error-text">{lang.t("เลือกเวลาเริ่มก่อนเวลาสิ้นสุดและไม่เกินความยาววิดีโอ", "Start must be before end and both must fit the video.")}</small>
                } else {
                    <small class="muted">{lang.t("Tela จะสร้างเสียงใหม่ในช่วงอื่น", "Tela generates new audio outside this interval.")}</small>
                }
            }
        </div>
    }
}

fn audio_time(edit: &Edit, title: &str, value: u32, max: u32, first: bool) -> Html {
    let edit = edit.clone();
    number_field(
        title,
        "0",
        &max.to_string(),
        "1",
        Some(value),
        move |value| {
            change(&edit, move |spec| {
                if let Some(lock) = &mut spec.options.guidance.audio_lock {
                    if first {
                        lock.start_ms = value.unwrap_or(0);
                    } else {
                        lock.end_ms = value.unwrap_or(0);
                    }
                }
            });
        },
    )
}
