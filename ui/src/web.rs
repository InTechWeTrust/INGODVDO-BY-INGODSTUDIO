// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

mod agent_card;
mod cost_meter;
mod model_guide;
mod dashboard;
mod delete_item;
mod fill;
mod folders;
mod film_form;
mod godo;
mod help;
mod i18n;
mod library;
mod model_panel;
mod models_page;
mod pickers;
mod runtime_view;
mod shell;
mod skills_panel;
mod speech_panel;
mod standby;
mod studio;
mod templates_page;
mod theme;
use theme::Theme;
mod update_panel;
mod views;
mod versions;
mod visual_qc;

use gloo_timers::callback::Interval;
use i18n::Lang;
use ingod_contracts::*;
use serde::Serialize;
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::spawn_local;
use web_sys::{FormData, HtmlFormElement, HtmlSelectElement};
use yew::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn tauri_invoke(command: &str, args: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = convertFileSrc)]
    fn asset_url(path: &str) -> String;
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen, catch)]
    async fn tauri_listen(event: &str, callback: &js_sys::Function) -> Result<JsValue, JsValue>;
}

async fn invoke<T: serde::de::DeserializeOwned>(name: &str, args: Value) -> Result<T, String> {
    let js = js_sys::JSON::parse(&args.to_string()).map_err(js_error)?;
    let rs = tauri_invoke(name, js).await.map_err(js_error)?;
    serde_wasm_bindgen::from_value(rs).map_err(|e| e.to_string())
}

fn js_error(error: JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}

#[hook]
fn use_app_event(name: &'static str, handler: Callback<Value>) {
    let current = use_mut_ref(|| handler.clone());
    *current.borrow_mut() = handler;
    use_effect_with(name, move |&name| {
        let listening = Rc::new(Cell::new(true));
        let subscription = Rc::new(std::cell::RefCell::new(None));
        let active = listening.clone();
        let registration = subscription.clone();
        spawn_local(async move {
            let callback = Closure::<dyn FnMut(JsValue)>::new(move |event| {
                let payload = js_sys::Reflect::get(&event, &JsValue::from_str("payload"))
                    .ok()
                    .and_then(|value| serde_wasm_bindgen::from_value::<Value>(value).ok());
                if let Some(payload) = payload {
                    current.borrow().emit(payload);
                }
            });
            if let Ok(unlisten) = tauri_listen(name, callback.as_ref().unchecked_ref()).await
                && let Ok(unlisten) = unlisten.dyn_into::<js_sys::Function>()
            {
                if active.get() {
                    *registration.borrow_mut() = Some((unlisten, callback));
                } else {
                    unlisten_event(unlisten, callback);
                }
            }
        });
        move || {
            listening.set(false);
            if let Some((unlisten, callback)) = subscription.borrow_mut().take() {
                unlisten_event(unlisten, callback);
            }
        }
    });
}

fn unlisten_event(unlisten: js_sys::Function, callback: Closure<dyn FnMut(JsValue)>) {
    spawn_local(async move {
        if let Ok(result) = unlisten.call0(&JsValue::UNDEFINED) {
            let _ = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&result)).await;
        }
        drop(callback);
    });
}

#[derive(Properties, PartialEq)]
struct HelpProps {
    #[prop_or_default]
    lang: Lang,
    topic: &'static str,
    text: &'static str,
}

#[function_component(Help)]
fn help(props: &HelpProps) -> Html {
    html! {<details class="field-help">
        <summary aria-label={format!("{} · {}", props.lang.t("วิธีใช้", "Help"), props.topic)}>
            {props.lang.t("? วิธีใช้", "? Help")}
        </summary>
        <p>{props.text}</p>
    </details>}
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Library,
    Templates,
    NewFilm,
    Film(Id, FilmTab),
    Episode {
        film: Id,
        episode: Id,
        tab: EpisodeTab,
    },
    Studio,
    Queue,
    Speech,
    Models,
    Settings,
}

impl Page {
    fn film(self) -> Option<Id> {
        match self {
            Self::Film(film, _) | Self::Episode { film, .. } => Some(film),
            _ => None,
        }
    }

    fn episode(self) -> Option<Id> {
        match self {
            Self::Episode { episode, .. } => Some(episode),
            _ => None,
        }
    }

