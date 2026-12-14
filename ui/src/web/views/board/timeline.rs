// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Timeline Editor: the episode's clips left to right, each tile as wide as its length, grouped
//! by scene. Click a tile to open it above, drag it with the mouse to move it (pointer events: the
//! window's own file drop takes HTML drag events on Windows), click the mark between two tiles to
//! choose how they join, and play the chosen takes one after another.

use super::*;
use std::{cell::Cell, rc::Rc};

/// Pixels per second of a tile, the person's zoom; a tile is never narrower than `MIN_TILE`.
pub(super) const ZOOMS: [u32; 4] = [8, 14, 22, 34];
const MIN_TILE: u32 = 112;
const MAX_TILE: u32 = 640;

/// The dragged clip and where it would land: (scene, position among all its clips).
pub(super) type Hover = Option<(Id, Option<(Id, usize)>)>;

/// A press on a tile: which clip, where it sits, where the pointer went down, and whether it moved.
#[derive(Clone, Copy)]
pub(super) struct Press {
    shot: Id,
    scene: Id,
    index: usize,
    x: i32,
    y: i32,
    moving: bool,
}

/// Where every tile and row sat when a drag began, in the track's own coordinates (x counted
/// from the start of the scrolled content). The tiles then slide aside to show where the clip will
/// land, so the drop is worked out on these places, not on the moving tiles.
#[derive(Clone, Copy)]
struct Slot {
    scene: Id,
    /// The clip's position in its scene, or the scene's clip count for a row's empty end.
    index: usize,
    clip: bool,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

#[derive(Default)]
struct Drag {
    slots: Vec<Slot>,
    /// How far the other tiles slide to make room: the lifted tile and the space after it.
    room: f64,
    /// The lifted clip's picture and name, drawn under the pointer.
    picture: Option<String>,
    title: String,
}

thread_local! {
    static DRAG: std::cell::RefCell<Drag> = std::cell::RefCell::new(Drag::default());
}

fn scroll_area() -> Option<web_sys::Element> {
    web_sys::window()?.document()?.query_selector(".tl-scroll").ok().flatten()
}

/// Notes where every tile and row is, as the drag begins.
fn snapshot(shot: Id) {
    let Some(area) = scroll_area() else { return };
    let base = area.get_bounding_client_rect().left() - f64::from(area.scroll_left());
    let mut drag = Drag::default();
    let place = |element: &web_sys::Element, clip: bool| -> Option<Slot> {
        let rect = element.get_bounding_client_rect();
        Some(Slot {
            scene: element.get_attribute("data-scene-id")?.parse().ok()?,
            index: element.get_attribute(if clip { "data-index" } else { "data-count" })?.parse().ok()?,
            clip,
            left: rect.left() - base,
            right: rect.right() - base,
            top: rect.top(),
            bottom: rect.bottom(),
        })
    };
    let nodes = |selector: &str| -> Vec<web_sys::Element> {
        area.query_selector_all(selector).map_or_else(|_| Vec::new(), |list| {
            (0..list.length()).filter_map(|i| list.item(i)?.dyn_into::<web_sys::Element>().ok()).collect()
        })
    };
    let tiles = nodes("[data-clip-id]");
    for tile in &tiles {
        if let Some(slot) = place(tile, true) {
            drag.slots.push(slot);
        }
        if tile.get_attribute("data-clip-id").as_deref() == Some(&shot.to_string()) {
            drag.title = tile.get_attribute("title").unwrap_or_default();
            drag.picture = tile.query_selector("img").ok().flatten().and_then(|img| img.get_attribute("src"));
        }
    }
    for row in nodes(".tl-row[data-scene-id]") {
        if let Some(slot) = place(&row, false) {
            drag.slots.push(slot);
        }
    }
    // The room is the lifted tile plus the gap (join mark) that follows a tile.
    let lifted = drag.slots.iter().find(|slot| {
        slot.clip && tiles.iter().any(|tile| {
            tile.get_attribute("data-clip-id").as_deref() == Some(&shot.to_string())
                && tile.get_attribute("data-index").and_then(|i| i.parse().ok()) == Some(slot.index)
                && tile.get_attribute("data-scene-id").and_then(|s| s.parse().ok()) == Some(slot.scene)
        })
    });
    let gap = drag
        .slots
        .windows(2)
        .find(|pair| pair[0].clip && pair[1].clip && pair[0].scene == pair[1].scene)
        .map_or(44.0, |pair| pair[1].left - pair[0].right);
    drag.room = lifted.map_or(0.0, |slot| slot.right - slot.left) + gap;
    DRAG.with(|cell| *cell.borrow_mut() = drag);
}

/// Where a dragged clip lands for a pointer at (x, y): on a clip it takes that clip's place; on a
/// row's empty end it goes last. The flag says it was dropped on a clip.
fn drop_target(x: i32, y: i32) -> Option<(Id, usize, bool)> {
    let area = scroll_area()?;
    let cx = f64::from(x) - area.get_bounding_client_rect().left() + f64::from(area.scroll_left());
    let y = f64::from(y);
    DRAG.with(|cell| {
        let drag = cell.borrow();
        let inside = |slot: &&Slot| cx >= slot.left && cx <= slot.right && y >= slot.top && y <= slot.bottom;
        drag.slots
            .iter()
            .filter(|slot| slot.clip)
            .find(inside)
            .or_else(|| drag.slots.iter().filter(|slot| !slot.clip).find(inside))
            .map(|slot| (slot.scene, slot.index, slot.clip))
    })
}

/// How far a tile slides while another is dragged: left to close the lifted clip's place, right to
/// open one where it will land.
fn slide(scene: Id, index: usize, origin: (Id, usize), landing: Option<(Id, usize)>, count: usize) -> f64 {
    let Some((to_scene, to)) = landing else { return 0.0 };
    let (from_scene, from) = origin;
    let room = DRAG.with(|cell| cell.borrow().room);
    if to_scene == from_scene {
        if scene != from_scene {
            return 0.0;
        }
        let to = to.min(count.saturating_sub(1));
        if from < index && index <= to {
            -room
        } else if to <= index && index < from {
            room
        } else {
            0.0
        }
    } else if scene == to_scene && index >= to {
        room
    } else if scene == from_scene && index > from {
        -room
    } else {
        0.0
    }
}

/// Keeps the lifted clip's picture under the pointer without redrawing the track.
fn move_ghost(x: i32, y: i32) {
    if let Some(ghost) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector(".tl-ghost").ok().flatten())
    {
        let _ = ghost.set_attribute("style", &format!("left:{x}px;top:{y}px"));
    }
}

