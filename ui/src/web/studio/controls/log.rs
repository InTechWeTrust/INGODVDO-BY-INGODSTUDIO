// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

#[derive(Properties)]
pub struct LogProps {
    pub lang: Lang,
    pub log: RenderLog,
    pub job: Option<Id>,
    pub reuse: Option<Callback<MouseEvent>>,
}

impl PartialEq for LogProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[function_component(LiveLog)]
pub fn live_log(props: &LogProps) -> Html {
    let lang = props.lang;
    let auto_scroll = use_state(|| true);
    let clear_at = use_state(|| None::<(Id, String)>);
    let output = use_node_ref();
    let displayed = match (clear_at.as_ref(), props.job) {
        (Some((before_job, before)), Some(job)) if *before_job == job => props
            .log
            .text
            .strip_prefix(before)
            .unwrap_or(&props.log.text),
        _ => &props.log.text,
    };
    {
        let output = output.clone();
        use_effect_with((displayed.to_owned(), *auto_scroll), move |(_, enabled)| {
            if *enabled && let Some(element) = output.cast::<Element>() {
                element.set_scroll_top(element.scroll_height());
            }
        });
    }
    let copy = {
        let command = props.log.command.clone();
        move |_| {
            let quote = |arg: &str| format!("'{}'", arg.replace('\'', "''"));
            let parts = command.iter().map(|arg| quote(arg)).collect::<Vec<_>>();
            let script = format!("$env:COMFYUI_MODELS = 'off'\n& {}", parts.join(" "));
            if let Some(window) = web_sys::window() {
                let _ = window.navigator().clipboard().write_text(&script);
            }
        }
    };
    let clear = {
        let before = props.job.map(|id| (id, props.log.text.clone()));
        let clear_at = clear_at.clone();
        move |_| clear_at.set(before.clone())
    };
    html! {
        <section class="panel studio-panel">
            <h3>{lang.t("บันทึกการทำงาน", "Job details")}</h3>
            <pre class="live-log" ref={output}>{if displayed.is_empty() {lang.t("ยังไม่มีบันทึกของงานนี้", "No log for this job yet.")} else {displayed}}</pre>
            <div class="toolbar compact">
                <button type="button" disabled={props.log.command.is_empty()} onclick={copy}>{lang.t("คัดลอกคำสั่ง", "Copy command")}</button>
                <button type="button" aria-pressed={(*auto_scroll).to_string()} onclick={let t=auto_scroll.clone();move |_|t.set(!*t)}>{lang.t("เลื่อนตาม", "Follow log")}</button>
                <button type="button" disabled={displayed.is_empty()} onclick={clear}>{lang.t("ล้างจอ", "Clear view")}</button>
                if let Some(reuse) = &props.reuse {
                    <button type="button" onclick={reuse.clone()}>{lang.t("ใช้ค่าจากงานนี้", "Reuse these settings")}</button>
                }
            </div>
        </section>
    }
}
