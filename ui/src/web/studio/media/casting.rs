// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[derive(Properties, PartialEq)]
pub(super) struct Props {
    pub edit: Edit,
    pub episode: Option<Id>,
    pub lang: Lang,
}

#[function_component(GuideImport)]
pub(super) fn guide_import(props: &Props) -> Html {
    let lang = props.lang;
    let url = use_state_eq(String::new);
    let approved = use_state_eq(|| false);
    let busy = use_state_eq(|| false);
    let locked = use_mut_ref(|| false);
    let message = use_state_eq(String::new);
    let change_url = {
        let (url, approved) = (url.clone(), approved.clone());
        Callback::from(move |e: InputEvent| {
            approved.set(false);
            url.set(e.target_unchecked_into::<HtmlInputElement>().value());
        })
    };
    let consent = {
        let approved = approved.clone();
        Callback::from(move |e: Event| {
            approved.set(e.target_unchecked_into::<HtmlInputElement>().checked())
        })
    };
    let download = {
        let (url, approved, busy, message) =
            (url.clone(), approved.clone(), busy.clone(), message.clone());
        let edit = props.edit.clone();
        let episode = props.episode;
        Callback::from(move |_| {
            if !*approved || url.trim().is_empty() || locked.replace(true) {
                return;
            }
            let (url, approved, busy, message, edit, locked) = (
                url.clone(),
                approved.clone(),
                busy.clone(),
                message.clone(),
                edit.clone(),
                locked.clone(),
            );
            let args = json!({"episode":episode,"url":url.trim(),"consent":*approved});
            busy.set(true);
            message.set(String::new());
            spawn_local(async move {
                match invoke::<Asset>("import_guide_url", args).await {
                    Ok(asset) => {
                        let mode = edit.0.mode;
                        change(&edit, move |spec| {
                            if spec.mode == mode && spec.references.len() < 16 {
                                Slot::Reference.assign(spec, vec![asset.path]);
                            }
                        });
                        url.set(String::new());
                        message.set(lang.t("นำวิดีโอเข้าคลังแล้ว ตรวจรายการเรฟก่อนเรนเดอร์","Video added to the library. Review your references before rendering.").into());
                    }
                    Err(error) => message.set(error),
                }
                approved.set(false);
                busy.set(false);
                locked.replace(false);
            });
        })
    };
    html! {
        <details class="sub-panel">
            <summary>{lang.t("นำวิดีโอจากลิงก์","Import a video link")}</summary>
            <label class="field">{lang.t("ลิงก์ไฟล์โดยตรง · HTTPS สูงสุด 256 MiB","Direct HTTPS video link · up to 256 MiB")}
                <input type="text" autocomplete="off" spellcheck="false" maxlength="4096"
                    onkeydown={Callback::from(|e:KeyboardEvent|if e.key()=="Enter"{e.prevent_default()})}
                    value={(*url).clone()} oninput={change_url} disabled={*busy} placeholder="https://…/clip.mp4"/>
            </label>
            <small>{lang.t("MP4, MOV, WebM และ MKV เท่านั้น ลิงก์หน้าเว็บหรือเพลย์ลิสต์ใช้ไม่ได้","MP4, MOV, WebM or MKV. Pages and playlists are unsupported.")}</small>
            <label class="toggle-row"><input type="checkbox" checked={*approved} disabled={*busy} onchange={consent}/>
                {lang.t("ฉันมีสิทธิ์ใช้วิดีโอนี้และอนุญาตให้แอปเชื่อมต่อไปยังลิงก์และปลายทางที่ส่งต่อ","I have permission to use this video and allow connections to this URL and its redirects.")}
            </label>
            <button type="button" disabled={*busy || !*approved || url.trim().is_empty() || props.edit.0.references.len()>=16} onclick={download}>
                {if *busy {lang.t("กำลังนำเข้า…","Importing…")}else{lang.t("นำเข้าเป็นเรฟ","Import as reference")}}
            </button>
            if !message.is_empty() { <p role="status">{&*message}</p> }
        </details>
    }
}

