// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! The queue page, read top to bottom: what the machine is doing now, what needs the person,
//! what waits, and what is finished. Episodes and GPUs sit in a narrow column on the right.

use super::i18n::Lang;
use super::studio::draft::mode_name;
use super::*;

#[derive(Properties)]
pub struct Props {
    pub board: Board,
    pub status: Option<RuntimeStatus>,
    pub open_episode: Callback<(Id, Id)>,
    pub fire: Fire,
    pub lang: Lang,
    pub studio: Callback<MouseEvent>,
    pub settings: Callback<MouseEvent>,
}

impl PartialEq for Props {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

/// Cards or rows a list shows on one page; the person picks one of these.
const PAGE_SIZES: [usize; 4] = [6, 12, 24, 48];
const PAGE_KEY: &str = "ingodvdo.queue.page-size";

/// Which part of the queue the person wants to see.
#[derive(Clone, Copy, PartialEq)]
enum Show {
    All,
    Running,
    Waiting,
    Finished,
}

fn page_size() -> usize {
    theme_storage()
        .and_then(|s| s.get_item(PAGE_KEY).ok().flatten())
        .and_then(|v| v.parse().ok())
        .filter(|n| PAGE_SIZES.contains(n))
        .unwrap_or(12)
}

/// True when the job matches every word of the search: its title, place, job number or message.
fn matches(board: &Board, job: &Job, lang: Lang, search: &str) -> bool {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return true;
    }
    let text = format!(
        "#{} {} {} {} {}",
        job.id,
        title(job, lang),
        place(board, job, lang),
        job.error.as_deref().unwrap_or(""),
        job.spec.prompt
    )
    .to_lowercase();
    words.iter().all(|w| text.contains(w.trim_start_matches('#')) || text.contains(w))
}

