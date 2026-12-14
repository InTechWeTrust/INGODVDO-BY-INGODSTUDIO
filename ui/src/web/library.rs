// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::{
    delete_item::{ConfirmRemoval, DeleteItem, DeleteKind},
    *,
};
use pickers::AssetKind;
use std::collections::HashMap;
use web_sys::{HtmlDialogElement, HtmlElement, HtmlInputElement};

pub(super) struct FilmLinks {
    pub references: Callback<AssetKind>,
    pub director: Callback<MouseEvent>,
    pub edit: Callback<MouseEvent>,
}

pub(super) fn films(
    board: &Board,
    lang: Lang,
    fire: &Fire,
    open_film: Callback<Id>,
    edit_film: Callback<Id>,
    new_film: Callback<MouseEvent>,
) -> Html {
    let studio_series = board
        .studio_episode
        .and_then(|id| board.episodes.iter().find(|episode| episode.id == id))
        .map(|episode| episode.series_id);
    let mut counts = HashMap::new();
    for episode in board
        .episodes
        .iter()
        .filter(|ep| Some(ep.id) != board.studio_episode)
    {
        *counts.entry(episode.series_id).or_insert(0_usize) += 1;
    }
    let cards = board
        .projects
        .iter()
        .filter(|series| Some(series.id) != studio_series || counts.contains_key(&series.id))
        .map(|series| FilmCard {
            id: series.id,
            title: series.title.clone(),
            description: series.description.clone(),
            cover: series.cover.clone(),
            aspect: series.aspect,
            resolution: series.resolution,
            episodes: counts.get(&series.id).copied().unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    html! { <FilmLibrary {cards} {lang} fire={fire.clone()} {open_film} {edit_film} {new_film}/> }
}

#[derive(PartialEq)]
struct FilmCard {
    id: Id,
    title: String,
    description: String,
    cover: Option<String>,
    aspect: Aspect,
    resolution: FilmResolution,
    episodes: usize,
}

#[derive(PartialEq, Properties)]
struct LibraryProps {
    cards: Vec<FilmCard>,
    lang: Lang,
    fire: Fire,
    open_film: Callback<Id>,
    edit_film: Callback<Id>,
    new_film: Callback<MouseEvent>,
}

#[function_component(FilmLibrary)]
fn film_library(props: &LibraryProps) -> Html {
    let search = use_state_eq(String::new);
    let query = search.trim().to_lowercase();
    let lang = props.lang;
    let visible: Vec<_> = props
        .cards
        .iter()
        .filter(|card| {
            query.is_empty()
                || card.title.to_lowercase().contains(&query)
                || card.description.to_lowercase().contains(&query)
        })
        .collect();
    html! {
        <section class="film-library media-library" aria-labelledby="film-library-title">
            <header class="media-library-heading">
                <div>
                    <h1 id="film-library-title">{lang.t("คลังโปรเจ้ค", "Project library")}</h1>
                    <p>{lang.t("เลือกโปรเจ้คที่จะทำต่อ แล้วเปิดตอนที่ต้องการ", "Choose a project and open the episode you want to work on.")}</p>
                </div>
            </header>
            <div class="media-library-controls">
                if !props.cards.is_empty() {
                    <Search query={search} label={lang.t("ค้นหาโปรเจ้ค", "Search projects")}/>
                }
                <button type="button" class="primary media-library-add" data-new-film="true" onclick={props.new_film.clone()}>
                    <span aria-hidden="true">{"+"}</span>{lang.t("สร้างโปรเจ้ค", "Create project")}
                </button>
            </div>
            if visible.is_empty() {
                <p class="media-library-empty" role="status">{if props.cards.is_empty() {
                    lang.t("ยังไม่มีโปรเจ้ค ใช้ปุ่มสร้างโปรเจ้คเพื่อเริ่มเรื่องแรก", "Create your first project to start adding episodes.")
                } else {
                    lang.t("ไม่พบโปรเจ้คตามคำค้น", "No projects match your search.")
                }}</p>
            } else {
                <ul class="film-tiles">
                    {for visible.into_iter().map(|card| {
                        let id = card.id;
                        let open_film = props.open_film.clone();
                        html! {
                            <li key={id}>
                                <FilmCover id={id} title={card.title.clone()} synopsis={card.description.clone()}
                                    cover={card.cover.clone()} aspect={card.aspect} resolution={card.resolution} episodes={card.episodes}
                                    {lang} fire={props.fire.clone()} open_film={props.open_film.clone()} edit_film={props.edit_film.clone()}/>
                                <button type="button" class="film-tile" data-film-id={id.to_string()} onclick={move |_| open_film.emit(id)}>
                                    <span class="film-tile-details">
                                        <strong>{&card.title}</strong>
                                        <span class="film-tile-count">{episode_count(card.episodes, lang)}<FolderSize kind="film" {id}/></span>
                                    </span>
                                </button>
                                <DeleteItem kind={DeleteKind::Film} {id} title={card.title.clone()}
                                    fire={props.fire.clone()} {lang} icon_only=true/>
                            </li>
                        }
                    })}
                </ul>
            }
        </section>
    }
}

pub(super) fn film(
    board: &Board,
    series: Id,
    lang: Lang,
    fire: &Fire,
    open_episode: Callback<(Id, Id)>,
    back: Callback<MouseEvent>,
    links: FilmLinks,
) -> Html {
    let Some(project) = board.projects.iter().find(|project| project.id == series) else {
        return html! {
            <section class="media-library">
                {back_button(lang, back)}
                <p role="status">{lang.t("กำลังเปิดโปรเจ้ค…", "Opening project…")}</p>
            </section>
        };
    };
    let reports: HashMap<_, _> = board
        .reports
        .iter()
        .map(|report| (report.episode_id, report))
        .collect();
    let episodes = board
        .episodes
        .iter()
        .filter(|episode| episode.series_id == series && Some(episode.id) != board.studio_episode)
        .map(|episode| {
            let report = reports.get(&episode.id);
            EpisodeCard {
                id: episode.id,
                series_id: episode.series_id,
                number: episode.number,
                title: episode.title.clone(),
                description: episode.description.clone(),
                cover: episode.cover.clone(),
                exported: episode.final_artifact.is_some(),
                clips: report.map_or(0, |report| report.clips),
            }
        })
        .collect::<Vec<_>>();

    html! {
        <FilmDetail key={series} {series} {lang} {episodes} {open_episode} {back}
            title={project.title.clone()} synopsis={project.description.clone()} cover={project.cover.clone()} aspect={project.aspect}
            theme={project.theme.clone()} resolution={project.resolution}
            references={links.references} director={links.director} edit={links.edit} fire={fire.clone()}/>
    }
}

fn back_button(lang: Lang, back: Callback<MouseEvent>) -> Html {
    html! {
        <button type="button" class="media-library-back" onclick={back}>
            <span aria-hidden="true">{"←"}</span>{lang.t("คลังโปรเจ้ค", "Project library")}
        </button>
    }
}

thread_local! {
    /// Folder sizes already measured this session, by "film-3" / "episode-7".
    static SIZES: std::cell::RefCell<HashMap<String, u64>> = std::cell::RefCell::new(HashMap::new());
}

#[derive(Properties, PartialEq)]
pub(super) struct SizeProps {
    pub kind: &'static str,
    pub id: Id,
}

/// "1.2 GB": how much disk a project or episode folder uses. Measured once per session (the
/// first look after a render may lag; the project page's storage panel always measures anew).
#[function_component(FolderSize)]
pub(super) fn folder_size(props: &SizeProps) -> Html {
    let key = format!("{}-{}", props.kind, props.id);
    let bytes = use_state_eq({
        let key = key.clone();
        move || SIZES.with(|sizes| sizes.borrow().get(&key).copied())
    });
    {
        let (bytes, kind, id) = (bytes.clone(), props.kind, props.id);
        use_effect_with(key, move |key| {
            if bytes.is_none() {
                let key = key.clone();
                spawn_local(async move {
                    if let Ok(found) = invoke::<u64>("item_size", json!({"kind": kind, "id": id})).await {
                        SIZES.with(|sizes| sizes.borrow_mut().insert(key, found));
                        bytes.set(Some(found));
                    }
                });
            }
        });
    }
    match *bytes {
        Some(found) => html! {<span class="folder-size" title="disk">{human_size(found)}</span>},
        None => Html::default(),
    }
}

fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.0} MB", b / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB", (b / 1024.0).max(1.0))
    }
}

