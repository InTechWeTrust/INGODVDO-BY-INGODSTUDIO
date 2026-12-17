// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use ingod_contracts::Upscaler;

pub(super) fn selector(lang: Lang, edit: &Edit) -> Html {
    let spec = &edit.0;
    let standalone = spec.mode.is_upscale();
    let active = spec.upscale_profile();
    let choices = Upscaler::ALL
        .into_iter()
        .filter(|choice| !standalone || spec.upscale_family() == Some(choice.family()));
    let update = edit.clone();
    let label = if standalone {
        lang.t("โมเดลขยายภาพ", "Upscaling model")
    } else {
        lang.t("ขยายผลหลังเรนเดอร์", "Upscale after rendering")
    };
    html! {
        <div class="sub-panel">
            <label class="field">
                {label}
                <select onchange={choose(move |value| {
                    let profile = Upscaler::ALL.into_iter().find(|p| p.title() == value);
                    change(&update, move |s| {
                        if profile.is_some() { s.options.latent = None; }
                        s.select_upscaler(profile);
                    });
                })}>
                    if !standalone {
                        <option value="" selected={active.is_none()}>{lang.t("ปิด", "Off")}</option>
                    }
                    {for choices.map(|item|html!{
                        <option value={item.title()} selected={active==Some(item)}>{item.title()}</option>
                    })}
                </select>
            </label>
            if active == Some(Upscaler::RelayX4) {
                <small class="muted">{lang.t("ต้องใช้ Tela 0.5.20 ขึ้นไป พร้อมโมเดลและ VAE สำหรับ ×4", "Requires Tela 0.5.20 or newer and matching ×4 model and VAE.")}</small>
            }
        </div>
    }
}
