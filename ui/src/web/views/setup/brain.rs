// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use ingod_contracts::{AccountModel, BrainSettings, COMMON_EFFORTS, Effort, efforts_for};

/// Picks a model of the account ("" is the account's default). The effort becomes the model's
/// own default, so a model never keeps an effort it does not take.
pub(crate) fn select_model(
    draft: &BrainSettings,
    models: &[AccountModel],
    name: &str,
) -> Option<BrainSettings> {
    let effort = if name.is_empty() {
        Some(draft.effort).filter(|e| COMMON_EFFORTS.contains(e)).unwrap_or(Effort::Medium)
    } else if let Some(model) = models.iter().find(|m| m.id == name) {
        model.default_effort
    } else if name == draft.model {
        draft.effort
    } else {
        return None;
    };
    Some(BrainSettings {
        model: name.to_owned(),
        effort,
        ..draft.clone()
    })
}

pub(crate) fn select_effort(
    draft: &BrainSettings,
    models: &[AccountModel],
    name: &str,
) -> Option<BrainSettings> {
    let effort = Effort::parse(name).filter(|e| efforts_for(models, &draft.model).contains(e))?;
    Some(BrainSettings {
        effort,
        ..draft.clone()
    })
}

#[cfg(target_arch = "wasm32")]
pub(super) use panel::BrainPanel;

#[cfg(target_arch = "wasm32")]
mod panel {
    use super::super::*;
    use super::{select_effort, select_model};
    use std::cell::RefCell;
    use web_sys::HtmlInputElement;

    #[derive(Properties, PartialEq)]
    pub(crate) struct Props {
        pub lang: Lang,
        pub draft: UseStateHandle<BrainSettings>,
        pub saving: bool,
    }

    #[derive(Clone, Copy)]
    enum Task {
        Plan,
        Check,
        Logout,
        Install,
        Scan,
    }

    enum Feedback {
        Message(String),
        Installed(String),
    }

    #[derive(Clone)]
    struct Panel {
        lang: Lang,
        draft: UseStateHandle<BrainSettings>,
        folder: UseStateHandle<String>,
        busy: UseStateHandle<bool>,
        message: UseStateHandle<Result<String, String>>,
        progress: UseStateHandle<Option<(u64, u64)>>,
        pending: Rc<RefCell<bool>>,
        /// Bumped when Scan fills the codex.exe field, so the field shows the new path.
        scans: UseStateHandle<u32>,
        account: UseStateHandle<Option<CodexAccount>>,
        models: UseStateHandle<Vec<AccountModel>>,
        /// The link and one-time code while a device sign-in waits.
        device: UseStateHandle<Option<DeviceCode>>,
        connecting: UseStateHandle<bool>,
    }

    impl Panel {
        fn change(&self, value: BrainSettings) {
            self.message.set(Ok(String::new()));
            self.draft.set(value);
        }

        fn binary(&self) -> Value {
            json!({"binary": self.draft.codex_binary.trim()})
        }

        /// Reads the connection again, and the account's models when it is signed in.
        fn refresh(&self) {
            let panel = self.clone();
            spawn_local(async move { panel.reload().await });
        }

        async fn reload(&self) {
            match invoke::<CodexAccount>("codex_account", self.binary()).await {
                Ok(account) => {
                    let signed_in = account.signed_in;
                    self.account.set(Some(account));
                    if signed_in {
                        if let Ok(list) = invoke::<Vec<AccountModel>>("codex_models", self.binary()).await {
                            self.models.set(list);
                        }
                    }
                }
                Err(error) => self.message.set(Err(error)),
            }
        }