/// The nearest element matching `selector` from where an event happened. Yew listens on the app's
/// root, so `current_target` is that root, not the element the handler is written on.
fn event_element(event: &web_sys::Event, selector: &str) -> Option<web_sys::Element> {
    event.target()?.dyn_into::<web_sys::Element>().ok()?.closest(selector).ok().flatten()
}

/// What the track needs from the desk.
pub(super) struct Track<'a> {
    pub visible: &'a [VisibleScene<'a>],
    pub active: Option<DeskView>,
    pub switch: &'a Callback<DeskView>,
    pub zoom: &'a UseStateHandle<usize>,
    /// The pointer pressed on a tile; it becomes a drag once it moves a few pixels.
    pub press: &'a Rc<Cell<Option<Press>>>,
    /// The tile being dragged and where it would land (scene, position among all its clips).
    pub hover: &'a UseStateHandle<Hover>,
    /// The open join menu: the clip, and where on screen to show it.
    pub join_menu: &'a UseStateHandle<Option<(Id, f64, f64)>>,
    pub playing: &'a UseStateHandle<Option<usize>>,
    /// Search, filter and the episode's options.
    pub tools: Html,
}

/// The chosen take of each clip that has a video, in episode order (skipped scenes left out).
pub(super) fn reel(scenes: &[Scene]) -> Vec<(Id, String, String)> {
    scenes
        .iter()
        .filter(|scene| !scene.skipped)
        .flat_map(|scene| &scene.shots)
        .filter_map(|shot| {
            selected(shot)
                .filter(|take| take.duration > 0.0)
                .map(|take| (shot.id, shot.title.clone(), take.artifact.clone()))
        })
        .collect()
}

