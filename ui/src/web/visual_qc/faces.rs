// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The FaceFix button: a small confirm panel (which face), then a new take made by the custom Tela
//! FaceFix (after PixelAI Labs' H3 FaceFix; Tela's own face fix if that fails).

use super::*;

#[derive(Properties, PartialEq)]
pub(super) struct FaceCheckProps {
    pub context: VisualCheckProps,
    pub scanning: bool,
}

#[function_component(FaceCheck)]
pub(super) fn face_check(props: &FaceCheckProps) -> Html {
    let context = &props.context;
    let lang = context.lang;
    let take = context.take;
    let open = use_state_eq(|| false);
    let pick = use_state_eq(|| "largest".to_owned());
    let state = use_state(|| None::<Result<String, String>>);
    let busy = use_state_eq(|| false);
    let submit = {
        let (open, pick, state, busy) = (open.clone(), pick.clone(), state.clone(), busy.clone());
        Callback::from(move |_: MouseEvent| {
            if *busy {
                return;
            }
            busy.set(true);
            let (open, pick, state, busy) = (open.clone(), (*pick).clone(), state.clone(), busy.clone());
            spawn_local(async move {
                let result = invoke::<Value>(
                    "enqueue_derived",
                    json!({"take": take, "mode": "face_fix", "mask": null, "scale": null, "pick": pick}),
                )
                .await;
                state.set(Some(result.map(|_| String::new())));
                busy.set(false);
                open.set(false);
            });
        })
    };
    let choose = {
        let pick = pick.clone();
        Callback::from(move |event: Event| pick.set(event.target_unchecked_into::<HtmlSelectElement>().value()))
    };
    html! {
        <section class="face-check">
            <button type="button" class="small" disabled={props.scanning || *busy} aria-expanded={open.to_string()}
                onclick={let open = open.clone(); move |_| open.set(!*open)}
                title={lang.t(
                    "ซ่อมหน้าเป็นเทคใหม่ด้วย FaceFix ของ Tela custom (ตามแบบ PixelAI H3 FaceFix: ตามหน้าทั้งคลิป ซูมแล้ววาดใหม่จากภาพอ้างอิงแรกของคลิป) ถ้าไม่สำเร็จจะใช้ FaceFix ของ Tela เอง",
                    "Repairs the face into a new take with the custom Tela FaceFix (after PixelAI's H3 FaceFix: tracks the face, zooms and redraws it from the clip's first picture reference); Tela's own face fix if that fails")}>
                {"🙂 FaceFix"}
            </button>
            if *open {
                <div class="tl-confirm" role="dialog" aria-label={lang.t("ยืนยัน FaceFix", "Confirm FaceFix")}>
                    <b>{lang.t("ซ่อมหน้า เป็นเทคใหม่?", "Repair the face into a new take?")}</b>
                    <label class="field">{lang.t("หน้าที่จะซ่อม", "Face to repair")}
                        <select onchange={choose}>
                            <option value="largest" selected={*pick == "largest"}>{lang.t("หน้าที่ใหญ่สุดในคลิป", "The largest face")}</option>
                            <option value="smallest" selected={*pick == "smallest"}>{lang.t("หน้าที่เล็กสุดในคลิป", "The smallest face")}</option>
                        </select>
                    </label>
                    <small>{lang.t("ใช้ภาพอ้างอิงแรกของคลิปเป็นหน้าต้นแบบ · ใช้การ์ดจอ เข้าคิวเหมือนการเรนเดอร์ · เทคเดิมยังอยู่",
                        "Uses the clip's first picture reference as the face · runs on the GPU in the queue · this take stays")}</small>
                    <div class="tl-confirm-buttons">
                        <button type="button" class="small" onclick={let open = open.clone(); move |_| open.set(false)}>{lang.t("ยกเลิก", "Cancel")}</button>
                        <button type="button" class="primary small" disabled={*busy} onclick={submit}>{lang.t("ยืนยัน ซ่อมหน้า", "Repair")}</button>
                    </div>
                </div>
            }
            {match state.as_ref() {
                Some(Err(error)) => html! { <p class="error-text" role="alert">{error}</p> },
                Some(Ok(_)) => html! { <small class="muted" role="status">{lang.t("ส่ง FaceFix เข้าคิวแล้ว", "FaceFix queued")}</small> },
                None => Html::default(),
            }}
        </section>
    }
}