#[function_component(Dashboard)]
pub fn dashboard(props: &Props) -> Html {
    let project = use_state(|| None::<Id>);
    let episode = use_state(|| None::<Id>);
    let search = use_state(String::new);
    let show = use_state(|| Show::All);
    let per_page = use_state(page_size);
    let pages = use_state(|| [0usize; 3]);
    let show_resolved = use_state(|| false);
    let bell = use_state(|| false);
    let ep_search = use_state(String::new);
    let ep_strip = use_node_ref();
    let board = &props.board;
    let lang = props.lang;
    let now = js_sys::Date::now();

    let jobs: Vec<&Job> = board
        .jobs
        .iter()
        .filter(|job| {
            project.is_none_or(|id| job.series_id == id)
                && episode.is_none_or(|id| job.episode_id == id)
                && matches(board, job, lang, &search)
        })
        .collect();
    let status = props.status.as_ref();
    let issue = |job: &'_ Job| problem(status, job).is_some();
    let running: Vec<&Job> = jobs.iter().copied().filter(|j| in_progress(j)).collect();
    // A failure whose clip rendered fine later is already dealt with: it leaves "Needs you".
    let resolved = |job: &Job| {
        job.state == "failed"
            && board.jobs.iter().any(|later| later.shot_id == job.shot_id && later.id > job.id && later.state == "succeeded")
    };
    let failed_resolved = jobs.iter().filter(|j| resolved(j)).count();
    let attention: Vec<&Job> = jobs
        .iter()
        .copied()
        .filter(|j| j.state == "failed" || (j.state == "queued" && issue(j)))
        .filter(|j| *show_resolved || !resolved(j))
        .collect();
    let mut waiting: Vec<&Job> = jobs
        .iter()
        .copied()
        .filter(|j| j.state == "queued" && !issue(j))
        .collect();
    waiting.sort_by_key(|j| (std::cmp::Reverse(j.priority), j.id));
    let done: Vec<&Job> = jobs
        .iter()
        .copied()
        .filter(|j| matches!(j.state.as_str(), "succeeded" | "cancelled"))
        .collect();
    let size = *per_page;
    // One page of a list; the page number is kept in range when the list shrinks.
    let page_of = |list: usize, len: usize| pages[list].min(len.saturating_sub(1) / size);
    let pager = |list: usize, len: usize| pager(lang, pages.clone(), list, len, size);
    let visible = |part: Show| *show == Show::All || *show == part;
    let chip = |part: Show, th: &'static str, en: &'static str, count: usize| {
        let show = show.clone();
        let pages = pages.clone();
        html! {
            <button class={classes!("q-chip", (*show == part).then_some("on"))}
                onclick={move |_| { show.set(part); pages.set([0; 3]); }}>
                {lang.t(th, en)}{format!(" {count}")}
            </button>
        }
    };

    let pick_project = |id: Option<Id>| {
        let project = project.clone();
        let episode = episode.clone();
        Callback::from(move |_: MouseEvent| {
            project.set(id);
            episode.set(None);
        })
    };
    let busy_projects: Vec<&Series> = board
        .projects
        .iter()
        .filter(|p| board.jobs.iter().any(|j| j.series_id == p.id))
        .collect();
    let episode_name_now = episode.and_then(|id| board.episodes.iter().find(|e| e.id == id));

    html! {
        <section class="q-page">
            <header class="q-head">
                <div>
                    <h1>{lang.t("คิวงาน", "Queue")}</h1>
                    <p class="muted">{lang.t("เครื่องกำลังทำอะไร อะไรรออยู่ และอะไรต้องให้คุณดู", "What the machine is doing, what waits, and what needs you.")}</p>
                </div>
                <div class="q-head-acts">
                    <button type="button" class={classes!("q-bell", (!attention.is_empty()).then_some("has"), bell.then_some("on"))}
                        onclick={{let bell = bell.clone(); move |_| bell.set(!*bell)}}
                        title={lang.t("งานที่ต้องให้คุณดู", "Jobs that need you")} aria-expanded={bell.to_string()}>
                        {"🔔"}
                        if !attention.is_empty() { <span class="q-bell-count">{attention.len()}</span> }
                    </button>
                    <button class="primary" onclick={props.studio.clone()}>{lang.t("+ ส่งงานจากสตูดิโอ", "+ New job in Studio")}</button>
                </div>
            </header>
            if *bell {
                <div class="q-bell-backdrop" onclick={{let bell = bell.clone(); move |_| bell.set(false)}}></div>
                <aside class="q-bell-panel" role="dialog" aria-label={lang.t("ต้องให้คุณดู", "Needs you")}>
                    <header>
                        {section_title(lang.t("ต้องให้คุณดู", "Needs you"), attention.len(), "bad")}
                        if attention.iter().any(|j| j.state == "failed") || failed_resolved > 0 {
                            <button type="button" class="small ghost q-dismiss-all"
                                title={lang.t("ลบงานที่ล้มเหลวทั้งหมดออกจากรายการ (ไม่ลบคลิปหรือเทค)", "Remove every failed job from the list (clips and takes stay)")}
                                onclick={{
                                    let fire = props.fire.clone();
                                    move |_| {
                                        let fire = fire.clone();
                                        spawn_local(async move {
                                            if crate::web::ask(lang.t("ลบงานที่ล้มเหลวทั้งหมดออกจากรายการ? คลิปและเทคไม่ถูกลบ", "Remove every failed job from the list? Clips and takes stay.")).await {
                                                fire.emit(Action::new("dismiss_failed_jobs", json!({"job": null})));
                                            }
                                        });
                                    }
                                }}>{lang.t("🗑 ลบทั้งหมด", "🗑 Clear all")}</button>
                        }
                        <button type="button" class="godo-icon" onclick={{let bell = bell.clone(); move |_| bell.set(false)}}
                            aria-label={lang.t("ปิด", "Close")}>{"✕"}</button>
                    </header>
                    if attention.is_empty() {
                        <p class="q-note">{lang.t("ไม่มีงานที่ต้องให้คุณดู", "Nothing needs you right now.")}</p>
                    }
                    <ul class="q-list">
                        {for attention.iter().skip(page_of(0, attention.len()) * size).take(size)
                            .map(|job| attention_row(props, job, problem(status, job), resolved(job)))}
                    </ul>
                    {pager(0, attention.len())}
                    if failed_resolved > 0 {
                        <button class="q-more" onclick={{let s = show_resolved.clone(); move |_| s.set(!*s)}}>
                            {if *show_resolved {
                                lang.t("ซ่อนงานที่ล้มเหลวแต่ทำสำเร็จแล้วภายหลัง", "Hide failures that later rendered fine").to_string()
                            } else {
                                format!("{} {failed_resolved} {}", lang.t("แสดงงานที่ล้มเหลวแต่ทำสำเร็จแล้วภายหลัง", "Show"), lang.t("งาน", "failures that later rendered fine"))
                            }}
                        </button>
                    }
                </aside>
            }

            {setup_flag(props)}

            if busy_projects.len() > 1 || episode_name_now.is_some() {
                <div class="q-scope" role="group" aria-label={lang.t("เลือกโปรเจ้คที่จะดู", "Choose a project")}>
                    <button class={classes!("q-chip", project.is_none().then_some("on"))} onclick={pick_project(None)}>
                        {lang.t("ทุกโปรเจ้ค", "All projects")}
                    </button>
                    {for busy_projects.iter().map(|p| html! {
                        <button key={p.id} class={classes!("q-chip", (*project == Some(p.id)).then_some("on"))}
                            onclick={pick_project(Some(p.id))}>{&p.title}</button>
                    })}
                    if let Some(ep) = episode_name_now {
                        <span class="q-chip on q-chip-x">
                            {format!("{} {:02} · {}", lang.t("ตอน", "Ep."), ep.number, ep.title)}
                            <button aria-label={lang.t("ดูทุกตอน", "Show all episodes")}
                                onclick={{let episode = episode.clone(); move |_| episode.set(None)}}>{"×"}</button>
                        </span>
                    }
                </div>
            }

            if !board.jobs.is_empty() {
                <div class="q-tools">
                    <input class="q-search" type="search" value={(*search).clone()}
                        placeholder={lang.t("ค้นหา: ชื่อคลิป ตอน #เลขงาน หรือข้อความ error", "Search: clip, episode, #job or error text")}
                        oninput={{let search = search.clone(); let pages = pages.clone(); move |e: InputEvent| {
                            search.set(e.target_unchecked_into::<web_sys::HtmlInputElement>().value());
                            pages.set([0; 3]);
                        }}}/>
                    <div class="q-scope" role="group" aria-label={lang.t("กรองตามสถานะ", "Filter by state")}>
                        {chip(Show::All, "ทั้งหมด", "All", jobs.len())}
                        {chip(Show::Running, "กำลังทำ", "Running", running.len())}
                        {chip(Show::Waiting, "รอคิว", "Waiting", waiting.len())}
                        {chip(Show::Finished, "เสร็จแล้ว", "Finished", done.len())}
                    </div>
                    <label class="q-size">
                        {lang.t("แสดงต่อหน้า", "Per page")}
                        <select onchange={{let per_page = per_page.clone(); let pages = pages.clone(); move |e: Event| {
                            let n = e.target_unchecked_into::<web_sys::HtmlSelectElement>().value().parse().unwrap_or(12);
                            if let Some(s) = theme_storage() { let _ = s.set_item(PAGE_KEY, &n.to_string()); }
                            per_page.set(n);
                            pages.set([0; 3]);
                        }}}>
                            {for PAGE_SIZES.iter().map(|n| html! {<option value={n.to_string()} selected={*n == size}>{format!("{n} {}", lang.t("การ์ด", "cards"))}</option>})}
                        </select>
                    </label>
                </div>
            }

            if board.jobs.is_empty() {
                <div class="q-empty-all">
                    <img src="godo.png" alt=""/>
                    <b>{lang.t("ยังไม่มีงานในคิว", "Nothing in the queue yet")}</b>
                    <p class="muted">{lang.t("ส่งงานจากสตูดิโอหรือกระดานซีน หรือบอกโกโดให้ทำให้ก็ได้ งานจะขึ้นที่นี่", "Send a job from Studio or a scene board, or ask GODO. It shows up here.")}</p>
                    <button class="primary" onclick={props.studio.clone()}>{lang.t("ไปที่สตูดิโอ", "Open Studio")}</button>
                </div>
            } else {
                <div class="q-layout">
                    <div class="q-main">
                        if visible(Show::Running) {
                        <section class="q-section">
                            {section_title(lang.t("กำลังทำ", "Running now"), running.len(), "run")}
                            if running.is_empty() {
                                <p class="q-idle">
                                    <span class="q-dot"></span>
                                    {if waiting.is_empty() {
                                        lang.t("เครื่องว่าง ไม่มีงานรอ", "The machine is idle and nothing is waiting.")
                                    } else if props.status.as_ref().is_some_and(|s| s.waiting_for_worker) {
                                        lang.t("งานถัดไปกำลังเริ่มจากเบื้องหลัง", "The next job is starting in the background.")
                                    } else {
                                        lang.t("เครื่องว่าง งานถัดไปจะเริ่มเอง", "The machine is idle. The next job starts by itself.")
                                    }}
                                </p>
                            }
                            {for running.iter().map(|job| now_card(props, job, now))}
                        </section>
                        }

                        if visible(Show::Waiting) {
                        <section class="q-section">
                            {section_title(lang.t("รอคิว", "Waiting"), waiting.len(), "")}
                            if waiting.is_empty() {
                                <p class="q-note">{lang.t("ไม่มีงานรอ", "Nothing is waiting.")}</p>
                            } else {
                                <ol class="q-list">
                                    {for waiting.iter().enumerate()
                                        .skip(page_of(1, waiting.len()) * size).take(size)
                                        .map(|(place, job)| waiting_row(props, job, place + 1))}
                                </ol>
                                {pager(1, waiting.len())}
                            }
                        </section>
                        }

                        if visible(Show::Finished) {
                        <section class="q-section">
                            {section_title(lang.t("เสร็จแล้ว", "Finished"), done.len(), "good")}
                            if done.is_empty() {
                                <p class="q-note">{lang.t("งานที่เสร็จจะขึ้นที่นี่พร้อมภาพตัวอย่าง", "Finished jobs show up here with a picture.")}</p>
                            } else {
                                <div class="q-done">
                                    {for done.iter().skip(page_of(2, done.len()) * size).take(size)
                                        .map(|job| done_card(props, job))}
                                </div>
                                {pager(2, done.len())}
                            }
                        </section>
                        }
                    </div>

                    <aside class="q-side">
                        {episodes_card(props, &project, &episode, &ep_search, &ep_strip)}
                        {gpu_card(props, now)}
                    </aside>
                </div>
            }
        </section>
    }
}

