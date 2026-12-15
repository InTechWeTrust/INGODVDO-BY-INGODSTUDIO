// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::i18n::Lang;
use super::*;
use std::collections::BTreeMap;
use web_sys::HtmlInputElement;

#[derive(Properties, PartialEq)]
pub struct LibraryProps {
    pub root: String,
    pub saved_root: String,
    pub model_epoch: u64,
    pub changed: Callback<()>,
    pub lang: Lang,
    #[prop_or_default]
    pub open: bool,
    /// Only the install checklist (the first-run screen), not the whole library.
    #[prop_or_default]
    pub checklist_only: bool,
}

#[function_component(ModelLibrary)]
pub fn model_library(props: &LibraryProps) -> Html {
    let lang = props.lang;
    let inventory = use_state(|| None::<(String, ModelInventory)>);
    let scanning = use_state(|| false);
    let scan_error = use_state(String::new);
    let busy = use_state(|| None::<String>);
    let progress = use_state(|| None::<(u64, u64)>);
    let notice = use_state(|| None::<ModelNotice>);
    let query = use_state(String::new);
    let open = use_state(|| props.open);
    let fast = use_state(Vec::<(String, Step)>::new);
    // The install checklist's ticks: None until the person changes one (then the defaults apply).
    let picked = use_state(|| None::<std::collections::BTreeSet<String>>);
    let category = use_state(|| 0_usize);
    let explained = use_state(|| None::<String>);
    let stop = use_mut_ref(|| false);
    {
        let inventory = inventory.clone();
        let scanning = scanning.clone();
        let scan_error = scan_error.clone();
        use_effect_with(
            (props.root.clone(), props.model_epoch, *open),
            move |(root, _, open)| {
                let active = Rc::new(Cell::new(true));
                scan_error.set(String::new());
                if *open && !root.is_empty() {
                    scanning.set(true);
                    let current = active.clone();
                    let root = root.clone();
                    spawn_local(async move {
                        let result =
                            invoke::<ModelInventory>("scan_model_library", json!({"root":root}))
                                .await;
                        if current.get() {
                            match result {
                                Ok(report) => inventory.set(Some((root, report))),
                                Err(err) => {
                                    inventory.set(None);
                                    scan_error.set(err);
                                }
                            }
                            scanning.set(false);
                        }
                    });
                } else {
                    inventory.set(None);
                    scanning.set(false);
                }
                move || active.set(false)
            },
        );
    }
    use_app_event("model-download", {
        let progress = progress.clone();
        let busy = busy.clone();
        Callback::from(move |value: Value| {
            if value["file"].as_str() == busy.as_deref() {
                progress.set(value["received"].as_u64().zip(value["total"].as_u64()));
            }
        })
    });
    let refresh = {
        let changed = props.changed.clone();
        let notice = notice.clone();
        let open = open.clone();
        move |_| {
            notice.set(None);
            open.set(true);
            changed.emit(());
        }
    };
    let model_action = |entry: &ModelEntry, remove: bool| {
        let root = props.root.clone();
        let entry = entry.clone();
        let progress = progress.clone();
        let busy = busy.clone();
        let notice = notice.clone();
        let change = props.changed.clone();
        Callback::from(move |_| {
            let confirm = if remove {
                let place = if entry.file.contains(':') {
                    entry.file.clone()
                } else {
                    format!("{root}\\{}\\{}", entry.folder, entry.file)
                };
                format!(
                    "{}\n{}\n{place}",
                    if entry.directory {
                        lang.t("ย้ายโฟลเดอร์นี้ไปถังรีไซเคิลของ Windows หรือไม่?", "Move this folder to the Windows Recycle Bin?")
                    } else {
                        lang.t("ย้ายไฟล์นี้ไปถังรีไซเคิลของ Windows หรือไม่?", "Move this file to the Windows Recycle Bin?")
                    },
                    entry.name,
                )
            } else {
                let (license, usage) = license_text(&entry.license, lang);
                format!(
                    "{}\n{} · {}\n{root}\n\n{license}\n{usage}\n\n{}",
                    lang.t(
                        "ดาวน์โหลดโมเดลนี้จาก Hugging Face หรือไม่?",
                        "Download this model from Hugging Face?"
                    ),
                    entry.name,
                    gib(entry.expected_bytes.unwrap_or(0)),
                    lang.t(
                        "ดำเนินการเมื่อยอมรับเงื่อนไขของต้นทางแล้ว",
                        "Continue after accepting the source terms."
                    ),
                )
            };
            let command = if remove {
                "remove_model_file"
            } else {
                "download_model_file"
            };
            let args = json!({"root":root,"folder":entry.folder,"file":entry.file});
            let (busy, notice, change, progress) = (busy.clone(), notice.clone(), change.clone(), progress.clone());
            let (file, name) = (entry.file.clone(), entry.name.clone());
            spawn_local(async move {
                if !crate::web::ask(&confirm).await {
                    return;
                }
                progress.set(None);
                busy.set(Some(file));
                notice.set(Some(ModelNotice::Working(remove, name)));
                match invoke::<Value>(command, args).await {
                    Ok(_) => {
                        notice.set(Some(ModelNotice::Complete(remove)));
                        change.emit(());
                    }
                    Err(error) => notice.set(Some(ModelNotice::Error(error))),
                }
                busy.set(None);
            });
        })
    };
    // The 📁 button: show an installed model in Explorer (only inside the Models folders).
    let reveal = |entry: &ModelEntry| {
        let root = props.root.clone();
        let path = if entry.file.contains(':') {
            entry.file.clone()
        } else {
            format!("{root}\\{}\\{}", entry.folder, entry.file)
        };
        let notice = notice.clone();
        Callback::from(move |_: MouseEvent| {
            let (path, notice) = (path.clone(), notice.clone());
            spawn_local(async move {
                if let Err(error) = invoke::<()>("reveal_model", json!({"path": path})).await {
                    notice.set(Some(ModelNotice::Error(error)));
                }
            });
        })
    };
    let refresh_bar: Callback<MouseEvent> = Callback::from(refresh.clone());
    let stop_download = {
        let stop = stop.clone();
        Callback::from(move |_: MouseEvent| {
            *stop.borrow_mut() = true;
            spawn_local(async move {
                let _ = invoke::<Value>("stop_model_download", json!({})).await;
            });
        })
    };
    // Fast install: the per-model download, one model after another, until done or stopped.
    let fast_install = |queue: Vec<ModelEntry>| {
        let root = props.root.clone();
        let (busy, progress, notice, fast, stop) =
            (busy.clone(), progress.clone(), notice.clone(), fast.clone(), stop.clone());
        let change = props.changed.clone();
        Callback::from(move |_: MouseEvent| {
            let listed = queue
                .iter()
                .map(|entry| {
                    format!("• {} · {} · {}", entry.name, gib(entry.expected_bytes.unwrap_or(0)), license_text(&entry.license, lang).0)
                })
                .collect::<Vec<_>>()
                .join("\n");
            let ask = format!(
                "{}\n{root}\n\n{listed}\n\n{}",
                lang.t("ดาวน์โหลดโมเดลเหล่านี้จาก Hugging Face ทีละตัวหรือไม่?", "Download these models from Hugging Face, one after another?"),
                lang.t("ดำเนินการเมื่อยอมรับเงื่อนไขของต้นทางแล้ว", "Continue after accepting the source terms."),
            );
            let mut steps: Vec<(String, Step)> = queue.iter().map(|entry| (entry.name.clone(), Step::Waiting)).collect();
            let (root, queue) = (root.clone(), queue.clone());
            let (busy, progress, fast, stop, change, notice) =
                (busy.clone(), progress.clone(), fast.clone(), stop.clone(), change.clone(), notice.clone());
            spawn_local(async move {
                if !crate::web::ask(&ask).await {
                    return;
                }
                *stop.borrow_mut() = false;
                fast.set(steps.clone());
                notice.set(None);
                for (index, entry) in queue.iter().enumerate() {
                    if *stop.borrow() {
                        for step in &mut steps[index..] {
                            step.1 = Step::Stopped;
                        }
                        break;
                    }
                    steps[index].1 = Step::Running;
                    fast.set(steps.clone());
                    progress.set(None);
                    busy.set(Some(entry.file.clone()));
                    let args = json!({"root":root,"folder":entry.folder,"file":entry.file});
                    steps[index].1 = match invoke::<Value>("download_model_file", args).await {
                        Ok(_) => Step::Done,
                        Err(_) if *stop.borrow() => Step::Stopped,
                        Err(error) => Step::Failed(error),
                    };
                    fast.set(steps.clone());
                }
                fast.set(steps);
                busy.set(None);
                progress.set(None);
                change.emit(());
            });
        })
    };
    // First start after the installer: set up the speech runtime if the installer could not, then
    // download the set chosen in the installer, one after another, with no question in between.
    {
        let ready = inventory
            .as_ref()
            .filter(|(root, _)| root == &props.root)
            .map(|(_, report)| report.clone());
        let started = use_mut_ref(|| false);
        let (busy, progress, fast, stop, notice) =
            (busy.clone(), progress.clone(), fast.clone(), stop.clone(), notice.clone());
        let (root, change, enabled) = (props.root.clone(), props.changed.clone(), props.checklist_only);
        use_effect_with(ready.is_some(), move |is_ready| {
            if enabled && *is_ready && !*started.borrow() && let Some(report) = ready {
                *started.borrow_mut() = true;
                spawn_local(async move {
                    let Ok(Some(choice)) = invoke::<Option<String>>("first_run", json!({"take": true})).await else {
                        return;
                    };
                    // "No models": the person has them elsewhere, so nothing is fetched into the default
                    // folder; the Drama-3 runtime comes once that folder is set, from the ticked list.
                    if choice == "none" {
                        notice.set(Some(ModelNotice::Info(lang.t(
                            "เลือก \"ไม่โหลดโมเดล\" ไว้: ตั้งโฟลเดอร์ Models ที่มีอยู่ใน ตั้งค่า → โมเดล ก่อน แล้วกลับมาที่นี่ ติ๊กเฉพาะที่ยังขาด (เช่น Drama-3 Thai runtime) แล้วกด ถัดไป",
                            "You chose \"No models\": set your existing Models folder in Settings → Models first, then come back, tick only what is missing (such as the Drama-3 Thai runtime) and press Next.",
                        ).into())));
                        return;
                    }
                    let mut queue: Vec<ModelEntry> = report
                        .entries
                        .iter()
                        .filter(|entry| entry.bytes.is_none() && downloadable(entry))
                        .filter(|entry| choice == "all" || entry.needed)
                        .cloned()
                        .collect();
                    queue.sort_by_key(|entry| (category_of(entry), entry.name.clone()));
                    let speech = invoke::<Value>("speech_runtime", json!({})).await.unwrap_or_default();
                    let need_speech = speech["ready"] == false && speech["can_install"] == true;
                    let mut steps: Vec<(String, Step)> = Vec::new();
                    if need_speech {
                        steps.push((lang.t("Python สำหรับเสียง (ติดตั้งครั้งแรก)", "Speech Python (first setup)").into(), Step::Waiting));
                    }
                    steps.extend(queue.iter().map(|entry| (entry.name.clone(), Step::Waiting)));
                    if steps.is_empty() {
                        return;
                    }
                    *stop.borrow_mut() = false;
                    fast.set(steps.clone());
                    notice.set(None);
                    let mut index = 0;
                    if need_speech {
                        steps[0].1 = Step::Running;
                        fast.set(steps.clone());
                        steps[0].1 = match invoke::<String>("setup_speech_runtime", json!({})).await {
                            Ok(_) => Step::Done,
                            Err(error) => Step::Failed(error),
                        };
                        fast.set(steps.clone());
                        index = 1;
                    }
                    for entry in &queue {
                        if *stop.borrow() {
                            for step in &mut steps[index..] {
                                step.1 = Step::Stopped;
                            }
                            break;
                        }
                        steps[index].1 = Step::Running;
                        fast.set(steps.clone());
                        progress.set(None);
                        busy.set(Some(entry.file.clone()));
                        let args = json!({"root":root,"folder":entry.folder,"file":entry.file});
                        steps[index].1 = match invoke::<Value>("download_model_file", args).await {
                            Ok(_) => Step::Done,
                            Err(_) if *stop.borrow() => Step::Stopped,
                            Err(error) => Step::Failed(error),
                        };
                        fast.set(steps.clone());
                        index += 1;
                    }
                    fast.set(steps);
                    busy.set(None);
                    progress.set(None);
                    change.emit(());
                });
            }
            || ()
        });
    }
    let report = inventory
        .as_ref()
        .filter(|(root, _)| root == &props.root)
        .map(|(_, report)| report);
    let can_manage = props.root == props.saved_root && busy.is_none() && !*scanning;
    let tidy = |report: &ModelInventory| {
        let root = props.root.clone();
        let names: Vec<String> = report
            .unsorted
            .iter()
            .filter_map(|item| item.split(" → ").next().map(str::to_owned))
            .collect();
        let listed = report.unsorted.join("\n");
        let (notice, change) = (notice.clone(), props.changed.clone());
        Callback::from(move |_| {
            let ask = format!(
                "{}\n\n{listed}\n\n{}",
                lang.t("ย้ายรายการเหล่านี้เข้าโฟลเดอร์ตามประเภทหรือไม่?", "Move these items into their kind folders?"),
                lang.t(
                    "ถ้าโปรแกรมอื่นใช้โฟลเดอร์เหล่านี้อยู่ โปรแกรมนั้นจะหาไม่เจอหลังย้าย",
                    "Another program that uses these folders will not find them after the move."
                )
            );
            let (root, names, notice, change) = (root.clone(), names.clone(), notice.clone(), change.clone());
            spawn_local(async move {
                if !crate::web::ask(&ask).await {
                    return;
                }
                match invoke::<Vec<String>>("models_tidy", json!({"root":root,"names":names})).await {
                    Ok(_) => change.emit(()),
                    Err(error) => notice.set(Some(ModelNotice::Error(error))),
                }
            });
        })
    };
    let mut grouped = BTreeMap::<&str, Vec<&ModelEntry>>::new();
    let term = query.trim().to_lowercase();
    if let Some(report) = report {
        for entry in &report.entries {
            if [
                entry.name.as_str(),
                entry.file.as_str(),
                entry.group.as_str(),
                group_name(&entry.group, lang),
            ]
            .iter()
            .any(|value| value.to_lowercase().contains(&term))
            {
                grouped.entry(&entry.group).or_default().push(entry);
            }
        }
    }
    html! {
        <section class="panel model-library">
            if !props.checklist_only {
            <div class="workspace-heading">
                <div><h3>{lang.t("คลังโมเดล", "Model library")}</h3>
                    <p class="muted">{report.map_or_else(||lang.t("จัดการโมเดลสำหรับสร้างภาพ วิดีโอ และเสียง", "Manage models for images, video, and speech.").into(), |report|
                        format!("{} {} · {} {}", lang.t("ติดตั้งแล้ว", "Installed"), report.entries.iter().filter(|entry|entry.bytes.is_some()).count(),
                            lang.t("พื้นที่ว่าง", "Free space"), report.free_bytes.map(gib).unwrap_or_else(||"—".into())))}</p>
                </div>
                <div class="toolbar">
                    <button type="button" disabled={props.root.is_empty() || *scanning || busy.is_some()} onclick={refresh}>{lang.t("สแกนใหม่", "Rescan")}</button>
                    if !props.checklist_only {
                    <button type="button" aria-expanded={open.to_string()} onclick={let open=open.clone(); move |_|open.set(!*open)}>
                        {if *open {lang.t("พับรายการ", "Hide models")} else {lang.t("ดูโมเดล", "Show models")}}
                    </button>
                    }
                </div>
            </div>
            }
            if *open {
                if props.root.is_empty() {
                    <p class="queue-callout">{lang.t("เลือกและบันทึกโฟลเดอร์โมเดลในหน้าตั้งค่าก่อน", "Choose and save a models folder in Settings.")}</p>
                }
                if props.root != props.saved_root {
                    <p class="queue-callout">{lang.t("บันทึกโฟลเดอร์ที่เลือกก่อนดาวน์โหลดหรือนำไฟล์ออก", "Save this folder before downloading or removing files.")}</p>
                }
                if *scanning {
                    <p role="status" class="muted">{lang.t("กำลังตรวจไฟล์ในโฟลเดอร์โมเดล…", "Scanning files in the models folder…")}</p>
                }
                if !scan_error.is_empty() {
                    <p role="alert" class="error-text">{lang.t("ตรวจโฟลเดอร์โมเดลไม่ได้", "Could not scan the models folder.")}</p>
                    <details><summary>{lang.t("รายละเอียด", "Details")}</summary><pre>{&*scan_error}</pre></details>
                }
                if let Some(report) = report {
                    <p class="muted path-text" title={report.root.clone()}>{&report.root}</p>
                    {fast_bar(report, lang, can_manage, busy.is_some() && fast.iter().any(|(_, step)| *step == Step::Running),
                        &fast, &fast_install, &stop_download, &picked, &category, &|entry: &ModelEntry| model_action(entry, true), &explained,
                        &|entry: &ModelEntry| reveal(entry), &refresh_bar, report.free_bytes)}
                    if !props.checklist_only {
                    <p class="muted">{"LLM · Diffusion · ASR · TTS · Audio · Other"}</p>
                    if !report.unsorted.is_empty() {
                        <div class="notice">
                            <p>{lang.t("มีของที่ไม่ได้อยู่ในโฟลเดอร์ตามประเภท จัดเข้าที่ได้ดังนี้:", "Some items are not in a kind folder. They would move like this:")}</p>
                            <ul class="muted">{for report.unsorted.iter().map(|item| html!{<li>{item}</li>})}</ul>
                            <button type="button" disabled={!can_manage} onclick={tidy(report)}>
                                {lang.t("จัดเข้าโฟลเดอร์ตามประเภท", "Sort into kind folders")}
                            </button>
                        </div>
                    }
                    <input type="search" aria-label={lang.t("ค้นหาในคลังโมเดล", "Find models")} placeholder={lang.t("ค้นหาชื่อโมเดลหรือกลุ่ม…", "Search by model name or category…")}
                        value={(*query).clone()} oninput={let query=query.clone(); move |e:InputEvent|query.set(e.target_unchecked_into::<HtmlInputElement>().value())}/>
                    if grouped.is_empty() {<p class="queue-empty">{lang.t("ไม่พบโมเดลตามคำค้น", "No models match your search.")}</p>}
                    <div class="model-groups">
                    {for grouped.into_iter().map(|(group,entries)|html!{
                         <details key={group.to_owned()} open={!term.is_empty()} class="model-group">
                            <summary>{format!("{} · {} {}/{}", group_name(group, lang), lang.t("ติดตั้ง", "Installed"), entries.iter().filter(|e|e.bytes.is_some()).count(),entries.len())}</summary>
                            {for entries.into_iter().map(|entry| {
                                let (license, usage) = license_text(&entry.license, lang);
                                html!{
                                <div class="model-item" key={entry.file.clone()}>
                                    <div class="model-label">
                                        <strong>{&entry.name}</strong>
                                        <small title={entry.file.clone()}>{&entry.file}</small>
                                         if let Some(note)=&entry.detail {<small>{model_note(note, lang)}</small>}
                                         <details class="field-help">
                                             <summary>{format!("{} · {license}", lang.t("ไลเซนส์", "License"))}</summary>
                                             <p>{usage}</p>
                                             if let Some(url)=&entry.license.url {
                                                 <a href={url.clone()} target="_blank" rel="noopener noreferrer">{lang.t("อ่านเงื่อนไขต้นฉบับ ↗", "Read source terms ↗")}</a>
                                             }
                                         </details>
                                    </div>
                                    <span class="queue-badge queue-neutral">{match (entry.bytes,entry.expected_bytes) {
                                        (Some(size),Some(expected)) if size!=expected => format!("{} · {}",lang.t("ขนาดต่างจากต้นฉบับ", "Unexpected size"),gib(size)),
                                        (Some(size),_)=>format!("{} · {}",lang.t("ติดตั้งแล้ว", "Installed"),gib(size)),
                                        (_,Some(size))=>format!("{} · {}",lang.t("ยังไม่มี", "Missing"),gib(size)),
                                        _=>lang.t("ยังไม่มี", "Missing").into(),
                                    }}</span>
                                     if entry.bundled {
                                         <span class="queue-badge queue-neutral" title={lang.t("ติดตั้งมากับโปรแกรม ถอนพร้อมโปรแกรม", "Installed with the program; removed with it")}>{lang.t("มากับโปรแกรม", "Comes with the program")}</span>
                                     } else if entry.bytes.is_some() {
                                         <span class="model-actions">
                                             <button type="button" class="small danger-text" disabled={!can_manage} onclick={model_action(entry,true)}
                                                 title={lang.t("ย้ายไปถังรีไซเคิลของ Windows (กู้คืนได้)", "Move to the Windows Recycle Bin (can be restored)")}>{lang.t("ถอนการติดตั้ง", "Uninstall")}</button>
                                             if let Some(source)=&entry.source {
                                                 <a href={source.clone()} target="_blank" rel="noopener noreferrer" title={lang.t("ดูต้นทาง", "View source")}>{"↗"}</a>
                                             }
                                         </span>
                                     } else if !entry.manual_install && !entry.consent && entry.source.is_some() {
                                         <button type="button" class="small" disabled={!can_manage} onclick={model_action(entry,false)}>{lang.t("ดาวน์โหลด", "Download")}</button>
                                     } else if let Some(source)=&entry.source {
                                         <a href={source.clone()} target="_blank" rel="noopener noreferrer">{lang.t("ติดตั้งเอง ↗", "Install manually ↗")}</a>
                                     }
                                </div>
                            }})}
                        </details>
                    })}
                    </div>
                    <details class="sub-panel"><summary>{lang.t("บันทึกการสแกน", "Scan log")}</summary>
                        <pre class="live-log">{report.log.join("\n")}</pre>
                    </details>
                    }
                }
            }
            if let Some((received,total))=*progress {
                if busy.is_some() {
                    <div class="model-download">
                        <progress max={total.max(1).to_string()} value={received.to_string()} aria-label={lang.t("ดาวน์โหลดโมเดล", "Model download progress")}/>
                        <small>{format!("{} / {}",gib(received),gib(total))}</small>
                        <button type="button" class="small" onclick={stop_download.clone()}>{lang.t("หยุด", "Stop")}</button>
                    </div>
                }
            }
            if let Some(notice) = notice.as_ref() { {notice.view(lang)} }
        </section>
    }
}

