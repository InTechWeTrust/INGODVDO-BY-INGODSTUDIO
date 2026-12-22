// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

#[derive(PartialEq, Properties)]
pub(super) struct FilmFormProps {
    #[prop_or_default]
    pub project: Option<Series>,
    pub lang: Lang,
    pub fire: Fire,
    pub back: Callback<MouseEvent>,
    /// Opens the story templates; only offered for a new project.
    #[prop_or_default]
    pub templates: Option<Callback<MouseEvent>>,
}

const ASPECTS: [(Aspect, &str); 4] = [
    (Aspect::Wide, "wide"),
    (Aspect::Vertical, "vertical"),
    (Aspect::Square, "square"),
    (Aspect::Scope, "scope"),
];

/// Default dub language of a project's character voices; it can be changed later.
const DUB_LANGUAGES: [(&str, &str); 7] = [
    ("th", "ไทย · Thai"),
    ("en", "English"),
    ("zh", "中文 · Chinese"),
    ("ja", "日本語 · Japanese"),
    ("ko", "한국어 · Korean"),
    ("vi", "Tiếng Việt · Vietnamese"),
    ("id", "Bahasa Indonesia"),
];

const RESOLUTIONS: [(FilmResolution, &str, &str); 3] = [
    (FilmResolution::P480, "p480", "480p"),
    (FilmResolution::P720, "p720", "720p"),
    (FilmResolution::P1080, "p1080", "1080p"),
];

fn aspect_name(aspect: Aspect, lang: Lang) -> &'static str {
    match aspect {
        Aspect::Wide => lang.t("16:9 แนวนอน", "16:9 Landscape"),
        Aspect::Vertical => lang.t("9:16 แนวตั้ง", "9:16 Portrait"),
        Aspect::Square => lang.t("1:1 สี่เหลี่ยม", "1:1 Square"),
        Aspect::Scope => lang.t("2.39:1 จอกว้าง", "2.39:1 Cinema wide"),
    }
}

