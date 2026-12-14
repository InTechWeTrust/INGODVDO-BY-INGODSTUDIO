// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

mod assets;
mod board;
mod planning;
mod setup;

pub use assets::AssetPanel;
pub use board::{BoardView, scene_board};
pub use planning::director;
pub use setup::SettingsPanel;

use super::i18n::Lang;
use super::pickers::{PathField, file_options, use_models};
use super::*;

fn workspace_start(series: Option<Id>, fire: &Fire, title: &str, lang: Lang) -> Html {
    let create = form(fire, move |data| match series {
        Some(series) => Action::new(
            "add_episode",
            json!({"series":series,"title":field(data,"episode")}),
        )
        .to(ResultTarget::Episode),
        None => Action::new(
            "create_workspace",
            json!({"title":field(data,"project"),"episode":field(data,"episode")}),
        )
        .to(ResultTarget::Workspace),
    });
    html! {<section class="panel workspace-start">
        <p class="eyebrow">{lang.t("จัดงานเป็นตอน", "Work in episodes")}</p><h2>{title}</h2>
        <p class="muted">{lang.t("สร้างตอนเพื่อเก็บซีน เทค และไทม์ไลน์ไว้ด้วยกัน", "Create an episode to keep scenes, takes, and the timeline together.")}</p>
        <form class="fields" onsubmit={create}>
            if series.is_none() { <label class="field">{lang.t("ชื่อเรื่อง", "Project name")}<input name="project" required=true maxlength="160"/></label> }
            <label class="field">{lang.t("ชื่อตอน", "Episode name")}<input name="episode" required=true maxlength="160" placeholder={lang.t("ตอนที่ 1", "Episode 1")}/></label>
            <button class="primary">{lang.t("สร้างตอนแล้วเริ่มงาน", "Create episode")}</button>
        </form>
    </section>}
}

pub(super) fn enum_value(value: impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn lines(input: &str) -> Vec<String> {
    input
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn action_result(
    fire: &Fire,
    name: &'static str,
    args: Value,
    target: ResultTarget,
) -> Callback<MouseEvent> {
    let fire = fire.clone();
    Callback::from(move |_| fire.emit(Action::new(name, args.clone()).to(target)))
}