fn section_title(title: &'static str, count: usize, tone: &'static str) -> Html {
    html! {<h3 class="q-title">{title}<span class={classes!("q-count", tone)}>{count}</span></h3>}
}

/// Page buttons under a list: ‹ 1 2 3 … › with the count shown, hidden when one page holds it all.
fn pager(lang: Lang, pages: UseStateHandle<[usize; 3]>, list: usize, len: usize, size: usize) -> Html {
    let count = len.div_ceil(size.max(1));
    if count <= 1 {
        return Html::default();
    }
    let now = pages[list].min(count - 1);
    let go = |to: usize| {
        let pages = pages.clone();
        Callback::from(move |_: MouseEvent| {
            let mut next = *pages;
            next[list] = to;
            pages.set(next);
        })
    };
    // First, last and the pages next to this one; gaps become "…".
    let shown: Vec<usize> = (0..count).filter(|p| *p == 0 || *p + 1 == count || p.abs_diff(now) <= 2).collect();
    html! {
        <nav class="q-pager" aria-label={lang.t("เลือกหน้า", "Pages")}>
            <button class="small ghost" disabled={now == 0} onclick={go(now.saturating_sub(1))}>{"‹"}</button>
            {for shown.iter().enumerate().map(|(i, p)| html! {
                <>
                    if i > 0 && shown[i - 1] + 1 != *p { <span class="q-gap">{"…"}</span> }
                    <button class={classes!("small", if *p == now { "primary" } else { "ghost" })} onclick={go(*p)}>{p + 1}</button>
                </>
            })}
            <button class="small ghost" disabled={now + 1 >= count} onclick={go(now + 1)}>{"›"}</button>
            <span class="muted">{format!("{}–{} / {len}", now * size + 1, ((now + 1) * size).min(len))}</span>
        </nav>
    }
}

