// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::delete_item::ConfirmRemoval;
use super::i18n::Lang;
use super::pickers::PathField;
use super::*;
mod production;
mod shelf;

#[derive(PartialEq, Properties)]
pub struct SpeechProps {
    pub visible: bool,
    pub output: String,
    pub python_ready: bool,
    pub settings: Callback<MouseEvent>,
    pub lang: Lang,
}

enum SpeechStatus {
    Working,
    Saved(&'static str),
    MissingFile,
    Deleted,
    Failed(String),
}

#[derive(Clone, serde::Deserialize)]
struct VoiceFile {
    name: String,
    file: String,
    kind: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    version: u32,
}

pub(super) fn master_fields(lang: Lang, name: &str) -> Html {
    html! {<>
        <label class="field">{lang.t("ชื่อเสียงต้นแบบ", "Voice name")}
            <input name="name" maxlength="100" required=true ~defaultValue={name.chars().take(100).collect::<String>()}/>
        </label>
        <label class="field">{lang.t("ลักษณะเสียง", "Voice description")}
            <input name="style" maxlength="320" placeholder={lang.t("เช่น เสียงผู้ใหญ่โทนอุ่น สำเนียงไทยภาคกลาง", "e.g. warm adult voice, Central Thai accent")} required=true/>
        </label>
        <label class="field">{lang.t("บทตัวอย่าง", "Sample line")}<textarea name="text" maxlength="380" required=true/></label>
    </>}
}

pub(super) fn master_request(data: &FormData) -> Value {
    json!({"name":field(data,"name"),"style":field(data,"style"),
        "text":field(data,"text"),"device":optional(data,"device").unwrap_or_else(|| "cpu".into())})
}

#[function_component(SpeechPanel)]
pub fn speech_panel(props: &SpeechProps) -> Html {
    let lang = props.lang;
    let masters = use_state(Vec::<VoiceMaster>::new);
    let selected = use_state(String::new);
    let busy = use_state(|| false);
    let status = use_state(|| None::<SpeechStatus>);
    let library_error = use_state(String::new);
    let loading_masters = use_state(|| false);
    let master_epoch = use_state(|| 0_u64);
    let voice_outputs = use_state(Vec::<VoiceFile>::new);
    let outputs_error = use_state(String::new);
    let transcript = use_state(|| None::<Transcript>);
    let audio = use_state(String::new);
    let master_device = use_state(SpeechDevice::default);
    let clone_device = use_state(SpeechDevice::default);
    let tab = use_state(|| Tab::Voices);
    let playing = use_state(|| None::<(String, String)>);
    // One search box and one page number for the voice and made-file lists (reset on tab change).
    let query = use_state(String::new);
    let page = use_state(|| 0_usize);
    {
        // Sound starts only from a ▶ press: leaving the page closes the player, so coming back
        // does not start the last file again.
        let playing = playing.clone();
        use_effect_with(props.visible, move |visible| {
            if !*visible {
                playing.set(None);
            }
        });
    }
    let creating = use_state(|| false);
    // Names whose older versions are unfolded.
    let unfolded = use_state(std::collections::BTreeSet::<String>::new);
    let rename = {
        let master_epoch = master_epoch.clone();
        let library_error = library_error.clone();
        Callback::from(move |(command, args): (&'static str, serde_json::Value)| {
            let (epoch, error) = (master_epoch.clone(), library_error.clone());
            spawn_local(async move {
                match invoke::<()>(command, args).await {
                    Ok(()) => epoch.set(*epoch + 1),
                    Err(problem) => error.set(problem),
                }
            });
        })
    };
    {
        let masters = masters.clone();
        let library_error = library_error.clone();
        let loading_masters = loading_masters.clone();
        use_effect_with((props.visible, *master_epoch), move |(visible, _)| {
            let active = Rc::new(Cell::new(true));
            if *visible {
                let current = active.clone();
                loading_masters.set(true);
                library_error.set(String::new());
                spawn_local(async move {
                    let result = invoke("voice_masters", json!({})).await;
                    if current.get() {
                        match result {
                            Ok(list) => masters.set(list),
                            Err(error) => library_error.set(error),
                        }
                        loading_masters.set(false);
                    }
                });
            }
            move || active.set(false)
        });
    }
    {
        let files = voice_outputs.clone();
        let error = outputs_error.clone();
        use_effect_with((props.visible, *master_epoch), move |(visible, _)| {
            let active = Rc::new(Cell::new(true));
            if *visible {
                let current = active.clone();
                spawn_local(async move {
                    let result = invoke("voice_outputs", json!({})).await;
                    if current.get() {
                        match result {
                            Ok(outputs) => {
                                files.set(outputs);
                                error.set(String::new());
                            }
                            Err(problem) => error.set(problem),
                        }
                    }
                });
            }
            move || active.set(false)
        });
    }
    let submit = |command: &'static str| {
        let (masters, selected, busy, status, transcript, audio) = (
            masters.clone(),
            selected.clone(),
            busy.clone(),
            status.clone(),
            transcript.clone(),
            audio.clone(),
        );
        let master_epoch = master_epoch.clone();
        let creating = creating.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if *busy {
                return;
            }
            let element: HtmlFormElement = event.target_unchecked_into();
            let Ok(data) = FormData::new_with_form(&element) else {
                status.set(Some(SpeechStatus::Failed("FormData".into())));
                return;
            };
            let args = match command {
                "speech_transcribe" => {
                    let file = field(&data, "file");
                    if file.trim().is_empty() {
                        status.set(Some(SpeechStatus::MissingFile));
                        return;
                    }
                    let language = field(&data, "language").trim().to_ascii_lowercase();
                    json!({"file":file,"language":language})
                }
                "voice_create_master" => master_request(&data),
                _ => {
                    json!({"master":field(&data,"master"),"text":field(&data,"text"),"device":field(&data,"device")})
                }
            };
            let (masters, selected, busy, status, transcript, audio) = (
                masters.clone(),
                selected.clone(),
                busy.clone(),
                status.clone(),
                transcript.clone(),
                audio.clone(),
            );
            let master_epoch = master_epoch.clone();
            let creating = creating.clone();
            busy.set(true);
            status.set(Some(SpeechStatus::Working));
            spawn_local(async move {
                let result = async {
                    match command {
                        "speech_transcribe" => {
                            let result = invoke::<Transcript>(command, args).await?;
                            transcript.set(Some(result));
                        }
                        "voice_create_master" => {
                            let result = invoke::<VoiceMaster>(command, args).await?;
                            selected.set(result.id.clone());
                            audio.set(result.output.clone());
                            let mut list = (*masters).clone();
                            list.push(result);
                            list.sort_by_key(|voice| voice.name.to_lowercase());
                            masters.set(list);
                            master_epoch.set(*master_epoch + 1);
                            creating.set(false);
                        }
                        _ => {
                            audio.set(invoke(command, args).await?);
                            master_epoch.set(*master_epoch + 1);
                        }
                    }
                    Ok::<_, String>(())
                }
                .await;
                status.set(Some(match result {
                    Ok(()) => SpeechStatus::Saved(if command == "speech_transcribe" {
                        "#speech-transcript"
                    } else {
                        "#speech-narration"
                    }),
                    Err(error) => SpeechStatus::Failed(error),
                }));
                busy.set(false);
            });
        })
    };
    let recycle = |output: bool, id: String| {
        let status = status.clone();
        let busy = busy.clone();
        let epoch = master_epoch.clone();
        let audio = audio.clone();
        let selected = selected.clone();
        Callback::from(move |_| {
            if *busy {
                return;
            }
            let (command, args) = if output {
                ("delete_voice_output", json!({"file":id}))
            } else {
                ("delete_voice_master", json!({"id":id}))
            };
            let status = status.clone();
            let busy = busy.clone();
            let epoch = epoch.clone();
            let audio = audio.clone();
            let selected = selected.clone();
            let id = id.clone();
            busy.set(true);
            spawn_local(async move {
                status.set(Some(match invoke::<()>(command, args).await {
                    Ok(()) => {
                        if output && *audio == id {
                            audio.set(String::new());
                        }
                        if !output && *selected == id {
                            selected.set(String::new());
                        }
                        epoch.set(*epoch + 1);
                        SpeechStatus::Deleted
                    }
                    Err(error) => SpeechStatus::Failed(error),
                }));
                busy.set(false);
            });
        })
    };
    let disabled = *busy || !props.python_ready;
    let device = |current: UseStateHandle<SpeechDevice>| {
        html! {
            <label class="field">{lang.t("อุปกรณ์สร้างเสียง", "Processing device")}<select name="device"
                onchange={let current=current.clone(); move |event: Event| {
                    let select: HtmlSelectElement=event.target_unchecked_into();
                    current.set(if select.value()=="cuda" {SpeechDevice::Cuda} else {SpeechDevice::Cpu});
                }}>
                <option value="cpu" selected={*current==SpeechDevice::Cpu}>{lang.t("CPU (ค่าเริ่มต้น)", "CPU (default)")}</option>
                <option value="cuda" selected={*current==SpeechDevice::Cuda}>{"NVIDIA GPU"}</option>
            </select></label>
        }
    };
    let play = {
        let playing = playing.clone();
        Callback::from(move |item: (String, String)| playing.set(Some(item)))
    };
    let go = |to: Tab| {
        let (tab, query, page) = (tab.clone(), query.clone(), page.clone());
        Callback::from(move |_: MouseEvent| {
            tab.set(to);
            query.set(String::new());
            page.set(0);
        })
    };
    let wanted = query.trim().to_lowercase();
    let found = |text: &str| wanted.is_empty() || text.to_lowercase().contains(&wanted);
    // The search box and the pages, at the top of a list.
    let list_tools = |total: usize, extra: Html| {
        let pages = total.div_ceil(SOUND_PAGE).max(1);
        let current = (*page).min(pages - 1);
        let turn = |to: usize| { let page = page.clone(); Callback::from(move |_: MouseEvent| page.set(to)) };
        html! {
            <div class="snd-tools snd-top">
                <input type="search" placeholder={lang.t("ค้นหาชื่อเสียง บทพูด หรือรหัส", "Search names, lines or IDs")} value={(*query).clone()}
                    oninput={{let (query, page) = (query.clone(), page.clone()); move |e: InputEvent| {
                        query.set(e.target_unchecked_into::<web_sys::HtmlInputElement>().value());
                        page.set(0);
                    }}}/>
                <small class="muted snd-total">{format!("{total} {}", lang.t("รายการ", "items"))}</small>
                if pages > 1 {
                    <span class="snd-pages">
                        <button class="small" disabled={current == 0} onclick={turn(current.saturating_sub(1))} aria-label={lang.t("หน้าก่อน", "Previous page")}>{"‹"}</button>
                        <small>{format!("{}/{pages}", current + 1)}</small>
                        <button class="small" disabled={current + 1 >= pages} onclick={turn(current + 1)} aria-label={lang.t("หน้าถัดไป", "Next page")}>{"›"}</button>
                    </span>
                }
                {extra}
            </div>
        }
    };
    let narrating = masters.iter().find(|voice| !selected.is_empty() && voice.id == *selected);
    // The newest version of each name is listed; older ones when unfolded. Then search and pages.
    let shown_masters: Vec<&VoiceMaster> = masters
        .iter()
        .filter(|voice| {
            let key = voice.name.trim().to_lowercase();
            let newest = masters.iter().filter(|m| m.name.trim().to_lowercase() == key).map(|m| m.version).max();
            (Some(voice.version) == newest || unfolded.contains(&key))
                && (found(&voice.name) || found(&voice.text) || found(&voice.id))
        })
        .collect();
    let master_total = shown_masters.len();
    let master_page = (*page).min(master_total.saturating_sub(1) / SOUND_PAGE);
    let voices_tab = html! {<>
        {list_tools(master_total, html! {<>
            <button type="button" class="small" title={lang.t("เปิดโฟลเดอร์เสียงของแอปใน File Explorer", "Open the app's sound folder in File Explorer")}
                onclick={|_| spawn_local(async { let _ = invoke::<Value>("reveal_folder", json!({"place": "sound_library", "id": null})).await; })}>
                {lang.t("📁 โฟลเดอร์เสียง", "📁 Sound folder")}</button>
            <button class="primary small" onclick={let creating = creating.clone(); move |_| creating.set(!*creating)}
                title={lang.t("เสียงตัวละครที่สร้างไว้ใช้ซ้ำ ผูกกับตัวละครได้ที่ โปรเจ้ค → ตัวละคร → เสียงพากย์", "Reusable character voices. Assign one under Project → Characters → Voice.")}>
                {if *creating { lang.t("ปิดฟอร์ม", "Close form") } else { lang.t("+ สร้างเสียงตัวละคร", "+ New character voice") }}</button>
        </>})}
        if *creating {
            <form class="panel fields snd-form" onsubmit={submit("voice_create_master")}>
                <h3>{lang.t("เสียงตัวละครใหม่", "New character voice")}</h3>
                <p class="muted">{lang.t("บอกลักษณะเสียงและบทตัวอย่าง แอปจะสร้างเสียงต้นแบบเก็บไว้ใช้ซ้ำ", "Describe the voice and give a sample line; the app makes a voice you can reuse.")}</p>
                {master_fields(lang, "")}
                <details class="sub-panel"><summary>{lang.t("การประมวลผล", "Processing options")}</summary>{device(master_device)}</details>
                <div class="snd-form-acts">
                    <button type="button" onclick={let creating = creating.clone(); move |_| creating.set(false)}>{lang.t("ยกเลิก", "Cancel")}</button>
                    <button class="primary" {disabled}>{lang.t("สร้างและบันทึกเสียง", "Create & save voice")}</button>
                </div>
            </form>
        }
        if !library_error.is_empty() {
            <div class="q-flag">
                <span>{lang.t("โหลดเสียงตัวละครไม่ได้", "Could not load the character voices.")}</span>
                <button type="button" onclick={let epoch=master_epoch.clone(); move |_| epoch.set(*epoch + 1)}>{lang.t("โหลดใหม่", "Reload")}</button>
            </div>
            <details><summary>{lang.t("รายละเอียด", "Details")}</summary><pre>{&*library_error}</pre></details>
        } else if *loading_masters && masters.is_empty() {
            <p role="status" class="muted">{lang.t("กำลังโหลดเสียงตัวละคร…", "Loading character voices…")}</p>
        } else if masters.is_empty() && !*creating {
            <div class="snd-empty">
                <b>{lang.t("ยังไม่มีเสียงตัวละคร", "No character voices yet")}</b>
                <p class="muted">{lang.t("สร้างเสียงแรกจากคำบรรยายลักษณะเสียง แล้วใช้พากย์บทของตัวละครได้ทุกตอน", "Make the first one from a description, then use it for that character's lines in every episode.")}</p>
            </div>
        }
        <ul class="snd-list">
            {for shown_masters.iter().skip(master_page * SOUND_PAGE).take(SOUND_PAGE).map(|voice| {
                let id = voice.id.clone();
                let key = voice.name.trim().to_lowercase();
                let siblings = masters.iter().filter(|m| m.name.trim().to_lowercase() == key).count();
                let newest = masters.iter().filter(|m| m.name.trim().to_lowercase() == key).all(|m| m.version <= voice.version);
                let pick = { let selected = selected.clone(); let id = id.clone(); move |_| selected.set(id.clone()) };
                let listen = { let play = play.clone(); let item = (voice.name.clone(), voice.file.clone()); move |_| play.emit(item.clone()) };
                html! {
                    <li key={id.clone()} class={classes!("snd-row", (*selected == id).then_some("on"))}>
                        <button class="snd-play" aria-label={lang.t("ฟัง", "Play")} onclick={listen}>{"▶"}</button>
                        <div class="snd-name">
                            <b>{&voice.name}
                                if siblings > 1 { <span class="version-tag">{format!("v{}", voice.version)}</span> }
                                <crate::web::versions::IdTag id={format!("VM-{}", id.chars().take(6).collect::<String>().to_uppercase())} {lang}/>
                                <crate::web::versions::Rename {lang} value={voice.name.clone()}
                                    on_save={let (rename, id) = (rename.clone(), id.clone()); Callback::from(move |name: String| rename.emit(("rename_voice_master", json!({"id": id, "name": name}))))}/>
                            </b>
                            <small title={voice.text.clone()}>{lang.t("เสียงตัวละคร", "Character voice")}{format!(" · {}", voice.text)}
                                if siblings > 1 && newest {
                                    {" · "}
                                    <button type="button" class="link-button" onclick={let (unfolded, key) = (unfolded.clone(), key.clone()); move |_| {
                                        let mut open = (*unfolded).clone();
                                        if !open.remove(&key) { open.insert(key.clone()); }
                                        unfolded.set(open);
                                    }}>
                                        {if unfolded.contains(&key) { lang.t("ซ่อนเวอร์ชันเก่า", "Hide older versions").to_owned() }
                                         else { format!("🕘 {} ({})", lang.t("เวอร์ชันเก่า", "Older versions"), siblings - 1) }}
                                    </button>
                                }
                            </small>
                        </div>
                        <button class="small" onclick={pick} title={lang.t("พากย์บทด้วยเสียงนี้", "Speak a line in this voice")}>{lang.t("🎙 พากย์บท", "🎙 Speak a line")}</button>
                        <ConfirmRemoval kind="voice-master" item_id={Some(id.clone())} icon_only=true
                            name={voice.name.clone()} disabled={*busy} {lang}
                            label={lang.t("ลบเสียงตัวละคร", "Delete character voice")}
                            detail={lang.t("เสียงนี้จะถูกนำออกจากคลังเสียงตัวละคร", "This voice leaves the character voice shelf.")}
                            on_confirm={recycle(false, id.clone())}/>
                    </li>
                }
            })}
        </ul>
        if let Some(voice) = narrating {
            <form class="panel fields snd-form" onsubmit={submit("voice_clone")}>
                <input type="hidden" name="master" value={voice.id.clone()}/>
                <h3>{format!("{} · {}", lang.t("พากย์บทด้วยเสียง", "Speak a line as"), voice.name)}</h3>
                <label class="field">{lang.t("บทพากย์", "Line to speak")}<textarea name="text" maxlength="1800" required=true/></label>
                <details class="sub-panel"><summary>{lang.t("การประมวลผล", "Processing options")}</summary>{device(clone_device)}</details>
                <div class="snd-form-acts">
                    <button type="button" onclick={let selected = selected.clone(); move |_| selected.set(String::new())}>{lang.t("ปิด", "Close")}</button>
                    <button class="primary" {disabled}>{lang.t("สร้างเสียงพากย์", "Make the audio")}</button>
                </div>
            </form>
        }
        if props.visible && !audio.is_empty() {
            <section class="panel snd-latest" id="speech-narration">
                <b>{lang.t("เสียงล่าสุดที่สร้าง", "Latest generated audio")}</b>
                <audio aria-label={lang.t("ฟังเสียงที่สร้าง", "Listen to generated voice")} controls=true preload="none" src={asset_url(&audio)}/>
                <a href={asset_url(&audio)} download="voice.wav">{lang.t("ดาวน์โหลด WAV", "Download WAV")}</a>
                <ConfirmRemoval kind="voice-preview" name={voice_file_name(&audio).to_owned()} icon_only=true
                    disabled={*busy} {lang} label={lang.t("ลบไฟล์เสียง", "Delete audio file")}
                    detail={lang.t("ไฟล์เสียงที่เลือกจะถูกนำออกจากโฟลเดอร์ผลลัพธ์", "The selected audio file will be removed from the output folder.")}
                    on_confirm={recycle(true, (*audio).clone())}/>
            </section>
        }
        <h3 class="snd-sub">{lang.t("ไฟล์เสียงตัวละครในโฟลเดอร์", "Voice files in your folders")}</h3>
        <shelf::Shelf shelf="voice" visible={props.visible} {lang} play={play.clone()} search={Some((*query).clone())}/>
    </>};
    let shown_outputs: Vec<&VoiceFile> = voice_outputs
        .iter()
        .filter(|file| found(&file.name) || found(&file.label))
        .collect();
    let output_total = shown_outputs.len();
    let output_page = (*page).min(output_total.saturating_sub(1) / SOUND_PAGE);
    let made_tab = html! {<>
        {list_tools(output_total, html! {
            <button type="button" class="small" disabled={*busy} onclick={let epoch=master_epoch.clone(); move |_| epoch.set(*epoch + 1)}
                title={props.output.clone()}>{lang.t("อ่านใหม่", "Refresh")}</button>
        })}
        if !outputs_error.is_empty() {
            <p class="error-text" role="alert">{&*outputs_error}</p>
        } else if voice_outputs.is_empty() {
            <div class="snd-empty"><b>{lang.t("ยังไม่มีไฟล์ที่สร้าง", "Nothing made yet")}</b>
                <p class="muted">{lang.t("เสียงที่สร้างจากแท็บเสียงตัวละครจะมาอยู่ที่นี่", "Audio you make on the character voice tab lands here.")}</p></div>
        }
        <ul class="snd-list">
            {for shown_outputs.iter().skip(output_page * SOUND_PAGE).take(SOUND_PAGE).map(|file| {
                let listen = { let play = play.clone(); let item = (file.name.clone(), file.file.clone()); move |_| play.emit(item.clone()) };
                html! {
                    <li key={file.file.clone()} class="snd-row" data-voice-file={file.name.clone()}>
                        <button class="snd-play" aria-label={lang.t("ฟัง", "Play")} onclick={listen}>{"▶"}</button>
                        <div class="snd-name"><b>{if file.label.is_empty() { file.name.clone() } else { file.label.clone() }}
                                if file.version > 0 { <span class="version-tag">{format!("v{}", file.version)}</span> }
                                <crate::web::versions::IdTag id={crate::web::versions::short_id("VO", &file.name)} {lang}/>
                                <crate::web::versions::Rename {lang} value={file.label.clone()}
                                    on_save={let (rename, name) = (rename.clone(), file.name.clone()); Callback::from(move |label: String| rename.emit(("rename_voice_output", json!({"file": name, "name": label}))))}/>
                            </b>
                            <small>{if file.kind == "voice_master" {lang.t("เสียงตัวละคร", "Character voice")} else {lang.t("เสียงพากย์", "Spoken line")}}{format!(" · {}", file.name)}</small></div>
                        <a class="snd-link" href={asset_url(&file.file)} download={file.name.clone()}>{lang.t("ดาวน์โหลด", "Download")}</a>
                        <ConfirmRemoval kind="voice-file" item_id={Some(file.name.clone())} icon_only=true
                            name={file.name.clone()} disabled={*busy} {lang}
                            label={lang.t("ลบไฟล์เสียง", "Delete audio file")}
                            detail={lang.t("ไฟล์เสียงที่เลือกจะถูกนำออกจากโฟลเดอร์ผลลัพธ์", "The selected audio file will be removed from the output folder.")}
                            on_confirm={recycle(true, file.file.clone())}/>
                    </li>
                }
            })}
        </ul>
    </>};
    let words_tab = html! {<>
        <div class="snd-words">
            <form class="panel fields snd-form" onsubmit={submit("speech_transcribe")}>
                <h3>{lang.t("ถอดเสียงเป็นซับ", "Speech to subtitles")}</h3>
                <p class="muted">{lang.t("เลือกคลิปหรือไฟล์เสียง แอปจะเขียนข้อความและไฟล์ SRT ให้ ทำงานบน CPU", "Pick a clip or audio file; the app writes the text and an SRT file on the CPU.")}</p>
                <PathField name="file" label={lang.t("คลิปหรือไฟล์เสียง", "Video or audio file")} kind="media" {lang}/>
                <label class="field">{lang.t("ภาษาที่พูด", "Spoken language")}
                    <input name="language" list="speech-languages" pattern="[a-zA-Z]{2,3}" placeholder={lang.t("ให้แอปดูเอง", "Let the app tell")} maxlength="3"/>
                    <datalist id="speech-languages">
                        <option value="th">{lang.t("ไทย", "Thai")}</option>
                        <option value="en">{lang.t("อังกฤษ", "English")}</option>
                        <option value="zh">{lang.t("จีน", "Chinese")}</option>
                        <option value="ja">{lang.t("ญี่ปุ่น", "Japanese")}</option>
                        <option value="ko">{lang.t("เกาหลี", "Korean")}</option>
                    </datalist>
                </label>
                <div class="snd-form-acts"><button class="primary" disabled={*busy}>{lang.t("เริ่มถอดเสียง", "Start")}</button></div>
            </form>
            if let Some(result) = transcript.as_ref() {
                <section class="panel fields snd-form" id="speech-transcript">
                    <div class="snd-bar">
                        <h3>{lang.t("ข้อความที่ถอดได้", "Transcript")}</h3>
                        <a class="snd-link" href={asset_url(&result.subtitle)} download="subtitles.srt">{lang.t("ดาวน์โหลด SRT", "Download SRT")}</a>
                    </div>
                    <textarea readonly=true rows="8" value={result.text.clone()} aria-label={lang.t("ข้อความที่ถอดได้", "Transcript")}/>
                    <code>{&result.subtitle}</code>
                </section>
            }
        </div>
        <production::Production visible={props.visible && *tab == Tab::Words} ready={props.python_ready && !*busy} {lang}/>
    </>};
    html! {
        <section class="snd-page" hidden={!props.visible}>
            <header class="q-head">
                <div>
                    <h1>{lang.t("คลังเสียง", "Sound library")}</h1>
                    <p class="muted">{lang.t("เสียงตัวละคร BGM เพลง และเอฟเฟกต์ในที่เดียว ผูกโฟลเดอร์ที่เก็บไฟล์ไว้ แอปจะอ่านให้เอง ไม่ย้ายหรือลบไฟล์ของคุณ",
                        "Character voices, BGM, music and effects in one place. Keep your folders where they are; the app reads them and never moves or deletes your files.")}</p>
                </div>
                <button onclick={go(Tab::Words)}>{lang.t("ถอดเสียง · ทำซับ", "Transcribe · Subtitles")}</button>
            </header>
            if !props.python_ready {
                <div class="q-flag">
                    <span>{lang.t("สร้างเสียงด้วย VoxCPM2 ต้องตั้ง Python ก่อน (ถอดเสียง แยกเสียง ฟัง และจัดไฟล์ใช้ได้เลย)", "Making voices with VoxCPM2 needs Python first (transcribing, splitting sound, playing and organising work now).")}</span>
                    <button onclick={props.settings.clone()}>{lang.t("เปิดการตั้งค่า", "Open settings")}</button>
                </div>
            }
            if let Some(status) = status.as_ref() {{status_view(status, lang)}}
            <nav class="snd-tabs" role="tablist" aria-label={lang.t("ชั้นในคลังเสียง", "Library shelves")}>
                {for Tab::ALL.into_iter().map(|item| html! {
                    <button role="tab" aria-selected={(*tab == item).to_string()} class={classes!((*tab == item).then_some("on"))}
                        onclick={go(item)}>
                        {item.label(lang)}
                        {match item {
                            Tab::Voices if !masters.is_empty() => html!{<span class="q-count">{masters.len()}</span>},
                            Tab::Made if !voice_outputs.is_empty() => html!{<span class="q-count">{voice_outputs.len()}</span>},
                            _ => Html::default(),
                        }}
                    </button>
                })}
            </nav>
            // Only this part scrolls: the heading, the shelves and the player stay where they are.
            <div class="snd-body">
            {match *tab {
                Tab::Voices => voices_tab,
                Tab::Bgm => html! {<shelf::Shelf key="bgm" shelf="bgm" visible={props.visible} {lang} play={play.clone()}/>},
                Tab::Music => html! {<shelf::Shelf key="music" shelf="music" visible={props.visible} {lang} play={play.clone()}/>},
                Tab::Effects => html! {<shelf::Shelf key="effects" shelf="effects" visible={props.visible} {lang} play={play.clone()}/>},
                Tab::Made => made_tab,
                Tab::Words => words_tab,
            }}
            </div>
            if props.visible {
                if let Some((title, path)) = playing.as_ref() {
                    <div class="snd-player" role="region" aria-label={lang.t("กำลังเล่น", "Now playing")}>
                        <span class="snd-player-name"><small>{lang.t("กำลังเล่น", "Now playing")}</small><b>{title}</b></span>
                        <audio key={path.clone()} controls=true autoplay=true src={asset_url(path)}/>
                        <button class="godo-icon" aria-label={lang.t("ปิดตัวเล่น", "Close player")}
                            onclick={let playing = playing.clone(); move |_| playing.set(None)}>{"×"}</button>
                    </div>
                }
            }
        </section>
    }
}