#[derive(Clone, PartialEq)]
enum Step {
    Waiting,
    Running,
    Done,
    Failed(String),
    Stopped,
}

impl Step {
    fn label(&self, lang: Lang) -> &str {
        match self {
            Self::Waiting => lang.t("รอคิว", "Waiting"),
            Self::Running => lang.t("กำลังโหลด", "Downloading"),
            Self::Done => lang.t("เสร็จ", "Done"),
            Self::Failed(_) => lang.t("ไม่สำเร็จ", "Failed"),
            Self::Stopped => lang.t("หยุดแล้ว", "Stopped"),
        }
    }
}

/// The key of a checklist item.
fn pick_key(entry: &ModelEntry) -> String {
    format!("{}|{}", entry.folder, entry.file)
}

/// The app can download it itself: a pinned source, no manual step, no terms to accept first.
fn downloadable(entry: &ModelEntry) -> bool {
    !entry.manual_install && !entry.consent && entry.source.is_some()
}

/// The ticks: what the person chose, else every default model that is missing and downloadable.
fn ticked(report: &ModelInventory, picked: Option<&std::collections::BTreeSet<String>>) -> std::collections::BTreeSet<String> {
    picked.cloned().unwrap_or_else(|| {
        report
            .entries
            .iter()
            .filter(|entry| entry.needed && entry.bytes.is_none() && downloadable(entry))
            .map(pick_key)
            .collect()
    })
}

