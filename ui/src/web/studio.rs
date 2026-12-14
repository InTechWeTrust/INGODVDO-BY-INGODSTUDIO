// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

mod controls;
pub(super) mod draft;
mod drop_files;
mod media;

use draft::{PROCESS, STILL, VIDEO, input_issue, mode_guide, mode_name, set_mode};
use drop_files::use_file_drop;

use super::{
    i18n::Lang,
    pickers::{leaf, pick, use_models},
    *,
};
use web_sys::{Element, HtmlInputElement, HtmlTextAreaElement};

#[derive(PartialEq)]
pub(super) struct Draft(RenderSpec);

impl Reducible for Draft {
    type Action = Box<dyn FnOnce(&mut RenderSpec)>;

    fn reduce(self: Rc<Self>, update: Self::Action) -> Rc<Self> {
        let mut spec = self.0.clone();
        update(&mut spec);
        Rc::new(Self(spec))
    }
}

type Edit = UseReducerHandle<Draft>;

fn change(edit: &Edit, update: impl FnOnce(&mut RenderSpec) + 'static) {
    edit.dispatch(Box::new(update));
}

#[derive(Clone, Properties)]
pub struct StudioProps {
    pub lang: Lang,
    #[prop_or_default]
    pub episode: Option<Id>,
    #[prop_or_default]
    pub series: Option<Id>,
    pub settings: Settings,
    #[prop_or_default]
    pub film_size: Option<(u16, u16)>,
    pub status: Option<RuntimeStatus>,
    pub visible: bool,
    pub settings_page: Callback<MouseEvent>,
    pub fire: Fire,
    pub model_epoch: u64,
    pub models_changed: Callback<()>,
}

impl PartialEq for StudioProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[function_component(Studio)]
pub fn studio(props: &StudioProps) -> Html {
    // Start a fresh draft whenever the film workspace switches to a different episode.
    html! { <StudioWork key={format!("{:?}:{:?}", props.series, props.episode)} ..props.clone() /> }
}

