// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
mod wardrobe;

pub(super) fn scene_composer(
    props: &DeskProps,
    start_clip: bool,
    creation: &CreationTracker,
) -> Html {
    let lang = props.lang;
    let id = props.episode.id;
    let creation = creation.clone();
    html! {
        <div class="clip-inspector-body" key="new-scene">
            <h3>{if start_clip {lang.t("ตั้งชื่อซีนแรก", "Name the first scene")} else {lang.t("เพิ่มซีน", "Add a scene")}}</h3>
            <p class="muted">{lang.t("ซีนใช้จัดกลุ่มคลิปที่เกิดในสถานที่หรือช่วงเดียวกัน", "Use a scene to group clips from the same place or moment.")}</p>
            <form class="fields" onsubmit={form(&props.fire,move |d| {
                let title=field(d,"title").trim().to_owned();
                Action::new("add_scene",json!({"episode":id,"title":title,"description":field(d,"description")}))
                    .on_created(creation.on_created(move |id| Creation::Scene { id, start_clip }))
            })}>
                <label class="field">{lang.t("ชื่อซีน", "Scene name")}<input name="title" maxlength="160" required=true/></label>
                <label class="field">{lang.t("คำอธิบาย", "Description")}<textarea name="description"/></label>
                <div><button class="primary">{if start_clip {lang.t("สร้างซีนแล้วเพิ่มคลิป", "Create scene and add clip")} else {lang.t("บันทึกซีน", "Save scene")}}</button></div>
            </form>
        </div>
    }
}

pub(super) fn clip_composer(
    props: &DeskProps,
    id: Id,
    switch: &Callback<DeskView>,
    creation: &CreationTracker,
) -> Html {
    let lang = props.lang;
    let series = props.episode.series_id;
    let (width, height) = props.resolution.render_size(props.aspect);
    let defaults = RenderSpec {
        width,
        height,
        ..RenderSpec::default()
    };
    // A new clip continues from the clip before it in the episode, across scenes too.
    let can_continue = props
        .scenes
        .iter()
        .filter(|scene| !scene.skipped)
        .flat_map(|scene| &scene.shots)
        .any(|shot| !shot.spec.still_output());
    let creation = creation.clone();
    let scene_title = props.scenes.iter().find(|scene| scene.id == id).map(|scene| scene.title.clone()).unwrap_or_default();
    // The same three columns as a clip: what to make on the left, the screen in the middle,
    // how it joins and Save on the right. Nothing needs a scroll before Save.
    html! {
        <form class="clip-inspector-body tl-clip" key="new-clip" onsubmit={form(&props.fire,move |d| {
            let title=field(d,"title").trim().to_owned();
            Action::new("add_shot",json!({"scene":id,"title":title,"spec":spec(d),"continues":field(d,"hard_cut")!="on"}))
                .on_created(creation.on_created(move |clip| Creation::Clip { id:clip, scene:id }))
        })}>
            <div class="tl-left clip-settings">
                <div class="clip-new-head">
                    <select aria-label={lang.t("บันทึกไว้ในซีน", "Save clip in scene")} onchange={let switch=switch.clone();move |event:Event| {
                        let value=event.target_unchecked_into::<HtmlSelectElement>().value();
                        if let Ok(scene)=value.parse() { switch.emit(DeskView::AddClip(scene)); }
                    }}>
                        {for props.scenes.iter().map(|scene| html!{
                            <option value={scene.id.to_string()} selected={scene.id==id}>{&scene.title}</option>
                        })}
                    </select>
                    <input name="title" maxlength="160" required=true placeholder={lang.t("ชื่อคลิป", "Clip name")} aria-label={lang.t("ชื่อคลิป", "Clip name")}/>
                </div>
                <div class="fields">
                    <ShotRenderFields spec={defaults} {series} {lang}/>
                </div>
            </div>
            <div class="tl-center">
                <div class="clip-preview-empty">
                    <h4>{lang.t("คลิปใหม่", "New clip")}</h4>
                    <small>{format!("{} · {}", lang.t("ซีน", "Scene"), scene_title)}</small>
                    <small>{lang.t("ใส่พรอมต์ทางซ้าย แล้วกดบันทึกคลิปทางขวา", "Write the prompt on the left, then save on the right")}</small>
                </div>
            </div>
            <div class="tl-right">
                <button class="primary">{lang.t("บันทึกคลิป", "Save clip")}</button>
                if can_continue {
                    <label class="toggle-row" title={lang.t("ปกติคลิปจะต่อจากเฟรมท้ายของคลิปก่อนหน้า เปลี่ยนวิธีต่อได้ที่ปุ่มระหว่างคลิปบนไทม์ไลน์",
                        "By default a clip continues from the previous clip's last frame; change the join with the mark between clips on the timeline")}>
                        <input type="checkbox" name="hard_cut"/>{lang.t("เริ่มภาพใหม่ (Hard cut)", "Start fresh (hard cut)")}</label>
                }
                <button type="button" class="small" onclick={let switch=switch.clone(); move |_| switch.emit(DeskView::Scene(id))}>{lang.t("ยกเลิก", "Cancel")}</button>
            </div>
        </form>
    }
}