    fn clips(film: Id, episode: Id) -> Self {
        Self::Episode {
            film,
            episode,
            tab: EpisodeTab::Clips,
        }
    }

    fn route(self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Templates => "templates",
            Self::NewFilm => "film-create",
            Self::Film(_, FilmTab::Episodes) => "film",
            Self::Film(_, FilmTab::Edit) => "film-edit",
            Self::Film(_, FilmTab::References(_)) => "references",
            Self::Film(_, FilmTab::Planner) => "planner",
            Self::Episode {
                tab: EpisodeTab::Clips,
                ..
            } => "clips",
            Self::Episode {
                tab: EpisodeTab::Create,
                ..
            } => "episode-create",
            Self::Episode {
                tab: EpisodeTab::Edit,
                ..
            } => "episode-edit",
            Self::Studio => "studio",
            Self::Queue => "queue",
            Self::Speech => "speech",
            Self::Models => "models",
            Self::Settings => "settings",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum FilmTab {
    Episodes,
    Edit,
    References(pickers::AssetKind),
    Planner,
}

#[derive(Clone, Copy, PartialEq)]
enum EpisodeTab {
    Clips,
    Create,
    Edit,
}

#[derive(PartialEq)]
enum Notice {
    Working,
    /// A cover being drawn: GPT Image or Tela takes a minute or two.
    Drawing(bool),
    Done,
    Queued(u64),
    Deleted {
        removed: u64,
        retained: u64,
        recovery: Option<String>,
    },
    Error(String),
}

#[derive(Clone, Copy, PartialEq)]
enum ResultTarget {
    Refresh,
    Series,
    FilmEdited,
    Episode,
    Workspace,
    Diagnostic,
    Output,
    Deleted,
}

struct Action {
    name: &'static str,
    args: Value,
    target: ResultTarget,
    created: Option<Callback<Id>>,
    failed: Option<Callback<String>>,
    /// Told when the action succeeded, whatever it returned.
    done: Option<Callback<()>>,
}

impl Action {
    fn new(name: &'static str, args: Value) -> Self {
        Self {
            name,
            args,
            target: ResultTarget::Refresh,
            created: None,
            failed: None,
            done: None,
        }
    }
    fn to(mut self, target: ResultTarget) -> Self {
        self.target = target;
        self
    }

    fn on_created(mut self, handler: Callback<Id>) -> Self {
        self.created = Some(handler);
        self
    }

    fn on_failed(mut self, handler: Callback<String>) -> Self {
        self.failed = Some(handler);
        self
    }

    fn on_done(mut self, handler: Callback<()>) -> Self {
        self.done = Some(handler);
        self
    }
}

type Fire = Callback<Action>;

/// Ask the person to confirm, in the app's own box. The Windows message box (what
/// `window.confirm` becomes under Tauri) plays the system "ding" on every delete; this one is
/// silent. Enter or the OK button says yes; Escape, Cancel or a click outside says no.
pub(crate) async fn ask(message: &str) -> bool {
    use wasm_bindgen::{closure::Closure, JsCast};
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return false };
    // Inside `.app`, where the theme colours (--panel, --ink, --stroke) are defined.
    let Some(host) = document
        .query_selector(".app")
        .ok()
        .flatten()
        .or_else(|| document.body().map(Into::into))
    else {
        return false;
    };
    let Some(dialog) = document
        .create_element("dialog")
        .ok()
        .and_then(|e| e.dyn_into::<web_sys::HtmlDialogElement>().ok())
    else {
        return false;
    };
    let thai = message.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c));
    let (yes, no) = if thai { ("ตกลง", "ยกเลิก") } else { ("OK", "Cancel") };
    dialog.set_class_name("ask-dialog");
    dialog.set_inner_html(&format!(
        r#"<form method="dialog"><p class="ask-text"></p><div class="ask-actions"><button type="submit" value="no" class="small">{no}</button><button type="submit" value="yes" class="primary small" autofocus>{yes}</button></div></form>"#
    ));
    if let Ok(Some(text)) = dialog.query_selector(".ask-text") {
        text.set_text_content(Some(message));
    }
    if host.append_child(&dialog).is_err() || dialog.show_modal().is_err() {
        dialog.remove();
        return false;
    }
    // A click on the backdrop (the dialog element itself, outside the form) cancels.
    let outside = {
        let dialog = dialog.clone();
        Closure::<dyn Fn(web_sys::MouseEvent)>::new(move |event: web_sys::MouseEvent| {
            if event.target().and_then(|t| t.dyn_into::<web_sys::HtmlDialogElement>().ok()).is_some() {
                dialog.close_with_return_value("no");
            }
        })
    };
    let _ = dialog.add_event_listener_with_callback("click", outside.as_ref().unchecked_ref());
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let dialog_for_close = dialog.clone();
        let on_close = Closure::once_into_js(move || {
            let _ = resolve.call1(&wasm_bindgen::JsValue::NULL, &(dialog_for_close.return_value() == "yes").into());
        });
        let _ = dialog.add_event_listener_with_callback("close", on_close.unchecked_ref());
    });
    let answer = wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    drop(outside);
    dialog.remove();
    answer
}