/// The checklist's categories, in install order, and which library groups each one holds.
const CATEGORIES: [(&str, &str, &[&str]); 8] = [
    ("วิดีโอ / ภาพหลัก", "Video / image", &["H3 · FL2VA", "H3 · Ref2VA", "H3 · ภาพนิ่ง", "H3 · Hybrid", "Video / Image Model"]),
    ("ตัวอ่านพรอมต์", "Text encoder", &["Text Encoder"]),
    ("VAE", "VAE", &["VAE"]),
    ("เร่งความเร็ว", "Speed", &["Adapters · DWD"]),
    ("LoRA", "LoRA", &["LoRA"]),
    ("เฉพาะทาง", "Special", &["Upscale", "Viggle Remake", "Other · ตัวช่วย", "RefMod"]),
    ("เสียง", "Sound", &["ASR · ถอดเสียง", "TTS · สร้างและโคลนเสียง", "Audio · แยกเสียงพูด เพลง SFX"]),
    ("สมอง AI", "AI brain", &["LLM · สมอง AI"]),
];

fn category_of(entry: &ModelEntry) -> usize {
    CATEGORIES.iter().position(|(_, _, groups)| groups.contains(&entry.group.as_str())).unwrap_or(5)
}

/// An item of the install list: one the app knows a source or a default for (local extras stay
/// in the library below).
fn listed(entry: &ModelEntry) -> bool {
    entry.needed || entry.expected_bytes.is_some()
}