pub(super) fn scene_details(props: &DeskProps, scene: &Scene, switch: &Callback<DeskView>) -> Html {
    let lang = props.lang;
    let fire = &props.fire;
    let id = scene.id;
    html! {
        <div class="clip-inspector-body" key={id}>
            <header class="clip-detail-heading">
                <div>
                    <p class="muted">{lang.t("ซีน", "Scene")}</p>
                    <h3>{&scene.title}</h3>
                </div>
                <button type="button" class="primary" onclick={choose_view(switch,DeskView::AddClip(id))}>{lang.t("+ เพิ่มคลิปในซีนนี้", "+ Add clip to scene")}</button>
            </header>
            if !scene.description.is_empty() { <p>{&scene.description}</p> }
            <wardrobe::WardrobeEditor key={scene.id} series={props.episode.series_id} scene={scene.id} {lang}/>
            <details class="clip-secondary scene-options">
                <summary>{lang.t("ชื่อซีนและคำอธิบาย", "Scene name and description")}</summary>
                <form class="fields" onsubmit={form(fire,move |d|Action::new("rename_scene",json!({
                    "scene":id,"title":field(d,"title"),"description":field(d,"description")
                })))}>
                    <label class="field">{lang.t("ชื่อซีน", "Scene name")}<input name="title" ~defaultValue={scene.title.clone()} maxlength="160" required=true/></label>
                    <label class="field">{lang.t("คำอธิบาย", "Description")}<textarea name="description" ~defaultValue={scene.description.clone()}/></label>
                    <div><button>{lang.t("บันทึกข้อมูลซีน", "Save scene details")}</button></div>
                </form>
            </details>
            <details class="clip-secondary">
                <summary>{lang.t("การจัดลำดับและการแสดงซีน", "Scene order and visibility")}</summary>
                <div class="toolbar">
                    <button type="button" disabled={props.scenes.first().is_some_and(|first| first.id==id)}
                        onclick={action(fire,"move_scene",json!({"scene":id,"towardStart":true}))}>{lang.t("↑ เลื่อนขึ้น", "↑ Move earlier")}</button>
                    <button type="button" disabled={props.scenes.last().is_some_and(|last| last.id==id)}
                        onclick={action(fire,"move_scene",json!({"scene":id,"towardStart":false}))}>{lang.t("↓ เลื่อนลง", "↓ Move later")}</button>
                    <button type="button" onclick={action(fire,"scene_visibility",json!({"scene":id,"hidden":!scene.hidden,"skipped":scene.skipped}))}>
                        {if scene.hidden {lang.t("แสดงซีนในรายการ", "Show scene in list")} else {lang.t("ซ่อนซีนจากรายการ", "Hide scene from list")}}
                    </button>
                    <button type="button" onclick={action(fire,"scene_visibility",json!({"scene":id,"hidden":scene.hidden,"skipped":!scene.skipped}))}>
                        {if scene.skipped {lang.t("รวมซีนในตอน", "Include scene in episode")} else {lang.t("ข้ามซีนเมื่อส่งออก", "Exclude scene from episode")}}
                    </button>
                </div>
            </details>
        </div>
    }
}

#[derive(Properties)]
pub(super) struct ClipDetailsProps {
    pub(super) scene: String,
    pub(super) skipped: bool,
    pub(super) shot: Shot,
    pub(super) continuity: Option<(String, bool)>,
    pub(super) activity: Option<ClipState>,
    pub(super) status: Option<RuntimeStatus>,
    pub(super) fire: Fire,
    pub(super) series: Id,
    pub(super) lang: Lang,
}

