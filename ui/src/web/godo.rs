// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! GODO's round button and the chat panel that slides in from the right.

use super::*;
use serde::Deserialize;
use web_sys::HtmlTextAreaElement;

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
struct Line {
    who: String,
    text: String,
    #[serde(default)]
    op: Option<String>,
    #[serde(default)]
    failed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
struct Chat {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    lines: Vec<Line>,
    #[serde(default)]
    held: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct ChatInfo {
    id: String,
    title: String,
    lines: usize,
}

#[derive(Deserialize)]
struct Turn {
    session: Chat,
}

const AUTOPILOT: &str = "godo-autopilot";

/// GODO's brain as the chat panel shows it: its own choice (None: the AI setting) and the AI setting.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
struct BrainState {
    choice: Option<BrainChoice>,
    app: BrainSettings,
}

/// The value of the brain list: "" follows the AI setting, "local" the PC, "gpt:<model>" the
/// ChatGPT account ("gpt:" its default model).
fn brain_value(choice: &Option<BrainChoice>) -> String {
    match choice {
        None => String::new(),
        Some(c) if c.provider == BrainProvider::Local => "local".into(),
        Some(c) => format!("gpt:{}", c.model),
    }
}

fn brain_choice(value: &str, effort: Effort, models: &[AccountModel]) -> Option<Option<BrainChoice>> {
    Some(match value {
        "" => None,
        "local" => Some(BrainChoice { provider: BrainProvider::Local, ..Default::default() }),
        _ => {
            let model = value.strip_prefix("gpt:")?.to_owned();
            let effort = models
                .iter()
                .find(|m| m.id == model)
                .map(|m| m.default_effort)
                .unwrap_or(effort);
            Some(BrainChoice { provider: BrainProvider::Subscription, model, effort })
        }
    })
}

#[derive(Properties, PartialEq)]
pub struct GodoProps {
    pub lang: Lang,
}

fn summary(step: &Value) -> (String, String) {
    let op = step["op"].as_str().unwrap_or("?").to_owned();
    let mut args = step.clone();
    if let Some(map) = args.as_object_mut() {
        map.remove("op");
    }
    let mut text = args.to_string();
    if text.chars().count() > 140 {
        text = text.chars().take(140).collect::<String>() + "…";
    }
    (op, text)
}

thread_local! {
    static ASK: std::cell::RefCell<Option<Callback<String>>> = const { std::cell::RefCell::new(None) };
}

/// Opens GODO and sends it `text`, from anywhere in the app (the clip's "Ask for a fix" box).
pub(crate) fn ask(text: String) {
    ASK.with(|ask| {
        if let Some(callback) = ask.borrow().as_ref() {
            callback.emit(text);
        }
    });
}

#[function_component(Godo)]
pub fn godo(props: &GodoProps) -> Html {
    let lang = props.lang;
    let open = use_state(|| false);
    let chat = use_state(|| None::<Chat>);
    let chats = use_state(|| None::<Vec<ChatInfo>>);
    let working = use_state(|| false);
    let error = use_state(String::new);
    let draft = use_state(String::new);
    let autopilot = use_state(|| {
        theme_storage()
            .and_then(|s| s.get_item(AUTOPILOT).ok().flatten())
            .is_some_and(|v| v == "1")
    });
    let lines_ref = use_node_ref();
    let incoming = use_state(|| None::<String>);
    {
        let (incoming, open) = (incoming.clone(), open.clone());
        use_effect_with((), move |_| {
            ASK.with(|ask| {
                *ask.borrow_mut() = Some(Callback::from(move |text: String| {
                    open.set(true);
                    incoming.set(Some(text));
                }));
            });
            || ASK.with(|ask| *ask.borrow_mut() = None)
        });
    }

    // GODO's brain: the PC or the ChatGPT account (any model the account has).
    let brain = use_state(|| None::<BrainState>);
    let gpt_models = use_state(Vec::<AccountModel>::new);
    let gpt_ready = use_state(|| None::<bool>);
    {
        let (brain, gpt_models, gpt_ready, error) = (brain.clone(), gpt_models.clone(), gpt_ready.clone(), error.clone());
        use_effect_with(*open, move |&is_open| {
            if is_open {
                spawn_local(async move {
                    let state = match invoke::<BrainState>("godo_brain", json!({})).await {
                        Ok(state) => state,
                        Err(e) => return error.set(e),
                    };
                    let binary = json!({"binary": state.app.codex_binary.trim()});
                    brain.set(Some(state));
                    let ready = invoke::<CodexAccount>("codex_account", binary.clone())
                        .await
                        .is_ok_and(|a| a.signed_in);
                    gpt_ready.set(Some(ready));
                    if ready && let Ok(list) = invoke::<Vec<AccountModel>>("codex_models", binary).await {
                        gpt_models.set(list);
                    }
                });
            }
        });
    }
    let set_brain = {
        let (brain, error) = (brain.clone(), error.clone());
        Callback::from(move |choice: Option<BrainChoice>| {
            let (brain, error) = (brain.clone(), error.clone());
            spawn_local(async move {
                match invoke::<()>("godo_set_brain", json!({"choice": choice})).await {
                    Ok(()) => {
                        if let Some(state) = (*brain).clone() {
                            brain.set(Some(BrainState { choice, ..state }));
                        }
                    }
                    Err(e) => error.set(e),
                }
            });
        })
    };
    let pick_brain = {
        let (brain, gpt_models, set_brain) = (brain.clone(), gpt_models.clone(), set_brain.clone());
        Callback::from(move |event: Event| {
            let value = event.target_unchecked_into::<HtmlSelectElement>().value();
            let effort = brain.as_ref().map(|b| b.app.effort).unwrap_or_default();
            if let Some(choice) = brain_choice(&value, effort, &gpt_models) {
                set_brain.emit(choice);
            }
        })
    };
    let pick_effort = {
        let (brain, set_brain) = (brain.clone(), set_brain.clone());
        Callback::from(move |event: Event| {
            let value = event.target_unchecked_into::<HtmlSelectElement>().value();
            let (Some(effort), Some(Some(choice))) = (Effort::parse(&value), brain.as_ref().map(|b| b.choice.clone())) else {
                return;
            };
            set_brain.emit(Some(BrainChoice { effort, ..choice }));
        })
    };

    {
        let chat = chat.clone();
        let error = error.clone();
        use_effect_with(*open, move |&is_open| {
            if is_open && chat.is_none() {
                spawn_local(async move {
                    match invoke::<Chat>("godo_open", json!({"id": null})).await {
                        Ok(found) => chat.set(Some(found)),
                        Err(e) => error.set(e),
                    }
                });
            }
        });
    }
    {
        let chat = chat.clone();
        use_app_event(
            "godo-progress",
            Callback::from(move |payload: Value| {
                if let Ok(update) = serde_json::from_value::<Chat>(payload)
                    && chat.as_ref().is_some_and(|c| c.id == update.id)
                {
                    chat.set(Some(update));
                }
            }),
        );
    }
    {
        let lines_ref = lines_ref.clone();
        let count = chat.as_ref().map_or(0, |c| c.lines.len());
        use_effect_with((count, *working), move |_| {
            if let Some(list) = lines_ref.cast::<web_sys::Element>() {
                list.set_scroll_top(list.scroll_height());
            }
        });
    }

    let run = {
        let chat = chat.clone();
        let working = working.clone();
        let error = error.clone();
        Callback::from(move |(command, args): (&'static str, Value)| {
            let chat = chat.clone();
            let working = working.clone();
            let error = error.clone();
            working.set(true);
            error.set(String::new());
            spawn_local(async move {
                match invoke::<Turn>(command, args).await {
                    Ok(turn) => chat.set(Some(turn.session)),
                    Err(e) => error.set(e),
                }
                working.set(false);
            });
        })
    };
    {
        // A message from elsewhere in the app goes out once the chat is open and GODO is free.
        let (incoming, run, autopilot) = (incoming.clone(), run.clone(), *autopilot);
        let id = chat.as_ref().map(|c| c.id.clone());
        use_effect_with(((*incoming).clone(), id, *working), move |(text, id, working)| {
            if let (Some(text), Some(id), false) = (text, id, *working) {
                incoming.set(None);
                run.emit(("godo_say", json!({"id": id, "message": text, "autopilot": autopilot})));
            }
        });
    }
    let send = {
        let draft = draft.clone();
        let chat = chat.clone();
        let working = working.clone();
        let autopilot = autopilot.clone();
        let run = run.clone();
        Callback::from(move |()| {
            let text = draft.trim().to_owned();
            let Some(id) = chat.as_ref().map(|c| c.id.clone()) else { return };
            if text.is_empty() || *working {
                return;
            }
            draft.set(String::new());
            run.emit(("godo_say", json!({"id": id, "message": text, "autopilot": *autopilot})));
        })
    };
    let answer = |approve: bool| {
        let chat = chat.clone();
        let autopilot = autopilot.clone();
        let run = run.clone();
        Callback::from(move |_: MouseEvent| {
            if let Some(id) = chat.as_ref().map(|c| c.id.clone()) {
                run.emit(("godo_answer", json!({"id": id, "approve": approve, "autopilot": *autopilot})));
            }
        })
    };
    let stop = Callback::from(|_: MouseEvent| {
        spawn_local(async {
            let _ = invoke::<Value>("godo_stop", json!({})).await;
        })
    });
    let fresh = {
        let chat = chat.clone();
        let chats = chats.clone();
        let error = error.clone();
        Callback::from(move |_: MouseEvent| {
            let chat = chat.clone();
            let error = error.clone();
            chats.set(None);
            spawn_local(async move {
                match invoke::<Chat>("godo_new", json!({})).await {
                    Ok(found) => chat.set(Some(found)),
                    Err(e) => error.set(e),
                }
            });
        })
    };
    let history = {
        let chats = chats.clone();
        let error = error.clone();
        Callback::from(move |_: MouseEvent| {
            if chats.is_some() {
                chats.set(None);
                return;
            }
            let chats = chats.clone();
            let error = error.clone();
            spawn_local(async move {
                match invoke::<Vec<ChatInfo>>("godo_chats", json!({})).await {
                    Ok(list) => chats.set(Some(list)),
                    Err(e) => error.set(e),
                }
            });
        })
    };
    let pick_chat = |id: String| {
        let chat = chat.clone();
        let chats = chats.clone();
        let error = error.clone();
        Callback::from(move |_: MouseEvent| {
            let chat = chat.clone();
            let error = error.clone();
            let id = id.clone();
            chats.set(None);
            spawn_local(async move {
                match invoke::<Chat>("godo_open", json!({"id": id})).await {
                    Ok(found) => chat.set(Some(found)),
                    Err(e) => error.set(e),
                }
            });
        })
    };
    let delete_chat = |id: String| {
        let chat = chat.clone();
        let chats = chats.clone();
        let error = error.clone();
        Callback::from(move |event: MouseEvent| {
            event.stop_propagation();
            let chat = chat.clone();
            let chats = chats.clone();
            let error = error.clone();
            let id = id.clone();
            spawn_local(async move {
                if !crate::web::ask(lang.t("ลบแชตนี้?", "Delete this chat?")).await {
                    return;
                }
                if let Err(e) = invoke::<Value>("godo_delete", json!({"id": id})).await {
                    error.set(e);
                    return;
                }
                if chat.as_ref().is_some_and(|c| c.id == id) {
                    chat.set(None);
                    if let Ok(found) = invoke::<Chat>("godo_open", json!({"id": null})).await {
                        chat.set(Some(found));
                    }
                }
                if let Ok(list) = invoke::<Vec<ChatInfo>>("godo_chats", json!({})).await {
                    chats.set(Some(list));
                }
            });
        })
    };
    let toggle_open = {
        let open = open.clone();
        Callback::from(move |_: MouseEvent| open.set(!*open))
    };
    let toggle_autopilot = {
        let autopilot = autopilot.clone();
        Callback::from(move |event: Event| {
            let on = event.target_unchecked_into::<web_sys::HtmlInputElement>().checked();
            if let Some(store) = theme_storage() {
                let _ = store.set_item(AUTOPILOT, if on { "1" } else { "0" });
            }
            autopilot.set(on);
        })
    };
    let on_input = {
        let draft = draft.clone();
        Callback::from(move |event: InputEvent| {
            draft.set(event.target_unchecked_into::<HtmlTextAreaElement>().value());
        })
    };
    let on_key = {
        let send = send.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Enter" && !event.shift_key() && !event.is_composing() {
                event.prevent_default();
                send.emit(());
            }
        })
    };
    let on_submit = {
        let send = send.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            send.emit(());
        })
    };
    let example = |text: &'static str| {
        let draft = draft.clone();
        Callback::from(move |_: MouseEvent| draft.set(text.to_owned()))
    };

    // The person's standing instructions for GODO: read when the box opens, saved on their own.
    let setup = use_state(|| None::<String>);
    let setup_note = use_state(String::new);
    let toggle_setup = {
        let (setup, setup_note) = (setup.clone(), setup_note.clone());
        Callback::from(move |_: MouseEvent| {
            if setup.is_some() {
                setup.set(None);
                return;
            }
            let (setup, setup_note) = (setup.clone(), setup_note.clone());
            setup_note.set(String::new());
            spawn_local(async move {
                match invoke::<String>("godo_instructions", json!({})).await {
                    Ok(text) => setup.set(Some(text)),
                    Err(error) => setup_note.set(error),
                }
            });
        })
    };
    let setup_input = {
        let setup = setup.clone();
        Callback::from(move |event: InputEvent| {
            setup.set(Some(event.target_unchecked_into::<HtmlTextAreaElement>().value()));
        })
    };
    let save_setup = {
        let (setup, setup_note) = (setup.clone(), setup_note.clone());
        Callback::from(move |_: MouseEvent| {
            let text = (*setup).clone().unwrap_or_default();
            let (setup, setup_note) = (setup.clone(), setup_note.clone());
            spawn_local(async move {
                match invoke::<()>("godo_save_instructions", json!({"text": text})).await {
                    Ok(()) => {
                        setup_note.set(String::new());
                        setup.set(None);
                    }
                    Err(error) => setup_note.set(error),
                }
            });
        })
    };

    let lines = chat.as_ref().map(|c| c.lines.clone()).unwrap_or_default();
    let held = chat.as_ref().map(|c| c.held.clone()).unwrap_or_default();
    let title = chat
        .as_ref()
        .map(|c| c.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| lang.t("แชตใหม่", "New chat").to_owned());
    let examples = [
        lang.t(
            "สร้างโปรเจ้คหนังสั้นแนวตั้งเรื่องแมวส้มหลงทางในตลาดน้ำ 1 ตอน 2 ซีน แล้วเรนเดอร์ให้ดู",
            "Make a vertical short about an orange cat lost at a floating market: 1 episode, 2 scenes, then render it",
        ),
        lang.t("ตอนนี้มีงานอะไรค้างในคิวบ้าง", "What is in the render queue right now?"),
        lang.t("ช่วยเขียนพรอมต์ H3 ฉากฝนตกกลางคืนในกรุงเทพ 5 วินาที", "Write an H3 prompt for a 5-second rainy Bangkok night"),
    ];

    html! {<>
        if !*open {
            <button type="button" class="godo-fab" onclick={toggle_open.clone()}
                title={lang.t("คุยกับ GODO", "Talk to GODO")} aria-label="GODO">
                <img src="godo.png" alt=""/>
            </button>
        }
        <aside class={classes!("godo-panel", open.then_some("open"))} aria-hidden={(!*open).to_string()} aria-label="GODO">
            <header class="godo-head">
                <img class="godo-avatar" src="godo.png" alt=""/>
                <div class="godo-who">
                    <span class="godo-name"><span class="pet">{"โกโด"}</span><span class="tag">{"GODO"}</span></span>
                    <small title={title.clone()}>{title}</small>
                </div>
                <button type="button" class={classes!("godo-icon", setup.is_some().then_some("is-on"))} onclick={toggle_setup}
                    title={lang.t("คำสั่งประจำของ GODO", "GODO's standing instructions")}>{"⚙"}</button>
                <button type="button" class="godo-icon" onclick={history} title={lang.t("แชตก่อนหน้า", "Earlier chats")}>{"☰"}</button>
                <button type="button" class="godo-icon" onclick={fresh} title={lang.t("แชตใหม่", "New chat")}>{"＋"}</button>
                <button type="button" class="godo-icon" onclick={toggle_open} title={lang.t("ปิด", "Close")}>{"✕"}</button>
            </header>
            if let Some(state) = brain.as_ref() {
                {brain_bar(lang, state, &gpt_models, *gpt_ready, pick_brain, pick_effort)}
            }
            if let Some(text) = setup.as_ref() {
                <div class="godo-setup">
                    <label for="godo-setup-text">{lang.t("คำสั่งประจำ: GODO ทำตามทุกแชต", "Standing instructions: GODO follows them in every chat")}</label>
                    <textarea id="godo-setup-text" rows="5" maxlength="4000" value={text.clone()} oninput={setup_input}
                        placeholder={lang.t("เช่น ทำคลิปแนวตั้ง 9:16 เสมอ · ตัวละครพูดภาษาไทยสำเนียงกรุงเทพ · ถามก่อนเรนเดอร์เกิน 10 คลิป",
                            "e.g. Always make 9:16 clips · characters speak Bangkok Thai · ask before rendering more than 10 clips")}/>
                    <small class="muted">{lang.t("GODO ตอบเป็นภาษาเดียวกับที่คุณพิมพ์ถามเสมอ", "GODO always answers in the language you write in")}</small>
                    if !setup_note.is_empty() {
                        <small class="error-text">{&*setup_note}</small>
                    }
                    <div class="godo-setup-actions">
                        <button type="button" class="small" onclick={let setup = setup.clone(); move |_| setup.set(None)}>{lang.t("ยกเลิก", "Cancel")}</button>
                        <button type="button" class="small primary" onclick={save_setup}>{lang.t("บันทึก", "Save")}</button>
                    </div>
                </div>
            }
            if let Some(list) = chats.as_ref() {
                <div class="godo-history">
                    if list.is_empty() {
                        <p class="muted">{lang.t("ยังไม่มีแชต", "No chats yet")}</p>
                    }
                    {for list.iter().map(|item| html! {
                        <div class="godo-chat-row" role="button" tabindex="0" onclick={pick_chat(item.id.clone())}>
                            <span>{if item.title.is_empty() { lang.t("แชตใหม่", "New chat").to_owned() } else { item.title.clone() }}</span>
                            <small>{format!("{} {}", item.lines, lang.t("บรรทัด", "lines"))}</small>
                            <button type="button" class="godo-icon" onclick={delete_chat(item.id.clone())}
                                title={lang.t("ลบแชต", "Delete chat")}>{"🗑"}</button>
                        </div>
                    })}
                </div>
            }
            <div class="godo-lines" ref={lines_ref}>
                if lines.is_empty() {
                    <div class="godo-welcome">
                        <img src="godo.png" alt=""/>
                        <span class="godo-name big"><span class="pet">{"โกโด"}</span><span class="tag">{"GODO"}</span></span>
                        <p>{lang.t(
                            "สวัสดีครับ ผมโกโด สั่งงานเป็นภาษาคนได้เลย ผมจะสร้างโปรเจ้ค วางซีน เขียนพรอมต์ เรนเดอร์ ตรวจ และส่งออกให้ งานที่ใช้ GPU หรือหยุดงาน ผมจะถามก่อนเสมอ",
                            "Hi, I'm GODO. Tell me what you want in plain words. I can create projects, plan scenes, write prompts, render, check and export. I always ask before GPU work or stopping a job.")}</p>
                        {for examples.into_iter().map(|text| html! {
                            <button type="button" class="godo-example" onclick={example(text)}>{text}</button>
                        })}
                    </div>
                }
                {for lines.iter().map(|line| match line.who.as_str() {
                    "person" => html! {<div class="godo-msg me">{&line.text}</div>},
                    "godo" => html! {<div class="godo-msg bot">{&line.text}</div>},
                    _ => html! {
                        <details class={classes!("godo-step", line.failed.then_some("failed"))}>
                            <summary>
                                <span class="godo-mark" aria-label={if line.failed { "failed" } else { "done" }}></span>
                                <code>{line.op.clone().unwrap_or_default()}</code>
                            </summary>
                            <pre>{&line.text}</pre>
                        </details>
                    },
                })}
                if *working {
                    <div class="godo-working">
                        <span class="godo-dots" aria-hidden="true"><i/><i/><i/></span>
                        <span>{lang.t("โกโดกำลังทำงาน…", "GODO is working…")}</span>
                        <button type="button" class="godo-stop" onclick={stop}>{lang.t("หยุด", "Stop")}</button>
                    </div>
                }
            </div>
            if !held.is_empty() && !*working {
                <div class="godo-approval">
                    <p><strong>{lang.t("โกโดขออนุญาตก่อนทำขั้นตอนนี้", "GODO asks before these steps")}</strong></p>
                    <ul>
                        {for held.iter().map(|step| {
                            let (op, args) = summary(step);
                            html! {<li><code>{op}</code><span>{args}</span></li>}
                        })}
                    </ul>
                    <div class="godo-row">
                        <button type="button" class="primary" onclick={answer(true)}>{lang.t("อนุญาต", "Allow")}</button>
                        <button type="button" onclick={answer(false)}>{lang.t("ไม่อนุญาต", "Decline")}</button>
                    </div>
                </div>
            }
            if !error.is_empty() {
                <p class="godo-error" role="alert">{&*error}</p>
            }
            <form class="godo-input" onsubmit={on_submit}>
                <textarea rows="3" value={(*draft).clone()} oninput={on_input} onkeydown={on_key}
                    placeholder={lang.t("พิมพ์สั่งโกโด… (Enter ส่ง, Shift+Enter ขึ้นบรรทัด)", "Tell GODO… (Enter to send, Shift+Enter for a new line)")}/>
                <div class="godo-row">
                    <label class="godo-auto" title={lang.t("เปิดแล้วโกโดจะเรนเดอร์และส่งออกโดยไม่ถามก่อน", "When on, GODO renders and exports without asking first")}>
                        <input type="checkbox" checked={*autopilot} onchange={toggle_autopilot}/>
                        <span>{lang.t("ทำต่อเองไม่ต้องถาม", "Autopilot")}</span>
                    </label>
                    <button type="submit" class="primary" disabled={*working || draft.trim().is_empty() || chat.is_none()}>
                        {lang.t("ส่ง", "Send")}
                    </button>
                </div>
            </form>
        </aside>
    </>}
}

