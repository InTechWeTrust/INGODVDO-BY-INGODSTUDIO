// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use ingod_contracts::{BrainSettings, GptModel};

fn select_model(draft: &BrainSettings, name: &str) -> Option<BrainSettings> {
    let model = GptModel::ALL.into_iter().find(|m| m.as_str() == name)?;
    Some(BrainSettings {
        model,
        effort: model.default_effort(),
        ..draft.clone()
    })
}

fn select_effort(draft: &BrainSettings, name: &str) -> Option<BrainSettings> {
    let effort = draft
        .model
        .efforts()
        .iter()
        .copied()
        .find(|e| e.as_str() == name)?;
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
        Login,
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
    }

    impl Panel {
        fn change(&self, value: BrainSettings) {
            self.message.set(Ok(String::new()));
            self.draft.set(value);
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
                });
            })
        }

        async fn request(&self, task: Task) -> Result<Feedback, String> {
            let lang = self.lang;
            let command = json!({"binary":self.draft.codex_binary.trim()});
            let text = match task {
                Task::Check => {
                    if invoke::<bool>("subscription_status", command).await? {
                        lang.t("เข้าสู่ระบบ ChatGPT แล้ว", "Signed in to ChatGPT.")
                            .into()
                    } else {
                        lang.t("ยังไม่ได้เข้าสู่ระบบ ChatGPT", "Sign in to ChatGPT to continue.")
                            .into()
                    }
                }
                Task::Scan => {
                    let found = invoke::<Vec<String>>("codex_scan", json!({})).await?;
                    let Some(first) = found.first() else {
                        return Ok(Feedback::Message(lang.t(
                            "ไม่พบ codex.exe ในเครื่อง ติดตั้ง Codex CLI ของ OpenAI ก่อน (npm i -g @openai/codex) แล้วกดค้นหาอีกครั้ง",
                            "No codex.exe on this PC. Install OpenAI's Codex CLI (npm i -g @openai/codex), then scan again.",
                        ).into()));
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
                Task::Login => {
                    invoke::<()>("subscription_login", command).await?;
                    lang.t(
                        "เข้าสู่ระบบ ChatGPT แล้ว (ยืนยันผ่านหน้าเว็บของ OpenAI ในเบราว์เซอร์)",
                        "Signed in to ChatGPT (confirmed on OpenAI's page in your browser).",
                    )
                    .into()
                }
                Task::Logout => {
                    invoke::<()>("subscription_logout", command).await?;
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
            update: fn(&BrainSettings, &str) -> Option<BrainSettings>,
        ) -> Callback<Event> {
            let panel = self.clone();
            Callback::from(move |event: Event| {
                let value = event.target_unchecked_into::<HtmlSelectElement>().value();
                if let Some(next) = update(&panel.draft, &value) {
                    panel.change(next)
                }
            })
        }

        fn subscription(&self) -> Html {
            let lang = self.lang;
            let draft = &*self.draft;
            html! {
                <div class="fields">
                    <p class="muted">{lang.t(
                        "ใช้สิทธิ์ ChatGPT ของคุณผ่าน Codex เมื่อกดให้ AI ทำงาน แอปจะส่งข้อความและโน้ตที่เกี่ยวข้องไปยัง OpenAI โดยไม่แนบภาพ เสียง หรือวิดีโอ",
                        "Use your ChatGPT subscription through Codex. When you request AI assistance, OpenAI receives the relevant text and notes. No images, audio or video are attached."
                    )}</p>
                    <label class="field">{lang.t("โมเดล GPT","GPT model")}
                        <select name="brain_model" onchange={self.choose(select_model)}>
                        {for GptModel::ALL.into_iter().map(|m|html!{
                            <option value={m.as_str()} selected={m==draft.model}>{m.title()}</option>
                        })}
                        </select>
                    </label>
                    <label class="field">{lang.t("ระดับการคิด","Reasoning effort")}
                        <select key={draft.model.as_str()} name="brain_effort" onchange={self.choose(select_effort)}>
                        {for draft.model.efforts().iter().map(|effort|html!{
                            <option value={effort.as_str()} selected={*effort==draft.effort}>{effort.as_str()}</option>
                        })}
                        </select>
                    </label>
                    {self.codex()}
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
            html! {
                <div class="fields codex-block">
                    <strong>{lang.t("Codex CLI · ใช้กับ GPT Image และ GPT Sub","Codex CLI · for GPT Image and GPT Sub")}</strong>
                    <PathField key={self.scans.to_string()} {lang} kind="program" name="codex_binary" label="codex.exe" initial={draft.codex_binary.clone()} changed={binary}/>
                    <small>{lang.t(
                        "เว้นว่างได้ แอปจะค้นหา codex.exe เอง (PATH, npm, WinGet, Cargo, Scoop และส่วนขยาย OpenAI ใน VS Code/Cursor)",
                        "May stay blank: the app finds codex.exe itself (PATH, npm, WinGet, Cargo, Scoop and the OpenAI extension in VS Code/Cursor).",
                    )}</small>
                    <div class="toolbar">
                        <button type="button" onclick={self.submit(Task::Scan)}>{lang.t("ค้นหาอัตโนมัติ","Scan")}</button>
                        <button type="button" onclick={self.submit(Task::Check)}>{lang.t("ตรวจสถานะ ChatGPT","Check ChatGPT sign-in")}</button>
                        <button type="button" onclick={self.submit(Task::Login)}
                            title={lang.t("เปิดหน้าเข้าสู่ระบบของ OpenAI ในเบราว์เซอร์ ยืนยันที่นั่นแล้วกลับมาที่แอป", "Opens OpenAI's sign-in page in your browser; confirm there and come back")}>
                            {lang.t("เข้าสู่ระบบ ChatGPT","Sign in to ChatGPT")}</button>
                        <button type="button" onclick={self.submit(Task::Logout)}>{lang.t("ออกจากระบบ","Sign out")}</button>
                    </div>
                    <small class="muted">{lang.t(
                        "การเข้าสู่ระบบทำผ่าน Codex CLI ของ OpenAI: เปิดหน้าเว็บ ChatGPT ให้ยืนยัน (OAuth) แอปไม่เห็นรหัสผ่านหรือโทเค็น",
                        "Sign-in goes through OpenAI's Codex CLI: ChatGPT's web page asks you to confirm (OAuth). The app never sees a password or token.",
                    )}</small>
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
        };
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
        let provider = pane.choose(|draft, value| {
            let (provider, managed_basalt) = match value {
                "builtin" => (BrainProvider::Local, true),
                "local" => (BrainProvider::Local, false),
                "subscription" => (BrainProvider::Subscription, draft.managed_basalt),
                _ => return None,
            };
            Some(BrainSettings {
                provider,
                managed_basalt,
                ..draft.clone()
            })
        });
        html! {
            <section class="panel fields settings-essential">
                <h3>{lang.t("สมอง","AI brain")}</h3>
                <fieldset class="fields" style="border:0;min-width:0;padding:0;margin:0" disabled={*pane.busy}>
                    <label class="field">{lang.t("ผู้ช่วยร่างตอนและแปลงพรอมต์ H3","Episode drafting and H3 prompt assistant")}
                        <select name="brain_provider" onchange={provider}>
                            <option value="builtin" selected={built_in}>{lang.t("ในแอป · Qwen4 (ติดตั้งโมเดลครั้งเดียว ใช้ได้เลย)","Built in · Qwen4 (install the model once)")}</option>
                            <option value="local" selected={local && !built_in}>{lang.t("เซิร์ฟเวอร์ในเครื่องที่มีอยู่แล้ว · localhost:1234","Your own local server · localhost:1234")}</option>
                            <option value="subscription" selected={!local}>{"GPT Sub"}</option>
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

    #[test]
    fn switching_models_always_selects_a_valid_default_and_preserves_paths() {
        let form = BrainSettings {
            codex_binary: "codex.exe".into(),
            ..Default::default()
        };
        for model in GptModel::ALL {
            let next = select_model(&form, model.as_str()).unwrap();
            assert_eq!(next.model, model);
            assert_eq!(next.effort, model.default_effort());
            assert!(model.efforts().contains(&next.effort));
            assert_eq!(next.codex_binary, form.codex_binary);
            for effort in model.efforts() {
                let picked = select_effort(&next, effort.as_str()).unwrap();
                assert_eq!(picked.effort, *effort);
                assert_eq!(picked.model, model);
            }
        }
    }

    #[test]
    fn invalid_model_or_effort_is_never_sent() {
        let settings = BrainSettings::default();
        assert!(select_model(&settings, "invalid").is_none());
        assert!(select_effort(&settings, "invalid").is_none());
    }
}
