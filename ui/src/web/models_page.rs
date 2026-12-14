// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Models in memory and on disk: the standby ticker in the top bar (each held model runs across
//! one line like a tracer round, looping), its panel of every model held now, and the Models page.

use super::*;
use web_sys::HtmlDialogElement;

fn gib(mib: u64) -> String {
    format!("{:.1} GiB", mib as f64 / 1024.0)
}

fn source_label(lang: Lang, source: &str) -> &'static str {
    match source {
        "tela" => lang.t("Tela Standby", "Tela Standby"),
        "brain" => lang.t("สมอง AI", "AI brain"),
        _ => lang.t("โปรแกรมอื่นบน GPU", "Other GPU program"),
    }
}

fn usage(model: &LoadedModel) -> String {
    match (model.vram_mib, model.ram_mib) {
        (Some(v), Some(r)) => format!("VRAM {} · RAM {}", gib(v), gib(r)),
        (Some(v), None) => format!("VRAM {}", gib(v)),
        (None, Some(r)) => format!("RAM {}", gib(r)),
        (None, None) => "VRAM — · RAM —".into(),
    }
}

/// One bar: `used` of `total` (MiB).
fn meter(label: &str, used: Option<u64>, total: u64) -> Html {
    let share = match used {
        Some(used) if total > 0 => (used as f64 / total as f64 * 100.0).min(100.0),
        _ => 0.0,
    };
    html! {
        <div class="model-meter">
            <span>{label}</span>
            <div class="model-meter-bar" aria-hidden="true"><i style={format!("width:{share:.1}%")}></i></div>
            <b>{used.map_or_else(|| "—".into(), gib)}</b>
        </div>
    }
}

