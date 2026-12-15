// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[derive(Properties, PartialEq)]
pub(super) struct InspectProps {
    pub series: Id,
    pub takes: Vec<Clip>,
    pub model: ingod_contracts::SoundModelStatus,
    pub lang: Lang,
    pub pending: UseStateHandle<bool>,
}

#[derive(Deserialize, PartialEq)]
struct Checked {
    take: Id,
    transcript: String,
    comparison: Option<Match>,
    rms_dbfs: f64,
    language: String,
}
#[derive(Deserialize, PartialEq)]
struct Match {
    changes: usize,
    similarity: usize,
    lines: Vec<Compared>,
}
#[derive(Deserialize, PartialEq)]
struct Compared {
    expected: String,
    heard: String,
    changes: usize,
}

fn report(result: &Checked, lang: Lang) -> Html {
    let Some(score) = &result.comparison else {
        return html! {
            <div class="sound-results">
                <strong>{format!("{} #{} · {:.1} dBFS",lang.t("เทค","Take"),result.take,result.rms_dbfs)}</strong>
                <p role="status">{lang.t("ข้อความที่ถอดยาวเกิน 16,384 ตัวอักษร จึงแสดงผลฉบับเต็มโดยไม่ให้คะแนน ลองเลือกเทคที่สั้นลง",
                    "The transcript exceeds 16,384 characters. Full text is shown without a score. Try a shorter take.")}</p>
                <p>{format!("ASR · {} · {}",result.language,result.transcript)}</p>
            </div>
        };
    };
    html! {
        <div class="sound-results">
            <strong>{format!("{} #{} · {} {}% · {} {} · {:.1} dBFS",lang.t("เทค","Take"),result.take,
                lang.t("ตรงกัน","Similarity"),score.similarity,score.changes,lang.t("ตัวอักษรต่าง","character edits"),result.rms_dbfs)}</strong>
            if result.transcript.is_empty() {
                <p class="error-text">{lang.t("ไม่พบคำพูดในเทคนี้","No speech detected in this take.")}</p>
            } else {
                <p>{format!("ASR · {} · {}",result.language,result.transcript)}</p>
            }
            if result.rms_dbfs < -38.0 {
                <small class="error-text">{lang.t("ระดับเสียงรวมค่อนข้างต่ำ ตรวจระดับเสียงพากย์อีกครั้ง","Low overall level. Check dialogue volume.")}</small>
            }
            <ol>{for score.lines.iter().map(|l| html!{
                <li class={classes!((l.changes>0).then_some("sound-mismatch"))}>
                    {&l.expected}
                    if l.changes>0 { <small>{format!("{} {} · {} {}", lang.t("ต่าง","Edits"),l.changes,lang.t("ได้ยิน","Heard"),
                        if l.heard.is_empty() {"—"} else {&l.heard})}</small> }
                </li>
            })}</ol>
            <small class="muted">{lang.t("เทียบข้อความโดยไม่คิดช่องว่างหรือเครื่องหมาย การแบ่งบรรทัดเป็นค่าประมาณ ไม่เปลี่ยนสถานะตรวจรับเทค",
                "Ignores spaces and punctuation. ASR line boundaries are approximate. Take approval is unchanged.")}</small>
        </div>
    }
}