#[function_component(StudioWork)]
fn studio_work(props: &StudioProps) -> Html {
    let lang = props.lang;
    let episode = props.episode;
    let default_size = props.film_size;
    let edit = use_reducer(move || {
        let (width, height) = default_size.unwrap_or_else(|| Aspect::Wide.render_size());
        Draft(RenderSpec {
            seconds: 15,
            width,
            height,
            ..RenderSpec::default()
        })
    });
    let focus = use_state(|| None::<Id>);
    let jobs = use_state(Vec::<StudioJob>::new);
    let log = use_state(RenderLog::default);
    let notice = use_state(String::new);
    let submitting = use_state(|| false);
    let submit_pending = use_mut_ref(|| false);
    let revision = use_state(|| 0_u64);
    let fit = use_state(|| false);
    let stage = use_node_ref();
    let grid = use_node_ref();
    crate::web::fill::use_fill(&grid);
    let qc_player = use_node_ref();
    let (models, models_error) = use_models(props.settings.model_dir(ModelKind::Diffusion).to_string_lossy().into_owned(), props.model_epoch);
    let library = use_state(|| false);
    // The one part open under the prompt: 0 files, 1 advanced, 2 presets and models.
    let part = use_state_eq(|| None::<u8>);
    let presets = use_state(Vec::<StudioPreset>::new);

    {
        let jobs = jobs.clone();
        use_effect_with(
            (props.visible, episode, *revision),
            move |&(visible, episode, _)| {
                let active = Rc::new(Cell::new(visible));
                let load = {
                    let active = active.clone();
                    move || {
                        let active = active.clone();
                        let jobs = jobs.clone();
                        spawn_local(async move {
                            if let Ok(entries) =
                                invoke("studio_recent", json!({"episode":episode})).await
                                && active.get()
                            {
                                jobs.set(entries);
                            }
                        });
                    }
                };
                let interval = visible.then(|| {
                    load();
                    Interval::new(1600, load)
                });
                move || {
                    active.set(false);
                    drop(interval);
                }
            },
        );
    }
    {
        let presets = presets.clone();
        use_effect_with((props.visible, *revision), move |(visible, _)| {
            if *visible {
                spawn_local(async move {
                    if let Ok(list) = invoke("studio_presets", json!({})).await {
                        presets.set(list);
                    }
                });
            }
        });
    }
    let displayed = focus
        .and_then(|id| jobs.iter().find(|job| job.job.id == id))
        .or_else(|| {
            jobs.iter()
                .find(|job| matches!(job.job.state.as_str(), "running" | "cancel_requested"))
        })
        .or_else(|| jobs.first());
    let live_job = displayed
        .filter(|entry| entry.job.spec.options.live_preview && entry.job.state == "running");
    let live_frame = log.live_preview.as_ref().filter(|(id, attempt, _)| {
        live_job.is_some_and(|entry| entry.job.id == *id && entry.job.attempt == *attempt)
    });
    let file_job = displayed.and_then(|entry| entry.take.as_ref()).or_else(|| {
        (focus.is_none() && live_job.is_none())
            .then(|| jobs.iter().find_map(|entry| entry.take.as_ref()))
            .flatten()
    });
    {
        let log = log.clone();
        use_effect_with(
            (props.visible, displayed.map(|entry| entry.job.id)),
            move |&(visible, job)| {
                log.set(RenderLog::default());
                let active = Rc::new(Cell::new(visible));
                let interval = job.filter(|_| visible).map(|job| {
                    let current = active.clone();
                    let load = move || {
                        let log = log.clone();
                        let current = current.clone();
                        spawn_local(async move {
                            if let Ok(data) = invoke("render_log", json!({"job":job})).await
                                && current.get()
                            {
                                log.set(data);
                            }
                        });
                    };
                    load();
                    Interval::new(1300, load)
                });
                move || {
                    active.set(false);
                    drop(interval);
                }
            },
        );
    }

    let refresh = {
        let revision = revision.clone();
        Callback::from(move |_| revision.set((*revision).wrapping_add(1)))
    };
    let render = {
        let submit_pending = submit_pending.clone();
        let (edit, notice, submitting, revision, focus) = (
            edit.clone(),
            notice.clone(),
            submitting.clone(),
            revision.clone(),
            focus.clone(),
        );
        move |event: SubmitEvent| {
            event.prevent_default();
            if *submit_pending.borrow() {
                return;
            }
            if let Some(issue) = input_issue(lang, &edit.0) {
                notice.set(issue.into());
                return;
            }
            let (notice, submitting, revision, focus) = (
                notice.clone(),
                submitting.clone(),
                revision.clone(),
                focus.clone(),
            );
            let form: HtmlFormElement = event.target_unchecked_into();
            let title = FormData::new_with_form(&form)
                .ok()
                .and_then(|form| optional(&form, "studio_title"));
            let mut spec = edit.0.clone();
            if spec.audio != Audio::External {
                spec.audio_file = None;
            }
            if spec.mode.is_upscale() {
                spec.options = spec.options.standalone();
                spec.references.clear();
                spec.loras.clear();
            }
            *submit_pending.borrow_mut() = true;
            submitting.set(true);
            let submit_pending = submit_pending.clone();
            spawn_local(async move {
                match invoke::<Id>(
                    "studio_submit",
                    json!({"episode":episode,"title":title,"spec":spec}),
                )
                .await
                {
                    Ok(id) => {
                        focus.set(Some(id));
                        revision.set((*revision).wrapping_add(1));
                        notice.set(format!("{} #{id}", lang.t("เข้าคิวแล้ว งาน", "Queued job")));
                    }
                    Err(error) => notice.set(error),
                }
                *submit_pending.borrow_mut() = false;
                submitting.set(false);
            });
        }
    };
    let fullscreen = {
        let stage = stage.clone();
        move |_| {
            if let Some(stage) = stage.cast::<Element>() {
                let _ = stage.request_fullscreen();
            }
        }
    };
    let release_vram = {
        let notice = notice.clone();
        move |_| {
            let notice = notice.clone();
            spawn_local(async move {
                match invoke::<usize>("free_tela_vram", json!({})).await {
                    Ok(0) => notice.set(
                        lang.t(
                            "ไม่มีโมเดล Tela ค้างในหน่วยความจำ",
                            "No Tela models are being kept in memory.",
                        )
                        .into(),
                    ),
                    Ok(n) => notice.set(format!(
                        "{} ({n})",
                        lang.t("คืนหน่วยความจำการ์ดจอแล้ว", "Released GPU memory")
                    )),
                    Err(error) => notice.set(error),
                }
            });
        }
    };
    let load_file = {
        let (edit, notice) = (edit.clone(), notice.clone());
        Callback::from(move |_| {
            let (edit, notice) = (edit.clone(), notice.clone());
            spawn_local(async move {
                let loaded = async {
                    let Some(file) = pick("project", None, false).await?.into_iter().next() else {
                        return Ok(None);
                    };
                    invoke::<RenderSpec>("read_render_file", json!({"file":file}))
                        .await
                        .map(Some)
                }
                .await;
                match loaded {
                    Ok(Some(spec)) => {
                        change(&edit, move |draft| *draft = spec);
                        notice.set(lang.t("โหลดชุดตั้งค่าแล้ว", "Render settings loaded.").into());
                    }
                    Ok(None) => {}
                    Err(error) => notice.set(error),
                }
            });
        })
    };

    let spec = &edit.0;
    let mode = spec.mode;
    use_file_drop(props.visible, episode, &edit, &notice, lang);
    let mode_group = if mode.is_still() {
        STILL
    } else if mode.is_canvas_repair() || mode.is_upscale() {
        PROCESS
    } else {
        VIDEO
    };
    let runtime_ready = props
        .status
        .as_ref()
        .is_some_and(|status| status.tela_ready && status.model_root_ready && status.media_ready);
    let model_problem = props
        .status
        .as_ref()
        .and_then(|status| {
            status
                .model_errors
                .iter()
                .find(|(missing, _)| *missing == mode)
        })
        .filter(|_| {
            spec.options.model.is_none()
                && spec.options.text_encoder.is_none()
                && spec.options.dwd_adapter.is_none()
                && spec.options.upscaler.is_none()
        });
    let dry_plan = {
        let notice = notice.clone();
        let spec = spec.clone();
        let total = props
            .status
            .as_ref()
            .and_then(|r| r.devices.iter().find(|d| d.enabled))
            .map_or(0, |d| d.total_mib);
        Callback::from(move |_| {
            let notice = notice.clone();
            let args = json!({"spec":spec,"totalMib":total});
            spawn_local(async move {
                let result = invoke::<serde_json::Value>("plan_render", args).await;
                let text = match result {
                    Ok(v) => format!(
                        "{} · Tela {} · VRAM {} / RAM {} GiB · ×{} · {}",
                        lang.t("ตรวจพารามิเตอร์ผ่าน", "Settings valid"),
                        v["version"].as_str().unwrap_or("—"),
                        v["vram_gib"]
                            .as_u64()
                            .map_or_else(|| "Auto".to_owned(), |n| n.to_string()),
                        v["ram_gib"]
                            .as_u64()
                            .map_or_else(|| "Auto".to_owned(), |n| n.to_string()),
                        v["scale"],
                        lang.t("ยังไม่ตรวจโมเดลและไฟล์สื่อ", "Models and media unchecked")
                    ),
                    Err(e) => e,
                };
                notice.set(text);
            });
        })
    };
    let state_text = displayed.map_or(
        lang.t("ยังไม่มีงาน", "No jobs yet"),
        |item| job_label(lang, &item.job),
    );
    let issue = input_issue(lang, spec);
    let destination = episode.map_or_else(|| "standalone".to_owned(), |id| id.to_string());
    let mode_guide_id = format!("studio-mode-guide-{destination}");
    let preflight_id = format!("studio-preflight-{destination}");
    let control_label = if mode.is_still() {
        lang.t("สร้างภาพ", "Create image")
    } else if mode_group == PROCESS {
        lang.t("ส่งเข้าคิว", "Add to queue")
    } else {
        lang.t("สร้างวิดีโอ", "Create video")
    };
    let selected_source = file_job.cloned();
    let ref_limit = spec.references.len();
    let needs_media = media::needs_panel(spec);
    {
        // A method that needs pictures or a clip opens the files part by itself.
        let part = part.clone();
        // Text-only methods keep it closed (it then holds only the sound choice).
        let wants = needs_media && !matches!(mode, Mode::TextVideo | Mode::Still);
        use_effect_with(wants, move |&needs| {
            if needs {
                part.set(Some(0));
            } else if *part == Some(0) {
                part.set(None);
            }
        });
    }
    let open_part = |which: u8| {
        let part = part.clone();
        Callback::from(move |_: MouseEvent| part.set(if *part == Some(which) { None } else { Some(which) }))
    };
    let chip = |which: u8, label: &'static str| html! {
        <button type="button" class={classes!("small", (*part == Some(which)).then_some("selected"))}
            aria-expanded={(*part == Some(which)).to_string()} onclick={open_part(which)}>{label}</button>
    };
    let import_take = {
        let (focus, revision, notice) = (focus.clone(), revision.clone(), notice.clone());
        move |_| {
            let (focus, revision, notice) = (focus.clone(), revision.clone(), notice.clone());
            spawn_local(async move {
                let result = async {
                    let Some(file) = pick("artifact", None, false).await?.into_iter().next() else {
                        return Ok(None);
                    };
                    invoke::<Id>("studio_import_take", json!({"episode":episode,"file":file}))
                        .await
                        .map(Some)
                }
                .await;
                match result {
                    Ok(Some(job)) => {
                        focus.set(Some(job));
                        revision.set((*revision).wrapping_add(1));
                        notice.set(lang.t("นำเข้าผลงานแล้ว", "Result imported.").into());
                    }
                    Ok(None) => {}
                    Err(error) => notice.set(error),
                }
            });
        }
    };


    html! {
        <section class={classes!("studio", "st-v2", (*fit).then_some("studio-preview-compact"))} hidden={!props.visible}>
            <header class={classes!("studio-heading", episode.is_some().then_some("studio-episode-heading"))}>
                if episode.is_some() {
                    <p class="studio-episode-caption muted">{lang.t("งานที่สร้างจะเก็บไว้ในตอนนี้", "New results are saved in this episode.")}</p>
                } else {
                    <h2>{lang.t("สตูดิโองานอิสระ", "Standalone studio")}</h2>
                }
                <div class="toolbar studio-tools">
                    <button type="button" class="small" onclick={import_take}>{lang.t("นำเข้าผลงาน…", "Import result…")}</button>
                    <button type="button" class="small" onclick={match episode {
                        Some(episode) => crate::web::folders::open_folder("episode_studio", Some(episode)),
                        None => crate::web::folders::open_folder("studio", None),
                    }}>
                        {lang.t("📁 โฟลเดอร์ผลงาน", "📁 Results folder")}
                    </button>
                    if episode.is_none() {
                        <super::help::HelpButton {lang} topic={super::help::HelpTopic::Studio}/>
                    }
                </div>
            </header>
            {if !runtime_ready {html!{
                <div class="setup-callout">
                    <div><strong>{lang.t("ตั้งค่า Tela เพื่อเริ่มสร้างผลงาน", "Set up Tela to start creating")}</strong></div>
                    <button type="button" class="small" onclick={props.settings_page.clone()}>{lang.t("เปิดการตั้งค่า", "Open settings")}</button>
                </div>
            }} else if let Some((_,problem)) = model_problem {html!{
                <div class="setup-callout">
                    <div><strong>{lang.t("โหมดนี้ยังต้องติดตั้งโมเดล", "This mode needs a model")}</strong> <span class="muted">{problem}</span></div>
                    <button type="button" class="small" onclick={props.settings_page.clone()}>{lang.t("เปิดการตั้งค่า", "Open settings")}</button>
                </div>
            }} else {Html::default()}}
            <form class="studio-grid st-grid" ref={grid} onsubmit={render}>
                // Left: what to make, the main model and the prompt; extra parts open one at a time.
                <div class="studio-column st-left">
                    <div class="segments st-kind" role="group" aria-label={lang.t("ประเภทผลงาน", "Output category")}>
                        {for [
                            (VIDEO,lang.t("วิดีโอ", "Video")),
                            (STILL,lang.t("ภาพนิ่ง", "Image")),
                            (PROCESS,lang.t("ซ่อม/อัพสเกล", "Fix/upscale")),
                        ].into_iter().map(|(group,label)|{
                            let edit = edit.clone();
                            let active = mode_group == group;
                            html!{<button type="button" class={active.then_some("selected")} aria-pressed={active.to_string()}
                                onclick={move |_| { if !active { change(&edit, move |spec| set_mode(spec, group[0])); } }}>{label}</button>}
                        })}
                    </div>
                    <div class="clip-controls st-controls">
                        if !mode.is_upscale() {
                            <label class="field clip-model">{lang.t("โมเดลหลัก", "Main model")}
                                <select name="studio_model" title={lang.t("โมเดลหลัก (Diffusion): มาตรฐานของ Tela หรือ H3 Hybrid DMAD-PDMD", "Main (diffusion) model: Tela's standard H3 or H3 Hybrid DMAD-PDMD")}
                                    onchange={let edit=edit.clone(); move |event: Event| {
                                        let file = event.target_unchecked_into::<HtmlSelectElement>().value();
                                        change(&edit, move |spec| spec.options.model = (!file.is_empty()).then_some(file));
                                    }}>
                                    {pickers::main_model_options(&pickers::main_models(&models.models), mode, spec.options.model.as_deref().unwrap_or(""), lang)}
                                </select>
                            </label>
                        }
                        <label class="field st-method">{lang.t("วิธีสร้าง", "Method")}
                            <select name="studio_mode" aria-describedby={mode_guide_id.clone()} title={mode_guide(lang, mode)}
                                onchange={let edit=edit.clone(); move |event: Event| {
                                    let value = event.target_unchecked_into::<HtmlSelectElement>().value();
                                    if let Ok(mode) = serde_json::from_value(Value::String(value)) {
                                        change(&edit, move |spec|set_mode(spec,mode));
                                    }
                                }}>
                                {for mode_group.iter().map(|&value|html!{
                                    <option value={views::enum_value(value)} selected={value==mode}>{mode_name(lang, value)}</option>
                                })}
                            </select>
                        </label>
                        {controls::quick_size(lang, &edit)}
                    </div>
                    <p class="visually-hidden" id={mode_guide_id}>{mode_guide(lang, mode)}</p>
                    <controls::PromptPanel brain={props.settings.brain.clone()} key="studio-prompt" {lang} edit={edit.clone()} model={props.settings.prompt_model().to_owned()}/>
                    <div class="clip-parts" role="group">
                        if needs_media { {chip(0, if lang == Lang::Th { "📎 ไฟล์ · เสียง" } else { "📎 Files · sound" })} }
                        {chip(1, if lang == Lang::Th { "⚙ ขั้นสูง" } else { "⚙ Advanced" })}
                        {chip(2, if lang == Lang::Th { "🧩 เสริม · ชุดค่า" } else { "🧩 Add-ons" })}
                    </div>
                    if needs_media && *part == Some(0) {
                        <div class="clip-part">
                            <media::MediaPanel key="studio-media" edit={edit.clone()} {episode}
                                {lang} series={props.series} source={selected_source} models={(*models).clone()} {ref_limit}/>
                        </div>
                    }
                    if *part == Some(1) {
                        <div class="clip-part"><controls::Parameters {lang} edit={edit.clone()}/></div>
                    }
                    if *part == Some(2) {
                        <div class="clip-part st-addons">
                            if !mode.is_upscale() {
                                <controls::Models {lang} edit={edit.clone()} models={(*models).clone()}/>
                            }
                            if !models_error.is_empty() { <small class="error-text">{&*models_error}</small> }
                            <controls::Presets {lang} edit={edit.clone()} presets={(*presets).clone()} {refresh} notice={notice.clone()}/>
                            <div class="toolbar compact">
                                <button type="button" class="small" onclick={load_file}>{lang.t("โหลดค่าจากไฟล์…", "Load settings from file…")}</button>
                                <button type="button" class="small" aria-expanded={library.to_string()} onclick={let library=library.clone(); move |_|library.set(!*library)}>
                                    {lang.t("คลังโมเดล", "Model library")}
                                </button>
                                <button type="button" class="small" onclick={release_vram}>{lang.t("คืนหน่วยความจำการ์ดจอ", "Release GPU memory")}</button>
                            </div>
                            if *library {
                                <model_panel::ModelLibrary {lang} open=true root={props.settings.model_root.clone()} saved_root={props.settings.model_root.clone()}
                                    model_epoch={props.model_epoch} changed={props.models_changed.clone()}/>
                            }
                            {standby::studio(lang,props.settings.model_standby,spec.supports_warm(),&props.fire)}
                        </div>
                    }
                </div>
                // Centre: the picture, the job it belongs to, and small tools for the file.
                <div class="studio-column st-center">
                    <div class="stage" ref={stage}>
                        {if let Some((_,_,image))=live_frame {
                            html!{<img src={image.clone()} alt={lang.t("พรีวิวระหว่างสร้างจาก Tela","Live Tela render preview")}/>}
                        } else if live_job.is_some() {
                            html!{<div class="stage-empty">{lang.t("กำลังรอภาพพรีวิวจาก Tela…","Waiting for a preview from Tela…")}</div>}
                        } else if let Some(take)=file_job {
                            if take.duration > 0.0 {
                                html!{<video key={take.id} ref={qc_player.clone()} controls=true preload="metadata" playsinline=true src={asset_url(&take.artifact)}
                                    poster={take.thumbnail.as_ref().map(|path| asset_url(path))}/>}
                            } else {html!{<img src={asset_url(&take.artifact)} alt={lang.t("ภาพที่สร้างแล้ว", "Generated image")}/>}}
                        } else {
                            html!{<div class="stage-empty"><div class="stage-symbol" aria-hidden="true">{if mode.is_still() {"▧"} else {"▷"}}</div>
                                <strong>{if displayed.is_some() {lang.t("งานนี้ยังไม่มีผลงาน", "No result for this job yet")} else {lang.t("ผลงานจะแสดงที่นี่", "Your result will appear here")}}</strong></div>}
                        }}
                    </div>
                    <div class="st-result-bar">
                        <select class="job-history" aria-label={lang.t("เลือกงานจากประวัติ", "Select a job from history")} onchange={let focus=focus.clone();move |e:Event|
                            focus.set(e.target_unchecked_into::<HtmlSelectElement>().value().parse().ok())}>
                            <option value="" selected={focus.is_none()}>{lang.t("งานล่าสุด", "Latest job")}</option>
                            {for jobs.iter().map(|entry|html!{<option value={entry.job.id.to_string()} selected={Some(entry.job.id)==*focus}
                                title={entry.job.shot_title.clone()}>{format!("#{} · {} · {}",entry.job.id,mode_name(lang,entry.job.spec.mode),entry.job.shot_title)}</option>})}
                        </select>
                        if let Some(take) = file_job {
                            <button type="button" class="small" onclick={fullscreen} title={lang.t("เต็มจอ", "Full screen")}>{"⛶"}</button>
                            <button type="button" class="small" onclick={action(&props.fire,"reveal_results",json!({"take":take.id}))} title={lang.t("เปิดที่เก็บ", "Show file")}>{"📁"}</button>
                            <button type="button" class="small" onclick={action(&props.fire,"save_take_copy",json!({"take":take.id,"lang":lang.code()}))} title={lang.t("บันทึกสำเนา…", "Save a copy…")}>{"💾"}</button>
                            <button type="button" class="small" onclick={action(&props.fire,"save_render_settings",json!({"take":take.id,"lang":lang.code()}))} title={lang.t("บันทึกชุดตั้งค่า…", "Save render settings…")}>{"⚙"}</button>
                            <delete_item::DeleteItem kind={delete_item::DeleteKind::Take} id={take.id}
                                title={leaf(&take.artifact).to_owned()} fire={props.fire.clone()} {lang} icon_only=true/>
                        }
                    </div>
                    if live_frame.is_some() {
                        <small class="muted">{lang.t("พรีวิวจาก Tela • ภาพร่างระหว่างเรนเดอร์", "Tela preview • intermediate render")}</small>
                    }
                </div>
                // Right: create, then how the job is going, then checks of the result.
                <div class="studio-column st-right">
                    <div class="studio-submit-row">
                        <button type="submit" class="primary render-button" disabled={*submitting || issue.is_some()}
                            aria-describedby={issue.map(|_| preflight_id.clone())}>
                            {if *submitting {lang.t("กำลังเพิ่มงาน…", "Adding job…")} else {control_label}}
                        </button>
                        <button type="button" class="small" onclick={dry_plan} title={lang.t("ตรวจค่าโดยไม่เรนเดอร์", "Check the settings without rendering")}>{lang.t("ตรวจค่า", "Dry run")}</button>
                    </div>
                    if let Some(issue) = issue {
                        <p class="muted st-note" id={preflight_id}>{issue}</p>
                    }
                    if !notice.is_empty() { <p class="studio-notice st-note" role="status">{&*notice}</p> }
                    <crate::web::cost_meter::CostMeter {lang} spec={spec.clone()} apply={{
                        let edit = edit.clone();
                        Callback::from(move |(seconds, width, height): (u16, u16, u16)| {
                            change(&edit, move |s| { s.seconds = seconds; s.width = width; s.height = height; })
                        })
                    }}/>
                    if let Some(entry) = displayed {
                        <div class="st-job">
                            <div class="st-job-head">
                                <strong>{state_text}</strong>
                                {match entry.job.state.as_str() {
                                    "queued" | "running" | "cancel_requested" => html!{<button type="button" class="small stop-button"
                                        disabled={entry.job.state=="cancel_requested"}
                                        onclick={action(&props.fire,"cancel_job",json!({"job":entry.job.id}))}>{lang.t("หยุด", "Stop")}</button>},
                                    "failed" | "cancelled" => html!{<button type="button" class="small" onclick={action(&props.fire,"retry_job",json!({"job":entry.job.id}))}>{lang.t("ลองใหม่", "Retry")}</button>},
                                    _ => Html::default(),
                                }}
                            </div>
                            {job_progress(lang, &entry.job, &log)}
                            {entry.job.error.as_ref().map(|error|html!{ <p class="studio-notice error-text">{error}</p> }).unwrap_or_default()}
                            <details class="st-log">
                                <summary>{lang.t("บันทึกการทำงาน", "Job log")}</summary>
                                <controls::LiveLog {lang} log={(*log).clone()} job={Some(entry.job.id)}
                                    reuse={Some({let spec=entry.take.as_ref().map_or(&entry.job.spec,|take|&take.spec).clone();let edit=edit.clone();Callback::from(move |_|{
                                        let spec=spec.clone();
                                        change(&edit,move|draft| *draft=spec);
                                    })})}/>
                            </details>
                        </div>
                    }
                    if let Some(take) = file_job {
                        <div class="st-checks">
                            <visual_qc::VisualCheck artifact={take.artifact.clone()} key={take.artifact.clone()} take={take.id} {lang} player={qc_player.clone()} />
                        </div>
                    }
                </div>
            </form>
        </section>
    }
}

