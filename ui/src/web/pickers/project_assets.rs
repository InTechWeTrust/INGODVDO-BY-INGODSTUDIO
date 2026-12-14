// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Character,
    Location,
    Prop,
    Keyframe,
    Media,
}

impl AssetKind {
    pub const ALL: [Self; 5] = [
        Self::Character,
        Self::Location,
        Self::Prop,
        Self::Keyframe,
        Self::Media,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Location => "location",
            Self::Prop => "prop",
            Self::Keyframe => "keyframe",
            Self::Media => "media",
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Character => lang.t("ตัวละคร", "Characters"),
            Self::Location => lang.t("ฉาก", "Locations"),
            Self::Prop => lang.t("พร็อพ", "Props"),
            Self::Keyframe => lang.t("ภาพคีย์เฟรม", "Keyframes"),
            Self::Media => lang.t("สื่ออื่น", "Other media"),
        }
    }

    pub fn matches(self, asset: &Asset) -> bool {
        match self {
            Self::Media => !matches!(
                asset.kind.as_str(),
                "character" | "location" | "prop" | "keyframe"
            ),
            _ => asset.kind == self.key(),
        }
    }
}

pub fn asset_is_image(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "bmp"
        )
    })
}

pub enum AssetLoad {
    Loading,
    Loaded(Vec<Asset>),
    Failed(String),
}

#[hook]
pub fn use_project_assets(query: Option<(Id, u64, u64)>) -> UseStateHandle<AssetLoad> {
    let state = use_state(|| AssetLoad::Loading);
    {
        let state = state.clone();
        use_effect_with(query, move |query| {
            let current = Rc::new(Cell::new(true));
            if let Some((series, ..)) = *query {
                state.set(AssetLoad::Loading);
                let active = current.clone();
                spawn_local(async move {
                    let data = invoke("assets", json!({"series":series})).await;
                    if active.get() {
                        state.set(match data {
                            Ok(assets) => AssetLoad::Loaded(assets),
                            Err(error) => AssetLoad::Failed(error),
                        });
                    }
                });
            }
            move || current.set(false)
        });
    }
    state
}

#[derive(Properties, PartialEq)]
pub struct ProjectAssetPickerProps {
    pub series: Id,
    pub lang: Lang,
    pub attached: Vec<String>,
    pub onpick: Callback<String>,
    #[prop_or_default]
    pub destination: Option<&'static str>,
    #[prop_or_default]
    pub image_only: bool,
    #[prop_or_default]
    pub disabled: bool,
}

#[function_component(ProjectAssetPicker)]
pub fn project_asset_picker(props: &ProjectAssetPickerProps) -> Html {
    let lang = props.lang;
    let open = use_state(|| false);
    let toggle_label = if *open {
        lang.t("ปิดคลังอ้างอิง", "Close project library")
    } else {
        lang.t("เลือกจากคลังโปรเจ้ค", "Choose from project library")
    };
    let selected = use_state(|| None::<Id>);
    let assets = use_project_assets(open.then_some((props.series, 0, 0)));
    let toggle = {
        let open = open.clone();
        let selected = selected.clone();
        move |_| {
            open.set(!*open);
            selected.set(None);
        }
    };
    let choices = match &*assets {
        AssetLoad::Loaded(assets) => assets
            .iter()
            .filter(|asset| {
                asset.series_id == props.series
                    && (!props.image_only || asset_is_image(&asset.path))
                    && !props.attached.contains(&asset.path)
            })
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let choice = choices.iter().find(|asset| Some(asset.id) == *selected);
    let append = {
        let onpick = props.onpick.clone();
        let selected = selected.clone();
        let path = choice.map(|asset| asset.path.clone());
        move |_| {
            if let Some(path) = &path {
                onpick.emit(path.clone());
                selected.set(None);
            }
        }
    };
    html! {
        <div class="project-asset-picker">
            <button type="button" data-open-project-assets="true" aria-expanded={open.to_string()}
                aria-label={props.destination.map(|name| format!("{toggle_label} · {name}"))}
                disabled={props.disabled && !*open} onclick={toggle}>
                {toggle_label}
            </button>
            if *open {
                if let AssetLoad::Failed(error) = &*assets {
                    <p role="alert" class="error-text">{error}</p>
                } else if matches!(&*assets, AssetLoad::Loading) {
                    <p role="status" class="muted">{lang.t("กำลังเปิดคลัง…", "Loading references…")}</p>
                } else if choices.is_empty() {
                    <p role="status" class="muted">{lang.t("ไม่มีไฟล์ที่เลือกเพิ่มได้ในคลังโปรเจ้ค", "No available references in this project library.")}</p>
                } else {
                    <div class="project-asset-picker-controls">
                        <label class="field">
                            {lang.t("ไฟล์อ้างอิงในโปรเจ้คนี้", "Reference from this project")}
                            <select data-project-asset-select="true" disabled={props.disabled} onchange={
                                let selected=selected.clone();move |event:Event|
                                    selected.set(event.target_unchecked_into::<HtmlSelectElement>().value().parse().ok())
                            }>
                                <option value="" selected={choice.is_none()}>{lang.t("เลือกจากรายการ", "Select a reference")}</option>
                                {for AssetKind::ALL.into_iter().map(|kind| {
                                    let group = choices.iter().filter(|asset| kind.matches(asset)).collect::<Vec<_>>();
                                    if group.is_empty() {
                                        return Html::default();
                                    }
                                    html! {<optgroup label={kind.label(lang)}>
                                        {for group.into_iter().map(|asset| html! {
                                            <option key={asset.id} value={asset.id.to_string()} selected={Some(asset.id)==*selected}>
                                                {format!("{} · {} {}", asset.title,lang.t("รุ่น","v"),asset.version)}
                                            </option>
                                        })}
                                    </optgroup>}
                                })}
                            </select>
                        </label>
                        <button type="button" data-add-project-reference="true" disabled={props.disabled || choice.is_none()} onclick={append}>
                            {lang.t("ใช้ไฟล์นี้", "Use reference")}
                        </button>
                    </div>
                }
            }
        </div>
    }
}