/// The brain list under GODO's header: the AI setting, the PC, or a model of the ChatGPT account.
fn brain_bar(
    lang: Lang,
    state: &BrainState,
    models: &[AccountModel],
    ready: Option<bool>,
    pick: Callback<Event>,
    pick_effort: Callback<Event>,
) -> Html {
    let value = brain_value(&state.choice);
    let follow = if state.app.provider == BrainProvider::Subscription {
        format!("GPT · {}", state.app.model_title())
    } else {
        lang.t("ในเครื่อง", "this PC").to_owned()
    };
    let gpt = state.choice.as_ref().filter(|c| c.provider == BrainProvider::Subscription);
    let listed = gpt.is_none_or(|c| c.model.is_empty() || models.iter().any(|m| m.id == c.model));
    let efforts = gpt
        .map(|c| efforts_for(models, &c.model))
        .unwrap_or_default();
    html! {<>
        <div class="godo-brain">
            <label for="godo-brain">{lang.t("สมอง", "Brain")}</label>
            <select id="godo-brain" key={format!("{value}-{}", models.len())} onchange={pick}
                title={lang.t("GODO คิดด้วยสมองไหน: ในเครื่อง หรือบัญชี ChatGPT (เลือกโมเดลตามที่บัญชีมี)", "What GODO thinks with: this PC or your ChatGPT account (any model the account has)")}>
                <option value="" selected={value.is_empty()}>{format!("{} ({follow})", lang.t("ตามการตั้งค่า", "As in Settings"))}</option>
                <option value="local" selected={value == "local"}>{lang.t("ในเครื่อง · Qwen4 / localhost", "This PC · Qwen4 / localhost")}</option>
                <option value="gpt:" selected={value == "gpt:"}>{lang.t("GPT · ค่าเริ่มต้นของบัญชี", "GPT · account default")}</option>
                {for models.iter().map(|m| {
                    let v = format!("gpt:{}", m.id);
                    html! {<option value={v.clone()} selected={v == value}>{format!("GPT · {}", m.title)}</option>}
                })}
                if !listed {
                    <option value={value.clone()} selected=true>{format!("GPT · {}", gpt.map(|c| c.model.as_str()).unwrap_or_default())}</option>
                }
            </select>
            if let Some(choice) = gpt {
                <select key={format!("effort-{}-{}", choice.model, models.len())} onchange={pick_effort}
                    aria-label={lang.t("ระดับการคิด", "Reasoning effort")}>
                    {for efforts.iter().map(|e| html! {
                        <option value={e.as_str()} selected={*e == choice.effort}>{e.as_str()}</option>
                    })}
                </select>
            }
        </div>
        if gpt.is_some() && ready == Some(false) {
            <small class="godo-brain-note error-text">{lang.t(
                "ยังไม่ได้เชื่อมต่อบัญชี ChatGPT: ไปที่ ตั้งค่า → สมอง แล้วกด เชื่อมต่อบัญชี ChatGPT",
                "No ChatGPT account connected: open Settings → AI brain and press Connect ChatGPT account")}</small>
        }
    </>}
}
