// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

fn label(mode: LatentMode, lang: Lang) -> &'static str {
    match mode {
        LatentMode::Only => lang.t("ขยายอย่างเดียว", "Upscale only"),
        LatentMode::Split21 => "Split · 2 + 1",
        LatentMode::Split31 => "Split · 3 + 1",
        LatentMode::Refine => "Refine",
        LatentMode::Custom => lang.t("แบ่งสเต็ปเอง", "Custom split"),
    }
}

fn set_file(spec: &mut RenderSpec, file: String) {
    if file.is_empty() {
        spec.options.latent = None;
        return;
    }
    spec.select_upscaler(None);
    spec.options.warm = false;
    let current = spec.options.latent.get_or_insert_with(Default::default);
    current.file = file;
    if current.mode == LatentMode::Only {
        spec.options.dwd_adapter = None;
    }
}

fn select_mode(spec: &mut RenderSpec, mode: LatentMode) {
    if let Some(l) = spec.options.latent.as_mut() {
        l.mode = mode;
        l.stage1 = None;
        l.stage2 = None;
        l.denoise = None;
        l.split_sigma = None;
        if l.total_steps().is_some() {
            spec.steps = None;
            spec.options.window = WindowOptions::default();
        }
        if mode == LatentMode::Only {
            spec.options.dwd_adapter = None;
        }
    }
}

pub(super) fn selector(props: &ModelProps) -> Html {
    let lang = props.lang;
    let spec = &props.edit.0;
    if spec.mode == Mode::Remake || spec.mode.is_upscale() {
        return Html::default();
    }
    let active = spec.options.latent.as_ref();
    let file = active.map_or("", |x| x.file.as_str());
    let pick = props.edit.clone();
    let update = props.edit.clone();
    html! {
        <details class="sub-panel" open={active.is_some()}>
            <summary>{"SelfLift · 3D Latent"}</summary>
            <small class="muted">{lang.t(
                "ใช้ Tela 0.5.20 ขึ้นไปแบบทีละงาน เลือกแล้วจะปิดการขยายหลังเรนเดอร์และปิด DWD เมื่อขยายอย่างเดียว ไม่รองรับการล็อกเสียงเฉพาะช่วง",
                "Uses one-shot Tela 0.5.20 or newer. Selection clears pixel upscale and disables DWD for upscale-only. Partial audio locks cannot be combined."
            )}</small>
            <label class="field">{lang.t("โมเดลขยาย Latent", "Latent upscaler")}
                <select onchange={choose(move |file|change(&pick, move |spec|set_file(spec, file)))}>
                    {file_options(&props.models.latent, file, lang.t("ปิด", "Off"), lang)}
                </select>
            </label>
            if props.models.latent.is_empty() {
                <small class="muted">{lang.t("วางโมเดล H3 3D-Conv ใน latent_upscale_models แล้วสแกนใหม่", "Add H3 3D-Conv weights to latent_upscale_models and rescan.")}</small>
            }
            if let Some(current)=active {
                <label class="field">{lang.t("วิธีขยาย", "Method")}
                    <select onchange={choose(move|v|if let Some(mode)=v.parse::<usize>().ok().and_then(|i|LatentMode::ALL.get(i)).copied(){
                        change(&update,move|s|select_mode(s,mode));
                    })}>
                        {for LatentMode::ALL.into_iter().enumerate().map(|(i,mode)|html!{
                            <option value={i.to_string()} selected={current.mode==mode}>{label(mode,lang)}</option>
                        })}
                    </select>
                </label>
                {stages(props,current)}
                {target(props,current)}
            }
        </details>
    }
}

fn update<T: Copy + 'static>(
    edit: &Edit,
    set: fn(&mut LatentUpscaler, Option<T>),
) -> impl Fn(Option<T>) + 'static {
    let edit = edit.clone();
    move |value| {
        change(&edit, move |spec| {
            if let Some(l) = spec.options.latent.as_mut() {
                set(l, value)
            }
        })
    }
}

fn stages(props: &ModelProps, l: &LatentUpscaler) -> Html {
    let lang = props.lang;
    let edit = &props.edit;
    html! {
        <>
            if let Some(total) = l.total_steps() {
                if l.mode==LatentMode::Custom {
                    <div class="pair-fields">
                        {number_field(lang.t("สเต็ปรอบแรก","Stage 1 steps"),"1","99","1",Some(l.stage1.unwrap_or(2)),update(edit,|l,v|l.stage1=v))}
                        {number_field(lang.t("สเต็ปรอบสอง","Stage 2 steps"),"1","99","1",Some(l.stage2.unwrap_or(1)),update(edit,|l,v|l.stage2=v))}
                    </div>
                }
                {number_field(lang.t("จุดแบ่ง Sigma • เว้นว่างเพื่อใช้ค่าอัตโนมัติ","Split sigma • leave blank for auto"),"0.001","0.999","0.001",l.split_sigma,update(edit,|l,v|l.split_sigma=v))}
                <small class="muted">{format!("{} {total} · {}",lang.t("จำนวนสเต็ป", "Steps"),lang.t("ใช้หน้าต่างเดียว คลิปยาวอาจใช้ VRAM สูงมาก", "Single window. Long takes may use significant VRAM."))}</small>
            }
            if l.mode==LatentMode::Refine {
                {number_field(lang.t("ปรับรายละเอียดรอบสอง","Refine denoise"),"0.001","1","0.001",Some(l.denoise.unwrap_or(0.45)),update(edit,|l,v|l.denoise=v))}
            }
        </>
    }
}

fn target(props: &ModelProps, l: &LatentUpscaler) -> Html {
    let lang = props.lang;
    let edit = &props.edit;
    let toggle = edit.clone();
    let exact = l.size.is_some();
    html! {<>
        <label class="toggle-row"><input type="checkbox" checked={exact} onchange={move|e:Event|{
            let checked=e.target_unchecked_into::<HtmlInputElement>().checked();
            change(&toggle,move|s|if let Some(l)=s.options.latent.as_mut(){
                l.scale=None;
                l.size=checked.then_some([s.width.div_ceil(32)*64,s.height.div_ceil(32)*64]);
            });
        }}/>{lang.t("กำหนดขนาดผลลัพธ์เอง • ทีละ 32 พิกเซล","Exact output dimensions • 32-pixel steps")}</label>
        if let Some([w,h])=l.size {
            <div class="pair-fields">
                {number_field(lang.t("กว้าง","Width"),"32","65504","32",Some(w),update(edit,|l,v|if let (Some(size),Some(n))=(&mut l.size,v){size[0]=n}))}
                {number_field(lang.t("สูง","Height"),"32","65504","32",Some(h),update(edit,|l,v|if let (Some(size),Some(n))=(&mut l.size,v){size[1]=n}))}
            </div>
        }else{
            {number_field(lang.t("ตัวคูณขนาด • เว้นว่างเพื่อขยาย ×2 และตัดขอบ","Scale • leave blank for cropped ×2"),"0.01","16","0.01",l.scale,update(edit,|l,v|l.scale=v))}
        }
    </>}
}