fn episode_count(count: usize, lang: Lang) -> String {
    match lang {
        Lang::Th => format!("{count} ตอน"),
        Lang::En if count == 1 => "1 episode".into(),
        Lang::En => format!("{count} episodes"),
    }
}

fn aspect_label(aspect: Aspect) -> &'static str {
    match aspect {
        Aspect::Wide => "16:9",
        Aspect::Vertical => "9:16",
        Aspect::Square => "1:1",
        Aspect::Scope => "2.39:1",
    }
}

#[derive(PartialEq)]
struct EpisodeCard {
    id: Id,
    series_id: Id,
    number: i64,
    title: String,
    description: String,
    cover: Option<String>,
    exported: bool,
    clips: i64,
}

#[derive(PartialEq, Properties)]
struct FilmProps {
    series: Id,
    title: String,
    synopsis: String,
    theme: String,
    cover: Option<String>,
    aspect: Aspect,
    resolution: FilmResolution,
    lang: Lang,
    episodes: Vec<EpisodeCard>,
    fire: Fire,
    open_episode: Callback<(Id, Id)>,
    back: Callback<MouseEvent>,
    references: Callback<AssetKind>,
    director: Callback<MouseEvent>,
    edit: Callback<MouseEvent>,
}

#[function_component(FilmDetail)]
fn film_detail(props: &FilmProps) -> Html {
    let search = use_state_eq(String::new);
    let query = search.trim().to_lowercase();
    let lang = props.lang;
    let series = props.series;
    let visible: Vec<_> = props
        .episodes
        .iter()
        .filter(|episode| {
            query.is_empty()
                || episode.title.to_lowercase().contains(&query)
                || episode.description.to_lowercase().contains(&query)
                || episode.number.to_string() == query
        })
        .collect();
    let (width, height) = props.resolution.export_size(props.aspect);

    html! {
        <section class="film-detail media-library" aria-labelledby="film-title">
            {back_button(lang, props.back.clone())}
            <header class="film-detail-heading">
                <FilmCover id={series} title={props.title.clone()} synopsis={props.synopsis.clone()}
                    cover={props.cover.clone()} aspect={props.aspect} resolution={props.resolution} episodes={props.episodes.len()}
                    {lang} fire={props.fire.clone()}/>
                <div class="film-hero-copy">
                    <h1 id="film-title">{&props.title}</h1>
                    <div class="film-heading-meta">
                        if !props.theme.trim().is_empty() { <span>{&props.theme}</span> }
                        <span>{format!("{} · {width} × {height}", aspect_label(props.aspect))}</span>
                        <span>{episode_count(props.episodes.len(), lang)}</span>
                    </div>
                    if !props.synopsis.trim().is_empty() {
                        <p class="film-hero-synopsis">{&props.synopsis}</p>
                    }
                </div>
            </header>
            <section class="film-workspace-links" aria-label={lang.t("ข้อมูลและคลังของโปรเจ้ค", "Project details and references")}>
                <div class="film-workspace-tools">
                    <button type="button" data-edit-film="true" onclick={props.edit.clone()}>
                        {lang.t("แก้ข้อมูลโปรเจ้ค", "Edit project")}
                    </button>
                    <DeleteItem kind={DeleteKind::Film} id={series} title={props.title.clone()} fire={props.fire.clone()} {lang}/>
                </div>
                <crate::web::folders::ProjectFiles {series} {lang}/>
                <nav class="film-reference-links" aria-label={lang.t("คลังอ้างอิง", "Reference library")}>
                    {for AssetKind::ALL.into_iter().map(|kind| {
                        let references = props.references.clone();
                        html! {
                            <button type="button" data-reference-link={kind.key()} onclick={move |_| references.emit(kind)}>
                                {kind.label(lang)}<span aria-hidden="true">{"→"}</span>
                            </button>
                        }
                    })}
                </nav>
            </section>
            <section class="film-episodes" aria-labelledby="film-episodes-title">
                <header class="media-library-heading">
                    <h2 id="film-episodes-title">{lang.t("ตอนทั้งหมด", "Episodes")}</h2>
                </header>
                <div class="media-library-controls">
                    if !props.episodes.is_empty() {
                        <Search query={search} label={lang.t("ค้นหาตอน", "Search episodes")}/>
                    }
                    <button type="button" class="primary media-library-add" data-plan-episode="true" onclick={props.director.clone()}>
                        <span aria-hidden="true">{"+"}</span>{lang.t("ร่างตอนด้วย AI", "Draft episode with AI")}
                    </button>
                </div>
                if visible.is_empty() {
                    <p class="media-library-empty" role="status">{if props.episodes.is_empty() {
                        lang.t("ร่างตอนแรกจากแนวเรื่องและข้อมูลของโปรเจ้ค", "Draft the first episode from this project’s story and references.")
                    } else {
                        lang.t("ไม่พบตอนตามคำค้น", "No episodes match your search.")
                    }}</p>
                } else {
                    <ol class="episode-rows">
                        {for visible.into_iter().map(|episode| episode_row(episode, series, lang, props.open_episode.clone(), &props.fire))}
                    </ol>
                }
            </section>
            if props.episodes.len() > 1 {
                <EpisodeOrder {lang} fire={props.fire.clone()}
                    episodes={props.episodes.iter().map(|ep| (ep.id, ep.number, ep.title.clone())).collect::<Vec<_>>()}/>
            }
        </section>
    }
}

