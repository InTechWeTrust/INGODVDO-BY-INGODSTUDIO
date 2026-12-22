// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

pub(super) fn go(page: &UseStateHandle<Page>, to: Page) -> Callback<MouseEvent> {
    let page = page.clone();
    Callback::from(move |_| page.set(to))
}

/// Line icons drawn for INGODVDO (24×24, stroke only).
pub(super) fn glyph(name: &str) -> Html {
    let body = match name {
        "library" => html! {<>
            <rect x="3.5" y="4.5" width="7" height="7" rx="1.6"/><rect x="13.5" y="4.5" width="7" height="7" rx="1.6"/>
            <rect x="3.5" y="14" width="7" height="5.5" rx="1.6"/><rect x="13.5" y="14" width="7" height="5.5" rx="1.6"/>
        </>},
        "templates" => html! {<>
            <path d="M5 4.5h9l5 5v10H5z"/><path d="M14 4.5v5h5M8.5 13h7M8.5 16.3h4.5"/>
        </>},
        "queue" => html! {<>
            <path d="M9 6.5h11M9 12h11M9 17.5h7"/><circle cx="5" cy="6.5" r="1.1"/><circle cx="5" cy="12" r="1.1"/><circle cx="5" cy="17.5" r="1.1"/>
        </>},
        "studio" => html! {<>
            <rect x="3" y="5" width="18" height="14" rx="3"/><path d="M10.4 9.1v5.8l4.8-2.9z"/>
        </>},
        "voice" => html! {<>
            <rect x="9" y="3.5" width="6" height="10.5" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v2.5M9 20.5h6"/>
        </>},
        "settings" => html! {<>
            <path d="M4 6.5h9.5M18.5 6.5H20M4 12h2.5M11.5 12H20M4 17.5h11M19.5 17.5h.5"/>
            <circle cx="16" cy="6.5" r="2.2"/><circle cx="9" cy="12" r="2.2"/><circle cx="17.2" cy="17.5" r="2.2"/>
        </>},
        "models" => html! {<>
            <path d="M12 3.5 19.5 7.7v8.6L12 20.5l-7.5-4.2V7.7z"/><path d="M4.5 7.7 12 12l7.5-4.3M12 12v8.5"/>
        </>},
        "sun" => html! {<>
            <circle cx="12" cy="12" r="3.8"/><path d="M12 3v2.2M12 18.8V21M3 12h2.2M18.8 12H21M5.6 5.6l1.6 1.6M16.8 16.8l1.6 1.6M5.6 18.4l1.6-1.6M16.8 7.2l1.6-1.6"/>
        </>},
        "moon" => html! {<path d="M19.8 14.6A8.2 8.2 0 0 1 9.4 4.2a8.2 8.2 0 1 0 10.4 10.4z"/>},
        _ => Html::default(),
    };
    html! {<svg viewBox="0 0 24 24" aria-hidden="true">{body}</svg>}
}