        fn submit(&self, task: Task) -> Callback<MouseEvent> {
            let panel = self.clone();
            Callback::from(move |_| {
                if panel.pending.replace(true) {
                    return;
                }
                let panel = panel.clone();
                panel.message.set(Ok(String::new()));
                panel.progress.set(None);
                panel.busy.set(true);
                spawn_local(async move {
                    let outcome = panel.request(task).await.map(|feedback| match feedback {
                        Feedback::Installed(path) => {
                            panel.draft.set(BrainSettings {
                                basalt_model: path,
                                ..(*panel.draft).clone()
                            });
                            panel
                                .lang
                                .t(
                                    "ตรวจไฟล์แล้ว กดบันทึกการตั้งค่าเพื่อใช้โมเดลนี้",
                                    "Verified. Save settings to use this model.",
                                )
                                .into()
                        }
                        Feedback::Message(text) => text,
                    });
                    panel.message.set(outcome);
                    panel.pending.replace(false);
                    panel.busy.set(false);
                    if matches!(task, Task::Check | Task::Logout | Task::Scan) {
                        panel.reload().await;
                    }
                });
            })
        }

        /// Connect with a one-time code, like Hermes: the app shows OpenAI's link and the code,
        /// opens the page, and waits until the code is entered there.
        fn connect(&self) -> Callback<MouseEvent> {
            let panel = self.clone();
            Callback::from(move |_| {
                if *panel.connecting || panel.pending.replace(true) {
                    return;
                }
                let panel = panel.clone();
                panel.message.set(Ok(String::new()));
                panel.device.set(None);
                panel.connecting.set(true);
                spawn_local(async move {
                    let outcome = invoke::<CodexAccount>("codex_connect", panel.binary()).await;
                    panel.device.set(None);
                    panel.connecting.set(false);
                    panel.pending.replace(false);
                    match outcome {
                        Ok(account) => {
                            panel.account.set(Some(account));
                            panel.message.set(Ok(panel
                                .lang
                                .t(
                                    "เชื่อมต่อบัญชี ChatGPT แล้ว เลือกโมเดลด้านบน แล้วกดบันทึกการตั้งค่า",
                                    "ChatGPT account connected. Pick a model above, then save settings.",
                                )
                                .into()));
                        }
                        Err(error) => panel.message.set(Err(error)),
                    }
                    panel.reload().await;
                });
            })
        }

        async fn request(&self, task: Task) -> Result<Feedback, String> {
            let lang = self.lang;
            let command = self.binary();
            let text = match task {
                Task::Check => {
                    if invoke::<bool>("subscription_status", command).await? {
                        lang.t("เชื่อมต่อบัญชี ChatGPT แล้ว", "ChatGPT account connected.")
                            .into()
                    } else {
                        lang.t("ยังไม่ได้เชื่อมต่อบัญชี ChatGPT", "No ChatGPT account connected yet.")
                            .into()
                    }
                }
                Task::Scan => {
                    let found = invoke::<Vec<String>>("codex_scan", json!({})).await?;
                    let Some(first) = found.first() else {
                        let account = invoke::<CodexAccount>("codex_account", json!({"binary": ""})).await?;
                        let mut text = lang
                            .t(
                                "ไม่พบ codex.exe ในเครื่อง ติดตั้ง Codex CLI ของ OpenAI ก่อน (npm i -g @openai/codex) แล้วกดค้นหาอีกครั้ง หรือเลือกไฟล์ codex.exe เองในช่องด้านบน\nที่ค้นหาแล้ว:",
                                "No codex.exe on this PC. Install OpenAI's Codex CLI (npm i -g @openai/codex) and scan again, or choose codex.exe in the field above.\nSearched:",
                            )
                            .to_string();
                        for place in &account.searched {
                            text.push_str("\n· ");
                            text.push_str(place);
                        }
                        return Ok(Feedback::Message(text));
                    };
                    self.draft.set(BrainSettings {
                        codex_binary: first.clone(),
                        ..(*self.draft).clone()
                    });
                    self.scans.set(*self.scans + 1);
                    let mut text = lang
                        .t(
                            "พบ codex.exe แล้ว ใส่ให้ในช่องแล้ว กดบันทึกการตั้งค่าเพื่อใช้",
                            "Found codex.exe and filled it in. Save settings to use it.",
                        )
                        .to_string();
                    for path in &found {
                        text.push_str("\n· ");
                        text.push_str(path);
                    }
                    text
                }
                Task::Logout => {
                    invoke::<()>("subscription_logout", command).await?;
                    self.models.set(Vec::new());
                    lang.t("ออกจากระบบ ChatGPT แล้ว", "Signed out of ChatGPT.").into()
                }
                Task::Install => {
                    let folder = (!self.folder.is_empty()).then_some(self.folder.as_str());
                    return invoke::<String>("install_qwen4", json!({"folder":folder}))
                        .await
                        .map(Feedback::Installed);
                }
                Task::Plan => {
                    let plan = invoke::<Value>("brain_plan", json!({"brain":&*self.draft})).await?;
                    serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?
                }
            };
            Ok(Feedback::Message(text))
        }

