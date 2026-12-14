// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The round Help button at the top right of the Studio, the Timeline and Fine-tune: what each
//! part of the page does, and how to grade colour today (through GODO or an agent on the CLI).

use super::i18n::Lang;
use yew::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum HelpTopic {
    Studio,
    Timeline,
    FineTune,
    Models,
}

#[derive(Properties, PartialEq)]
pub struct HelpProps {
    pub topic: HelpTopic,
    pub lang: Lang,
}

fn items(topic: HelpTopic, lang: Lang) -> Vec<(&'static str, &'static str)> {
    let t = |th: &'static str, en: &'static str| lang.t(th, en);
    match topic {
        HelpTopic::Studio => vec![
            (t("สตูดิโองานอิสระ", "Standalone studio"), t(
                "สร้างคลิปหรือภาพทีละงานโดยไม่ต้องมีโปรเจ้ค ผลงานเก็บในโฟลเดอร์ผลงาน (📁)",
                "Make one clip or picture at a time without a project; results go to the results folder (📁).")),
            (t("โหมด", "Mode"), t(
                "วิดีโอจากข้อความ / ภาพแรก / ภาพแรก-ท้าย / ภาพอ้างอิง, ภาพนิ่ง, แก้ภาพ, ขยายภาพ (RelayVSR) และเปลี่ยนตัวละคร",
                "Video from text, a first frame, first and last frames or references; pictures, picture edits, upscale (RelayVSR) and character swap.")),
            (t("โมเดลหลัก", "Main model"), t(
                "อัตโนมัติ = 10ErosMax Turbo v1.0 (ถ้าติดตั้ง) พร้อมค่าที่โมเดลนี้ต้องการ (8 สเต็ป Euler) เลือกโมเดลอื่นเองได้",
                "Auto = 10ErosMax Turbo v1.0 when installed, with its own settings (8 Euler steps). You can pick another model.")),
            (t("ส่วนเสริม", "Extras"), t(
                "ภาพอ้างอิง พารามิเตอร์ LoRA ค่าที่บันทึกไว้ คลังโมเดล และปุ่มคืนหน่วยความจำการ์ดจอ",
                "References, parameters, LoRAs, saved settings, the model library and Release GPU memory.")),
        ],
        HelpTopic::Timeline => vec![
            (t("บอร์ดฉากและช็อต", "Scenes and shots"), t(
                "แต่ละการ์ดคือช็อต 1 คลิป ระหว่างการ์ด ✂ = ตัดชน ↪ = ต่อจากเฟรมท้ายของช็อตก่อน",
                "Each card is one clip. Between cards: ✂ hard cut, ↪ continues from the previous shot's last frame.")),
            (t("เทค", "Takes"), t(
                "ช็อตหนึ่งมีได้หลายเทค กดเทคเพื่อดู แล้วกด In episode เพื่อใช้เทคนั้นในตอน หรือ Approve เมื่อผ่าน",
                "A shot can have many takes: pick one to watch, In episode to use it, Approve when it passes.")),
            (t("แก้ช็อต (ซ้าย)", "Edit a shot (left)"), t(
                "พรอมต์ โมเดลหลัก ขนาด ความยาว เสียง (Voices + lip-sync) Frames Refs Advanced แล้วกด Save และ New take",
                "Prompt, main model, size, length, sound (Voices + lip-sync), Frames, Refs, Advanced; then Save and New take.")),
            (t("แก้เทค (ขวา)", "Fix a take (right)"), t(
                "A/B เทียบเทค · Upscale · Frame rate · Check clip ตรวจภาพ · FaceFix แก้หน้า · Send to GODO พิมพ์สิ่งที่ต้องแก้",
                "A/B compare, Upscale, Frame rate, Check clip, FaceFix, and Send to GODO with what to fix.")),
            (t("เรนเดอร์", "Rendering"), t(
                "Render missing เรนเดอร์ช็อตที่ยังไม่มีเทคใช้ได้ · Batch เลือกหลายช็อต · Hunt ล่าซีดใหม่ให้ช็อตที่ไม่ผ่าน",
                "Render missing renders shots without a usable take; Batch picks several; Hunt tries new seeds on a failed shot.")),
            (t("ตัดต่อ (MP4)", "Edit (MP4)"), t(
                "ต่อเทคที่เลือกตามลำดับ ตัดช่วงภาพนิ่งหัว-ท้าย (ไม่เกิน 0.5 วิ ไม่ตัดตอนพูด) และ dissolve 4 เฟรมที่ช็อตต่อเนื่อง",
                "Joins the chosen takes in order, trims still heads and tails (at most 0.5 s, never over speech) and dissolves 4 frames where a shot continues.")),
        ],
        HelpTopic::FineTune => {
            let mut list = vec![(t("ปรับแต่งละเอียด", "Fine-tune"), t(
                "สตูดิโอเดียวกับหน้าสตูดิโออิสระ แต่ผลงานเก็บไว้ในตอนนี้ ใช้ลองพรอมต์ โมเดล หรือภาพอ้างอิงก่อนใส่ในช็อต",
                "The same studio as the standalone one, but results stay in this episode: try prompts, models or references before they go into a shot."))];
            list.extend(items(HelpTopic::Studio, lang).into_iter().skip(1));
            list
        }
        HelpTopic::Models => vec![
            (t("ดูว่าโมเดลคืออะไร", "What a model is"), t(
                "กดที่ชื่อโมเดลในรายการ จะมีคำอธิบายขึ้นใต้ชื่อ: ใช้ทำอะไร รุ่น INT8 / INT4 / NVFP4 ต่างกันยังไง ชื่อไฟล์ ขนาด ใบอนุญาต และลิงก์หน้าต้นทาง กดชื่อเดิมอีกครั้งเพื่อปิด",
                "Click a model's name in the list: a note opens under it with what it is for, how its INT8 / INT4 / NVFP4 builds differ, the file name, size, licence and a link to its source page. Click the name again to close it.")),
            (t("ติดตั้ง", "Install"), t(
                "ติ๊กตัวที่ต้องการแล้วกด ถัดไป แอปโหลดทีละตัวจากต้นทางและตรวจ SHA-256 ป้าย ค่าเริ่มต้น = ที่แอปใช้ปกติ (ติ๊กไว้ให้แล้ว) เลือกเอง = ไม่บังคับ ติดตั้งเอง = แอปโหลดให้ไม่ได้ กดชื่อเพื่อดูวิธี",
                "Tick what you want and press Next: the app downloads each one from its source and checks its SHA-256. Default = what the app normally uses (already ticked), Optional = your choice, By hand = the app cannot download it; click its name to see how.")),
            (t("ปุ่มหมวด", "Category buttons"), t(
                "ปุ่มด้านบน (วิดีโอ/ภาพ, VAE, เสียง …) แสดงเฉพาะหมวดนั้น ตัวเลข 4/10 = ติดตั้งแล้ว 4 จาก 10 และ +1 = ติ๊กรอโหลด",
                "The buttons at the top (Video / image, VAE, Sound …) show one category. 4/10 means 4 of 10 installed; +1 means one is ticked to download.")),
            (t("📁 และ ลบ", "📁 and Remove"), t(
                "ตัวที่ติดตั้งแล้วมี 📁 เปิดโฟลเดอร์ของไฟล์ และ ลบ ย้ายไฟล์ไปถังรีไซเคิลของ Windows (กู้คืนได้) ⟳ สแกนใหม่ ตรวจโฟลเดอร์อีกครั้งหลังวางไฟล์เอง",
                "Installed items have 📁 to open their folder and Remove to move the file to the Windows Recycle Bin (it can be restored). ⟳ Rescan checks the folder again after you copy files in yourself.")),
            (t("อยู่ในหน่วยความจำตอนนี้", "In memory now"), t(
                "โมเดลที่โหลดค้างอยู่และ VRAM / RAM ที่ใช้ ถ้าค้างหรือช้าผิดปกติ กด ⟲ VRAM ที่แถบบน (ปิดโมเดลที่พักไว้) หรือ ⟲ VRAM+RAM (หยุดงานที่ค้างและปิดโมเดลทุกตัวของแอป)",
                "The models held in memory and the VRAM / RAM they use. If something hangs or is unusually slow, press ⟲ VRAM in the top bar (closes the models kept warm) or ⟲ VRAM+RAM (stops stuck jobs and closes every model of the app).")),
        ],
    }
}

