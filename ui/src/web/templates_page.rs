// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Story templates: every built-in starting point by category, what each one is like, and three
//! ways to go on from it: a project, the person's own agent, or GODO.

use super::*;
use serde::Deserialize;
use web_sys::{HtmlDialogElement, HtmlInputElement};

/// The text of a template in one language.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Words {
    idea: String,
    genre: String,
    tone: String,
    look: String,
    engine: String,
    moments: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Template {
    id: String,
    category: String,
    title_th: String,
    title_en: String,
    summary_th: String,
    aspect: String,
    episodes: u16,
    min_minutes: f32,
    max_minutes: f32,
    th: Words,
    en: Words,
}

impl Template {
    fn words(&self, lang: Lang) -> &Words {
        match lang {
            Lang::Th => &self.th,
            Lang::En => &self.en,
        }
    }

    fn title(&self, lang: Lang) -> &str {
        match lang {
            Lang::Th => &self.title_th,
            Lang::En => &self.title_en,
        }
    }

    /// One or two sentences: the Thai summary, or the start of the English idea.
    fn summary(&self, lang: Lang) -> String {
        match lang {
            Lang::Th => self.summary_th.clone(),
            Lang::En => self.en.idea.split_inclusive(". ").next().unwrap_or_default().trim().to_owned(),
        }
    }

    fn length(&self, lang: Lang) -> String {
        let span = if self.max_minutes <= 1.0 {
            range(self.min_minutes * 60.0, self.max_minutes * 60.0, lang.t("วินาที", "s"))
        } else {
            range(self.min_minutes, self.max_minutes, lang.t("นาที", "min"))
        };
        match (self.episodes, lang) {
            (1, Lang::Th) => format!("ตอนเดียวจบ · {span}"),
            (1, Lang::En) => format!("One episode · {span}"),
            (n, Lang::Th) => format!("{n} ตอน · ตอนละ {span}"),
            (n, Lang::En) => format!("{n} episodes · {span} each"),
        }
    }
}

fn range(low: f32, high: f32, unit: &str) -> String {
    if (high - low).abs() < 0.01 { format!("{low} {unit}") } else { format!("{low}–{high} {unit}") }
}

const CATEGORIES: [(&str, &str, &str); 8] = [
    ("drama", "ละคร", "Drama"),
    ("comic", "การ์ตูน", "Cartoon"),
    ("mv", "เอ็มวีเพลง", "Music video"),
    ("ad", "โฆษณา", "Advert"),
    ("pet", "สัตว์เลี้ยง", "Pets"),
    ("game", "เกม", "Game"),
    ("talking", "พูดหน้ากล้อง", "Talking to camera"),
    ("other", "อื่น ๆ", "Other"),
];

fn category_name(category: &str, lang: Lang) -> &'static str {
    CATEGORIES.iter().find(|(id, ..)| *id == category).map_or("", |(_, th, en)| lang.t(th, en))
}

fn shape_name(aspect: &str, lang: Lang) -> &'static str {
    match aspect {
        "vertical" => lang.t("แนวตั้ง", "Vertical"),
        "square" => lang.t("สี่เหลี่ยม", "Square"),
        _ => lang.t("แนวนอน", "Wide"),
    }
}

/// How many episodes the person wants to see.
#[derive(Clone, Copy, PartialEq)]
enum Length {
    Any,
    One,
    Many,
}

fn matches(template: &Template, words: &[String]) -> bool {
    let text = format!(
        "{} {} {} {} {} {} {} {}",
        template.title_th, template.title_en, template.summary_th, template.th.genre, template.en.genre, template.th.idea,
        template.th.tone, template.en.tone
    )
    .to_lowercase();
    words.iter().all(|word| text.contains(word.as_str()))
}

#[derive(Properties, PartialEq)]
pub struct Props {
    pub lang: Lang,
    pub guide: Option<String>,
    pub fire: Fire,
}