fn job_label(lang: Lang, job: &Job) -> &'static str {
    let (th, en) = match job.state.as_str() {
        "queued" if job.blocked.is_some() || job.error.is_some() => {
            ("รอความพร้อม", "Waiting for prerequisites")
        }
        "queued" => ("รอคิว", "Queued"),
        "running" => match job.stage.as_deref() {
            Some("retry") => ("เริ่มงานซ้ำอัตโนมัติ", "Retrying automatically"),
            Some("render") => ("Tela กำลังสร้างผลงาน", "Tela is rendering"),
            Some("media") => (
                "ตรวจไฟล์และเตรียมพรีวิว",
                "Checking media and preparing preview",
            ),
            Some("qc") => ("Smart Audit กำลังตรวจเทค", "Smart Audit is checking the take"),
            Some("prompt_fix") => ("แก้พรอมต์ตามผลตรวจ", "Fixing the prompt from the audit"),
            Some("notebook") => ("อัปเดตสมุดความต่อเนื่อง", "Updating the continuity notebook"),
            Some("voices") => ("สร้างเสียงตัวละครสำหรับลิปซิงก์", "Making character voices for lip-sync"),
            _ => ("กำลังเตรียมงาน", "Preparing the job"),
        },
        "cancel_requested" => ("กำลังหยุด", "Stopping"),
        "cancelled" => ("หยุดแล้ว", "Stopped"),
        "succeeded" => ("สร้างผลงานเสร็จแล้ว", "Completed"),
        "failed" => ("สร้างผลงานไม่สำเร็จ", "Failed"),
        _ => ("อัปเดตสถานะ", "Updating status"),
    };
    lang.t(th, en)
}