fn seconds_of(shot: &Shot) -> f64 {
    selected(shot)
        .filter(|take| take.duration > 0.0)
        .map_or(f64::from(shot.spec.seconds), |take| take.duration)
}

pub(super) fn track(props: &DeskProps, track: Track<'_>) -> Html {
    let lang = props.lang;
    let zoom = ZOOMS[(**track.zoom).min(ZOOMS.len() - 1)];
    let total: f64 = props
        .scenes
        .iter()
        .filter(|scene| !scene.skipped)
        .flat_map(|scene| &scene.shots)
        .map(seconds_of)
        .sum();
    let reel = reel(&props.scenes);
    // Episode order of every clip, to know which one is the very first (it always starts fresh).
    let first_clip = props
        .scenes
        .iter()
        .filter(|scene| !scene.skipped)
        .flat_map(|scene| &scene.shots)
        .find(|shot| !shot.spec.still_output())
        .map(|shot| shot.id);
    let pointer_down = |shot: &Shot, scene: Id, index: usize| {
        let press = track.press.clone();
        let shot = shot.id;
        Callback::from(move |event: PointerEvent| {
            if event.button() == 0 {
                press.set(Some(Press { shot, scene, index, x: event.client_x(), y: event.client_y(), moving: false }));
            }
        })
    };
    let pointer_move = {
        let press = track.press.clone();
        let hover = track.hover.clone();
        Callback::from(move |event: PointerEvent| {
            let Some(mut held) = press.get() else { return };
            let (x, y) = (event.client_x(), event.client_y());
            if !held.moving {
                if (x - held.x).abs() + (y - held.y).abs() < 7 {
                    return;
                }
                held.moving = true;
                press.set(Some(held));
                snapshot(held.shot);
                if let Some(area) = event_element(&event, ".tl-scroll") {
                    let _ = area.set_pointer_capture(event.pointer_id());
                }
            }
            // Near either edge the track scrolls along with the pointer.
            if let Some(area) = event_element(&event, ".tl-scroll") {
                let rect = area.get_bounding_client_rect();
                let x = f64::from(x);
                if x < rect.left() + 48.0 {
                    area.set_scroll_left(area.scroll_left() - 14);
                } else if x > rect.right() - 48.0 {
                    area.set_scroll_left(area.scroll_left() + 14);
                }
            }
            move_ghost(x, y);
            let next = Some((held.shot, drop_target(x, y).map(|(scene, index, _)| (scene, index))));
            if *hover != next {
                hover.set(next);
            }
        })
    };
    let pointer_up = {
        let press = track.press.clone();
        let hover = track.hover.clone();
        let fire = props.fire.clone();
        Callback::from(move |event: PointerEvent| {
            let Some(held) = press.take() else { return };
            hover.set(None);
            if !held.moving {
                return;
            }
            if let Some((scene, mut index, on_clip)) = drop_target(event.client_x(), event.client_y()) {
                // The server takes the moved clip out first, so in its own scene the end of the
                // row is one place sooner; a clip's own index already lands it on the far side.
                if scene == held.scene && held.index < index && !on_clip {
                    index -= 1;
                }
                if scene != held.scene || index != held.index {
                    fire.emit(Action::new("move_shot", json!({"shot": held.shot, "scene": scene, "index": index})));
                }
            }
        })
    };
    let pointer_cancel = {
        let press = track.press.clone();
        let hover = track.hover.clone();
        Callback::from(move |_: PointerEvent| {
            press.set(None);
            hover.set(None);
        })
    };
    let landing = track.hover.and_then(|(_, target)| target);
    // Where the lifted clip came from: a later clip in the same scene is marked on its far side.
    let origin = track.press.get().map(|held| (held.scene, held.index));
    let lifted = track.hover.map(|(shot, _)| shot);
    let playing_id = track.playing.and_then(|index| reel.get(index).map(|(id, _, _)| *id));
    let (clips, passed) = approved(&props.scenes);
    let export_ready = clips > 0 && passed == clips;
    html! {
        <section class="tl-track" aria-label={lang.t("ไทม์ไลน์ของตอน", "Episode timeline")}>
            <div class="tl-toolbar">
                <small class="muted" title={lang.t("ลากคลิปไปวางบนคลิปอื่นเพื่อย้าย · คลิกเครื่องหมายระหว่างคลิปเพื่อเปลี่ยนการต่อ", "Drop a clip on another to move it · click the mark between clips to change the join")}>{format!("{} · {} {}", clock(total), reel.len(), lang.t("คลิป", "clips"))}</small>
                // One button: plays the episode, and stops it when pressed again.
                <button type="button" class={classes!("small", if track.playing.is_some() { "danger" } else { "primary" })}
                    disabled={reel.is_empty()} aria-pressed={track.playing.is_some().to_string()}
                    onclick={let playing = track.playing.clone(); move |_| playing.set(if playing.is_some() { None } else { Some(0) })}>
                    {if track.playing.is_some() { lang.t("■ หยุดเล่น", "■ Stop") } else { lang.t("▶ เล่นทั้งตอน", "▶ Play all") }}
                </button>
                <button type="button" class="small" disabled={!export_ready}
                    title={if export_ready {
                        lang.t("ต่อเทคที่เลือกของทุกคลิปตามลำดับบนไทม์ไลน์ แล้วบันทึกเป็น MP4 ใน Folder Output", "Joins every clip's chosen take in timeline order and saves an MP4 to Folder Output")
                    } else {
                        lang.t("ทุกคลิปต้องมีเทคที่เลือกและผ่านตรวจก่อน (กด \"ให้ผ่านตรวจ\" ที่คลิป)", "Every clip needs a chosen take that passed review first (Approve take on the clip)")
                    }}
                    onclick={action_result(&props.fire, "export_episode", json!({"episode": props.episode.id, "subtitles": null}), ResultTarget::Output)}>
                    {lang.t("⬇ MP4", "⬇ MP4")}
                </button>
                <small class={classes!("tl-pass", export_ready.then_some("ok"))}>{format!("{} {passed}/{clips}", lang.t("ผ่านตรวจ", "approved"))}</small>
                <button type="button" class="small ghost" title={lang.t("เปิดโฟลเดอร์ของตอนนี้ (คลิปและไฟล์ส่งออก)", "Open this episode's folder (clips and exports)")}
                    onclick={crate::web::folders::open_folder("episode", Some(props.episode.id))}
                    aria-label={lang.t("เปิดโฟลเดอร์ตอน", "Open the episode folder")}>{"📂"}</button>
                <span class="tl-grow"></span>
                <div class="tl-tools">{track.tools.clone()}</div>
                <div class="tl-zoom" role="group" aria-label={lang.t("ซูมไทม์ไลน์", "Timeline zoom")}>
                    <button type="button" class="small ghost" disabled={**track.zoom == 0} title={lang.t("ย่อ", "Zoom out")}
                        onclick={let zoom = track.zoom.clone(); move |_| zoom.set(zoom.saturating_sub(1))}>{"−"}</button>
                    <button type="button" class="small ghost" disabled={**track.zoom + 1 >= ZOOMS.len()} title={lang.t("ขยาย", "Zoom in")}
                        onclick={let zoom = track.zoom.clone(); move |_| zoom.set((*zoom + 1).min(ZOOMS.len() - 1))}>{"+"}</button>
                </div>
            </div>
            <div class={classes!("tl-scroll", lifted.is_some().then_some("dragging"))}
                onpointermove={pointer_move} onpointerup={pointer_up} onpointercancel={pointer_cancel}>
                {for track.visible.iter().map(|group| {
                    let scene = group.scene;
                    let scene_on = track.active == Some(DeskView::Scene(scene.id));
                    html! {
                        <div key={scene.id} class={classes!("tl-scene", scene.skipped.then_some("skipped"))}>
                            <button type="button" class={classes!("tl-scene-label", scene_on.then_some("on"))}
                                onclick={choose_view(track.switch, DeskView::Scene(scene.id))}
                                title={if scene.skipped { lang.t("ซีนนี้ไม่รวมในการส่งออก", "Not in the export") } else { "" }}>
                                <b>{format!("S{:02}", scene.number)}</b>{" "}{&scene.title}
                            </button>
                            <div class={classes!("tl-row", (landing == Some((scene.id, scene.shots.len()))).then_some("drop-end"))}
                                data-scene-id={scene.id.to_string()} data-count={scene.shots.len().to_string()}>
                                {for group.clips.iter().map(|shot| {
                                    let index = scene.shots.iter().position(|item| item.id == shot.id).unwrap_or(0);
                                    html! {
                                        <>
                                            {join_mark(props, shot, first_clip == Some(shot.id), track.join_menu)}
                                            {tile(props, shot, scene, index, zoom, &track, playing_id == Some(shot.id), Tile {
                                                down: pointer_down(shot, scene.id, index),
                                                lifted: lifted == Some(shot.id),
                                                shift: match (lifted, origin) {
                                                    (Some(_), Some(origin)) => slide(scene.id, index, origin, landing, scene.shots.len()),
                                                    _ => 0.0,
                                                },
                                            })}
                                        </>
                                    }
                                })}
                                <button type="button" class="tl-add" title={lang.t("เพิ่มคลิปในซีนนี้", "Add a clip to this scene")}
                                    onclick={choose_view(track.switch, DeskView::AddClip(scene.id))}>{"+"}</button>
                            </div>
                        </div>
                    }
                })}
                <button type="button" class="tl-add tl-add-scene" onclick={choose_view(track.switch, DeskView::AddScene { start_clip: true })}>
                    {lang.t("+ ซีนใหม่", "+ New scene")}
                </button>
            </div>
            {join_menu(props, track.join_menu)}
            if lifted.is_some() {
                // The lifted clip under the pointer (moved by the pointer handler, not redrawn).
                {DRAG.with(|cell| {
                    let drag = cell.borrow();
                    let (x, y) = track.press.get().map_or((0, 0), |held| (held.x, held.y));
                    html! {
                        <div class="tl-ghost" aria-hidden="true" style={format!("left:{x}px;top:{y}px")}>
                            if let Some(src) = &drag.picture { <img src={src.clone()} alt=""/> }
                            <small>{drag.title.clone()}</small>
                        </div>
                    }
                })}
            }
        </section>
    }
}