        fn choose(
            &self,
            update: fn(&BrainSettings, &[AccountModel], &str) -> Option<BrainSettings>,
        ) -> Callback<Event> {
            let panel = self.clone();
            Callback::from(move |event: Event| {
                let value = event.target_unchecked_into::<HtmlSelectElement>().value();
                if let Some(next) = update(&panel.draft, &panel.models, &value) {
                    panel.change(next)
                }
            })
        }

        fn subscription(&self) -> Html {
            let lang = self.lang;
            let draft = &*self.draft;
            let models = &*self.models;
            let listed = draft.model.is_empty() || models.iter().any(|m| m.id == draft.model);
            let signed_in = self.account.as_ref().is_some_and(|a| a.signed_in);
            html! {
                <div class="fields">
                    <p class="muted">{lang.t(
                        "ใช้สิทธิ์ ChatGPT ของคุณผ่าน Codex เมื่อกดให้ AI ทำงาน แอปจะส่งข้อความและโน้ตที่เกี่ยวข้องไปยัง OpenAI โดยไม่แนบภาพ เสียง หรือวิดีโอ",
                        "Use your ChatGPT subscription through Codex. When you request AI assistance, OpenAI receives the relevant text and notes. No images, audio or video are attached."
                    )}</p>
                    <label class="field">{lang.t("โมเดล GPT (ตามที่บัญชีนี้มี)","GPT model (from this account)")}
                        <select key={format!("{}-{}", models.len(), draft.model)} name="brain_model" onchange={self.choose(select_model)}>
                            <option value="" selected={draft.model.is_empty()}>{lang.t("ค่าเริ่มต้นของบัญชี (Codex เลือกให้)","Account default (Codex picks)")}</option>
                            {for models.iter().map(|m|html!{
                                <option value={m.id.clone()} selected={m.id==draft.model} title={m.description.clone()}>{format!("{} · {}", m.title, m.id)}</option>
                            })}
                            if !listed {
                                <option value={draft.model.clone()} selected=true>{format!("{} {}", draft.model, lang.t("(ไม่มีในรายการของบัญชีนี้)","(not in this account's list)"))}</option>
                            }
                        </select>
                    </label>
                    if !signed_in {
                        <small class="muted">{lang.t("เชื่อมต่อบัญชี ChatGPT ด้านล่างก่อน แอปจะแสดงรายชื่อโมเดลที่บัญชีของคุณใช้ได้","Connect a ChatGPT account below to list the models your account can use.")}</small>
                    }
                    <label class="field">{lang.t("ระดับการคิด","Reasoning effort")}
                        <select key={format!("effort-{}-{}", draft.model, models.len())} name="brain_effort" onchange={self.choose(select_effort)}>
                        {for efforts_for(models, &draft.model).into_iter().map(|effort|html!{
                            <option value={effort.as_str()} selected={effort==draft.effort}>{effort.as_str()}</option>
                        })}
                        </select>
                    </label>
                    {self.codex()}
                </div>
            }
        }

