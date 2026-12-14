// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

mod casting;
mod control_maps;
mod guidance;
mod mask;
mod native;
mod tokens;

use super::{controls::number_field, *};
use crate::web::pickers::{ProjectAssetPicker, file_options, import_media};

#[derive(Properties)]
pub struct MediaProps {
    pub lang: Lang,
    pub edit: Edit,
    pub episode: Option<Id>,
    pub series: Option<Id>,
    pub source: Option<Take>,
    pub models: ModelChoices,
    pub ref_limit: usize,
}

impl PartialEq for MediaProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
enum Slot {
    Reference,
    First,
    Last,
    Input,
    Mask,
    Control,
    ReferenceMask,
    Audio,
}

pub(super) fn media_type(file: &str) -> &'static str {
    let extension = file.rsplit_once('.').map_or("", |(_, ext)| ext);
    match extension.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => "image",
        "mp4" | "mov" | "mkv" | "webm" | "avi" => "video",
        "wav" | "mp3" | "m4a" | "flac" | "ogg" => "audio",
        _ => "",
    }
}

impl Slot {
    fn assign(self, spec: &mut RenderSpec, files: Vec<String>) {
        if matches!(self, Self::Reference) {
            let free = 16_usize.saturating_sub(spec.references.len());
            if files
                .iter()
                .take(free)
                .any(|path| media_type(path) == "video")
            {
                // A keep-mask is tied to one guide. Adding another guide invalidates it.
                spec.options.ref_tokens.mask = None;
                if spec.options.ref_tokens.mode == RefTokenMode::Pcrg {
                    spec.options.ref_tokens = RefTokens::default();
                }
            }
            spec.references.extend(files.into_iter().take(free));
            if spec.options.frame_pins.iter().any(Option::is_some) {
                let count = spec
                    .references
                    .iter()
                    .filter(|path| media_type(path) == "image")
                    .count();
                spec.options.frame_pins.resize(count, None);
            }
            return;
        }
        let value = files.into_iter().next();
        match self {
            Self::First => {
                if guidance::loop_enabled(spec) {
                    spec.last_frame = value.clone();
                }
                spec.first_frame = value;
            }
            Self::Last => spec.last_frame = value,
            Self::Input => {
                spec.output_still = value
                    .as_ref()
                    .is_some_and(|file| media_type(file) == "image")
                    && (spec.mode.is_upscale() || spec.mode.is_canvas_repair());
                if spec.input != value {
                    spec.mask = None;
                }
                spec.input = value;
            }
            Self::Mask => spec.mask = value,
            Self::ReferenceMask => spec.options.ref_tokens.mask = value,
            Self::Control => {
                if let Some(c) = &mut spec.options.native.control {
                    c.source = value.unwrap_or_default();
                }
            }
            Self::Audio => spec.audio_file = value,
            Self::Reference => {}
        }
    }
}

pub(super) struct DropTarget {
    slot: Slot,
    mode: Mode,
    frame_pair: bool,
}

impl DropTarget {
    pub(super) fn choose(mode: Mode, audio: Audio, files: &[String]) -> Option<Self> {
        let mut types = files.iter().map(|file| media_type(file));
        let kind = types.next()?;
        if kind.is_empty() || types.clone().any(str::is_empty) {
            return None;
        }
        let only_images = kind == "image" && types.all(|kind| kind == "image");
        let (slot, mode, frame_pair) = match (mode, kind, files.len()) {
            (_, "audio", 1) if audio == Audio::External => (Slot::Audio, mode, false),
            (Mode::FirstLast, "image", 2) if only_images => (Slot::First, mode, true),
            (Mode::TextVideo, "image", 1) => (Slot::First, Mode::ImageVideo, false),
            (Mode::ImageVideo | Mode::FirstLast, "image", 1) => (Slot::First, mode, false),
            (Mode::EditStill, "image", 1) => (Slot::Input, mode, false),
            (mode, "image" | "video", 1) if mode.is_canvas_repair() || mode.is_upscale() => {
                (Slot::Input, mode, false)
            }
            (Mode::TextVideo, _, _) => (Slot::Reference, Mode::Reference, false),
            (mode, _, _) if accepts_references(mode) && (!mode.is_still() || only_images) => {
                (Slot::Reference, mode, false)
            }
            _ => return None,
        };
        Some(Self {
            slot,
            mode,
            frame_pair,
        })
    }

