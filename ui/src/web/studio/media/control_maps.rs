// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
use super::*;
use web_sys::HtmlSelectElement;

#[derive(PartialEq, Properties, Clone)]
pub(super) struct MapProps {
    pub edit: Edit,
    pub lang: Lang,
    pub episode: Option<Id>,
    pub series: Option<Id>,
}

#[derive(Clone)]
enum Outcome {
    Guide(Asset),
    Installed,
    Error(String),
}

#[function_component(MapBuilder)]
pub(super) fn map_builder(props: &MapProps) -> Html {
    let lang = props.lang;
    let input = use_state_eq(|| None::<String>);
    let pose = use_state_eq(|| false);
    let threshold = use_state_eq(|| 18_u8);
    let outcome = use_state(|| None::<Outcome>);
    let busy = use_state_eq(|| false);
    let (series, episode) = (props.series, props.episode);
    let choose = {
        let (input, outcome, busy) = (input.clone(), outcome.clone(), busy.clone());
        Callback::from(move |_| {
            if *busy {
                return;
            }
            busy.set(true);
            let (input, outcome, busy) = (input.clone(), outcome.clone(), busy.clone());
            spawn_local(async move {
                let result = async {
                    let files = pick("canvas", None, false).await?;
                    if files.is_empty() {
                        return Ok(None);
                    }
                    let assets = import_media(episode, series, files).await?;
                    Ok(assets.into_iter().next())
                }
                .await;
                match result {
                    Ok(Some(asset)) => {
                        input.set(Some(asset.path));
                        outcome.set(None);
                    }
                    Ok(None) => {}
                    Err(error) => outcome.set(Some(Outcome::Error(error))),
                }
                busy.set(false);
            })
        })
    };
    let choose_map = {
        let (outcome, pose) = (outcome.clone(), pose.clone());
        Callback::from(move |event: Event| {
            pose.set(event.target_unchecked_into::<HtmlSelectElement>().value() == "pose");
            outcome.set(None);
        })
    };
    let process = |install: bool| {
        let (outcome, busy) = (outcome.clone(), busy.clone());
        let source = (*input).clone();
        let map = if *pose {
            json!({"kind":"pose"})
        } else {
            json!({"kind":"edges","threshold":*threshold})
        };
        Callback::from(move |_| {
            if *busy {
                return;
            }
            busy.set(true);
            outcome.set(None);
            let (outcome, busy) = (outcome.clone(), busy.clone());
            let request =
                json!({"request":{"episode":episode,"series":series,"source":source,"map":map}});
            spawn_local(async move {
                let result = if install {
                    invoke::<()>("install_pose_model", json!({}))
                        .await
                        .map(|_| Outcome::Installed)
                } else {
                    invoke::<Asset>("create_control_map", request)
                        .await
                        .map(Outcome::Guide)
                };
                outcome.set(Some(result.unwrap_or_else(Outcome::Error)));
                busy.set(false);
            })
        })
    };
    html! {
        <section class="control-builder" aria-label={lang.t("สร้างภาพควบคุม","Control maps")}>
            <strong>{lang.t("สร้างภาพควบคุม · CPU","Control maps · CPU")}</strong>
            <fieldset disabled={*busy}>
                <div class="join-fields">
                    <select onchange={choose_map} aria-label={lang.t("ชนิดภาพควบคุม","Control type")}>
                        <option value="edges">{lang.t("เส้นขอบ","Edges")}</option>
                        <option value="pose">{lang.t("ท่าทางคนเดียว","Single pose")}</option>
                    </select>
                    <button type="button" onclick={choose}>{lang.t("เลือกภาพหรือคลิป…","Choose image or clip…")}</button>
                </div>
                if let Some(file)=input.as_ref(){
                    <small class="file-name" title={file.clone()}>{leaf(file)}</small>
                }
                if *pose {
                    <small>{lang.t("ใช้ Speech Python พร้อม ONNX Runtime, NumPy และ Pillow ติดตั้งเฉพาะครั้งแรกจาก Xenova บน Hugging Face","Requires Speech Python with ONNX Runtime, NumPy and Pillow. Install once from Xenova on Hugging Face.")}</small>
                    <button type="button" onclick={process(true)}>{lang.t("ติดตั้ง MoveNet · 9.4 MB","Install MoveNet · 9.4 MB")}</button>
                }else{
                    <label>{format!("{} · {}%",lang.t("เกณฑ์ตรวจเส้น","Edge threshold"),*threshold)}
                        <input type="range" min="1" max="100" value={threshold.to_string()} oninput={
                            let (threshold,outcome)=(threshold.clone(),outcome.clone());
                            move|e:InputEvent|{
                                threshold.set(e.target_unchecked_into::<HtmlInputElement>().value_as_number() as u8);
                                outcome.set(None)
                            }
                        }/>
                    </label>
                }
                <button type="button" disabled={input.is_none()} onclick={process(false)}>
                    {lang.t("สร้างและบันทึกในคลังโปรเจ้ค","Build and save to project")}
                </button>
            </fieldset>
            if *busy {<small role="status">{lang.t("กำลังประมวลผล…","Working…")}</small>}
            {match outcome.as_ref(){
                Some(Outcome::Error(message))=>html!{<small class="error-text" role="alert">{message}</small>},
                Some(Outcome::Installed)=>html!{<small role="status">{lang.t("ตรวจไฟล์ MoveNet แล้ว","MoveNet file verified")}</small>},
                Some(Outcome::Guide(asset))=>guide(props,asset),
                None=>Html::default()
            }}
        </section>
    }
}

fn guide(props: &MapProps, asset: &Asset) -> Html {
    let lang = props.lang;
    let edit = props.edit.clone();
    let src = asset_url(&asset.path);
    let control = props.edit.0.options.native.control.as_ref();
    let selected = control.is_some_and(|c| c.source == asset.path);
    let value = asset.path.clone();
    let apply = Callback::from(move |_| {
        let chosen = value.clone();
        change(&edit, move |s| Slot::Control.assign(s, vec![chosen]));
    });
    html! {<>
        if media_type(&asset.path)=="video" {
            <video controls=true muted=true preload="metadata" {src}/>
        }else{
            <img {src} alt={asset.title.clone()}/>
        }
        if control.is_some(){
            <button type="button" disabled={selected} onclick={apply}>
                {if selected {lang.t("ใช้ภาพนี้อยู่","Using this map")}else{lang.t("ใช้กับ ControlNet","Use with ControlNet")}}
            </button>
        }else{
            <small>{lang.t("บันทึกแล้ว เลือกโมเดล ControlNet ด้านบนเพื่อใช้งาน","Saved. Select a ControlNet model above to use this map.")}</small>
        }
    </>}
}
