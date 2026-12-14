// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
mod conversation;
mod inspector;
mod notebook;
mod timeline;
use crate::web::visual_qc;
use inspector::{ClipDetails, clip_composer, scene_composer, scene_details};

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

pub struct BoardView<'a> {
    pub board: &'a Board,
    pub series: Option<Id>,
    pub episode: Option<Id>,
    pub aspect: Aspect,
    pub status: Option<&'a RuntimeStatus>,
    pub fire: &'a Fire,
    pub lang: Lang,
}

pub fn scene_board(view: BoardView<'_>) -> Html {
    let BoardView {
        board,
        series,
        episode,
        aspect,
        status,
        fire,
        lang,
    } = view;
    let Some(episode) = board.episodes.iter().find(|ep| Some(ep.id) == episode) else {
        return workspace_start(series, fire, lang.t("Project detail · Timeline Editor", "Project detail · Timeline Editor"), lang);
    };
    let resolution = board
        .projects
        .iter()
        .find(|film| film.id == episode.series_id && Some(episode.id) != board.studio_episode)
        .map_or_else(FilmResolution::default, |film| film.resolution);
    let scenes = board
        .scenes
        .iter()
        .filter(|scene| scene.episode_id == episode.id)
        .cloned()
        .collect::<Vec<_>>();
    let mut jobs = BTreeMap::new();
    for job in board.jobs.iter().filter(|job| job.episode_id == episode.id) {
        let current = jobs.entry(job.shot_id).or_insert(job);
        if (job_activity_rank(job), job.id) > (job_activity_rank(current), current.id) {
            *current = job;
        }
    }
    let activity = jobs
        .into_iter()
        .filter_map(|(id, job)| {
            let state = match job.state.as_str() {
                "queued" => ClipState::Queued,
                "running" | "cancel_requested" => ClipState::Rendering,
                "failed" => ClipState::Failed,
                _ => return None,
            };
            Some((id, state))
        })
        .collect::<BTreeMap<_, _>>();
    html! {
        <EpisodeDesk key={episode.id} episode={episode.clone()} {scenes} {activity} {aspect} {resolution}
            status={status.cloned()} fire={fire.clone()} {lang}/>
    }
}

fn job_activity_rank(job: &Job) -> u8 {
    match job.state.as_str() {
        "running" | "cancel_requested" => 2,
        "queued" => 1,
        _ => 0,
    }
}

#[derive(Properties)]
struct DeskProps {
    episode: Episode,
    scenes: Vec<Scene>,
    activity: BTreeMap<Id, ClipState>,
    aspect: Aspect,
    resolution: FilmResolution,
    status: Option<RuntimeStatus>,
    fire: Fire,
    lang: Lang,
}

impl PartialEq for DeskProps {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

#[derive(Clone, Copy, PartialEq)]
enum DeskView {
    Scene(Id),
    Clip(Id),
    AddScene { start_clip: bool },
    AddClip(Id),
}

#[derive(Clone, Copy, Default, PartialEq)]
enum ClipFilter {
    #[default]
    All,
    Fix,
    Pending,
    Unrendered,
    Approved,
    Hidden,
}

impl ClipFilter {
    const OPTIONS: [Self; 6] = [
        Self::All,
        Self::Fix,
        Self::Pending,
        Self::Unrendered,
        Self::Approved,
        Self::Hidden,
    ];

