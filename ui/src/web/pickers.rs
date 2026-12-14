// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

mod project_assets;
pub use project_assets::{
    AssetKind, AssetLoad, ProjectAssetPicker, asset_is_image, use_project_assets,
};

pub async fn pick(
    kind: &str,
    initial: Option<&str>,
    multiple: bool,
) -> Result<Vec<String>, String> {
    pick_for(kind, initial, multiple, None).await
}

/// Like `pick`, opening in the project's own input folder when nothing else is given.
pub async fn pick_for(
    kind: &str,
    initial: Option<&str>,
    multiple: bool,
    series: Option<Id>,
) -> Result<Vec<String>, String> {
    invoke(
        "pick_paths",
        json!({"kind":kind,"initial":initial,"multiple":multiple,"lang":Lang::load().code(),"series":series}),
    )
    .await
}

pub async fn import_media(
    episode: Option<Id>,
    series: Option<Id>,
    files: Vec<String>,
) -> Result<Vec<Asset>, String> {
    invoke(
        "import_picked_media",
        json!({"episode":episode,"series":series,"files":files}),
    )
    .await
}

#[derive(Clone, PartialEq, Properties)]
pub struct PathProps {
    #[prop_or_default]
    pub lang: Lang,
    pub label: AttrValue,
    pub name: AttrValue,
    pub kind: &'static str,
    #[prop_or_default]
    pub initial: String,
    #[prop_or_default]
    pub series: Option<Id>,
    #[prop_or_default]
    pub changed: Callback<String>,
    #[prop_or_default]
    pub disabled: bool,
}

#[function_component(PathField)]
pub fn path_field(props: &PathProps) -> Html {
    let value = use_state(|| props.initial.clone());
    let problem = use_state(String::new);
    let busy = use_state(|| false);
    {
        let value = value.clone();
        use_effect_with(props.initial.clone(), move |initial| {
            value.set(initial.clone())
        });
    }
    let choose = {
        let value = value.clone();
        let problem = problem.clone();
        let busy = busy.clone();
        let props = props.clone();
        Callback::from(move |_| {
            let (value, problem, busy, props) =
                (value.clone(), problem.clone(), busy.clone(), props.clone());
            busy.set(true);
            problem.set(String::new());
            spawn_local(async move {
                let result = async {
                    let Some(path) = pick(props.kind, Some(&value), false)
                        .await?
                        .into_iter()
                        .next()
                    else {
                        return Ok(None);
                    };
                    if let Some(series) = props.series {
                        let records = import_media(None, Some(series), vec![path]).await?;
                        Ok(records.into_iter().next().map(|record| record.path))
                    } else {
                        Ok(Some(path))
                    }
                }
                .await;
                match result {
                    Ok(Some(path)) => {
                        value.set(path.clone());
                        props.changed.emit(path);
                    }
                    Ok(None) => {}
                    Err(error) => problem.set(error),
                }
                busy.set(false);
            });
        })
    };
    let clear = {
        let value = value.clone();
        let changed = props.changed.clone();
        Callback::from(move |_| {
            value.set(String::new());
            changed.emit(String::new());
        })
    };
    let choose_label = if props.kind == "folder" {
        props.lang.t("เลือกโฟลเดอร์…", "Choose folder…")
    } else {
        props.lang.t("เลือกไฟล์…", "Choose file…")
    };
    html! {
        <div class="path-field">
            <label>
                <span>{&props.label}</span>
                <input name={props.name.clone()} readonly=true title={(*value).clone()}
                    value={(*value).clone()} placeholder={props.lang.t("ยังไม่ได้เลือก", "Nothing selected")}/>
            </label>
            <button type="button" disabled={*busy || props.disabled} onclick={choose} aria-label={format!("{choose_label} {}", props.label)}>
                {if *busy { props.lang.t("รอเลือก…", "Waiting…") } else { choose_label }}
            </button>
            <button type="button" class="icon-button" disabled={*busy || props.disabled || value.is_empty()} onclick={clear}
                title={props.lang.t("ล้างที่เลือก", "Clear selection")}
                aria-label={format!("{} {}",props.lang.t("ล้าง", "Clear"), props.label)}>{"×"}</button>
            {if problem.is_empty() {Html::default()} else {html!{<small class="error-text">{&*problem}</small>}}}
        </div>
    }
}

#[hook]
pub fn use_models(
    root: String,
    scan: u64,
) -> (UseStateHandle<ModelChoices>, UseStateHandle<String>) {
    let choices = use_state(ModelChoices::default);
    let error = use_state(String::new);
    {
        let choices = choices.clone();
        let error = error.clone();
        use_effect_with((root, scan), move |(root, _)| {
            let active = Rc::new(Cell::new(true));
            choices.set(ModelChoices::default());
            error.set(String::new());
            if !root.is_empty() {
                let root = root.clone();
                let current = active.clone();
                spawn_local(async move {
                    let result = invoke("list_models", json!({"root":root})).await;
                    if current.get() {
                        match result {
                            Ok(list) => choices.set(list),
                            Err(problem) => error.set(problem),
                        }
                    }
                });
            }
            move || active.set(false)
        });
    }
    (choices, error)
}

