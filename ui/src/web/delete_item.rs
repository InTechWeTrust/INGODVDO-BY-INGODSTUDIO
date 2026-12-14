// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DeleteKind {
    Film,
    Episode,
    Clip,
    Take,
    Asset,
}

impl DeleteKind {
    fn key(self) -> &'static str {
        match self {
            Self::Film => "film",
            Self::Episode => "episode",
            Self::Clip => "clip",
            Self::Take => "take",
            Self::Asset => "asset",
        }
    }

    fn copy(self, lang: Lang) -> (&'static str, &'static str) {
        match self {
            Self::Film => (
                lang.t("ลบโปรเจ้ค", "Delete project"),
                lang.t("ลบทุกตอนและคลิปในโปรเจ้คนี้ รวมถึงเทค ปก ไทม์ไลน์ ไฟล์ส่งออก และสื่ออ้างอิงของโปรเจ้ค", "Remove every episode and clip in this project, including takes, covers, timelines, exports, and project references."),
            ),
            Self::Episode => (
                lang.t("ลบตอน", "Delete episode"),
                lang.t("ลบทุกคลิปในตอนนี้ รวมถึงเทค ปก ไทม์ไลน์ และไฟล์ส่งออกของตอน", "Remove every clip in this episode, including its takes, cover, timeline, and exports."),
            ),
            Self::Clip => (
                lang.t("ลบคลิป", "Delete clip"),
                lang.t("คลิปนี้และเทคทั้งหมดจะถูกนำออกจากแอป", "This clip and all its takes will be removed from the app."),
            ),
            Self::Take => (
                lang.t("ลบเทคนี้", "Delete this take"),
                lang.t("ภาพหรือวิดีโอของเทคนี้จะถูกนำออกจากคลิป เทคอื่นยังใช้ได้ตามเดิม ยกเว้นเทคที่สร้างต่อจากไฟล์นี้", "This take’s image or video will be removed from the clip. Takes that used this media will need to be rendered again."),
            ),
            Self::Asset => (
                lang.t("ลบไฟล์อ้างอิง", "Delete reference"),
                lang.t("รายการนี้จะถูกนำออกจากคลังของโปรเจ้ค", "This item will be removed from the project library."),
            ),
        }
    }
}

#[derive(Properties, PartialEq)]
pub(super) struct DeleteItemProps {
    pub kind: DeleteKind,
    pub id: Id,
    pub title: AttrValue,
    pub fire: Fire,
    pub lang: Lang,
    #[prop_or_default]
    pub disabled: bool,
    #[prop_or_default]
    pub icon_only: bool,
}

#[function_component(DeleteItem)]
pub(super) fn delete_item(props: &DeleteItemProps) -> Html {
    let (label, detail) = props.kind.copy(props.lang);
    let id = props.id;
    let kind = props.kind.key();
    let lang = props.lang;
    let name = props.title.clone();
    let fire = props.fire.clone();
    html! {
        <ConfirmRemoval {kind} item_id={Some(id.to_string())} {lang} {name} {label} {detail}
            disabled={props.disabled} icon_only={props.icon_only}
            on_confirm={Callback::from(move |_| fire.emit(
                Action::new("delete_project_item", json!({"kind":kind,"id":id}))
                    .to(ResultTarget::Deleted)))}/>
    }
}

#[derive(Properties, PartialEq)]
pub(super) struct ConfirmRemovalProps {
    pub kind: &'static str,
    #[prop_or_default]
    pub item_id: Option<String>,
    pub lang: Lang,
    pub name: AttrValue,
    pub label: &'static str,
    pub detail: &'static str,
    #[prop_or_default]
    pub disabled: bool,
    #[prop_or_default]
    pub icon_only: bool,
    pub on_confirm: Callback<()>,
}

#[function_component(ConfirmRemoval)]
pub(super) fn confirm_removal(props: &ConfirmRemovalProps) -> Html {
    let lang = props.lang;
    let dialog = use_node_ref();
    let summary = lang.t(
        "ไฟล์ที่แอปจัดเก็บให้รายการนี้จะถูกย้ายออกจากตำแหน่งใช้งานไปยังพื้นที่กู้คืน",
        "The app-managed files for this item will be moved out of their working folders into recovery storage.",
    );
    let icon_label = props
        .icon_only
        .then(|| format!("{} · {}", props.label, props.name));
    let open = {
        let dialog = dialog.clone();
        Callback::from(move |_| {
            if let Some(dialog) = dialog.cast::<web_sys::HtmlDialogElement>() {
                let _ = dialog.show_modal();
            }
        })
    };
    let close = {
        let dialog = dialog.clone();
        Callback::from(move |_| {
            if let Some(dialog) = dialog.cast::<web_sys::HtmlDialogElement>() {
                dialog.close();
            }
        })
    };
    let confirm = {
        let dialog = dialog.clone();
        let confirm = props.on_confirm.clone();
        Callback::from(move |_| {
            if let Some(dialog) = dialog.cast::<web_sys::HtmlDialogElement>() {
                dialog.close();
                confirm.emit(());
            }
        })
    };
    html! {<>
        <button type="button" class={classes!("danger-text", "remove-managed", props.icon_only.then_some("remove-icon"))}
            data-delete-kind={props.kind} data-delete-id={props.item_id.clone()} disabled={props.disabled}
            aria-label={icon_label.clone()} title={icon_label} onclick={open}>
            if props.icon_only { <span aria-hidden="true">{"×"}</span> } else { {props.label} }
        </button>
        <dialog ref={dialog} class="remove-dialog" role="alertdialog" aria-label={props.label}>
            <h3>{props.label}</h3>
            <strong>{&props.name}</strong>
            <p>{props.detail}</p>
            <p>{summary}</p>
            <div class="toolbar">
                <button type="button" autofocus=true data-delete-cancel="true" onclick={close}>
                    {lang.t("ยกเลิก", "Cancel")}
                </button>
                <button type="button" class="remove-confirm" disabled={props.disabled} data-delete-confirm="true" onclick={confirm}>
                    {lang.t("ยืนยันการลบ", "Confirm deletion")}
                </button>
            </div>
        </dialog>
    </>}
}
