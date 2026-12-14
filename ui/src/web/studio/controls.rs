// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use crate::web::pickers::file_options;
use std::{fmt::Display, str::FromStr};

mod efficiency;
mod latent;
mod log;
pub use log::LiveLog;
mod upscale;

fn choose(update: impl Fn(String) + 'static) -> Callback<Event> {
    Callback::from(move |event: Event| {
        update(event.target_unchecked_into::<HtmlSelectElement>().value())
    })
}

pub(super) fn number_field<T>(
    label: &str,
    min: &str,
    max: &str,
    step: &str,
    value: Option<T>,
    update: impl Fn(Option<T>) + 'static,
) -> Html
where
    T: Display + FromStr + 'static,
{
    html! {
        <label class="field">
            {label}
            <input type="number" min={min.to_owned()} max={max.to_owned()} step={step.to_owned()}
                value={value.map(|v|v.to_string()).unwrap_or_default()} placeholder="—"
                oninput={input_text(move |value| update(value.parse().ok()))}/>
        </label>
    }
}

fn select_option<T: Copy + Eq + serde::de::DeserializeOwned + 'static>(
    label: &str,
    variants: &'static [T],
    value: Option<T>,
    name: fn(T) -> &'static str,
    update: impl Fn(Option<T>) + 'static,
) -> Html {
    html! {
        <label class="field">
            {label}
            <select onchange={choose(move |value|update(serde_json::from_value(Value::String(value)).ok()))}>
                <option value="" selected={value.is_none()}>{"Auto"}</option>
                {for variants.iter().map(|&v|html!{<option value={name(v)} selected={Some(v)==value}>{name(v)}</option>})}
            </select>
        </label>
    }
}

#[derive(Properties, PartialEq)]
pub struct ControlsProps {
    pub lang: Lang,
    pub edit: Edit,
}

#[derive(Properties, PartialEq)]
pub struct ModelProps {
    pub lang: Lang,
    pub edit: Edit,
    pub models: ModelChoices,
}

