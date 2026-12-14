// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::HtmlInputElement;

/// Draft an episode from one box: an idea, a script or a synopsis (typed or from an attached .md,
/// .txt or .json file), drafted by the AI brain or turned into clips offline. An attached episode
/// JSON skips drafting and opens for review at once.
pub fn director(
    project: &Series,
    fire: &Fire,
    lang: Lang,
    edit_film: Callback<MouseEvent>,
    settings: Callback<MouseEvent>,
) -> Html {
    let series = project.id;
    html! {<section class="story-page planning-page">
        <header class="story-heading draft-heading">
            <h1>{lang.t("ร่างตอน", "Draft an episode")}</h1>
            <button type="button" class="small" onclick={edit_film}>{lang.t("แก้ข้อมูลโปรเจ้ค", "Edit project")}</button>
        </header>
        <DraftDesk key={series} {series} film_title={project.title.clone()}
            synopsis={format!("{}\n{}", project.theme, project.description).trim().to_owned()}
            fire={fire.clone()} {lang} {settings}/>
    </section>}
}

const GENRES: [(&str, &str); 8] = [
    ("ดราม่า", "Drama"),
    ("แอ็กชัน", "Action"),
    ("ระทึกขวัญ", "Thriller"),
    ("โรแมนติก", "Romance"),
    ("ตลก", "Comedy"),
    ("แฟนตาซี", "Fantasy"),
    ("ผจญภัย", "Adventure"),
    ("สยองขวัญ", "Horror"),
];

const TONES: [(&str, &str); 4] = [
    ("แสงนุ่ม ใกล้ชิด เป็นธรรมชาติ", "soft, intimate, natural light"),
    ("เงาชัด บรรยากาศกดดัน", "hard shadows, tense mood"),
    ("แสงเปิด สีสดใส", "open light, bright color"),
    ("จังหวะเร็ว กล้องชัดเจน", "brisk pace, clear camera"),
];

#[derive(Properties, PartialEq)]
struct DeskProps {
    series: Id,
    film_title: String,
    synopsis: String,
    lang: Lang,
    fire: Fire,
    settings: Callback<MouseEvent>,
}

/// An attached or returned episode plan: it has a scene list.
fn as_plan(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text).ok().filter(|plan| plan["scenes"].as_array().is_some_and(|scenes| !scenes.is_empty()))
}

