// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

pub(super) mod audit;
mod brain;
mod memory;

#[derive(Properties)]
pub struct SettingsProps {
    pub settings: Settings,
    pub saving: bool,
    pub status: Option<RuntimeStatus>,
    pub diagnostic: String,
    pub fire: Fire,
    pub model_epoch: u64,
    pub models_changed: Callback<()>,
    pub lang: Lang,
}
impl PartialEq for SettingsProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[function_component(SettingsPanel)]
pub fn settings_view(props: &SettingsProps) -> Html {
    let lang = props.lang;
    let settings = &props.settings;
    let fire = &props.fire;
    let model_root = use_state(|| settings.model_root.clone());
    let gpu_selection = use_state_eq(|| settings.gpu_ids.clone());
    let standby_mode = use_state_eq(|| settings.model_standby);
    let brain = use_state_eq(|| settings.brain.clone());
    {
        let draft = brain.clone();
        use_effect_with(settings.brain.clone(), move |saved| {
            draft.set(saved.clone())
        });
    }
    {
        let model_root = model_root.clone();
        use_effect_with(settings.model_root.clone(), move |path| {
            model_root.set(path.clone())
        });
    }
    {
        let gpu_selection = gpu_selection.clone();
        use_effect_with(settings.gpu_ids.clone(), move |ids| {
            gpu_selection.set(ids.clone())
        });
    }
    {
        let draft = standby_mode.clone();
        use_effect_with(settings.model_standby, move |mode| draft.set(*mode));
    }
    let (models, models_error) = use_models((*model_root).clone(), props.model_epoch);
    let edited = brain.clone();
    let save = form(fire, move |d| {
        let mut settings = read_settings(d, (*edited).clone());
        let recommended = field(d, "recommended");
        if !recommended.is_empty() {
            settings.tela_binary = recommended;
        }
        Action::new("save_settings", json!({"settings": settings}))
    });
    html! {
        <section class="page-settings story-page">
            <header class="story-heading">
                <h2>{lang.t("ตั้งค่าเอนจิ้นและโมเดล", "Engine and model settings")}</h2>
                <p class="muted">{lang.t("เลือก Tela รุ่นทางการ โฟลเดอร์โมเดล และตำแหน่งเก็บไฟล์", "Connect the official Tela engine and choose where models and media live.")}</p>
            </header>
            {props.status.as_ref().map(|s|html!{<section class="panel settings-readiness">
                <h3>{lang.t("ความพร้อมของเครื่อง", "Setup status")}</h3>
                <dl class="story-metrics">
                    {for [("Tela Official",s.tela_ready),(lang.t("โฟลเดอร์โมเดล", "Model folder"),s.model_root_ready),
                        (lang.t("เครื่องมือสื่อ", "Media tools"),s.media_ready)].into_iter().map(|(label,is_ready)|html!{
                        <div><dt>{label}</dt><dd class={classes!((!is_ready).then_some("danger-text"))}>{ready(is_ready,lang)}</dd></div>
                    })}
                </dl>
                <small>{format!("Tela {} · lsplug",s.tela_version.as_deref().unwrap_or("—"))}</small>
                <small>{format!("{} · {}",lang.t("โฟลเดอร์ข้อมูล","App data"),s.data_root)}</small>
                {s.free_bytes.map(|bytes|html!{<small>{format!("{} {:.1} GiB",lang.t("พื้นที่ข้อมูลว่าง","Free space"),bytes as f64 / 1073741824.0)}</small>}).unwrap_or_default()}
                {if s.model_errors.is_empty() {Html::default()} else {html!{<details><summary>{lang.t("ไฟล์ที่แต่ละโหมดยังขาด", "Files needed for each mode")}</summary><ul>
                    {for s.model_errors.iter().map(|(mode,error)|html!{<li>{format!("{mode:?}: {error}")}</li>})}
                </ul></details>}}}
            </section>}).unwrap_or_default()}
            <form class="settings-grid" onsubmit={save}>
                <section class="panel fields settings-essential">
                    <h3>{lang.t("เริ่มตั้งค่า", "Connect Tela")}</h3>
                    <p class="muted">{lang.t("แตก ZIP ของ Tela Official v0.5.20 ทั้งชุด แล้วเลือก bin/tela.exe รองรับชุดเดิม v0.5.19 ด้วย", "Extract the full Tela Official v0.5.20 ZIP and select bin/tela.exe. Existing v0.5.19 installations are also supported.")}</p>
                    if let Some(path) = props.status.as_ref().and_then(|s|s.recommended_tela.as_ref()).filter(|p| **p != settings.tela_binary) {
                        <label class="toggle-row"><input name="recommended" type="checkbox" value={path.clone()}/>
                            {format!("{} · {}",lang.t("ใช้ Tela 0.5.20 เมื่อบันทึก","Select Tela 0.5.20 on save"),path)}
                        </label>
                    }
                    <PathField {lang} name="tela" label={lang.t("ไฟล์โปรแกรม Tela", "Tela executable")} kind="program" initial={settings.tela_binary.clone()}/>
                    <PathField {lang} name="models" label={lang.t("โฟลเดอร์ Models (เก็บทุกโมเดลไว้ที่เดียว)", "Models folder (every model in one place)")} kind="folder" initial={settings.model_root.clone()}
                        changed={let root=model_root.clone();Callback::from(move|path|root.set(path))}/>
                    <Help {lang} topic={lang.t("โครงสร้างโฟลเดอร์ Models", "Models folder layout")} text={lang.t(
                        "ย้ายโฟลเดอร์ Models ไปไว้ที่ไหนก็ได้ ข้างในจะเรียงตามประเภทเสมอ: LLM (สมอง AI) · Diffusion (Tela สร้างวิดีโอและภาพ) · ASR (ถอดเสียง) · TTS (เสียงพูด) · Audio (เครื่องมือเสียง เช่น bandit-v2-multi.onnx) · Other (อื่นๆ ที่จัดเข้าไปภายหลัง) แอปสร้างโฟลเดอร์ประเภทที่ยังไม่มีให้เมื่อบันทึก",
                        "Put the Models folder anywhere; inside it is always sorted by kind: LLM (AI brain) · Diffusion (Tela video and image) · ASR (speech to text) · TTS (voices) · Audio (sound tools such as bandit-v2-multi.onnx) · Other (things sorted later). The app makes missing kind folders when you save.")}/>
                    <PathField {lang} name="diffusion_folder" kind="folder" initial={settings.diffusion_folder.clone()}
                        label={lang.t("โฟลเดอร์โมเดล Tela ที่มีอยู่แล้ว (ละได้ · ใช้แทน Models\\Diffusion)", "Existing Tela models folder (optional · used instead of Models\\Diffusion)")}/>
                    <div class="toolbar settings-actions">
                        <button class="primary" disabled={props.saving}>{lang.t("บันทึกการตั้งค่า", "Save settings")}</button>
                        <button type="button" onclick={action_result(fire,"doctor",json!({}),ResultTarget::Diagnostic)}>{lang.t("ตรวจเครื่องและโมเดล", "Check engine and models")}</button>
                        <button type="button" onclick={action(fire,"open_tela_releases",json!({}))}>{lang.t("ดูรุ่น Tela ทางการ ↗", "View official Tela releases ↗")}</button>
                    </div>
                </section>
                <memory::BudgetPanel {lang} initial={settings.budget} />
                <audit::AuditPanel {lang} initial={settings.audit.clone()} />
                <brain::BrainPanel {lang} draft={brain} saving={props.saving}/>
                <details class="panel settings-detail">
                    <summary>{lang.t("โฟลเดอร์สื่อและเครื่องมือ", "Media folders and tools")}</summary>
                    <div class="fields">
                    <PathField {lang} name="input_folder" label={lang.t("โฟลเดอร์นำเข้า", "Input folder")} kind="folder" initial={settings.input_folder.clone()}/>
                    <PathField {lang} name="export_folder" label={lang.t("โฟลเดอร์ส่งออก", "Output folder")} kind="folder" initial={settings.export_folder.clone()}/>
                    <PathField {lang} name="projects_folder" label={lang.t("โฟลเดอร์โปรเจกต์ (เปลี่ยนแล้วย้ายโปรเจกต์เดิมไปด้วย)", "Projects folder (changing it moves existing projects)")} kind="folder" initial={settings.projects_folder.clone()}/>
                    if let Some(status) = &props.status {
                        <small class="muted">{format!("{} · {}",lang.t("โฟลเดอร์ชั่วคราว","Temporary folder"),status.temp_folder)}</small>
                    }
                    <PathField {lang} name="ffmpeg" label={lang.t("ไฟล์โปรแกรม FFmpeg", "FFmpeg executable")} kind="program" initial={settings.ffmpeg_binary.clone()}/>
                    <PathField {lang} name="ffprobe" label={lang.t("ไฟล์โปรแกรม FFprobe", "FFprobe executable")} kind="program" initial={settings.ffprobe_binary.clone()}/>
                    <crate::web::folders::SharedFolders {lang}/>
                    <button type="button" onclick={action(fire,"reveal_results",json!({"take":null}))}>{lang.t("เปิดโฟลเดอร์ส่งออก", "Open output folder")}</button>
                    </div>
                </details>
                <details class="panel settings-detail">
                    <summary>{lang.t("การ์ดจอสำหรับคิว", "Graphics devices for the queue")}</summary>
                    <div class="fields">
                    {standby::selector(lang,*standby_mode,{
                        let draft=standby_mode.clone();
                        Callback::from(move |mode|draft.set(mode))
                    },false)}
                    <small class="muted">{lang.t("เลือกโหมดสำหรับคิววิดีโอ แล้วกดบันทึกการตั้งค่า", "Choose a mode for queued video renders, then save settings.")}</small>
                    <PathField {lang} name="lsplug" label={lang.t("ตัวจัดคิว GPU (lsplug.exe)", "GPU coordinator (lsplug.exe)")} kind="program" initial={settings.lsplug_binary.clone()}/>
                    <small class="muted">{lang.t("เว้นว่างเพื่อค้นหา lsplug อัตโนมัติ งาน GPU ต้องใช้ lsplug", "Leave blank to detect lsplug automatically. GPU jobs require lsplug.")}</small>
                    <small class="muted">{lang.t("เว้นว่างเพื่อให้ Tela ใช้การ์ดใบแรก", "Leave empty to use Tela's first detected graphics device.")}</small>
                    {if let Some(status)=&props.status {
                        html!{for status.devices.iter().map(|gpu|html!{<label class="toggle-row">
                            <input type="checkbox" name="gpu" value={gpu.uuid.clone()} checked={gpu_selection.contains(&gpu.uuid)}
                                onchange={toggle_gpu(&gpu_selection,gpu.uuid.clone())}/>
                            {format!("{} · {:.1} GiB",gpu.name,gpu.total_mib as f64/1024.0)}
                        </label>})}
                    } else {Html::default()}}
                    {for settings.gpu_ids.iter().filter(|uuid|props.status.as_ref().is_none_or(|s|!s.devices.iter().any(|gpu|&gpu.uuid==*uuid))).map(|uuid|html!{
                        <label class="toggle-row"><input type="checkbox" name="gpu" checked={gpu_selection.contains(uuid)} value={uuid.clone()}
                            onchange={toggle_gpu(&gpu_selection,uuid.clone())}/>
                        {format!("{uuid} · {}",lang.t("ไม่ออนไลน์","Offline"))}</label>
                    })}
                    </div>
                </details>
                <details class="panel settings-detail">
                    <summary>{lang.t("โมเดลเริ่มต้น", "Default models")}</summary>
                    <div class="fields">
                    {for [
                        ("FL2VA Model","fl2va",&settings.fl2va_model,&models.models,"Auto · FL2VA"),
                        ("Ref2VA Model","ref2va",&settings.ref2va_model,&models.models,"Auto · Ref2VA"),
                        ("H3 Image Model","image",&settings.image_model,&models.models,"Auto · H3 Image"),
                        ("Text Encoder","text_encoder",&settings.text_encoder,&models.encoders,"Auto · Qwen3-VL"),
                        ("Image VAE","image_vae",&settings.image_vae,&models.vaes,"Auto · Image VAE"),
                    ].into_iter().map(|(title,name,value,files,auto)|html!{
                        <label class="field">{title}<select {name}>{file_options(files,value,auto,lang)}</select></label>
                    })}
                    <label class="field">{lang.t("ผู้สร้างชีทตัวละคร 4 มุม", "Character sheet maker")}
                        <select name="sheet_engine">
                            <option value="tela" selected={settings.sheet_engine != "gpt_image"}>{lang.t("Tela · H3 Image Model ข้างบน (เข้าคิว)", "Tela · the H3 Image Model above (queued)")}</option>
                            <option value="gpt_image" selected={settings.sheet_engine == "gpt_image"}>{"GPT Image · ChatGPT"}</option>
                        </select>
                    </label>
                    <Help {lang} topic={lang.t("ค่า Auto", "Automatic model selection")} text={lang.t("ปล่อย Auto เพื่อให้แอปเลือก Model ตามงาน Text Encoder ตาม Model และ GPU และใช้ VAE ตามภาพหรือเสียง ค่าเลือกเองในหน้าเรนเดอร์จะมาก่อนค่าในหน้านี้", "Auto selects the model, text encoder and VAE for the job and device. A selection in the Studio takes precedence.")}/>
                    if !models_error.is_empty(){<p class="error-text">{&*models_error}</p>}
                    <ModelConversion {lang} files={models.models.clone()} ready={*model_root==settings.model_root} after={props.models_changed.clone()}/>
                    </div>
                </details>
                <details class="panel settings-detail">
                    <summary>{lang.t("โมเดลเสียงในเครื่อง (ASR · TTS · Audio)", "Local sound models (ASR · TTS · Audio)")}</summary>
                    <div class="fields">
                    <PathField {lang} name="speech_python" label={lang.t("Python สำหรับ Speech", "Python for speech")} kind="program" initial={settings.speech.python.clone()}/>
                    <SpeechSetup {lang}/>
                    <small class="muted">{lang.t(
                        "แอปหาโมเดลเสียงแต่ละตัวตามลำดับเดียวกัน: พาธที่ตั้งไว้ด้านล่าง → ตัวแปร INGOD_ASR_MODEL / INGOD_THAI_ASR_MODEL / INGOD_TTS_MODEL / INGOD_BANDIT_ONNX → โฟลเดอร์ Models\\ASR, Models\\TTS, Models\\Audio เว้นว่างไว้ถ้าวางไฟล์ในโฟลเดอร์ Models แล้ว ถอดเสียงทำในแอปเองบน CPU ไม่ใช้ Python: เสียงไทยใช้ OpenThai ภาษาอื่นใช้ Whisper",
                        "Each sound model is found in the same order: the path below → INGOD_ASR_MODEL / INGOD_THAI_ASR_MODEL / INGOD_TTS_MODEL / INGOD_BANDIT_ONNX → Models\\ASR, Models\\TTS, Models\\Audio. Leave a path blank when the model is in the Models folder. Speech to text runs inside the app on the CPU, with no Python: Thai uses OpenThai, other languages Whisper.")}</small>
                    <PathField {lang} name="thai_asr_model" label={lang.t("ASR ไทย · โฟลเดอร์ OpenThai2.1-ASR-Edge-20261205 (ไม่บังคับ)", "Thai ASR · OpenThai2.1-ASR-Edge-20261205 folder (optional)")} kind="folder" initial={settings.speech.thai_asr_model.clone()}/>
                    <PathField {lang} name="asr_model" label={lang.t("ASR ภาษาอื่น · โฟลเดอร์ whisper-large-v3-onnx (ไม่บังคับ)", "ASR, other languages · whisper-large-v3-onnx folder (optional)")} kind="folder" initial={settings.speech.asr_model.clone()}/>
                    <fieldset class="drama3-terms" id="openthai-settings">
                        <legend>{"OpenThai2.1 ASR Edge · iApp Technology"}</legend>
                        <small class="muted">{lang.t(
                            "ถอดเสียงไทยบน CPU (ไม่กิน VRAM) โมเดลโดย iApp Technology Co., Ltd. ภายใต้ OpenThai Community License 1.1: ใช้ฟรีเพื่อวิจัย ส่วนตัว ทดสอบ และใช้เชิงพาณิชย์ฟรีเมื่อรายได้รวมทั้งกลุ่มไม่เกิน 10 ล้านดอลลาร์สหรัฐต่อปี (ต้องเก็บหลักฐานรายได้ไว้) องค์กรที่ใหญ่กว่าต้องขอ Enterprise License จาก iApp (sale@iapp.co.th) ก่อนใช้เชิงพาณิชย์",
                            "Thai speech to text on the CPU (no VRAM). Model by iApp Technology Co., Ltd. under the OpenThai Community License 1.1: free for research, personal use and testing, and for commercial use when your whole group earns USD 10 million a year or less (keep revenue records). Larger organisations need an Enterprise License from iApp (sale@iapp.co.th) before commercial use.")}</small>
                        <label class="toggle-row">
                            <input type="checkbox" name="openthai_terms" checked={settings.speech.openthai_terms}/>
                            {lang.t(
                                "ฉันอ่านและยอมรับ OpenThai Community License 1.1 และการใช้ของฉันอยู่ในเงื่อนไขข้างบน",
                                "I have read and accept the OpenThai Community License 1.1, and my use is within the terms above.")}
                        </label>
                        <a href="https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/blob/main/LICENSE" target="_blank" rel="noreferrer">{lang.t("อ่านใบอนุญาตฉบับเต็ม", "Read the full license")}</a>
                    </fieldset>
                    <PathField {lang} name="tts_model" label={lang.t("TTS · โฟลเดอร์ VoxCPM2 (ไม่บังคับ)", "TTS · VoxCPM2 folder (optional)")} kind="folder" initial={settings.speech.tts_model.clone()}/>
                    <PathField {lang} name="stems_model" label={lang.t("Audio · ไฟล์ bandit-v2-multi.onnx (ไม่บังคับ)", "Audio · bandit-v2-multi.onnx file (optional)")} kind="onnx" initial={settings.speech.stems_model.clone()}/>
                    <label class="toggle-row">
                        <input type="checkbox" name="exact_voice" checked={settings.speech.exact_voice}/>
                        {lang.t("ลิปซิงก์ด้วยเสียงโคลนตรงตัว (เสียงพูดตรงทุกคำ ช่วงที่พูดล็อกไว้ไม่มี SFX นอกช่วงนั้น H3 สร้าง SFX)",
                            "Lip-sync with the exact cloned voice (word for word; the spoken part is locked with no sound effects, H3 makes them outside it)")}
                    </label>
                    <small class="muted">{lang.t(
                        "ปิดไว้ (ค่าเริ่มต้น): ส่งเสียง Master ของแต่ละตัวให้ H3 เป็นเสียงอ้างอิง H3 จะพูดบทด้วยเสียงนั้น สร้าง SFX และขยับปากไปพร้อมกัน",
                        "Off (default): each character's Voice Master goes to H3 as a voice reference; H3 speaks the lines in that voice and makes the sound effects and the mouth movement together.")}</small>
                    <fieldset class="drama3-terms" id="drama3-settings">
                        <legend>{"Drama-3 Thai · Built with Fish Audio"}</legend>
                        <small class="muted">{lang.t(
                            "เสียงไทยค่าเริ่มต้นเมื่อติดตั้งแล้ว: ดาวน์โหลดรุ่น Any GPU หรือ Max จากหน้าโมเดล (คลัง Model) วางไว้ใน Models\\TTS\\drama-3-thai และแตก runtime ไว้ในโฟลเดอร์ runtime ข้างใน ค่าเริ่มต้นใช้รุ่น Any GPU เลือกรุ่นอื่นได้ด้านล่าง Voice Master ภาษาไทยจะพูดซ้ำด้วย Drama-3 และบทไทยทุกบรรทัดจะใช้ Drama-3",
                            "The default Thai voice once installed: download the Any GPU or Max edition from its page (Models tab) into Models\\TTS\\drama-3-thai and unzip the runtime into its runtime folder. Any GPU is the default; choose another edition below. Thai Voice Masters are said again with Drama-3, and every Thai line uses it.")}</small>
                        <label class="field">{lang.t("รุ่นที่ใช้พูด", "Edition to speak with")}
                            <select name="drama3_edition">
                                { for [("", "Any GPU (ค่าเริ่มต้น)", "Any GPU (default)"), ("auto", "อัตโนมัติ: รุ่นใหญ่สุดที่การ์ดรับได้", "Auto: the biggest that fits the card"), ("Max", "Max", "Max"), ("Pro", "Pro", "Pro"), ("Turbo", "Turbo", "Turbo")].into_iter().map(|(value, th, en)| html! {
                                    <option value={value} selected={settings.speech.drama3_edition == value}>{lang.t(th, en)}</option>
                                }) }
                            </select>
                        </label>
                        <PathField {lang} name="drama3_runtime" label={lang.t("audiocpp_server.exe (ไม่บังคับ ถ้าอยู่ในโฟลเดอร์ runtime แล้ว)", "audiocpp_server.exe (optional when it is in the runtime folder)")} kind="program" initial={settings.speech.drama3_runtime.clone()}/>
                        <label class="toggle-row">
                            <input type="checkbox" name="drama3_terms" checked={settings.speech.drama3_terms}/>
                            {lang.t(
                                "ฉันยอมรับ Fish Audio Community License: โคลนเฉพาะเสียงของตัวเองหรือเสียงที่เจ้าของยินยอม ไม่แอบอ้างเป็นบุคคลจริง ไม่ใช้สร้างข้อมูลบิดเบือน ฉ้อโกง หรือทำร้ายผู้อื่น",
                                "I accept the Fish Audio Community License: I clone only my own voice or voices whose owners consented, never impersonate a real person, and never use it to deceive, defraud or harm anyone.")}
                        </label>
                        <a href="https://huggingface.co/SanookAi/drama-3-thai/blob/main/LICENSE" target="_blank" rel="noreferrer">{lang.t("อ่านใบอนุญาตฉบับเต็ม", "Read the full license")}</a>
                    </fieldset>
                    </div>
                </details>
                <details class="panel settings-detail">
                    <summary>{lang.t("ขั้นสูง · โมเดลในเครื่องและการตรวจภาพ", "Advanced · Local models and visual checks")}</summary>
                    <div class="fields">
                    <label class="field">{lang.t("Model แปลงพรอมต์ H3 ในเครื่อง", "Local H3 prompt rewriting model")}
                        <input name="prompt_model" ~defaultValue={settings.prompt_model.clone()} placeholder={DEFAULT_PROMPT_MODEL}/>
                    </label>
                    <Help {lang} topic="Text to H3prompt" text={lang.t("โมเดลนี้เขียน H3prompt จากข้อความของคุณตามสกิล h3-prompt-writing ที่ติดตั้งในแอป บทพูดและแท็กเรฟคงเดิมเสมอ ใส่ชื่อโมเดลที่เรียกได้ที่ localhost:1234", "This model writes an H3prompt from your text with the h3-prompt-writing skill installed in the app. Dialogue and reference tags always stay as written. Enter a model name served at localhost:1234.")}/>
                    <PathField {lang} name="cli" label={lang.t("CLI ผู้กำกับ", "Story planner executable")} kind="program" initial={settings.director_cli.clone()}/>
                    <label class="field">{lang.t("โมเดลร่างตอนที่ localhost:1234", "Episode drafting model at localhost:1234")}<input name="agent_model" ~defaultValue={settings.director_model.clone()}/></label>
                    <label class="field">{lang.t("อาร์กิวเมนต์ผู้กำกับ 1 ตัวต่อบรรทัด", "Story planner arguments (one per line)")}<textarea name="args" ~defaultValue={settings.director_args.join("\n")}/></label>
                    <PathField {lang} name="qc_cli" label={lang.t("CLI ตรวจคลิป", "Clip check executable")} kind="program" initial={settings.qc_cli.clone()}/>
                    <label class="field">{lang.t("อาร์กิวเมนต์ CLI ตรวจภาพ 1 ตัวต่อบรรทัด", "Visual review arguments (one per line)")}<textarea name="qc_args" ~defaultValue={settings.qc_args.join("\n")}/></label>
                    </div>
                </details>
                <div class="toolbar settings-actions">
                    <button class="primary" disabled={props.saving}>{lang.t("บันทึกการตั้งค่า", "Save settings")}</button>
                </div>
            </form>
            if !props.diagnostic.is_empty() {
                <section class="panel"><h3>{lang.t("ผลตรวจเครื่อง", "Setup diagnostics")}</h3><pre>{&props.diagnostic}</pre></section>
            }
            <model_panel::ModelLibrary {lang} root={(*model_root).clone()} saved_root={settings.model_root.clone()}
                model_epoch={props.model_epoch} changed={props.models_changed.clone()}/>
            <skills_panel::SkillsPanel {lang}/>
            <update_panel::UpdatePanel {lang}/>
        </section>
    }
}