        fn status_line(&self) -> Html {
            let lang = self.lang;
            match &*self.account {
                None => html! {<small class="muted">{lang.t("กำลังตรวจการเชื่อมต่อ…","Checking the connection…")}</small>},
                Some(account) => {
                    let who = [account.email.as_str(), account.plan.as_str()]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    html! {
                        <p style="margin:0">
                            <strong style={if account.signed_in {"color:var(--ok,#16a34a)"} else {""}}>
                                {if account.signed_in {
                                    lang.t("● เชื่อมต่อบัญชี ChatGPT แล้ว","● ChatGPT account connected")
                                } else {
                                    lang.t("○ ยังไม่ได้เชื่อมต่อบัญชี ChatGPT","○ No ChatGPT account connected")
                                }}
                            </strong>
                            if account.signed_in && !who.is_empty() {
                                {format!(" · {who}")}
                            }
                            <br/>
                            <small class="muted" style="overflow-wrap:anywhere">{
                                if account.binary.is_empty() {
                                    lang.t(
                                        "GODO และ GPT Sub ไม่ต้องใช้ Codex CLI · GPT Image ต้องมี Codex CLI (npm i -g @openai/codex)",
                                        "GODO and GPT Sub need no Codex CLI · GPT Image needs the Codex CLI (npm i -g @openai/codex)",
                                    ).to_owned()
                                } else {
                                    format!("GPT Image · Codex {} · {}", account.version, account.binary)
                                }
                            }</small>
                        </p>
                    }
                }
            }
        }

        fn device_box(&self) -> Html {
            let lang = self.lang;
            let Some(device) = (*self.device).clone() else {
                return html! {<small role="status">{lang.t("กำลังขอรหัสจาก OpenAI…","Asking OpenAI for a code…")}</small>};
            };
            let copy = {
                let code = device.code.clone();
                Callback::from(move |_: MouseEvent| {
                    if let Some(window) = web_sys::window() {
                        let _ = window.navigator().clipboard().write_text(&code);
                    }
                })
            };
            let reopen = {
                let url = device.url.clone();
                Callback::from(move |_: MouseEvent| {
                    let url = url.clone();
                    spawn_local(async move {
                        let _ = invoke::<()>("codex_open_sign_in", json!({"url": url})).await;
                    });
                })
            };
            html! {
                <div class="panel" role="status" style="display:flex;flex-direction:column;gap:8px;padding:12px">
                    <span>{lang.t("1. เปิดหน้านี้ในเบราว์เซอร์ (แอปเปิดให้แล้ว) และเข้าสู่ระบบ ChatGPT","1. Open this page in your browser (the app opened it) and sign in to ChatGPT")}</span>
                    <code style="overflow-wrap:anywhere">{&device.url}</code>
                    <span>{lang.t("2. ใส่รหัสใช้ครั้งเดียวนี้ (หมดอายุใน 15 นาที)","2. Enter this one-time code (expires in 15 minutes)")}</span>
                    <strong style="font-size:1.6em;letter-spacing:.12em;font-family:monospace">{&device.code}</strong>
                    <div class="toolbar">
                        <button type="button" onclick={copy}>{lang.t("คัดลอกรหัส","Copy code")}</button>
                        <button type="button" onclick={reopen}>{lang.t("เปิดหน้าอีกครั้ง","Open the page again")}</button>
                    </div>
                    <small class="muted">{lang.t("ใส่รหัสเฉพาะเมื่อคุณกดเชื่อมต่อจากแอปนี้เอง ถ้ามีใครส่งรหัสมาให้ ให้ยกเลิก","Enter the code only if you started this from the app. If someone else sent you a code, cancel.")}</small>
                </div>
            }
        }

