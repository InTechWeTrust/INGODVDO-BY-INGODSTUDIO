// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use web_sys::{HtmlInputElement, HtmlTextAreaElement};

#[derive(Properties, PartialEq)]
pub(super) struct Props {
    pub series: Id,
    pub scene: Id,
    pub lang: Lang,
}

#[derive(Clone, Copy)]
enum Task {
    Load,
    Preview,
    Save,
}

#[derive(Clone)]
struct Editor {
    series: Id,
    scene: Id,
    lang: Lang,
    source: UseStateHandle<Option<SceneWardrobe>>,
    edits: UseStateHandle<Vec<Outfit>>,
    preview: UseStateHandle<Option<Vec<WardrobePreview>>>,
    busy: UseStateHandle<bool>,
    feedback: UseStateHandle<Result<String, String>>,
}

impl Editor {
    fn update(&self, next: Vec<Outfit>) {
        self.edits.set(next);
        self.preview.set(None);
        self.feedback.set(Ok(String::new()));
    }

    fn change(&self, index: usize, replace: impl FnOnce(&Outfit) -> Outfit) {
        let mut next = (*self.edits).clone();
        next[index] = replace(&next[index]);
        self.update(next);
    }

    fn click(&self, task: Task) -> Callback<MouseEvent> {
        let form = self.clone();
        Callback::from(move |_| form.start(task))
    }

    fn start(&self, task: Task) {
        if *self.busy {
            return;
        }
        self.busy.set(true);
        self.feedback.set(Ok(String::new()));
        let form = self.clone();
        spawn_local(async move {
            let status = form.execute(task).await;
            form.feedback.set(status);
            form.busy.set(false);
        });
    }

    async fn execute(&self, task: Task) -> Result<String, String> {
        let (series, scene, lang) = (self.series, self.scene, self.lang);
        let mut message = String::new();
        match task {
            Task::Load => (),
            Task::Preview => {
                self.preview.set(None);
                let rows = invoke(
                    "preview_wardrobe",
                    json!({"series":series,"scene":scene,"outfits":&*self.edits}),
                )
                .await?;
                self.preview.set(Some(rows));
                return Ok(message);
            }
            Task::Save => {
                let base = self.source.as_ref().ok_or("Reload this scene.")?;
                let count:usize=invoke("set_scene_wardrobe",json!({"series":series,"scene":scene,"outfits":&*self.edits,"expected":base.outfits,"reviewed":&*self.preview})).await?;
                message = format!(
                    "{} · {} {}",
                    lang.t("บันทึกชุดแล้ว", "Wardrobe saved"),
                    count,
                    lang.t("คลิปเปลี่ยนแปลง", "clips changed")
                );
            }
        }
        let source: SceneWardrobe =
            invoke("scene_wardrobe", json!({"series":series,"scene":scene})).await?;
        self.update(source.outfits.clone());
        self.source.set(Some(source));
        Ok(message)
    }

    fn choose_actor(&self, assets: &[Asset], candidate: &Asset, except: Option<usize>) -> bool {
        candidate.kind == "character"
            && !self.edits.iter().enumerate().any(|(i, item)| {
                Some(i) != except
                    && assets
                        .iter()
                        .any(|a| a.id == item.character && a.title == candidate.title)
            })
    }