pub(super) fn sidebar(
    page: &UseStateHandle<Page>,
    lang: Lang,
    theme: Theme,
    select_language: Callback<Event>,
    toggle_theme: Callback<MouseEvent>,
) -> Html {
    let (icon, label) = match theme.next() {
        Theme::Dark => ("moon", lang.t("โหมดมืด", "Dark mode")),
        Theme::Light => ("sun", lang.t("โหมดสว่าง", "Light mode")),
    };
    let nav_items = |pages: &[(Page, &'static str, &'static str)]| {
        Html::from_iter(pages.iter().map(|&(tab, icon, label)| {
            let active = **page == tab
                || tab == Page::Library && (page.film().is_some() || **page == Page::NewFilm);
            html! {
                <button type="button" data-page={tab.route()} class={classes!(active.then_some("active"))}
                    onclick={go(page, tab)} aria-current={active.then_some("page")}>
                    <span class="nav-icon" aria-hidden="true">{glyph(icon)}</span>
                    <span>{label}</span>
                </button>
            }
        }))
    };
    html! {
        <aside class="sidebar" aria-label={lang.t("เมนูหลัก","Main menu")}>
            <div class="sidebar-header">
                <div class="brand">
                    <img class="brand-logo light" src="brand-logo.png" alt="" aria-hidden="true"/>
                    <img class="brand-logo dark" src="brand-logo-dark.png" alt="" aria-hidden="true"/>
                    <div><p class="brand-name">{"INGOD"}<i>{"VDO"}</i></p><p>{"by INGODSTUDIO"}</p></div>
                </div>
                <div class="preferences">
                    <label>
                        <span class="visually-hidden">{lang.t("ภาษา","Language")}</span>
                        <select onchange={select_language}>
                            <option value="th" selected={lang == Lang::Th}>{"ไทย"}</option>
                            <option value="en" selected={lang == Lang::En}>{"English"}</option>
                        </select>
                    </label>
                    <button type="button" class="theme-toggle" aria-label={label} title={label}
                        onclick={toggle_theme}><span class="ui-icon">{glyph(icon)}</span></button>
                </div>
            </div>
            <nav aria-label={lang.t("หน้าในแอป","App pages")}>
                <div class="nav-group">
                    <p class="nav-label">{lang.t("พื้นที่สร้างงาน","Workspace")}</p>
                    {nav_items(&[
                        (Page::Library,"library",lang.t("คลังโปรเจ้ค", "Project library")),
                        (Page::Templates,"templates",lang.t("แม่แบบเรื่อง", "Story templates")),
                        (Page::Queue,"queue",lang.t("คิวงาน", "Job queue")),
                    ])}
                </div>
                <div class="nav-group">
                    <p class="nav-label">{lang.t("เครื่องมือ","Tools")}</p>
                    {nav_items(&[
                        (Page::Studio,"studio",lang.t("สร้างงานอิสระ", "Standalone studio")),
                        (Page::Speech,"voice",lang.t("คลังเสียง", "Sound library")),
                        (Page::Models,"models",lang.t("โมเดล", "Models")),
                        (Page::Settings,"settings",lang.t("ตั้งค่า", "Settings")),
                    ])}
                    // GODO opens from the menu, so no floating button covers the pages.
                    <button type="button" class="nav-godo" title={lang.t("คุยกับ GODO", "Talk to GODO")} onclick={|_| {
                        if let Some(fab) = web_sys::window()
                            .and_then(|window| window.document())
                            .and_then(|document| document.query_selector(".godo-fab").ok().flatten())
                            .and_then(|fab| fab.dyn_into::<web_sys::HtmlElement>().ok())
                        {
                            fab.click();
                        }
                    }}>
                        <img src="godo.png" alt="" class="nav-icon"/>{"GODO"}
                    </button>
                </div>
            </nav>
            <super::models_page::MemoryClear {lang}/>
        </aside>
    }
}

pub(super) fn system_status(
    status: Option<&RuntimeStatus>,
    lang: Lang,
    saved: Option<StandbyMode>,
    saving: bool,
    fire: &Fire,
) -> Html {
    let engine_ready = status.is_some_and(|state| state.tela_ready);
    let engine_state = match status {
        Some(_) if engine_ready => lang.t("พบเอนจินแล้ว", "Engine located"),
        Some(_) => lang.t("ต้องตั้งค่าเอนจิน", "Engine needs setup"),
        None => lang.t("กำลังอ่านสถานะ", "Reading status"),
    };
    let gpu = status.and_then(|state| {
        state
            .devices
            .iter()
            .find(|gpu| gpu.enabled && gpu.total_mib > 0)
    });
    let ram = status.and_then(|state| state.ram_mib);
    let vram = gpu.map(|gpu| (gpu.used_mib, gpu.total_mib));
    let gpu_name = gpu.map(|gpu| gpu.name.replace("NVIDIA GeForce ", ""));
    html! {
        <header class="system-status" data-sampled={status.is_some().to_string()}
            aria-label={lang.t("สถานะระบบและหน่วยความจำ", "System and memory status")}>
            <div class="system-engine">
                <span class={classes!("engine-dot", engine_ready.then_some("ready"))} aria-hidden="true"></span>
                <strong>{"Tela Official"}</strong><small>{engine_state}</small>
            </div>
            {standby::indicator(status,lang,saved,saving,fire)}
            <dl class="system-resources">
                <div class="memory-readout" data-resource="ram">
                    <dt>{lang.t("RAM เครื่อง", "System RAM")}</dt>
                    <dd>{memory_amount(ram)}</dd>
                </div>
                <div class="memory-readout" data-resource="vram" title={gpu_name.clone()}>
                    <dt>{"VRAM"} if let Some(name) = gpu_name { <small>{name}</small> }</dt>
                    <dd>{memory_amount(vram)}</dd>
                </div>
            </dl>
        </header>
    }
}

