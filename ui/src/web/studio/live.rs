// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! The frame Tela shows while it renders: a small picture in the corner of the stage that
//! grows to the whole stage, or to the whole screen, on request.

use super::*;

#[derive(Clone, PartialEq, Properties)]
pub(super) struct LiveProps {
    pub lang: Lang,
    /// A PNG data URL, or None while Tela has not drawn a frame yet.
    pub image: Option<String>,
    pub step: Option<u32>,
    pub steps: Option<u32>,
}

#[function_component(LivePreview)]
pub(super) fn live_preview(props: &LiveProps) -> Html {
    let lang = props.lang;
    let expanded = use_state(|| false);
    let frame = use_node_ref();
    let toggle = {
        let expanded = expanded.clone();
        Callback::from(move |_: MouseEvent| expanded.set(!*expanded))
    };
    let keys = {
        let expanded = expanded.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Escape" && *expanded {
                expanded.set(false);
            }
        })
    };
    let fullscreen = {
        let frame = frame.clone();
        Callback::from(move |_: MouseEvent| {
            if let Some(frame) = frame.cast::<Element>() {
                let _ = frame.request_fullscreen();
            }
        })
    };
    let progress = match (props.step, props.steps) {
        (Some(step), Some(steps)) => format!("{} {step}/{steps}", lang.t("ขั้น", "step")),
        _ => lang.t("กำลังเริ่ม", "starting").to_owned(),
    };
    let grow = if *expanded {
        lang.t("ย่อพรีวิว", "Shrink preview")
    } else {
        lang.t("ขยายพรีวิว", "Enlarge preview")
    };
    html! {
        <div ref={frame} class={classes!("live-pip", (*expanded).then_some("expanded"))} onkeydown={keys}
            role="region" aria-label={lang.t("พรีวิวสดจาก Tela", "Live preview from Tela")}>
            <div class="live-pip-bar">
                <span class="live-dot" aria-hidden="true"></span>
                <span class="live-pip-label" aria-live="polite" title={format!("LIVE · {progress}")}>{progress}</span>
                <button type="button" class="small" onclick={toggle.clone()} aria-pressed={expanded.to_string()} title={grow}>
                    {if *expanded {"⤡"} else {"⤢"}}
                </button>
                <button type="button" class="small" onclick={fullscreen} title={lang.t("เต็มจอ", "Full screen")}>{"⛶"}</button>
            </div>
            <button type="button" class="live-pip-picture" onclick={toggle} title={grow}>
                {if let Some(image) = &props.image {
                    html! {<img src={image.clone()} alt={lang.t("ภาพร่างระหว่างเรนเดอร์จาก Tela", "Intermediate frame from Tela")}/>}
                } else {
                    html! {<span class="live-pip-wait">{lang.t("รอภาพแรกจาก Tela…", "Waiting for Tela's first frame…")}</span>}
                }}
            </button>
        </div>
    }
}
