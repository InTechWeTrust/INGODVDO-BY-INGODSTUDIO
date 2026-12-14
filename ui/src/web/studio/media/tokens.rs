// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;

pub(super) fn selector(props: &MediaProps) -> Html {
    let edit = &props.edit;
    let lang = props.lang;
    let o = &edit.0.options.ref_tokens;
    let active = o.mode != RefTokenMode::Full;
    let videos = edit
        .0
        .references
        .iter()
        .enumerate()
        .filter(|(_, f)| media_type(f) == "video");
    let has_guide = videos.clone().any(|(i, _)| {
        !edit
            .0
            .options
            .guidance
            .references
            .get(i)
            .is_some_and(|r| r.prompt_only)
    });
    if !active && !has_guide {
        return Html::default();
    }
    let single = videos.count() == 1
        && edit.0.mode != Mode::Remake
        && edit.0.options.native.control.is_none();
    let select = edit.clone();
    let switch = move |e: Event| {
        let value = e.target_unchecked_into::<HtmlSelectElement>().value();
        let mode = match value.as_str() {
            "codec" => RefTokenMode::Codec,
            "pcrg" => RefTokenMode::Pcrg,
            _ => RefTokenMode::Full,
        };
        change(&select, move |s| {
            s.options.ref_tokens = RefTokens {
                mode,
                ..Default::default()
            };
            if mode != RefTokenMode::Full {
                s.options.warm = false;
            }
        });
    };
    let drop_edit = edit.clone();
    let sigma_edit = edit.clone();
    html! {
        <details class="sub-panel" open={active}>
            <summary>{lang.t("ลดโทเคนของเรฟ","Reference token reduction")}</summary>
            <label class="field">{lang.t("วิธีประมวลผล","Method")}
                <select onchange={switch}>
                    <option value="full" selected={!active}>{lang.t("Full • ใช้ทั้งหมด","Full • keep all")}</option>
                    <option value="codec" selected={o.mode==RefTokenMode::Codec}>{"CodecOPSD"}</option>
                    <option value="pcrg" disabled={!single} selected={o.mode==RefTokenMode::Pcrg}>{"PCRG"}</option>
                </select>
            </label>
            if active {
                <small class="muted">{lang.t("เว้นช่องจำนวนเฟรมต่อหน้าต่างว่างไว้เพื่อสร้างทั้งคลิปในรอบเดียว คลิปยาวอาจใช้ VRAM สูง", "Leave the window size blank for a single pass. Long videos may use more VRAM.")}</small>
                if !o.threshold {
                    {number_field(lang.t("สัดส่วนที่ลด","Drop ratio"),"0.001","0.999","0.001",Some(o.drop.unwrap_or(0.7)),move |v|change(&drop_edit,move |s|s.options.ref_tokens.drop=v))}
                }
                if o.mode==RefTokenMode::Codec {
                    {codec(props)}
                }else{
                    <small>{lang.t("PCRG ต้องใช้วิดีโออ้างอิงหนึ่งไฟล์และปิดโหมดเรฟเฉพาะพรอมต์","PCRG needs one video reference with prompt-only turned off.")}</small>
                    {number_field("PCRG sigma","0","1","0.001",Some(o.sigma.unwrap_or(0.4)),move |v|change(&sigma_edit,move |s|s.options.ref_tokens.sigma=v))}
                }
            }
        </details>
    }
}

fn codec(props: &MediaProps) -> Html {
    let o = &props.edit.0.options;
    let lang = props.lang;
    let lora = props
        .models
        .loras
        .iter()
        .find(|f| f.to_ascii_lowercase().contains("codecopsd"))
        .cloned();
    let exists = o.loras.iter().any(|item| {
        item.merge == Some(LoraMerge::Reference)
            && item.file.to_ascii_lowercase().contains("codecopsd")
    });
    let add = props.edit.clone();
    let threshold = props.edit.clone();
    let vlm = props.edit.clone();
    html! {
        <>
            <small>{lang.t("ต้องใช้ Tela ที่รองรับ codec_gazer และ LoRA CodecOPSD แบบ ref","Requires a codec_gazer build of Tela and a CodecOPSD LoRA in ref mode.")}</small>
            if !exists {
                if let Some(file)=lora {
                    <button type="button" disabled={o.loras.len()+props.edit.0.loras.len()>=8} onclick={move |_| {
                        let file=file.clone();
                        change(&add,move |s|{
                            s.options.no_lora=false;
                            if let Some(current)=s.options.loras.iter_mut().find(|entry|entry.file==file) {
                                current.merge=Some(LoraMerge::Reference);
                            } else {
                                s.options.loras.push(Lora{file,strength:1.0,merge:Some(LoraMerge::Reference)});
                            }
                        });
                    }}>{lang.t("ใช้ LoRA CodecOPSD แบบ ref","Use CodecOPSD reference LoRA")}</button>
                }else{
                    <small class="error-text">{lang.t("ไม่พบ CodecOPSD ใน loras","No CodecOPSD file in loras")}</small>
                }
            }
            <label class="toggle-row"><input type="checkbox" checked={o.ref_tokens.threshold}
                onchange={move|e:Event|{
                    let enabled=e.target_unchecked_into::<HtmlInputElement>().checked();
                    change(&threshold,move|s|{s.options.ref_tokens.threshold=enabled;s.options.ref_tokens.drop=None;});
                }}/>{lang.t("กำหนดเกณฑ์อัตโนมัติ","Automatic threshold")}</label>
            <label class="toggle-row"><input type="checkbox" checked={o.ref_tokens.vlm_drop.unwrap_or(true)}
                onchange={move|e:Event|{
                    let enabled=e.target_unchecked_into::<HtmlInputElement>().checked();
                    change(&vlm,move|s|s.options.ref_tokens.vlm_drop=Some(enabled));
                }}/>{lang.t("ลดโทเคนใน VLM ด้วย","Reduce VLM tokens too")}</label>
        </>
    }
}