/// Rows per page in the sound lists.
const SOUND_PAGE: usize = 20;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Voices,
    Bgm,
    Music,
    Effects,
    Made,
    Words,
}

impl Tab {
    const ALL: [Self; 6] = [Self::Voices, Self::Bgm, Self::Music, Self::Effects, Self::Made, Self::Words];

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Voices => lang.t("เสียงตัวละคร", "Character voices"),
            Self::Bgm => "BGM",
            Self::Music => lang.t("เพลง", "Music"),
            Self::Effects => lang.t("เอฟเฟกต์ (SFX)", "SFX"),
            Self::Made => lang.t("ไฟล์ที่สร้าง", "Made in the app"),
            Self::Words => lang.t("ซับและบทพากย์", "Subtitles & dialogue"),
        }
    }
}

fn voice_file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn status_view(status: &SpeechStatus, lang: Lang) -> Html {
    match status {
        SpeechStatus::Working => {
            html! {<p role="status" class="snd-note">{lang.t("กำลังประมวลผลเสียงในเครื่อง…", "Processing audio on this device…")}</p>}
        }
        SpeechStatus::Saved(target) => html! {
            <p role="status" class="snd-note">{lang.t("บันทึกผลแล้ว", "Result saved.")}
                <a href={*target}>{lang.t("ดูผลลัพธ์", "View result")}</a>
            </p>
        },
        SpeechStatus::MissingFile => {
            html! {<p role="alert" class="error-text">{lang.t("เลือกวิดีโอหรือไฟล์เสียงก่อนถอดเสียง", "Choose a video or audio file to transcribe.")}</p>}
        }
        SpeechStatus::Deleted => html! {
            <p role="status" class="snd-note">{lang.t("ย้ายไฟล์เสียงไปพื้นที่กู้คืนแล้ว", "Audio moved to recovery storage.")}</p>
        },
        SpeechStatus::Failed(error) => html! {<div>
            <p role="alert" class="error-text">{lang.t("ประมวลผลเสียงไม่สำเร็จ", "Audio processing failed.")}</p>
            <details><summary>{lang.t("รายละเอียด", "Details")}</summary><pre>{error}</pre></details>
        </div>},
    }
}