#[function_component(HelpButton)]
pub fn help_button(props: &HelpProps) -> Html {
    let lang = props.lang;
    html! {
        <details class="help-fab">
            <summary aria-label={lang.t("วิธีใช้หน้านี้", "How to use this page")} title={lang.t("วิธีใช้หน้านี้", "How to use this page")}>{"?"}</summary>
            <div class="help-pop" role="dialog">
                <dl>
                    {for items(props.topic, lang).into_iter().map(|(title, text)| html! {<>
                        <dt>{title}</dt><dd>{text}</dd>
                    </>})}
                    if props.topic != HelpTopic::Models {
                    <dt>{lang.t("เกรดสี", "Colour grade")}</dt>
                    <dd>{lang.t(
                        "ตอนนี้ยังไม่มีปุ่มเกรดสีบนหน้าจอ เวลาสั่ง GODO ตัดต่อหรือ export ตอน แอปจะเกรดแบบ Half Korean (kdrama-half) ให้อัตโนมัติ ถ้าอยากได้ลุคอื่นหรือไม่เกรด ให้สั่ง GODO เช่น \"export ตอนนี้แบบไม่เกรดสี\" หรือ \"เกรดเต็มแบบเกาหลี\" หรือให้เอเจนต์ช่วย (Claude Code, Codex, Antigravity) ผ่าน CLI: load_timeline → แก้ grade เป็น kdrama / kdrama-half / none → save_timeline → export_timeline",
                        "There is no grade button on screen yet. When GODO edits or exports an episode the app grades it Half Korean (kdrama-half) by itself. For another look or none, ask GODO (\"export this episode without a grade\", \"full Korean grade\") or have an agent (Claude Code, Codex, Antigravity) do it on the CLI: load_timeline → set grade to kdrama, kdrama-half or none → save_timeline → export_timeline."
                    )}</dd>
                    }
                </dl>
            </div>
        </details>
    }
}