fn defaults(count: usize) -> Vec<String> {
    match count {
        1 => vec!["only".into()],
        2 => vec!["left".into(), "right".into()],
        3 => vec!["left".into(), "center".into(), "right".into()],
        _ => Vec::new(),
    }
}

fn role_picker(
    roles: &UseStateHandle<Vec<String>>,
    index: usize,
    label: String,
    lang: Lang,
) -> Html {
    let selected = roles.get(index).map(String::as_str).unwrap_or("");
    let options = [
        ("only", lang.t("คนเดียวในภาพ", "Only person")),
        ("left", lang.t("ซ้ายสุด", "Leftmost")),
        ("center", lang.t("ตรงกลาง", "Center")),
        ("right", lang.t("ขวาสุด", "Rightmost")),
    ];
    let onchange = {
        let roles = roles.clone();
        Callback::from(move |e: Event| {
            let value = e.target_unchecked_into::<HtmlSelectElement>().value();
            let mut next = (*roles).clone();
            if let Some(item) = next.get_mut(index) {
                *item = value;
                roles.set(next);
            }
        })
    };
    html! {
        <label class="field" style="overflow-wrap:anywhere">{label}
            <select {onchange}>
                {for options.into_iter().filter(|(v,_)| *v!="only" || roles.len()==1)
                    .map(|(v,name)|html!{<option value={v} selected={v==selected}>{name}</option>})}
            </select>
        </label>
    }
}

type Preview = Option<(Value, Vec<RenderSpec>)>;

#[derive(Clone)]
struct Requests {
    lang: Lang,
    payload: Value,
    busy: UseStateHandle<bool>,
    locked: Rc<std::cell::RefCell<bool>>,
    message: UseStateHandle<String>,
    preview: UseStateHandle<Preview>,
}