impl PartialEq for ClipDetailsProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[function_component(ClipDetails)]
pub(super) fn clip_details(props: &ClipDetailsProps) -> Html {
    let lang = props.lang;
    let shot = &props.shot;
    let browse = use_state(|| None::<Id>);
    let player = use_node_ref();
    let active = browse
        .and_then(|id| shot.takes.iter().find(|take| take.id == id))
        .or_else(|| selected(shot))
        .or_else(|| shot.takes.first());
    let state = props
        .activity
        .or_else(|| active.map(ClipState::from))
        .unwrap_or(ClipState::Empty);
    let render = action(&props.fire, "enqueue", json!({"shot":shot.id}));
    let rendering = matches!(
        props.activity,
        Some(ClipState::Queued | ClipState::Rendering)
    );
    // Takes of the same kind (video or still) that A/B can set side by side.
    let kin: Vec<&Take> = active
        .map(|take| shot.takes.iter().filter(|other| (other.duration > 0.0) == (take.duration > 0.0)).collect())
        .unwrap_or_default();
    let big = use_state(|| false);
    // A/B: the other take shown beside this one on the screen (view only).
    let versus = use_state(|| None::<(Id, Id)>);
    let sound = use_state(|| Sound { b: false, on: true });
    // The muted state is a live property of each player: set it after every change of the pair.
    use_effect_with((*versus, *sound), |&(pair, sound)| {
        if pair.is_some()
            && let Some(list) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.query_selector_all(".tl-versus video[data-side]").ok())
        {
            for index in 0..list.length() {
                if let Some(video) = list.item(index).and_then(|node| node.dyn_into::<web_sys::HtmlMediaElement>().ok()) {
                    video.set_muted(!sound.hears(&video.get_attribute("data-side").unwrap_or_default()));
                }
            }
        }
    });
    let tools = TakeTools {
        scale: use_node_ref(),
        fps: use_node_ref(),
        fix: use_node_ref(),
        compare: Callback::default(),
        comparing: versus.is_some(),
        can_compare: false,
        confirm_fps: use_state_eq(|| false),
        checks: Html::default(),
    };
    let toggle_big = {
        let big = big.clone();
        Callback::from(move |_: MouseEvent| big.set(!*big))
    };
    html! {
        // Three columns on the Timeline Editor: details and prompt on the left, the picture in the
        // middle, what to do with the take on the right.
        <div class="clip-inspector-body tl-clip">
            <div class="tl-left">
                <header class="clip-detail-heading">
                    <div>
                        <p class="muted">{&props.scene}</p>
                        // The name is edited in place: type over it and press Enter.
                        <form key={format!("name-{}",shot.title)} class="clip-rename" onsubmit={
                            let (id, expected_title) = (shot.id, shot.title.clone());
                            form(&props.fire, move |d| Action::new("rename_shot", json!({"shot":id,"title":field(d,"title"),"expectedTitle":expected_title})))
                        }>
                            <input name="title" ~defaultValue={shot.title.clone()} maxlength="160" required=true
                                title={lang.t("พิมพ์ชื่อใหม่แล้วกด Enter", "Type a new name and press Enter")} aria-label={lang.t("ชื่อคลิป", "Clip name")}/>
                        </form>
                    </div>
                    <div class="toolbar clip-heading-actions">
                        {clip_status(state,lang)}
                        <crate::web::folders::FolderButton place="clip" id={shot.id} label={lang.t("เปิดโฟลเดอร์คลิป", "Open the clip folder")} icon_only=true/>
                        <delete_item::DeleteItem kind={delete_item::DeleteKind::Clip} id={shot.id}
                            title={shot.title.clone()} fire={props.fire.clone()} {lang} icon_only=true
                            disabled={matches!(props.activity, Some(ClipState::Rendering))}/>
                    </div>
                </header>
                if let Some((source, needs_tail)) = &props.continuity {
                    <p class="clip-hint">{lang.t("ต่อจาก ", "Continues from ")}{source}
                        if *needs_tail { {lang.t(" · รอเฟรมท้ายจากเทคต้นทาง", " · Waiting for a final frame from the source take")} }
                    </p>
                }
                if props.skipped {
                    <p class="clip-hint">{lang.t("ซีนนี้ถูกข้ามในตอน เปิดซีนจากรายการเพื่อรวมในการส่งออก", "This scene is excluded. Open the scene in the list to include it.")}</p>
                } else if mode_unavailable(props.status.as_ref(),shot.spec.mode) {
                    <p class="clip-hint">{lang.t("งานจะรอในคิวจนกว่า Tela และโมเดลของโหมดนี้จะพร้อม", "Render jobs stay queued until Tela and the model for this mode are ready.")}</p>
                }
                {clip_settings(props)}
            </div>
            <div class={classes!("tl-center", big.then_some("big"))}>
            if let Some((a, b)) = versus.and_then(|(a, b)| Some((*kin.iter().find(|t| t.id == a)?, *kin.iter().find(|t| t.id == b)?))) {
                {versus_view(a, b, &kin, &versus, &sound, lang)}
            } else if let Some(take)=active {
                <div class="clip-preview-media" ondblclick={let toggle = toggle_big.clone(); move |event: MouseEvent| toggle.emit(event)}>
                    if take.duration>0.0 { <video key={take.id} ref={player.clone()} controls=true preload="metadata" src={asset_url(&take.artifact)}/> }
                    else { <img src={asset_url(&take.artifact)} alt={lang.t("ภาพที่เรนเดอร์แล้ว", "Rendered still")}/> }
                    <button type="button" class="tl-expand" onclick={toggle_big}
                        title={if *big { lang.t("ย่อกลับ", "Back to normal size") } else { lang.t("ดูขยายเต็มหน้าต่าง (ดับเบิลคลิกที่ภาพก็ได้)", "View larger (or double-click the picture)") }}>
                        {if *big { lang.t("✕ ย่อ", "✕ Close") } else { "⤢" }}
                    </button>
                </div>
                <div class="clip-detail-toolbar toolbar">
                    // Every take of the clip, newest first: one click shows an older one.
                    <div class="take-chips" role="group" aria-label={lang.t("เทคทั้งหมดของคลิปนี้", "Every take of this clip")}>
                        {for shot.takes.iter().enumerate().map(|(index,item)| {
                            let used = Some(item.id)==shot.selected_take;
                            let pick = { let browse=browse.clone(); let id=item.id; move |_| browse.set(Some(id)) };
                            html!{
                                <button type="button" class="take-chip" aria-pressed={(take.id==item.id).to_string()} data-used={used.to_string()}
                                    title={format!("{}{}", ClipState::from(item).label(lang), if used { lang.t(" · ใช้ในตอน", " · in episode") } else { "" })} onclick={pick}>
                                    {format!("{} {}",lang.t("เทค","Take"),shot.takes.len()-index)}
                                    {super::resolution_badge(item, lang)}
                                    if used { <span class="take-used" aria-hidden="true">{"✓"}</span> }
                                </button>
                            }
                        })}
                    </div>
                    <button type="button" class="small" disabled={props.skipped || rendering} onclick={render.clone()}>
                        {lang.t("↻ เรนเดอร์เทคใหม่", "↻ New take")}
                    </button>
                </div>
            } else {
                <div class="clip-empty clip-preview-empty">
                    <h4>{lang.t("คลิปนี้ยังไม่มีผลเรนเดอร์", "This clip has no render yet")}</h4>
                    <button type="button" class="primary" disabled={props.skipped || rendering} onclick={render}>
                        {if rendering {state.label(lang)} else {lang.t("เรนเดอร์คลิปนี้", "Render this clip")}}
                    </button>
                </div>
            }
            </div>
            <div class="tl-right">
            if let Some(take)=active {
                {take_actions(props, take, &TakeTools {
                    compare: {
                        let (versus, pair) = (versus.clone(), kin.iter().find(|t| t.id != take.id).map(|other| (take.id, other.id)));
                        Callback::from(move |_| versus.set(if versus.is_some() { None } else { pair }))
                    },
                    can_compare: kin.len() > 1,
                    checks: if take.duration > 0.0 {
                        html! { <visual_qc::VisualCheck artifact={take.artifact.clone()} key={take.artifact.clone()} take={take.id} {lang} {player} /> }
                    } else { Html::default() },
                    ..tools
                })}
            } else {
                <p class="clip-hint">{lang.t("เมื่อเรนเดอร์เสร็จ ปุ่มเลือกเทค ตรวจ และเทียบเทคจะอยู่ตรงนี้", "Once a take is rendered, choosing, checking and comparing it happen here.")}</p>
            }
            </div>
        </div>
    }
}

fn clip_settings(props: &ClipDetailsProps) -> Html {
    let lang = props.lang;
    let shot = &props.shot;
    let id = shot.id;
    let series = props.series;
    let fire = &props.fire;
    let previous = shot.spec.clone();
    let revision = shot.spec_revision;
    let update = form(fire, move |d| {
        let mut edited = spec(d);
        let model = edited.options.model.take();
        edited.fps = previous.fps;
        if edited.mode == previous.mode {
            edited.options = previous.options.clone();
            edited.output_still = previous.output_still;
            if edited.audio != previous.audio || edited.audio_file != previous.audio_file {
                edited.options.guidance.audio_lock = None;
            }
            if edited.references != previous.references {
                edited.options.guidance.references.clear();
                edited.options.ref_tokens = Default::default();
                edited.options.ref_windows.clear();
                edited.options.frame_pins.clear();
            }
        } else {
            edited.loras.clear();
        }
        edited.options.model = model;
        Action::new(
            "save_shot",
            json!({"shot":id,"spec":edited,"revision":revision}),
        )
    });
    html! {
        <section class="clip-settings" aria-label={lang.t("ชื่อคลิปและค่าเรนเดอร์", "Clip name and render settings")}>
            <form key={format!("spec-{revision}")} class="fields" onsubmit={update}>
                <ShotRenderFields spec={shot.spec.clone()} {series} {lang}/>
                // Save and the memory budget share one short row.
                <div class="clip-save-bar">
                    <button class="primary small">{lang.t("บันทึก", "Save")}</button>
                    <crate::web::cost_meter::CostMeter {lang} spec={shot.spec.clone()}/>
                </div>
            </form>
        </section>
    }
}

