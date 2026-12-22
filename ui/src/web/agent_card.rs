// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! One message to paste into the person's own agent: it reads the guide in the program folder,
//! fetches what is missing, tunes the app to this PC and makes the clip.

use super::folders::open_folder;
use super::i18n::Lang;
use super::*;

#[derive(Properties, PartialEq)]
pub struct Props {
    pub lang: Lang,
    pub guide: Option<String>,
}

#[function_component(AgentCard)]
pub fn agent_card(props: &Props) -> Html {
    let lang = props.lang;
    let copied = use_state(|| false);
    let Some(guide) = props.guide.as_ref() else {
        return Html::default();
    };
    let message = match lang {
        Lang::Th => format!("อ่านไฟล์ \"{guide}\" แล้วทำตามนั้น ช่วยเช็กเครื่อง เตรียมของที่ขาดให้ครบ แล้วพาฉันทำวิดีโอคลิปแรก"),
        Lang::En => format!("Read the file \"{guide}\" and follow it. Check this PC, get what is missing, then help me make my first video clip."),
    };
    let copy = {
        let message = message.clone();
        let copied = copied.clone();
        Callback::from(move |_: MouseEvent| {
            if let Some(window) = web_sys::window() {
                let _ = window.navigator().clipboard().write_text(&message);
                copied.set(true);
            }
        })
    };
    html! {
        <section class="panel fields agent-card">
            <h3>{lang.t("ให้เอเจนต์ทำให้ ไม่ต้องตั้งค่าเอง", "Let your agent do the setup")}</h3>
            <p class="muted">{lang.t(
                "คัดลอกข้อความนี้ไปวางใน OpenCode หรือเอเจนต์ที่เปิดไฟล์ในเครื่องได้ เอเจนต์จะเช็กเครื่อง บอกว่าต้องโหลดอะไร แล้วทำคลิปให้",
                "Paste this into OpenCode, or any agent that can open files on this PC. It checks the PC, tells you what to download and makes the clip.")}</p>
            <code class="agent-message">{message}</code>
            <div class="toolbar">
                <button type="button" class="primary" onclick={copy}>
                    {if *copied { lang.t("คัดลอกแล้ว ✓", "Copied ✓") } else { lang.t("คัดลอกข้อความ", "Copy message") }}</button>
                <button type="button" onclick={open_folder("program", None)}>{lang.t("เปิดโฟลเดอร์โปรแกรม", "Open program folder")}</button>
            </div>
        </section>
    }
}