#[function_component(Models)]
pub fn models(props: &ModelProps) -> Html {
    let lang = props.lang;
    let spec = &props.edit.0;
    let edit = |update: fn(&mut RenderOptions, Option<String>)| {
        let edit = props.edit.clone();
        choose(move |file| {
            change(&edit, move |spec| {
                update(&mut spec.options, (!file.is_empty()).then_some(file))
            })
        })
    };
    let loras = spec.options.loras.clone();
    let picked_lora = use_state(String::new);
    let add_lora = {
        let edit = props.edit.clone();
        let file = (*picked_lora).clone();
        let pick = picked_lora.clone();
        move |_| {
            let file = file.clone();
            if !file.is_empty() {
                change(&edit, move |spec| {
                    if spec.loras.len() + spec.options.loras.len() < 8 {
                        spec.options.no_lora = false;
                        spec.options.loras.push(Lora {
                            file,
                            strength: 1.0,
                            merge: None,
                        });
                    }
                });
                pick.set(String::new());
            }
        }
    };
    html! {
        <>
            <details class="sub-panel">
                <summary>{lang.t("Text Encoder และ Precision", "Text encoder and precision")}</summary>
                <label class="field">{"Text Encoder"}
                    <select onchange={edit(|opts,file|{ opts.text_encoder=file; opts.plato_key=None; })}>
                        {file_options(&props.models.encoders,spec.options.text_encoder.as_deref().unwrap_or(""),lang.t("Auto · ตาม Model และ GPU", "Automatic for model and GPU"),lang)}
                    </select>
                </label>
                {efficiency::plato(props)}
                <Help {lang} topic="Text Encoder" text={lang.t("Text Encoder แปลงข้อความและเรฟเป็นข้อมูลให้ H3 โดย Auto เลือก Qwen3-VL ที่ติดตั้งและเข้ากับ Model การตั้งค่านี้ไม่ใช่โมเดลแปลงพรอมต์ภาษาไทย", "The encoder prepares prompts and references for H3. Automatic mode selects an installed Qwen3-VL compatible with your model.")}/>
                if spec.still_output() || spec.mode.is_canvas_repair() {
                    <label class="field">{"Image VAE"}
                        <select onchange={edit(|opts,file|opts.image_vae=file)}>
                            {file_options(&props.models.vaes,spec.options.image_vae.as_deref().unwrap_or(""),"Auto · Image VAE",lang)}
                        </select>
                    </label>
                }
                {select_option("Precision",Precision::ALL,spec.options.precision,Precision::as_str,{
                    let edit=props.edit.clone(); move |value|change(&edit,move|s|s.options.precision=value)
                })}
                <Help {lang} topic="Precision" text={lang.t("รูปแบบคำนวณของ Model: Auto ให้ Tela อ่านรูปแบบจากไฟล์, W4A8 คือ INT4, NVFP4 ใช้เรนเดอร์บน Blackwell / RTX 50 ผลด้านเวลาและ VRAM ขึ้นกับงานและ GPU", "Automatic mode reads the precision from the model file. W4A8 uses INT4. NVFP4 uses Blackwell GPUs, including RTX 50.")}/>
                if matches!(spec.mode,Mode::TextVideo|Mode::ImageVideo|Mode::FirstLast) {
                    <label class="field">{lang.t("พรีวิวด่วน DWD (FL2VA)", "Quick preview with DWD (FL2VA)")}
                        <select onchange={edit(|opts,file|{
                            if file.is_some() && opts.latent.as_ref().is_some_and(|l| l.mode==LatentMode::Only) {opts.latent=None;}
                            opts.dwd_adapter=file;
                        })}>
                            {file_options(&props.models.dwd,spec.options.dwd_adapter.as_deref().unwrap_or(""),lang.t("ปิด DWD", "DWD off"),lang)}
                        </select>
                    </label>
                }
            </details>
            {latent::selector(props)}
            <details class="sub-panel">
                <summary>{if spec.options.no_lora {lang.t("LoRA · ปิด", "LoRA · Off").into()} else if spec.loras.is_empty() && loras.is_empty() {
                    "LoRA · Auto".into()
                } else {format!("LoRA · {} ({})",lang.t("เลือกเอง", "Manual"),spec.loras.len()+loras.len())}}</summary>
                <small class="muted">{format!("{}: {}", lang.t("LoRA ในคลัง Tela", "LoRAs in the Tela library"), props.models.loras.len())}</small>
                <Help {lang} topic="LoRA" text={lang.t("LoRA เป็นไฟล์เสริมวิธีเคลื่อนไหวหรือสไตล์ Auto ใช้ตัวเสริมที่เข้าคู่กับ Model เมื่อมีไฟล์และค่าที่เหมาะสม โมเดลที่ใส่ LoRA มาแล้วอย่าง PRISM Flex จะไม่ใส่ซ้ำ", "A LoRA adjusts motion or style. Automatic mode uses a suitable installed adapter when available.")}/>
                <div class="toolbar compact">
                    {for [(false,"Auto"),(true,lang.t("ปิด LoRA", "LoRA off"))].into_iter().map(|(off,label)| {
                        let edit=props.edit.clone();
                        html!{<button type="button" aria-pressed={(spec.loras.is_empty() && loras.is_empty() && spec.options.no_lora==off).to_string()}
                            onclick={move |_|change(&edit,move|s| {
                                s.options.no_lora=off;
                                s.loras.clear();
                                s.options.loras.clear();
                            })}>{label}</button>}
                    })}
                </div>
                <div class="join-fields">
                    <select aria-label={lang.t("เลือก LoRA", "Select LoRA")} onchange={let pick=picked_lora.clone(); choose(move |file|pick.set(file))}>
                        {file_options(&props.models.loras,&picked_lora,lang.t("เลือก LoRA", "Select LoRA"),lang)}
                    </select>
                    <button type="button" disabled={picked_lora.is_empty() || spec.loras.len()+loras.len()>=8}
                        onclick={add_lora}>{lang.t("เพิ่ม", "Add")}</button>
                </div>
                {for spec.loras.iter().enumerate().map(|(index,file)|{
                    let edit=props.edit.clone();
                    html!{<div class="file-row"><span title={file.clone()}>{file}</span><button type="button" aria-label={lang.t("นำ LoRA ออก", "Remove LoRA")}
                        onclick={move |_|change(&edit,move|s|{s.loras.remove(index);})}>{"×"}</button></div>}
                })}
                {for loras.iter().enumerate().map(|(index,lora)|{
                    let remove=props.edit.clone();
                    let strength=props.edit.clone();
                    let merge=props.edit.clone();
                    html!{
                        <div class="option-row">
                            <div class="file-row"><span title={lora.file.clone()}>{&lora.file}</span>
                                <button type="button" aria-label={lang.t("นำ LoRA ออก", "Remove LoRA")} onclick={move |_|change(&remove,move|s|{s.options.loras.remove(index);})}>{"×"}</button>
                            </div>
                            <div class="pair-fields">
                                {number_field(lang.t("ความแรง", "Strength"),"-4","4","0.05",Some(lora.strength),move|value| {
                                    if let Some(value)=value {change(&strength,move|s|s.options.loras[index].strength=value);}
                                })}
                                {select_option(lang.t("ผสาน", "Merge"),LoraMerge::ALL,lora.merge,LoraMerge::as_str,move|value|
                                    change(&merge, move|s|s.options.loras[index].merge=value))}
                            </div>
                        </div>
                    }
                })}
                if !loras.is_empty() {
                    <Help {lang} topic={lang.t("การผสาน LoRA", "LoRA merge")} text={lang.t("Auto ใช้รูปแบบที่ Tela เลือกให้ Fold รวมเข้ากับ Model, Branch แยกการคำนวณและเหมาะกับ Model 4-bit, Ref ใช้กับ LoRA สำหรับส่วนอ้างอิงโดยเฉพาะ", "Fold merges weights into the model. Branch applies the LoRA separately and works with 4-bit models. Ref applies it to reference conditioning.")}/>
                }
            </details>
        </>
    }
}