    fn outfit(&self, index: usize, look: &Outfit, assets: &[Asset]) -> Html {
        let lang = self.lang;
        let remove = {
            let form = self.clone();
            move |_| {
                let next = form
                    .edits
                    .iter()
                    .enumerate()
                    .filter_map(|(n, o)| (n != index).then_some(o.clone()))
                    .collect();
                form.update(next);
            }
        };
        let actor = {
            let form = self.clone();
            move |event: Event| {
                if let Ok(character) = event
                    .target_unchecked_into::<HtmlSelectElement>()
                    .value()
                    .parse()
                {
                    form.change(index, |old| Outfit {
                        character,
                        image: old.image.filter(|&id| id != character),
                        ..old.clone()
                    });
                }
            }
        };
        let clothing = {
            let form = self.clone();
            move |event: Event| {
                let image = event
                    .target_unchecked_into::<HtmlSelectElement>()
                    .value()
                    .parse()
                    .ok();
                form.change(index, |old| Outfit {
                    image,
                    ..old.clone()
                });
            }
        };
        let instruction = {
            let form = self.clone();
            move |event: InputEvent| {
                let instruction = event.target_unchecked_into::<HtmlTextAreaElement>().value();
                form.change(index, |old| Outfit {
                    instruction,
                    ..old.clone()
                });
            }
        };
        let scope = {
            let form = self.clone();
            move |event: Event| {
                let referenced_only = event.target_unchecked_into::<HtmlInputElement>().checked();
                form.change(index, |old| Outfit {
                    referenced_only,
                    ..old.clone()
                });
            }
        };
        html! {<article class="wardrobe-row" key={look.character}>
            <div class="wardrobe-pair">
                <label class="field">{lang.t("ตัวละคร","Character")}
                    {thumbnail(assets,Some(look.character),lang)}
                    <select onchange={actor} aria-label={lang.t("เลือกตัวละคร","Select character")}>
                        {for assets.iter().filter(|a|self.choose_actor(assets,a,Some(index))).map(|a|asset_option(a,Some(look.character)))}
                    </select>
                </label>
                <label class="field">{lang.t("ภาพชุด","Outfit reference")}
                    {thumbnail(assets,look.image,lang)}
                    <select onchange={clothing} aria-label={lang.t("เลือกชุด","Select outfit")}>
                        <option value="" selected={look.image.is_none()}>{lang.t("ใช้ข้อความ","Text only")}</option>
                        {for assets.iter().filter(|a|a.id!=look.character).map(|a|asset_option(a,look.image))}
                    </select>
                </label>
            </div>
            <label class="field">{lang.t("กำหนดเครื่องแต่งกาย","Wardrobe instructions")}
                <textarea rows="2" maxlength="500" value={look.instruction.clone()} oninput={instruction}
                    placeholder={lang.t("เช่น เสื้อฝ้ายสีฟ้า ไม่สวมหมวก","For example, blue cotton shirt and no hat")}/>
            </label>
            <label class="wardrobe-scope">
                <input type="checkbox" checked={look.referenced_only} onchange={scope}/>
                {lang.t("ใช้เฉพาะคลิปที่มีเรฟตัวละครเวอร์ชันนี้","Only clips using this character version as a reference")}
            </label>
            <button type="button" onclick={remove}>{lang.t("ถอดออกจากซีน","Remove from scene")}</button>
        </article>}
    }