#[function_component(TemplatesPage)]
pub fn templates_page(props: &Props) -> Html {
    let lang = props.lang;
    let list = use_state(Vec::<Template>::new);
    let error = use_state(String::new);
    let category = use_state(String::new);
    let search = use_state(String::new);
    let shape = use_state(String::new);
    let length = use_state(|| Length::Any);
    let chosen = use_state(|| None::<usize>);
    let copied = use_state(|| false);
    let dialog = use_node_ref();
    {
        let (list, error) = (list.clone(), error.clone());
        use_effect_with((), move |()| {
            spawn_local(async move {
                match invoke::<Vec<Template>>("story_templates", json!({})).await {
                    Ok(mut found) => {
                        // Same order as the tabs, so "All" opens on the dramas.
                        found.sort_by_key(|t| CATEGORIES.iter().position(|(id, ..)| *id == t.category));
                        list.set(found);
                    }
                    Err(message) => error.set(message),
                }
            });
            || ()
        });
    }
    {
        let dialog = dialog.clone();
        use_effect_with(*chosen, move |chosen| {
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                if chosen.is_some() && !dialog.open() {
                    let _ = dialog.show_modal();
                    dialog.set_scroll_top(0);
                } else if chosen.is_none() && dialog.open() {
                    dialog.close();
                }
            }
            || ()
        });
    }

    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    // The counts on the tabs follow the search and the other filters, so an empty tab shows itself.
    let fits: Vec<(usize, &Template)> = list
        .iter()
        .enumerate()
        .filter(|(_, t)| shape.is_empty() || t.aspect == *shape)
        .filter(|(_, t)| match *length {
            Length::Any => true,
            Length::One => t.episodes == 1,
            Length::Many => t.episodes > 1,
        })
        .filter(|(_, t)| matches(t, &words))
        .collect();
    let shown: Vec<(usize, &Template)> =
        fits.iter().copied().filter(|(_, t)| category.is_empty() || t.category == *category).collect();
    let tab = |id: &'static str, label: &str| {
        let count = fits.iter().filter(|(_, t)| id.is_empty() || t.category == id).count();
        let category = category.clone();
        html! {
            <button type="button" class={classes!((*category == id).then_some("selected"))} aria-pressed={(*category == id).to_string()}
                onclick={Callback::from(move |_: MouseEvent| category.set(id.to_owned()))}>
                {label}<small>{count}</small>
            </button>
        }
    };
    let on_search = {
        let search = search.clone();
        Callback::from(move |event: InputEvent| search.set(event.target_unchecked_into::<HtmlInputElement>().value()))
    };
    let on_shape = {
        let shape = shape.clone();
        Callback::from(move |event: Event| shape.set(event.target_unchecked_into::<HtmlSelectElement>().value()))
    };
    let on_length = {
        let length = length.clone();
        Callback::from(move |event: Event| {
            length.set(match event.target_unchecked_into::<HtmlSelectElement>().value().as_str() {
                "one" => Length::One,
                "many" => Length::Many,
                _ => Length::Any,
            });
        })
    };
    let close = {
        let chosen = chosen.clone();
        Callback::from(move |()| chosen.set(None))
    };

    html! {
        <section class="templates-page" aria-labelledby="templates-title">
            <header class="templates-head">
                <h1 id="templates-title">{lang.t("แม่แบบเรื่อง", "Story templates")}</h1>
                <p class="muted">{lang.t(
                    "โครงเรื่องพร้อมใช้ กดดูว่าเรื่องเป็นยังไง ภาพแบบไหน แล้วเอาไปทำต่อเป็นเรื่องของคุณเอง",
                    "Ready story shapes. Open one to see what happens and how it looks, then make it your own.")}</p>
            </header>
            <div class="templates-filter">
                <div class="template-tabs" role="group" aria-label={lang.t("หมวด", "Category")}>
                    {tab("", lang.t("ทั้งหมด", "All"))}
                    {for CATEGORIES.iter().map(|&(id, th, en)| tab(id, lang.t(th, en)))}
                </div>
                <div class="template-search">
                    <input type="search" value={(*search).clone()} oninput={on_search}
                        placeholder={lang.t("ค้นหา เช่น แม่ผัว ผี แมว ล้างแค้น", "Search, e.g. revenge, ghost, cat")}
                        aria-label={lang.t("ค้นหาแม่แบบ", "Search templates")}/>
                    <select onchange={on_shape} aria-label={lang.t("สัดส่วนภาพ", "Shape")}>
                        <option value="" selected={shape.is_empty()}>{lang.t("ทุกสัดส่วนภาพ", "Any shape")}</option>
                        {for ["vertical", "wide", "square"].into_iter().map(|id| html! {
                            <option value={id} selected={*shape == id}>{shape_name(id, lang)}</option>
                        })}
                    </select>
                    <select onchange={on_length} aria-label={lang.t("จำนวนตอน", "Episodes")}>
                        <option value="" selected={*length == Length::Any}>{lang.t("กี่ตอนก็ได้", "Any length")}</option>
                        <option value="one" selected={*length == Length::One}>{lang.t("ตอนเดียวจบ", "One episode")}</option>
                        <option value="many" selected={*length == Length::Many}>{lang.t("หลายตอน", "Several episodes")}</option>
                    </select>
                </div>
            </div>
            if !error.is_empty() {
                <p class="task-notice is-error" role="alert">{(*error).clone()}</p>
            }
            if shown.is_empty() && !list.is_empty() {
                <p class="muted templates-none">{lang.t("ไม่มีแม่แบบที่ตรงกับคำนี้ ลองคำอื่นหรือเปลี่ยนหมวด", "No template matches. Try another word or category.")}</p>
            }
            <ul class="template-cards">
                {for shown.iter().map(|&(index, t)| {
                    let (chosen, copied) = (chosen.clone(), copied.clone());
                    html! {
                        <li key={t.id.clone()}>
                            <button type="button" class="template-card" data-category={t.category.clone()}
                                onclick={Callback::from(move |_: MouseEvent| { copied.set(false); chosen.set(Some(index)); })}>
                                <span class="template-kind">{category_name(&t.category, lang)}</span>
                                <strong>{t.title(lang)}</strong>
                                <span class="template-summary">{t.summary(lang)}</span>
                                <span class="template-genre">{&t.words(lang).genre}</span>
                                <span class="template-facts">
                                    <i class="template-shape" data-shape={t.aspect.clone()} title={shape_name(&t.aspect, lang)}></i>
                                    {format!("{} · {}", shape_name(&t.aspect, lang), t.length(lang))}
                                </span>
                            </button>
                        </li>
                    }
                })}
            </ul>
            <dialog ref={dialog} class="template-dialog" aria-labelledby="template-name"
                onclose={ let close = close.clone(); Callback::from(move |_: Event| close.emit(())) }
                onclick={ let close = close.clone(); Callback::from(move |event: MouseEvent| {
                    // A click on the dimmed area around the box lands on the dialog itself.
                    if event.target_dyn_into::<HtmlDialogElement>().is_some() { close.emit(()); }
                }) }>
                if let Some(t) = chosen.and_then(|index| list.get(index)) {
                    {detail(t, lang, props.guide.as_deref(), &props.fire, &copied, &close)}
                }
            </dialog>
        </section>
    }
}