#[derive(Properties)]
pub struct PresetsProps {
    pub lang: Lang,
    pub edit: Edit,
    pub presets: Vec<StudioPreset>,
    pub refresh: Callback<MouseEvent>,
    pub notice: UseStateHandle<String>,
}

impl PartialEq for PresetsProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[function_component(Presets)]
pub fn presets(props: &PresetsProps) -> Html {
    let lang = props.lang;
    let name = use_state(String::new);
    let choose_saved = {
        let presets = props.presets.clone();
        let edit = props.edit.clone();
        let name = name.clone();
        choose(move |value| {
            name.set(value.clone());
            if let Some(entry) = presets.iter().find(|entry| entry.name == value) {
                let spec = entry.spec.clone();
                change(&edit, move |draft| *draft = spec);
            }
        })
    };
    let mutate = |delete: bool| {
        let (name, edit, refresh, notice) = (
            (*name).clone(),
            props.edit.clone(),
            props.refresh.clone(),
            props.notice.clone(),
        );
        Callback::from(move |event: MouseEvent| {
            let (name, spec, refresh, notice) = (
                name.clone(),
                edit.0.clone(),
                refresh.clone(),
                notice.clone(),
            );
            spawn_local(async move {
                if delete && !crate::web::ask(&format!("{} “{name}”?", lang.t("ลบชุดตั้งค่า", "Delete preset"))).await {
                    return;
                }
                let (method, args, success) = if delete {
                    (
                        "delete_studio_preset",
                        json!({"name":name}),
                        lang.t("ลบค่าที่บันทึกแล้ว", "Preset deleted."),
                    )
                } else {
                    (
                        "save_studio_preset",
                        json!({"name":name,"spec":spec}),
                        lang.t("บันทึกค่าเรนเดอร์แล้ว", "Preset saved."),
                    )
                };
                match invoke::<Value>(method, args).await {
                    Ok(_) => {
                        notice.set(success.into());
                        refresh.emit(event);
                    }
                    Err(error) => notice.set(error),
                }
            });
        })
    };
    html! {
        <section class="studio-preset-fields">
            <h3>{lang.t("ค่าที่บันทึก", "Saved presets")}</h3>
            <select aria-label={lang.t("เรียกค่าที่บันทึก", "Select saved preset")} onchange={choose_saved}>
                {file_options(&props.presets.iter().map(|entry|entry.name.clone()).collect::<Vec<_>>(),
                    &name,lang.t("เรียกค่าเรนเดอร์ที่บันทึก", "Choose a saved preset"),lang)}
            </select>
            <div class="join-fields">
                <input type="text" aria-label={lang.t("ชื่อชุดค่า", "Preset name")} maxlength="160" placeholder={lang.t("ตั้งชื่อชุดค่า", "Name this preset")}
                    value={(*name).clone()} oninput={let name=name.clone(); input_text(move|value|name.set(value))}/>
                <button type="button" disabled={name.trim().is_empty()} onclick={mutate(false)}>{lang.t("บันทึก", "Save")}</button>
                <button type="button" aria-label={lang.t("ลบค่าที่บันทึก", "Delete preset")} disabled={!props.presets.iter().any(|entry|entry.name==*name)}
                    onclick={mutate(true)}>{lang.t("ลบ", "Delete")}</button>
            </div>
        </section>
    }
}

#[derive(Properties, PartialEq)]
pub struct PromptProps {
    pub lang: Lang,
    pub edit: Edit,
    pub model: String,
    pub brain: BrainSettings,
}