fn memory_amount(memory: Option<(u64, u64)>) -> String {
    memory.filter(|&(_, total)| total > 0).map_or_else(
        || "—".into(),
        |(used, total)| {
            format!(
                "{:.1} / {:.1} GiB",
                used.min(total) as f64 / 1024.0,
                total as f64 / 1024.0
            )
        },
    )
}

pub(super) fn loading(lang: Lang) -> Html {
    html! {<p class="workspace-loading" role="status">{lang.t("กำลังเปิดข้อมูล…", "Loading workspace…")}</p>}
}

pub(super) fn project_trail(
    page: &UseStateHandle<Page>,
    board: &Board,
    film: Id,
    episode: Option<i64>,
    lang: Lang,
) -> Html {
    let film_name = board
        .projects
        .iter()
        .find(|project| project.id == film)
        .map_or(lang.t("โปรเจ้ค", "Project"), |project| {
            project.title.as_str()
        });
    html! {
        <nav class="project-breadcrumb" aria-label={lang.t("ตำแหน่งปัจจุบัน", "Workspace path")}>
            <ol>
                <li><button type="button" data-back="library" onclick={go(page, Page::Library)}>
                    {lang.t("โปรเจ้คทั้งหมด", "All projects")}
                </button></li>
                <li><span class="breadcrumb-divider" aria-hidden="true">{"›"}</span>
                    <button type="button" data-back="film" onclick={go(page, Page::Film(film, FilmTab::Episodes))}>
                        {film_name}
                    </button>
                </li>
                if let Some(number) = episode {
                    <li aria-current="page"><span class="breadcrumb-divider" aria-hidden="true">{"›"}</span>
                        <span>{format!("{} {number}",lang.t("ตอน", "Episode"))}</span>
                    </li>
                }
            </ol>
        </nav>
    }
}

pub(super) fn episode_header(
    page: &UseStateHandle<Page>,
    board: &Board,
    episode: &Episode,
    active: EpisodeTab,
    lang: Lang,
    fire: &Fire,
) -> Html {
    let film = episode.series_id;
    let id = episode.id;
    let siblings: Vec<_> = board
        .episodes
        .iter()
        .filter(|item| item.series_id == film && Some(item.id) != board.studio_episode)
        .collect();
    let pos = siblings.iter().position(|item| item.id == id);
    let prev = pos
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| siblings.get(index));
    let next = pos.and_then(|index| siblings.get(index + 1));
    html! {
        <header class="episode-heading">
            {project_trail(page, board, film, Some(episode.number), lang)}
            <div class="episode-heading-row">
                <div class="episode-title-block">
                    if let Some(cover) = &episode.cover {
                        <img class="episode-title-cover" src={asset_url(cover)} alt="" />
                    }
                    <h1 title={episode.description.clone()}>{&episode.title}</h1>
                </div>
                <nav class="episode-tabs" aria-label={lang.t("งานในตอนนี้", "Episode tools")}>
                    {for [
                        (EpisodeTab::Clips, "clips", lang.t("Project detail · Timeline Editor", "Project detail · Timeline Editor")),
                        (EpisodeTab::Create, "create", lang.t("ปรับแต่งละเอียด", "Fine-tune")),
                    ].into_iter().map(|(tab, name, label)| html! {
                        <button type="button" data-tab={name} aria-current={(active == tab).then_some("page")}
                            onclick={go(page, Page::Episode {film, episode:id, tab})}>{label}</button>
                    })}
                </nav>
                <details class="episode-more">
                    <summary title={lang.t("ปกตอน เรื่องย่อ และลบตอน", "Cover, synopsis and delete")}>{lang.t("⋯ ปก · ตอน", "⋯ Cover · episode")}</summary>
                    <div class="episode-more-menu">
                        if !episode.description.trim().is_empty() {
                            <p class="episode-synopsis">{&episode.description}</p>
                        }
                        <div class="episode-file-actions">
                            {library::episode_cover_controls(episode, lang, fire)}
                            <delete_item::DeleteItem kind={delete_item::DeleteKind::Episode} id={id}
                                title={episode.title.clone()} fire={fire.clone()} {lang}/>
                        </div>
                    </div>
                </details>
                <super::help::HelpButton {lang} topic={if active == EpisodeTab::Create {super::help::HelpTopic::FineTune} else {super::help::HelpTopic::Timeline}}/>
                if prev.is_some() || next.is_some() {
                    <div class="episode-switchers">
                        if let Some(prev) = prev {
                            <button type="button" title={prev.title.clone()} data-neighbor="previous"
                                onclick={go(page, Page::clips(film, prev.id))}>
                                {lang.t("‹ ตอนก่อน", "‹ Previous episode")}
                            </button>
                        }
                        if let Some(next) = next {
                            <button type="button" title={next.title.clone()} data-neighbor="next"
                                onclick={go(page, Page::clips(film, next.id))}>
                                {lang.t("ตอนถัดไป ›", "Next episode ›")}
                            </button>
                        }
                    </div>
                }
            </div>
        </header>
    }
}