#[derive(PartialEq, Properties)]
struct FilmCoverProps {
    id: Id,
    title: String,
    synopsis: String,
    cover: Option<String>,
    aspect: Aspect,
    resolution: FilmResolution,
    episodes: usize,
    lang: Lang,
    fire: Fire,
    #[prop_or_default]
    open_film: Option<Callback<Id>>,
    /// Open the project's settings page (Edit project).
    #[prop_or_default]
    edit_film: Option<Callback<Id>>,
}

#[function_component(FilmCover)]
fn film_cover(props: &FilmCoverProps) -> Html {
    let lang = props.lang;
    let id = props.id;
    let dialog = use_node_ref();
    let trigger = use_node_ref();
    let dialog_id = format!("film-preview-{id}");
    let heading_id = format!("{dialog_id}-title");
    let preview_label = lang.t("ดูปกและรายละเอียด", "View cover and details");
    let aspect = aspect_label(props.aspect);
    let (width, height) = props.resolution.export_size(props.aspect);
    let show = {
        let dialog = dialog.clone();
        let trigger = trigger.clone();
        Callback::from(move |_| {
            if let Some(button) = trigger.cast::<HtmlElement>() {
                let _ = button.focus();
            }
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                let _ = dialog.show_modal();
            }
        })
    };
    let close = {
        let dialog = dialog.clone();
        Callback::from(move |()| {
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                dialog.close();
            }
        })
    };
    let cover_fire = {
        let close = close.clone();
        let fire = props.fire.clone();
        Callback::from(move |action: Action| {
            // Reveal the app's progress and any save error when a cover action is submitted;
            // a cover being drawn keeps the window open, its button spinning.
            if action.name != "generate_cover" {
                close.emit(());
            }
            fire.emit(action);
        })
    };
    let open_film = props.open_film.as_ref().map(|open| {
        let close = close.clone();
        let open = open.clone();
        Callback::from(move |_| {
            close.emit(());
            open.emit(id);
        })
    });
    let edit_film = props.edit_film.as_ref().map(|edit| {
        let close = close.clone();
        let edit = edit.clone();
        Callback::from(move |_: MouseEvent| {
            close.emit(());
            edit.emit(id);
        })
    });
    let rename = {
        let fire = props.fire.clone();
        Callback::from(move |title: String| {
            if !title.trim().is_empty() {
                fire.emit(Action::new("rename_film", json!({"series": id, "title": title.trim()})));
            }
        })
    };

    html! {<>
        <button ref={trigger} type="button" class="film-cover-button" data-film-preview={id.to_string()}
            aria-haspopup="dialog" aria-controls={dialog_id.clone()}
            title={preview_label} aria-label={format!("{preview_label} · {}", props.title)} onclick={show}>
            {cover_picture(id, props.cover.as_deref(), "poster")}
            <span class="film-cover-expand" aria-hidden="true">{"⤢"}</span>
        </button>
        {quick_cover(CoverKind::Film, id, props.cover.is_some(), lang, &props.fire)}
        <dialog ref={dialog} id={dialog_id} class="film-preview-dialog" aria-labelledby={heading_id.clone()}>
            <header class="film-preview-header">
                <h2 id={heading_id}>{&props.title}
                    <crate::web::versions::Rename {lang} value={props.title.clone()} on_save={rename}/></h2>
                <button type="button" autofocus=true data-film-preview-close="true" onclick={close.reform(|_| ())}>
                    {lang.t("ปิด", "Close")}
                </button>
            </header>
            <div class="film-preview-body">
                <div class="film-preview-artwork">
                    if let Some(path) = &props.cover {
                        <img class="film-preview-image" key={path.clone()} src={asset_url(path)}
                            alt={format!("{} · {}", lang.t("ปกโปรเจ้ค", "Project cover"), props.title)}
                            loading="lazy" decoding="async" onerror={hide_failed_cover}/>
                    }
                    <p class="film-preview-unavailable">{if props.cover.is_some() {
                        lang.t("เปิดภาพปกไม่ได้", "The cover image is unavailable")
                    } else {
                        lang.t("ยังไม่มีปกโปรเจ้ค", "No cover yet")
                    }}</p>
                </div>
                <div class="film-preview-details">
                    <p class="film-preview-meta">
                        <span>{episode_count(props.episodes, lang)}</span>
                        <span>{format!("{} {aspect}", lang.t("สัดส่วนวิดีโอ", "Video aspect ratio"))}</span>
                        <span>{format!("{width} × {height} px")}</span>
                    </p>
                    <h3>{lang.t("เรื่องย่อ", "Synopsis")}</h3>
                    <p class="film-preview-synopsis">{if props.synopsis.trim().is_empty() {
                        lang.t("ยังไม่มีเรื่องย่อ", "No synopsis yet")
                    } else {
                        &props.synopsis
                    }}</p>
                    {cover_controls(CoverKind::Film, (id, id), &props.title, props.cover.as_deref(), lang, &cover_fire)}
                    if let Some(open_film) = open_film {
                        <div class="film-preview-go">
                            <button type="button" class="primary film-preview-open" data-film-preview-open-film="true" onclick={open_film}>
                                {lang.t("เปิดโปรเจ้ค", "Open project")}
                            </button>
                            if let Some(edit_film) = edit_film {
                                <button type="button" class="film-preview-edit" onclick={edit_film}>
                                    {lang.t("✎ แก้ไขโปรเจ้ค", "✎ Edit project")}
                                </button>
                            }
                        </div>
                    }
                </div>
            </div>
        </dialog>
    </>}
}