fn detail(
    t: &Template,
    lang: Lang,
    guide: Option<&str>,
    fire: &Fire,
    copied: &UseStateHandle<bool>,
    close: &Callback<()>,
) -> Html {
    let words = t.words(lang);
    let message = agent_message(t, lang, guide);
    let copy = {
        let (message, copied) = (message.clone(), copied.clone());
        Callback::from(move |_: MouseEvent| {
            if let Some(window) = web_sys::window() {
                let _ = window.navigator().clipboard().write_text(&message);
                copied.set(true);
            }
        })
    };
    let project = {
        let (fire, close) = (fire.clone(), close.clone());
        let settings = json!({
            "title": t.title(lang), "theme": words.genre, "description": story(t, lang), "aspect": t.aspect,
            "resolution": "p720", "dub_language": lang.t("th", "en"), "main_model": "", "realistic": false,
        });
        Callback::from(move |_: MouseEvent| {
            close.emit(());
            fire.emit(Action::new("create_film", json!({"settings": settings.clone()})).to(ResultTarget::Series));
        })
    };
    let godo = {
        let close = close.clone();
        let text = match lang {
            Lang::Th => format!("ทำซีรีส์จากแม่แบบ \"{}\" (template: {}) {} เล่าเรื่องให้ฟังก่อน แล้วค่อยถามก่อนเริ่มเรนเดอร์", t.title_th, t.id, t.length(lang)),
            Lang::En => format!("Make a series from the template \"{}\" (template: {}), {}. Tell me the story first, and ask before rendering.", t.title_en, t.id, t.length(lang)),
        };
        Callback::from(move |_: MouseEvent| {
            close.emit(());
            super::godo::ask(text.clone());
        })
    };
    let part = |title: &str, text: &str| html! {<section><h3>{title}</h3><p>{text}</p></section>};
    html! {<>
        <header class="template-dialog-head">
            <div>
                <span class="template-kind" data-category={t.category.clone()}>{category_name(&t.category, lang)}</span>
                <h2 id="template-name">{t.title(lang)}</h2>
                <p class="template-facts">
                    <i class="template-shape" data-shape={t.aspect.clone()}></i>
                    {format!("{} · {}", shape_name(&t.aspect, lang), t.length(lang))}
                </p>
            </div>
            <button type="button" class="ghost" onclick={ let close = close.clone(); Callback::from(move |_: MouseEvent| close.emit(())) }
                aria-label={lang.t("ปิด", "Close")}>{"✕"}</button>
        </header>
        <div class="template-body">
            {part(lang.t("เรื่อง", "The story"), &words.idea)}
            {part(lang.t("แนวและอารมณ์", "Genre and mood"), &format!("{} · {}", words.genre, words.tone))}
            {part(lang.t("หน้าตาของภาพ", "How it looks"), &words.look)}
            {part(lang.t("แต่ละตอนเดินเรื่องยังไง", "How an episode is built"), &words.engine)}
            <section>
                <h3>{lang.t("ภาพที่ควรมีในเรื่อง", "Moments to include")}</h3>
                <ul>{for words.moments.iter().map(|m| html! {<li>{m}</li>})}</ul>
            </section>
        </div>
        <footer class="template-actions">
            <p class="muted">{lang.t(
                "ตัวละคร สถานที่ และเหตุการณ์เปลี่ยนได้หมด บอกเอเจนต์ว่าอยากได้แบบไหน",
                "People, places and events are yours to change: tell your agent what you want.")}</p>
            if guide.is_some() {
                <button type="button" class="primary" onclick={copy}>{if **copied {
                    lang.t("คัดลอกแล้ว ✓ ไปวางใน OpenCode ได้เลย", "Copied ✓ Paste it into OpenCode")
                } else {
                    lang.t("คัดลอกคำสั่งไปวางใน OpenCode", "Copy the order for OpenCode")
                }}</button>
            }
            <button type="button" onclick={godo}>{lang.t("ให้โกโดทำ", "Ask GODO")}</button>
            <button type="button" onclick={project}>{lang.t("สร้างโปรเจ้คจากแบบนี้", "Make a project from it")}</button>
        </footer>
    </>}
}