        /// The Codex CLI used by GPT Sub and by GPT Image, shown whichever brain is chosen.
        fn codex(&self) -> Html {
            let lang = self.lang;
            let draft = &*self.draft;
            let binary = {
                let panel = self.clone();
                Callback::from(move |codex_binary: String| {
                    panel.change(BrainSettings {
                        codex_binary,
                        ..(*panel.draft).clone()
                    })
                })
            };
            let connecting = *self.connecting;
            let signed_in = self.account.as_ref().is_some_and(|a| a.signed_in);
            let cancel = Callback::from(|_: MouseEvent| {
                spawn_local(async {
                    let _ = invoke::<()>("codex_connect_cancel", json!({})).await;
                })
            });
            html! {
                <div class="fields codex-block">
                    <strong>{lang.t("บัญชี ChatGPT · ใช้กับ GODO, GPT Sub และ GPT Image","ChatGPT account · for GODO, GPT Sub and GPT Image")}</strong>
                    {self.status_line()}
                    if connecting {
                        {self.device_box()}
                        <div class="toolbar">
                            <button type="button" onclick={cancel}>{lang.t("ยกเลิกการเชื่อมต่อ","Cancel")}</button>
                        </div>
                    } else {
                        <div class="toolbar">
                            if signed_in {
                                <button type="button" onclick={self.submit(Task::Logout)}>{lang.t("ออกจากระบบ ChatGPT","Sign out of ChatGPT")}</button>
                            } else {
                                <button type="button" class="primary" onclick={self.connect()}
                                    title={lang.t("ได้ลิงก์และรหัสใช้ครั้งเดียว เข้าสู่ระบบ ChatGPT แล้วใส่รหัส เหมือน Hermes", "Gives a link and a one-time code: sign in to ChatGPT and enter the code, as in Hermes")}>
                                    {lang.t("เชื่อมต่อบัญชี ChatGPT","Connect ChatGPT account")}</button>
                            }
                            <button type="button" onclick={self.submit(Task::Check)}>{lang.t("ตรวจสถานะ","Check")}</button>
                        </div>
                    }
                    <small class="muted">{lang.t(
                        "เชื่อมต่อแบบเดียวกับ Hermes (OAuth ของ OpenAI): กดเชื่อมต่อ → เข้าสู่ระบบ ChatGPT ในเบราว์เซอร์ → ใส่รหัส แอปไม่เห็นรหัสผ่าน และการเข้า/ออกจากระบบในแอปนี้ไม่กระทบ Codex หรือ Hermes ที่คุณใช้ที่อื่น",
                        "Connects the way Hermes does (OpenAI OAuth): Connect → sign in to ChatGPT in the browser → enter the code. The app never sees your password, and signing in or out here does not touch the Codex or Hermes you use elsewhere.",
                    )}</small>
                    <details>
                        <summary>{lang.t("Codex CLI สำหรับ GPT Image","Codex CLI for GPT Image")}</summary>
                        <div class="fields">
                            <PathField key={self.scans.to_string()} {lang} kind="program" name="codex_binary" label="codex.exe" initial={draft.codex_binary.clone()} changed={binary}/>
                            <small>{lang.t(
                                "เว้นว่างได้ แอปจะค้นหา codex.exe เอง (PATH, npm, WinGet, Cargo, Scoop และส่วนขยาย OpenAI ใน VS Code/Cursor)",
                                "May stay blank: the app finds codex.exe itself (PATH, npm, WinGet, Cargo, Scoop and the OpenAI extension in VS Code/Cursor).",
                            )}</small>
                            <div class="toolbar">
                                <button type="button" onclick={self.submit(Task::Scan)}>{lang.t("ค้นหา codex.exe","Find codex.exe")}</button>
                            </div>
                        </div>
                    </details>
                </div>
            }
        }