#[allow(clippy::too_many_arguments)]
fn tile(
    props: &DeskProps,
    shot: &Shot,
    scene: &Scene,
    index: usize,
    zoom: u32,
    track: &Track<'_>,
    playing: bool,
    pointer: Tile,
) -> Html {
    let lang = props.lang;
    let take = selected(shot).or_else(|| shot.takes.first());
    let state = props
        .activity
        .get(&shot.id)
        .copied()
        .unwrap_or_else(|| take.map_or(ClipState::Empty, ClipState::from));
    let seconds = seconds_of(shot);
    let width = ((seconds * f64::from(zoom)).round() as u32).clamp(MIN_TILE, MAX_TILE);
    let picture = take.and_then(|take| take.thumbnail.as_ref().or_else(|| (take.duration <= 0.0).then_some(&take.artifact)));
    let on = track.active == Some(DeskView::Clip(shot.id));
    html! {
        <button type="button" key={shot.id} data-clip-id={shot.id.to_string()}
            data-scene-id={scene.id.to_string()} data-index={index.to_string()}
            class={classes!("tl-tile", on.then_some("on"), playing.then_some("playing"), scene.skipped.then_some("off"),
                pointer.lifted.then_some("lifted"))}
            style={if pointer.shift == 0.0 { format!("width:{width}px") } else { format!("width:{width}px;transform:translateX({:.0}px)", pointer.shift) }} aria-current={on.then_some("true")}
            title={format!("{} · {:.1} {}", shot.title, seconds, lang.t("วิ", "s"))}
            onclick={choose_view(track.switch, DeskView::Clip(shot.id))}
            onpointerdown={pointer.down}>
            <span class="tl-pic">
                if let Some(path) = picture { <img src={asset_url(path)} alt="" loading="lazy" draggable="false"/> }
                else { <span class="tl-empty">{"▷"}</span> }
                <span class="tl-marks">
                    {clip_status(state, lang)}
                    if let Some(take) = take { {resolution_badge(take, lang)} }
                </span>
            </span>
            <span class="tl-cap">
                <b>{format!("{:02}.{:02} {}", scene.number, index + 1, shot.title)}</b>
                <small>
                    {format!("{seconds:.1} {} · ", lang.t("วิ", "s"))}
                    {format!("{} {}", shot.takes.len(), lang.t("เทค", "takes"))}
                    <span class="q-id">{format!(" #{}", shot.id)}</span>
                </small>
            </span>
        </button>
    }
}

