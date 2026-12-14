// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[derive(Properties, PartialEq)]
pub(super) struct ChatProps {
    pub episode: Id,
    /// The selected clips as (id, title).
    pub shots: Vec<(Id, String)>,
    pub lang: Lang,
}

/// Fix several clips at once: the request goes to GODO, the app's own agent, which reads the
/// clips, shows what it will change and saves after the person agrees. Outside agents (Claude
/// Code, Codex …) do the same through the CLI (propose_shot_edits / apply_shot_edits).
#[function_component(ShotChat)]
pub(super) fn shot_chat(props: &ChatProps) -> Html {
    let lang = props.lang;
    let instruction = use_state_eq(String::new);
    let sent = use_state_eq(|| false);
    let invalid = props.shots.is_empty() || props.shots.len() > MAX_EDIT_SHOTS;
    let send = {
        let (instruction, sent) = (instruction.clone(), sent.clone());
        let (episode, shots) = (props.episode, props.shots.clone());
        Callback::from(move |_: MouseEvent| {
            let text = instruction.trim().to_owned();
            if text.is_empty() {
                return;
            }
            let list = shots
                .iter()
                .map(|(id, title)| format!("\"{title}\" (#{id})"))
                .collect::<Vec<_>>()
                .join(", ");
            crate::web::godo::ask(format!(
                "{} #{episode}: {list}\n{text}\n{}",
                lang.t("แก้หลายคลิปพร้อมกันในตอน", "Edit these clips together in episode"),
                lang.t("ให้แสดงว่าจะเปลี่ยนอะไรในแต่ละคลิปก่อน แล้วบันทึกเมื่อฉันตกลง", "Show me what changes in each clip first, and save when I agree."),
            ));
            instruction.set(String::new());
            sent.set(true);
        })
    };
    html! {
        <details class="panel planner-advanced">
            <summary>{lang.t("ให้ GODO แก้หลายคลิป","Ask GODO to edit the selected clips")}</summary>
            <div class="fields">
                <p class="muted">{lang.t("เลือกคลิป 1–32 คลิป พิมพ์สิ่งที่อยากแก้ แล้วกดส่ง GODO จะเปิดขึ้นมา บอกว่าจะเปลี่ยนอะไรในแต่ละคลิป และบันทึกเมื่อคุณตกลง เทคเดิมยังอยู่ ยังไม่ส่งเรนเดอร์",
                    "Select 1–32 clips, type what to change and send. GODO opens, says what it will change in each clip and saves when you agree. Existing takes stay; nothing is queued.")}</p>
                <label class="field">{format!("{} · {} {}", lang.t("สิ่งที่อยากแก้","What to change"), props.shots.len(), lang.t("คลิปที่เลือก","clips selected"))}
                    <textarea rows="3" maxlength="2000" value={(*instruction).clone()} disabled={invalid}
                        oninput={{let instruction = instruction.clone(); move |e: InputEvent| instruction.set(e.target_unchecked_into::<web_sys::HtmlTextAreaElement>().value())}}
                        placeholder={lang.t("ตัวอย่าง ปรับสองคลิปแรกเป็นภาพกว้าง คงบทพูดเดิม","Example: Make the first two clips wide shots. Keep the dialogue.")}/>
                </label>
                <div class="toolbar">
                    <button type="button" class="primary" disabled={invalid || instruction.trim().is_empty()} onclick={send}>
                        <img src="godo.png" alt="" style="width:18px;height:18px;border-radius:50%;vertical-align:-4px;margin-right:6px"/>
                        {lang.t("ส่งให้ GODO","Send to GODO")}
                    </button>
                </div>
                if *sent {
                    <small role="status">{lang.t("ส่งแล้ว ดูคำตอบในหน้าต่าง GODO","Sent. GODO answers in its window.")}</small>
                }
            </div>
        </details>
    }
}
