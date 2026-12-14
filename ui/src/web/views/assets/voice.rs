// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use crate::web::speech_panel::{master_fields, master_request};
use std::collections::BTreeMap;

type Links = Vec<(Id, String)>;
type Names = Result<BTreeMap<Id, String>, String>;

async fn bindings(series: Id) -> Result<Links, String> {
    invoke("character_voices", json!({"series":series})).await
}

// One query per character library, regardless of the number of cards.
#[hook]
pub(super) fn use_bindings(query: Option<(Id, u64, u64)>) -> UseStateHandle<Names> {
    let names = use_state_eq(|| Ok(BTreeMap::new()));
    let output = names.clone();
    use_effect_with(query, move |query| {
        let active = Rc::new(Cell::new(true));
        output.set(Ok(BTreeMap::new()));
        if let Some((series, ..)) = *query {
            let current = active.clone();
            spawn_local(async move {
                let result = async {
                    let links = bindings(series).await?;
                    if links.is_empty() {
                        return Ok(BTreeMap::new());
                    }
                    let masters: Vec<VoiceMaster> = invoke("voice_masters", json!({})).await?;
                    let voices: BTreeMap<_, _> =
                        masters.into_iter().map(|v| (v.id, v.name)).collect();
                    Ok(links
                        .into_iter()
                        .filter_map(|(id, m)| voices.get(&m).map(|n| (id, n.clone())))
                        .collect())
                }
                .await;
                if current.get() {
                    output.set(result);
                }
            });
        }
        move || active.set(false)
    });
    names
}

#[derive(Properties, PartialEq)]
pub(super) struct VoiceProps {
    pub series: Id,
    pub asset: Id,
    pub title: String,
    pub lang: Lang,
    pub close: Callback<()>,
}

#[derive(Clone)]
struct DialogState {
    busy: UseStateHandle<bool>,
    assigned: UseStateHandle<String>,
    selected: UseStateHandle<String>,
    voices: UseStateHandle<Vec<VoiceMaster>>,
    wav: UseStateHandle<String>,
    error: UseStateHandle<String>,
    message: UseStateHandle<&'static str>,
}

impl DialogState {
    fn start(&self) {
        self.busy.set(true);
        self.message.set("");
        self.error.set(String::new());
        self.wav.set(String::new());
    }

    fn finish(&self, result: Result<&'static str, String>) {
        match result {
            Ok(message) => self.message.set(message),
            Err(error) => self.error.set(error),
        }
        self.busy.set(false);
    }
}

#[derive(Clone, Copy)]
enum Task {
    Create,
    Assign,
    Speak,
}

async fn perform(
    state: &DialogState,
    series: Id,
    asset: Id,
    lang: Lang,
    task: Task,
    data: FormData,
) -> Result<&'static str, String> {
    match task {
        Task::Create => {
            let voice: VoiceMaster = invoke("voice_create_master", master_request(&data)).await?;
            state.selected.set(voice.id.clone());
            let mut list = (*state.voices).clone();
            list.push(voice);
            state.voices.set(list);
            Ok(lang.t(
                "สร้างเสียงแล้ว ฟังตัวอย่างแล้วกดบันทึกเสียงประจำตัวละคร",
                "Voice created. Listen to the sample and save the assignment.",
            ))
        }
        Task::Assign => {
            let choice = (*state.selected).clone();
            let master = (!choice.is_empty()).then_some(&choice);
            invoke::<()>(
                "assign_character_voice",
                json!({"series":series,"asset":asset,"master":master}),
            )
            .await?;
            state.assigned.set(choice);
            Ok(lang.t("บันทึกเสียงประจำตัวละครแล้ว", "Voice assignment saved."))
        }
        Task::Speak => {
            let wav: String = invoke(
                "speak_character",
                json!({"series":series,"asset":asset,"master":&*state.assigned,"text":field(&data,"text")}),
            )
            .await?;
            state.wav.set(wav);
            Ok(lang.t(
                "บันทึก WAV แล้ว เลือกใช้จากคลังอ้างอิง → สื่ออื่น",
                "WAV saved in Project references → Other media.",
            ))
        }
    }
}