        fn local(&self) -> Html {
            let lang = self.lang;
            let draft = &*self.draft;
            let model = {
                let panel = self.clone();
                Callback::from(move |event: InputEvent| {
                    panel.change(BrainSettings {
                        basalt_model: event.target_unchecked_into::<HtmlInputElement>().value(),
                        ..(*panel.draft).clone()
                    })
                })
            };
            html! {
                <div class="fields">
                    if draft.managed_basalt {
                        <strong>{"jesdga/Qwen4-35B-A3B-Basalt"}</strong>
                        <small>{lang.t(
                            "สำหรับ Blackwell VRAM 16 หรือ 32 GB ยังไม่รับรองรุ่น 8 GB ใช้ไฟล์เดิมได้ หรือเลือกติดตั้งเมื่อพร้อม",
                            "Intended for Blackwell GPUs with 16 or 32 GB VRAM. Unverified on 8 GB. Use existing weights or install on request."
                        )}</small>
                        <label class="field">{lang.t("พาธเต็มของไฟล์โมเดล Basalt","Absolute path to the Basalt model file")}
                            <input name="basalt_model" type="text" spellcheck="false" value={draft.basalt_model.clone()} oninput={model}/>
                        </label>
                        <PathField {lang} kind="folder" name="install_folder"
                            label={lang.t(r"โฟลเดอร์ติดตั้ง (ค่าเริ่มต้น: โฟลเดอร์ LLM ในโฟลเดอร์ Models ของแอป)",r"Installation folder (default: the LLM folder in the app's Models folder)")}
                            initial={(*self.folder).clone()}
                            changed={let folder=self.folder.clone();Callback::from(move|path:String|folder.set(path))}/>
                        <div><button type="button" onclick={self.submit(Task::Install)}>
                            {lang.t("ดาวน์โหลดและตรวจ Qwen4 · ประมาณ 32 GiB","Download and verify Qwen4 · about 32 GiB")}
                        </button></div>
                    } else {
                        <p class="muted">{format!("localhost:1234 (llama-swap, LM Studio …) · {} {DEFAULT_PROMPT_MODEL}",lang.t("ชื่อโมเดล","model"))}</p>
                        <small>{lang.t("กำหนดชื่อโมเดลเองในตัวเลือกขั้นสูงด้านล่าง","Override local model names in Advanced settings below.")}</small>
                    }
                </div>
            }
        }
    }