#[function_component(PromptPanel)]
pub fn prompt_panel(props: &PromptProps) -> Html {
    let lang = props.lang;
    let edit = &props.edit;
    let spec = &edit.0;
    let previous = use_state(|| None::<String>);
    let status = use_state(String::new);
    let busy = use_state(|| false);
    let text_input = {
        let edit = edit.clone();
        input_area(move |value| change(&edit, move |s| s.prompt = value))
    };
    let clear = {
        let edit = edit.clone();
        let previous = previous.clone();
        move |_| {
            previous.set(Some(edit.0.prompt.clone()));
            change(&edit, |spec| spec.prompt.clear());
        }
    };
    let rewrite = |offline: bool| {
        let seconds = spec.seconds;
        let still = spec.still_output();
        let (edit, previous, busy, status) =
            (edit.clone(), previous.clone(), busy.clone(), status.clone());
        move |_| {
            let (edit, previous, busy, status) =
                (edit.clone(), previous.clone(), busy.clone(), status.clone());
            let original = edit.0.prompt.clone();
            busy.set(true);
            status.set(String::new());
            spawn_local(async move {
                match invoke::<serde_json::Value>(
                    "studio_prompt",
                    json!({"idea":original,"seconds":seconds,"still":still,"offline":offline}),
                )
                .await
                .map(|reply| {
                    (
                        reply["prompt"].as_str().unwrap_or_default().to_owned(),
                        reply["skill"].as_str().is_some(),
                    )
                }) {
                    Ok((text, _)) if text.is_empty() => {
                        status.set(lang.t("สมองไม่ได้ตอบพรอมต์กลับมา ลองอีกครั้ง", "The brain returned no prompt. Try again.").into());
                    }
                    Ok((text, _)) if text == original => {
                        status.set(lang.t("ข้อความนี้ใช้ได้อยู่แล้ว ไม่มีอะไรเปลี่ยน", "Nothing to change in this text.").into());
                    }
                    Ok((text, followed_skill)) => {
                        previous.set(Some(original.clone()));
                        change(&edit, move |s| {
                            if s.prompt == original {
                                s.prompt = text;
                            }
                        });
                        let message = if offline {
                            lang.t(
                                "จัดบรรทัดแบบ H3 แล้ว ภาษาเดิมไม่เปลี่ยน",
                                "Laid out for H3; your language is unchanged.",
                            )
                        } else if followed_skill {
                            lang.t(
                                "Text to H3prompt เสร็จแล้ว เขียนตามสกิล h3-prompt-writing",
                                "Text to H3prompt done, written with the h3-prompt-writing skill.",
                            )
                        } else if still {
                            lang.t(
                                "เขียนพรอมต์ภาพนิ่งเสร็จแล้ว ด้วยกฎพื้นฐาน (สกิล h3-prompt-writing ใช้กับวิดีโอ)",
                                "Still prompt written with basic rules (the h3-prompt-writing skill is for video).",
                            )
                        } else {
                            lang.t(
                                "Text to H3prompt เสร็จแล้ว แต่ยังไม่ได้ติดตั้งสกิล h3-prompt-writing จึงใช้กฎพื้นฐาน ติดตั้งได้ในหน้าตั้งค่า",
                                "Text to H3prompt done with basic rules: the h3-prompt-writing skill is not installed (Settings).",
                            )
                        };
                        status.set(message.into());
                    }
                    Err(error) => status.set(error),
                }
                busy.set(false);
            });
        }
    };
    let can_storyboard = !spec.still_output()
        && !spec.mode.is_canvas_repair()
        && !spec.mode.is_upscale()
        && spec.audio != Audio::External
        && spec.options.dwd_adapter.is_none()
        && (spec.options.requires_single_window()
            || !spec.options.window.frames.is_some_and(|frames| frames > 0))
        && spec.options.frame_pins.is_empty()
        && !matches!(
            spec.mode,
            Mode::LongVideo | Mode::Remake | Mode::TalkingImage
        );
    let shots = &spec.options.storyboard;
    let split = !shots.is_empty();
    // Going back to one take keeps every shot's words: they are joined into the one prompt,
    // after the person agrees.
    let has_shot_text = shots.len() > 1
        || shots.iter().any(|shot| !shot.prompt.trim().is_empty() && shot.prompt.trim() != spec.prompt.trim());
    let shape = |want_split: bool| {
        let edit = edit.clone();
        move |_| {
            let edit = edit.clone();
            spawn_local(async move {
            if !want_split && has_shot_text {
                let ask = lang.t(
                    "รวมข้อความของทุกช็อตเป็นพรอมต์เดียว (ใส่เวลาของแต่ละช็อตไว้หน้าข้อความ)?",
                    "Join every shot's text into one prompt (each with its time in front)?",
                );
                if !crate::web::ask(ask).await {
                    return;
                }
            }
            change(&edit, move |s| {
                if want_split && s.options.storyboard.is_empty() {
                    s.options.warm = false;
                    s.options.storyboard.push(StoryboardShot {
                        prompt: s.prompt.clone(),
                        seconds: s.seconds.clamp(2, 15),
                    });
                } else if !want_split {
                    let mut start = 0u32;
                    let joined: Vec<String> = s
                        .options
                        .storyboard
                        .iter()
                        .filter(|shot| !shot.prompt.trim().is_empty())
                        .map(|shot| {
                            let end = start + u32::from(shot.seconds);
                            let line = format!("{start}-{end}s: {}", shot.prompt.trim());
                            start = end;
                            line
                        })
                        .collect();
                    if joined.len() > 1 {
                        s.prompt = joined.join("\n");
                    } else if let Some(only) = s.options.storyboard.iter().find(|shot| !shot.prompt.trim().is_empty()) {
                        s.prompt = only.prompt.trim().to_owned();
                    }
                    s.options.storyboard.clear();
                }
            });
            });
        }
    };
    let brain = if props.brain.provider == BrainProvider::Subscription {
        format!(
            "{} GPT Sub {} ({}) · {}",
            lang.t("สมอง:", "Brain:"),
            props.brain.model.title(),
            props.brain.effort.as_str(),
            lang.t("ข้อความในกล่องนี้จะถูกส่งไป OpenAI", "this text is sent to OpenAI")
        )
    } else {
        format!(
            "{} {} {}",
            lang.t("สมอง:", "Brain:"),
            if props.brain.managed_basalt { "Qwen4 Basalt" } else { props.model.as_str() },
            lang.t("ในเครื่อง", "on this PC")
        )
    };
    html! {
        <section class="panel studio-panel prompt-panel">
            <div class="prompt-head">
                <h3>{if spec.mode.is_upscale() { lang.t("ตั้งชื่องาน", "Name this job") } else { lang.t("อธิบายผลที่ต้องการ", "Describe the result") }}</h3>
                if !spec.mode.is_upscale() && (can_storyboard || split) {
                    <div class="segments prompt-shape" role="group" aria-label={lang.t("รูปแบบคำอธิบาย", "Prompt shape")}>
                        <button type="button" class={classes!((!split).then_some("selected"))} onclick={shape(false)}>{lang.t("เทคเดียว", "One take")}</button>
                        <button type="button" class={classes!(split.then_some("selected"))} onclick={shape(true)}>{lang.t("แบ่งเป็นช็อต", "Split into shots")}</button>
                    </div>
                }
            </div>
            if !spec.mode.is_upscale() {
                if !split {
                    <textarea class="studio-prompt" aria-label={lang.t("พรอมต์", "Prompt")} name="studio_prompt" rows="5"
                        required=true disabled={*busy} value={spec.prompt.clone()} oninput={text_input}
                        placeholder={lang.t("บอกว่าในภาพมีอะไร เคลื่อนไหวอย่างไร และอยากให้กล้องเห็นอะไร", "Describe the subject, action, and what the camera should show.")}/>
                } else {
                    {for shots.iter().enumerate().map(|(index,shot)|{
                        let prompt=edit.clone();let seconds=edit.clone();let remove=edit.clone();
                        html!{
                            <div class="story-shot">
                                <div class="file-row"><strong>{format!("{} {}", lang.t("ช็อต", "Shot"), index+1)}</strong>
                                    <button type="button" aria-label={lang.t("นำช็อตออก", "Remove shot")} onclick={move |_|change(&remove,move|s|{s.options.storyboard.remove(index);})}>{"×"}</button>
                                </div>
                                <textarea aria-label={format!("{} {}", lang.t("พรอมต์ช็อต", "Prompt for shot"), index+1)} required=true
                                    value={shot.prompt.clone()} oninput={input_area(move |text|change(&prompt,move|s|s.options.storyboard[index].prompt=text))}/>
                                {number_field(lang.t("วินาที", "Seconds"),"2","15","1",Some(shot.seconds),move|value|
                                    if let Some(value)=value{change(&seconds,move|s|s.options.storyboard[index].seconds=value);})}
                            </div>
                        }
                    })}
                    <button type="button" class="small" disabled={shots.len()>=12} onclick={let edit=edit.clone();move |_|change(&edit,|s|
                        s.options.storyboard.push(StoryboardShot{prompt:String::new(),seconds:3}))}>{lang.t("+ ช็อตถัดไป", "+ Next shot")}</button>
                }
                if spec.mode == Mode::LongVideo && !split {
                    <p class="prompt-hint">
                        <span>{lang.t("วิดีโอยาวแบ่งเป็นช่วงได้ ใส่ || ระหว่างช่วง", "A long video can run in parts: put || between them.")}</span>
                        <button type="button" class="small ghost" onclick={let edit=edit.clone();move |_|change(&edit,|s|s.prompt.push_str(" || "))}>{lang.t("+ ช่วงถัดไป", "+ Next part")}</button>
                    </p>
                }
                if !split {
                    <div class="prompt-foot">
                        <small class="muted prompt-count">{format!("{} {}", spec.prompt.chars().count(), lang.t("ตัวอักษร", "characters"))}</small>
                        if previous.is_some() {
                            <button type="button" class="small ghost" disabled={*busy}
                                title={lang.t("กลับไปข้อความก่อนเขียนใหม่", "Go back to the text before the rewrite")}
                                onclick={let edit=edit.clone();let previous=previous.clone();move |_|if let Some(text)=(*previous).clone(){
                                    change(&edit, move |s|s.prompt=text);
                                    previous.set(None);
                                }}>{lang.t("↶ ย้อนกลับ", "↶ Undo")}</button>
                        }
                        <details class="prompt-more">
                            <summary aria-label={lang.t("เครื่องมืออื่น", "More tools")}>{"⋯"}</summary>
                            <div class="prompt-menu">
                                <button type="button" disabled={*busy || spec.prompt.trim().is_empty()} onclick={rewrite(true)}>
                                    {lang.t("จัดบรรทัดแบบ H3 โดยไม่ใช้ AI", "Lay out for H3 without AI")}</button>
                                <small class="muted">{lang.t(
                                    "คงภาษาเดิม ขึ้นบรรทัดใหม่ด้วย กล้อง: แสง: บทพูด: เสียง: หรือ เพลง:",
                                    "Keeps your language. Start lines with Camera:, Lighting:, Dialogue:, Sound: or Music:."
                                )}</small>
                                if !spec.prompt.is_empty() {
                                    <button type="button" class="danger-text" disabled={*busy} onclick={clear}>{lang.t("ลบข้อความทั้งหมด", "Delete all text")}</button>
                                }
                            </div>
                        </details>
                        <button type="button" class="primary small" disabled={*busy || spec.prompt.trim().is_empty()}
                            title={lang.t("เขียน H3prompt ตามสกิล h3-prompt-writing ด้วยสมองที่เลือกไว้", "Write an H3prompt with the h3-prompt-writing skill and the brain chosen in Settings")}
                            onclick={rewrite(false)}>{"Text to H3prompt"}</button>
                    </div>
                    <small class="muted prompt-brain">{brain}{lang.t(" · ใช้สกิล h3-prompt-writing", " · uses the h3-prompt-writing skill")}</small>
                }
                if spec.options.dwd_adapter.is_none() && (spec.options.requires_single_window()
                    || (spec.mode != Mode::LongVideo && !spec.options.window.frames.is_some_and(|frames|frames>0))) {
                    <details class="sub-panel">
                        <summary>{lang.t("สิ่งที่ไม่อยากให้ปรากฏ", "What to avoid")}</summary>
                        <textarea class="studio-negative" aria-label={lang.t("สิ่งที่ไม่อยากให้ปรากฏ", "What to avoid")}
                            rows="2" value={spec.negative.clone()} oninput={let edit=edit.clone(); input_area(move|value|change(&edit,move|s|s.negative=value))}/>
                    </details>
                }
                if *busy {<small class="muted">{lang.t("กำลังเขียน H3prompt…", "Writing the H3prompt…")}</small>}
                if !status.is_empty(){ <p role="status">{&*status}</p> }
            }
            <input name="studio_title" aria-label={lang.t("ชื่องาน", "Job name")} placeholder={lang.t("ชื่องาน (เว้นว่างได้)", "Job name (optional)")} maxlength="160"/>
        </section>
    }
}