/// A typed literal makes missing settings visible when the contract changes.
fn read_settings(d: &FormData, brain: BrainSettings) -> Settings {
    Settings {
        brain,
        face_detector: String::new(),
        tela_binary: field(d, "tela"),
        lsplug_binary: field(d, "lsplug"),
        budget: memory::read_budget(d),
        model_root: field(d, "models"),
        diffusion_folder: field(d, "diffusion_folder").trim().to_owned(),
        ffmpeg_binary: field(d, "ffmpeg"),
        ffprobe_binary: field(d, "ffprobe"),
        director_cli: field(d, "cli"),
        director_args: lines(&field(d, "args")),
        director_model: field(d, "agent_model"),
        prompt_model: field(d, "prompt_model"),
        text_encoder: field(d, "text_encoder"),
        qc_cli: field(d, "qc_cli"),
        qc_args: lines(&field(d, "qc_args")),
        fl2va_model: field(d, "fl2va"),
        ref2va_model: field(d, "ref2va"),
        image_model: field(d, "image"),
        image_vae: field(d, "image_vae"),
        sheet_engine: field(d, "sheet_engine"),
        input_folder: field(d, "input_folder"),
        export_folder: field(d, "export_folder"),
        projects_folder: field(d, "projects_folder"),
        speech: SpeechSettings {
            python: field(d, "speech_python"),
            asr_model: field(d, "asr_model"),
            thai_asr_model: field(d, "thai_asr_model"),
            openthai_terms: d.has("openthai_terms"),
            tts_model: field(d, "tts_model"),
            stems_model: field(d, "stems_model"),
            exact_voice: d.has("exact_voice"),
            drama3_runtime: field(d, "drama3_runtime"),
            drama3_terms: d.has("drama3_terms"),
            drama3_edition: field(d, "drama3_edition"),
        },
        audit: audit::read_audit(d),
        // Set from GODO's chat bar; the app keeps the saved text when this page saves.
        godo_instructions: String::new(),
        godo_brain: None,
        gpu_ids: d
            .get_all("gpu")
            .iter()
            .filter_map(|value| value.as_string())
            .collect(),
        model_standby: standby::mode(&field(d, "model_standby")).unwrap_or_default(),
    }
}