#[function_component(DraftDesk)]
fn draft_desk(props: &DeskProps) -> Html {
    let lang = props.lang;
    let series = props.series;
    let text = use_state(String::new);
    let file = use_state(|| None::<String>);
    let plan = use_state(|| None::<Value>);
    let revision = use_state_eq(|| 0_usize);
    let busy = use_state_eq(|| false);
    let error = use_state_eq(String::new);
    let title = use_node_ref();
    let genre = use_node_ref();
    let tone = use_node_ref();
    let show = {
        let (plan, revision) = (plan.clone(), revision.clone());
        move |value: Value| {
            plan.set(Some(value));
            revision.set(revision.wrapping_add(1));
        }
    };
    let attach = {
        let (text, file, error, show) = (text.clone(), file.clone(), error.clone(), show.clone());
        Callback::from(move |event: Event| {
            let input: HtmlInputElement = event.target_unchecked_into();
            let Some(picked) = input.files().and_then(|files| files.get(0)) else { return };
            input.set_value("");
            let (text, file, error, show) = (text.clone(), file.clone(), error.clone(), show.clone());
            spawn_local(async move {
                let name = picked.name();
                match JsFuture::from(picked.text()).await.ok().and_then(|value: wasm_bindgen::JsValue| value.as_string()) {
                    Some(contents) => {
                        error.set(String::new());
                        file.set(Some(name.clone()));
                        match as_plan(&contents).filter(|_| name.to_lowercase().ends_with(".json")) {
                            Some(found) => show(found),
                            None => text.set(contents),
                        }
                    }
                    None => error.set(format!("{} {name}", lang.t("อ่านไฟล์ไม่ได้:", "Could not read the file:"))),
                }
            });
        })
    };
    let choice = |node: &NodeRef| node.cast::<HtmlSelectElement>().map(|select| select.value()).unwrap_or_default();
    let run = |offline: bool| {
        let (text, busy, error, show) = (text.clone(), busy.clone(), error.clone(), show.clone());
        let (title, genre, tone) = (title.clone(), genre.clone(), tone.clone());
        let (film_title, synopsis) = (props.film_title.clone(), props.synopsis.clone());
        Callback::from(move |_: MouseEvent| {
            if *busy {
                return;
            }
            let name = title.cast::<HtmlInputElement>().map(|input| input.value().trim().to_owned()).unwrap_or_default();
            let (genre, tone) = (choice(&genre), choice(&tone));
            let body = text.trim().to_owned();
            let (command, args) = if offline {
                if body.is_empty() {
                    error.set(lang.t("ใส่บทหรือแนบไฟล์ก่อน แล้วค่อยแปลงในเครื่อง", "Type or attach a script first").into());
                    return;
                }
                let name = if name.is_empty() { film_title.clone() } else { name };
                ("offline_episode", json!({"title": name, "text": body, "cast": "", "pace": 5, "link": true}))
            } else if body.is_empty() && name.is_empty() && genre.is_empty() && tone.is_empty() {
                // Nothing typed: the brain drafts from the project, its references and earlier episodes.
                ("draft_film_episode", json!({"series": series, "language": lang.code()}))
            } else {
                let mut idea = String::new();
                for (label, value) in [("ชื่อตอน", &name), ("แนวเรื่อง", &genre), ("โทนภาพ", &tone)] {
                    if !value.is_empty() {
                        idea.push_str(&format!("{label}: {value}\n"));
                    }
                }
                idea.push('\n');
                idea.push_str(if body.is_empty() { &synopsis } else { &body });
                ("director_draft", json!({"idea": idea}))
            };
            busy.set(true);
            error.set(String::new());
            let (busy, error, show) = (busy.clone(), error.clone(), show.clone());
            spawn_local(async move {
                let result = if command == "offline_episode" {
                    invoke::<Value>(command, args).await
                } else {
                    invoke::<String>(command, args).await.and_then(|text| serde_json::from_str::<Value>(&text).map_err(|err| err.to_string()))
                };
                match result {
                    Ok(found) => show(found),
                    Err(message) => error.set(message),
                }
                busy.set(false);
            });
        })
    };
    html! {<>
        <section class="panel draft-desk" aria-label={lang.t("ร่างตอน", "Draft an episode")}>
            <div class="draft-row">
                <input ref={title.clone()} class="draft-title" maxlength="160" placeholder={lang.t("ชื่อตอน (ไม่ใส่ก็ได้)", "Episode title (optional)")}
                    aria-label={lang.t("ชื่อตอน", "Episode title")}/>
                <select ref={genre.clone()} aria-label={lang.t("แนวเรื่อง", "Genre")}>
                    <option value="" selected=true>{lang.t("แนวเรื่อง: ตามโปรเจ้ค", "Genre: as the project")}</option>
                    {for GENRES.iter().map(|&(th, en)| html! { <option value={lang.t(th, en)}>{lang.t(th, en)}</option> })}
                </select>
                <select ref={tone.clone()} aria-label={lang.t("โทนภาพ", "Look")}>
                    <option value="" selected=true>{lang.t("โทนภาพ: ตามโปรเจ้ค", "Look: as the project")}</option>
                    {for TONES.iter().map(|&(th, en)| html! { <option value={lang.t(th, en)}>{lang.t(th, en)}</option> })}
                </select>
            </div>
            <textarea class="draft-text" rows="9" maxlength="128000" value={(*text).clone()}
                aria-label={lang.t("ไอเดีย บท หรือเรื่องย่อ", "Idea, script or synopsis")}
                placeholder={lang.t("พิมพ์ไอเดีย บท หรือเรื่องย่อของตอนนี้ · เว้นว่าง = ร่างจากเรื่องย่อของโปรเจ้ค\nแปลงในเครื่อง: ขึ้นบรรทัดใหม่ = คลิปใหม่ · ซีน: = ซีนใหม่ · @ชื่อ: = บทพูด",
                    "Type an idea, a script or a synopsis · leave empty to draft from the project\nOffline: one line = one clip · Scene: = new scene · @Name: = a line")}
                oninput={let text = text.clone(); move |event: InputEvent| text.set(event.target_unchecked_into::<web_sys::HtmlTextAreaElement>().value())}/>
            <div class="draft-actions">
                <label class="button-like small draft-attach" title={lang.t("แนบ .md .txt หรือ .json (แผนตอน JSON เปิดให้ตรวจทันที)", "Attach .md, .txt or .json (an episode JSON opens for review at once)")}>
                    {lang.t("📎 แนบไฟล์", "📎 Attach file")}
                    <input type="file" class="visually-hidden" accept=".md,.txt,.json,text/plain,text/markdown,application/json" onchange={attach}/>
                </label>
                if let Some(name) = &*file {
                    <span class="draft-file">{name}
                        <button type="button" class="icon-button" aria-label={lang.t("เอาไฟล์ออก", "Remove the file")}
                            onclick={let (file, text) = (file.clone(), text.clone()); move |_| { file.set(None); text.set(String::new()); }}>{"×"}</button>
                    </span>
                }
                <span class="tl-grow"></span>
                <button type="button" disabled={*busy} onclick={run(true)}
                    title={lang.t("แยกบทเป็นซีนและคลิปในเครื่อง ไม่ใช้ AI", "Split the script into scenes and clips here, no AI")}>
                    {lang.t("แปลงในเครื่อง", "Convert offline")}
                </button>
                <button type="button" class="primary" data-draft-episode="true" disabled={*busy} onclick={run(false)}
                    title={lang.t("ใช้สมองที่เลือกในตั้งค่า (GPT Sub จะส่งข้อความไป OpenAI)", "Uses the brain chosen in Settings (GPT Sub sends the text to OpenAI)")}>
                    {if *busy { lang.t("กำลังร่าง…", "Drafting…") } else { lang.t("ร่างด้วย AI", "Draft with AI") }}
                </button>
            </div>
            if !error.is_empty() {
                <div class="film-plan-error" role="alert">
                    <span class="error-text">{lang.t("ร่างไม่สำเร็จ · ", "Draft failed · ")}{&*error}</span>
                    <button type="button" class="small" onclick={props.settings.clone()}>{lang.t("ตั้งค่าสมอง", "Brain settings")}</button>
                </div>
            }
        </section>
        if let Some(found) = &*plan {
            <DraftReview key={*revision} {series} plan={found.clone()} fire={props.fire.clone()} {lang} busy={*busy}/>
        }
    </>}
}

