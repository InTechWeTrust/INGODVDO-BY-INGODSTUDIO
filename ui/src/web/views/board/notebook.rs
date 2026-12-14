// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Episode options for Smart Audit and the seed / take hunt.

use super::*;
use ingod_contracts::{DEFAULT_HUNT_SEEDS, MAX_HUNT_SEEDS, MAX_HUNT_TAKES, seeds_for_take};

#[derive(Properties, PartialEq)]
pub(super) struct HuntProps {
    pub lang: Lang,
    pub fire: Fire,
    pub episode: Id,
    pub audit: bool,
    pub hunt: bool,
    pub seeds: u8,
    pub takes: u8,
}

/// Smart Audit on/off, hunting on/off and the most renders and prompt versions a clip may use.
#[function_component(HuntOptions)]
pub(super) fn hunt_options(props: &HuntProps) -> Html {
    let lang = props.lang;
    let seeds = use_state_eq(|| props.seeds);
    let takes = use_state_eq(|| props.takes);
    {
        let (seeds, takes) = (seeds.clone(), takes.clone());
        use_effect_with((props.seeds, props.takes), move |(s, t)| {
            seeds.set(*s);
            takes.set(*t);
        });
    }
    let (audit, hunt, episode) = (props.audit, props.hunt, props.episode);
    let toggle = |audit: bool, hunt: bool| {
        action(&props.fire, "episode_automation", json!({"episode":episode,"autoQc":audit,"repair":hunt}))
    };
    let valid = *takes >= 1 && *seeds >= *takes;
    let plan = (1..=*takes)
        .map(|take| {
            format!(
                "Take {take}: {} seed{}",
                seeds_for_take(*seeds, *takes, take),
                if take == 1 { "" } else { " · แก้พรอมต์ก่อน" }
            )
        })
        .collect::<Vec<_>>()
        .join(" → ");
    let number = |value: &UseStateHandle<u8>, max: u8| {
        let value = value.clone();
        Callback::from(move |e: InputEvent| {
            let raw = e.target_unchecked_into::<web_sys::HtmlInputElement>().value();
            if let Ok(n) = raw.trim().parse::<u8>() {
                value.set(n.clamp(1, max));
            }
        })
    };
    html! {
        <div class="hunt-options" title={format!("{} · {} {DEFAULT_HUNT_SEEDS} seed / 2 take", lang.t(
                "ล่า Seed ก่อน (พรอมต์เดิม seed ใหม่) ถ้ายังไม่ผ่านจึงแก้พรอมต์ตามปัญหาที่ Smart Audit พบแล้วล่า Take ถัดไป ครบแล้วเก็บเทคคะแนนสูงสุดไว้ให้คุณตัดสิน",
                "Seeds first (same prompt, new seed). If none passes, the prompt is fixed from what Smart Audit found and the next take is hunted. At the end the best-scoring take waits for your call."),
                lang.t("ค่าเริ่มต้น", "Default"))}>
            <div class="toolbar">
                <button type="button" aria-pressed={audit.to_string()} onclick={toggle(!audit, hunt && !audit)}>
                    {if audit {"Smart Audit · เปิด"} else {"Smart Audit · ปิด"}}
                </button>
                <button type="button" aria-pressed={hunt.to_string()} disabled={!audit} onclick={toggle(audit, !hunt)}>
                    {if hunt {lang.t("ล่า Seed / Take อัตโนมัติ · เปิด", "Seed / take hunt · on")} else {lang.t("ล่า Seed / Take อัตโนมัติ · ปิด", "Seed / take hunt · off")}}
                </button>
            </div>
            <div class="hunt-limits">
                <label class="field">{lang.t("เจนรวมสูงสุด (seed)", "Most renders (seeds)")}
                    <input type="number" min="1" max={MAX_HUNT_SEEDS.to_string()} value={seeds.to_string()} oninput={number(&seeds, MAX_HUNT_SEEDS)}/></label>
                <label class="field">{lang.t("แก้พรอมต์ได้สูงสุด (take)", "Most prompt versions (takes)")}
                    <input type="number" min="1" max={MAX_HUNT_TAKES.to_string()} value={takes.to_string()} oninput={number(&takes, MAX_HUNT_TAKES)}/></label>
                <button type="button" disabled={!valid || (*seeds == props.seeds && *takes == props.takes)}
                    onclick={action(&props.fire, "episode_automation", json!({"episode":episode,"autoQc":audit,"repair":hunt,"seeds":*seeds,"takes":*takes}))}>
                    {lang.t("บันทึก", "Save")}
                </button>
            </div>
            if valid {
                <small class="muted">{plan}</small>
            } else {
                <small class="error-text">{lang.t("จำนวน seed ต้องไม่น้อยกว่าจำนวน take", "Seeds must be at least the number of takes")}</small>
            }
        </div>
    }
}
