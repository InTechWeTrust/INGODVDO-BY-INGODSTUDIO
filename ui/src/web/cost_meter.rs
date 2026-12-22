// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The memory budget of the clip being edited, in tokens, with one-click fixes when it is over.

use super::*;
use gloo_timers::callback::Timeout;
use ingod_contracts::cost::{CostEstimate, MIN_SECONDS, Overflow, short_tokens};

#[derive(Properties, PartialEq)]
pub struct CostProps {
    pub lang: Lang,
    pub spec: RenderSpec,
    /// Applies a fix: seconds, width, height.
    #[prop_or_default]
    pub apply: Option<Callback<(u16, u16, u16)>>,
}

fn gib(mib: u64) -> String {
    format!("{:.0} GiB", mib as f64 / 1024.0)
}

#[function_component(CostMeter)]
pub fn cost_meter(props: &CostProps) -> Html {
    let lang = props.lang;
    let cost = use_state(|| None::<Result<CostEstimate, String>>);
    {
        let cost = cost.clone();
        use_effect_with(props.spec.clone(), move |spec| {
            let spec = spec.clone();
            // Ask once typing settles.
            let timer = Timeout::new(350, move || {
                spawn_local(async move {
                    cost.set(Some(invoke("clip_cost", json!({"spec": spec})).await));
                });
            });
            move || drop(timer)
        });
    }
    let Some(result) = &*cost else {
        return Html::default();
    };
    let estimate = match result {
        Ok(estimate) => estimate,
        Err(error) => {
            return html! {<small class="cost-meter muted" title={error.clone()}>{lang.t("หน่วยความจำ —","Memory —")}</small>};
        }
    };
    let spec = &props.spec;
    let used = if estimate.capacity == 0 {
        100.0
    } else {
        (estimate.tokens as f64 / estimate.capacity as f64 * 100.0).min(100.0)
    };
    let over = estimate.over;
    let fix = |label: String, seconds: u16, width: u16, height: u16| {
        props.apply.clone().map_or_else(Html::default, |apply| {
            html! {<button type="button" class="compact" onclick={move |_| apply.emit((seconds, width, height))}>{label}</button>}
        })
    };
    html! {
        // One small line: used / room. The memory details show on hover.
        <div class="cost-meter" data-over={over.is_some().to_string()} role="status"
            title={format!(
                "{} · VRAM {} · RAM {} / {} · {} {}",
                lang.t("งบหน่วยความจำ","Memory budget"),
                gib(estimate.vram_budget_mib), gib(estimate.ram_need_mib), gib(estimate.ram_budget_mib),
                lang.t("โมเดล","models"), gib(estimate.weights_mib),
            )}>
            <small class="cost-head">{lang.t("หน่วยความจำ ","Memory ")}<b>{format!("{}/{}", short_tokens(estimate.tokens), short_tokens(estimate.capacity))}</b></small>
            <div class="cost-bar" aria-hidden="true"><span style={format!("width:{used:.1}%")}></span></div>
            if over.is_none() && estimate.from_disk_mib > 0 {
                <small class="muted">{format!("{} {} {}",
                    lang.t("เรนเดอร์ได้ · อ่านโมเดลจากดิสก์","Renders fine · reads"),
                    gib(estimate.from_disk_mib),
                    lang.t("ระหว่างทำ จึงช้าลง เก็บโมเดลไว้ใน SSD","of models from the disk as it goes, so it is slower; keep them on an SSD"))}</small>
            }
            if let Some(over) = over {
                <p class="cost-warning">
                    {match over {
                        Overflow::Vram => lang.t("เกินงบ VRAM","Over the VRAM budget"),
                        Overflow::Ram => lang.t("RAM ไม่พอเรนเดอร์","Not enough RAM to render"),
                    }}
                    {" · "}
                    {if estimate.fixed_length {
                        lang.t("งานนี้ลดความยาวไม่ได้ เพิ่มงบในตั้งค่า","This job cannot be shortened; raise the budget in Settings").to_string()
                    } else {
                        match (estimate.max_seconds, estimate.fitted) {
                            (Some(max), _) => format!("{} {}×{} {} {max} {} · {}",
                                lang.t("ที่","At"), spec.width, spec.height, lang.t("ใส่ได้ยาวสุด","fits up to"), lang.t("วิ","s"),
                                lang.t("ถ้าสั่งเจนเลย คิวจะลดความยาวให้เอง","rendered as is, the queue shortens it")),
                            (None, Some((s, w, h))) => format!("{} {MIN_SECONDS} {} · {} {s} {} {w}×{h}",
                                lang.t("ไม่พอแม้","Not even"), lang.t("วิ","s"),
                                lang.t("ถ้าสั่งเจนเลย คิวจะทำ","rendered as is, the queue makes"), lang.t("วิ ที่","s at")),
                            (None, None) => lang.t("โมเดลนี้ไม่พอแม้ 3 วิที่ 480P เพิ่มงบในตั้งค่าหรือเลือกโมเดลเล็กลง","Even 3 s at 480P does not fit this model; raise the budget or choose a smaller model").to_string(),
                        }
                    }}
                </p>
                <div class="toolbar compact">
                    if let Some(max) = estimate.max_seconds {
                        {fix(format!("{} {max} {}", lang.t("ใช้","Use"), lang.t("วิ","s")), max, spec.width, spec.height)}
                    }
                    if let Some((s, w, h)) = estimate.fitted.filter(|f| (f.1, f.2) != (spec.width, spec.height)) {
                        {fix(format!("{} {w}×{h} · {s} {}", lang.t("ใช้","Use"), lang.t("วิ","s")), s, w, h)}
                    }
                </div>
            }
        </div>
    }
}