impl Requests {
    fn action(&self, episode: Option<Id>, queue: bool) -> Callback<MouseEvent> {
        let state = self.clone();
        Callback::from(move |_| {
            if state.locked.replace(true) {
                return;
            }
            let s = state.clone();
            s.busy.set(true);
            s.message.set(String::new());
            s.preview.set(None);
            spawn_local(async move {
                if queue {
                    let mut args = s.payload.clone();
                    args["episode"] = json!(episode);
                    let result = invoke::<Vec<Id>>("queue_cast", args).await;
                    s.message.set(match result {
                        Ok(ids) => format!(
                            "{} · {}",
                            s.lang.t(
                                "เข้าคิวแล้ว ดูผลและยกเลิกรายเทคในหน้าคิว",
                                "Queued. Manage each take in Queue"
                            ),
                            ids.iter()
                                .map(|id| format!("#{id}"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        Err(error) => error,
                    });
                } else {
                    match invoke::<Vec<RenderSpec>>("cast_plan", s.payload.clone()).await {
                        Ok(jobs) => s.preview.set(Some((s.payload, jobs))),
                        Err(error) => s.message.set(error),
                    }
                }
                s.busy.set(false);
                s.locked.replace(false);
            });
        })
    }
}

#[function_component(CastPanel)]
pub(super) fn cast_panel(props: &Props) -> Html {
    let lang = props.lang;
    let spec = &props.edit.0;
    let photos = spec
        .references
        .iter()
        .filter(|f| media_type(f) == "image")
        .collect::<Vec<_>>();
    let count = photos.len();
    let batch = use_state_eq(|| count > 3);
    let roles = use_state(|| defaults(if count > 3 { 1 } else { count }));
    let state = Requests {
        lang,
        payload: json!({"spec":spec,"batch":*batch,"roles":&*roles}),
        busy: use_state_eq(|| false),
        locked: use_mut_ref(|| false),
        message: use_state(String::new),
        preview: use_state(|| None),
    };
    let toggle = {
        let batch = batch.clone();
        let roles = roles.clone();
        Callback::from(move |e: Event| {
            let enabled = e.target_unchecked_into::<HtmlInputElement>().checked();
            roles.set(defaults(if enabled { 1 } else { count }));
            batch.set(enabled);
        })
    };
    let valid_count = (1..=if *batch { 8 } else { 3 }).contains(&count);
    let guide_count = spec
        .references
        .iter()
        .filter(|f| media_type(f) == "video")
        .count();
    let preview = (*state.preview)
        .as_ref()
        .filter(|(p, _)| p == &state.payload);
    html! {
        <details class="sub-panel">
            <summary>{lang.t("จับคู่คนในวิดีโอหรือทดลองหลายเทค","Map people or try multiple takes")}</summary>
            <small>{lang.t("เพิ่มวิดีโอไกด์ 1 คลิปและภาพตัวละครด้านบน เลือกตำแหน่งในเฟรมแรก แล้วตรวจแผนก่อนเข้าคิว ใช้พรอมต์ด้านบนเป็นคำสั่งเสริมโดยไม่ต้องใส่แท็กเรฟ","Add one guide and character photos above. Map opening positions and preview before queuing. The prompt above can add directions without reference tags.")}</small>
            <label class="toggle-row"><input type="checkbox" checked={*batch} onchange={toggle} disabled={*state.busy}/>
                {lang.t("แยกเทคตามภาพ · หนึ่งคนในไกด์ สูงสุด 8 ภาพ","Separate takes · one guide subject, up to 8 photos")}
            </label>
            if !*batch {
                <small>{lang.t("เปลี่ยน 1–3 คนในเทคเดียว ตรวจความต่อเนื่องเมื่อคนเดินสวนกันหลังเรนเดอร์","Replace 1–3 people in a single take. Check identity continuity at crossings after rendering.")}</small>
            }
            if !valid_count || guide_count!=1 {
                <p class="muted">{format!("{} · {} {guide_count}/1 · {} {count}/{}",lang.t("ตรวจจำนวนเรฟ","Check references"),lang.t("วิดีโอ","Video"),lang.t("ภาพ","Photos"),if *batch{8}else{3})}</p>
            } else {
                if let Some(guide)=spec.references.iter().find(|path|media_type(path)=="video") {
                    <video style="width:100%;max-height:230px;object-fit:contain" src={asset_url(guide)}
                        aria-label={lang.t("วิดีโอไกด์สำหรับจับคู่คน","Casting guide")} controls=true preload="metadata"/>
                }
                if *batch {
                    <small>{lang.t("ทุกเทคใช้ seed เดียวกัน หากเลือกสุ่ม ระบบจะสุ่มครั้งเดียวเมื่อเข้าคิว","All takes share a seed. Random mode draws one seed at queue time.")}</small>
                    {role_picker(&roles,0,lang.t("ตำแหน่งที่สลับทุกรอบ","Replace this position in every take").into(),lang)}
                } else {
                    {for photos.iter().enumerate().map(|(i,path)|html!{
                        <div style="display:grid;grid-template-columns:56px minmax(0,1fr);gap:8px;align-items:center">
                            <img src={asset_url(path)} alt={leaf(path).to_owned()} loading="lazy"
                                style="width:56px;height:72px;object-fit:contain;background:var(--control)"/>
                            {role_picker(&roles,i,format!("Picture {} · {}",i+1,leaf(path)),lang)}
                        </div>
                    })}
                }
                <button type="button" onclick={state.action(props.episode,false)} disabled={*state.busy}>
                    {lang.t("ตรวจแผนจับคู่","Preview casting plan")}
                </button>
                if let Some((_,jobs))=preview {
                    {for jobs.iter().enumerate().map(|(i,j)|html!{
                        <div style="overflow-wrap:anywhere">
                            <strong>{format!("{} {} · {}",lang.t("เทค","Take"),i+1,j.references.iter().filter(|f|media_type(f)=="image").map(|f|leaf(f)).collect::<Vec<_>>().join(", "))}</strong>
                            <p class="muted">{&j.prompt}</p>
                        </div>
                    })}
                    <button class="primary" type="button" disabled={*state.busy} onclick={state.action(props.episode,true)}>
                        {format!("{} {} {}",lang.t("เข้าคิวตามแผน","Queue"),jobs.len(),lang.t("เทค","take(s)"))}
                    </button>
                }
            }
            if *state.busy { <small role="status">{lang.t("กำลังตรวจรายการ…","Checking…")}</small> }
            if !state.message.is_empty() { <p role="status">{&*state.message}</p> }
        </details>
    }
}
