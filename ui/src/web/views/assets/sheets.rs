// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[derive(Properties, PartialEq)]
pub(super) struct Props {
    pub series: Id,
    pub character: Id,
    pub title: String,
    pub file: String,
    pub lang: Lang,
    pub close: Callback<()>,
}

#[derive(Clone, Copy)]
enum Task {
    Refresh,
    AddEpisode,
    Make,
    Save(Id),
}

/// The model that draws the sheet: a Tela image model file, or GPT Image.
#[derive(Clone, PartialEq)]
enum Engine {
    Tela(String),
    GptImage,
}

impl Engine {
    fn value(&self) -> String {
        match self {
            Self::Tela(file) => format!("tela:{file}"),
            Self::GptImage => "gpt_image".into(),
        }
    }

    fn parse(value: &str) -> Option<Self> {
        if value == "gpt_image" {
            Some(Self::GptImage)
        } else {
            value.strip_prefix("tela:").map(|file| Self::Tela(file.to_owned()))
        }
    }
}

#[derive(Clone)]
struct Form {
    series: Id,
    character: Id,
    lang: Lang,
    busy: UseStateHandle<bool>,
    archive: UseStateHandle<Option<SheetArchive>>,
    episode: UseStateHandle<Option<Id>>,
    notes: UseStateHandle<String>,
    feedback: UseStateHandle<Result<String, String>>,
    engine: UseStateHandle<Option<Engine>>,
    image_models: UseStateHandle<Vec<String>>,
    drawn: UseStateHandle<Option<String>>,
}

impl Form {
    fn start(&self, task: Task) {
        if *self.busy {
            return;
        }
        self.busy.set(true);
        self.feedback.set(Ok(String::new()));
        let form = self.clone();
        spawn_local(async move {
            let outcome = form.execute(task).await;
            form.feedback.set(outcome);
            form.busy.set(false);
        })
    }

    fn click(&self, task: Task) -> Callback<MouseEvent> {
        let form = self.clone();
        Callback::from(move |_| form.start(task))
    }

    async fn execute(&self, task: Task) -> Result<String, String> {
        let (series, character, lang) = (self.series, self.character, self.lang);
        let mut selected = *self.episode;
        let message = match task {
            Task::Refresh => String::new(),
            Task::AddEpisode => {
                let id = invoke(
                    "add_episode",
                    json!({"series":series,"title":lang.t("ชีทตัวละคร","Character sheets")}),
                )
                .await?;
                selected = Some(id);
                lang.t("สร้างตอนสำหรับเก็บชีทแล้ว", "Sheet episode created.")
                    .into()
            }
            Task::Make if *self.engine == Some(Engine::GptImage) => {
                let path: String = invoke(
                    "gpt_character_sheet",
                    json!({"series":series,"character":character,"notes":&*self.notes}),
                )
                .await?;
                self.drawn.set(Some(path));
                lang.t(
                    "GPT Image วาดชีทแล้ว และเก็บเป็นเวอร์ชันใหม่ของตัวละคร (ภาพหลัก) กดตั้งภาพหลักที่การ์ดเดิมได้ถ้าอยากใช้ภาพเก่า",
                    "GPT Image drew the sheet and saved it as the character's new main version. Make the old card main again if you prefer it.",
                )
                .into()
            }
            Task::Make => {
                let episode = selected.ok_or_else(|| lang.t("เลือกตอนก่อน", "Choose an episode."))?;
                let job:Id=invoke("queue_character_sheet",json!({"series":series,"character":character,"episode":episode,"notes":&*self.notes})).await?;
                format!("{} #{job}", lang.t("เพิ่มงานเข้าคิวแล้ว", "Queued job"))
            }
            Task::Save(job) => {
                let id: Id = invoke(
                    "save_character_sheet",
                    json!({"series":series,"character":character,"job":job}),
                )
                .await?;
                format!(
                    "{} #{id}",
                    lang.t("เพิ่มเวอร์ชันใหม่เข้าคลังแล้ว", "Saved a new character version")
                )
            }
        };
        let data: SheetArchive = invoke(
            "character_sheets",
            json!({"series":series,"character":character}),
        )
        .await?;
        self.episode.set(
            selected
                .filter(|&id| data.episodes.iter().any(|e| e.id == id))
                .or_else(|| data.episodes.first().map(|e| e.id)),
        );
        self.archive.set(Some(data));
        Ok(message)
    }

