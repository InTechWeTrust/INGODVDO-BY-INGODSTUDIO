// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement, PointerEvent};

#[derive(Clone, Properties, PartialEq)]
pub struct MaskProps {
    pub lang: Lang,
    pub episode: Option<Id>,
    pub input: String,
    pub preview: String,
    pub save: Callback<String>,
    pub close: Callback<MouseEvent>,
}

#[function_component(MaskEditor)]
pub fn mask_editor(props: &MaskProps) -> Html {
    let lang = props.lang;
    let size = use_state(|| (0, 0));
    let brush = use_state(|| 32.0_f64);
    let erase = use_state(|| false);
    let busy = use_state(|| false);
    let message = use_state(String::new);
    let mask = use_node_ref();
    let tip = use_mut_ref(|| None::<(f64, f64)>);
    let draw = |first: bool| {
        let (tip, brush, erase) = (tip.clone(), brush.clone(), erase.clone());
        Callback::from(move |event: PointerEvent| {
            let mut tip = tip.borrow_mut();
            if !first && tip.is_none() {
                return;
            }
            let canvas: HtmlCanvasElement = event.target_unchecked_into();
            if first {
                let _ = canvas.set_pointer_capture(event.pointer_id());
            }
            let bounds = canvas.get_bounding_client_rect();
            let x = (f64::from(event.client_x()) - bounds.left()) * f64::from(canvas.width())
                / bounds.width();
            let y = (f64::from(event.client_y()) - bounds.top()) * f64::from(canvas.height())
                / bounds.height();
            if let Some(context) = context(&canvas) {
                let _ = context.set_global_composite_operation(if *erase {
                    "destination-out"
                } else {
                    "source-over"
                });
                context.set_stroke_style_str("#fff");
                context.set_fill_style_str("#fff");
                context.set_line_width(*brush);
                context.set_line_cap("round");
                context.begin_path();
                if let Some((from_x, from_y)) = *tip {
                    context.move_to(from_x, from_y);
                    context.line_to(x, y);
                    context.stroke();
                } else {
                    let _ = context.arc(x, y, *brush / 2.0, 0.0, std::f64::consts::TAU);
                    context.fill();
                }
                *tip = Some((x, y));
            }
        })
    };
    let stop = {
        let tip = tip.clone();
        Callback::from(move |_: PointerEvent| *tip.borrow_mut() = None)
    };
    let save = {
        let (mask, busy, message, props) =
            (mask.clone(), busy.clone(), message.clone(), props.clone());
        move |_| {
            let data = mask
                .cast::<HtmlCanvasElement>()
                .and_then(|mask| encode(&mask));
            let Some(data) = data else {
                message.set(lang.t("อ่านภาพมาสก์ไม่ได้", "Could not read the mask.").into());
                return;
            };
            busy.set(true);
            let (busy, message, done) = (busy.clone(), message.clone(), props.save.clone());
            let args = json!({"episode":props.episode,"input":props.input,"bytes":data});
            spawn_local(async move {
                match invoke::<String>("save_painted_mask", args).await {
                    Ok(file) => done.emit(file),
                    Err(error) => message.set(error),
                }
                busy.set(false);
            });
        }
    };
    html! {
        <div class="modal-shade">
            <section class="panel mask-dialog" role="dialog" aria-label={lang.t("วาดมาสก์", "Paint the repair area")} aria-modal="true">
                <h3>{lang.t("วาดมาสก์", "Paint the repair area")}</h3>
                <p class="muted">{lang.t("ระบายบริเวณที่ต้องการแก้ สำหรับคลิป มาสก์ภาพเดียวใช้ตำแหน่งเดิมทุกเฟรม", "Paint over the area you want to repair. For video, an image mask applies to the same area in every frame.")}</p>
                <div class="mask-surface">
                    <img src={asset_url(&props.preview)} alt={lang.t("เฟรมต้นฉบับ", "Source frame")} onload={let size=size.clone();move |e:Event|{
                        let image:HtmlImageElement=e.target_unchecked_into();
                        size.set((image.natural_width(),image.natural_height()));
                    }}/>
                    <canvas ref={mask.clone()} width={size.0.to_string()} height={size.1.to_string()}
                        onpointerdown={draw(true)} onpointermove={draw(false)} onpointerup={stop.clone()} onpointercancel={stop}/>
                </div>
                <div class="toolbar">
                    <label>{lang.t("ขนาดแปรง ", "Brush size ")}<input type="range" min="4" max="160" value={brush.to_string()}
                        oninput={let brush=brush.clone();input_text(move |value|if let Ok(value)=value.parse(){brush.set(value);})}/></label>
                    <button type="button" aria-pressed={(*erase).to_string()} onclick={let erase=erase.clone();move |_|erase.set(!*erase)}>{lang.t("ยางลบ", "Eraser")}</button>
                    <button type="button" onclick={move |_|if let Some(canvas)=mask.cast::<HtmlCanvasElement>()
                        && let Some(ctx)=context(&canvas){ctx.clear_rect(0.0,0.0,f64::from(canvas.width()),f64::from(canvas.height()));}}>{lang.t("ล้างมาสก์", "Clear mask")}</button>
                    <button type="button" onclick={props.close.clone()}>{lang.t("ปิด", "Close")}</button>
                    <button type="button" class="primary" onclick={save} disabled={*busy || size.0==0}>{lang.t("ใช้มาสก์นี้", "Use this mask")}</button>
                </div>
                if !message.is_empty(){<p class="error-text">{&*message}</p>}
            </section>
        </div>
    }
}

fn context(canvas: &HtmlCanvasElement) -> Option<CanvasRenderingContext2d> {
    canvas.get_context("2d").ok().flatten()?.dyn_into().ok()
}

fn encode(mask: &HtmlCanvasElement) -> Option<Vec<u8>> {
    let window = web_sys::window()?;
    let canvas: HtmlCanvasElement = window
        .document()?
        .create_element("canvas")
        .ok()?
        .dyn_into()
        .ok()?;
    canvas.set_width(mask.width());
    canvas.set_height(mask.height());
    let context = context(&canvas)?;
    context.set_fill_style_str("#000");
    context.fill_rect(
        0.0,
        0.0,
        f64::from(canvas.width()),
        f64::from(canvas.height()),
    );
    context
        .draw_image_with_html_canvas_element(mask, 0.0, 0.0)
        .ok()?;
    let data = canvas.to_data_url().ok()?;
    let binary = window
        .atob(data.strip_prefix("data:image/png;base64,")?)
        .ok()?;
    Some(binary.chars().map(|c| c as u8).collect())
}