/// Smart Audit as one percentage; the suggested prompt fix, if any, shows on hover.
fn audit_summary(report: &ingod_contracts::AuditReport, lang: Lang) -> Html {
    let state = if !report.judged { "" } else if report.passed { "pass" } else { "fail" };
    let text = if report.judged {
        format!("Smart Audit {:.0}%", report.total)
    } else {
        format!("Smart Audit · {}", lang.t("รอตรวจภาพ", "not judged"))
    };
    let title = if report.fix.is_empty() { String::new() } else { format!("{} {}", lang.t("ควรแก้พรอมต์:", "Prompt fix:"), report.fix) };
    html! { <span class={classes!("audit-score", state)} title={title}>{text}</span> }
}

/// A and B side by side on the screen: watch only. Either side can show any take of the clip,
/// the sound comes from one side (or none), and Play both starts them together from the top.
fn versus_view(a: &Take, b: &Take, takes: &[&Take], versus: &UseStateHandle<Option<(Id, Id)>>, sound: &UseStateHandle<Sound>, lang: Lang) -> Html {
    let number = |take: &Take| format!("#{}", take.id);
    let play_both = Callback::from(|event: MouseEvent| {
        let Some(screen) = event.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|e| e.closest(".tl-versus").ok().flatten()) else { return };
        if let Ok(list) = screen.query_selector_all("video") {
            for index in 0..list.length() {
                if let Some(video) = list.item(index).and_then(|node| node.dyn_into::<web_sys::HtmlMediaElement>().ok()) {
                    video.set_current_time(0.0);
                    let _ = video.play();
                }
            }
        }
    });
    // The muted state is a live property of each player, so set it there as well as in the markup.
    let hear = |sound: UseStateHandle<Sound>, next: Sound, event: &web_sys::Event| {
        if let Some(screen) = event.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|e| e.closest(".tl-versus").ok().flatten())
            && let Ok(list) = screen.query_selector_all("video[data-side]")
        {
            for index in 0..list.length() {
                if let Some(video) = list.item(index).and_then(|node| node.dyn_into::<web_sys::HtmlMediaElement>().ok()) {
                    let side = video.get_attribute("data-side").unwrap_or_default();
                    video.set_muted(!next.hears(&side));
                }
            }
        }
        sound.set(next);
    };
    let (ids, video) = ((a.id, b.id), a.duration > 0.0);
    let pick_side = |side: u8| {
        let versus = versus.clone();
        Callback::from(move |event: Event| {
            let Ok(id) = event.target_unchecked_into::<HtmlSelectElement>().value().parse::<Id>() else { return };
            versus.set(Some(if side == 0 { (id, ids.1) } else { (ids.0, id) }));
        })
    };
    let choose_sound = {
        let sound = sound.clone();
        Callback::from(move |event: Event| {
            let next = Sound { b: event.target_unchecked_into::<HtmlSelectElement>().value() == "b", on: true };
            hear(sound.clone(), next, &event);
        })
    };
    let toggle_sound = {
        let sound = sound.clone();
        Callback::from(move |event: MouseEvent| {
            let next = Sound { on: !sound.on, ..*sound };
            hear(sound.clone(), next, &event);
        })
    };
    let side_choice = |take: &Take, side: u8, label: &str| html! {
        <select aria-label={format!("{} {label}", lang.t("เทคฝั่ง", "Take on side"))} onchange={pick_side(side)}>
            {for takes.iter().map(|item| html! { <option value={item.id.to_string()} selected={item.id == take.id}>{format!("{label} · {} {}", lang.t("เทค", "Take"), number(item))}</option> })}
        </select>
    };
    let picture = |take: &Take, side: &str| html! {
        <figure>
            if video { <video key={take.id} data-side={side.to_owned()} controls=true preload="metadata" src={asset_url(&take.artifact)} muted={!sound.hears(side)}/> }
            else { <img src={asset_url(&take.artifact)} alt={side.to_owned()}/> }
        </figure>
    };
    let audible = sound.on;
    html! {
        <div class="tl-versus clip-preview-media">
            <div class="tl-versus-bar">
                <b>{"A/B"}</b>
                if video {
                    <button type="button" class="small" onclick={play_both}>{lang.t("▶ เล่นคู่", "▶ Both")}</button>
                    <button type="button" class="small tl-sound" aria-pressed={audible.to_string()} onclick={toggle_sound}
                        title={if audible { lang.t("ปิดเสียง", "Mute") } else { lang.t("เปิดเสียง", "Unmute") }}>
                        {if audible { "🔊" } else { "🔇" }}
                    </button>
                    <select aria-label={lang.t("ฟังเสียงจากเทค", "Hear the sound of")} onchange={choose_sound} disabled={!audible}>
                        <option value="a" selected={!sound.b}>{format!("{} A · {}", lang.t("เสียง", "Sound"), number(a))}</option>
                        <option value="b" selected={sound.b}>{format!("{} B · {}", lang.t("เสียง", "Sound"), number(b))}</option>
                    </select>
                }
                <span class="tl-grow"></span>
                <button type="button" class="small" title={lang.t("ปิด A/B", "Close A/B")} onclick={let versus = versus.clone(); move |_| versus.set(None)}>{"✕"}</button>
            </div>
            <div class="tl-versus-pick">{side_choice(a, 0, "A")}{side_choice(b, 1, "B")}</div>
            <div class="tl-versus-pair">{picture(a, "a")}{picture(b, "b")}</div>
        </div>
    }
}

/// Where the A/B sound comes from (side B or A) and whether it is on.
#[derive(Clone, Copy, PartialEq)]
struct Sound {
    b: bool,
    on: bool,
}

impl Sound {
    fn hears(self, side: &str) -> bool {
        self.on && (side == "b") == self.b
    }
}