pub fn file_options(files: &[String], current: &str, empty: &str, lang: Lang) -> Html {
    html! {
        <>
            <option value="" selected={current.is_empty()}>{empty}</option>
            {if !current.is_empty() && !files.iter().any(|file| file == current) {
                html!{<option selected=true value={current.to_owned()}>{format!("{current} · {}",lang.t("ไม่พบในรายการ","Missing from list"))}</option>}
            } else {Html::default()}}
            {for files.iter().map(|file|html!{
                <option key={file.clone()} value={file.clone()} selected={file == current} title={file.clone()}>{file}</option>
            })}
        </>
    }
}

pub fn leaf(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[derive(Properties, PartialEq)]
pub struct ReferencesProps {
    #[prop_or_default]
    pub lang: Lang,
    pub series: Id,
    pub initial: Vec<String>,
}

#[function_component(ReferencesField)]
pub fn references_field(props: &ReferencesProps) -> Html {
    let lang = props.lang;
    let files = use_state(|| props.initial.clone());
    let status = use_state(String::new);
    let busy = use_state(|| false);
    {
        let files = files.clone();
        use_effect_with(props.initial.clone(), move |initial| {
            files.set(initial.clone())
        });
    }
    let browse = {
        let (files, status, busy, series) =
            (files.clone(), status.clone(), busy.clone(), props.series);
        move |_| {
            let (files, status, busy) = (files.clone(), status.clone(), busy.clone());
            busy.set(true);
            spawn_local(async move {
                let result = async {
                    let selected = pick_for("media", None, true, Some(series)).await?;
                    if selected.is_empty() {
                        return Ok(None);
                    }
                    if selected.len() + files.len() > 16 {
                        return Err(lang.t("เพิ่มได้ไม่เกิน 16 ไฟล์", "Choose up to 16 files").into());
                    }
                    import_media(None, Some(series), selected).await.map(Some)
                }
                .await;
                match result {
                    Ok(Some(assets)) => {
                        let mut next = (*files).clone();
                        next.extend(assets.into_iter().map(|asset| asset.path));
                        files.set(next);
                        status.set(String::new());
                    }
                    Ok(None) => {}
                    Err(error) => status.set(error),
                }
                busy.set(false);
            });
        }
    };
    let use_saved = {
        let files = files.clone();
        let status = status.clone();
        Callback::from(move |path: String| {
            let mut next = (*files).clone();
            if next.len() < 16 && !next.contains(&path) {
                next.push(path);
                files.set(next);
                status.set(String::new());
            }
        })
    };
    html! {
        <div class="fields">
            <input type="hidden" name="references" value={files.join("\n")}/>
            <div class="toolbar">
                <button type="button" disabled={*busy || files.len()>=16} onclick={browse}>
                    {lang.t("เพิ่มเรฟจากไฟล์…", "Add reference files…")}
                </button>
            </div>
            <ProjectAssetPicker series={props.series} {lang} attached={(*files).clone()}
                onpick={use_saved} disabled={*busy || files.len()>=16}/>
            {for files.iter().enumerate().map(|(index,file)|{
                let files=files.clone();
                html!{<div class="file-row"><span title={file.clone()}>{leaf(file)}</span>
                    <button type="button" disabled={*busy} aria-label={lang.t("นำเรฟออก", "Remove reference")} onclick={move |_|{
                        let mut next=(*files).clone();
                        next.remove(index);
                        files.set(next);
                    }}>{"×"}</button></div>}
            })}
            if !status.is_empty(){<small class="error-text">{&*status}</small>}
        </div>
    }
}

thread_local! {
    /// The main models found under the model root in Settings, fetched once per run of the app.
    static MAIN_MODELS: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// The main (diffusion) models the app offers by name: Tela's standard H3 files and DMAD-PDMD.
#[hook]
pub fn use_main_models() -> UseStateHandle<Vec<String>> {
    let files = use_state(|| MAIN_MODELS.with(|known| known.borrow().clone()).unwrap_or_default());
    {
        let files = files.clone();
        use_effect_with((), move |_| {
            if MAIN_MODELS.with(|known| known.borrow().is_none()) {
                spawn_local(async move {
                    if let Ok(list) = invoke::<ModelChoices>("list_models", json!({"root": ""})).await {
                        let main = main_models(&list.models);
                        MAIN_MODELS.with(|known| *known.borrow_mut() = Some(main.clone()));
                        files.set(main);
                    }
                });
            }
        });
    }
    files
}

pub fn main_models(files: &[String]) -> Vec<String> {
    files.iter().filter(|file| ingod_contracts::offered_main_model(file)).cloned().collect()
}

/// The options of a main-model choice for `mode`: Auto first, then the files of its family.
pub fn main_model_options(files: &[String], mode: Mode, current: &str, lang: Lang) -> Html {
    let family = ingod_contracts::ModelFamily::for_mode(mode);
    let fits = |file: &&String| family.is_some_and(|family| family.matches_file(file));
    html! {
        <>
            <option value="" selected={current.is_empty()}>{lang.t("อัตโนมัติ · 10ErosMax Turbo (ถ้าติดตั้ง)", "Auto · 10ErosMax Turbo (when installed)")}</option>
            if !current.is_empty() && !files.iter().filter(fits).any(|file| file == current) {
                <option selected=true value={current.to_owned()} title={current.to_owned()}>{format!("{} · {}", ingod_contracts::main_model_label(current), lang.t("ไม่เข้ากับโหมดนี้", "not for this mode"))}</option>
            }
            {for files.iter().filter(fits).map(|file| html! {
                <option key={file.clone()} value={file.clone()} selected={file == current} title={leaf(file).to_owned()}>{ingod_contracts::main_model_label(file)}</option>
            })}
        </>
    }
}