fn episode_row(
    episode: &EpisodeCard,
    series: Id,
    lang: Lang,
    open: Callback<(Id, Id)>,
    fire: &Fire,
) -> Html {
    let id = episode.id;
    let clips = episode.clips;
    let summary = match lang {
        Lang::Th => format!("{clips} คลิป"),
        Lang::En if clips == 1 => "1 clip".into(),
        Lang::En => format!("{clips} clips"),
    };
    html! {
        <li key={id}>
            <button type="button" class="episode-row" data-episode-id={id.to_string()} onclick={move |_| open.emit((series, id))}>
                {cover_picture(id, episode.cover.as_deref(), "wide")}
                <span class="episode-row-description">
                    <small class="episode-row-number">{format!("{} {:02}", lang.t("ตอน", "Episode"), episode.number)}</small>
                    <strong>{&episode.title}</strong>
                    if !episode.description.trim().is_empty() {
                        <span class="episode-card-synopsis">{&episode.description}</span>
                    }
                    <small class="episode-row-meta">
                        <span>{summary}</span>
                        <FolderSize kind="episode" {id}/>
                        if episode.exported {
                            <span class="episode-row-export">{lang.t("ส่งออกแล้ว", "Exported")}</span>
                        }
                    </small>
                </span>
                <span class="media-library-arrow" aria-hidden="true">{"→"}</span>
            </button>
            <details class="episode-card-more">
                <summary title={lang.t("ปกตอนและลบตอน", "Cover and delete")}>{lang.t("⋯ ปก · ลบ", "⋯ Cover · delete")}</summary>
                <div class="episode-file-actions">
                    {cover_controls(CoverKind::Episode, (episode.series_id, id), &episode.title, episode.cover.as_deref(), lang, fire)}
                    <DeleteItem kind={DeleteKind::Episode} {id} title={episode.title.clone()} fire={fire.clone()} {lang}/>
                </div>
            </details>
        </li>
    }
}