#[derive(Properties, PartialEq)]
struct DraftReviewProps {
    series: Id,
    plan: Value,
    lang: Lang,
    fire: Fire,
    busy: bool,
}

fn update_draft_fields(plan: &mut Value, data: &FormData) {
    plan["title"] = json!(field(data, "title").trim());
    plan["synopsis"] = json!(field(data, "synopsis").trim());
    if let Some(scenes) = plan["scenes"].as_array_mut() {
        for (scene_index, scene) in scenes.iter_mut().enumerate() {
            scene["title"] = json!(field(data, &format!("scene-{scene_index}")).trim());
            if let Some(shots) = scene["shots"].as_array_mut() {
                for (shot_index, shot) in shots.iter_mut().enumerate() {
                    let key = format!("{scene_index}-{shot_index}");
                    shot["title"] = json!(field(data, &format!("shot-{key}")).trim());
                    shot["prompt"] = json!(field(data, &format!("prompt-{key}")).trim());
                    shot["seconds"] = json!(
                        field(data, &format!("seconds-{key}"))
                            .parse::<u16>()
                            .unwrap_or(0)
                    );
                    // Clips continue from the clip before them, across scenes too; "cut" is a hard cut.
                    let link = (scene_index > 0 || shot_index > 0) && field(data, &format!("link-{key}")) != "cut";
                    shot["continue_previous"] = json!(link);
                    shot["hard_cut"] = json!(!link);
                }
            }
        }
    }
}