/// "Defaults 19/20 · ticked 1 · 9.0 MiB"
fn fast_summary(report: &ModelInventory, ticks: &std::collections::BTreeSet<String>, lang: Lang) -> String {
    let defaults: Vec<&ModelEntry> = report.entries.iter().filter(|entry| entry.needed).collect();
    let installed = defaults.iter().filter(|entry| entry.bytes.is_some()).count();
    let chosen: Vec<&ModelEntry> = report.entries.iter().filter(|entry| entry.bytes.is_none() && ticks.contains(&pick_key(entry))).collect();
    let bytes: u64 = chosen.iter().filter_map(|entry| entry.expected_bytes).sum();
    format!(
        "{} {installed}/{} · {} {} · {}",
        lang.t("ค่าเริ่มต้นติดตั้งแล้ว", "Defaults installed"),
        defaults.len(),
        lang.t("เลือกไว้", "ticked"),
        chosen.len(),
        gib(bytes)
    )
}

#[allow(clippy::too_many_arguments)]
fn fast_bar(
    report: &ModelInventory,
    lang: Lang,
    can_manage: bool,
    running: bool,
    steps: &[(String, Step)],
    start: &dyn Fn(Vec<ModelEntry>) -> Callback<MouseEvent>,
    stop: &Callback<MouseEvent>,
    picked: &UseStateHandle<Option<std::collections::BTreeSet<String>>>,
    category: &UseStateHandle<usize>,
    remove: &dyn Fn(&ModelEntry) -> Callback<MouseEvent>,
    explained: &UseStateHandle<Option<String>>,
    reveal: &dyn Fn(&ModelEntry) -> Callback<MouseEvent>,
    rescan: &Callback<MouseEvent>,
    free: Option<u64>,
) -> Html {
    let ticks = ticked(report, picked.as_ref());
    let mut items: Vec<&ModelEntry> = report.entries.iter().filter(|entry| listed(entry)).collect();
    items.sort_by_key(|entry| (category_of(entry), !entry.needed, entry.name.clone()));
    let queue: Vec<ModelEntry> = items
        .iter()
        .filter(|entry| entry.bytes.is_none() && downloadable(entry) && ticks.contains(&pick_key(entry)))
        .map(|entry| (*entry).clone())
        .collect();
    let toggle = |key: String| {
        let picked = picked.clone();
        let ticks = ticks.clone();
        Callback::from(move |_: Event| {
            let mut next = ticks.clone();
            if !next.remove(&key) {
                next.insert(key.clone());
            }
            picked.set(Some(next));
        })
    };
    // 0 = everything; 1.. = one category.
    let shown = **category;
    let chip = |index: usize, label: String| {
        let category = category.clone();
        html! {
            <button type="button" class={classes!("chip", (shown == index).then_some("is-on"))} onclick={move |_| category.set(index)}>{label}</button>
        }
    };
    let count = |members: &[&&ModelEntry]| {
        let done = members.iter().filter(|entry| entry.bytes.is_some()).count();
        let ticked = members.iter().filter(|entry| entry.bytes.is_none() && ticks.contains(&pick_key(entry))).count();
        format!("{done}/{}{}", members.len(), if ticked > 0 { format!(" +{ticked}") } else { String::new() })
    };
    let row = |entry: &ModelEntry| {
        let key = pick_key(entry);
        let have = entry.bytes.is_some();
        let can = downloadable(entry);
        let badge = if have {
            lang.t("มีแล้ว", "Installed")
        } else if !can {
            lang.t("ติดตั้งเอง", "By hand")
        } else if entry.needed {
            lang.t("ค่าเริ่มต้น", "Default")
        } else {
            lang.t("เลือกเอง", "Optional")
        };
        let open = explained.as_deref() == Some(key.as_str());
        let explain = {
            let (explained, key) = (explained.clone(), key.clone());
            Callback::from(move |_: MouseEvent| explained.set((!open).then(|| key.clone())))
        };
        let (license, usage) = license_text(&entry.license, lang);
        html! {
            <li key={key.clone()} class={classes!(have.then_some("is-have"), (!entry.needed).then_some("is-optional"), open.then_some("is-open"))}>
                <input type="checkbox" disabled={have || !can_manage || !can || running} checked={have || (can && ticks.contains(&key))} onchange={toggle(key.clone())}/>
                <button type="button" class="item-name" aria-expanded={open.to_string()} onclick={explain}
                    title={lang.t("กดเพื่อดูว่าโมเดลนี้คืออะไร", "Click to see what this model is")}>{&entry.name}</button>
                <span class="item-size">{entry.expected_bytes.or(entry.bytes).map(gib).unwrap_or_default()}</span>
                if have {
                    <button type="button" class="item-open" onclick={reveal(entry)}
                        title={lang.t("เปิดโฟลเดอร์ของโมเดลนี้", "Show this model's folder")}>{"📁"}</button>
                    if entry.bundled {
                    <span class="item-badge" title={lang.t("ติดตั้งมากับโปรแกรม ถอนพร้อมโปรแกรม", "Installed with the program; removed with it")}>{lang.t("มากับโปรแกรม", "Built in")}</span>
                    } else {
                    <button type="button" class="item-remove" disabled={!can_manage || running} onclick={remove(entry)}
                        title={lang.t("ย้ายไปถังรีไซเคิลของ Windows (กู้คืนได้)", "Move to the Windows Recycle Bin (can be restored)")}>
                        {lang.t("ลบ", "Remove")}</button>
                    }
                } else {
                    <span class="item-badge">{badge}</span>
                }
                if open {
                    <div class="item-guide">
                        <p>{super::model_guide::what(entry, lang)}</p>
                        if let Some(build) = super::model_guide::build(entry, lang) {
                            <p>{build}</p>
                        }
                        if let Some(detail) = &entry.detail {
                            <p class="muted">{detail}</p>
                        }
                        <p class="muted">{format!("{} · {}", entry.file.rsplit(['\\', '/']).next().unwrap_or(&entry.file), entry.expected_bytes.or(entry.bytes).map(gib).unwrap_or_default())}</p>
                        <p class="muted">{format!("{license} · {usage}")}</p>
                        if let Some(source) = &entry.source {
                            <a href={source.clone()} target="_blank" rel="noopener noreferrer">{lang.t("หน้าต้นทาง ↗", "Source page ↗")}</a>
                        }
                    </div>
                }
            </li>
        }
    };
    html! {
        <div class="fast-install install-checklist">
            <div class="install-head">
                <button type="button" class="primary small" disabled={!can_manage || queue.is_empty() || running} onclick={start(queue)}>
                    {lang.t("ถัดไป · ติดตั้งที่เลือก", "Next · install ticked")}
                </button>
                <small class="muted">{fast_summary(report, &ticks, lang)}</small>
                <small class="muted">{format!("{} {}", lang.t("ว่าง", "Free"), free.map(gib).unwrap_or_else(|| "—".into()))}</small>
                <button type="button" class="small install-rescan" onclick={rescan.clone()} disabled={running}
                    title={lang.t("ตรวจโฟลเดอร์โมเดลใหม่", "Scan the models folder again")}>{lang.t("⟳ สแกนใหม่", "⟳ Rescan")}</button>
                if running {
                    <button type="button" class="small" onclick={stop.clone()}>{lang.t("หยุด", "Stop")}</button>
                }
            </div>
            <div class="install-chips">
                {chip(0, format!("{} {}", lang.t("ทั้งหมด", "All"), count(&items.iter().collect::<Vec<_>>())))}
                {for CATEGORIES.iter().enumerate().map(|(index, (th, en, _))| {
                    let members: Vec<&&ModelEntry> = items.iter().filter(|entry| category_of(entry) == index).collect();
                    chip(index + 1, format!("{} {}", lang.t(th, en), count(&members)))
                })}
            </div>
            <div class="install-columns">
                {for CATEGORIES.iter().enumerate().filter(|(index, _)| shown == 0 || shown == index + 1).map(|(index, (th, en, _))| {
                    let members: Vec<&&ModelEntry> = items.iter().filter(|entry| category_of(entry) == index).collect();
                    if members.is_empty() { return Html::default(); }
                    html! {
                        <section class="install-group">
                            <h4>{lang.t(th, en)}</h4>
                            <ul>{for members.into_iter().map(|entry| row(entry))}</ul>
                        </section>
                    }
                })}
            </div>
            <p class="install-hint muted">{lang.t(
                "กดที่ชื่อเพื่อดูว่าโมเดลคืออะไร",
                "Click a name to see what the model is"
            )}</p>
            if !steps.is_empty() {
                <ul class="fast-queue">
                    {for steps.iter().map(|(name, step)| html!{
                        <li>
                            <span>{name}</span>
                            <span class="queue-badge queue-neutral" title={if let Step::Failed(error) = step {error.clone()} else {String::new()}}>
                                {step.label(lang)}
                            </span>
                        </li>
                    })}
                </ul>
            }
        </div>
    }
}