/// The mark before a clip: ✂ hard cut, ↪ opens on the last frame. A click moves to
/// the next kind; the episode's first clip always starts fresh.
fn join_mark(props: &DeskProps, shot: &Shot, first: bool, menu: &UseStateHandle<Option<(Id, f64, f64)>>) -> Html {
    let lang = props.lang;
    if shot.spec.still_output() {
        return Html::default();
    }
    if first {
        return html! { <span class="tl-join first" title={lang.t("คลิปแรกของตอนเริ่มภาพใหม่เสมอ", "The first clip always starts fresh")}>{"●"}</span> };
    }
    let (icon, now, label) = join_kind(shot, lang);
    let open = {
        let menu = menu.clone();
        let id = shot.id;
        Callback::from(move |event: MouseEvent| {
            let place = event_element(&event, ".tl-join").map(|mark| mark.get_bounding_client_rect());
            menu.set(match (*menu, place) {
                (Some((open, ..)), _) if open == id => None,
                (_, Some(rect)) => Some((id, rect.left() + rect.width() / 2.0, rect.top())),
                _ => None,
            });
        })
    };
    html! {
        <button type="button" class={classes!("tl-join", now)} onclick={open}
            title={format!("{label} · {}", lang.t("คลิกเพื่อเลือกวิธีต่อ", "click to choose the join"))}>{icon}</button>
    }
}