pub(super) fn task_notice(
    notice: Option<&Notice>,
    lang: Lang,
    close: Callback<MouseEvent>,
) -> Html {
    let Some(notice) = notice else {
        return Html::default();
    };
    let (message, critical) = match notice {
        Notice::Working => (lang.t("กำลังดำเนินการ…", "Working…").into(), false),
        Notice::Drawing(tela) => (
            if *tela {
                lang.t("กำลังวาดปกด้วย Tela · ประมาณ 1 นาที ทำอย่างอื่นต่อได้ ปกจะขึ้นเอง", "Drawing the cover with Tela · about a minute. Carry on; it appears by itself.")
            } else {
                lang.t("กำลังวาดปกด้วย GPT Image · 1–2 นาที ทำอย่างอื่นต่อได้ ปกจะขึ้นเอง", "Drawing the cover with GPT Image · 1–2 minutes. Carry on; it appears by itself.")
            }
            .into(),
            false,
        ),
        Notice::Done => (lang.t("เรียบร้อย", "Done").into(), false),
        Notice::Queued(0) => (
            lang.t("ไม่มีช็อตที่พร้อมเข้าคิว", "No eligible shots to queue")
                .into(),
            false,
        ),
        Notice::Queued(count) => (
            format!("{} {count}", lang.t("งานที่เพิ่มเข้าคิว", "Jobs added to queue")),
            false,
        ),
        Notice::Deleted {
            removed,
            retained,
            recovery,
        } => {
            let mut message = format!(
                "{} {removed}",
                lang.t(
                    "ลบรายการแล้ว · จำนวนไฟล์ที่ย้ายออก",
                    "Item removed · Files moved out of their working folders"
                )
            );
            if *retained > 0 {
                message.push_str(&format!(
                    "\n{} {retained}",
                    lang.t("จำนวนไฟล์ที่เก็บไว้", "Files kept")
                ));
            }
            if let Some(path) = recovery {
                message.push_str(&format!("\n{} {path}", lang.t("พื้นที่กู้คืน", "Recovery folder")));
            }
            (message, false)
        }
        Notice::Error(details) => (details.clone(), true),
    };
    html! {
        <div class={classes!("task-notice", critical.then_some("is-error"))}>
            <p role={if critical { "alert" } else { "status" }}>{message}</p>
            if !matches!(notice, Notice::Working | Notice::Drawing(_)) {
                <button type="button" class="icon-button" onclick={close} aria-label={lang.t("ปิดข้อความ","Dismiss message")}>{"×"}</button>
            }
        </div>
    }
}