/// The template as the project's synopsis, for the brain that drafts episodes in the app.
fn story(t: &Template, lang: Lang) -> String {
    let words = t.words(lang);
    let moments = words.moments.iter().map(|m| format!("- {m}")).collect::<Vec<_>>().join("\n");
    match lang {
        Lang::Th => format!(
            "{}\n\nอารมณ์: {}\nภาพ: {}\nแต่ละตอน: {}\nภาพที่ควรมี:\n{moments}\n\nแม่แบบ: {}",
            words.idea, words.tone, words.look, words.engine, t.id
        ),
        Lang::En => format!(
            "{}\n\nMood: {}\nLook: {}\nEach episode: {}\nMoments:\n{moments}\n\nTemplate: {}",
            words.idea, words.tone, words.look, words.engine, t.id
        ),
    }
}

fn agent_message(t: &Template, lang: Lang, guide: Option<&str>) -> String {
    let guide = guide.unwrap_or("AGENTS.md");
    match lang {
        Lang::Th => format!(
            "อ่านไฟล์ \"{guide}\" แล้วทำตามนั้น ฉันอยากทำเรื่องจากแม่แบบ \"{}\" (template: {}) เล่าเรื่องย่อให้ฟังก่อน ถามฉันว่าอยากเปลี่ยนอะไร และถามก่อนเริ่มเรนเดอร์",
            t.title_th, t.id
        ),
        Lang::En => format!(
            "Read the file \"{guide}\" and follow it. I want to make the story template \"{}\" (template: {}). Tell me the story first, ask what I want to change, and ask before rendering.",
            t.title_en, t.id
        ),
    }
}
