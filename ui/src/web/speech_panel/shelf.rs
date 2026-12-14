// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! One shelf of the sound library: the folders kept for it on the left, their audio files on the right.
//! Files can be played, shown in Explorer, or picked and added to a project's references.

use super::*;
use crate::web::pickers::pick;
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Deserialize, PartialEq)]
struct Folder {
    path: String,
    name: String,
    default: bool,
    #[serde(default)]
    auto: bool,
    exists: bool,
    files: usize,
}

#[derive(Clone, Deserialize, PartialEq)]
struct SoundFile {
    path: String,
    name: String,
    folder: String,
    kind: String,
    bytes: u64,
    #[serde(default)]
    modified_ms: u64,
}

/// The track a file is a version of: its name without the extension and without a version
/// mark at the end ("_v2", " v3", "-ver4", "version 5", "rev2", " (3)", " - copy", "final").
/// Numbered names of a pack ("battle_01", "battle_02") stay separate tracks.
pub(super) fn track_key(name: &str) -> String {
    let mut stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem).trim().to_lowercase();
    loop {
        let before = stem.len();
        for word in [" - copy", " copy", "-copy", "_copy", " final", "_final", "-final", " สำเนา"] {
            if let Some(rest) = stem.strip_suffix(word) {
                stem = rest.trim_end().to_owned();
            }
        }
        // " (3)"
        if stem.ends_with(')')
            && let Some(open) = stem.rfind('(')
            && open + 2 < stem.len()
            && stem[open + 1..stem.len() - 1].chars().all(|c| c.is_ascii_digit())
        {
            stem = stem[..open].trim_end().to_owned();
        }
        // "_v2", " ver 3", "-version4", "rev 2"
        let digits = stem.trim_end_matches(|c: char| c.is_ascii_digit());
        if digits.len() < stem.len() {
            let word = digits.trim_end_matches([' ', '.']);
            for mark in ["version", "ver", "rev", "v"] {
                if let Some(rest) = word.strip_suffix(mark)
                    && (rest.is_empty() || rest.ends_with([' ', '_', '-', '.']))
                {
                    stem = rest.trim_end_matches([' ', '_', '-', '.']).to_owned();
                    break;
                }
            }
        }
        if stem.len() == before || stem.is_empty() {
            break;
        }
    }
    if stem.is_empty() { name.to_lowercase() } else { stem }
}

#[derive(Clone, Deserialize, PartialEq)]
struct ShelfData {
    folders: Vec<Folder>,
    files: Vec<SoundFile>,
    truncated: bool,
}

#[derive(Properties, PartialEq)]
pub(super) struct Props {
    /// `voice`, `bgm`, `music` or `effects`.
    pub shelf: &'static str,
    pub visible: bool,
    pub lang: Lang,
    pub play: Callback<(String, String)>,
    /// The search box of the page above, when this shelf sits under another list: the shelf
    /// then shows no search box of its own (one search per page).
    #[prop_or_default]
    pub search: Option<String>,
}

/// The files picked for "add to project". A reducer, so quick clicks each see the latest set.
#[derive(Default, PartialEq)]
struct Picked(BTreeSet<String>);

enum Pick {
    Toggle(String),
    /// Pick all of these, or drop them all when every one is already picked.
    Flip(Vec<String>),
    Clear,
}

impl Reducible for Picked {
    type Action = Pick;

    fn reduce(self: Rc<Self>, action: Pick) -> Rc<Self> {
        let mut set = self.0.clone();
        match action {
            Pick::Toggle(path) => {
                if !set.remove(&path) {
                    set.insert(path);
                }
            }
            Pick::Flip(paths) => {
                if paths.iter().all(|p| set.contains(p)) {
                    for p in &paths {
                        set.remove(p);
                    }
                } else {
                    set.extend(paths);
                }
            }
            Pick::Clear => set.clear(),
        }
        Rc::new(Picked(set))
    }
}