#[derive(Properties, PartialEq)]
struct ConvertProps {
    files: Vec<String>,
    ready: bool,
    after: Callback<()>,
    lang: Lang,
}

#[function_component(ModelConversion)]
fn model_conversion(props: &ConvertProps) -> Html {
    let lang = props.lang;
    let model = use_state(String::new);
    let format = use_state(|| String::from("int4"));
    let busy = use_state(|| false);
    let message = use_state(String::new);
    let run = {
        let (model, format, after, busy, message) = (
            (*model).clone(),
            (*format).clone(),
            props.after.clone(),
            busy.clone(),
            message.clone(),
        );
        move |_| {
            busy.set(true);
            message.set(
                lang.t("กำลังแปลงโมเดลด้วย Tela…", "Converting model with Tela…")
                    .into(),
            );
            let args = json!({"model":model,"format":format});
            let (after, busy, message) = (after.clone(), busy.clone(), message.clone());
            spawn_local(async move {
                match invoke::<String>("quantize_model", args).await {
                    Ok(file) => {
                        message.set(format!(
                            "{} · {file}",
                            lang.t("แปลงโมเดลสำเร็จ", "Converted model")
                        ));
                        after.emit(());
                    }
                    Err(error) => message.set(error),
                }
                busy.set(false);
            });
        }
    };
    html! {
        <details class="sub-panel">
            <summary>{lang.t("แปลงโมเดลด้วย Tela", "Convert models with Tela")}</summary>
            <label class="field">{lang.t("Model ต้นฉบับ", "Source model")}
                <select disabled={*busy} onchange={let model=model.clone();move|event:Event|
                    model.set(event.target_unchecked_into::<HtmlSelectElement>().value())}>
                    {file_options(&props.files.iter().filter(|file|{
                        let name=file.to_ascii_lowercase();
                        (name.contains("int8") || name.contains("bf16")) && !name.contains("-int4") && !name.contains("-nvfp4")
                    }).cloned().collect::<Vec<_>>(), &model,lang.t("เลือก Model INT8 / BF16", "Choose an INT8 or BF16 model"),lang)}
                </select>
            </label>
            <label class="field">{lang.t("รูปแบบปลายทาง", "Output format")}
                <select disabled={*busy} onchange={let format=format.clone();move|event:Event|
                    format.set(event.target_unchecked_into::<HtmlSelectElement>().value())}>
                    <option value="int4">{lang.t("INT4 · W4A8 (RTX 30–50 ที่รองรับ)", "INT4 · W4A8 (supported RTX 30–50)")}</option><option value="nvfp4">{"NVFP4 · RTX 50"}</option>
                </select>
            </label>
            <Help {lang} topic={lang.t("แปลง Model", "Convert model")} text={lang.t("สร้างไฟล์ 4-bit ใหม่ในโฟลเดอร์โมเดลและเก็บต้นฉบับไว้ NVFP4 ต้องใช้ RTX 50 สำหรับเรนเดอร์ การใช้ VRAM และความเร็วขึ้นกับขนาดงาน", "Creates a 4-bit copy in the model folder. NVFP4 requires an RTX 50 GPU for rendering.")}/>
            <button type="button" disabled={*busy || model.is_empty() || !props.ready} onclick={run}>{lang.t("แปลง Model", "Convert model")}</button>
            if !message.is_empty(){<p class="muted" role="status">{&*message}</p>}
        </details>
    }
}