enum ModelNotice {
    Info(String),
    Working(bool, String),
    Complete(bool),
    Error(String),
}

impl ModelNotice {
    fn view(&self, lang: Lang) -> Html {
        let message = match self {
            Self::Info(text) => text.clone(),
            Self::Working(true, name) => format!("{} {name}…", lang.t("กำลังนำไฟล์ออก", "Removing")),
            Self::Working(false, name) => {
                format!("{} {name}…", lang.t("กำลังดาวน์โหลด", "Downloading"))
            }
            Self::Complete(true) => lang
                .t("ย้ายไฟล์ไปถังรีไซเคิลแล้ว", "File moved to the Recycle Bin.")
                .into(),
            Self::Complete(false) => lang
                .t(
                    "ดาวน์โหลดและตรวจสอบไฟล์แล้ว",
                    "Download complete and verified.",
                )
                .into(),
            Self::Error(error) => {
                return html! {
                    <div>
                        <p role="alert" class="error-text">{lang.t("จัดการไฟล์โมเดลไม่สำเร็จ", "The model operation failed.")}</p>
                        <details><summary>{lang.t("รายละเอียด", "Details")}</summary><pre>{error}</pre></details>
                    </div>
                };
            }
        };
        html! {<p role="status">{message}</p>}
    }
}