fn hide_failed_cover(event: Event) {
    let image = event.target_unchecked_into::<web_sys::Element>();
    let _ = image.set_attribute("hidden", "");
}

fn cover_picture(id: Id, path: Option<&str>, shape: &'static str) -> Html {
    html! {
        <span class="library-cover" data-shape={shape} data-palette={id.rem_euclid(4).to_string()} aria-hidden="true">
            if let Some(path) = path {
                <img key={path.to_owned()} src={asset_url(path)} alt="" loading="lazy" decoding="async" onerror={hide_failed_cover}/>
            }
        </span>
    }
}

fn cover_kind_key(kind: CoverKind) -> &'static str {
    match kind {
        CoverKind::Film => "film",
        CoverKind::Episode => "episode",
    }
}

fn cover_choose_label(kind: CoverKind, lang: Lang, saved: bool) -> &'static str {
    match (kind, saved) {
        (CoverKind::Film, false) => lang.t("ใส่ปกโปรเจ้ค", "Add project cover"),
        (CoverKind::Film, true) => lang.t("เปลี่ยนปกโปรเจ้ค", "Change project cover"),
        (CoverKind::Episode, false) => lang.t("ใส่ปกตอน", "Add episode cover"),
        (CoverKind::Episode, true) => lang.t("เปลี่ยนปกตอน", "Change episode cover"),
    }
}

pub(super) fn episode_cover_controls(episode: &Episode, lang: Lang, fire: &Fire) -> Html {
    cover_controls(
        CoverKind::Episode,
        (episode.series_id, episode.id),
        &episode.title,
        episode.cover.as_deref(),
        lang,
        fire,
    )
}

/// `owner` is (project, film or episode id).
fn cover_controls(
    kind: CoverKind,
    owner: (Id, Id),
    title: &str,
    cover: Option<&str>,
    lang: Lang,
    fire: &Fire,
) -> Html {
    let (series, id) = owner;
    html! { <CoverControls {kind} {series} {id} {lang} title={title.to_owned()} cover={cover.map(str::to_owned)} fire={fire.clone()}/> }
}

#[derive(PartialEq, Properties)]
struct CoverProps {
    kind: CoverKind,
    series: Id,
    id: Id,
    lang: Lang,
    title: String,
    cover: Option<String>,
    fire: Fire,
}

/// One click: draw a cover now with GPT Image from the project or episode (its story, scenes and
/// main characters) and the instruction remembered for it, if any. No form to fill.
pub(super) fn quick_cover(kind: CoverKind, id: Id, has_cover: bool, lang: Lang, fire: &Fire) -> Html {
    html! {<QuickCover {kind} {id} {has_cover} {lang} fire={fire.clone()}/>}
}