/// Cards of every model in memory now.
pub fn loaded_cards(lang: Lang, models: &[LoadedModel], gpu_total: u64, ram_total: u64) -> Html {
    if models.is_empty() {
        return html! {<p class="muted models-empty">{lang.t(
            "ตอนนี้ไม่มีโมเดลค้างในหน่วยความจำ",
            "No model is held in memory right now.",
        )}</p>};
    }
    let vram: u64 = models.iter().filter_map(|m| m.vram_mib).sum();
    let ram: u64 = models.iter().filter_map(|m| m.ram_mib).sum();
    html! {<>
        <p class="models-total">
            {format!("{} {} · VRAM {} / {} · RAM {} / {}",
                models.len(), lang.t("โมเดล","models"), gib(vram), gib(gpu_total), gib(ram), gib(ram_total))}
        </p>
        <ul class="loaded-models">
            {for models.iter().map(|m| html!{
                <li class="loaded-model" data-source={m.source.clone()}>
                    <div class="loaded-head">
                        <span class="loaded-source">{source_label(lang, &m.source)}</span>
                        <span class="loaded-state" data-busy={m.busy.to_string()}>
                            {if m.busy {lang.t("กำลังทำงาน","Working")} else {lang.t("พร้อมใช้","Ready")}}
                        </span>
                    </div>
                    <strong class="loaded-name" title={m.name.clone()}>{&m.name}</strong>
                    <small class="muted">{[m.gpu.clone().unwrap_or_default(), m.detail.clone()]
                        .into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")}</small>
                    {meter("VRAM", m.vram_mib, gpu_total)}
                    {meter("RAM", m.ram_mib, ram_total)}
                </li>
            })}
        </ul>
    </>}
}

#[derive(Properties, PartialEq)]
pub struct TickerProps {
    pub lang: Lang,
    pub models: Vec<LoadedModel>,
    pub gpu_total: u64,
    pub ram_total: u64,
    pub hint: &'static str,
    pub fire: Fire,
    pub modes: Html,
}

/// The top-bar strip: held models run across one line, looping; a click opens the panel.
#[function_component(ModelsTicker)]
pub fn models_ticker(props: &TickerProps) -> Html {
    let lang = props.lang;
    let dialog = use_node_ref();
    let releasing = use_state(|| false);
    let open = {
        let dialog = dialog.clone();
        Callback::from(move |_: MouseEvent| {
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                let _ = dialog.show_modal();
            }
        })
    };
    let close = {
        let dialog = dialog.clone();
        Callback::from(move |_: MouseEvent| {
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                dialog.close();
            }
        })
    };
    let release = {
        let releasing = releasing.clone();
        Callback::from(move |_: MouseEvent| {
            let releasing = releasing.clone();
            releasing.set(true);
            spawn_local(async move {
                let _ = invoke::<usize>("release_standby", json!({})).await;
                releasing.set(false);
            });
        })
    };
    let models = &props.models;
    let count = models.len();
    let has_tela = models.iter().any(|m| m.source == "tela");
    // Each round takes longer when more models share the lane.
    let duration = 9 + 5 * count;
    let bullet = |m: &LoadedModel| {
        html! {
            <span class="ticker-bullet" data-source={m.source.clone()} data-busy={m.busy.to_string()}>
                <i class="bullet-head" aria-hidden="true"></i>
                <b>{&m.name}</b>
                <small>{usage(m)}</small>
            </span>
        }
    };
    let label = if count == 0 {
        lang.t("ไม่มีโมเดลค้าง · เปิดดูโมเดล", "No model held · open models").to_string()
    } else {
        format!("{} {count} {}", lang.t("มีโมเดลค้าง", "Models held:"), lang.t("ตัว · เปิดดูทั้งหมด", "· open all"))
    };
    html! {
        <div class="model-ticker">
            <button type="button" class="ticker-lane" onclick={open.clone()} aria-label={label.clone()} title={label}>
                if count == 0 {
                    <span class="ticker-idle">{lang.t("ไม่มีโมเดลค้าง","No model held")}</span>
                } else {
                    <span class="ticker-track" style={format!("--ticker-duration:{duration}s")}>
                        <span class="ticker-round">{for models.iter().map(bullet)}</span>
                        <span class="ticker-round" aria-hidden="true">{for models.iter().map(bullet)}</span>
                    </span>
                }
            </button>
            <button type="button" class="ticker-count" onclick={open} data-count={count.to_string()}
                title={lang.t("ดูโมเดลทั้งหมดที่ค้างอยู่","See every model held")}>
                <span aria-hidden="true">{"▦"}</span>{count}
            </button>
            <dialog ref={dialog} class="models-dialog" aria-label={lang.t("โมเดลที่ค้างอยู่","Models held")}>
                <header class="models-dialog-head">
                    <div>
                        <h2>{lang.t("โมเดลที่ค้างอยู่ตอนนี้","Models held right now")}</h2>
                        <small class="muted">{lang.t("อัปเดตเองทุกไม่กี่วินาที","Updates every few seconds")}</small>
                    </div>
                    <button type="button" autofocus=true onclick={close}>{lang.t("ปิด","Close")}</button>
                </header>
                {loaded_cards(lang, models, props.gpu_total, props.ram_total)}
                <footer class="models-dialog-foot">
                    {props.modes.clone()}
                    <small class="muted">{props.hint}</small>
                    if has_tela {
                        <button type="button" onclick={release} disabled={*releasing}>
                            {lang.t("คืนหน่วยความจำ Tela Standby ตอนนี้","Release Tela Standby now")}
                        </button>
                    }
                </footer>
            </dialog>
        </div>
    }
}

#[derive(Properties, PartialEq)]
pub struct ModelsPageProps {
    pub lang: Lang,
    pub visible: bool,
    pub loaded: Vec<LoadedModel>,
    pub gpu_total: u64,
    pub ram_total: u64,
    pub model_root: String,
    pub diffusion_folder: String,
    pub model_epoch: u64,
    pub models_changed: Callback<()>,
    pub settings_page: Callback<MouseEvent>,
}