    fn body(&self, source: &SceneWardrobe) -> Html {
        let lang = self.lang;
        let assets = &source.assets;
        let available = assets.iter().find(|a| self.choose_actor(assets, a, None));
        let dirty = *self.edits != source.outfits;
        let add = if let Some(character) = available.map(|a| a.id).filter(|_| self.edits.len() < 8)
        {
            let form = self.clone();
            let click = move |_| {
                let mut next = (*form.edits).clone();
                next.push(Outfit {
                    character,
                    image: None,
                    instruction: String::new(),
                    referenced_only: false,
                });
                form.update(next);
            };
            html! {<button type="button" data-wardrobe-add="true" onclick={click}>{lang.t("+ เลือกตัวละคร","+ Add character")}</button>}
        } else {
            Html::default()
        };
        html! {<fieldset class="wardrobe-fields" disabled={*self.busy}>
            if !assets.iter().any(|a|a.kind=="character"){
                <p>{lang.t("เพิ่มรูปตัวละครในคลังอ้างอิงของโปรเจ้คก่อน","Add a character image in the project library first.")}</p>
            } else {
                <small class="muted">{lang.t("ข้อความกำหนดชุดมาก่อนภาพชุดและชีทตัวละคร เว้นช่องจำกัดคลิปไว้เพื่อใช้ทุกคลิปในซีน งานวิดีโอที่ต้องใช้เรฟจะเปลี่ยนเป็น Ref2VA",
                    "Wardrobe instructions take priority over clothing images and character sheets. A row applies to all clips unless restricted. Video generation uses Ref2VA when needed.")}</small>
                {for self.edits.iter().enumerate().map(|(i,item)|self.outfit(i,item,assets))}
                <div class="toolbar">{add}
                    <button type="button" data-wardrobe-preview="true" disabled={self.edits.is_empty()&&!dirty}
                        onclick={self.click(Task::Preview)}>{lang.t("ดูพรอมต์ก่อนบันทึก","Preview prompts")}</button>
                </div>
                if let Some(preview)=&*self.preview {
                    <div class="wardrobe-plans">
                        <strong>{format!("{} {} · Tela",preview.len(),lang.t("คลิปในตัวอย่าง","clips in preview"))}</strong>
                        {for preview.iter().map(|row|html!{<details key={format!("{}-{}",row.shot,row.candidate.unwrap_or_default())}>
                            <summary>{format!("{} · {} {}",row.title,row.references.len(),lang.t("เรฟ","refs"))}
                                if let Some(job)=row.candidate { <small>{format!(" · #{}",job)}</small> }
                                if row.changed {<small>{lang.t(" · เปลี่ยนแปลง"," · Changed")}</small>}
                            </summary>
                            <p>{&row.prompt}</p>
                        </details>})}
                        if dirty{
                            <small>{lang.t("เทคเดิมของคลิปที่เปลี่ยนจะยังอยู่ แต่ต้องเรนเดอร์ใหม่ก่อนส่งออก","Existing takes are kept. Render changed clips again before export.")}</small>
                            <button type="button" class="primary" data-wardrobe-save="true" onclick={self.click(Task::Save)}>
                                {lang.t("บันทึกชุดประจำซีน","Save scene wardrobe")}
                            </button>
                        }
                    </div>
                }
            }
        </fieldset>}
    }
}

fn asset_option(asset: &Asset, selected: Option<Id>) -> Html {
    html! {<option key={asset.id} value={asset.id.to_string()} selected={selected==Some(asset.id)}>{format!("{} · v{}",asset.title,asset.version)}</option>}
}

fn thumbnail(assets: &[Asset], id: Option<Id>, lang: Lang) -> Html {
    if let Some(asset) = assets.iter().find(|a| Some(a.id) == id) {
        html! {<img loading="lazy" src={asset_url(&asset.path)} alt={asset.title.clone()}/>}
    } else {
        html! {<span class="wardrobe-note">{lang.t("ข้อความ","Text")}</span>}
    }
}

#[function_component(WardrobeEditor)]
pub(super) fn wardrobe_editor(props: &Props) -> Html {
    let lang = props.lang;
    let form = Editor {
        series: props.series,
        scene: props.scene,
        lang,
        source: use_state(|| None),
        edits: use_state_eq(Vec::new),
        preview: use_state(|| None),
        busy: use_state_eq(|| false),
        feedback: use_state_eq(|| Ok(String::new())),
    };
    {
        let form = form.clone();
        use_effect_with((), move |_| form.start(Task::Load));
    }
    let count = form.source.as_ref().map_or(0, |s| s.outfits.len());
    html! {<details class="clip-secondary" data-scene-wardrobe={props.scene.to_string()}>
        <summary>{format!("{} · {count}",lang.t("ชุดประจำซีน","Scene wardrobe"))}</summary>
        if let Some(source)=&*form.source { {form.body(source)} }
        <div class="toolbar">
            <button type="button" disabled={*form.busy} onclick={form.click(Task::Load)}>{lang.t("โหลดข้อมูลที่บันทึกไว้ใหม่","Reload saved wardrobe")}</button>
            if *form.busy {<small role="status">{lang.t("กำลังดำเนินการ…","Working…")}</small>}
        </div>
        {match &*form.feedback{
            Ok(message)=>html!{<small role="status">{message}</small>},
            Err(message)=>html!{<p role="alert" class="error-text">{message}</p>},
        }}
    </details>}
}