    fn value(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Fix => "fix",
            Self::Pending => "pending",
            Self::Unrendered => "unrendered",
            Self::Approved => "approved",
            Self::Hidden => "hidden",
        }
    }

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::All => lang.t("ทุกคลิป", "All clips"),
            Self::Fix => lang.t("ต้องแก้", "Needs changes"),
            Self::Pending => lang.t("รอเทค/รอตรวจ", "Waiting"),
            Self::Unrendered => lang.t("ยังไม่มีเทค", "No takes yet"),
            Self::Approved => lang.t("ผ่านแล้ว", "Approved"),
            Self::Hidden => lang.t("ซีนที่ซ่อน", "Hidden scenes"),
        }
    }

    fn includes(self, shot: &Shot) -> bool {
        match self {
            Self::All | Self::Hidden => true,
            Self::Fix => {
                selected(shot).is_some_and(|take| take.stale || take.review == Review::NeedsFix)
            }
            Self::Pending => selected(shot).is_none_or(|take| take.review == Review::Pending),
            Self::Unrendered => shot.takes.is_empty(),
            Self::Approved => {
                selected(shot).is_some_and(|take| !take.stale && take.review == Review::Passed)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClipState {
    Empty,
    Queued,
    Rendering,
    Failed,
    Review,
    Approved,
    NeedsFix,
    Stale,
}

impl ClipState {
    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Empty => lang.t("ยังไม่มีเทค", "No takes yet"),
            Self::Queued => lang.t("รอคิว", "Queued"),
            Self::Rendering => lang.t("กำลังเรนเดอร์", "Rendering"),
            Self::Failed => lang.t("เรนเดอร์ไม่สำเร็จ", "Render failed"),
            Self::Review => lang.t("รอตรวจ", "Needs review"),
            Self::Approved => lang.t("ผ่านแล้ว", "Approved"),
            Self::NeedsFix => lang.t("ต้องแก้", "Needs changes"),
            Self::Stale => lang.t("รอยต่อต้องตรวจใหม่", "Continuity changed"),
        }
    }

    fn tone(self) -> &'static str {
        match self {
            Self::Empty | Self::Review => "neutral",
            Self::Queued | Self::Rendering => "working",
            Self::Approved => "approved",
            Self::Failed | Self::NeedsFix | Self::Stale => "warning",
        }
    }
}

impl From<&Take> for ClipState {
    fn from(take: &Take) -> Self {
        if take.stale {
            return Self::Stale;
        }
        match take.review {
            Review::Pending => Self::Review,
            Review::Passed => Self::Approved,
            Review::NeedsFix => Self::NeedsFix,
        }
    }
}

struct VisibleScene<'a> {
    scene: &'a Scene,
    clips: Vec<&'a Shot>,
}