/// The Models page: what is in memory now, and every model on disk by kind.
#[function_component(ModelsPage)]
pub fn models_page(props: &ModelsPageProps) -> Html {
    let lang = props.lang;
    if !props.visible {
        return Html::default();
    }
    let (gpu_total, ram_total, loaded) = (props.gpu_total, props.ram_total, &props.loaded);
    html! {
        <section class="models-page">
            <header class="page-heading models-heading">
                <super::help::HelpButton topic={super::help::HelpTopic::Models} {lang}/>
                <h1 title={lang.t(
                    "ดูว่าโมเดลไหนอยู่ในหน่วยความจำตอนนี้ ใช้ VRAM/RAM เท่าไร และในโฟลเดอร์ Models มีอะไรบ้าง แยกตามประเภท",
                    "See which models are in memory now, what VRAM/RAM each uses, and what the Models folder holds by kind.",
                )}>{lang.t("โมเดล","Models")}</h1>
            </header>
            <section class="panel">
                <h3>{lang.t("อยู่ในหน่วยความจำตอนนี้","In memory now")}</h3>
                {loaded_cards(lang, loaded, gpu_total, ram_total)}
            </section>
            <model_panel::ModelLibrary {lang} open=true checklist_only=true root={props.model_root.clone()}
                saved_root={props.model_root.clone()} model_epoch={props.model_epoch}
                changed={props.models_changed.clone()}/>
        </section>
    }
}

#[derive(Properties, PartialEq)]
pub struct MemoryClearProps {
    pub lang: Lang,
}

/// ⟲ VRAM and ⟲ VRAM + RAM, at the foot of the side menu: for a stuck model or a hang.
#[function_component(MemoryClear)]
pub fn memory_clear(props: &MemoryClearProps) -> Html {
    let lang = props.lang;
    let releasing = use_state(|| false);
    // Clear VRAM (models kept warm) or VRAM + RAM (also stop running jobs, for a stuck model).
    let clear = |full: bool| {
        let releasing = releasing.clone();
        Callback::from(move |_: MouseEvent| {
            let ask = if full {
                lang.t(
                    "ล้าง VRAM + RAM: หยุดงานที่กำลังเรนเดอร์อยู่ และปิดโมเดลทุกตัวของแอป หน่วยความจำจะคืนให้ Windows\nงานที่หยุดจะขึ้นว่ายกเลิก กดลองใหม่ได้ในคิวงาน\n\nทำต่อไหม?",
                    "Clear VRAM + RAM: stop the jobs rendering now and close every model of the app; the memory goes back to Windows.\nStopped jobs show as cancelled; retry them from the job queue.\n\nContinue?",
                )
            } else {
                lang.t(
                    "ล้าง VRAM: ปิดโมเดลที่พักไว้ในหน่วยความจำ (Model Standby) งานที่กำลังเรนเดอร์ไม่ถูกแตะ\n\nทำต่อไหม?",
                    "Clear VRAM: close the models kept in memory (Model Standby). A job rendering now is not touched.\n\nContinue?",
                )
            };
            let releasing = releasing.clone();
            spawn_local(async move {
                if !crate::web::ask(ask).await {
                    return;
                }
                releasing.set(true);
                let _ = invoke::<usize>("clear_memory", json!({"full": full})).await;
                releasing.set(false);
            });
        })
    };
    html! {
        <div class="memory-clear" role="group" aria-label={lang.t("ล้างหน่วยความจำ", "Free memory")}>
            <small>{lang.t("ค้าง / ช้าผิดปกติ?", "Stuck or slow?")}</small>
            <button type="button" class="ticker-clear" onclick={clear(false)} disabled={*releasing}
                title={lang.t("ล้าง VRAM: ปิดโมเดลที่พักไว้ ไม่แตะงานที่กำลังเรนเดอร์", "Clear VRAM: close the models kept warm; a running job is not touched")}>
                {"⟲ VRAM"}</button>
            <button type="button" class="ticker-clear is-hard" onclick={clear(true)} disabled={*releasing}
                title={lang.t("ล้าง VRAM + RAM: หยุดงานที่ค้างและปิดโมเดลทุกตัวของแอป", "Clear VRAM + RAM: stop stuck jobs and close every model of the app")}>
                {"⟲ VRAM+RAM"}</button>
        </div>
    }
}