#[function_component(VoiceDialog)]
pub(super) fn voice_dialog(props: &VoiceProps) -> Html {
    let (series, asset, lang) = (props.series, props.asset, props.lang);
    let dialog = use_node_ref();
    let state = DialogState {
        busy: use_state_eq(|| true),
        assigned: use_state_eq(String::new),
        selected: use_state_eq(String::new),
        voices: use_state_eq(Vec::new),
        wav: use_state_eq(String::new),
        error: use_state_eq(String::new),
        message: use_state_eq(|| ""),
    };
    {
        let dialog = dialog.clone();
        let state = state.clone();
        use_effect_with((), move |_| {
            if let Some(node) = dialog.cast::<HtmlDialogElement>() {
                let _ = node.show_modal();
            }
            spawn_local(async move {
                let result = async {
                    let links = bindings(series).await?;
                    if let Some((_, voice)) = links.into_iter().find(|(id, _)| *id == asset) {
                        state.assigned.set(voice.clone());
                        state.selected.set(voice);
                    }
                    state.voices.set(invoke("voice_masters", json!({})).await?);
                    Ok("")
                }
                .await;
                state.finish(result);
            });
        });
    }
    let busy = *state.busy;
    let close = {
        let done = props.close.clone();
        let dialog = dialog.clone();
        Callback::from(move |()| {
            if !busy {
                if let Some(d) = dialog.cast::<HtmlDialogElement>() {
                    d.close();
                }
                done.emit(());
            }
        })
    };
    let submit = |task: Task| {
        let state = state.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if *state.busy {
                return;
            }
            let element = event.target_unchecked_into::<HtmlFormElement>();
            let Ok(data) = FormData::new_with_form(&element) else {
                state
                    .error
                    .set(lang.t("อ่านข้อมูลไม่สำเร็จ", "Could not read this form.").into());
                return;
            };
            state.start();
            let state = state.clone();
            spawn_local(async move {
                state.finish(perform(&state, series, asset, lang, task, data).await);
            });
        })
    };
    let preview = state.voices.iter().find(|v| v.id == *state.selected);
    let changed = *state.selected != *state.assigned;
    let choose = {
        let state = state.clone();
        move |event: Event| {
            state
                .selected
                .set(event.target_unchecked_into::<HtmlSelectElement>().value());
            state.message.set("");
            state.wav.set(String::new());
        }
    };
    html! {
        <dialog ref={dialog} class="asset-editor-dialog" aria-labelledby="character-voice-title"
            oncancel={let close=close.clone(); move |event:Event| {event.prevent_default();close.emit(());}}>
            <div class="fields">
                <h2 id="character-voice-title">{format!("{} · {}",lang.t("เสียงพากย์","Voice"),props.title)}</h2>
                <p class="muted">{lang.t("ใช้เสียงเดียวกันกับตัวละครชื่อนี้ทุกเวอร์ชันในโปรเจ้คนี้","All versions of this character in this project share this voice.")}</p>
                <details class="sub-panel" open={state.voices.is_empty() && !busy}>
                    <summary>{lang.t("สร้างเสียงต้นแบบใหม่","Create a Voice Master")}</summary>
                    <form class="fields" onsubmit={submit(Task::Create)}>
                        {master_fields(lang,&props.title)}
                        <button type="submit" disabled={busy}>{lang.t("สร้างและเก็บเสียงต้นแบบด้วย CPU","Create & save master on CPU")}</button>
                    </form>
                </details>
                <form class="fields" onsubmit={submit(Task::Assign)}>
                    <label class="field">{lang.t("เสียงต้นแบบ","Voice Master")}
                        <select disabled={busy} onchange={choose}>
                            <option value="" selected={state.selected.is_empty()}>{lang.t("ไม่ผูกเสียง","Unassigned")}</option>
                            if !state.selected.is_empty() && preview.is_none() {
                                <option value={(*state.selected).clone()} selected=true disabled=true>{lang.t("ไม่พบเสียงเดิม เลือกใหม่หรือยกเลิกการผูก","Missing voice. Replace or unlink it.")}</option>
                            }
                            {for state.voices.iter().map(|v|html!{
                                <option value={v.id.clone()} selected={v.id==*state.selected}>{&v.name}</option>
                            })}
                        </select>
                    </label>
                    if let Some(v)=preview {
                        <audio key={v.id.clone()} style="width:100%" controls=true preload="none" src={asset_url(&v.file)}/>
                    }
                    <button type="submit" class="primary" disabled={busy||!changed}>
                        {if state.selected.is_empty() {lang.t("ยกเลิกการผูกเสียง","Unlink voice")} else {lang.t("บันทึกเสียงประจำตัวละคร","Save character voice")}}
                    </button>
                </form>
                if !state.assigned.is_empty() && !changed && preview.is_some() {
                    <form class="fields" onsubmit={submit(Task::Speak)}>
                        <label class="field">{lang.t("บทพูดของตัวละคร","Character dialogue")}
                            <textarea name="text" required=true maxlength="1800" rows="3" disabled={busy}/>
                        </label>
                        <button type="submit" disabled={busy}>{lang.t("พากย์ด้วย CPU และเพิ่ม WAV ในโปรเจ้ค","Narrate on CPU & save WAV to project")}</button>
                    </form>
                }
                if busy {<p role="status">{lang.t("กำลังทำงาน…","Working…")}</p>}
                if !state.message.is_empty() {<p role="status">{*state.message}</p>}
                if !state.error.is_empty() {<p class="error-text" role="alert">{&*state.error}</p>}
                if !state.wav.is_empty() {
                    <audio key={(*state.wav).clone()} style="width:100%" controls=true preload="none" src={asset_url(&state.wav)}/>
                }
                <div class="asset-editor-actions"><button type="button" disabled={busy} onclick={close.reform(|_|())}>{lang.t("ปิด","Close")}</button></div>
            </div>
        </dialog>
    }
}