#[function_component(DraftReview)]
fn draft_review(props: &DraftReviewProps) -> Html {
    let lang = props.lang;
    let series = props.series;
    let source = props.plan.clone();
    let save = form(&props.fire, move |data| {
        let mut plan = source.clone();
        update_draft_fields(&mut plan, data);
        Action::new(
            "import_episode",
            json!({"series":series,"json":plan.to_string(),"cueAudio":field(data,"cue-audio")=="on"}),
        )
        .to(ResultTarget::Episode)
    });
    html! {
        <form class="panel fields episode-draft-review" onsubmit={save}>
            <h2>{lang.t("ตรวจและแก้ร่างตอน", "Review and edit draft")}</h2>
            <label class="field">{lang.t("ชื่อตอน", "Episode title")}
                <input name="title" required=true maxlength="160" ~defaultValue={text(&props.plan, "title")}/>
            </label>
            <label class="field">{lang.t("เรื่องย่อของตอน", "Episode synopsis")}
                <textarea name="synopsis" rows="4" maxlength="4000" ~defaultValue={text(&props.plan, "synopsis")}/>
            </label>
            {for props.plan["scenes"].as_array().into_iter().flatten().enumerate().map(|(scene_index, scene)| html! {
                <details class="story-plan-scene">
                    <summary>{format!("{} {} · {}", lang.t("ซีน", "Scene"), scene_index+1, text(scene, "title"))}</summary>
                    <label class="field">{lang.t("ชื่อซีน", "Scene title")}
                        <input name={format!("scene-{scene_index}")} maxlength="160" ~defaultValue={text(scene, "title")}/>
                    </label>
                    {for scene["shots"].as_array().into_iter().flatten().enumerate().map(|(shot_index, shot)| {
                        let key = format!("{scene_index}-{shot_index}");
                        html! {<article>
                            <label class="field">{lang.t("ชื่อคลิป", "Clip title")}
                                <input name={format!("shot-{key}")} maxlength="160" ~defaultValue={text(shot, "title")}/>
                            </label>
                            <label class="field">{lang.t("สิ่งที่เกิดขึ้นในคลิป", "What happens in the clip")}
                                <textarea name={format!("prompt-{key}")} rows="5" maxlength="6000" required=true ~defaultValue={text(shot, "prompt")}/>
                            </label>
                            <label class="field">{lang.t("ความยาว (วินาที)","Duration (seconds)")}
                                <input type="number" min="2" max="60" required=true name={format!("seconds-{key}")} ~defaultValue={shot["seconds"].to_string()}/>
                            </label>
                            if shot_index>0 {
                                <label class="field">{lang.t("ความต่อเนื่อง","Continuity")}
                                    <select name={format!("link-{key}")}>
                                        <option value="on" selected={continues(shot)}>{lang.t("ต่อจากเฟรมท้ายของคลิปก่อน","Continue from the previous clip")}</option>
                                        <option value="cut" selected={!continues(shot)}>{lang.t("Hard cut (เริ่มภาพใหม่)","Hard cut (fresh picture)")}</option>
                                    </select>
                                </label>
                            }
                        </article>}
                    })}
                </details>
            })}
            <label class="toggle-row"><input type="checkbox" name="cue-audio"/>
                {lang.t("ให้ Tela สร้างเสียงในคลิปที่มีแท็กบทพูด เสียง หรือเพลง","Generate Tela audio for clips with dialogue tags, sound or music cues")}
            </label>
            <div class="film-form-actions">
                <button type="submit" class="primary" disabled={props.busy} data-save-episode-draft="true">
                    {lang.t("เพิ่มตอนจากร่างนี้", "Add episode from this draft")}
                </button>
            </div>
        </form>
    }
}

fn text(item: &Value, key: &str) -> String {
    item[key].as_str().unwrap_or_default().to_owned()
}

/// A planned clip continues from the clip before it unless it is a hard cut (the default is to continue).
fn continues(shot: &serde_json::Value) -> bool {
    shot["continue_previous"].as_bool().unwrap_or(true) && !shot["hard_cut"].as_bool().unwrap_or(false)
}