fn group_name(group: &str, lang: Lang) -> &str {
    match group {
        "เสียง · ถอดเสียง" => lang.t(group, "Speech · Transcription"),
        "เสียง · สร้างและโคลน" => {
            lang.t(group, "Speech · Voice generation")
        }
        "H3 · ภาพนิ่ง" => lang.t(group, "H3 · Image"),
        "Text Encoder" => lang.t("ตัวเข้ารหัสข้อความ", group),
        "Upscale" => lang.t("เพิ่มความละเอียด", group),
        "Video / Image Model" => lang.t("โมเดลภาพและวิดีโอ", group),
        _ => group,
    }
}

fn model_note(note: &str, lang: Lang) -> &str {
    match note {
        "CPU INT8 · ไทยและหลายภาษา" => {
            lang.t(note, "CPU INT8 · Thai and other languages")
        }
        "CPU หรือ NVIDIA GPU · ไทยและหลายภาษา · Voice Master" => {
            lang.t(
                note,
                "CPU or NVIDIA GPU · Thai and other languages · Voice Master",
            )
        }
        "โมเดลชุมชน · มี Pika Flex ในตัว" => {
            lang.t(note, "Community model · Pika Flex included")
        }
        "โมเดลชุมชน · FL2VA / Ref2VA" => {
            lang.t(note, "Community model · FL2VA / Ref2VA")
        }
        _ => note,
    }
}