fn ready(value: bool, lang: Lang) -> &'static str {
    if value {
        lang.t("พร้อม", "Ready")
    } else {
        lang.t("ยังไม่พร้อม", "Needs setup")
    }
}

fn toggle_gpu(selection: &UseStateHandle<Vec<String>>, id: String) -> Callback<Event> {
    let selection = selection.clone();
    Callback::from(move |event: Event| {
        let mut ids = (*selection).clone();
        if event
            .target_unchecked_into::<web_sys::HtmlInputElement>()
            .checked()
        {
            if !ids.contains(&id) {
                ids.push(id.clone());
            }
        } else {
            ids.retain(|item| item != &id);
        }
        selection.set(ids);
    })
}

#[derive(Properties, PartialEq)]
struct SpeechSetupProps {
    lang: Lang,
}

/// "Install for me": the installer's download step again (uv, Tela, Bandit v2, the speech Python,
/// each pinned) for a step that failed; fills the Python field above.
#[function_component(SpeechSetup)]
fn speech_setup(props: &SpeechSetupProps) -> Html {
    let lang = props.lang;
    let state = use_state(|| None::<Result<String, String>>);
    let busy = use_state(|| false);
    let install = {
        let (state, busy) = (state.clone(), busy.clone());
        Callback::from(move |_: MouseEvent| {
            let (state, busy) = (state.clone(), busy.clone());
            busy.set(true);
            spawn_local(async move {
                let result = match invoke::<Value>("setup_runtimes", json!({})).await {
                    Ok(_) => invoke::<Value>("speech_runtime", json!({}))
                        .await
                        .map(|status| status["python"].as_str().unwrap_or_default().to_owned()),
                    Err(error) => Err(error),
                };
                if let Ok(path) = &result
                    && let Some(input) = web_sys::window()
                        .and_then(|w| w.document())
                        .and_then(|d| d.query_selector("input[name=speech_python]").ok().flatten())
                        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
                {
                    input.set_value(path);
                }
                state.set(Some(result));
                busy.set(false);
            });
        })
    };
    html! {
        <div class="speech-setup">
            <button type="button" class="small" disabled={*busy} onclick={install}>
                if *busy { <span class="spin" aria-hidden="true"></span>{lang.t(" กำลังติดตั้ง… (ราว 1 GB, หลายนาที)", " Installing… (about 1 GB, several minutes)")} }
                else { {lang.t("ติดตั้ง runtime ให้อัตโนมัติ (Tela · Bandit v2 · Python เสียง)", "Install the runtimes for me (Tela · Bandit v2 · speech Python)")} }
            </button>
            {match &*state {
                Some(Ok(path)) => html! {<small class="muted">{format!("{} {path}", lang.t("ติดตั้งแล้ว:", "Installed:"))}</small>},
                Some(Err(error)) => html! {<small class="error-text">{error.clone()}</small>},
                None => Html::default(),
            }}
        </div>
    }
}