/// Rows drawn at once; more come with "show more".
/// Rows per page, as in the other sound tabs.
const PAGE: usize = 20;

#[function_component(Shelf)]
pub(super) fn shelf(props: &Props) -> Html {
    let lang = props.lang;
    let data = use_state(|| None::<ShelfData>);
    let projects = use_state(Vec::<Series>::new);
    let error = use_state(String::new);
    let note = use_state(String::new);
    let busy = use_state(|| false);
    let epoch = use_state(|| 0_u32);
    let query = use_state(String::new);
    let folder = use_state(|| None::<String>);
    let picked = use_reducer(Picked::default);
    let target = use_state(|| None::<Id>);
    let page = use_state(|| 0_usize);
    // A search over every file on disk, for shelves with more files than the list holds.
    let deep = use_state(String::new);
    // Tracks whose older versions are unfolded.
    let unfolded = use_state(std::collections::BTreeSet::<String>::new);
    {
        let (data, projects, error) = (data.clone(), projects.clone(), error.clone());
        let shelf = props.shelf;
        use_effect_with((props.visible, shelf, *epoch, (*deep).clone()), move |(visible, shelf, _, deep)| {
            let active = Rc::new(Cell::new(true));
            let (visible, shelf, deep) = (*visible, *shelf, deep.clone());
            if visible {
                let current = active.clone();
                spawn_local(async move {
                    let result = invoke::<ShelfData>("sound_shelf", json!({"shelf": shelf, "query": (!deep.is_empty()).then_some(deep)})).await;
                    let board = invoke::<Board>("board", json!({})).await;
                    if current.get() {
                        match result {
                            Ok(view) => {
                                data.set(Some(view));
                                error.set(String::new());
                            }
                            Err(problem) => error.set(problem),
                        }
                        if let Ok(board) = board {
                            projects.set(board.projects);
                        }
                    }
                });
            }
            move || active.set(false)
        });
    }
    let reload = {
        let epoch = epoch.clone();
        Callback::from(move |_: MouseEvent| epoch.set(epoch.wrapping_add(1)))
    };
    let bind = {
        let (epoch, note, busy) = (epoch.clone(), note.clone(), busy.clone());
        let shelf = props.shelf;
        Callback::from(move |_: MouseEvent| {
            let (epoch, note, busy) = (epoch.clone(), note.clone(), busy.clone());
            spawn_local(async move {
                let Ok(paths) = pick("folder", None, false).await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                busy.set(true);
                match invoke::<()>("sound_bind", json!({"shelf": shelf, "folder": path})).await {
                    Ok(()) => {
                        note.set(lang.t("ผูกโฟลเดอร์แล้ว", "Folder kept on this shelf.").into());
                        epoch.set(epoch.wrapping_add(1));
                    }
                    Err(problem) => note.set(problem),
                }
                busy.set(false);
            });
        })
    };
    let unbind = |path: String| {
        let (epoch, note, folder) = (epoch.clone(), note.clone(), folder.clone());
        let shelf = props.shelf;
        Callback::from(move |_: MouseEvent| {
            let (epoch, note, folder, path) = (epoch.clone(), note.clone(), folder.clone(), path.clone());
            spawn_local(async move {
                match invoke::<()>("sound_unbind", json!({"shelf": shelf, "folder": path})).await {
                    Ok(()) => {
                        if folder.as_deref() == Some(path.as_str()) {
                            folder.set(None);
                        }
                        note.set(lang.t("เลิกผูกโฟลเดอร์แล้ว ไฟล์ในเครื่องยังอยู่ครบ", "Folder removed from the shelf; its files are untouched.").into());
                        epoch.set(epoch.wrapping_add(1));
                    }
                    Err(problem) => note.set(problem),
                }
            });
        })
    };
    let reveal = |path: String| {
        let note = note.clone();
        Callback::from(move |_: MouseEvent| {
            let (note, path) = (note.clone(), path.clone());
            spawn_local(async move {
                if let Err(problem) = invoke::<()>("sound_reveal", json!({"path": path})).await {
                    note.set(problem);
                }
            });
        })
    };
    let add_to_project = {
        let (picked, target, note, busy, projects) =
            (picked.clone(), target.clone(), note.clone(), busy.clone(), projects.clone());
        let files = data.as_ref().map(|d| d.files.clone()).unwrap_or_default();
        Callback::from(move |_: MouseEvent| {
            let Some(series) = *target else {
                note.set(lang.t("เลือกโปรเจ้คก่อน", "Choose a project first.").into());
                return;
            };
            let chosen: Vec<SoundFile> = files.iter().filter(|f| picked.0.contains(&f.path)).cloned().collect();
            let title = projects.iter().find(|p| p.id == series).map(|p| p.title.clone()).unwrap_or_default();
            let (picked, note, busy) = (picked.clone(), note.clone(), busy.clone());
            busy.set(true);
            spawn_local(async move {
                let mut added = 0;
                let mut failed = Vec::new();
                for file in &chosen {
                    let args = json!({"series": series, "kind": "media", "title": file.name, "file": file.path});
                    match invoke::<Id>("import_asset", args).await {
                        Ok(_) => added += 1,
                        Err(problem) => failed.push(format!("{}: {problem}", file.name)),
                    }
                }
                note.set(if failed.is_empty() {
                    format!("{} {added} {} {title} {}", lang.t("เพิ่ม", "Added"), lang.t("ไฟล์เข้าโปรเจ้ค", "files to"),
                        lang.t("แล้ว (คลังอ้างอิง → สื่ออื่น)", "(references → other media)"))
                } else {
                    format!("{} {added} · {} {}", lang.t("เพิ่มได้", "Added"), lang.t("ไม่สำเร็จ:", "Failed:"), failed.join(" · "))
                });
                picked.dispatch(Pick::Clear);
                busy.set(false);
            });
        })
    };

    let Some(view) = data.as_ref() else {
        return html! {
            if error.is_empty() {
                <p class="muted" role="status">{lang.t("กำลังอ่านโฟลเดอร์…", "Reading folders…")}</p>
            } else {
                <p class="error-text" role="alert">{&*error}</p>
            }
        };
    };
    let words = props.search.as_deref().unwrap_or(query.as_str()).trim().to_lowercase();
    let files: Vec<&SoundFile> = view
        .files
        .iter()
        .filter(|f| folder.as_ref().is_none_or(|p| &f.folder == p))
        .filter(|f| words.is_empty() || f.name.to_lowercase().contains(&words) || f.path.to_lowercase().contains(&words))
        .collect();
    // Versions of one track: the newest file first; v1 is the oldest.
    let mut tracks: std::collections::HashMap<String, Vec<&SoundFile>> = std::collections::HashMap::new();
    for f in &files {
        tracks.entry(track_key(&f.name)).or_default().push(f);
    }
    for list in tracks.values_mut() {
        list.sort_by_key(|f| std::cmp::Reverse(f.modified_ms));
    }
    let version_of = |f: &SoundFile| -> (usize, usize) {
        let list = &tracks[&track_key(&f.name)];
        let at = list.iter().position(|x| x.path == f.path).unwrap_or(0);
        (list.len() - at, list.len())
    };
    let rows: Vec<&SoundFile> = files
        .iter()
        .copied()
        .filter(|f| {
            let key = track_key(&f.name);
            tracks[&key].first().is_some_and(|newest| newest.path == f.path) || unfolded.contains(&key)
        })
        .collect();
    let total: usize = view.folders.iter().map(|f| f.files).sum();
    let all_picked = !files.is_empty() && files.iter().all(|f| picked.0.contains(&f.path));
    let pick_all = {
        let picked = picked.clone();
        let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        Callback::from(move |_: Event| picked.dispatch(Pick::Flip(paths.clone())))
    };
    let folder_name = |path: &str| {
        view.folders.iter().find(|f| f.path == path).map_or_else(String::new, |f| {
            if f.default { lang.t("โฟลเดอร์ของแอป", "App folder").to_owned() } else { f.name.clone() }
        })
    };

    let pages = rows.len().div_ceil(PAGE).max(1);
    let current = (*page).min(pages - 1);
    let turn = |to: usize| { let page = page.clone(); Callback::from(move |_: MouseEvent| page.set(to)) };
    html! {
        <div class="snd-shelf">
            <div class="snd-files">
                <div class="snd-tools snd-top">
                    if props.search.is_none() {
                    <input type="search" placeholder={lang.t("ค้นหาชื่อไฟล์", "Search file names")} value={(*query).clone()}
                        oninput={let (query, page) = (query.clone(), page.clone()); move |e: InputEvent| {
                            query.set(e.target_unchecked_into::<web_sys::HtmlInputElement>().value());
                            page.set(0);
                        }}/>
                    }
                    <details class="snd-folders-fold">
                        <summary>{format!("📁 {} · {}", lang.t("โฟลเดอร์", "Folders"),
                            folder.as_deref().and_then(|p| view.folders.iter().find(|f| f.path == p)).map_or_else(
                                || lang.t("ทุกโฟลเดอร์", "All folders").to_string(),
                                |f| if f.default { lang.t("โฟลเดอร์ของแอป", "App folder").to_string() } else { f.name.clone() }))}</summary>
            <aside class="snd-folders">
                <div class="snd-folders-head">
                    <b>{lang.t("โฟลเดอร์", "Folders")}</b>
                    <button class="small" disabled={*busy} onclick={bind}>{lang.t("+ ผูกโฟลเดอร์", "+ Keep a folder")}</button>
                </div>
                <button class={classes!("snd-folder-all", folder.is_none().then_some("on"))}
                    onclick={let (folder, page) = (folder.clone(), page.clone()); move |_| { folder.set(None); page.set(0); }}>
                    <span>{lang.t("ทุกโฟลเดอร์", "All folders")}</span><span class="q-count">{total}</span>
                </button>
                <ul>
                    {for view.folders.iter().map(|f| {
                        let on = folder.as_deref() == Some(f.path.as_str());
                        let choose = { let (folder, page) = (folder.clone(), page.clone()); let path = f.path.clone(); move |_| { folder.set(Some(path.clone())); page.set(0); } };
                        html! {
                            <li key={f.path.clone()} class={classes!("snd-folder", on.then_some("on"), (!f.exists).then_some("missing"))}>
                                <button class="snd-folder-pick" onclick={choose} title={f.path.clone()}>
                                    <b>{if f.default { lang.t("โฟลเดอร์ของแอป", "App folder").to_string() } else { f.name.clone() }}</b>
                                    <small>{if f.exists { f.path.clone() } else { format!("{} · {}", lang.t("หาไม่พบ", "Not found"), f.path) }}</small>
                                </button>
                                <span class="q-count">{f.files}</span>
                                <span class="snd-folder-acts">
                                    if f.exists {
                                        <button class="godo-icon" title={lang.t("เปิดใน Explorer", "Open in Explorer")} onclick={reveal(f.path.clone())}>{"↗"}</button>
                                    }
                                    if !f.default && !f.auto {
                                        <button class="godo-icon" title={lang.t("เลิกผูก (ไม่ลบไฟล์)", "Remove from shelf (files stay)")} onclick={unbind(f.path.clone())}>{"×"}</button>
                                    }
                                </span>
                            </li>
                        }
                    })}
                </ul>
                <small class="muted">{lang.t("วางไฟล์ในโฟลเดอร์ของแอปได้เลย หรือผูกโฟลเดอร์ที่เก็บไว้ที่อื่น แอปแค่อ่าน ไม่ย้ายไฟล์",
                    "Drop files in the app folder or keep folders from elsewhere. The app only reads them.")}</small>
            </aside>
                    </details>
                    <small class="muted snd-total">{format!("{} {}", files.len(), lang.t("รายการ", "items"))}</small>
                    if pages > 1 {
                        <span class="snd-pages">
                            <button class="small" disabled={current == 0} onclick={turn(current.saturating_sub(1))} aria-label={lang.t("หน้าก่อน", "Previous page")}>{"‹"}</button>
                            <small>{format!("{}/{pages}", current + 1)}</small>
                            <button class="small" disabled={current + 1 >= pages} onclick={turn(current + 1)} aria-label={lang.t("หน้าถัดไป", "Next page")}>{"›"}</button>
                        </span>
                    }
                    <button class="small" onclick={reload}>{lang.t("อ่านใหม่", "Refresh")}</button>
                </div>
                if !picked.0.is_empty() {
                    <div class="snd-selbar">
                        <b>{format!("{} {} {}", lang.t("เลือก", "Picked"), picked.0.len(), lang.t("ไฟล์", "files"))}</b>
                        <select aria-label={lang.t("โปรเจ้คปลายทาง", "Target project")}
                            onchange={let target = target.clone(); move |e: Event| target.set(e.target_unchecked_into::<HtmlSelectElement>().value().parse().ok())}>
                            <option value="" selected={target.is_none()}>{lang.t("เลือกโปรเจ้ค…", "Choose a project…")}</option>
                            {for projects.iter().map(|p| html! {
                                <option value={p.id.to_string()} selected={*target == Some(p.id)}>{&p.title}</option>
                            })}
                        </select>
                        <button class="primary small" disabled={*busy || target.is_none()} onclick={add_to_project}>{lang.t("เพิ่มเข้าโปรเจ้ค", "Add to project")}</button>
                        <button class="small ghost" onclick={let picked = picked.clone(); move |_| picked.dispatch(Pick::Clear)}>{lang.t("ล้างที่เลือก", "Clear")}</button>
                    </div>
                }
                if !note.is_empty() { <p class="snd-note" role="status">{&*note}</p> }
                if files.is_empty() {
                    <div class="snd-empty">
                        <b>{if total == 0 { lang.t("ยังไม่มีไฟล์เสียงในชั้นนี้", "No audio on this shelf yet") } else { lang.t("ไม่พบไฟล์ตามที่ค้นหา", "No files match") }}</b>
                        if total == 0 {
                            <p class="muted">{lang.t("ผูกโฟลเดอร์ที่เก็บไฟล์ไว้ หรือเปิดโฟลเดอร์ของแอปแล้ววางไฟล์ (WAV MP3 FLAC OGG M4A AAC OPUS)",
                                "Keep a folder that has your files, or open the app folder and drop files in (WAV MP3 FLAC OGG M4A AAC OPUS).")}</p>
                            <div class="snd-form-acts">
                                if let Some(own) = view.folders.iter().find(|f| f.default) {
                                    <button class="small" onclick={reveal(own.path.clone())}>{lang.t("เปิดโฟลเดอร์ของแอป", "Open the app folder")}</button>
                                }
                            </div>
                        }
                    </div>
                } else {
                    <ul class="snd-list">
                        <li class="snd-row snd-row-head">
                            <input type="checkbox" checked={all_picked} onchange={pick_all} aria-label={lang.t("เลือกทั้งหมดที่เห็น", "Pick all shown")}/>
                            <span>{format!("{} {}", files.len(), lang.t("ไฟล์", "files"))}</span>
                        </li>
                        {for rows.iter().skip(current * PAGE).take(PAGE).map(|f| {
                            let (version, versions) = version_of(f);
                            let key = track_key(&f.name);
                            let checked = picked.0.contains(&f.path);
                            let toggle = {
                                let picked = picked.clone();
                                let path = f.path.clone();
                                move |_: Event| picked.dispatch(Pick::Toggle(path.clone()))
                            };
                            let listen = { let play = props.play.clone(); let item = (f.name.clone(), f.path.clone()); move |_| play.emit(item.clone()) };
                            let place = place(&f.path, &f.folder, &folder_name(&f.folder));
                            html! {
                                <li key={f.path.clone()} class={classes!("snd-row", checked.then_some("on"))}>
                                    <input type="checkbox" {checked} onchange={toggle} aria-label={f.name.clone()}/>
                                    <button class="snd-play" aria-label={lang.t("ฟัง", "Play")} onclick={listen}>{"▶"}</button>
                                    <div class="snd-name"><b title={f.name.clone()}>{&f.name}
                                            if versions > 1 { <span class="version-tag">{format!("v{version}")}</span> }
                                            <crate::web::versions::IdTag id={crate::web::versions::short_id("SD", &f.path)} {lang}/></b>
                                        <small title={f.path.clone()}>{place}</small>
                                        if versions > 1 && version == versions {
                                            <button type="button" class="link-button" onclick={let (unfolded, key) = (unfolded.clone(), key.clone()); move |_| {
                                                let mut open = (*unfolded).clone();
                                                if !open.remove(&key) { open.insert(key.clone()); }
                                                unfolded.set(open);
                                            }}>
                                                {if unfolded.contains(&key) { lang.t("ซ่อนเวอร์ชันเก่า", "Hide older versions").to_owned() }
                                                 else { format!("🕘 {} ({})", lang.t("เวอร์ชันเก่า", "Older versions"), versions - 1) }}
                                            </button>
                                        }
                                    </div>
                                    <span class="q-pill">{f.kind.to_uppercase()}</span>
                                    <small class="snd-size">{size(f.bytes)}</small>
                                    <button class="small ghost" onclick={reveal(f.path.clone())}>{lang.t("แสดงไฟล์", "Show")}</button>
                                </li>
                            }
                        })}
                    </ul>
                    if view.truncated || !deep.is_empty() {
                        <p class="muted">
                            {if deep.is_empty() {
                                lang.t("โฟลเดอร์มีไฟล์มาก แสดง 5,000 ไฟล์แรก พิมพ์คำแล้วกดค้นหาทุกไฟล์", "Many files: the first 5,000 are listed. Type a word and search every file.")
                            } else {
                                lang.t("ผลค้นหาจากทุกไฟล์ในโฟลเดอร์", "Results from every file in the folders")
                            }}
                            <button type="button" disabled={query.trim().len() < 2 && deep.is_empty()}
                                onclick={let (deep, query) = (deep.clone(), query.clone()); move |_| deep.set(if deep.is_empty() { query.trim().to_owned() } else { String::new() })}>
                                {if deep.is_empty() {lang.t("ค้นหาทุกไฟล์", "Search every file")} else {lang.t("กลับรายการปกติ", "Back to the list")}}
                            </button>
                        </p>
                    }
                }
            </div>
        </div>
    }
}

/// "Folder name › sub/folder" for a file under a kept folder.
fn place(path: &str, folder: &str, name: &str) -> String {
    let inner = path.get(folder.len()..).unwrap_or_default().trim_start_matches(['\\', '/']);
    match inner.rsplit_once(['\\', '/']) {
        Some((dir, _)) => format!("{name} › {}", dir.replace('\\', " › ")),
        None => name.to_owned(),
    }
}

fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1.0 { format!("{mb:.1} MB") } else { format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0)) }
}

#[cfg(test)]
mod tests {
    use super::track_key;

    #[test]
    fn version_marks_join_one_track_and_pack_numbers_stay_apart() {
        for name in ["Theme.wav", "theme_v2.wav", "Theme v3.mp3", "theme-ver4.flac", "theme (2).wav", "theme - Copy.wav", "theme final.wav", "Theme Version 5.ogg"] {
            assert_eq!(track_key(name), "theme", "{name}");
        }
        assert_ne!(track_key("battle_01.wav"), track_key("battle_02.wav"));
        assert_eq!(track_key("dev2.wav"), "dev2");
        assert_eq!(track_key("v2.wav"), "v2.wav");
        assert_eq!(track_key("เพลงรบ_v2.wav"), "เพลงรบ");
    }
}