fn license_text(license: &ModelLicense, lang: Lang) -> (&str, &str) {
    let name = license.name.as_str();
    let usage = license.usage.as_str();
    if lang == Lang::Th {
        return (name, usage);
    }
    match name {
        "MiniMax H3 Image Community License" => (
            name,
            "Model and output use is subject to allowed territories (excluding the EU, UK, South Korea, and the US) and the acceptable use policy. Prior permission applies when the user and affiliates exceed USD 1 million in annual revenue or offer hosting to others.",
        ),
        "MiniMax H3 Community License" => (
            name,
            "Model and output use is subject to allowed territories (excluding the EU, UK, South Korea, and the US) and the acceptable use policy. Prior permission applies to commercial products or services exceeding USD 20 million in annual revenue.",
        ),
        "Apache-2.0 · Qwen3-VL" => (
            name,
            "Commercial use, modification, and redistribution require preserving license notices. Use with H3 is also subject to the H3 terms.",
        ),
        "Apache-2.0" if usage.contains("VoxCPM2") || usage.contains("แอบอ้าง") => (
            name,
            "Commercial use, modification, and redistribution require preserving Apache-2.0 notices. The model terms prohibit impersonation, misleading output, and fraud.",
        ),
        "Apache-2.0" => (
            name,
            "Commercial use, modification, and redistribution require preserving notices and following the license terms.",
        ),
        "MIT" => (
            name,
            "Commercial use, modification, and redistribution require preserving the MIT copyright and permission notices.",
        ),
        "OpenThai Community License 1.1" => (
            name,
            "Free for research, personal use and evaluation, and for commercial use while your whole group earns no more than USD 10 million a year (keep revenue records). Larger organisations need an Enterprise License from iApp Technology first.",
        ),
        "Community merge · สิทธิ์ส่วนประกอบต้องตรวจสอบ" | "Pika Flex · ตรวจเงื่อนไข LoRA และ H3" =>
        {
            let display_name = if name.starts_with("Pika") {
                "Pika Flex"
            } else {
                "Community merge"
            };
            (
                display_name,
                "H3 weights have additional territory and acceptable use terms. Check each add-on and upstream weight before commercial use or distribution.",
            )
        }
        _ if license.url.is_none() => (
            "Source terms",
            "Check the upstream license for this local file before commercial use, modification, or redistribution.",
        ),
        _ => (name, usage),
    }
}

fn gib(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GiB", bytes as f64 / 1_073_741_824.0)
    } else {
        format!("{:.1} MiB", bytes as f64 / 1_048_576.0)
    }
}