#[function_component(Parameters)]
pub fn parameters(props: &ControlsProps) -> Html {
    let lang = props.lang;
    let edit = &props.edit;
    let spec = &edit.0;
    let width_target = edit.clone();
    let height_target = edit.clone();
    let seed_target = edit.clone();
    let steps_target = edit.clone();
    let edit_options = |setter: fn(&mut RenderOptions, Option<f32>)| {
        let edit = edit.clone();
        move |v| change(&edit, move |s| setter(&mut s.options, v))
    };
    let options = &spec.options;
    let upscale = spec.mode.is_upscale();
    let still = spec.still_output();
    let window = &options.window;
    let lock_seed = spec.seed >= 0;
    let preset_sizes = if spec.mode.is_still() {
        html! {
            <div class="toolbar compact">
                {for [("1 MP",1024,1024),("4 MP",2048,2048),("16.8 MP",4096,4096)].into_iter().map(|(name,width,height)|{
                    let edit=edit.clone();
                    html!{<button type="button" onclick={move |_|change(&edit,move|s|{s.width=width;s.height=height;})}>{name}</button>}
                })}
            </div>
        }
    } else {
        Html::default()
    };
    html! {
        <>
            <div class="st-advanced">
                if !upscale {
                    {preset_sizes}
                    <details class="sub-panel">
                        <summary>{lang.t("กำหนดขนาดเอง", "Custom size")}</summary>
                        <div class="pair-fields">
                            {number_field(lang.t("กว้าง", "Width"),"256","4800","16",Some(spec.width), move |value|if let Some(v)=value{change(&width_target,move|s|s.width=v);})}
                            {number_field(lang.t("สูง", "Height"),"256","4800","16",Some(spec.height), move |value|if let Some(v)=value{change(&height_target,move|s|s.height=v);})}
                        </div>
                    </details>
                }
                if !spec.mode.is_canvas_repair() {
                    {upscale::selector(lang, edit)}
                }
                {efficiency::live_preview(edit,lang)}
                <details class="sub-panel">
                    <summary>{lang.t("ค่าการสร้าง (Steps, Seed, Sampler …)", "Render values (steps, seed, sampler …)")}</summary>
                    if !upscale {
                    <div class="pair-fields">
                        {number_field("Steps","1","100","1",spec.steps,move|v|change(&steps_target,move|s|s.steps=v))}
                        {number_field("Seed","-1","9007199254740991","1",Some(spec.seed),move|v|if let Some(v)=v{change(&seed_target,move|s|s.seed=v);})}
                    </div>
                    <div class="toolbar compact">
                        <button type="button" onclick={let edit=edit.clone();move |_|change(&edit,|s|
                            s.seed=(js_sys::Math::random()*u32::MAX as f64) as i64)}>{lang.t("สุ่ม Seed", "Randomize seed")}</button>
                        <button type="button" aria-pressed={lock_seed.to_string()} onclick={let edit=edit.clone();move |_|change(&edit,|s|
                            s.seed=if s.seed>=0 {-1} else {(js_sys::Math::random()*u32::MAX as f64) as i64})}>
                            {if lock_seed {lang.t("ปลดล็อก Seed", "Unlock seed")} else {lang.t("ล็อก Seed", "Lock seed")}}
                        </button>
                    </div>
                    <label class="toggle-row"><input type="checkbox" checked={options.spark.unwrap_or(false)}
                        onchange={let edit=edit.clone();move |e:Event|{
                            let checked=e.target_unchecked_into::<HtmlInputElement>().checked();
                            change(&edit,move|s|s.options.spark=Some(checked));
                        }}/>{" Spark Attention"}</label>
                    {select_option(lang.t("แคชเรฟ (DnA)", "Reference cache (DnA)"),RefCache::ALL,options.ref_cache,RefCache::as_str,{
                        let edit=edit.clone();move|v|change(&edit,move|s|s.options.ref_cache=v)
                    })}
                        {select_option("Sampler",Sampler::ALL,options.sampler,Sampler::as_str,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.sampler=v)
                        })}
                        if options.requires_single_window() || (spec.mode != Mode::LongVideo && !options.window.frames.is_some_and(|frames|frames>0)) {
                            {number_field("CFG","1","30","0.1",options.cfg,edit_options(|o,v|o.cfg=v))}
                        }
                        <div class="pair-fields">
                            {number_field(lang.t("Shift ภาพ", "Video shift"),"0.1","100","0.1",options.shift.map(|v|v[0]),edit_options(|o,v| {
                                o.shift=v.map(|v|[v,o.shift.map_or(3.0,|pair|pair[1])]);
                            }))}
                            {number_field(lang.t("Shift เสียง", "Audio shift"),"0.1","100","0.1",options.shift.map(|v|v[1]),edit_options(|o,v| {
                                o.shift=v.map(|v|[o.shift.map_or(12.0,|pair|pair[0]),v]);
                            }))}
                        </div>
                        {select_option("CUDA Graph",Toggle::ALL,options.cuda_graph,Toggle::as_str,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.cuda_graph=v)
                        })}
                    }
                    <div class="pair-fields">
                        {number_field("VRAM GiB","3","32","1",spec.vram_gib,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.vram_gib=v)
                        })}
                        {number_field("RAM GiB","8","128","1",spec.ram_gib,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.ram_gib=v)
                        })}
                    </div>
                    if !still {
                        {number_field("CRF","0","51","1",options.crf,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.crf=v)
                        })}
                        {select_option(lang.t("ระบบสี", "Pixel format"),PixelFormat::ALL,options.pixel_format,PixelFormat::as_str,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.pixel_format=v)
                        })}
                    }
                    if !still && !upscale && !spec.mode.is_canvas_repair() {
                        {number_field(lang.t("Window · จำนวนเฟรม", "Frames per window"),"0","1450","1",window.frames,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.window.frames=v)
                        })}
                        {number_field(lang.t("Window · เฟรมซ้อน", "Overlapping frames"),"0","1449","1",window.overlap,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.window.overlap=v)
                        })}
                        {select_option("Window Blend",WindowBlend::ALL,window.blend,WindowBlend::as_str,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.window.blend=v)
                        })}
                        {select_option("Window RoPE",WindowRope::ALL,window.rope,WindowRope::as_str,{
                            let edit=edit.clone();move|v|change(&edit,move|s|s.options.window.rope=v)
                        })}
                    }
                </details>
            </div>
        </>
    }
}