    #[function_component(BrainPanel)]
    pub(crate) fn brain_panel(props: &Props) -> Html {
        let lang = props.lang;
        let pane = Panel {
            lang,
            draft: props.draft.clone(),
            folder: use_state_eq(String::new),
            busy: use_state_eq(|| false),
            message: use_state_eq(|| Ok(String::new())),
            progress: use_state_eq(|| None),
            pending: use_mut_ref(|| false),
            scans: use_state(|| 0),
            account: use_state_eq(|| None),
            models: use_state_eq(Vec::new),
            device: use_state_eq(|| None),
            connecting: use_state_eq(|| false),
        };
        {
            let pane = pane.clone();
            use_effect_with(props.draft.codex_binary.clone(), move |_| {
                pane.refresh();
            });
        }
        use_app_event("codex-device-code", {
            let device = pane.device.clone();
            Callback::from(move |event: Value| {
                if let Ok(code) = serde_json::from_value::<DeviceCode>(event) {
                    device.set(Some(code));
                }
            })
        });
        use_app_event("model-download", {
            let progress = pane.progress.clone();
            let pending = pane.pending.clone();
            Callback::from(move |event: Value| {
                if *pending.borrow() && event["file"].as_str() == Some("Qwen4-35B-A3B-NVFP4.basalt")
                {
                    progress.set(event["received"].as_u64().zip(event["total"].as_u64()));
                }
            })
        });
        let local = props.draft.provider == BrainProvider::Local;
        let built_in = local && props.draft.managed_basalt;
        let provider = {
            let pane = pane.clone();
            Callback::from(move |event: Event| {
                let value = event.target_unchecked_into::<HtmlSelectElement>().value();
                let draft = &*pane.draft;
                let (provider, managed_basalt) = match value.as_str() {
                    "builtin" => (BrainProvider::Local, true),
                    "local" => (BrainProvider::Local, false),
                    "subscription" => (BrainProvider::Subscription, draft.managed_basalt),
                    _ => return,
                };
                pane.change(BrainSettings {
                    provider,
                    managed_basalt,
                    ..draft.clone()
                });
            })
        };
        html! {
            <section class="panel fields settings-essential">
                <h3>{lang.t("สมอง","AI brain")}</h3>
                <fieldset class="fields" style="border:0;min-width:0;padding:0;margin:0" disabled={*pane.busy}>
                    <label class="field">{lang.t("ผู้ช่วยร่างตอน แปลงพรอมต์ H3 และ GODO","Episode drafting, H3 prompts and GODO")}
                        <select name="brain_provider" onchange={provider}>
                            <option value="builtin" selected={built_in}>{lang.t("ในแอป · Qwen4 (ติดตั้งโมเดลครั้งเดียว ใช้ได้เลย)","Built in · Qwen4 (install the model once)")}</option>
                            <option value="local" selected={local && !built_in}>{lang.t("เซิร์ฟเวอร์ในเครื่องที่มีอยู่แล้ว · localhost:1234","Your own local server · localhost:1234")}</option>
                            <option value="subscription" selected={!local}>{lang.t("บัญชี ChatGPT (GPT Sub)","ChatGPT account (GPT Sub)")}</option>
                        </select>
                    </label>
                    {if local {html!{<>{pane.local()}{pane.codex()}</>}} else {pane.subscription()}}
                    <div class="toolbar">
                        <button type="button" onclick={pane.submit(Task::Plan)}>{lang.t("ตรวจการตั้งค่าโดยไม่เรียกโมเดล","Dry run without inference")}</button>
                        <button type="submit" class="primary" disabled={props.saving}>{lang.t("บันทึกการตั้งค่า","Save settings")}</button>
                    </div>
                </fieldset>
                if *pane.busy {
                    if let Some((received,total))=*pane.progress {
                        <progress max={total.max(1).to_string()} value={received.to_string()} aria-label="Qwen4"/>
                        <small>{format!("Qwen4 · {:.1} / {:.1} GiB",received as f64/1073741824.0,total as f64/1073741824.0)}</small>
                    } else {
                        <small role="status">{lang.t("กำลังดำเนินการ…","Working…")}</small>
                    }
                } else {
                    {match &*pane.message{
                        Ok(text) if !text.is_empty()=>html!{<pre style="white-space:pre-wrap;overflow-wrap:anywhere" role="status">{text}</pre>},
                        Err(error)=>html!{<p class="error-text" role="alert">{error}</p>},
                        _=>Html::default()
                    }}
                }
            </section>
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Vec<AccountModel> {
        vec![
            AccountModel {
                id: "gpt-6.1-terra".into(),
                title: "GPT-6.1 Terra".into(),
                description: String::new(),
                efforts: vec![Effort::Low, Effort::Medium, Effort::Ultra],
                default_effort: Effort::Low,
            },
            AccountModel {
                id: "gpt-6-luna".into(),
                title: "GPT-6-Luna".into(),
                description: String::new(),
                efforts: vec![Effort::Low, Effort::Medium, Effort::Max],
                default_effort: Effort::Medium,
            },
        ]
    }

    #[test]
    fn switching_models_always_selects_a_valid_default_and_preserves_paths() {
        let models = catalog();
        let form = BrainSettings {
            codex_binary: "codex.exe".into(),
            ..Default::default()
        };
        for model in &models {
            let next = select_model(&form, &models, &model.id).unwrap();
            assert_eq!(next.model, model.id);
            assert_eq!(next.effort, model.default_effort);
            assert_eq!(next.codex_binary, form.codex_binary);
            for effort in &model.efforts {
                let picked = select_effort(&next, &models, effort.as_str()).unwrap();
                assert_eq!(picked.effort, *effort);
                assert_eq!(picked.model, model.id);
            }
        }
        let default = select_model(&form, &models, "").unwrap();
        assert!(default.model.is_empty());
        assert!(efforts_for(&models, "").contains(&default.effort));
    }

    #[test]
    fn invalid_model_or_effort_is_never_sent() {
        let models = catalog();
        let settings = BrainSettings::default();
        assert!(select_model(&settings, &models, "invalid").is_none());
        assert!(select_effort(&settings, &models, "invalid").is_none());
        let luna = select_model(&settings, &models, "gpt-6-luna").unwrap();
        assert!(select_effort(&luna, &models, "ultra").is_none());
        // A saved model the account does not list stays as it is until changed.
        let old = BrainSettings { model: "gpt-6.3-astra".into(), effort: Effort::High, ..Default::default() };
        assert_eq!(select_model(&old, &models, "gpt-6.3-astra").unwrap(), old);
    }
}