const VOLUME_KEY: &str = "ingodvdo.volume";

/// Every player keeps the last volume (and mute) the person set: saved when any video or audio
/// changes it, applied to each one that loads, so Play all and the next clip do not jump to full.
fn remember_volume() {
    use wasm_bindgen::{JsCast, closure::Closure};
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    let saved = || {
        theme_storage()
            .and_then(|s| s.get_item(VOLUME_KEY).ok().flatten())
            .and_then(|text| {
                let (volume, muted) = text.split_once(':')?;
                Some((volume.parse::<f64>().ok()?.clamp(0.0, 1.0), muted == "1"))
            })
    };
    // Set while a saved level is being applied, so that change is not saved back.
    let applying = std::rc::Rc::new(std::cell::Cell::new(false));
    let on_change = {
        let applying = applying.clone();
        Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            if applying.get() {
                return;
            }
            if let Some(media) = event.target().and_then(|t| t.dyn_into::<web_sys::HtmlMediaElement>().ok())
                && let Some(storage) = theme_storage()
            {
                let _ = storage.set_item(VOLUME_KEY, &format!("{}:{}", media.volume(), u8::from(media.muted())));
            }
        })
    };
    let on_load = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if let Some(media) = event.target().and_then(|t| t.dyn_into::<web_sys::HtmlMediaElement>().ok())
            && let Some((volume, muted)) = saved()
        {
            applying.set(true);
            media.set_volume(volume);
            media.set_muted(muted);
            applying.set(false);
        }
    });
    // Media events do not bubble: listen in the capture phase on the whole page.
    let _ = document.add_event_listener_with_callback_and_bool("volumechange", on_change.as_ref().unchecked_ref(), true);
    for kind in ["loadedmetadata", "play"] {
        let _ = document.add_event_listener_with_callback_and_bool(kind, on_load.as_ref().unchecked_ref(), true);
    }
    on_change.forget();
    on_load.forget();
}

