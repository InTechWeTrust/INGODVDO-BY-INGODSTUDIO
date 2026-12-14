// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

#[cfg(target_arch = "wasm32")]
pub(super) use view::{indicator, mode, selector, studio};

#[cfg(target_arch = "wasm32")]
mod view {
    use super::super::*;

    const MODES: [StandbyMode; 3] = [StandbyMode::Auto, StandbyMode::On, StandbyMode::Off];

    pub(crate) fn mode(value: &str) -> Option<StandbyMode> {
        MODES.into_iter().find(|m| m.as_str() == value)
    }

    fn hint(lang: Lang, mode: StandbyMode) -> &'static str {
        match mode {
            StandbyMode::Auto => lang.t(
                "หลังเรนเดอร์งานที่รองรับ จะคืนหน่วยความจำเมื่อคิวว่างครบ 30 วินาที",
                "After a compatible render, release the model once the queue has been idle for 30 seconds.",
            ),
            StandbyMode::On => lang.t(
                "เก็บโมเดลหลังเรนเดอร์งานที่รองรับ จนกว่าจะสั่งคืนหรือมีงานอื่นต้องใช้ GPU",
                "Keep the model after a compatible render until released or another operation needs the GPU.",
            ),
            StandbyMode::Off => lang.t(
                "คืนโมเดลที่ว่างทันที หากกำลังเรนเดอร์จะคืนเมื่องานปัจจุบันจบ",
                "Release idle models immediately. A running render finishes before its model is released.",
            ),
        }
    }

    pub(crate) fn selector(
        lang: Lang,
        current: StandbyMode,
        changed: Callback<StandbyMode>,
        studio: bool,
    ) -> Html {
        let onchange = Callback::from(move |event: Event| {
            let element = event.target_unchecked_into::<HtmlSelectElement>();
            let next = mode(&element.value());
            // Studio shows the committed mode even when a save is rejected.
            if studio {
                element.set_value(current.as_str());
            }
            if let Some(value) = next.filter(|value| *value != current) {
                changed.emit(value);
            }
        });
        html! {
            <div class="standby-selector">
                <label>
                    <strong>{"Model Standby"}</strong>
                    <select key={current.as_str()} name="model_standby" {onchange}>
                        {for MODES.into_iter().map(|m| html!{
                            <option value={m.as_str()} selected={m==current}>{m.label()}</option>
                        })}
                    </select>
                </label>
                <small>{hint(lang,current)}</small>
            </div>
        }
    }

    fn save_mode(fire: &Fire) -> Callback<StandbyMode> {
        let fire = fire.clone();
        Callback::from(move |value: StandbyMode| {
            fire.emit(Action::new("set_model_standby", json!({"mode":value})));
        })
    }

    pub(crate) fn studio(lang: Lang, current: StandbyMode, supported: bool, fire: &Fire) -> Html {
        let save = save_mode(fire);
        html! {
            <div class="standby-studio">
                {selector(lang,current,save,true)}
                <small>{lang.t("เปลี่ยนทันทีทั้งแอป","Changes apply across the app immediately.")}</small>
                if !supported && current != StandbyMode::Off {
                    <small>{lang.t(
                        "งานนี้ต้องโหลดโมเดลแยก การตั้งค่าส่วนกลางยังมีผลกับงานอื่นที่รองรับ",
                        "This job loads separately. Other compatible jobs still use this setting.",
                    )}</small>
                }
            </div>
        }
    }

    fn quick_modes(lang: Lang, policy: StandbyMode, saving: bool, fire: &Fire) -> Html {
        let save = save_mode(fire);
        html! {
            <div class="standby-quick" role="group" aria-label="Model Standby" aria-busy={saving.to_string()}>
                <strong>{"Model Standby"}</strong>
                <div class="segments">
                    {for MODES.into_iter().map(|value| {
                        let save = save.clone();
                        let active = value == policy;
                        let onclick = Callback::from(move |_| {
                            if !active && !saving {
                                save.emit(value);
                            }
                        });
                        html! {
                            <button type="button" key={value.as_str()} {onclick} disabled={saving}
                                aria-pressed={active.to_string()} title={hint(lang,value)}>
                                {value.label()}
                            </button>
                        }
                    })}
                </div>
            </div>
        }
    }

    pub(crate) fn indicator(
        status: Option<&RuntimeStatus>,
        lang: Lang,
        saved: Option<StandbyMode>,
        saving: bool,
        fire: &Fire,
    ) -> Html {
        let Some(policy) = saved else {
            return html! {<span class="muted">{"Model Standby · …"}</span>};
        };
        let Some(status) = status else {
            return quick_modes(lang, policy, saving, fire);
        };
        let gpu_total = status
            .devices
            .iter()
            .find(|d| d.enabled)
            .or(status.devices.first())
            .map_or(0, |d| d.total_mib);
        let ram_total = status.ram_mib.map_or(0, |(_, total)| total);
        html! {
            <div class="standby-strip">
                {quick_modes(lang,policy,saving,fire)}
                <super::super::models_page::ModelsTicker {lang} models={status.loaded_models.clone()}
                    {gpu_total} {ram_total} hint={hint(lang,policy)} fire={fire.clone()}
                    modes={quick_modes(lang,policy,saving,fire)}/>
            </div>
        }
    }
}
