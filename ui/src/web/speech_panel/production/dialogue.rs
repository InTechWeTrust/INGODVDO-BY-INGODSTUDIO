// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use web_sys::HtmlTextAreaElement;

#[derive(Clone, Default, PartialEq)]
struct Draft {
    actor: Option<Id>,
    emotion: String,
    text: String,
    gap: String,
}
type Lines = UseStateHandle<Vec<Draft>>;

#[derive(Properties, PartialEq)]
pub(super) struct DialogueProps {
    pub series: Id,
    pub actors: Vec<Actor>,
    pub lang: Lang,
    pub pending: UseStateHandle<bool>,
    pub ready: bool,
}

fn edit<E: 'static>(
    lines: &Lines,
    index: usize,
    change: impl Fn(&mut Draft, E) + 'static,
) -> Callback<E> {
    let items = lines.clone();
    Callback::from(move |event| {
        let mut next = (*items).clone();
        change(&mut next[index], event);
        items.set(next);
    })
}

fn line(props: &DialogueProps, lines: &Lines, index: usize) -> Option<Value> {
    let row = &lines[index];
    let actor = props.actors.iter().find(|a| Some(a.id) == row.actor)?;
    let delay = if row.gap.is_empty() {
        0
    } else {
        row.gap.parse::<u32>().ok()?
    };
    if row.text.trim().is_empty() || delay > 10000 {
        return None;
    }
    let emotion = if row.emotion.is_empty() {
        "neutral"
    } else {
        &row.emotion
    };
    Some(
        json!({"actor":actor.id,"master":actor.master,"text":row.text,"emotion":emotion,"gap_ms":delay}),
    )
}

fn edit_row(props: &DialogueProps, lines: &Lines, index: usize, play: &Callback<usize>) -> Html {
    let lang = props.lang;
    let row = &lines[index];
    let remove = {
        let lines = lines.clone();
        move |_| {
            let mut next = (*lines).clone();
            next.remove(index);
            lines.set(next);
        }
    };
    let options = [
        ("neutral", "ธรรมชาติ", "Natural"),
        ("joy", "ร่าเริง", "Joyful"),
        ("calm", "ใจเย็น", "Calm"),
        ("anger", "โกรธ", "Angry"),
        ("sad", "เศร้า", "Sad"),
        ("fear", "กลัว", "Afraid"),
        ("whisper", "กระซิบ", "Whisper"),
    ];
    html! {
        <fieldset class="sound-row" disabled={*props.pending}>
            <legend>{format!("{} {}",lang.t("บทที่","Line"),index+1)}</legend>
            <div class="sound-choices">
                <label>{lang.t("ตัวละคร","Character")}
                    <select onchange={edit(lines,index,|r,e:Event|r.actor=e.target_unchecked_into::<HtmlSelectElement>().value().parse().ok())}>
                        <option value="" selected={row.actor.is_none()}>{lang.t("เลือกผู้พูด…","Speaker…")}</option>
                        {for props.actors.iter().map(|a|html!{
                            <option value={a.id.to_string()} selected={row.actor==Some(a.id)}>{&a.title}</option>
                        })}
                    </select>
                </label>
                <label>{lang.t("อารมณ์","Emotion")}
                    <select onchange={edit(lines,index,|r,e:Event|r.emotion=e.target_unchecked_into::<HtmlSelectElement>().value())}>
                        {for options.into_iter().map(|(id,th,en)|html!{
                            <option value={id} selected={row.emotion==id||(id=="neutral" && row.emotion.is_empty())}>{lang.t(th,en)}</option>
                        })}
                    </select>
                </label>
                <label>{lang.t("พักก่อนพูด (ms)","Pause before (ms)")}
                    <input type="number" min="0" max="10000" step="1" placeholder="0" value={row.gap.clone()}
                        oninput={edit(lines,index,|r,e:InputEvent|r.gap=e.target_unchecked_into::<web_sys::HtmlInputElement>().value())}/>
                </label>
            </div>
            <textarea rows="2" maxlength="380" value={row.text.clone()} aria-label={lang.t("คำพูด","Dialogue")}
                placeholder={lang.t("ใส่บทพูด…","Enter dialogue…")}
                oninput={edit(lines,index,|r,e:InputEvent|r.text=e.target_unchecked_into::<HtmlTextAreaElement>().value())}/>
            <div class="toolbar">
                <button type="button" disabled={!props.ready || line(props,lines,index).is_none()} onclick={play.reform(move |_|index)}>{lang.t("พากย์เฉพาะบรรทัด","Render this line")}</button>
                <button type="button" disabled={lines.len()==1} onclick={remove}>{lang.t("ลบบรรทัด","Remove line")}</button>
            </div>
        </fieldset>
    }
}

#[function_component(Dialogue)]
pub(super) fn dialogue(props: &DialogueProps) -> Html {
    let lang = props.lang;
    let lines = use_state_eq(|| vec![Draft::default(), Draft::default()]);
    let output = use_state_eq(|| Output::<Files>::Empty);
    let prepared = (0..lines.len())
        .map(|i| line(props, &lines, i))
        .collect::<Vec<_>>();
    let ready = props.ready && prepared.iter().all(Option::is_some) && !*props.pending;
    let send = {
        let output = output.clone();
        let pending = props.pending.clone();
        let series = props.series;
        Callback::from(move |index: usize| {
            let items = if index < prepared.len() {
                &prepared[index..=index]
            } else {
                &prepared[..]
            };
            if items.iter().all(Option::is_some) {
                run(
                    "dialogue_batch",
                    json!({"series":series,"lines":items}),
                    &output,
                    &pending,
                );
            }
        })
    };
    let add = {
        let lines = lines.clone();
        move |_| {
            let mut next = (*lines).clone();
            next.push(Draft::default());
            lines.set(next);
        }
    };
    html! {
        <details class="sound-box">
            <summary>{lang.t("บทพากย์หลายคน · Voice Master","Multi-speaker dialogue · Voice Master")}</summary>
            if props.actors.is_empty(){
                <p>{lang.t("ผูกเสียงต้นแบบในโปรเจ้ค → ตัวละคร → เสียงพากย์ แล้วโหลดรายชื่อใหม่","Assign a Voice Master under Project → Characters → Voice, then refresh the cast.")}</p>
            }else{
                <small class="muted">{lang.t("ใช้เสียงที่ผูกกับตัวละคร อารมณ์เป็นคำกำกับสำหรับ VoxCPM2 เก็บทั้งเสียงแยกและเสียงรวม สูงสุด 32 บรรทัด รวม 4,000 ตัวอักษร","Uses assigned masters. Emotions guide VoxCPM2. Saves each line and a mix. Limit 32 lines and 4,000 total characters.")}</small>
                {for (0..lines.len()).map(|i|edit_row(props,&lines,i,&send))}
                <div class="toolbar">
                    <button type="button" onclick={add} disabled={*props.pending||lines.len()>=32}>{lang.t("เพิ่มบรรทัด","Add line")}</button>
                    <button type="button" class="primary" disabled={!ready} onclick={send.reform(|_|usize::MAX)}>{lang.t("สร้างเสียงทั้งบท","Render dialogue")}</button>
                </div>
                {previews(&output,lang)}
            }
        </details>
    }
}