/// Shape, 480P / 720P and length: the three small choices on the Studio's left column.
pub fn quick_size(lang: Lang, edit: &Edit) -> Html {
    let spec = &edit.0;
    let upscale = spec.mode.is_upscale();
    let still = spec.still_output();
    let secs_target = edit.clone();
    html! {<>
        if !upscale && !still {
            {size_choices(lang, edit)}
        }
        if !still && !upscale && !spec.mode.is_canvas_repair() && spec.options.storyboard.is_empty() {
            <label class="field">{lang.t("ความยาว", "Length")}
                <select title={lang.t("ความยาวคลิป", "Clip length")} onchange={choose(move |value| if let Ok(v) = value.parse::<u16>() { change(&secs_target, move |s| s.seconds = v); })}>
                    {for lengths(spec.mode == Mode::LongVideo, spec.seconds).into_iter().map(|secs| html! {
                        <option value={secs.to_string()} selected={spec.seconds==secs}>{format!("{secs} {}", lang.t("วิ", "s"))}</option>
                    })}
                </select>
            </label>
        }
    </>}
}

/// The lengths offered for a clip, with the current one added when it is not among them.
fn lengths(long: bool, current: u16) -> Vec<u16> {
    let mut list = if long { vec![15, 20, 30, 45, 60, 90, 120, 180, 300] } else { vec![2, 3, 4, 5, 6, 8, 10, 12, 15] };
    if !list.contains(&current) {
        list.push(current);
        list.sort_unstable();
    }
    list
}