/// What the take panel needs from the clip: its choice boxes and the A/B switch of the screen.
struct TakeTools {
    scale: NodeRef,
    fps: NodeRef,
    fix: NodeRef,
    compare: Callback<MouseEvent>,
    comparing: bool,
    can_compare: bool,
    /// The frame-rate confirmation panel is open.
    confirm_fps: UseStateHandle<bool>,
    /// The picture-check buttons (clip check and FaceFix), drawn in the tool grid.
    checks: Html,
}

/// The take panel: use / approve / delete, its Smart Audit percentage, A/B, RelayVSR ×2/×4, a
/// 48 or 60 fps copy (each a new take), and one box to ask GODO for a fix.
fn take_actions(props: &ClipDetailsProps, take: &Take, tools: &TakeTools) -> Html {
    let lang = props.lang;
    let fire = &props.fire;
    let shot = props.shot.id;
    let id = take.id;
    let status = props.status.as_ref();
    let is_selected = Some(id) == props.shot.selected_take;
    let video = take.duration > 0.0;
    let processing = !take.stale && !props.skipped && video;
    let take_number = props
        .shot
        .takes
        .iter()
        .position(|item| item.id == id)
        .map_or(1, |index| props.shot.takes.len() - index);
    let pick = |node: &NodeRef| node.cast::<HtmlSelectElement>().map(|select| select.value()).unwrap_or_default();
    let upscale = {
        let (fire, scale) = (fire.clone(), tools.scale.clone());
        Callback::from(move |_: MouseEvent| {
            let scale: u8 = pick(&scale).parse().unwrap_or(2);
            fire.emit(Action::new("enqueue_derived", json!({"take": id, "mode": "relay_vsr", "mask": null, "scale": scale})));
        })
    };
    let chosen_fps: u16 = pick(&tools.fps).parse().unwrap_or(48);
    let retime = {
        let (fire, fps, confirm) = (fire.clone(), tools.fps.clone(), tools.confirm_fps.clone());
        Callback::from(move |_: MouseEvent| {
            let fps: u16 = pick(&fps).parse().unwrap_or(48);
            confirm.set(false);
            fire.emit(Action::new("retime_take", json!({"take": id, "fps": fps})));
        })
    };
    let ask_fps = {
        let confirm = tools.confirm_fps.clone();
        Callback::from(move |_: MouseEvent| confirm.set(true))
    };
    let ask_fix = {
        let (fire, fix, title) = (fire.clone(), tools.fix.clone(), props.shot.title.clone());
        Callback::from(move |_: MouseEvent| {
            let Some(area) = fix.cast::<web_sys::HtmlTextAreaElement>() else { return };
            let text = area.value().trim().to_owned();
            if text.is_empty() {
                return;
            }
            area.set_value("");
            fire.emit(Action::new("review", json!({"take": id, "verdict": "needs_fix", "notes": text})));
            crate::web::godo::ask(format!(
                "{} \"{title}\" ({} #{shot}, {} #{id}): {text}",
                lang.t("แก้คลิป", "Fix the clip"), lang.t("คลิป", "clip"), lang.t("เทค", "take"),
            ));
        })
    };
    html! {
        <div class="clip-take-actions" key={id}>
            <div class="tl-take-row">
                <button type="button" class="primary small" disabled={is_selected || take.stale} onclick={action(fire,"select_take",json!({"shot":shot,"take":id}))}>
                    {if is_selected {lang.t("✓ ใช้ในตอน", "✓ In episode")} else {lang.t("ใช้เทคนี้ในตอน", "Use in episode")}}
                </button>
                <button type="button" class="small" disabled={take.stale || take.review==Review::Passed} onclick={action(fire,"review",json!({"take":id,"verdict":"passed","notes":""}))}>
                    {if take.review==Review::Passed { lang.t("✓ ผ่านตรวจ", "✓ Approved") } else { lang.t("ให้ผ่านตรวจ", "Approve") }}</button>
                <span class="tl-grow"></span>
                <delete_item::DeleteItem kind={delete_item::DeleteKind::Take} {id}
                    title={format!("{} {take_number} · {}", lang.t("เทค", "Take"), props.shot.title)}
                    fire={fire.clone()} {lang} icon_only=true disabled={matches!(props.activity, Some(ClipState::Rendering))}/>
            </div>
            <div class="tl-take-row">
                if let Some(report) = take.audit.as_ref().filter(|r| r.judged || !r.parts.is_empty()) {
                    {audit_summary(report, lang)}
                }
                <span class="tl-grow"></span>
                <button type="button" class="small" aria-pressed={tools.comparing.to_string()} disabled={!tools.can_compare}
                    title={if tools.can_compare { lang.t("ดูเทคนี้คู่กับอีกเทคบนจอกลาง", "Watch this take beside another on the screen") } else { lang.t("ต้องมีอย่างน้อย 2 เทค", "Needs two takes or more") }}
                    onclick={tools.compare.clone()}>{if tools.comparing { lang.t("✕ ปิด A/B", "✕ Close A/B") } else { lang.t("⇆ เทียบ A/B", "⇆ A/B") }}</button>
            </div>
            <div class="tl-tool-grid">
                <button type="button" class="small" disabled={!processing || mode_unavailable(status, Mode::RelayVsr)} onclick={upscale}
                    title={lang.t("ขยายภาพให้คมขึ้น ได้เป็นเทคใหม่ (ใช้การ์ดจอ)", "Sharpen and enlarge into a new take (GPU)")}>{lang.t("⬆ อัพสเกล", "⬆ Upscale")}</button>
                <select ref={tools.scale.clone()} aria-label={lang.t("ขยายกี่เท่า", "Scale")} disabled={!processing}>
                    <option value="2" selected=true>{"2X"}</option>
                    <option value="4">{"4X"}</option>
                </select>
                <button type="button" class="small" disabled={!processing} onclick={ask_fps}
                    title={lang.t("คลิปปกติ 24 fps · สร้างเฟรมแทรกด้วย CPU ได้เป็นเทคใหม่", "Clips are 24 fps · interpolate on the CPU into a new take")}>{lang.t("🎞 เพิ่มเฟรมเรต", "🎞 Frame rate")}</button>
                <select ref={tools.fps.clone()} aria-label={lang.t("เฟรมต่อวินาที", "Frames per second")} disabled={!processing}>
                    <option value="48" selected=true>{"48 fps"}</option>
                    <option value="60">{"60 fps"}</option>
                </select>
                {tools.checks.clone()}
            </div>
            if *tools.confirm_fps {
                <div class="tl-confirm" role="dialog" aria-modal="false" aria-label={lang.t("ยืนยันเพิ่มเฟรมเรต", "Confirm frame rate")}>
                    <b>{format!("{} {chosen_fps} fps?", lang.t("สร้างเทคใหม่ที่", "Make a new take at"))}</b>
                    <small>{format!("{} #{id} 24 fps → {chosen_fps} fps · {}", lang.t("จากเทค", "From take"),
                        lang.t("ทำด้วย CPU ใช้เวลาราว 1–2 นาที เทคเดิมยังอยู่", "made on the CPU in about 1–2 minutes; this take stays"))}</small>
                    <div class="tl-confirm-buttons">
                        <button type="button" class="small" onclick={let confirm = tools.confirm_fps.clone(); move |_| confirm.set(false)}>{lang.t("ยกเลิก", "Cancel")}</button>
                        <button type="button" class="primary small" onclick={retime}>{lang.t("ยืนยัน สร้างเทค", "Make the take")}</button>
                    </div>
                </div>
            }
            <div class="tl-fix">
                <textarea ref={tools.fix.clone()} rows="2" maxlength="2000"
                    placeholder={lang.t("สั่งแก้ไข เช่น หน้าเพี้ยนช่วงท้าย ขอแสงอุ่นขึ้น", "Ask for a fix, e.g. the face drifts at the end")}
                    aria-label={lang.t("สั่งแก้ไข", "Ask for a fix")}/>
                <button type="button" class="small" onclick={ask_fix}
                    title={lang.t("บันทึกว่าเทคนี้ต้องแก้ แล้วส่งคำสั่งให้ GODO", "Marks the take as needing changes and sends the request to GODO")}>{lang.t("ส่งให้ GODO", "Send to GODO")}</button>
            </div>
            if take.source_take.is_some() || take.derived_from.is_some() {
                <details class="clip-secondary">
                    <summary>{lang.t("ที่มาของเทค", "Take lineage")}</summary>
                    if let Some(source)=take.source_take {
                        <p>{format!("{} #{source}",lang.t("ใช้เฟรมท้ายจากเทค", "Uses the final frame of take"))}</p>
                    }
                    if let Some(source)=take.derived_from {
                        <p>{format!("{} #{source}",lang.t("ประมวลผลต่อจากเทค", "Processed from take"))}</p>
                    }
                </details>
            }
        </div>
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Frames,
    Refs,
    Advanced,
}

#[derive(Properties, PartialEq)]
struct ShotRenderProps {
    spec: RenderSpec,
    series: Id,
    lang: Lang,
}

#[function_component(ShotRenderFields)]
fn render_inputs(props: &ShotRenderProps) -> Html {
    let ShotRenderProps { spec, series, lang } = props;
    let (series, lang) = (*series, *lang);
    // "Auto" is chosen when the saved mode is the one the clip's own inputs point to.
    let auto = use_state(|| spec.mode == auto_mode(spec.first_frame.is_some(), spec.last_frame.is_some(), !spec.references.is_empty()));
    let mode = use_state(|| spec.mode);
    let audio_mode = use_state(|| spec.audio);
    // The part open under the small buttons; one that the mode needs starts open.
    let part = use_state_eq(|| match spec.mode {
        Mode::ImageVideo | Mode::FirstLast => Some(Part::Frames),
        Mode::Reference | Mode::CharacterSwap | Mode::TalkingImage | Mode::LongVideo | Mode::Remake => Some(Part::Refs),
        _ => None,
    });
    {
        let mode = mode.clone();
        let audio_mode = audio_mode.clone();
        use_effect_with((spec.mode, spec.audio), move |&(new_mode, new_audio)| {
            mode.set(new_mode);
            audio_mode.set(new_audio);
        });
    }
    let modes = [
        (Mode::TextVideo, lang.t("ข้อความเป็นวิดีโอ", "Text to video")),
        (Mode::ImageVideo, lang.t("ภาพเป็นวิดีโอ", "Image to video")),
        (
            Mode::FirstLast,
            lang.t("เฟรมแรก–เฟรมท้าย", "First and last frames"),
        ),
        (
            Mode::Reference,
            lang.t("วิดีโอตามเรฟ", "Video from references"),
        ),
        (Mode::TalkingImage, lang.t("ภาพพูดตามเสียง", "Talking image")),
        (
            Mode::CharacterSwap,
            lang.t("สลับตัวละคร", "Replace character"),
        ),
        (Mode::LongVideo, lang.t("วิดีโอยาว", "Long video")),
        (Mode::Still, lang.t("สร้างภาพ", "Create image")),
        (Mode::EditStill, lang.t("แก้ภาพ", "Edit image")),
        (Mode::Remake, "Viggle Remake"),
        (Mode::Inpaint, lang.t("แก้เฉพาะจุด", "Repair with a mask")),
        (Mode::FaceFix, lang.t("ซ่อมใบหน้า", "Repair face")),
    ];
    let audio = [
        (Audio::Silent, lang.t("เงียบ", "Silent")),
        (
            Audio::Generate,
            lang.t("เสียงจากพรอมต์", "From prompt"),
        ),
        (Audio::Cast, lang.t("เสียงพากย์+ลิป", "Voices + lip-sync")),
        (Audio::Guide, lang.t("เสียงคลิปไกด์", "Guide audio")),
        (Audio::External, lang.t("ไฟล์เสียง", "Audio file")),
    ];
    let needs_keyframes = matches!(*mode, Mode::ImageVideo | Mode::FirstLast);
    let allows_keyframes = !mode.is_still() && !mode.is_canvas_repair() && !mode.is_upscale();
    let uses_source = *mode == Mode::EditStill || mode.is_canvas_repair() || mode.is_upscale();
    let needs_refs = matches!(
        *mode,
        Mode::Reference | Mode::CharacterSwap | Mode::TalkingImage | Mode::LongVideo | Mode::Remake
    ) || *audio_mode == Audio::Guide;
    let uses_audio = !mode.is_still() && !mode.is_upscale();
    let main_models = crate::web::pickers::use_main_models();
    // The family the clip's mode draws from (Auto resolves from its frames and references).
    let model_mode = if *auto {
        auto_mode(spec.first_frame.is_some(), spec.last_frame.is_some(), !spec.references.is_empty())
    } else {
        *mode
    };
    {
        // Switching to a mode that needs frames or references opens that part.
        let part = part.clone();
        use_effect_with((needs_keyframes, needs_refs), move |&(frames, refs)| {
            if frames {
                part.set(Some(Part::Frames));
            } else if refs {
                part.set(Some(Part::Refs));
            }
        });
    }
    let open_part = |which: Part| {
        let part = part.clone();
        Callback::from(move |_: MouseEvent| part.set(if *part == Some(which) { None } else { Some(which) }))
    };
    let filled = |count: usize| if count > 0 { format!(" · {count}") } else { String::new() };
    let hint = match *mode {
        Mode::FirstLast => lang.t(
            "เลือกเฟรมแรกและเฟรมท้าย หรือใช้เฟรมท้ายจากช็อตก่อนเป็นเฟรมแรก",
            "Choose both frames or start with the previous shot’s final frame.",
        ),
        Mode::CharacterSwap | Mode::Remake => lang.t(
            "เพิ่มวิดีโอไกด์และภาพตัวละครในไฟล์อ้างอิง",
            "Add a guide video and a character image as references.",
        ),
        Mode::TalkingImage => lang.t(
            "เพิ่มภาพบุคคลและเลือกไฟล์เสียงภายนอก",
            "Add a portrait and choose an external audio file.",
        ),
        _ => "",
    };
    html! {
        <>
            // The prompt first and large; the small choices sit under it.
            <label class="field clip-prompt" hidden={mode.is_upscale()}><span class="visually-hidden">{lang.t("พรอมต์", "Prompt")}</span>
                <textarea name="prompt" rows="5" placeholder={lang.t("พรอมต์: บอกว่าในคลิปมีอะไร เคลื่อนไหวอย่างไร", "Prompt: what is in the clip and how it moves")} required={!mode.is_upscale() && spec.options.storyboard.is_empty()} ~defaultValue={spec.prompt.clone()}/>
            </label>
            <div class="clip-controls">
            if !mode.is_upscale() {
                <label class="field clip-model">{lang.t("โมเดลหลัก", "Main model")}
                    <select name="model" title={lang.t("โมเดลหลัก (Diffusion) ของคลิปนี้", "The clip's main (diffusion) model")}>
                        {crate::web::pickers::main_model_options(&main_models, model_mode, spec.options.model.as_deref().unwrap_or(""), lang)}
                    </select>
                </label>
            }
            <label class="field">{lang.t("วิธีสร้างช็อต", "Render mode")}<select name="mode" title={lang.t("วิธีสร้างช็อต", "Render mode")}
                onchange={let (mode, auto)=(mode.clone(), auto.clone()); move |event:Event| {
                    let field: HtmlSelectElement = event.target_unchecked_into();
                    auto.set(field.value() == "auto");
                    mode.set(serde_json::from_value(Value::String(field.value())).unwrap_or_default());
                }}>
                <option value="auto" selected={*auto}>{lang.t("อัตโนมัติ", "Auto")}</option>
                if spec.mode.is_upscale() {
                    <option selected={*mode==spec.mode} value={enum_value(spec.mode)}>{"RelayVSR"}</option>
                }
                {for modes.into_iter().map(|(item,title)|html!{
                    <option selected={!*auto && *mode==item} value={enum_value(item)}>{title}</option>
                })}
            </select></label>
            <div class="clip-fields" hidden={mode.is_upscale()}>
                <label class="field">{lang.t("ความละเอียด", "Resolution")}<select name="res" title={lang.t("ความละเอียด", "Resolution")} disabled={mode.is_upscale()}>
                    {for resolutions(spec.width, spec.height).into_iter().map(|(label, (w, h))| html! {
                        <option value={format!("{w}x{h}")} selected={(w, h) == (spec.width, spec.height)} title={format!("{w}×{h}")}>{label}</option>
                    })}
                </select></label>
                if !mode.is_still() {
                    <label class="field">{lang.t("วินาที", "Seconds")}<input type="number" name="seconds" title={lang.t("ความยาว (วินาที)", "Length (seconds)")} min="2" max={if *mode==Mode::LongVideo {"60"} else {"15"}} ~defaultValue={spec.seconds.to_string()}/></label>
                } else {
                    <input type="hidden" name="seconds" ~defaultValue={spec.seconds.to_string()}/>
                }
            </div>
            if uses_audio {
                <label class="field">{lang.t("เสียง", "Sound")}<select name="audio" title={lang.t("เสียง", "Sound")} onchange={let audio_mode=audio_mode.clone(); move |event:Event| {
                    let field: HtmlSelectElement = event.target_unchecked_into();
                    audio_mode.set(serde_json::from_value(Value::String(field.value())).unwrap_or_default());
                }}>
                    {for audio.into_iter().map(|(item,title)|html!{<option selected={*audio_mode==item} value={enum_value(item)}>{title}</option>})}
                </select></label>
            }
            </div>
            if !hint.is_empty() { <small class="clip-hint">{hint}</small> }
            // Frames, references and advanced settings: three small buttons that open one part at a time.
            <div class="clip-parts" role="group">
                if allows_keyframes {
                    <button type="button" class="small" aria-pressed={(*part == Some(Part::Frames)).to_string()} onclick={open_part(Part::Frames)}>
                        {lang.t("🖼 เฟรมต้น/ท้าย", "🖼 Frames")}{filled(spec.first_frame.is_some() as usize + spec.last_frame.is_some() as usize)}</button>
                }
                if !mode.is_upscale() {
                    <button type="button" class="small" aria-pressed={(*part == Some(Part::Refs)).to_string()} onclick={open_part(Part::Refs)}>
                        {lang.t("📎 อ้างอิง", "📎 Refs")}{filled(spec.references.len())}</button>
                }
                <button type="button" class="small" aria-pressed={(*part == Some(Part::Advanced)).to_string()} onclick={open_part(Part::Advanced)}>
                    {lang.t("⚙ ขั้นสูง", "⚙ Advanced")}</button>
            </div>
            <div class="clip-part" hidden={!allows_keyframes || *part != Some(Part::Frames)}>
                <div class="fields">
                    <PathField {lang} name="first" label={lang.t("เฟรมแรก", "First frame")} kind="image" series={Some(series)} initial={spec.first_frame.clone().unwrap_or_default()}/>
                    <PathField {lang} name="last" label={lang.t("เฟรมท้าย", "Last frame")} kind="image" series={Some(series)} initial={spec.last_frame.clone().unwrap_or_default()}/>
                </div>
            </div>
            <div hidden={!uses_source}>
                <PathField {lang} name="source" label={lang.t("ภาพหรือคลิปต้นฉบับ", "Source image or clip")} kind="canvas" series={Some(series)} initial={spec.input.clone().unwrap_or_default()}/>
            </div>
            <div hidden={!mode.is_canvas_repair()}>
                <PathField {lang} name="mask" label={lang.t("มาสก์", "Mask")} kind="mask" series={Some(series)} initial={spec.mask.clone().unwrap_or_default()}/>
            </div>
            <div hidden={!uses_audio || *audio_mode!=Audio::External}>
                <PathField {lang} name="audio_file" label={lang.t("ไฟล์เสียง", "Audio file")} kind="audio" series={Some(series)} initial={spec.audio_file.clone().unwrap_or_default()}/>
            </div>
            <div class="clip-part" hidden={mode.is_upscale() || *part != Some(Part::Refs)}>
                <super::pickers::ReferencesField {series} {lang} initial={spec.references.clone()}/>
            </div>
            <div class="clip-part" hidden={*part != Some(Part::Advanced)}>
                <div class="fields clip-advanced">
                    if *mode!=Mode::LongVideo && !mode.is_upscale() {
                        <label class="field">{lang.t("สิ่งที่ไม่ต้องการ", "What to avoid")}<input name="negative" ~defaultValue={spec.negative.clone()}/></label>
                    }
                    <input type="hidden" name="loras" value={spec.loras.join("\n")}/>
                    <label>{"Seed "}<input name="seed" type="number" ~defaultValue={spec.seed.to_string()}/></label>
                    <label>{"Steps "}<input name="steps" type="number" ~defaultValue={spec.steps.map(|n|n.to_string()).unwrap_or_default()}/></label>
                    <label>{lang.t("จำกัด VRAM (GiB) ", "VRAM limit (GiB) ")}<input name="budget" type="number" min="3" max="32" ~defaultValue={spec.vram_gib.map(|n|n.to_string()).unwrap_or_default()}/></label>
                    <label>{lang.t("จำกัด RAM (GiB) ", "RAM limit (GiB)")}<input name="ram" type="number" min="8" max="128" ~defaultValue={spec.ram_gib.map(|n|n.to_string()).unwrap_or_default()}/></label>
                </div>
            </div>
        </>
    }
}

/// The mode "Auto" picks from what the clip was given: both end frames, a first frame, references, or words only.
fn auto_mode(first: bool, last: bool, references: bool) -> Mode {
    match (first, last, references) {
        (true, true, _) => Mode::FirstLast,
        (true, false, _) => Mode::ImageVideo,
        (false, _, true) => Mode::Reference,
        _ => Mode::TextVideo,
    }
}

/// 480P and 720P in the clip's own shape, plus its current size when that is neither.
fn resolutions(width: u16, height: u16) -> Vec<(String, (u16, u16))> {
    let ratio = f64::from(width) / f64::from(height.max(1));
    let aspect = if ratio > 2.0 {
        Aspect::Scope
    } else if ratio > 1.1 {
        Aspect::Wide
    } else if ratio < 0.9 {
        Aspect::Vertical
    } else {
        Aspect::Square
    };
    let mut sizes: Vec<(String, (u16, u16))> = [("480P", FilmResolution::P480), ("720P", FilmResolution::P720)]
        .into_iter()
        .map(|(label, size)| (label.to_owned(), size.render_size(aspect)))
        .collect();
    if !sizes.iter().any(|(_, size)| *size == (width, height)) {
        sizes.push((format!("{width}×{height}"), (width, height)));
    }
    sizes
}

fn spec(d: &FormData) -> RenderSpec {
    let mode: Mode = if field(d, "mode") == "auto" {
        auto_mode(optional(d, "first").is_some(), optional(d, "last").is_some(), !lines(&field(d, "references")).is_empty())
    } else {
        serde_json::from_value(Value::String(field(d, "mode"))).unwrap_or_default()
    };
    let (width, height) = field(d, "res")
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((number(d, "width", 1280), number(d, "height", 720)));
    let audio: Audio = serde_json::from_value(Value::String(field(d, "audio"))).unwrap_or_default();
    RenderSpec {
        mode,
        audio,
        prompt: field(d, "prompt"),
        negative: field(d, "negative"),
        width,
        height,
        seconds: number(d, "seconds", 3),
        seed: number(d, "seed", -1),
        references: lines(&field(d, "references")),
        loras: lines(&field(d, "loras")),
        first_frame: (!mode.is_still() && !mode.is_canvas_repair() && !mode.is_upscale())
            .then(|| optional(d, "first"))
            .flatten(),
        last_frame: (!mode.is_still() && !mode.is_canvas_repair() && !mode.is_upscale())
            .then(|| optional(d, "last"))
            .flatten(),
        input: (mode == Mode::EditStill || mode.is_canvas_repair() || mode.is_upscale())
            .then(|| optional(d, "source"))
            .flatten(),
        mask: mode
            .is_canvas_repair()
            .then(|| optional(d, "mask"))
            .flatten(),
        audio_file: (audio == Audio::External)
            .then(|| optional(d, "audio_file"))
            .flatten(),
        steps: field(d, "steps").parse().ok(),
        vram_gib: field(d, "budget").parse().ok(),
        ram_gib: field(d, "ram").parse().ok(),
        options: RenderOptions { model: optional(d, "model"), ..RenderOptions::default() },
        ..RenderSpec::default()
    }
}