#[function_component(App)]
pub fn app() -> Html {
    use_effect_with((), |()| remember_volume());
    let board = use_state(Board::default);
    let board_scope = use_state_eq(|| None::<Option<Id>>);
    let page = use_state(|| Page::Library);
    // The first start after the installer opens the Models page, where the chosen downloads begin.
    {
        let page = page.clone();
        use_effect_with((), move |()| {
            spawn_local(async move {
                if let Ok(Some(_)) = invoke::<Option<String>>("first_run", json!({"take": false})).await {
                    page.set(Page::Models);
                }
            });
            || ()
        });
    }
    // Checks GitHub once at start; a newer signed release shows a banner that opens Settings.
    let new_version = use_state(|| None::<String>);
    {
        let new_version = new_version.clone();
        use_effect_with((), move |()| {
            spawn_local(async move {
                if let Ok(info) = invoke::<Value>("check_app_update", json!({})).await {
                    new_version.set(info["version"].as_str().map(str::to_owned));
                }
            });
            || ()
        });
    }
    let current_page = use_mut_ref(|| *page);
    *current_page.borrow_mut() = *page;
    let last_workspace = use_mut_ref(|| None::<Page>);
    if page.film().is_some() {
        *last_workspace.borrow_mut() = Some(*page);
    }
    let settings_open = *page == Page::Settings;
    let settings_return = settings_open.then(|| *last_workspace.borrow()).flatten();
    let workspace_page = settings_return.unwrap_or(*page);
    let main_panel = use_node_ref();
    let language = use_state(Lang::load);
    let lang = *language;
    let reload = use_state(|| 0_u64);
    let refresh_count = use_mut_ref(|| 0_u64);
    let runtime_view::RuntimeView {
        settings,
        saved_mode,
        status,
    } = runtime_view::use_runtime(*reload, refresh_count.clone());
    let model_epoch = use_state(|| 0_u64);
    let models_changed = {
        let model_epoch = model_epoch.clone();
        Callback::from(move |_| model_epoch.set((*model_epoch).wrapping_add(1)))
    };
    // The install checklist opens once, on the first launch, until the person closes it.
    let first_run = use_state(|| {
        theme_storage().is_some_and(|store| store.get_item("models-checklist-done").ok().flatten().is_none())
    });
    // An agent may have set up everything before this window first opens: then nothing is left to install.
    {
        let first_run = first_run.clone();
        let ready = status.as_ref().is_some_and(|s| {
            s.tela_ready && s.media_ready && !s.model_errors.iter().any(|(mode, _)| *mode == Mode::TextVideo)
        });
        use_effect_with(status.is_some(), move |_| {
            if ready {
                first_run.set(false);
            }
        });
    }
    let notice = use_state(|| None::<Notice>);
    // Counts notices, so a "done" toast closes itself only if nothing newer replaced it.
    let notice_count = use_mut_ref(|| 0u64);
    let board_error = use_state_eq(String::new);
    let pending_actions = use_mut_ref(Vec::<(&'static str, Value)>::new);
    let diagnostic = use_state(String::new);
    let output = use_state(|| None::<(Id, String)>);
    let theme = use_state(|| {
        Theme::read(
            theme_storage()
                .and_then(|store| store.get_item("theme").ok().flatten())
                .as_deref(),
        )
    });
    let series = workspace_page.film();
    let episode = workspace_page.episode();
    let board_ready = *board_scope == Some(episode);
    let project = board.projects.iter().find(|p| Some(p.id) == series);
    let (aspect, resolution) = project.map_or((Aspect::Wide, FilmResolution::default()), |p| {
        (p.aspect, p.resolution)
    });

    {
        let main_panel = main_panel.clone();
        let notice = notice.clone();
        use_effect_with(*page, move |_| {
            if let Some(element) = main_panel.cast::<web_sys::Element>() {
                element.set_scroll_top(0);
            }
            if let Some(window) = web_sys::window() {
                window.scroll_to_with_x_and_y(0.0, 0.0);
            }
            if matches!(&*notice, Some(Notice::Done)) {
                notice.set(None);
            }
        });
    }

    use_effect_with(lang, move |lang| {
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
        {
            let _ = element.set_attribute("lang", lang.code());
        }
    });

    {
        let board = board.clone();
        let board_scope = board_scope.clone();
        let board_error = board_error.clone();
        use_effect_with((episode, *reload), move |&(ep, _)| {
            let active = Rc::new(Cell::new(true));
            let pending = Rc::new(Cell::new(false));
            let refresh = {
                let active = active.clone();
                move || {
                    // A hidden window does not poll; it refreshes when it is shown again.
                    let hidden = web_sys::window()
                        .and_then(|w| w.document())
                        .is_some_and(|d| d.hidden());
                    if hidden || pending.replace(true) {
                        return;
                    }
                    let pending = pending.clone();
                    let active = active.clone();
                    let board = board.clone();
                    let board_scope = board_scope.clone();
                    let board_error = board_error.clone();
                    spawn_local(async move {
                        match invoke::<Board>("board", json!({"episode":ep})).await {
                            Ok(data) if active.get() => {
                                board.set(data);
                                board_scope.set(Some(ep));
                                board_error.set(String::new());
                            }
                            Err(error) if active.get() => board_error.set(error),
                            _ => {}
                        }
                        pending.set(false);
                    });
                }
            };
            refresh();
            let interval = Interval::new(3000, refresh);
            move || {
                active.set(false);
                drop(interval);
            }
        });
    }

    let fire = {
        let notice = notice.clone();
        let reload = reload.clone();
        let refresh_count = refresh_count.clone();
        let route = page.clone();
        let origin = *page;
        let current_page = current_page.clone();
        let last_workspace = last_workspace.clone();
        let diagnostic = diagnostic.clone();
        let output = output.clone();
        let pending_actions = pending_actions.clone();
        let saved_mode = saved_mode.clone();
        Callback::from(move |action: Action| {
            let key = match action.name {
                "create_film" => (action.name, Value::Null),
                "save_settings" | "set_model_standby" => ("save_settings", Value::Null),
                "update_film" | "import_episode" => (action.name, action.args["series"].clone()),
                _ => (action.name, action.args.clone()),
            };
            let next_mode = match action.name {
                "set_model_standby" => action.args["mode"].as_str(),
                "save_settings" => action.args["settings"]["model_standby"].as_str(),
                _ => None,
            }
            .and_then(standby::mode);
            let saved_mode = saved_mode.clone();
            {
                let mut pending = pending_actions.borrow_mut();
                if pending.contains(&key) {
                    if let Some(handler) = action.failed {
                        handler.emit("Already saving these changes".to_owned());
                    }
                    return;
                }
                pending.push(key.clone());
            }
            let pending_actions = pending_actions.clone();
            let refresh_count = refresh_count.clone();
            let notice = notice.clone();
            let notice_count = notice_count.clone();
            let reload = reload.clone();
            let route = route.clone();
            let current_page = current_page.clone();
            let last_workspace = last_workspace.clone();
            let diagnostic = diagnostic.clone();
            let output = output.clone();
            let target_film = action.args.get("series").and_then(Value::as_i64).or(series);
            let target_episode = action
                .args
                .get("episode")
                .and_then(Value::as_i64)
                .or(episode);
            let deleted = if action.target == ResultTarget::Deleted {
                action.args.get("id").and_then(Value::as_i64).zip(
                    action
                        .args
                        .get("kind")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                )
            } else {
                None
            };
            notice.set(Some(if action.name == "generate_cover" {
                Notice::Drawing(action.args.get("engine").and_then(Value::as_str) == Some("tela"))
            } else {
                Notice::Working
            }));
            spawn_local(async move {
                let outcome = match invoke::<Value>(action.name, action.args).await {
                    Ok(value) => {
                        if next_mode.is_some() {
                            saved_mode.set(next_mode);
                        }
                        if let (Some(handler), Some(id)) = (action.created, value.as_i64()) {
                            handler.emit(id);
                        }
                        if let Some(handler) = action.done {
                            handler.emit(());
                        }
                        let outcome = match action.name {
                            "enqueue_batch" | "enqueue_episode" => {
                                value.as_u64().map_or(Notice::Done, Notice::Queued)
                            }
                            "enqueue" | "enqueue_derived" => Notice::Queued(1),
                            "delete_project_item" => Notice::Deleted {
                                removed: value["files_removed"].as_u64().unwrap_or(0),
                                retained: value["retained_files"].as_u64().unwrap_or(0),
                                recovery: value["recovery_path"].as_str().map(str::to_owned),
                            },
                            _ => Notice::Done,
                        };
                        let next = match action.target {
                            ResultTarget::Series => {
                                value.as_i64().map(|id| Page::Film(id, FilmTab::Episodes))
                            }
                            ResultTarget::FilmEdited => {
                                target_film.map(|id| Page::Film(id, FilmTab::Episodes))
                            }
                            ResultTarget::Episode => target_film
                                .zip(value.as_i64())
                                .map(|(film, episode)| Page::clips(film, episode)),
                            ResultTarget::Workspace => serde_json::from_value::<(Id, Id)>(value)
                                .ok()
                                .map(|(film, episode)| Page::clips(film, episode)),
                            ResultTarget::Diagnostic => {
                                diagnostic
                                    .set(serde_json::to_string_pretty(&value).unwrap_or_default());
                                None
                            }
                            ResultTarget::Output => {
                                output.set(target_episode.zip(value.as_str().map(str::to_owned)));
                                None
                            }
                            ResultTarget::Deleted => {
                                let gone = deleted.as_ref().map(|(id, kind)| (*id, kind.as_str()));
                                if last_workspace
                                    .borrow()
                                    .is_some_and(|cached| deleted_page(cached, gone).is_some())
                                {
                                    *last_workspace.borrow_mut() = None;
                                }
                                deleted_page(*current_page.borrow(), gone)
                            }
                            ResultTarget::Refresh => None,
                        };
                        if let Some(next) = next
                            && (action.target == ResultTarget::Deleted
                                || *current_page.borrow() == origin)
                        {
                            route.set(next);
                        }
                        let mut refresh = refresh_count.borrow_mut();
                        *refresh = refresh.wrapping_add(1);
                        reload.set(*refresh);
                        outcome
                    }
                    Err(error) => {
                        if let Some(handler) = action.failed {
                            handler.emit(error.clone());
                        }
                        Notice::Error(error)
                    }
                };
                pending_actions
                    .borrow_mut()
                    .retain(|request| request != &key);
                let fades = matches!(outcome, Notice::Done | Notice::Queued(_));
                let count = {
                    let mut count = notice_count.borrow_mut();
                    *count = count.wrapping_add(1);
                    *count
                };
                notice.set(Some(outcome));
                if fades {
                    let notice = notice.clone();
                    gloo_timers::callback::Timeout::new(2200, move || {
                        if *notice_count.borrow() == count {
                            notice.set(None);
                        }
                    })
                    .forget();
                }
            });
        })
    };

    let open_film = {
        let page = page.clone();
        Callback::from(move |film| page.set(Page::Film(film, FilmTab::Episodes)))
    };
    let edit_film = {
        let page = page.clone();
        Callback::from(move |film| page.set(Page::Film(film, FilmTab::Edit)))
    };
    let open_episode = {
        let page = page.clone();
        let studio_episode = board.studio_episode;
        Callback::from(move |(film, episode)| {
            page.set(if Some(episode) == studio_episode {
                Page::Studio
            } else {
                Page::clips(film, episode)
            });
        })
    };
    let toggle_theme = {
        let theme = theme.clone();
        Callback::from(move |_| {
            let next = theme.next();
            if let Some(store) = theme_storage() {
                let _ = store.set_item("theme", next.key());
            }
            theme.set(next);
        })
    };
    let select_language = {
        let language = language.clone();
        Callback::from(move |event: Event| {
            let select: HtmlSelectElement = event.target_unchecked_into();
            let next = if select.value() == "en" {
                Lang::En
            } else {
                Lang::Th
            };
            if let Some(store) = theme_storage() {
                let _ = store.set_item("language", next.code());
            }
            language.set(next);
        })
    };
    let current_settings = || Settings {
        model_standby: saved_mode.unwrap_or(settings.model_standby),
        ..(*settings).clone()
    };
    let saving_mode = pending_actions
        .borrow()
        .iter()
        .any(|(name, _)| *name == "save_settings");
    let close_notice = {
        let notice = notice.clone();
        Callback::from(move |_| notice.set(None))
    };

    html! {
        <div class={classes!("app", theme.key())}>
            {shell::sidebar(&page, lang, *theme, select_language, toggle_theme)}
            <main ref={main_panel} id="main-panel" data-route={page.route()}>
                // The machine's state stays on top of every page, in one slim row.
                {shell::system_status(status.as_ref(), lang, *saved_mode, saving_mode, &fire)}
                <div class="page-body">
                    if !board_error.is_empty() {
                        <p class="task-notice is-error" role="alert">
                            {format!("{} · {}", lang.t("เปิดข้อมูลโปรเจ้คไม่ได้", "Could not load the workspace"), &*board_error)}
                        </p>
                    }
                    {shell::task_notice(notice.as_ref(), lang, close_notice)}
                    <studio::Studio settings={current_settings()} status={(*status).clone()}
                        visible={*page==Page::Studio} fire={fire.clone()} model_epoch={*model_epoch}
                        models_changed={models_changed.clone()} {lang}
                        settings_page={shell::go(&page, Page::Settings)}/>
                    <speech_panel::SpeechPanel visible={*page==Page::Speech} output={settings.export_folder.clone()} {lang}/>
                    <models_page::ModelsPage {lang} visible={*page==Page::Models}
                        loaded={status.as_ref().map(|s| s.loaded_models.clone()).unwrap_or_default()}
                        gpu_total={status.as_ref().and_then(|s| s.devices.iter().find(|d| d.enabled).or(s.devices.first())).map_or(0, |d| d.total_mib)}
                        ram_total={status.as_ref().and_then(|s| s.ram_mib).map_or(0, |(_, t)| t)}
                        model_root={settings.model_root.clone()} diffusion_folder={settings.diffusion_folder.clone()}
                        model_epoch={*model_epoch} models_changed={models_changed.clone()}
                        settings_page={shell::go(&page, Page::Settings)}/>
                    <div hidden={settings_open}>
                    {match workspace_page {
                        Page::Library if board_scope.is_some() => library::films(&board, lang, &fire, open_film, edit_film, shell::go(&page, Page::NewFilm)),
                        Page::Library => shell::loading(lang),
                        Page::Templates => html! {
                            <templates_page::TemplatesPage {lang} fire={fire.clone()}
                                guide={status.as_ref().and_then(|s| s.agent_guide.clone())}/>
                        },
                        Page::NewFilm => html! {
                            <film_form::FilmForm {lang} fire={fire.clone()} back={shell::go(&page, Page::Library)}
                                templates={shell::go(&page, Page::Templates)}/>
                        },
                        Page::Film(film, FilmTab::Episodes) => {
                            if board.projects.iter().any(|project| project.id == film) {
                                library::film(&board, film, lang, &fire, open_episode, shell::go(&page, Page::Library), library::FilmLinks {
                                    references: {
                                        let page = page.clone();
                                        Callback::from(move |kind| page.set(Page::Film(film, FilmTab::References(kind))))
                                    },
                                    director: shell::go(&page, Page::Film(film, FilmTab::Planner)),
                                    edit: shell::go(&page, Page::Film(film, FilmTab::Edit)),
                                })
                            } else {
                                shell::loading(lang)
                            }
                        }
                        Page::Film(film, tab) => html! {<>
                            {shell::project_trail(&page, &board, film, None, lang)}
                            {match (tab, project) {
                                (FilmTab::References(kind), Some(_)) => html! {
                                    <views::AssetPanel key={format!("{film}:{}", kind.key())} {series} initial_kind={kind}
                                        reload={*reload} fire={fire.clone()} {lang}/>
                                },
                                (FilmTab::Edit, Some(project)) => html! {
                                    <film_form::FilmForm key={film} project={project.clone()} {lang} fire={fire.clone()}
                                        back={shell::go(&page, Page::Film(film, FilmTab::Episodes))}/>
                                },
                                (FilmTab::Planner, Some(project)) => views::director(project, &fire, lang,
                                    shell::go(&page, Page::Film(film, FilmTab::Edit)),
                                    shell::go(&page, Page::Settings)),
                                _ => shell::loading(lang),
                            }}
                        </>},
                        Page::Episode { film, episode: id, tab } => {
                            // The Edit tab was folded into the Timeline Editor.
                            let tab = if tab == EpisodeTab::Edit { EpisodeTab::Clips } else { tab };
                            let entry = board.episodes.iter().find(|entry| entry.id == id && entry.series_id == film);
                            if let Some(entry) = entry {
                                html! {<>
                                    {shell::episode_header(&page, &board, entry, tab, lang, &fire)}
                                    if board_ready {
                                        <div key={id} class="episode-content">
                                            <section hidden={tab != EpisodeTab::Clips}>
                                                {views::scene_board(views::BoardView{board:&board,series,episode,aspect,status:status.as_ref(),fire:&fire,
                                                    lang})}
                                            </section>
                                            <studio::Studio episode={Some(id)} series={Some(film)} film_size={Some(resolution.render_size(aspect))}
                                                settings={current_settings()} status={(*status).clone()}
                                                visible={!settings_open && tab == EpisodeTab::Create} fire={fire.clone()} model_epoch={*model_epoch}
                                                models_changed={models_changed.clone()} {lang}
                                                settings_page={shell::go(&page, Page::Settings)}/>
                                        </div>
                                    } else {
                                        {shell::loading(lang)}
                                    }
                                </>}
                            } else {
                                shell::loading(lang)
                            }
                        },
                        Page::Studio | Page::Speech | Page::Models | Page::Settings => Html::default(),
                        Page::Queue=>html!{<dashboard::Dashboard board={(*board).clone()} status={(*status).clone()}
                            studio={shell::go(&page, Page::Studio)} settings={shell::go(&page, Page::Settings)}
                            open_episode={open_episode} fire={fire.clone()} {lang}/>},
                    }}
                    </div>
                    if settings_open {
                        if let Some(return_to) = settings_return {
                            <button type="button" class="workspace-return" onclick={shell::go(&page, return_to)}>
                                {if return_to.episode().is_some() {lang.t("← กลับไปที่ตอน", "← Back to episode")}
                                    else {lang.t("← กลับไปที่โปรเจ้ค", "← Back to project")}}
                            </button>
                        }
                        <views::SettingsPanel saving={saving_mode} settings={current_settings()} status={(*status).clone()}
                            diagnostic={(*diagnostic).clone()} {fire} model_epoch={*model_epoch} models_changed={models_changed.clone()} {lang}/>
                    }
                </div>
            </main>
            <godo::Godo {lang}/>
            if let Some(version) = (*new_version).clone() {
                <update_panel::UpdateBanner {lang} {version} close={let new_version = new_version.clone();
                    Callback::from(move |()| new_version.set(None))}/>
            }
            if *first_run && status.is_some() {
                <div class="first-run" role="dialog" aria-modal="true" aria-labelledby="first-run-title">
                    <section class="panel first-run-panel">
                        <agent_card::AgentCard {lang} guide={status.as_ref().and_then(|s| s.agent_guide.clone())}/>
                        <h2 id="first-run-title">{lang.t("ติดตั้ง INGODVDO · โหลดโมเดล", "Install INGODVDO · get the models")}</h2>
                        if settings.model_root.is_empty() {
                            <p class="queue-callout">{lang.t(
                                "เลือกและบันทึกโฟลเดอร์ Models ในตั้งค่าก่อน แล้วรายการโมเดลจะขึ้นที่นี่และในหน้าโมเดล",
                                "Choose and save a Models folder in Settings first; the model list then appears here and on the Models page.")}</p>
                            <button type="button" onclick={let page=page.clone(); move |_| page.set(Page::Settings)}>
                                {lang.t("ไปที่ตั้งค่า", "Open Settings")}</button>
                        } else {
                            <model_panel::ModelLibrary {lang} open=true checklist_only=true root={settings.model_root.clone()}
                                saved_root={settings.model_root.clone()} model_epoch={*model_epoch}
                                changed={models_changed.clone()}/>
                        }
                        <div class="toolbar">
                            <button type="button" onclick={let first_run=first_run.clone(); move |_| {
                                if let Some(store) = theme_storage() { let _ = store.set_item("models-checklist-done", "1"); }
                                first_run.set(false);
                            }}>{lang.t("เสร็จแล้ว / ไว้ทีหลัง (เปิดได้ที่หน้าโมเดล)", "Done / later (open it from the Models page)")}</button>
                        </div>
                    </section>
                </div>
            }
        </div>
    }
}

fn deleted_page(page: Page, item: Option<(Id, &str)>) -> Option<Page> {
    match item {
        Some((id, "film")) if page.film() == Some(id) => Some(Page::Library),
        Some((id, "episode")) if page.episode() == Some(id) => {
            page.film().map(|film| Page::Film(film, FilmTab::Episodes))
        }
        _ => None,
    }
}

fn theme_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn field(form: &FormData, name: &str) -> String {
    form.get(name).as_string().unwrap_or_default()
}

fn optional(form: &FormData, name: &str) -> Option<String> {
    let value = field(form, name);
    (!value.trim().is_empty()).then(|| value.trim().to_owned())
}

fn number<T: std::str::FromStr + Copy>(form: &FormData, name: &str, default: T) -> T {
    field(form, name).parse().unwrap_or(default)
}

fn form(fire: &Fire, f: impl Fn(&FormData) -> Action + 'static) -> Callback<SubmitEvent> {
    let fire = fire.clone();
    Callback::from(move |event: SubmitEvent| {
        event.prevent_default();
        if let Some(element) = event
            .target()
            .and_then(|element| element.dyn_into::<HtmlFormElement>().ok())
            && let Ok(data) = FormData::new_with_form(&element)
        {
            fire.emit(f(&data));
        }
    })
}

fn action(fire: &Fire, name: &'static str, args: Value) -> Callback<MouseEvent> {
    let fire = fire.clone();
    Callback::from(move |_| fire.emit(Action::new(name, args.clone())))
}