/// The shape of a size: the nearest of the four the app offers.
fn aspect_of(width: u16, height: u16) -> Aspect {
    let ratio = f64::from(width) / f64::from(height.max(1));
    if ratio > 2.0 {
        Aspect::Scope
    } else if ratio > 1.1 {
        Aspect::Wide
    } else if ratio < 0.9 {
        Aspect::Vertical
    } else {
        Aspect::Square
    }
}

/// Shape and resolution dropdowns; a size that is neither 480P nor 720P shows as "custom".
fn size_choices(lang: Lang, edit: &Edit) -> Html {
    let (width, height) = (edit.0.width, edit.0.height);
    let aspect = aspect_of(width, height);
    let level = [FilmResolution::P480, FilmResolution::P720, FilmResolution::P1080]
        .into_iter()
        .find(|level| level.render_size(aspect) == (width, height));
    let shapes = [(Aspect::Wide, "16:9"), (Aspect::Vertical, "9:16"), (Aspect::Square, "1:1"), (Aspect::Scope, "2.35:1")];
    let set_shape = {
        let edit = edit.clone();
        choose(move |value| {
            let Some(&(shape, _)) = shapes.iter().find(|(_, name)| *name == value) else { return };
            let (w, h) = level.unwrap_or(FilmResolution::P720).render_size(shape);
            change(&edit, move |s| { s.width = w; s.height = h; });
        })
    };
    let set_level = {
        let edit = edit.clone();
        choose(move |value| {
            let level = match value.as_str() {
                "480" => FilmResolution::P480,
                "1080" => FilmResolution::P1080,
                _ => FilmResolution::P720,
            };
            let (w, h) = level.render_size(aspect);
            change(&edit, move |s| { s.width = w; s.height = h; });
        })
    };
    html! {<>
        <label class="field">{lang.t("สัดส่วน", "Shape")}
            <select onchange={set_shape}>
                // 2.35:1 is not offered any more; a size already that wide still shows as it is.
                {for shapes.iter().filter(|&&(shape, _)| shape != Aspect::Scope || aspect == Aspect::Scope).map(|&(shape, name)| html! { <option value={name} selected={shape == aspect}>{name}</option> })}
            </select>
        </label>
        <label class="field">{lang.t("ความละเอียด", "Resolution")}
            <select onchange={set_level}>
                <option value="480" selected={level == Some(FilmResolution::P480)}>{"480P"}</option>
                <option value="720" selected={level == Some(FilmResolution::P720)}>{"720P"}</option>
                if level == Some(FilmResolution::P1080) { <option value="1080" selected=true>{"1080P"}</option> }
                if level.is_none() { <option value="" selected=true>{lang.t("กำหนดเอง", "Custom")}</option> }
            </select>
        </label>
    </>}
}