    /// The model picker. A choice is saved in Settings as the default for every sheet.
    fn model_picker(&self) -> Html {
        let lang = self.lang;
        let engine = self.engine.clone();
        let feedback = self.feedback.clone();
        let onchange = Callback::from(move |e: Event| {
            let Some(next) = Engine::parse(&e.target_unchecked_into::<HtmlSelectElement>().value()) else {
                return;
            };
            engine.set(Some(next.clone()));
            let feedback = feedback.clone();
            spawn_local(async move {
                let args = match &next {
                    Engine::Tela(file) => json!({"engine":"tela","imageModel":file}),
                    Engine::GptImage => json!({"engine":"gpt_image","imageModel":null}),
                };
                feedback.set(invoke::<()>("set_sheet_model", args).await.map(|()| {
                    lang.t("บันทึกโมเดลนี้เป็นค่าเริ่มต้นในตั้งค่าแล้ว", "Saved as the default in Settings.").into()
                }));
            });
        });
        let current = (*self.engine).clone();
        html! {
            <label class="field">{lang.t("โมเดลที่ใช้สร้าง (เปลี่ยนที่นี่ = เปลี่ยนในตั้งค่า)","Model (changing it here changes Settings)")}
                <select data-sheet-model="true" disabled={*self.busy} {onchange}>
                    {for self.image_models.iter().map(|file| {
                        let choice = Engine::Tela(file.clone());
                        html!{<option value={choice.value()} selected={current.as_ref() == Some(&choice)}>{format!("Tela · {}", file.trim_end_matches(".safetensors"))}</option>}
                    })}
                    <option value="gpt_image" selected={current == Some(Engine::GptImage)}>{"GPT Image · ChatGPT"}</option>
                </select>
            </label>
        }
    }

    fn setup(&self, data: &SheetArchive) -> Html {
        let lang = self.lang;
        let busy = *self.busy;
        let episode = self.episode.clone();
        let notes = self.notes.clone();
        let active = data
            .rows
            .iter()
            .any(|r| matches!(r.state.as_str(), "queued" | "running" | "cancel_requested"));
        let gpt = *self.engine == Some(Engine::GptImage);
        let notes_field = html! {
            <label class="field">{lang.t("รายละเอียดที่ต้องคงไว้","Details to preserve")}
                <textarea maxlength="600" rows="2" disabled={busy} value={(*self.notes).clone()}
                    placeholder={lang.t("เช่น ผมสั้นสีเข้ม แว่นกลม","For example, short dark hair and round glasses")}
                    oninput={let notes = notes.clone(); move |e:InputEvent|notes.set(e.target_unchecked_into::<HtmlTextAreaElement>().value())}/>
            </label>
        };
        if gpt {
            return html! {<div class="fields">
                {self.model_picker()}
                {notes_field}
                <button type="button" class="primary" data-queue-sheet="true" disabled={busy} onclick={self.click(Task::Make)}>
                    {if busy {lang.t("กำลังวาด…","Drawing…")} else {"Generate"}}
                </button>
                if let Some(path) = &*self.drawn {
                    <img class="sheet-drawn" src={asset_url(path)} alt={lang.t("ชีทที่ GPT Image วาด","Sheet drawn by GPT Image")}/>
                }
            </div>};
        }
        html! {<div class="fields">
            {self.model_picker()}
            if data.episodes.is_empty() {
                <p>{lang.t("โปรเจ้คนี้ยังไม่มีตอนสำหรับเก็บงาน","Choose where to keep the new render.")}</p>
                <button type="button" disabled={busy} onclick={self.click(Task::AddEpisode)}>{lang.t("สร้างตอนสำหรับชีทตัวละคร","Create an episode for sheets")}</button>
            } else {
                <label class="field">{lang.t("เก็บผลงานไว้ในตอน","Save the render in")}
                    <select disabled={busy} data-sheet-episode="true" onchange={move|e:Event|episode.set(e.target_unchecked_into::<HtmlSelectElement>().value().parse().ok())}>
                        {for data.episodes.iter().map(|ep|html!{<option value={ep.id.to_string()} selected={*self.episode==Some(ep.id)}>{format!("{} · {}",ep.number,ep.title)}</option>})}
                    </select>
                </label>
                {notes_field}
                <button type="button" class="primary" data-queue-sheet="true" disabled={busy||active||self.episode.is_none()} onclick={self.click(Task::Make)}>
                    {if active{lang.t("มีงานในคิวแล้ว","Already queued")}else{"Generate"}}
                </button>
            }
        </div>}
    }

    fn result(&self, row: &SheetResult) -> Html {
        let lang = self.lang;
        html! {<article class="sheet-result">
            <div class="toolbar">
                <strong>{format!("#{} · {}",row.job,row.episode)}</strong>
                <span>{&row.state}</span>
            </div>
            if let Some(error)=&row.error { <small role="alert" class="error-text">{error}</small> }
            if let Some(file)=&row.artifact {
                <img src={asset_url(file)} loading="lazy" alt={lang.t("ชีทตัวละครที่สร้าง","Generated sheet")}/>
                if let Some(id)=row.saved {
                    <small>{format!("{} #{id}",lang.t("อยู่ในคลังแล้ว","Saved as reference"))}</small>
                } else {
                    <button type="button" disabled={*self.busy} onclick={self.click(Task::Save(row.job))}>
                        {lang.t("ใช้เป็นภาพตัวละครเวอร์ชันใหม่","Save as new character version")}
                    </button>
                }
            }
        </article>}
    }
}