#[function_component(Inspect)]
pub(super) fn inspect(props: &InspectProps) -> Html {
    let lang = props.lang;
    let take = use_state_eq(|| None::<Id>);
    let series = props.series;
    let script = use_state_eq(String::new);
    let language = use_state_eq(String::new);
    let file = use_state_eq(String::new);
    let model = use_state_eq(|| props.model.clone());
    let picked = use_state_eq(String::new);
    let adopt = use_state_eq(|| Output::<ingod_contracts::SoundModelStatus>::Empty);
    if let Output::Done(found) = &*adopt
        && *found != *model
    {
        model.set(found.clone());
    }
    let stems = use_state_eq(|| Output::<Files>::Empty);
    let qc = use_state_eq(|| Output::<Checked>::Empty);
    // Checking a take and splitting sound run in the app itself: no Python needed.
    let disabled = *props.pending;
    let choose = {
        let (take, script, qc, stems, takes) = (
            take.clone(),
            script.clone(),
            qc.clone(),
            stems.clone(),
            props.takes.clone(),
        );
        move |e: Event| {
            let id = e
                .target_unchecked_into::<HtmlSelectElement>()
                .value()
                .parse::<Id>()
                .ok();
            let words = takes
                .iter()
                .find(|clip| Some(clip.id) == id)
                .map(|clip| clip.script.clone())
                .unwrap_or_default();
            take.set(id);
            script.set(words);
            qc.set(Output::Empty);
            stems.set(Output::Empty);
        }
    };
    let check = {
        let pending = props.pending.clone();
        let (qc, take, script, language) = (qc.clone(), *take, script.clone(), language.clone());
        move |_| {
            run(
                "check_dialogue",
                json!({"series":series,"take":take,"script":&*script,
            "language":(!language.is_empty()).then_some(&*language)}),
                &qc,
                &pending,
            )
        }
    };
    let separate = {
        let pending = props.pending.clone();
        let (stems, take, file) = (stems.clone(), *take, file.clone());
        move |_| {
            run(
                "separate_stems",
                json!({"series":series,"take":take,
            "file":take.is_none().then_some(&*file)}),
                &stems,
                &pending,
            )
        }
    };
    let use_picked = {
        let (pending, adopt, picked) = (props.pending.clone(), adopt.clone(), picked.clone());
        move |_| run("sound_model_adopt", json!({"model":"stems","file":&*picked}), &adopt, &pending)
    };
    let source = |source: ingod_contracts::ModelSource| match source {
        ingod_contracts::ModelSource::Setting => lang.t("พาธในการตั้งค่า", "path in Settings"),
        ingod_contracts::ModelSource::Env => "INGOD_BANDIT_ONNX",
        ingod_contracts::ModelSource::Models => "Models\\Audio",
        ingod_contracts::ModelSource::Bundled => lang.t("มากับโปรแกรม", "comes with the program"),
    };
    html! {
        <details class="sound-box">
            <summary>{lang.t("ตรวจบทหลังเรนเดอร์และแยกแทร็ก","Check rendered dialogue & separate tracks")}</summary>
            <label class="field">{lang.t("เทควิดีโอของโปรเจ้ค","Project video take")}
                <select disabled={*props.pending} onchange={choose}>
                    <option value="">{lang.t("เลือกเทค หรือใช้ไฟล์สำหรับแยกเสียง…","Choose a take, or a local file for separation…")}</option>
                    {for props.takes.iter().map(|t|html!{<option value={t.id.to_string()} selected={Some(t.id)==*take}>
                        {format!("#{} · {}",t.id,t.title)}</option>})}
                </select>
            </label>
            if take.is_some(){
                <label class="field">{lang.t("บทที่คาดหวัง · บรรทัดละหนึ่งประโยค","Expected script · one line per sentence")}
                    <textarea rows="4" maxlength="4096" disabled={*props.pending} value={(*script).clone()}
                        oninput={let script=script.clone();let qc=qc.clone();move |e:InputEvent|{
                            script.set(e.target_unchecked_into::<web_sys::HtmlTextAreaElement>().value());
                            qc.set(Output::Empty);
                        }}/>
                </label>
                <div class="toolbar">
                    <select aria-label={lang.t("ภาษา","Language")} disabled={*props.pending}
                        onchange={let language=language.clone();let qc=qc.clone();move |e:Event|{
                            language.set(e.target_unchecked_into::<HtmlSelectElement>().value());qc.set(Output::Empty);
                        }}>
                        {for [("",lang.t("อัตโนมัติ","Auto")),("th","ไทย"),("en","English"),("ja","日本語"),("zh","中文"),("ko","한국어")].into_iter().map(|(id,label)|
                            html!{<option value={id} selected={*language==id}>{label}</option>})}
                    </select>
                    <button type="button" class="primary" disabled={disabled||script.trim().is_empty()} onclick={check}>
                        {lang.t("ถอดเสียงและเทียบบท","Transcribe & compare")}
                    </button>
                </div>
                {show(&qc,lang,|result|report(result,lang))}
            }else{
                <PathField {lang} label={lang.t("สื่อสำหรับแยกเสียง","Media for separation")} kind="media" name="stem_source"
                    initial={(*file).clone()} disabled={*props.pending} changed={let file=file.clone();let stems=stems.clone();Callback::from(move|v|{file.set(v);stems.set(Output::Empty);})}/>
            }
            if model.ready {
                <p class="muted">{format!("{} · {} ({})", lang.t("โมเดล Bandit v2 multi พร้อม","Bandit v2 multi ready"), model.path, source(model.source))}</p>
            } else {
                <div class="notice">
                    <p>{if model.found {
                        format!("{} · {}", lang.t("ไฟล์โมเดลไม่ผ่านการตรวจ SHA-256","The model file failed the SHA-256 check"), model.path)
                    } else {
                        lang.t("ไม่พบ bandit-v2-multi.onnx · ดูแล้วที่:","bandit-v2-multi.onnx not found · looked in:").to_owned()
                    }}</p>
                    <ol class="muted">{for model.looked.iter().map(|place| html!{<li>{place}</li>})}</ol>
                    <PathField {lang} label={lang.t("เลือกไฟล์ bandit-v2-multi.onnx","Choose bandit-v2-multi.onnx")} kind="onnx" name="stems_model"
                        initial={(*picked).clone()} disabled={*props.pending} changed={let picked=picked.clone();Callback::from(move|v|picked.set(v))}/>
                    <button type="button" disabled={*props.pending||picked.is_empty()} onclick={use_picked}>
                        {lang.t("ตรวจ SHA-256 แล้วคัดลอกเข้า Models\\Audio","Check SHA-256 and copy into Models\\Audio")}
                    </button>
                    {show(&adopt,lang,|_|Html::default())}
                </div>
            }
            <small class="muted">{lang.t("CPU · สูงสุด 20 นาทีต่อไฟล์ ผลอาจมีเสียงรั่วข้ามแทร็ก","CPU · Up to 20 minutes per file. Some sound may bleed between tracks.")}</small>
            <button type="button" disabled={disabled||!model.ready||(take.is_none()&&file.is_empty())} onclick={separate}>
                {lang.t("แยกเสียงพูด เพลง และเอฟเฟกต์","Separate speech, music and effects")}
            </button>
            {previews(&stems,lang)}
        </details>
    }
}