fn visible_scenes<'a>(
    scenes: &'a [Scene],
    filter: ClipFilter,
    search: &str,
) -> Vec<VisibleScene<'a>> {
    let query = search.trim().to_lowercase();
    scenes
        .iter()
        .filter(|scene| scene.hidden == (filter == ClipFilter::Hidden))
        .filter_map(|scene| {
            let scene_matches = scene.title.to_lowercase().contains(&query);
            let clips = scene
                .shots
                .iter()
                .filter(|shot| {
                    (scene_matches || shot.title.to_lowercase().contains(&query))
                        && filter.includes(shot)
                })
                .collect::<Vec<_>>();
            let show_empty = scene.shots.is_empty()
                && scene_matches
                && matches!(filter, ClipFilter::All | ClipFilter::Hidden);
            (!clips.is_empty() || show_empty).then_some(VisibleScene { scene, clips })
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Creation {
    Scene { id: Id, start_clip: bool },
    Clip { id: Id, scene: Id },
}

impl Creation {
    fn completed(&self, scenes: &[Scene]) -> Option<(DeskView, ClipFilter)> {
        let (view, hidden) = match self {
            Self::Scene { id, start_clip } => {
                let scene = scenes.iter().find(|scene| scene.id == *id)?;
                let view = if *start_clip {
                    DeskView::AddClip(scene.id)
                } else {
                    DeskView::Scene(scene.id)
                };
                (view, scene.hidden)
            }
            Self::Clip { id, scene } => {
                let scene = scenes.iter().find(|item| item.id == *scene)?;
                let shot = scene.shots.iter().find(|shot| shot.id == *id)?;
                (DeskView::Clip(shot.id), scene.hidden)
            }
        };
        Some((
            view,
            if hidden {
                ClipFilter::Hidden
            } else {
                ClipFilter::All
            },
        ))
    }
}

#[derive(Clone)]
struct CreationTracker {
    result: UseStateHandle<Option<Creation>>,
    revision: Rc<RefCell<u64>>,
}

impl CreationTracker {
    fn cancel(&self) {
        let mut revision = self.revision.borrow_mut();
        *revision = revision.wrapping_add(1);
        self.result.set(None);
    }

    fn on_created(&self, item: impl Fn(Id) -> Creation + 'static) -> Callback<Id> {
        let revision = *self.revision.borrow();
        let tracker = self.clone();
        Callback::from(move |id| {
            if *tracker.revision.borrow() == revision {
                tracker.result.set(Some(item(id)));
            }
        })
    }
}

#[function_component(EpisodeDesk)]
fn episode_desk(props: &DeskProps) -> Html {
    let lang = props.lang;
    let query = use_state(String::new);
    let filter = use_state(ClipFilter::default);
    let focus = use_state(|| None::<DeskView>);
    let mobile_inspector = use_state(|| false);
    let batch = use_state(|| false);
    let selection = use_state(BTreeSet::<Id>::new);
    // The timeline opens at its smallest zoom, so the whole episode shows at once.
    let zoom = use_state(|| 0_usize);
    let press = (*use_memo((), |_| std::rc::Rc::new(std::cell::Cell::new(None::<timeline::Press>)))).clone();
    let hover = use_state(|| timeline::Hover::None);
    let join_menu = use_state(|| None::<(Id, f64, f64)>);
    let playing = use_state(|| None::<usize>);
    let creation = CreationTracker {
        result: use_state(|| None::<Creation>),
        revision: use_mut_ref(|| 0_u64),
    };
    let layout = use_node_ref();
    let back = use_node_ref();
    let previously_inspected = use_mut_ref(|| false);
    let visible = visible_scenes(&props.scenes, *filter, &query);
    let completed = (*creation.result).and_then(|request| request.completed(&props.scenes));
    {
        let focus = focus.clone();
        let query = query.clone();
        let filter = filter.clone();
        let created = creation.result.clone();
        use_effect_with(completed, move |result| {
            if let Some((view, shown)) = *result {
                created.set(None);
                focus.set(Some(view));
                query.set(String::new());
                filter.set(shown);
            }
        });
    }
    {
        // The Timeline Editor fills the rest of the screen: player and details above, clips below.
        let layout = layout.clone();
        use_effect(move || timeline::fit(&layout));
    }
    {
        let layout = layout.clone();
        use_effect_with((), move |_| {
            let window = web_sys::window();
            let resize = Closure::<dyn Fn()>::new(move || timeline::fit(&layout));
            if let Some(window) = &window {
                let _ = window.add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
            }
            move || {
                if let Some(window) = window {
                    let _ = window.remove_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
                }
            }
        });
    }
    {
        let layout = layout.clone();
        let back = back.clone();
        use_effect_with(*mobile_inspector, move |&open| {
            let previous = previously_inspected.replace(open);
            let narrow = web_sys::window()
                .and_then(|window| window.inner_width().ok())
                .and_then(|width| width.as_f64())
                .is_some_and(|width| width <= 650.0);
            if !narrow || open == previous {
                return;
            }
            if open {
                if let Some(button) = back.cast::<web_sys::HtmlElement>() {
                    let _ = button.focus();
                }
            } else if let Some(item) = layout.cast::<web_sys::Element>().and_then(|layout| {
                layout
                    .query_selector(
                        ".clip-row[aria-current=true], .clip-group-label[aria-pressed=true]",
                    )
                    .ok()
                    .flatten()
                    .or_else(|| layout.query_selector("#episode-clip-search").ok().flatten())?
                    .dyn_into::<web_sys::HtmlElement>()
                    .ok()
            }) {
                let _ = item.focus();
            }
        });
    }
    let switch = {
        let focus = focus.clone();
        let creation = creation.clone();
        let mobile = mobile_inspector.clone();
        Callback::from(move |view| {
            creation.cancel();
            focus.set(Some(view));
            mobile.set(true);
        })
    };
    let active = focus
        .filter(|view| match view {
            DeskView::Clip(id) => visible
                .iter()
                .any(|group| group.clips.iter().any(|shot| shot.id == *id)),
            DeskView::Scene(id) => visible.iter().any(|group| group.scene.id == *id),
            _ => true,
        })
        .or_else(|| {
            visible
                .iter()
                .find_map(|group| group.clips.first().map(|shot| DeskView::Clip(shot.id)))
                .or_else(|| visible.first().map(|group| DeskView::Scene(group.scene.id)))
        });
    let scene_for = |clip| {
        props.scenes.iter().find_map(|scene| {
            scene
                .shots
                .iter()
                .find(|shot| shot.id == clip)
                .map(|shot| (scene, shot))
        })
    };
    let add_clip = match active {
        Some(DeskView::Clip(id)) => scene_for(id).map(|(scene, _)| scene.id),
        Some(DeskView::Scene(id) | DeskView::AddClip(id)) => Some(id),
        _ => None,
    }
    .or_else(|| {
        props
            .scenes
            .iter()
            .find(|scene| !scene.hidden && !scene.skipped)
            .map(|scene| scene.id)
    })
    .or_else(|| props.scenes.first().map(|scene| scene.id))
    .map_or(DeskView::AddScene { start_clip: true }, DeskView::AddClip);

    let total = props
        .scenes
        .iter()
        .map(|scene| scene.shots.len())
        .sum::<usize>();
    let included = props
        .scenes
        .iter()
        .filter(|scene| !scene.skipped)
        .flat_map(|scene| &scene.shots);
    let approved = included
        .clone()
        .filter(|shot| {
            selected(shot).is_some_and(|take| !take.stale && take.review == Review::Passed)
        })
        .count();
    let body = match active {
        Some(DeskView::Clip(id)) => scene_for(id).map(|(scene, shot)| {
            let source = shot.continues_from.and_then(|id| scene_for(id).map(|(_, source)| source));
            html! {
                <ClipDetails key={shot.id} scene={scene.title.clone()} skipped={scene.skipped} shot={shot.clone()}
                    continuity={source.map(|item| (item.title.clone(), selected(item).is_none_or(|take|take.stale || take.tail.is_none())))}
                    activity={props.activity.get(&shot.id).copied()} status={props.status.clone()}
                    fire={props.fire.clone()}
                    series={props.episode.series_id} {lang}/>
            }
        }).unwrap_or_default(),
        Some(DeskView::Scene(id)) => props.scenes.iter().find(|scene| scene.id == id).map(|scene| {
            scene_details(props, scene, &switch)
        }).unwrap_or_default(),
        Some(DeskView::AddScene { start_clip }) => scene_composer(props, start_clip, &creation),
        Some(DeskView::AddClip(id)) => clip_composer(props, id, &switch, &creation),
        None => html!{<div class="clip-empty">
            <h3>{lang.t("เลือกคลิปเพื่อเปิดดู", "Choose a clip to inspect")}</h3>
            <p>{lang.t("เลือกคลิปจากรายการเพื่อดูพรีวิวและเทคทั้งหมด", "Select a clip in the list to see its preview and takes.")}</p>
        </div>},
    };

    let tools = html! {<>
        <div class="clip-search">
                        <label class="visually-hidden" for="episode-clip-search">{lang.t("ค้นหาซีนหรือคลิป", "Find a scene or clip")}</label>
                        <input id="episode-clip-search" type="search" value={(*query).clone()} placeholder={lang.t("ค้นหา", "Find")}
                            oninput={let query=query.clone(); let selection=selection.clone(); move |event: InputEvent| {
                                query.set(event.target_unchecked_into::<web_sys::HtmlInputElement>().value());
                                selection.set(BTreeSet::new());
                            }}/>
                        <label class="visually-hidden" for="episode-clip-filter">{lang.t("กรองตามสถานะคลิป", "Filter by clip status")}</label>
                        <select id="episode-clip-filter" onchange={
                            let filter=filter.clone(); let selection=selection.clone(); move |event:Event| {
                                let value=event.target_unchecked_into::<HtmlSelectElement>().value();
                                filter.set(ClipFilter::OPTIONS.into_iter().find(|item| item.value()==value).unwrap_or_default());
                                selection.set(BTreeSet::new());
                            }
                        }>
                            {for ClipFilter::OPTIONS.into_iter().map(|item| html!{
                                <option value={item.value()} selected={*filter==item}>{item.label(lang)}</option>
                            })}
                        </select>
                    </div>
        {episode_actions(props, included.count(), &switch, &batch, &selection)}
    </>};
    html! {
        <section class="episode-desk story-page">
            // An empty episode keeps its own toolbar; otherwise these tools sit on the timeline.
            if props.scenes.is_empty() {
            <header class="episode-desk-heading">
                <p>{format!("{} {} · {} {}", total, lang.t("คลิป", "clips"), approved, lang.t("ผ่านตรวจแล้ว", "approved"))}</p>
                <div class="episode-desk-tools">
                    
                    <button type="button" class="primary" onclick={choose_view(&switch, add_clip)}>
                        {lang.t("+ เพิ่มคลิป", "+ Add clip")}
                    </button>
                </div>
            </header>
            }
            if *batch {
                {batch_actions(props, &visible, &selection)}
            }
            if props.scenes.is_empty() && active.is_none() {
                <div class="clip-empty panel episode-empty">
                    <h3>{lang.t("ตอนนี้ยังไม่มีคลิป", "This episode has no clips yet")}</h3>
                    <p>{lang.t("เพิ่มคลิปแล้วตั้งชื่อซีนแรก เพื่อให้คลิปของตอนรวมเป็นกลุ่ม", "Add your first clip and name its scene to keep related clips together.")}</p>
                </div>
            } else {
                <div class="episode-desk-layout tl-editor" ref={layout} data-inspector={mobile_inspector.to_string()}
                    data-aspect={if matches!(props.aspect, Aspect::Vertical) { "portrait" } else { "landscape" }}>
                    if *batch {
                        <aside class="clip-index tl-batch" aria-label={lang.t("เลือกคลิปหลายอัน", "Select several clips")}>
                            {for visible.iter().map(|group| clip_group(group, active, &switch, Some(&selection), props))}
                        </aside>
                    }
                    <section class="clip-inspector tl-stage" aria-label={lang.t("รายละเอียดคลิป", "Clip details")}>
                        {timeline::player(props, &playing)}
                        <div class="clip-return-bar">
                            <button class="clip-mobile-back" ref={back} type="button" onclick={
                                let mobile=mobile_inspector.clone();
                                let focus=focus.clone();
                                let creation=creation.clone();
                                move |_| {
                                    if matches!(*focus,Some(DeskView::AddClip(_) | DeskView::AddScene { .. })) {
                                        creation.cancel();
                                        focus.set(None);
                                    }
                                    mobile.set(false);
                                }
                            }>{lang.t("← รายการคลิป", "← Clip list")}</button>
                            if matches!(active,Some(DeskView::AddClip(_) | DeskView::AddScene { .. })) {
                                <button type="button" onclick={
                                    let focus=focus.clone();
                                    let mobile=mobile_inspector.clone();
                                    let creation=creation.clone();
                                    move |_| { creation.cancel(); focus.set(None); mobile.set(false); }
                                }>{lang.t("ปิดฟอร์ม", "Close form")}</button>
                            }
                        </div>
                        {body}
                    </section>
                    if visible.is_empty() {
                        <p class="clip-index-empty">{lang.t("ไม่พบคลิปตามคำค้นหรือตัวกรองนี้", "No clips match this search or filter.")}</p>
                    }
                    {timeline::track(props, timeline::Track {
                        visible: &visible,
                        active,
                        switch: &switch,
                        zoom: &zoom,
                        press: &press,
                        hover: &hover,
                        join_menu: &join_menu,
                        playing: &playing,
                        tools,
                    })}
                </div>
            }
        </section>
    }
}

fn choose_view(switch: &Callback<DeskView>, view: DeskView) -> Callback<MouseEvent> {
    let switch = switch.clone();
    Callback::from(move |_| switch.emit(view))
}

fn episode_actions(
    props: &DeskProps,
    clips: usize,
    switch: &Callback<DeskView>,
    batch: &UseStateHandle<bool>,
    selection: &UseStateHandle<BTreeSet<Id>>,
) -> Html {
    let lang = props.lang;
    let fire = &props.fire;
    let Episode {
        id,
        auto_qc: qc,
        automatic_repair: repair,
        hunt_seeds,
        hunt_takes,
        ..
    } = props.episode;
    html! {
        <>
        // Small toolbar buttons for whole-episode work.
        <button type="button" class="small" title={lang.t("เพิ่มซีนใหม่ท้ายตอน", "Add a scene at the end of the episode")}
            onclick={let switch=switch.clone(); move |_| switch.emit(DeskView::AddScene {start_clip:false})}>{lang.t("+ ซีน", "+ Scene")}</button>
        <button type="button" class="small" disabled={clips==0} aria-pressed={batch.to_string()}
            title={lang.t("เลือกหลายคลิปเพื่อเรนเดอร์หรือลบพร้อมกัน", "Select several clips to render or delete together")}
            onclick={let batch = batch.clone(); let selection = selection.clone(); move |_| { batch.set(!*batch); selection.set(BTreeSet::new()); }}>
            {lang.t("☑ หลายคลิป", "☑ Batch")}</button>
        <button type="button" class="small" disabled={clips==0} onclick={action(fire,"enqueue_episode",json!({"episode":id}))}
            title={lang.t("เรนเดอร์ทุกคลิปที่ยังไม่มีเทคใช้ได้: ยังไม่เลือกเทค เทคเก่ากว่าสเปก หรือเทคที่ตรวจว่าต้องแก้ เทคที่รอตรวจจะไม่ถูกเรนเดอร์ซ้ำ",
                "Render every clip without a usable take: none chosen, out of date, or reviewed as needs fix. Takes waiting for review are left alone.")}>
            {lang.t("⟳ เรนเดอร์ที่ขาด", "⟳ Render missing")}</button>
        <details class="episode-options">
            <summary title={lang.t("Smart Audit และการล่า Seed / Take ของตอนนี้", "Smart Audit and the seed / take hunt of this episode")}>{lang.t("⚙ ล่า Seed", "⚙ Hunt")}</summary>
            <div class="episode-options-body">
                <notebook::HuntOptions {lang} fire={fire.clone()} episode={id} audit={qc} hunt={repair} seeds={hunt_seeds} takes={hunt_takes}/>
            </div>
        </details>
        </>
    }
}

fn batch_actions(
    props: &DeskProps,
    visible: &[VisibleScene<'_>],
    selection: &UseStateHandle<BTreeSet<Id>>,
) -> Html {
    let lang = props.lang;
    let id = props.episode.id;
    let available = visible
        .iter()
        .filter(|group| !group.scene.skipped)
        .flat_map(|group| group.clips.iter().copied())
        .collect::<Vec<_>>();
    let chosen = available
        .iter()
        .copied()
        .filter(|shot| selection.contains(&shot.id));
    let selected_ids = chosen.clone().map(|shot| shot.id).collect::<Vec<_>>();
    let eligible = chosen.filter_map(|shot| {
        selected(shot)
            .filter(|take| !take.stale)
            .map(|take| (shot.id, take))
    });
    let relay = eligible
        .filter(|(_, take)| take.duration > 0.0)
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    // The whole episode: every clip whose chosen take is a current video not upscaled yet.
    let whole = available
        .iter()
        .filter(|shot| selected(shot).is_some_and(|take| !take.stale && take.duration > 0.0 && !take.spec.upscaled()))
        .map(|shot| shot.id)
        .collect::<Vec<_>>();
    let all = available
        .iter()
        .map(|shot| shot.id)
        .collect::<BTreeSet<_>>();
    let all_selected = !all.is_empty() && all.iter().all(|id| selection.contains(id));
    let none_available = all.is_empty();
    html! {<>
        <div class="episode-batch toolbar">
            <button type="button" disabled={none_available} onclick={
                let selection=selection.clone();
                move |_| selection.set(if all_selected { BTreeSet::new() } else { all.clone() })
            }>{if all_selected {lang.t("ล้างที่เลือก", "Clear selection")} else {lang.t("เลือกคลิปที่แสดง", "Select visible clips")}}</button>
            <small role="status">{format!("{} {}", selected_ids.len(), lang.t("คลิปที่เลือก", "clips selected"))}</small>
            <button type="button" disabled={selected_ids.is_empty()} onclick={action(&props.fire,"enqueue_batch",json!({"episode":id,"shots":selected_ids,"upscale":null}))}>{lang.t("เรนเดอร์ที่เลือก", "Render selected")}</button>
            <button type="button" disabled={relay.is_empty() || mode_unavailable(props.status.as_ref(), Mode::RelayVsr)} onclick={action(&props.fire,"enqueue_batch",json!({"episode":id,"shots":relay,"upscale":"relay_vsr"}))}>{lang.t("เพิ่มความละเอียดที่เลือก (RelayVSR)", "Upscale selected (RelayVSR)")}</button>
            <button type="button" disabled={whole.is_empty() || mode_unavailable(props.status.as_ref(), Mode::RelayVsr)}
                title={lang.t("เทคที่ใช้ในตอนของทุกคลิปที่ยังไม่ได้เพิ่มความละเอียด", "The chosen take of every clip not upscaled yet")}
                onclick={action(&props.fire,"enqueue_batch",json!({"episode":id,"shots":whole,"upscale":"relay_vsr"}))}>
                {format!("{} ({})", lang.t("เพิ่มความละเอียดทั้งตอน", "Upscale whole episode"), whole.len())}
            </button>
        </div>
        <conversation::ShotChat key={format!("{id}-{selected_ids:?}")} episode={id} {lang}
            shots={available.iter().filter(|shot| selection.contains(&shot.id)).map(|shot| (shot.id, shot.title.clone())).collect::<Vec<_>>()}/>
    </>}
}

fn clip_group(
    group: &VisibleScene<'_>,
    active: Option<DeskView>,
    switch: &Callback<DeskView>,
    selection: Option<&UseStateHandle<BTreeSet<Id>>>,
    props: &DeskProps,
) -> Html {
    let lang = props.lang;
    let scene = group.scene;
    html! {
        <section class="clip-group" key={scene.id}>
            <button type="button" class="clip-group-label" aria-pressed={(active==Some(DeskView::Scene(scene.id))).to_string()}
                onclick={choose_view(switch, DeskView::Scene(scene.id))}>
                <span>{&scene.title}</span>
                <small>{format!("{} {}", scene.shots.len(), lang.t("คลิป", "clips"))}</small>
            </button>
            if scene.skipped || scene.hidden {
                <small class="clip-group-note">
                    {if scene.skipped { lang.t("ซีนนี้ไม่รวมในการส่งออกตอน", "Scene excluded from episode export") } else { lang.t("ซีนที่ซ่อน", "Hidden scene") }}
                </small>
            }
            <ul>
                {for group.clips.iter().map(|shot| {
                    let latest = selected(shot).or_else(|| shot.takes.first());
                    let state = props.activity.get(&shot.id).copied().unwrap_or_else(||
                        latest.map_or(ClipState::Empty, ClipState::from)
                    );
                    let id=shot.id;
                    let thumbnail=latest.and_then(|take| take.thumbnail.as_ref().or_else(||
                        (take.duration<=0.0).then_some(&take.artifact)
                    ));
                    html!{
                        <li key={id}>
                            {selection.map(|selection| html!{
                                <input type="checkbox" aria-label={format!("{} {}",lang.t("เลือกคลิป", "Select clip"),shot.title)}
                                    checked={selection.contains(&id)} disabled={scene.skipped} onchange={
                                        let selection=selection.clone(); move |_| {
                                            let mut next=(*selection).clone();
                                            if !next.insert(id) { next.remove(&id); }
                                            selection.set(next);
                                        }
                                    }/>
                            }).unwrap_or_default()}
                            <button type="button" class="clip-row" data-clip-id={id.to_string()}
                                aria-current={(active==Some(DeskView::Clip(id))).then_some("true")}
                                onclick={choose_view(switch,DeskView::Clip(id))}>
                                <span class="clip-thumb" aria-hidden="true">
                                    if let Some(path)=thumbnail {<img src={asset_url(path)} alt="" loading="lazy"/>}
                                    else { <span>{"▷"}</span> }
                                </span>
                                <span class="clip-row-info">
                                    <strong>{&shot.title}<span class="q-id">{format!(" #{id}")}</span></strong>
                                    <span class="clip-row-tags">
                                        {clip_status(state, lang)}
                                        if let Some(take) = latest { {resolution_badge(take, lang)} }
                                    </span>
                                </span>
                            </button>
                        </li>
                    }
                })}
            </ul>
            if scene.shots.is_empty() {
                <button type="button" class="clip-add-in-scene" onclick={choose_view(switch,DeskView::AddClip(scene.id))}>{lang.t("+ เพิ่มคลิปในซีนนี้", "+ Add clip to this scene")}</button>
            }
        </section>
    }
}

/// "480P", "720P" … for a take, marked when an upscaler made it.
pub(crate) fn resolution_badge(take: &Take, lang: Lang) -> Html {
    let upscaled = take.spec.upscaled();
    html! {
        <small class={classes!("res-badge", upscaled.then_some("up"))}
            title={if upscaled { lang.t("เพิ่มความละเอียดแล้ว (RelayVSR)", "Upscaled (RelayVSR)") } else { lang.t("ความละเอียดที่เรนเดอร์", "Rendered resolution") }}>
            {take.spec.resolution_label()}{if upscaled { " ↑" } else { "" }}
        </small>
    }
}

fn clip_status(state: ClipState, lang: Lang) -> Html {
    html! {<small class={classes!("clip-state",state.tone())}>{state.label(lang)}</small>}
}

fn mode_unavailable(status: Option<&RuntimeStatus>, mode: Mode) -> bool {
    status.is_none_or(|state| {
        !state.tela_ready
            || !state.model_root_ready
            || !state.media_ready
            || state
                .model_errors
                .iter()
                .any(|(blocked, _)| *blocked == mode)
    })
}

pub(super) fn selected(shot: &Shot) -> Option<&Take> {
    shot.takes
        .iter()
        .find(|take| Some(take.id) == shot.selected_take)
}