#[function_component(SheetDialog)]
pub(super) fn sheet_dialog(props: &Props) -> Html {
    let lang = props.lang;
    let dialog = use_node_ref();
    let form = Form {
        series: props.series,
        character: props.character,
        lang,
        busy: use_state_eq(|| false),
        archive: use_state(|| None),
        episode: use_state_eq(|| None),
        notes: use_state_eq(String::new),
        feedback: use_state_eq(|| Ok(String::new())),
        engine: use_state(|| None),
        image_models: use_state(Vec::new),
        drawn: use_state(|| None),
    };
    {
        // The default model comes from Settings: the sheet engine, and Tela's image model.
        let engine = form.engine.clone();
        let image_models = form.image_models.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                let models: Vec<String> = invoke("image_models", json!({})).await.unwrap_or_default();
                let settings: Option<Settings> = invoke("get_settings", json!({})).await.ok();
                let chosen = settings.as_ref().map_or("", |s| s.image_model.as_str());
                let tela = models
                    .iter()
                    .find(|m| m.as_str() == chosen)
                    .or_else(|| models.iter().find(|m| m.contains("h3_image")))
                    .or(models.first())
                    .cloned()
                    .unwrap_or_else(|| "minimax_h3_image_pruned_int8_convrot.safetensors".into());
                let gpt = settings.is_some_and(|s| s.sheet_engine == "gpt_image");
                engine.set(Some(if gpt { Engine::GptImage } else { Engine::Tela(tela) }));
                image_models.set(models);
            });
        });
    }
    {
        let dialog = dialog.clone();
        let form = form.clone();
        use_effect_with((), move |_| {
            if let Some(d) = dialog.cast::<HtmlDialogElement>() {
                let _ = d.show_modal();
            }
            form.start(Task::Refresh);
        });
    }
    let close = {
        let dialog = dialog.clone();
        let callback = props.close.clone();
        let busy = form.busy.clone();
        Callback::from(move |()| {
            if *busy {
                return;
            }
            if let Some(d) = dialog.cast::<HtmlDialogElement>() {
                d.close();
            }
            callback.emit(());
        })
    };
    html! {<dialog ref={dialog} class="asset-editor-dialog sheet-dialog" aria-labelledby="sheet-title"
        oncancel={let close=close.clone();move|e:Event|{e.prevent_default();close.emit(());}}>
        <div class="fields">
            <header class="toolbar">
                <h2 id="sheet-title">{format!("{} · {}",props.title,lang.t("ชีท 4 มุม","4-view sheet"))}</h2>
                <button type="button" disabled={*form.busy} onclick={close.reform(|_|())}>{lang.t("ปิด","Close")}</button>
            </header>
            <div class="sheet-identity">
                <img src={asset_url(&props.file)} alt={props.title.clone()}/>
                <div><strong>{match &*form.engine {
                    Some(Engine::GptImage) => "GPT Image · ChatGPT · wide".to_string(),
                    Some(Engine::Tela(file)) => format!("Tela · {} · 1536 × 768", file.trim_end_matches(".safetensors")),
                    None => "…".to_string(),
                }}</strong>
                    <p>{lang.t("ภาพเดียว 4 มุม เต็มตัว ด้านหน้า เฉียง ด้านข้าง และด้านหลัง","One full-body sheet with front, three-quarter, profile and back views.")}</p>
                    <small class="muted">{lang.t("ตรวจความต่อเนื่องก่อนบันทึก ภาพต้นฉบับจะยังอยู่","Check each view before saving. The original image stays available.")}</small>
                </div>
            </div>
            if let Some(data)=&*form.archive { {form.setup(data)} }
            <div class="toolbar">
                <button type="button" disabled={*form.busy} onclick={form.click(Task::Refresh)}>{lang.t("รีเฟรชผลลัพธ์","Refresh results")}</button>
                if *form.busy {<small role="status">{lang.t("กำลังดำเนินการ…","Working…")}</small>}
                {match &*form.feedback {
                    Ok(message)=>html!{<small role="status">{message}</small>},
                    Err(message)=>html!{<p role="alert" class="error-text">{message}</p>},
                }}
            </div>
            if let Some(data)=&*form.archive {{for data.rows.iter().map(|row|form.result(row))}}
        </div>
    </dialog>}
}