/// Covers being drawn now, so a button keeps spinning when its card is drawn again.
fn drawing() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static DRAWING: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    DRAWING.get_or_init(Default::default)
}

#[derive(Properties, PartialEq)]
struct QuickCoverProps {
    kind: CoverKind,
    id: Id,
    has_cover: bool,
    lang: Lang,
    fire: Fire,
}

/// The ✦ button: spins while the cover is drawn (no second press), shows the error if it fails.
#[function_component(QuickCover)]
fn quick_cover_button(props: &QuickCoverProps) -> Html {
    let (kind, id, lang) = (props.kind, props.id, props.lang);
    let key = format!("{}-{id}", cover_kind_key(kind));
    let busy = use_state_eq({
        let key = key.clone();
        move || drawing().lock().is_ok_and(|set| set.contains(&key))
    });
    let failed = use_state_eq(String::new);
    let onclick = {
        let (fire, busy, failed) = (props.fire.clone(), busy.clone(), failed.clone());
        Callback::from(move |e: MouseEvent| {
            e.stop_propagation();
            if *busy {
                return;
            }
            let instruction = theme_storage()
                .and_then(|s| s.get_item(&instruction_key(kind, id)).ok().flatten())
                .unwrap_or_default();
            if let Ok(mut set) = drawing().lock() {
                set.insert(key.clone());
            }
            busy.set(true);
            failed.set(String::new());
            let settle = {
                let (busy, key) = (busy.clone(), key.clone());
                move || {
                    if let Ok(mut set) = drawing().lock() {
                        set.remove(&key);
                    }
                    busy.set(false);
                }
            };
            fire.emit(
                Action::new("generate_cover", json!({"kind":kind,"id":id,"instruction":instruction,"engine":"gpt_image"}))
                    .on_done({ let settle = settle.clone(); Callback::from(move |()| settle()) })
                    .on_failed({ let failed = failed.clone(); Callback::from(move |error: String| { settle(); failed.set(error); }) }),
            );
        })
    };
    let label = if *busy {
        lang.t("กำลังเจนปก…", "Drawing…")
    } else if !failed.is_empty() {
        lang.t("⚠ เจนไม่สำเร็จ · ลองใหม่", "⚠ Failed · try again")
    } else if props.has_cover {
        lang.t("✦ เจนปกใหม่", "✦ New cover")
    } else {
        lang.t("✦ เจนปก", "✦ Make cover")
    };
    let title = if failed.is_empty() {
        lang.t("สร้างปกด้วย GPT Image จากเรื่อง ฉาก และตัวละครให้เลย (1–2 นาที)", "Draw a cover now with GPT Image from the story, scenes and characters (1–2 minutes)").to_owned()
    } else {
        (*failed).clone()
    };
    html! {
        <button type="button" class={classes!("quick-cover", busy.then_some("is-busy"), (!failed.is_empty()).then_some("is-failed"))}
            data-quick-cover={cover_kind_key(kind)} {onclick} {title} disabled={*busy} aria-busy={busy.to_string()}>
            if *busy { <span class="spin" aria-hidden="true"></span> }
            {label}
        </button>
    }
}

/// Where the last cover instruction of a project or episode is kept, for Regen.
fn instruction_key(kind: CoverKind, id: Id) -> String {
    format!("ingodvdo.cover-instruction.{}.{id}", cover_kind_key(kind))
}

