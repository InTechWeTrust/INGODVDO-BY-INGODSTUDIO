// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use MemoryBudget as Budget;

pub(super) fn read_budget(data: &FormData) -> Budget {
    let ram_gib = number(data, "budget_ram", 0);
    match field(data, "budget_mode").as_str() {
        "compact" => Budget::Compact,
        "fixed" => Budget::Fixed {
            vram_gib: number(data, "budget_vram", 0),
            ram_gib,
        },
        "percent" => Budget::Percent {
            vram_percent: number(data, "budget_pct", 0),
            ram_gib,
        },
        _ => Budget::Auto,
    }
}

#[derive(Properties, PartialEq)]
pub(super) struct Props {
    pub lang: Lang,
    pub initial: Budget,
}

fn mode_name(policy: Budget) -> &'static str {
    match policy {
        Budget::Auto => "auto",
        Budget::Compact => "compact",
        Budget::Fixed { .. } => "fixed",
        Budget::Percent { .. } => "percent",
    }
}

#[function_component(BudgetPanel)]
pub(super) fn budget_panel(props: &Props) -> Html {
    let lang = props.lang;
    let mode = use_state_eq(|| mode_name(props.initial).to_owned());
    {
        let mode = mode.clone();
        use_effect_with(props.initial, move |initial| {
            mode.set(mode_name(*initial).to_owned())
        });
    }
    let choose = {
        let mode = mode.clone();
        Callback::from(move |e: Event| {
            mode.set(e.target_unchecked_into::<HtmlSelectElement>().value())
        })
    };
    html! {
        <section class="panel fields">
            <h3>{lang.t("งบหน่วยความจำของ Tela", "Tela memory budget")}</h3>
            <label class="field">{lang.t("โปรไฟล์ต่อ GPU", "Per-GPU profile")}
                <select name="budget_mode" onchange={choose}>
                    <option selected={*mode == "auto"} value="auto">{lang.t("อัตโนมัติ • ตามค่าในงาน", "Auto • use job settings")}</option>
                    <option selected={*mode == "compact"} value="compact">{lang.t("เครื่อง 8/16 GiB • จำกัด Tela ที่ 6/10 GiB", "8/16 GiB PC • cap Tela at 6/10 GiB")}</option>
                    <option selected={*mode == "fixed"} value="fixed">{lang.t("ระบุจำนวน GiB", "Fixed GiB")}</option>
                    <option selected={*mode == "percent"} value="percent">{lang.t("เปอร์เซ็นต์ VRAM", "VRAM percentage")}</option>
                </select>
            </label>
            {budget_fields(&mode, props.initial, lang)}
            <small class="muted">{lang.t("ใช้กับการสร้างสื่อ การขยาย และ Model Standby หากกำหนดงบในคลิปไว้ด้วย จะใช้ค่าที่ต่ำกว่า ปริมาณหน่วยความจำที่ใช้จริงขึ้นกับงาน", "Applies to generation, upscaling and Model Standby. The smaller of the profile and job budgets wins. Actual memory use depends on the workload.")}</small>
        </section>
    }
}

fn budget_fields(mode: &str, initial: Budget, lang: Lang) -> Html {
    let (vram, ram, percent) = match initial {
        Budget::Fixed { vram_gib, ram_gib } => (vram_gib, ram_gib, 75),
        Budget::Percent {
            vram_percent,
            ram_gib,
        } => (Budget::COMPACT_VRAM, ram_gib, vram_percent),
        _ => (Budget::COMPACT_VRAM, Budget::COMPACT_RAM, 75),
    };
    match mode {
        "compact" => html! {
            <small>{format!("{} · VRAM {} GiB / RAM {} GiB", lang.t("งบที่ส่งให้ Tela", "Budget sent to Tela"), Budget::COMPACT_VRAM, Budget::COMPACT_RAM)}</small>
        },
        "fixed" | "percent" => html! {
            <>
                if mode == "fixed" {
                    {limit_field("budget_vram", "VRAM (GiB)", vram, Budget::MIN_VRAM, Budget::MAX_VRAM)}
                } else {
                    {limit_field("budget_pct", "VRAM (%)", u16::from(percent), 1, 100)}
                    <small>{lang.t("ปัดลงเป็น GiB เต็มตามการ์ดที่ใช้ ต้องได้อย่างน้อย 3 และจำกัดไม่เกิน 32 GiB", "Rounded down per device to whole GiB. Requires at least 3 GiB and caps at 32 GiB.")}</small>
                }
                {limit_field("budget_ram", "RAM (GiB)", ram, Budget::MIN_RAM, Budget::MAX_RAM)}
            </>
        },
        _ => Html::default(),
    }
}

fn limit_field(name: &'static str, title: &'static str, value: u16, min: u16, max: u16) -> Html {
    html! {
        <label key={name} class="field">{title}
            <input type="number" {name} min={min.to_string()} max={max.to_string()}
                step="1" required=true ~defaultValue={value.to_string()} />
        </label>
    }
}