fn join_kind(shot: &Shot, lang: Lang) -> (&'static str, &'static str, &'static str) {
    if shot.continues_from.is_some() {
        ("↪", "last_frame", lang.t("ต่อจากเฟรมท้ายของคลิปก่อน", "Opens on the previous clip's last frame"))
    } else {
        ("✂", "hard_cut", lang.t("Hard cut · เริ่มภาพใหม่", "Hard cut · fresh picture"))
    }
}

/// The two ways to join (Tela's own), shown above the mark that was clicked.
fn join_menu(props: &DeskProps, menu: &UseStateHandle<Option<(Id, f64, f64)>>) -> Html {
    let lang = props.lang;
    let Some((id, x, y)) = **menu else { return Html::default() };
    let Some(shot) = props.scenes.iter().flat_map(|scene| &scene.shots).find(|shot| shot.id == id) else {
        return Html::default();
    };
    let (_, now, _) = join_kind(shot, lang);
    let close = {
        let menu = menu.clone();
        Callback::from(move |_: MouseEvent| menu.set(None))
    };
    let choice = |join: &'static str, label: &'static str, about: &'static str| {
        let pick = {
            let fire = props.fire.clone();
            let menu = menu.clone();
            Callback::from(move |_: MouseEvent| {
                menu.set(None);
                if join != now {
                    fire.emit(Action::new("set_join", json!({"shot": id, "join": join})));
                }
            })
        };
        html! {
            <button type="button" role="menuitemradio" aria-checked={(now == join).to_string()}
                class={classes!((now == join).then_some("on"))} onclick={pick}>
                <b>{label}</b><small>{about}</small>
            </button>
        }
    };
    html! {<>
        <div class="tl-join-backdrop" onclick={close}></div>
        <div class="tl-join-menu" role="menu" style={format!("left:{x:.0}px;top:{y:.0}px")}
            aria-label={lang.t("วิธีต่อจากคลิปก่อน", "How this clip joins the one before")}>
            {choice("hard_cut", "✂ Hard cut", lang.t("เริ่มภาพใหม่ ไม่ต่อจากคลิปก่อน", "Starts a fresh picture"))}
            {choice("last_frame", lang.t("↪ ต่อเฟรมท้าย", "↪ Last frame"), lang.t("เปิดคลิปด้วยเฟรมสุดท้ายของคลิปก่อน", "Opens on the previous clip's last frame"))}
        </div>
    </>}
}