fn setup_flag(props: &Props) -> Html {
    let lang = props.lang;
    let Some(status) = props.status.as_ref() else {
        return Html::default();
    };
    let hint = if !status.tela_ready {
        lang.t("ยังไม่ได้เลือก Tela Official งานจะยังไม่เริ่ม", "Tela Official is not set up, so jobs will not start.")
    } else if !status.model_root_ready {
        lang.t("ยังไม่ได้เลือกโฟลเดอร์โมเดล", "No models folder is chosen yet.")
    } else if !status.media_ready {
        lang.t("ยังไม่ได้ตั้ง FFmpeg และ FFprobe", "FFmpeg and FFprobe are not set up yet.")
    } else if !status.devices.iter().any(|d| d.enabled) {
        lang.t("ยังไม่ได้เปิดใช้การ์ดจอ NVIDIA", "No NVIDIA GPU is enabled.")
    } else {
        return Html::default();
    };
    html! {
        <div class="q-flag">
            <span>{hint}</span>
            <button onclick={props.settings.clone()}>{lang.t("เปิดการตั้งค่า", "Open settings")}</button>
        </div>
    }
}

/// "Project › Ep. 01 Title › Scene 2 · Shot 3"
fn place(board: &Board, job: &Job, lang: Lang) -> String {
    let project = board.projects.iter().find(|p| p.id == job.series_id);
    let episode = board.episodes.iter().find(|e| e.id == job.episode_id);
    let mut out = String::new();
    if let Some(p) = project {
        out.push_str(&p.title);
        out.push_str(" › ");
    }
    match episode {
        Some(e) => out.push_str(&format!("{} {:02} {}", lang.t("ตอน", "Ep."), e.number, e.title)),
        None => out.push_str(&format!("{} #{}", lang.t("ตอน", "Episode"), job.episode_id)),
    }
    if job.scene_number > 0 {
        out.push_str(&format!(
            " › {} {} · {} {}",
            lang.t("ซีน", "Scene"),
            job.scene_number,
            lang.t("ช็อต", "Shot"),
            job.shot_number
        ));
    }
    out
}

fn title(job: &Job, lang: Lang) -> String {
    let name = if job.shot_title.trim().is_empty() {
        format!("{} #{}", lang.t("งาน", "Job"), job.id)
    } else {
        job.shot_title.clone()
    };
    // A hunt render says which render and prompt version it is.
    if job.hunt_seed > 0 {
        format!(
            "{name} · {} Take {} · Seed {}{}",
            lang.t("ล่า", "hunt"),
            job.hunt_take.max(1),
            job.hunt_seed,
            if job.prompt_fix { lang.t(" · แก้พรอมต์", " · prompt fixed") } else { "" }
        )
    } else {
        name
    }
}