#[function_component(CoverControls)]
fn cover_controls_component(props: &CoverProps) -> Html {
    let busy = use_state_eq(|| false);
    let problem = use_state_eq(String::new);
    let kind = props.kind;
    let id = props.id;
    let lang = props.lang;
    let ai_open = use_state_eq(|| false);
    let instruction = use_state(|| {
        theme_storage()
            .and_then(|s| s.get_item(&instruction_key(kind, id)).ok().flatten())
            .unwrap_or_default()
    });
    let engine = use_state(|| "gpt_image".to_owned());
    let drawing_now = use_state_eq(|| false);
    let generate = {
        let fire = props.fire.clone();
        let instruction = instruction.clone();
        let engine = engine.clone();
        let (drawing_now, problem) = (drawing_now.clone(), problem.clone());
        Callback::from(move |_: MouseEvent| {
            if *drawing_now {
                return;
            }
            if let Some(storage) = theme_storage() {
                let _ = storage.set_item(&instruction_key(kind, id), &instruction);
            }
            drawing_now.set(true);
            problem.set(String::new());
            fire.emit(
                Action::new("generate_cover", json!({"kind":kind,"id":id,"instruction":&*instruction,"engine":&*engine}))
                    .on_done({ let d = drawing_now.clone(); Callback::from(move |()| d.set(false)) })
                    .on_failed({ let (d, problem) = (drawing_now.clone(), problem.clone()); Callback::from(move |error: String| { d.set(false); problem.set(error); }) }),
            );
        })
    };
    let has_cover = props.cover.is_some();
    // Older drawn covers: every version kept under this cover's name in the project.
    let old = use_state(|| None::<Vec<Asset>>);
    let open_old = {
        let old = old.clone();
        let series = props.series;
        let name = props.title.clone();
        Callback::from(move |_: MouseEvent| {
            let old = old.clone();
            let name = name.clone();
            spawn_local(async move {
                let list: Vec<Asset> = invoke("assets", json!({"series": series})).await.unwrap_or_default();
                // Covers are kept as "Cover · <project>" or "Cover · EP<n> <episode>".
                let mine = |title: &str| match kind {
                    CoverKind::Film => title == format!("Cover · {name}"),
                    CoverKind::Episode => title.starts_with("Cover · EP") && title.ends_with(&format!(" {name}")),
                };
                let covers: Vec<Asset> = list
                    .into_iter()
                    .filter(|a| a.kind == "keyframe" && mine(&a.title))
                    .collect();
                old.set(Some(covers));
            });
        })
    };
    let ai_panel = html! {
        <div class="cover-ai">
            <label class="field">{lang.t("คำสั่งสำหรับปก (ไม่บังคับ)","Cover instruction (optional)")}
                <textarea rows="3" maxlength="1200" value={(*instruction).clone()}
                    placeholder={match kind {
                        CoverKind::Film => lang.t("เช่น ตัวเอกยืนกลางสายฟ้า โทนน้ำเงินม่วง ใส่ชื่อเรื่องภาษาไทยด้านบน","e.g. hero standing in lightning, blue-purple tone, Thai title at the top"),
                        CoverKind::Episode => lang.t("เช่น ฉากปะทะบนดาดฟ้าตอนกลางคืน ฝนตก","e.g. the rooftop clash at night in the rain"),
                    }}
                    oninput={let instruction = instruction.clone(); move |e: InputEvent| instruction.set(e.target_unchecked_into::<web_sys::HtmlTextAreaElement>().value())}/>
            </label>
            <label class="field">{lang.t("โมเดล","Model")}
                <select onchange={let engine = engine.clone(); move |e: Event| engine.set(e.target_unchecked_into::<HtmlSelectElement>().value())}>
                    <option value="gpt_image" selected={*engine == "gpt_image"}>{"GPT Image · ChatGPT"}</option>
                    <option value="tela" selected={*engine == "tela"}>{"Tela · H3 Image"}</option>
                </select>
            </label>
            <small class="muted">{lang.t(
                "ใช้ชื่อ เรื่องย่อ แนว และตัวละครหลัก (ภาพหลักของแต่ละตัว) ของโปรเจ้คให้เอง คำสั่งที่พิมพ์จะถูกจำไว้ใช้กับ Regen",
                "Uses the project's title, story, genre and main characters (each one's main picture). Your instruction is kept for Regen.",
            )}</small>
            <div class="toolbar compact">
                <button type="button" class={classes!("primary", "quick-cover", drawing_now.then_some("is-busy"))} data-generate-cover="true" onclick={generate} disabled={*drawing_now}>
                    if *drawing_now { <span class="spin" aria-hidden="true"></span>{lang.t("กำลังเจนปก…", "Drawing…")} }
                    else { {if has_cover {"Regen"} else {"Generate"}} }
                </button>
            </div>
        </div>
    };
    let choose_label = cover_choose_label(kind, lang, props.cover.is_some());
    let clear_label = lang.t("เอาปกออก", "Remove cover");
    let clear_cover = {
        let fire = props.fire.clone();
        Callback::from(move |()| {
            fire.emit(Action::new(
                "set_cover",
                json!({"kind":kind,"id":id,"file":null}),
            ))
        })
    };
    let choose = {
        let busy = busy.clone();
        let problem = problem.clone();
        let fire = props.fire.clone();
        let cover = props.cover.clone();
        Callback::from(move |_| {
            let (busy, problem, fire, cover) =
                (busy.clone(), problem.clone(), fire.clone(), cover.clone());
            busy.set(true);
            problem.set(String::new());
            spawn_local(async move {
                match pickers::pick("image", cover.as_deref(), false).await {
                    Ok(paths) => {
                        if let Some(file) = paths.into_iter().next() {
                            fire.emit(Action::new(
                                "set_cover",
                                json!({"kind":kind,"id":id,"file":file}),
                            ));
                        }
                    }
                    Err(error) => problem.set(error),
                }
                busy.set(false);
            });
        })
    };
    html! {
        <div class="cover-actions" data-cover-kind={cover_kind_key(kind)} data-cover-id={id.to_string()}>
            <button type="button" class="cover-pick" disabled={*busy} onclick={choose}
                aria-label={format!("{choose_label} · {}", props.title)}>
                {choose_label}
            </button>
            {quick_cover(kind, id, has_cover, lang, &props.fire)}
            <button type="button" class="cover-ai-toggle" aria-expanded={ai_open.to_string()}
                title={lang.t("ใส่คำสั่งหรือเลือกโมเดลก่อนสร้างปก", "Add an instruction or pick the model first")}
                onclick={let ai_open = ai_open.clone(); move |_| ai_open.set(!*ai_open)}>
                {lang.t("⚙ คำสั่งและโมเดล","⚙ Instruction and model")}
            </button>
            if props.cover.is_some() {
                <ConfirmRemoval kind="cover" item_id={Some(id.to_string())}
                    name={props.title.clone()} label={clear_label} {lang} disabled={*busy}
                    detail={lang.t("รูปปกจะถูกนำออกจากโปรเจ้คหรือตอน", "The cover will be removed from this project or episode.")}
                    on_confirm={clear_cover}/>
            }
            if !problem.is_empty() {
                <small role="alert" class="cover-problem">{&*problem}</small>
            }
            <button type="button" class="cover-old" onclick={open_old}>{lang.t("🕘 ปกเก่า","🕘 Old covers")}</button>
            if *ai_open { {ai_panel} }
            if let Some(covers) = &*old {
                if covers.is_empty() {
                    <small class="muted">{lang.t("ยังไม่มีปกที่สร้างด้วย AI","No AI covers yet")}</small>
                } else {
                    <super::versions::VersionsDialog {lang} title={lang.t("ปกที่เคยสร้าง","Covers drawn before").to_string()}
                        versions={covers.clone()} fire={props.fire.clone()}
                        use_label={AttrValue::from(lang.t("ใช้เป็นปกนี้","Use as this cover"))}
                        on_use={let fire = props.fire.clone(); let old = old.clone(); Callback::from(move |asset: Asset| {
                            old.set(None);
                            fire.emit(Action::new("set_cover", json!({"kind":kind,"id":id,"file":asset.path})));
                        })}
                        close={let old = old.clone(); Callback::from(move |()| old.set(None))}/>
                }
            }
        </div>
    }
}