fn job_progress(lang: Lang, job: &Job, log: &RenderLog) -> Html {
    let now = js_sys::Date::now();
    let elapsed = job.elapsed_ms.map(|ms| ms as f64).or_else(|| {
        job.started_ms
            .filter(|_| job.state == "running")
            .map(|start| now - start as f64)
    });
    let progress = log.step.zip(log.steps).filter(|&(_, total)| total > 0);
    html! {
        <div class="progress-row">
            <small>{format!("{} #{} · {} {}",lang.t("งาน", "Job"),job.id,lang.t("ครั้งที่","Attempt"),job.attempt)}{elapsed.map(|ms|format!(" · {:.1} {}", ms/1000.0, lang.t("วิ", "s"))).unwrap_or_default()}</small>
            {if let Some(percent) = log.progress_percent.filter(|_| job.state=="running" && job.stage.as_deref()==Some("render")) {
                html!{<><progress value={percent.to_string()} max="100" aria-label={lang.t("ความคืบหน้า Tela", "Tela progress")}/>
                    <small>{format!("{percent}%")}</small></>}
            } else if let Some((step,total)) = progress.filter(|_| job.state=="running" && job.stage.as_deref()==Some("render")) {
                html!{<><progress value={step.to_string()} max={total.to_string()} aria-label={lang.t("ขั้นตอน Tela", "Tela steps")}/>
                    <small>{format!("{step}/{total} · {}%",step.saturating_mul(100)/total)}</small></>}
            } else if job.state=="running" {html!{<progress aria-label={lang.t("กำลังทำงาน", "In progress")}/>}} else {Html::default()}}
        </div>
    }
}

fn input_text(update: impl Fn(String) + 'static) -> Callback<InputEvent> {
    Callback::from(move |event: InputEvent| {
        update(event.target_unchecked_into::<HtmlInputElement>().value())
    })
}

fn input_area(update: impl Fn(String) + 'static) -> Callback<InputEvent> {
    Callback::from(move |event: InputEvent| {
        update(event.target_unchecked_into::<HtmlTextAreaElement>().value())
    })
}