    pub(super) fn is_reference(&self) -> bool {
        matches!(self.slot, Slot::Reference)
    }

    pub(super) fn assign(self, draft: &mut RenderSpec, files: Vec<String>) {
        if self.mode != draft.mode {
            set_mode(draft, self.mode);
        }
        if self.frame_pair {
            let mut files = files.into_iter();
            draft.first_frame = files.next();
            draft.last_frame = files.next();
        } else {
            self.slot.assign(draft, files);
        }
    }
}

pub(super) fn accepts_references(mode: Mode) -> bool {
    matches!(
        mode,
        Mode::Reference
            | Mode::TalkingImage
            | Mode::CharacterSwap
            | Mode::LongVideo
            | Mode::Remake
            | Mode::Still
            | Mode::EditStill
    )
}

fn can_choose_audio(spec: &RenderSpec) -> bool {
    !spec.still_output() && !spec.mode.is_canvas_repair() && !spec.mode.is_upscale()
}

pub(super) fn needs_panel(spec: &RenderSpec) -> bool {
    accepts_references(spec.mode)
        || can_choose_audio(spec)
        || spec.mode.is_canvas_repair()
        || spec.mode.is_upscale()
}

#[function_component(MediaPanel)]
pub fn media_panel(props: &MediaProps) -> Html {
    let lang = props.lang;
    let busy = use_state(|| false);
    let status = use_state(String::new);
    let picked_mod = use_state(String::new);
    let canvas = use_state(|| None::<(String, String)>);
    let module_name = use_state(String::new);
    let custom_refmod = use_state(Vec::<String>::new);
    let spec = &props.edit.0;
    let mode = spec.mode;
    let references = accepts_references(mode);
    let audio_controls = can_choose_audio(spec);
    let model_refmods = props
        .models
        .refmods
        .iter()
        .chain(custom_refmod.iter())
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let choose = |slot: Slot, kind: &'static str| {
        let (edit, busy, status) = (props.edit.clone(), busy.clone(), status.clone());
        let (episode, series) = (props.episode, props.series);
        let multi = matches!(slot, Slot::Reference);
        let limit = 16_usize.saturating_sub(props.ref_limit);
        Callback::from(move |_| {
            let (edit, busy, status) = (edit.clone(), busy.clone(), status.clone());
            busy.set(true);
            status.set(String::new());
            spawn_local(async move {
                let result = async {
                    let files = pick(kind, None, multi).await?;
                    if multi && files.len() > limit {
                        return Err(format!(
                            "{} {limit}",
                            lang.t(
                                "จำนวนไฟล์ที่เพิ่มได้จากทั้งหมด 16 ไฟล์",
                                "Remaining reference slots out of 16:"
                            )
                        ));
                    }
                    if files.is_empty() {
                        return Ok(None);
                    }
                    import_media(episode, series, files).await.map(Some)
                }
                .await;
                match result {
                    Ok(Some(assets)) => change(&edit, move |spec| {
                        slot.assign(spec, assets.into_iter().map(|asset| asset.path).collect())
                    }),
                    Ok(None) => {}
                    Err(error) => status.set(error),
                }
                busy.set(false);
            });
        })
    };
    let field = |slot: Slot, kind, label: &'static str, value: Option<&String>| {
        let edit = props.edit.clone();
        html! {
            <div class="media-field">
                <strong>{label}</strong>
                <div class="join-fields">
                    <span class="file-name" title={value.cloned()}>{value.map_or(lang.t("ยังไม่ได้เลือก", "No file selected"),|file|leaf(file))}</span>
                    <button type="button" disabled={*busy} aria-label={format!("{} · {label}", lang.t("เลือกไฟล์", "Choose file"))}
                        onclick={choose(slot,kind)}>{lang.t("เลือกไฟล์…", "Choose file…")}</button>
                    if value.is_some() {
                        <button type="button" class="icon-button" aria-label={format!("{} · {label}", lang.t("ลบไฟล์", "Remove file"))}
                            onclick={move |_|change(&edit,move|s|slot.assign(s,Vec::new()))}>{"×"}</button>
                    }
                </div>
            </div>
        }
    };
    let pick_from_film = |slot: Slot, image_only: bool, attached: Vec<String>, disabled: bool| {
        let edit = props.edit.clone();
        let destination = match slot {
            Slot::First => Some(lang.t("เฟรมแรก", "Opening image")),
            Slot::Last => Some(lang.t("เฟรมท้าย", "Closing image")),
            _ => None,
        };
        props.series.map_or_else(Html::default, |series| {
            html! {
                <ProjectAssetPicker {series} {lang} {attached} {image_only} {disabled} {destination}
                    onpick={Callback::from(move |path: String| {
                        change(&edit, move |spec| slot.assign(spec, vec![path]));
                    })}/>
            }
        })
    };
    let add_module = {
        let edit = props.edit.clone();
        let name = (*picked_mod).clone();
        let picked = picked_mod.clone();
        move |_| {
            if !name.is_empty() {
                let file = name.clone();
                change(&edit, move |s| {
                    s.options.refmods.push(RefMod {
                        file,
                        strength: 1.0,
                        copies: 1,
                    })
                });
                picked.set(String::new());
            }
        }
    };
    let build_module = {
        let (busy, status, custom_refmod) = (busy.clone(), status.clone(), custom_refmod.clone());
        let episode = props.episode;
        let references = spec.references.clone();
        let name = (*module_name).clone();
        move |_| {
            let (busy, status, custom_refmod) =
                (busy.clone(), status.clone(), custom_refmod.clone());
            let args = json!({"episode":episode,"references":references,"name":name});
            busy.set(true);
            status.set(
                lang.t("กำลังสร้าง RefMod ด้วย Tela…", "Tela is building your RefMod…")
                    .into(),
            );
            spawn_local(async move {
                match invoke::<String>("create_refmod", args).await {
                    Ok(file) => {
                        let mut files = (*custom_refmod).clone();
                        files.push(file.clone());
                        custom_refmod.set(files);
                        status.set(format!("{} {file}", lang.t("สร้างไฟล์แล้ว", "File created:")));
                    }
                    Err(error) => status.set(error),
                }
                busy.set(false);
            });
        }
    };
    let use_take = {
        let edit = props.edit.clone();
        let source = props.source.as_ref().map(|take| take.artifact.clone());
        move |_| {
            if let Some(source) = source.clone() {
                change(&edit, move |s| Slot::Input.assign(s, vec![source]));
            }
        }
    };
    let draw = {
        let input = spec.input.clone();
        let (canvas, busy, status) = (canvas.clone(), busy.clone(), status.clone());
        let episode = props.episode;
        move |_| {
            if let Some(input) = input.clone() {
                let (canvas, busy, status) = (canvas.clone(), busy.clone(), status.clone());
                busy.set(true);
                spawn_local(async move {
                    match invoke::<String>(
                        "prepare_mask_canvas",
                        json!({"episode":episode,"file":input}),
                    )
                    .await
                    {
                        Ok(preview) => canvas.set(Some((input, preview))),
                        Err(error) => status.set(error),
                    }
                    busy.set(false);
                });
            }
        }
    };
    let save_mask = {
        let edit = props.edit.clone();
        let canvas = canvas.clone();
        Callback::from(move |file: String| {
            change(&edit, move |s| s.mask = Some(file));
            canvas.set(None);
        })
    };
    let keyframes = matches!(mode, Mode::ImageVideo | Mode::FirstLast | Mode::LongVideo);
    let mut counters = [0; 3];
    html! {
        <section class="panel studio-panel">
            <h3>{if references || keyframes || mode.is_canvas_repair() || mode.is_upscale() {
                lang.t("ไฟล์ที่ใช้สร้างงาน", "Source and reference files")
            } else {
                lang.t("เสียง", "Audio")
            }}</h3>
            if !mode.is_upscale() {
                <details class="sub-panel">
                    <summary>{"Tela 0.5.20 · ControlNet / Dials / Cache"}</summary>
                    {native::fields(props)}
                    if matches!(mode,Mode::TextVideo|Mode::ImageVideo|Mode::FirstLast|Mode::Reference) {
                        <control_maps::MapBuilder key={format!("{:?}-{:?}",props.series,props.episode)}
                            edit={props.edit.clone()} series={props.series} episode={props.episode} {lang}/>
                    }
                    if let Some(control)=&spec.options.native.control {
                        {field(Slot::Control,"canvas",lang.t("ภาพหรือคลิปควบคุม • ท่าทาง ความลึก หรือเส้นขอบ","Pose, depth or edge image/video"),(!control.source.is_empty()).then_some(&control.source))}
                    }
                </details>
            }
            if keyframes {
                {field(Slot::First,"image",lang.t("เฟรมแรก", "Opening image"),spec.first_frame.as_ref())}
                {pick_from_film(Slot::First, true, spec.first_frame.iter().cloned().collect(), *busy)}
                if mode!=Mode::ImageVideo && !guidance::loop_enabled(spec) {
                    {field(Slot::Last,"image",lang.t("เฟรมท้าย", "Closing image"),spec.last_frame.as_ref())}
                    {pick_from_film(Slot::Last, true, spec.last_frame.iter().cloned().collect(), *busy)}
                }
                if mode==Mode::FirstLast {
                    {guidance::loop_switch(&props.edit, lang)}
                }
            }
            if references {
                <div class="toolbar compact">
                    <button type="button" disabled={*busy || props.ref_limit>=16} onclick={choose(Slot::Reference,"image")}>{lang.t("+ ภาพ", "Add images")}</button>
                    if !mode.is_still() {
                        <button type="button" disabled={*busy || props.ref_limit>=16} onclick={choose(Slot::Reference,"video")}>{lang.t("+ วิดีโอ", "Add videos")}</button>
                        <button type="button" disabled={*busy || props.ref_limit>=16} onclick={choose(Slot::Reference,"audio")}>{lang.t("+ เสียง", "Add audio")}</button>
                    }
                </div>
                {pick_from_film(Slot::Reference, mode.is_still(), spec.references.clone(), *busy || props.ref_limit>=16)}
                if matches!(mode,Mode::Reference|Mode::CharacterSwap|Mode::Remake) {
                    <casting::GuideImport edit={props.edit.clone()} episode={props.episode} {lang}/>
                }
                if mode==Mode::CharacterSwap {
                    <casting::CastPanel key={spec.references.join("\n")} edit={props.edit.clone()} episode={props.episode} {lang}/>
                }
                {for spec.references.iter().enumerate().map(|(index,file)| {
                    let kind=media_type(file);
                    let (counter,label)=match kind {"video"=>(1,"Video"),"audio"=>(2,"Audio"),_=>(0,"Picture")};
                    let image_index=counters[0];
                    counters[counter]+=1;
                    let token=format!("<{label} {}>",counters[counter]);
                    let token_to_insert=token.clone();
                    let token_edit=props.edit.clone();
                    let remove=props.edit.clone();
                    let window=props.edit.clone();
                    let pin=props.edit.clone();
                    let pin_value=spec.options.frame_pins.get(image_index).copied().flatten();
                    let show_pin=kind=="image" && !spec.still_output() && mode!=Mode::TalkingImage;
                    html!{<div class="ref-row">
                        <div class="file-row">
                            <div><button type="button" class="ref-token" title={lang.t("เพิ่มโทเคนลงพรอมต์", "Insert reference in prompt")} onclick={move |_|{
                                let token=token_to_insert.clone();
                                change(&token_edit,move|s|{s.prompt.push(' ');s.prompt.push_str(&token);});
                            }}>{token}</button><small title={file.clone()}>{leaf(file)}</small></div>
                            <button type="button" aria-label={lang.t("นำเรฟออก", "Remove reference")} class="icon-button" onclick={move |_|change(&remove,move|s|{
                                s.references.remove(index);
                                s.options.guidance.remove_reference(index);
                                if kind=="video"{s.options.ref_tokens = Default::default();}
                                if index<s.options.ref_windows.len(){s.options.ref_windows.remove(index);}
                                if kind=="image" && image_index<s.options.frame_pins.len(){s.options.frame_pins.remove(image_index);}
                                if s.options.frame_pins.iter().all(Option::is_none){s.options.frame_pins.clear();}
                            })}>{"×"}</button>
                        </div>
                        if kind=="image" && is_windows_path(file) {
                            <img class="ref-thumb" alt="" src={asset_url(file)}/>
                        }
                        if matches!(kind, "image" | "video") {
                            {guidance::reference_fields(&props.edit, lang, index, kind=="image", kind=="image" && pin_value.is_some())}
                        }
                        if mode==Mode::LongVideo && kind!="audio" {
                            <label class="field">{lang.t("ใช้ที่ Window (0,2 หรือ 0-2)", "Use in windows (0,2 or 0-2)")}
                                <input value={spec.options.ref_windows.get(index).and_then(Option::as_deref).unwrap_or("").to_owned()}
                                    placeholder={lang.t("ทุกช่วง", "All windows")} oninput={input_text(move|value|change(&window,move|s|{
                                        s.options.ref_windows.resize(s.references.len(),None);
                                        s.options.ref_windows[index]=(!value.trim().is_empty()).then(||value.trim().to_owned());
                                    }))}/>
                            </label>
                        }
                        if show_pin && !spec.options.guidance.references.get(index).is_some_and(|r|r.prompt_only) {
                            {number_field(lang.t("ปักที่เฟรม", "Pin to frame"),"0","1445","1",pin_value,move|value|change(&pin,move|s|{
                                let count=s.references.iter().filter(|file|media_type(file)=="image").count();
                                s.options.frame_pins.resize(count,None);
                                s.options.frame_pins[image_index]=value;
                                if s.options.frame_pins.iter().all(Option::is_none){s.options.frame_pins.clear();}
                            }))}
                        }
                    </div>}
                })}
                if !spec.still_output() && (mode == Mode::Remake || !spec.options.frame_pins.is_empty()) {
                    {number_field("Keyframe Until","0","1","0.05",spec.options.keyframe_until,{
                        let edit=props.edit.clone();move|value|change(&edit,move|s|s.options.keyframe_until=value)
                    })}
                }
                {tokens::selector(props)}
                if spec.options.ref_tokens.mode!=RefTokenMode::Full && spec.references.iter().filter(|f|media_type(f)=="video").count()==1 {
                    {field(Slot::ReferenceMask,"mask",lang.t("มาสก์รักษาพื้นที่ในวิดีโออ้างอิง", "Reference video keep-mask"),spec.options.ref_tokens.mask.as_ref())}
                }
                <details class="sub-panel">
                    <summary>{format!("RefMod · {}",spec.options.refmods.len())}</summary>
                    <div class="join-fields">
                        <select aria-label={lang.t("เลือก RefMod", "Choose a RefMod")} onchange={let p=picked_mod.clone();move|e:Event|
                            p.set(e.target_unchecked_into::<HtmlSelectElement>().value())}>
                            {file_options(&model_refmods.into_iter().collect::<Vec<_>>(),&picked_mod,lang.t("เลือก RefMod", "Choose a RefMod"),lang)}
                        </select>
                        <button type="button" disabled={picked_mod.is_empty() || spec.options.refmods.len()>=8}
                            onclick={add_module}>{lang.t("เพิ่ม", "Add")}</button>
                    </div>
                    {for spec.options.refmods.iter().enumerate().map(|(index,entry)|{
                        let remove=props.edit.clone();let strength=props.edit.clone();let copies=props.edit.clone();
                        html!{<div class="option-row">
                            <div class="file-row"><span title={entry.file.clone()}>{&entry.file}</span>
                                <button type="button" aria-label={lang.t("นำ RefMod ออก", "Remove RefMod")} onclick={move |_|change(&remove,move|s|{s.options.refmods.remove(index);})}>{"×"}</button>
                            </div>
                            <div class="pair-fields">
                                {number_field(lang.t("ความแรง", "Strength"),"0","1","0.05",Some(entry.strength),move|v|if let Some(v)=v{
                                    change(&strength,move|s|s.options.refmods[index].strength=v);
                                })}
                                {number_field(lang.t("จำนวน", "Copies"),"1","10","1",Some(entry.copies),move|v|if let Some(v)=v{
                                    change(&copies,move|s|s.options.refmods[index].copies=v);
                                })}
                            </div>
                        </div>}
                    })}
                    <div class="join-fields">
                        <input aria-label={lang.t("ชื่อ RefMod ใหม่", "New RefMod name")} placeholder={lang.t("ชื่อไฟล์ใหม่ a-z / 0-9", "File name using a–z or 0–9")} maxlength="64"
                            value={(*module_name).clone()} oninput={let name=module_name.clone();input_text(move|value|name.set(value))}/>
                        <button type="button" disabled={*busy || module_name.is_empty() || spec.references.is_empty()}
                            onclick={build_module}>{lang.t("สร้างจากเรฟ", "Build from references")}</button>
                    </div>
                </details>
            }
            if audio_controls && mode != Mode::TalkingImage {
                <label class="field">{lang.t("เลือกเสียงของวิดีโอ", "Video audio")}
                    <select onchange={let edit=props.edit.clone();move |event:Event| {
                        let value = event.target_unchecked_into::<HtmlSelectElement>().value();
                        if let Ok(audio) = serde_json::from_value(Value::String(value)) {
                            change(&edit,move |s| {
                                if s.audio != audio {
                                    s.options.guidance.audio_lock = None;
                                }
                                s.audio=audio;
                            });
                        }
                    }}>
                        {for [
                            (Audio::Silent,lang.t("ปิดเสียง", "No audio")),
                            (Audio::Generate,lang.t("สร้างเสียงพร้อมภาพ", "Generate audio")),
                            (Audio::Guide,lang.t("ใช้เสียงจากไฟล์อ้างอิง", "Use reference audio")),
                            (Audio::External,lang.t("เลือกไฟล์เสียงเอง", "Use an audio file")),
                        ].into_iter().filter(|(audio,_)| *audio!=Audio::Guide || references).map(|(audio,label)|html!{
                            <option value={views::enum_value(audio)} selected={audio==spec.audio}>{label}</option>
                        })}
                    </select>
                </label>
            }
            if spec.audio == Audio::External { {field(Slot::Audio,"audio",lang.t("ไฟล์เสียง", "Audio file"),spec.audio_file.as_ref())} }
            if audio_controls && matches!(spec.audio, Audio::Guide | Audio::External) {
                {guidance::audio_fields(&props.edit, lang)}
            }
            if mode.is_canvas_repair() || mode.is_upscale() || mode==Mode::EditStill {
                {field(Slot::Input,if mode==Mode::EditStill {"image"} else {"canvas"},lang.t("ต้นฉบับ", "Source file"),spec.input.as_ref())}
                <button type="button" disabled={props.source.is_none() || (mode==Mode::EditStill && props.source.as_ref().is_some_and(|take|take.duration>0.0))}
                    onclick={use_take}>{lang.t("ใช้เทคที่แสดงเป็นต้นฉบับ", "Use the previewed take as the source")}</button>
            }
            if mode.is_canvas_repair() {
                {field(Slot::Mask,"mask",lang.t("มาสก์", "Mask file"),spec.mask.as_ref())}
                <button type="button" disabled={spec.input.is_none() || *busy} onclick={draw}>{lang.t("วาดมาสก์บนจอ…", "Paint the area to repair…")}</button>
                {number_field("Denoise","0","1","0.05",spec.options.mask.denoise,{
                    let edit=props.edit.clone(); move |value|change(&edit,move|s|s.options.mask.denoise=value)
                })}
                <div class="pair-fields">
                    {number_field(lang.t("ขยายมาสก์ (px)", "Grow mask (px)"),"0","256","1",Some(spec.options.mask.grow),{
                        let edit=props.edit.clone(); move |value|change(&edit,move|s|s.options.mask.grow=value.unwrap_or(0))
                    })}
                    {number_field(lang.t("เกลี่ยขอบ (px)", "Soften edges (px)"),"0","256","1",Some(spec.options.mask.feather),{
                        let edit=props.edit.clone(); move |value|change(&edit,move|s|s.options.mask.feather=value.unwrap_or(0))
                    })}
                </div>
                <label class="toggle-row"><input type="checkbox" checked={spec.options.mask.invert}
                    onchange={let edit=props.edit.clone();move |e:Event|{
                        let invert=e.target_unchecked_into::<HtmlInputElement>().checked();
                        change(&edit,move|s|s.options.mask.invert=invert);
                    }}/>{lang.t("กลับขาว–ดำ", "Invert black and white")}</label>
                if let Some((input,preview)) = canvas.as_ref().filter(|(input,_)|Some(input)==spec.input.as_ref()) {
                    <mask::MaskEditor {lang} key={preview.clone()} episode={props.episode} input={input.clone()}
                        preview={preview.clone()} save={save_mask}
                        close={let canvas=canvas.clone();Callback::from(move |_|canvas.set(None))}/>
                }
            }
            if !status.is_empty() { <small class="muted" role="status">{&*status}</small> }
        </section>
    }
}

// Browser builds use the Windows host's paths, not WASM's Unix path rules.
fn is_windows_path(file: &str) -> bool {
    file.as_bytes().get(1) == Some(&b':') || file.starts_with("\\\\")
}