fn spec_line(job: &Job, lang: Lang) -> String {
    let spec = &job.spec;
    let size = format!("{}×{}", spec.width, spec.height);
    if spec.still_output() {
        format!("{} · {size}", mode_name(lang, spec.mode))
    } else {
        format!("{} · {} {} · {size}", mode_name(lang, spec.mode), spec.seconds, lang.t("วิ", "s"))
    }
}

fn clock(ms: f64) -> String {
    let total = (ms / 1000.0).max(0.0) as u64;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn took(job: &Job, now: f64) -> Option<f64> {
    job.elapsed_ms.map(|ms| ms as f64).or_else(|| {
        job.started_ms
            .filter(|_| in_progress(job))
            .map(|ms| (now - ms as f64).max(0.0))
    })
}

fn picture(job: &Job) -> Html {
    match job.thumbnail.as_deref() {
        Some(path) => html! {<img src={asset_url(path)} alt="" loading="lazy" decoding="async"/>},
        None => html! {<span class="q-pic-empty" aria-hidden="true">
            <svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="3"/><path d="M10.4 9.1v5.8l4.8-2.9z"/></svg>
        </span>},
    }
}

const STEPS: [(&str, &str, &str); 5] = [
    ("preflight", "ตรวจเครื่อง", "Check"),
    ("prepare", "เตรียมพรอมต์และเสียง", "Prompt and voices"),
    ("render", "สร้างใน Tela", "Render"),
    ("media", "ตรวจไฟล์", "Files"),
    ("qc", "Smart Audit", "Smart Audit"),
];

fn now_card(props: &Props, job: &Job, now: f64) -> Html {
    let lang = props.lang;
    let stage = match job.stage.as_deref().unwrap_or("preflight") {
        "prompt_fix" | "notebook" | "voices" => "prepare",
        other => other,
    };
    let current = STEPS.iter().position(|(key, ..)| *key == stage).unwrap_or(0);
    let gpu = props.status.as_ref().and_then(|s| {
        s.devices.iter().find(|d| job.worker.as_deref().is_some_and(|w| w == d.uuid || w == d.id))
    });
    let cancelling = job.state == "cancel_requested";
    let open = props.open_episode.clone();
    let (series, episode) = (job.series_id, job.episode_id);
    html! {
        <article key={job.id} class="q-now">
            <div class="q-pic">{picture(job)}<span class="q-live"></span></div>
            <div class="q-now-main">
                <div class="q-now-top">
                    <div class="q-name">
                        <b>{title(job, lang)}</b>
                        <small>{place(&props.board, job, lang)}</small>
                    </div>
                    <div class="q-time">
                        <b>{took(job, now).map(clock).unwrap_or_else(|| "0:00".into())}</b>
                        <small>{if job.stage.as_deref() == Some("retry") {
                            lang.t("กำลังลองใหม่", "Retrying")
                        } else if cancelling {
                            lang.t("กำลังยกเลิก", "Cancelling")
                        } else {
                            lang.t("ใช้เวลาแล้ว", "Elapsed")
                        }}</small>
                    </div>
                </div>
                <ol class="q-steps">
                    {for STEPS.iter().enumerate().map(|(i, (_, th, en))| html! {
                        <li class={classes!(
                            (i < current).then_some("done"),
                            (i == current).then_some("now"))}>{lang.t(th, en)}</li>
                    })}
                </ol>
                <div class="q-now-foot">
                    <span class="q-meta">{spec_line(job, lang)}</span>
                    if let Some(gpu) = gpu {
                        <span class="q-meta">{format!("{} · VRAM {:.1}/{:.0} GB", gpu.name, gpu.used_mib as f64 / 1024.0, gpu.total_mib as f64 / 1024.0)}</span>
                    }
                    if job.attempt > 1 {
                        <span class="q-meta">{format!("{} {}", lang.t("ครั้งที่", "Attempt"), job.attempt)}</span>
                    }
                    <span class="q-grow"></span>
                    <button class="small" onclick={move |_| open.emit((series, episode))}>{lang.t("เปิดตอน", "Open episode")}</button>
                    if !cancelling {
                        <button class="small q-stop" onclick={action(&props.fire, "cancel_job", json!({"job": job.id}))}>{lang.t("หยุดงานนี้", "Stop")}</button>
                    }
                </div>
            </div>
        </article>
    }
}

fn attention_row(props: &Props, job: &Job, issue: Option<Problem>, resolved: bool) -> Html {
    let lang = props.lang;
    let open = props.open_episode.clone();
    let (series, episode) = (job.series_id, job.episode_id);
    let (reason, detail, settings) = match issue {
        Some(Problem::Blocked(code)) => (blocked_reason(code, lang), None, false),
        Some(Problem::Setup(text)) => (lang.t("โมเดลหรือเครื่องยังไม่พร้อมสำหรับงานนี้", "A model or tool this job needs is not ready."), Some(text.to_string()), true),
        None => (lang.t("งานนี้ไม่สำเร็จ", "This job failed."), job.error.clone(), false),
    };
    html! {
        <li key={job.id} class={classes!("q-row", if resolved { "q-resolved" } else { "q-bad" })}>
            <span class="q-mark" aria-hidden="true">{if resolved { "✓" } else { "!" }}</span>
            <div class="q-name">
                <b>{title(job, lang)}<span class="q-id">{format!(" #{}", job.id)}</span></b>
                <small>{place(&props.board, job, lang)}</small>
                <p class="q-reason">{reason}
                    if resolved { {" "}<span class="muted">{lang.t("(คลิปนี้เรนเดอร์สำเร็จแล้วภายหลัง)", "(this clip rendered fine later)")}</span> }
                </p>
                // The message itself, as a terminal log: one line per line, scrolled inside, never wrapped.
                if let Some(detail) = detail.filter(|d| !d.trim().is_empty()) {
                    <pre class="q-term" tabindex="0">{detail}</pre>
                }
            </div>
            <div class="q-acts">
                if job.state == "failed" {
                    <button class="small primary" onclick={action(&props.fire, "retry_job", json!({"job": job.id}))}>{lang.t("ลองใหม่", "Retry")}</button>
                }
                if settings {
                    <button class="small" onclick={props.settings.clone()}>{lang.t("ตั้งค่า", "Settings")}</button>
                }
                <button class="small" onclick={move |_| open.emit((series, episode))}>{lang.t("เปิดตอน", "Open episode")}</button>
                if job.state == "queued" {
                    <button class="small ghost" onclick={action(&props.fire, "cancel_job", json!({"job": job.id}))}>{lang.t("เอาออก", "Remove")}</button>
                }
                if job.state == "failed" {
                    <button class="small ghost q-dismiss" title={lang.t("ลบรายการนี้ออกจากรายการแจ้งเตือน (ไม่ลบคลิป)", "Remove this from the list (the clip stays)")}
                        aria-label={lang.t("ลบรายการนี้", "Remove this")}
                        onclick={action(&props.fire, "dismiss_failed_jobs", json!({"job": job.id}))}>{"✕"}</button>
                }
            </div>
        </li>
    }
}

fn waiting_row(props: &Props, job: &Job, place_in_line: usize) -> Html {
    let lang = props.lang;
    html! {
        <li key={job.id} class="q-row">
            <span class="q-place">{place_in_line}</span>
            <div class="q-name">
                <b>{title(job, lang)}</b>
                <small>{place(&props.board, job, lang)}</small>
            </div>
            <span class="q-meta">{spec_line(job, lang)}</span>
            <div class="q-acts">
                <button class="small ghost" title={lang.t("เอาออกจากคิว", "Remove from the queue")}
                    onclick={action(&props.fire, "cancel_job", json!({"job": job.id}))}>{lang.t("เอาออก", "Remove")}</button>
            </div>
        </li>
    }
}

fn done_card(props: &Props, job: &Job) -> Html {
    let lang = props.lang;
    let open = props.open_episode.clone();
    let (series, episode) = (job.series_id, job.episode_id);
    let cancelled = job.state == "cancelled";
    html! {
        <article key={job.id} class={classes!("q-card", cancelled.then_some("off"))}>
            <button class="q-card-pic" title={lang.t("เปิดตอนนี้", "Open this episode")}
                onclick={move |_| open.emit((series, episode))}>{picture(job)}</button>
            <div class="q-card-meta">
                <b title={title(job, lang)}>{title(job, lang)}</b>
                <small title={place(&props.board, job, lang)}>{place(&props.board, job, lang)}</small>
                <div class="q-card-foot">
                    if cancelled {
                        <span class="q-pill">{lang.t("ยกเลิกแล้ว", "Cancelled")}</span>
                        <button class="small ghost" onclick={action(&props.fire, "retry_job", json!({"job": job.id}))}>{lang.t("ทำใหม่", "Run again")}</button>
                    } else {
                        <span class="q-pill good">{lang.t("เสร็จ", "Done")}</span>
                        <small>{job.elapsed_ms.map(|ms| clock(ms as f64)).unwrap_or_default()}</small>
                    }
                </div>
            </div>
        </article>
    }
}

fn episodes_card(
    props: &Props,
    project: &UseStateHandle<Option<Id>>,
    episode: &UseStateHandle<Option<Id>>,
    search: &UseStateHandle<String>,
    strip: &NodeRef,
) -> Html {
    let lang = props.lang;
    let board = &props.board;
    let rows: Vec<_> = board
        .reports
        .iter()
        .filter_map(|r| board.episodes.iter().find(|e| e.id == r.episode_id).map(|e| (e, r)))
        .filter(|(e, _)| project.is_none_or(|id| e.series_id == id))
        .filter(|(e, r)| r.required > 0 || board.jobs.iter().any(|j| j.episode_id == e.id))
        .filter(|(e, _)| {
            // "5", "ep5", "EP 05" find episode 5; other text looks in the episode and project titles.
            let wanted = search.trim().to_lowercase();
            let digits: String = wanted.chars().filter(char::is_ascii_digit).collect();
            let number_only = !digits.is_empty() && wanted.trim_start_matches("ep").trim().chars().all(|c| c.is_ascii_digit());
            wanted.is_empty()
                || (number_only && digits.parse::<i64>().is_ok_and(|n| e.number == n))
                || (!number_only
                    && (e.title.to_lowercase().contains(&wanted)
                        || board.projects.iter().any(|p| p.id == e.series_id && p.title.to_lowercase().contains(&wanted))))
        })
        .collect();
    let slide = |step: f64| {
        let strip = strip.clone();
        Callback::from(move |_: MouseEvent| {
            if let Some(list) = strip.cast::<web_sys::Element>() {
                list.scroll_by_with_x_and_y(step * f64::from(list.client_width()), 0.0);
            }
        })
    };
    let count = rows.len();
    html! {
        <section class="q-box q-eps-box">
            <div class="q-eps-head">
                <h3>{lang.t("ความคืบหน้าแต่ละตอน", "Episodes")}<span class="q-count">{count}</span></h3>
                <input class="q-eps-search" type="search" value={(**search).clone()}
                    placeholder={lang.t("EP เช่น 5", "EP no., e.g. 5")} aria-label={lang.t("ค้นหาตอน", "Find an episode")}
                    oninput={{let search = search.clone(); move |e: InputEvent| search.set(e.target_unchecked_into::<web_sys::HtmlInputElement>().value())}}/>
                <button type="button" class="q-eps-arrow" onclick={slide(-1.0)} disabled={count < 2} aria-label={lang.t("ตอนก่อนหน้า", "Previous episode")}>{"‹"}</button>
                <button type="button" class="q-eps-arrow" onclick={slide(1.0)} disabled={count < 2} aria-label={lang.t("ตอนถัดไป", "Next episode")}>{"›"}</button>
            </div>
            if rows.is_empty() {
                <p class="q-note">{if search.is_empty() {
                    lang.t("ตอนที่มีช็อตจะขึ้นที่นี่", "Episodes with shots show up here.")
                } else {
                    lang.t("ไม่พบตอนนี้", "No episode matches.")
                }}</p>
            }
            <ul class="q-eps q-eps-strip" ref={strip.clone()}>
                {for rows.into_iter().enumerate().map(|(index, (ep, r))| {
                    let (series, id) = (ep.series_id, ep.id);
                    let pick = {
                        let episode_ref: &UseStateHandle<Option<Id>> = episode;
                        let episode = episode.clone();
                        let current = **episode_ref;
                        move |_| episode.set(if current == Some(id) { None } else { Some(id) })
                    };
                    let open = props.open_episode.clone();
                    let required = r.required.max(1) as f64;
                    let ready = r.required > 0 && r.passed == r.required;
                    html! {
                        <li key={id} class={classes!((**episode == Some(id)).then_some("on"))} data-of={format!("{}/{count}", index + 1)}>
                            <button class="q-ep" onclick={pick} title={lang.t("ดูเฉพาะงานของตอนนี้", "Show only this episode's jobs")}>
                                <span class="q-ep-name">
                                    <b>{format!("{:02} · {}", ep.number, ep.title)}</b>
                                    <small>{board.projects.iter().find(|p| p.id == series).map(|p| p.title.clone()).unwrap_or_default()}</small>
                                </span>
                                <span class="q-bar" aria-hidden="true">
                                    <i class="made" style={format!("width:{:.0}%", r.rendered as f64 / required * 100.0)}></i>
                                    <i class="pass" style={format!("width:{:.0}%", r.passed as f64 / required * 100.0)}></i>
                                </span>
                            </button>
                            <div class="q-ep-acts">
                                <small>{format!("{} {}/{} · {} {}/{}", lang.t("สร้าง", "made"), r.rendered, r.required, lang.t("ผ่าน", "passed"), r.passed, r.required)}
                                    {if r.needs_fix > 0 { format!(" · {} {}", r.needs_fix, lang.t("ต้องแก้", "to fix")) } else { String::new() }}</small>
                                if ready { <span class="q-pill good">{lang.t("พร้อมส่งออก", "Ready")}</span> }
                                if let Some(path) = &ep.final_artifact {
                                    <a class="q-mp4" href={asset_url(path)} download="episode.mp4" title={lang.t("ดาวน์โหลดไฟล์ตอน", "Download the episode file")}>{"⬇ MP4"}</a>
                                }
                                <button class="small ghost" onclick={move |_| open.emit((series, id))}>{lang.t("เปิด", "Open")}</button>
                            </div>
                        </li>
                    }
                })}
            </ul>
        </section>
    }
}

fn gpu_card(props: &Props, now: f64) -> Html {
    let lang = props.lang;
    let board = &props.board;
    html! {
        <section class="q-box">
            <h3>{lang.t("การ์ดจอ", "GPUs")}</h3>
            {match props.status.as_ref() {
                None => html! {<p class="q-note">{lang.t("กำลังอ่านข้อมูลเครื่อง…", "Reading the hardware…")}</p>},
                Some(status) if status.devices.is_empty() => html! {
                    <p class="q-note">{lang.t("ไม่พบการ์ด NVIDIA", "No NVIDIA GPU found.")}</p>
                },
                Some(status) => html! {<ul class="q-gpus">
                    {for status.devices.iter().map(|d| {
                        let job = board.jobs.iter().find(|j| in_progress(j)
                            && j.worker.as_deref().is_some_and(|w| w == d.uuid || w == d.id));
                        let (state, tone) = if !d.enabled {
                            (lang.t("ปิดใช้", "Off"), "")
                        } else if job.is_some() {
                            (lang.t("กำลังทำงาน", "Working"), "run")
                        } else {
                            (lang.t("ว่าง", "Idle"), "good")
                        };
                        let used = d.used_mib as f64 / d.total_mib.max(1) as f64 * 100.0;
                        html! {<li key={d.uuid.clone()}>
                            <div class="q-gpu-top"><b>{&d.name}</b><span class={classes!("q-pill", tone)}>{state}</span></div>
                            <span class="q-bar" aria-hidden="true"><i class="made" style={format!("width:{used:.0}%")}></i></span>
                            <small>
                                {format!("VRAM {:.1}/{:.0} GB", d.used_mib as f64 / 1024.0, d.total_mib as f64 / 1024.0)}
                                {d.temperature_c.map(|c| format!(" · {c:.0} °C")).unwrap_or_default()}
                                {d.gpu_percent.map(|p| format!(" · {p:.0}%")).unwrap_or_default()}
                            </small>
                            if let Some(job) = job {
                                <small class="q-gpu-job">{format!("{} · {}", title(job, lang), took(job, now).map(clock).unwrap_or_default())}</small>
                            }
                        </li>}
                    })}
                </ul>},
            }}
        </section>
    }
}

#[derive(Clone, Copy)]
enum Problem<'a> {
    Blocked(&'a str),
    Setup(&'a str),
}

/// Why a queued job cannot start; `None` for one that only waits its turn.
fn problem<'a>(status: Option<&'a RuntimeStatus>, job: &'a Job) -> Option<Problem<'a>> {
    if job.state != "queued" {
        return None;
    }
    if let Some(code) = job.blocked.as_deref() {
        return Some(Problem::Blocked(code));
    }
    if let Some(error) = job.error.as_deref() {
        return Some(Problem::Setup(error));
    }
    status?
        .model_errors
        .iter()
        .find(|(mode, _)| *mode == job.spec.mode)
        .map(|(_, err)| Problem::Setup(err.as_str()))
}

fn blocked_reason(code: &str, lang: Lang) -> &'static str {
    match code {
        "scene_skipped" => lang.t("ซีนนี้ถูกข้ามอยู่ คืนซีนเข้าตอนก่อน", "This scene is skipped. Put it back in the episode first."),
        "source_not_selected" => lang.t("ช็อตก่อนหน้ายังไม่ได้เลือกเทค", "Pick a take for the shot before this one."),
        "source_stale" => lang.t("เทคของช็อตก่อนหน้าเก่าแล้ว สร้างใหม่ก่อน", "The previous shot's take is out of date. Render it again first."),
        "source_is_still" => lang.t("ช็อตก่อนหน้าเป็นภาพนิ่ง ต่อจากภาพนิ่งไม่ได้", "The previous shot is a still, so this one cannot continue from it."),
        "source_no_tail" => lang.t("เทคก่อนหน้าไม่มีเฟรมสุดท้าย", "The previous take has no last frame."),
        _ => lang.t("งานนี้ยังเริ่มไม่ได้", "This job cannot start yet."),
    }
}

fn in_progress(job: &Job) -> bool {
    matches!(job.state.as_str(), "running" | "cancel_requested")
}
