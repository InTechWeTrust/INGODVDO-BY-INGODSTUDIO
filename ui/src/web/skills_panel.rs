// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Settings → Skills: what GODO reads before it writes prompts. Install from a `.skill` file or
//! a folder, uninstall to the Recycle Bin, or fetch the default skill again.

use super::*;
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct SkillRow {
    name: String,
    description: String,
    files: Vec<String>,
    bytes: u64,
    default: bool,
}

#[derive(Properties, PartialEq)]
pub struct SkillsProps {
    pub lang: Lang,
}

#[function_component(SkillsPanel)]
pub fn skills_panel(props: &SkillsProps) -> Html {
    let lang = props.lang;
    let rows = use_state(|| None::<Vec<SkillRow>>);
    let busy = use_state(|| false);
    let message = use_state(|| None::<(bool, String)>);
    let epoch = use_state(|| 0_u32);
    {
        let rows = rows.clone();
        let message = message.clone();
        use_effect_with(*epoch, move |_| {
            spawn_local(async move {
                match invoke::<Vec<SkillRow>>("skills", json!({})).await {
                    Ok(list) => rows.set(Some(list)),
                    Err(e) => message.set(Some((true, e))),
                }
            });
        });
    }
    // Runs one install/uninstall step, then reloads the list.
    let task = {
        let busy = busy.clone();
        let message = message.clone();
        let epoch = epoch.clone();
        move |work: std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<String>, String>>>>| {
            let busy = busy.clone();
            let message = message.clone();
            let epoch = epoch.clone();
            busy.set(true);
            message.set(None);
            spawn_local(async move {
                match work.await {
                    Ok(Some(done)) => message.set(Some((false, done))),
                    Ok(None) => {}
                    Err(e) => message.set(Some((true, e))),
                }
                busy.set(false);
                epoch.set(epoch.wrapping_add(1));
            });
        }
    };
    let install = |kind: &'static str| {
        let task = task.clone();
        Callback::from(move |_: MouseEvent| {
            task(Box::pin(async move {
                let Some(file) = pickers::pick(kind, None, false).await?.into_iter().next() else {
                    return Ok(None);
                };
                let name = invoke::<String>("install_skill", json!({"file": file})).await?;
                Ok(Some(format!("{} {name}", lang.t("ติดตั้งแล้ว:", "Installed:"))))
            }))
        })
    };
    let defaults = {
        let task = task.clone();
        Callback::from(move |_: MouseEvent| {
            task(Box::pin(async move {
                let names = invoke::<Vec<String>>("install_default_skills", json!({})).await?;
                Ok(Some(if names.is_empty() {
                    lang.t("สกิลเริ่มต้นติดตั้งครบแล้ว", "The default skills are already installed").to_owned()
                } else {
                    format!("{} {}", lang.t("ติดตั้งแล้ว:", "Installed:"), names.join(", "))
                }))
            }))
        })
    };
    let remove = |name: String| {
        let task = task.clone();
        Callback::from(move |_: MouseEvent| {
            let question = format!("{} {name}? ({})", lang.t("ถอนสกิล", "Uninstall"), lang.t("ไฟล์จะไปอยู่ในถังขยะ", "files go to the Recycle Bin"));
            let name = name.clone();
            task(Box::pin(async move {
                if !crate::web::ask(&question).await {
                    return Ok(None);
                }
                invoke::<Value>("uninstall_skill", json!({"name": name})).await?;
                Ok(Some(format!("{} {name}", lang.t("ถอนแล้ว:", "Uninstalled:"))))
            }))
        })
    };
    html! {
        <section class="panel skills-panel">
            <h3>{lang.t("สกิลของโกโด", "GODO's skills")}</h3>
            <p class="muted">{lang.t(
                "โกโดอ่านสกิลก่อนเขียนพรอมต์หรือวางงาน ติดตั้งจากไฟล์ .skill / .zip หรือโฟลเดอร์ที่มี SKILL.md ได้ ถอนแล้วไฟล์จะไปอยู่ในถังขยะ",
                "GODO reads these before it writes prompts or plans work. Install a .skill / .zip file or a folder with a SKILL.md. Uninstalled skills go to the Recycle Bin.")}</p>
            {match rows.as_ref() {
                None => html! {<p class="muted">{lang.t("กำลังโหลด…", "Loading…")}</p>},
                Some(list) if list.is_empty() => html! {<p class="muted">{lang.t("ยังไม่มีสกิล", "No skills installed")}</p>},
                Some(list) => html! {
                    <ul class="skill-list">
                        {for list.iter().map(|row| html! {
                            <li>
                                <div>
                                    <strong>{&row.name}</strong>
                                    if row.default {
                                        <span class="skill-badge">{lang.t("ค่าเริ่มต้น", "Default")}</span>
                                    }
                                    <p class="muted">{&row.description}</p>
                                    <small>{format!("{} {} · {:.1} KB", row.files.len(), lang.t("ไฟล์", "files"), row.bytes as f64 / 1024.0)}</small>
                                </div>
                                <button type="button" disabled={*busy} onclick={remove(row.name.clone())}>{lang.t("ถอน", "Uninstall")}</button>
                            </li>
                        })}
                    </ul>
                },
            }}
            <div class="toolbar">
                <button type="button" class="primary" disabled={*busy} onclick={install("skill")}>{lang.t("ติดตั้งจากไฟล์ .skill", "Install a .skill file")}</button>
                <button type="button" disabled={*busy} onclick={install("folder")}>{lang.t("ติดตั้งจากโฟลเดอร์", "Install a folder")}</button>
                <button type="button" disabled={*busy} onclick={defaults}>{lang.t("ติดตั้งสกิลเริ่มต้นที่ขาด (3 ตัว)", "Install missing default skills (3)")}</button>
            </div>
            if let Some((failed, text)) = message.as_ref() {
                <p class={classes!(failed.then_some("danger-text"))} role="status">{text}</p>
            }
            <small class="muted">{lang.t(
                "สกิลเริ่มต้น: director-skill-ingodvdoversion (ผู้กำกับ) และ ingodvdo-workflow (วิธีใช้แอป) เป็นของ INGODVDO มากับแอป ส่วน h3-prompt-writing เป็นของ MiniMax ดาวน์โหลดจากเรโปทางการของ MiniMax และตรวจ SHA-256 ก่อนติดตั้ง ไฟล์ .skill ของสองตัวแรกอยู่ใน app\\resources\\skills ใช้กับเอเจนต์อื่นได้",
                "Default skills: director-skill-ingodvdoversion (the director) and ingodvdo-workflow (how to use the app) are INGODVDO's own and ship with it; h3-prompt-writing belongs to MiniMax and is downloaded from MiniMax's official repository and checked by SHA-256 before install. The .skill files of the first two are in app\\resources\\skills for use with other agents.")}</small>
        </section>
    }
}