#[derive(PartialEq, Properties)]
struct SearchProps {
    query: UseStateHandle<String>,
    label: &'static str,
}

#[function_component(Search)]
fn search(props: &SearchProps) -> Html {
    let query = props.query.clone();
    let oninput = Callback::from(move |event: InputEvent| {
        query.set(event.target_unchecked_into::<HtmlInputElement>().value());
    });
    html! {
        <label class="media-library-search">
            <span class="visually-hidden">{props.label}</span>
            <input type="search" placeholder={props.label} value={(*props.query).clone()} {oninput}/>
        </label>
    }
}

// The episode tools live on each card. This control is for changing their sequence.
#[derive(PartialEq, Properties)]
struct OrderProps {
    lang: Lang,
    fire: Fire,
    episodes: Vec<(Id, i64, String)>,
}

#[function_component(EpisodeOrder)]
fn episode_order(props: &OrderProps) -> Html {
    let chosen = use_state_eq(|| None::<Id>);
    let index = props
        .episodes
        .iter()
        .position(|(id, ..)| Some(*id) == *chosen)
        .unwrap_or_default();
    let Some(&(episode, ..)) = props.episodes.get(index) else {
        return Html::default();
    };
    let lang = props.lang;
    let pick_episode = {
        let chosen = chosen.clone();
        move |event: Event| {
            chosen.set(
                event
                    .target_unchecked_into::<HtmlSelectElement>()
                    .value()
                    .parse()
                    .ok(),
            );
        }
    };
    html! {
        <details class="film-management">
            <summary>{lang.t("จัดลำดับตอน", "Reorder episodes")}</summary>
            <div class="film-management-actions">
                <label>
                    {lang.t("เลือกตอน", "Choose episode")}
                    <select onchange={pick_episode}>
                        {for props.episodes.iter().map(|(id, number, title)| html! {
                            <option value={id.to_string()} selected={episode == *id}>{format!("{number} · {title}")}</option>
                        })}
                    </select>
                </label>
                <div class="film-management-order">
                    <button type="button" disabled={index == 0} onclick={action(&props.fire, "move_episode", json!({"episode":episode,"towardStart":true}))}>
                        {lang.t("เลื่อนขึ้น", "Move up")}
                    </button>
                    <button type="button" disabled={index + 1 >= props.episodes.len()} onclick={action(&props.fire, "move_episode", json!({"episode":episode,"towardStart":false}))}>
                        {lang.t("เลื่อนลง", "Move down")}
                    </button>
                </div>
            </div>
        </details>
    }
}