#[function_component(FilmForm)]
pub(super) fn film_form(props: &FilmFormProps) -> Html {
    let lang = props.lang;
    let project = props.project.as_ref();
    let id = project.map(|film| film.id);
    let editing = id.is_some();
    let title = project.map_or("", |film| film.title.as_str());
    let theme = project.map_or("", |film| film.theme.as_str());
    let description = project.map_or("", |film| film.description.as_str());
    let dub = project.map_or("th", |film| film.dub_language.as_str()).to_owned();
    let main_model = project.map_or("", |film| film.main_model.as_str()).to_owned();
    let realistic = project.is_some_and(|film| film.realistic);
    let main_models = crate::web::pickers::use_main_models();
    let aspect = use_state_eq(|| project.map_or(Aspect::Wide, |film| film.aspect));
    let resolution =
        use_state_eq(|| project.map_or(FilmResolution::default(), |film| film.resolution));
    let missing_story = use_state_eq(|| false);
    let (width, height) = resolution.export_size(*aspect);
    let selected_aspect = ASPECTS
        .iter()
        .find(|(choice, _)| choice == &*aspect)
        .map_or("wide", |(_, key)| *key);
    let save = {
        let fire = props.fire.clone();
        let missing_story = missing_story.clone();
        move |event: SubmitEvent| {
            event.prevent_default();
            let Some(data) = event
                .target()
                .and_then(|target| target.dyn_into::<HtmlFormElement>().ok())
                .and_then(|element| FormData::new_with_form(&element).ok())
            else {
                return;
            };
            let theme = field(&data, "theme");
            let description = field(&data, "description");
            let blank = !editing && theme.trim().is_empty() && description.trim().is_empty();
            missing_story.set(blank);
            if blank {
                return;
            }
            let settings = json!({
                "title": field(&data, "title").trim(),
                "theme": theme.trim(),
                "description": description.trim(),
                "aspect": field(&data, "aspect"),
                "resolution": field(&data, "resolution"),
                "dub_language": field(&data, "dub_language"),
                "main_model": field(&data, "main_model"),
                "realistic": data.has("realistic"),
            });
            fire.emit(match id {
                Some(series) => {
                    Action::new("update_film", json!({"series":series,"settings":settings}))
                        .to(ResultTarget::FilmEdited)
                }
                None => Action::new("create_film", json!({"settings":settings}))
                    .to(ResultTarget::Series),
            });
        }
    };
    let on_aspect = {
        let aspect = aspect.clone();
        Callback::from(move |event: Event| {
            let selected = event.target_unchecked_into::<HtmlSelectElement>().value();
            if let Some((choice, _)) = ASPECTS.iter().find(|(_, key)| *key == selected) {
                aspect.set(*choice);
            }
        })
    };
    let on_resolution = {
        let resolution = resolution.clone();
        Callback::from(move |event: Event| {
            let selected = event.target_unchecked_into::<HtmlSelectElement>().value();
            if let Some((choice, ..)) = RESOLUTIONS.iter().find(|(_, key, _)| *key == selected) {
                resolution.set(*choice);
            }
        })
    };
    html! {
        <section class="film-form-page media-library" aria-labelledby="film-form-title">
            if !editing {
                <button class="media-library-back" type="button" onclick={props.back.clone()}>
                    <span aria-hidden="true">{"←"}</span>{lang.t("คลังโปรเจ้ค", "Project library")}
                </button>
            }
            <header class="media-library-heading">
                <h1 id="film-form-title">{if editing {
                    lang.t("แก้ข้อมูลโปรเจ้ค", "Edit project")
                } else {
                    lang.t("สร้างโปรเจ้ค", "Create project")
                }}</h1>
                if let Some(templates) = &props.templates {
                    <button type="button" class="from-template" onclick={templates.clone()}>
                        {lang.t("ยังไม่มีเรื่อง? เลือกจากแม่แบบ", "No story yet? Pick a template")}</button>
                }
            </header>
            <form id="film-form" onsubmit={save}>
                <div class="film-form-grid">
                    <section class="panel fields" aria-labelledby="film-story-title">
                        <h2 id="film-story-title">{lang.t("เรื่องราวของโปรเจ้ค", "Project story")}</h2>
                        <label class="field">{lang.t("ชื่อโปรเจ้ค", "Project title")}
                            <input name="title" required=true maxlength="160" ~defaultValue={title.to_owned()}/>
                        </label>
                        <label class="field">{lang.t("แนวเรื่อง / ธีม", "Genre or theme")}
                            <input name="theme" list="film-genre-choices" maxlength="160" ~defaultValue={theme.to_owned()}
                                placeholder={lang.t("เลือกแนวหรือพิมพ์ของคุณเอง", "Choose a genre or type your own")}/>
                        </label>
                        <datalist id="film-genre-choices">
                            {for [
                                lang.t("ดราม่า", "Drama"), lang.t("ลึกลับ", "Mystery"),
                                lang.t("แฟนตาซี", "Fantasy"), lang.t("โรแมนติก", "Romance"),
                                lang.t("ตลก", "Comedy"), lang.t("ไซไฟ", "Science fiction"),
                            ].into_iter().map(|genre| html! {<option value={genre}/>})}
                        </datalist>
                        <label class="field">{lang.t("เรื่องย่อ", "Synopsis")}
                            <textarea name="description" rows="6" maxlength="8000" ~defaultValue={description.to_owned()}
                                placeholder={lang.t("ใครเป็นตัวเอก ต้องการอะไร และเกิดเรื่องขึ้นที่ไหน", "Who is the lead, what do they want, and where does the story happen?")}/>
                        </label>
                        if *missing_story {
                            <p class="error-text" role="alert">{lang.t("ใส่ธีมหรือเรื่องย่ออย่างน้อยหนึ่งอย่าง", "Enter a theme or a synopsis.")}</p>
                        }
                        <small class="muted">{lang.t("ใส่ธีมหรือเรื่องย่อเพื่อให้ AI ใช้ร่างแต่ละตอน", "Add a theme or synopsis for AI to use when drafting episodes.")}</small>
                    </section>
                    <section class="panel fields" aria-labelledby="film-format-title">
                        <h2 id="film-format-title">{lang.t("รูปแบบวิดีโอ", "Video format")}</h2>
                        <div class="film-format-preview" data-aspect={selected_aspect} aria-hidden="true"><span/></div>
                        <label class="field">{lang.t("สัดส่วนภาพ", "Aspect ratio")}
                            <select name="aspect" onchange={on_aspect}>
                                // 2.39:1 is no longer offered; a project that already uses it keeps it.
                                {for ASPECTS.iter().filter(|(option, _)| *option != Aspect::Scope || project.is_some_and(|film| film.aspect == Aspect::Scope)).map(|&(option, key)| html! {
                                    <option value={key} selected={option == *aspect}>{aspect_name(option, lang)}</option>
                                })}
                            </select>
                        </label>
                        <label class="field">{lang.t("ความละเอียด", "Resolution")}
                            <select name="resolution" onchange={on_resolution}>
                                {for RESOLUTIONS.iter().map(|&(option, key, label)| html! {
                                    <option value={key} selected={option == *resolution}>{label}</option>
                                })}
                            </select>
                        </label>
                        <label class="field">{lang.t("ภาษาเสียงพากย์เริ่มต้น", "Default dub language")}
                            <select name="dub_language">
                                {for DUB_LANGUAGES.iter().map(|&(code, label)| html! {
                                    <option value={code} selected={code == dub}>{label}</option>
                                })}
                                if !DUB_LANGUAGES.iter().any(|(code, _)| *code == dub) {
                                    <option value={dub.clone()} selected=true>{dub.clone()}</option>
                                }
                            </select>
                            <small class="muted">{lang.t("ภาษาของบทพูดและเสียงตัวละคร เปลี่ยนภายหลังได้", "Language of the lines and character voices. You can change it later.")}</small>
                        </label>
                        <label class="field">{lang.t("โมเดลหลักของโปรเจ้ค", "Project main model")}
                            <select name="main_model">
                                <option value="" selected={main_model.is_empty()}>{lang.t("อัตโนมัติ · 10ErosMax Turbo (ถ้าติดตั้ง)", "Auto · 10ErosMax Turbo (when installed)")}</option>
                                {for main_models.iter().filter(|file| !file.to_ascii_lowercase().contains("image") && !file.to_ascii_lowercase().contains("viggle")).map(|file| html! {
                                    <option value={file.clone()} selected={*file == main_model}>{ingod_contracts::main_model_label(file)}</option>
                                })}
                                if !main_model.is_empty() && !main_models.contains(&main_model) {
                                    <option value={main_model.clone()} selected=true>{main_model.clone()}</option>
                                }
                            </select>
                            <small class="muted">{lang.t("ใช้กับคลิปที่ไม่ได้เลือกโมเดลเอง", "Used by clips that do not pick their own model.")}</small>
                        </label>
                        <label class="check">
                            <input type="checkbox" name="realistic" checked={realistic}/>
                            {lang.t("ภาพสมจริง / แนวภาพยนตร์ (ภาพนิ่งใส่ Seedream LoRA วิดีโอใช้ความสมจริงของโมเดลหลัก)", "Realistic / cinematic (Seedream LoRA on pictures; video takes realism from the main model)")}
                        </label>
                        <output class="film-format-size" data-film-size="true" aria-live="polite">
                            {format!("{width} × {height} px")}
                        </output>
                        if editing {
                            <small class="muted">{lang.t("ใช้กับคลิปใหม่และการส่งออกตามค่าของโปรเจ้ค คลิปและไทม์ไลน์ที่บันทึกไว้จะเก็บขนาดเดิม", "Applies to new clips and exports that use the project settings. Existing clips and saved timelines keep their size.")}</small>
                        }
                    </section>
                </div>
                <div class="film-form-actions">
                    <button type="button" onclick={props.back.clone()}>{lang.t("ยกเลิก", "Cancel")}</button>
                    <button class="primary" type="submit">{if editing {
                        lang.t("บันทึกข้อมูลโปรเจ้ค", "Save project")
                    } else {
                        lang.t("สร้างโปรเจ้ค", "Create project")
                    }}</button>
                </div>
            </form>
        </section>
    }
}
