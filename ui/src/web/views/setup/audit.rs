// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Smart Audit settings: weight of each part, the pass score, the critical minimum, frames, the
//! judge model and lip-sync for new clips.

use super::*;
use ingod_contracts::{AuditPart, AuditSettings};

pub(crate) fn part_name(part: AuditPart, lang: Lang) -> &'static str {
    match part {
        AuditPart::Technical => lang.t("ไฟล์และเทคนิค", "File and technical"),
        AuditPart::Picture => lang.t("ความสะอาดของภาพ", "Clean picture"),
        AuditPart::Identity => lang.t("ตัวละครตรงคน", "Right people"),
        AuditPart::Blocking => lang.t("จำนวนและตำแหน่งคน", "Head count and positions"),
        AuditPart::Wardrobe => lang.t("เสื้อผ้า ผม แต่งหน้า", "Wardrobe, hair, make-up"),
        AuditPart::Place => lang.t("สถานที่ ของประกอบ แสง", "Place, props, light"),
        AuditPart::Continuity => lang.t("ต่อเนื่องจากช็อตก่อน", "Follows the previous shot"),
        AuditPart::Motion => lang.t("การแสดงและกล้อง", "Action and camera"),
        AuditPart::Sound => lang.t("เสียงและลิปซิงก์", "Sound and lip-sync"),
    }
}

pub(super) fn read_audit(data: &FormData) -> AuditSettings {
    let read = |name: &str, fallback: u8| field(data, name).trim().parse::<u8>().unwrap_or(fallback);
    let defaults = AuditSettings::default();
    AuditSettings {
        weights: AuditPart::ALL
            .into_iter()
            .map(|part| (part, read(&format!("audit_{}", part.as_str()), part.default_weight())))
            .collect(),
        pass_score: read("audit_pass", defaults.pass_score),
        critical_min: read("audit_critical", defaults.critical_min),
        frames: read("audit_frames", defaults.frames),
        model: field(data, "audit_model").trim().to_owned(),
        lipsync: data.has("audit_lipsync"),
    }
}

#[derive(Properties, PartialEq)]
pub(super) struct Props {
    pub lang: Lang,
    pub initial: AuditSettings,
}

#[function_component(AuditPanel)]
pub(super) fn audit_panel(props: &Props) -> Html {
    let lang = props.lang;
    let audit = &props.initial;
    let total: u32 = AuditPart::ALL.iter().map(|p| u32::from(audit.weight(*p))).sum();
    html! {
        <details class="panel settings-detail">
            <summary>{"Smart Audit"}</summary>
            <div class="fields">
                <p class="muted">{lang.t(
                    "ตรวจทุกเทคทีละด้านด้วย AI ที่มองภาพได้ (Qwen4 ในเครื่อง) เทียบกับสมุดความต่อเนื่อง เรฟ และช็อตก่อนหน้า ด้านที่สำคัญ (ไฟล์ ตัวละคร จำนวนและตำแหน่งคน สถานที่และช่วงเวลา) ต่ำกว่าเกณฑ์ขั้นต่ำเมื่อไรก็ไม่ผ่าน",
                    "Checks every take part by part with a picture-reading AI (local Qwen4) against the continuity notebook, references and the previous shot. A take fails whenever a critical part (file, people, head count and positions, place and time of day) is under the minimum.")}</p>
                <div class="audit-weights">
                    {for AuditPart::ALL.into_iter().map(|part| html!{
                        <label class="field">
                            {format!("{}{}", part_name(part, lang), if part.critical() { " *" } else { "" })}
                            <input type="number" min="0" max="50" name={format!("audit_{}", part.as_str())}
                                ~defaultValue={audit.weight(part).to_string()}/>
                        </label>
                    })}
                </div>
                <small class="muted">{format!("{} {total} · {}", lang.t("น้ำหนักรวมตอนนี้", "Weights now add up to"),
                    lang.t("คะแนนรวมคิดเป็น 100 เสมอ ใส่ 0 เพื่อปิดด้านนั้น * = ด้านสำคัญ", "the total is always scaled to 100. 0 turns a part off. * = critical part"))}</small>
                <label class="field">{lang.t("คะแนนผ่าน (1–100)", "Pass score (1–100)")}
                    <input type="number" min="1" max="100" name="audit_pass" ~defaultValue={audit.pass_score.to_string()}/></label>
                <label class="field">{lang.t("คะแนนต่ำสุดของด้านสำคัญ (0–10)", "Lowest score for a critical part (0–10)")}
                    <input type="number" min="0" max="10" name="audit_critical" ~defaultValue={audit.critical_min.to_string()}/></label>
                <label class="field">{lang.t("จำนวนเฟรมที่ให้ AI ดู (2–12)", "Frames the AI looks at (2–12)")}
                    <input type="number" min="2" max="12" name="audit_frames" ~defaultValue={audit.frames.to_string()}/></label>
                <label class="field">{lang.t("โมเดลตรวจภาพ (เว้นว่าง = โมเดลแปลงพรอมต์)", "Judge model (blank = prompt model)")}
                    <input name="audit_model" spellcheck="false" ~defaultValue={audit.model.clone()} placeholder={DEFAULT_PROMPT_MODEL}/></label>
                <label class="toggle-row">
                    <input type="checkbox" name="audit_lipsync" checked={audit.lipsync}/>
                    {lang.t("คลิปใหม่ลิปซิงก์เป็นค่าเริ่มต้น (ตัวละครพูดด้วยเสียง Master ของตัวเอง ปากขยับตามเสียง)",
                        "New clips lip-sync by default (characters speak in their own Voice Master, the mouth moves with it)")}
                </label>
            </div>
        </details>
    }
}