/// A tile's part in dragging: its press handler, and whether it is lifted or has the drop mark.
pub(super) struct Tile {
    down: Callback<PointerEvent>,
    lifted: bool,
    /// How far the tile slides aside while another clip is dragged.
    shift: f64,
}

/// The player of "Play all": the chosen takes one after another, the tile of the one playing lit.
pub(super) fn player(props: &DeskProps, playing: &UseStateHandle<Option<usize>>) -> Html {
    let lang = props.lang;
    let reel = reel(&props.scenes);
    let Some(index) = **playing else { return Html::default() };
    let Some((_, title, file)) = reel.get(index) else { return Html::default() };
    let next = {
        let playing = playing.clone();
        let count = reel.len();
        Callback::from(move |_: Event| playing.set((index + 1 < count).then_some(index + 1)))
    };
    html! {
        <div class="tl-player" role="region" aria-label={lang.t("เล่นทั้งตอน", "Play all")}>
            <div class="tl-player-bar">
                <b>{format!("{}/{} · {title}", index + 1, reel.len())}</b>
                <span class="tl-grow"></span>
                <button type="button" class="small ghost" disabled={index == 0}
                    onclick={let playing = playing.clone(); move |_| playing.set(Some(index.saturating_sub(1)))}>{"⏮"}</button>
                <button type="button" class="small ghost" disabled={index + 1 >= reel.len()}
                    onclick={let playing = playing.clone(); move |_| playing.set(Some(index + 1))}>{"⏭"}</button>
                <button type="button" class="small" onclick={let playing = playing.clone(); move |_| playing.set(None)}>
                    {lang.t("✕ ปิด", "✕ Close")}</button>
            </div>
            <video key={file.clone()} src={asset_url(file)} controls=true autoplay=true onended={next}/>
        </div>
    }
}

/// Size the editor to the screen left below it inside the scrolling page (at least 380 px).
pub(super) fn fit(layout: &NodeRef) {
    let Some(editor) = layout.cast::<web_sys::Element>() else { return };
    let Some(main) = editor.closest("main").ok().flatten() else { return };
    let narrow = web_sys::window()
        .and_then(|window| window.inner_width().ok())
        .and_then(|width| width.as_f64())
        .is_some_and(|width| width <= 650.0);
    if narrow {
        let _ = editor.remove_attribute("style");
        return;
    }
    let top = editor.get_bounding_client_rect().top() - main.get_bounding_client_rect().top()
        + f64::from(main.scroll_top());
    // main keeps 12 px of padding under the editor.
    let height = (f64::from(main.client_height()) - top - 14.0).max(380.0).round();
    let _ = editor.set_attribute("style", &format!("height:{height}px;--tl-h:{height}px"));
    // Whatever still sits under the editor (margins of the sections around it) comes off too.
    let extra = main.scroll_height() - main.client_height();
    if extra > 0 && main.scroll_top() == 0 {
        let height = (height - f64::from(extra)).max(380.0);
        let _ = editor.set_attribute("style", &format!("height:{height}px;--tl-h:{height}px"));
    }
}

/// Video clips of the episode (skipped scenes left out), and how many have a chosen take that passed review.
fn approved(scenes: &[Scene]) -> (usize, usize) {
    let clips: Vec<_> = scenes
        .iter()
        .filter(|scene| !scene.skipped)
        .flat_map(|scene| &scene.shots)
        .filter(|shot| !shot.spec.still_output())
        .collect();
    let passed = clips
        .iter()
        .filter(|shot| {
            selected(shot).is_some_and(|take| !take.stale && take.review == Review::Passed && take.duration > 0.0)
        })
        .count();
    (clips.len(), passed)
}

fn clock(seconds: f64) -> String {
    let whole = seconds.round() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}
