// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use web_sys::HtmlSelectElement;

fn select(edit: &Edit, apply: impl Fn(&mut NativeOptions, String) + 'static) -> Callback<Event> {
    let edit = edit.clone();
    let apply = Rc::new(apply);
    Callback::from(move |event: Event| {
        let value = event.target_unchecked_into::<HtmlSelectElement>().value();
        let apply = apply.clone();
        change(&edit, move |s| {
            apply(&mut s.options.native, value);
            if !s.options.native.is_default() {
                s.options.warm = false;
            }
        })
    })
}

pub(super) fn fields(props: &MediaProps) -> Html {
    let lang = props.lang;
    let edit = &props.edit;
    let n = &edit.0.options.native;
    let off = lang.t("ปิด", "Off");
    let clear = edit.clone();
    let can_control = matches!(
        edit.0.mode,
        Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast | Mode::Reference
    );
    html! {<>
        <p class="muted">{lang.t("ใช้กับ Tela แบบทีละงาน ต้องมีไฟล์ใน model_patches หรือ dials ตามเครื่องมือที่เลือก","Uses one-shot Tela. Put ControlNet weights in model_patches and steering vectors in dials.")}</p>
        if can_control || n.control.is_some(){
            <label class="field">{"ControlNet Union v2"}
                <select onchange={select(edit,|n,file|n.select_control(file))}>
                    {file_options(&props.models.patches,n.control.as_ref().map_or("",|x|x.file.as_str()),off,lang)}
                </select>
            </label>
            if let Some(c)=&n.control {
                <small>{lang.t("เลือกงานช็อตเดียว ปิดแคชและการแบ่งหน้าต่าง","Use one shot with caches and windowing off.")}</small>
                {control_number(edit,lang.t("น้ำหนัก","Strength"),"2",c.strength,|c,v|c.strength=v)}
                {control_number(edit,lang.t("เริ่ม","Start"),"1",c.start,|c,v|c.start=v)}
                {control_number(edit,lang.t("จบ","End"),"1",c.end,|c,v|c.end=v)}
            }
        }
        <label class="field">{"Dials"}
            <select disabled={n.dials.len()>=8} onchange={select(edit,|n,file|{
                if !file.is_empty()&&n.dials.len()<8&&!n.dials.iter().any(|d|d.file==file){
                    n.dials.push(Dial{file,strength:1.,hold:false});
                }
            })}>
                {file_options(&props.models.dials,"",lang.t("เพิ่ม Dial…","Add dial…"),lang)}
            </select>
        </label>
        {for n.dials.iter().enumerate().map(|(i,d)|dial_row(edit,lang,i,d))}
        <label class="field">{"Step cache"}
            <select onchange={select(edit,|n,v|n.step_cache=StepCache::ALL.into_iter().find(|x|x.as_str()==v))}>
                <option value="" selected={n.step_cache.is_none()}>{off}</option>
                {for StepCache::ALL.map(|c|html!{<option value={c.as_str()} selected={n.step_cache==Some(c)}>{c.as_str()}</option>})}
            </select>
        </label>
        {flag(edit,"Spark reblock reuse",n.spark_reblock,|n,v|n.spark_reblock=v)}
        {flag(edit,"SwiGLU quantization",n.swiglu_quant,|n,v|n.swiglu_quant=v)}
        if !n.is_default() {
            <button type="button" onclick={move |_|change(&clear,|s|s.options.native=NativeOptions::default())}>{lang.t("ล้างตัวเลือกส่วนนี้","Reset native controls")}</button>
        }
    </>}
}

fn flag(
    edit: &Edit,
    label: &str,
    active: Option<bool>,
    write: fn(&mut NativeOptions, Option<bool>),
) -> Html {
    html! {<label class="field">{label}
        <select onchange={select(edit,move|n,v|write(n,v.parse().ok()))}>
            <option value="" selected={active.is_none()}>{"Auto"}</option>
            <option value="true" selected={active==Some(true)}>{"On"}</option>
            <option value="false" selected={active==Some(false)}>{"Off"}</option>
        </select>
    </label>}
}

fn control_number(
    edit: &Edit,
    label: &str,
    max: &str,
    value: f32,
    write: fn(&mut ControlNet, f32),
) -> Html {
    let edit = edit.clone();
    number_field(label, "0", max, "0.01", Some(value), move |v| {
        if let Some(v) = v {
            change(&edit, move |s| {
                if let Some(c) = &mut s.options.native.control {
                    write(c, v)
                }
            })
        }
    })
}

fn dial_row(edit: &Edit, lang: Lang, index: usize, dial: &Dial) -> Html {
    let weight = edit.clone();
    let hold = edit.clone();
    let remove = edit.clone();
    html! {<div class="ref-row" key={dial.file.clone()}>
        {number_field(&dial.file,"-10","10","0.01",Some(dial.strength),move|v|{
            if let Some(v)=v{change(&weight,move |s|if let Some(d)=s.options.native.dials.get_mut(index){d.strength=v;})}
        })}
        <label class="toggle-row"><input type="checkbox" checked={dial.hold} onchange={move|e:Event|{
            let value=e.target_unchecked_into::<HtmlInputElement>().checked();
            change(&hold,move|s|if let Some(d)=s.options.native.dials.get_mut(index){d.hold=value;});
        }}/>{"Hold"}</label>
        <button type="button" onclick={move |_|change(&remove,move|s|{
            if index<s.options.native.dials.len(){s.options.native.dials.remove(index);}
        })}>{lang.t("นำออก","Remove")}</button>
    </div>}
}
