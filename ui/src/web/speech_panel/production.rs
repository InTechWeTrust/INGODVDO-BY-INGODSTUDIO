// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use serde::Deserialize;
mod dialogue;
mod inspect;

#[derive(Clone, Deserialize, PartialEq)]
struct Actor {
    id: Id,
    title: String,
    master: String,
}
#[derive(Clone, Deserialize, PartialEq)]
struct Clip {
    id: Id,
    title: String,
    script: String,
}
#[derive(Clone, Deserialize, PartialEq)]
struct Catalog {
    actors: Vec<Actor>,
    takes: Vec<Clip>,
    model: ingod_contracts::SoundModelStatus,
}
type Files = Vec<(String, String)>;

#[derive(Properties, PartialEq)]
pub(super) struct Props {
    pub visible: bool,
    pub ready: bool,
    pub lang: Lang,
}

#[function_component(Production)]
pub(super) fn production(props: &Props) -> Html {
    let lang = props.lang;
    let projects = use_state(Vec::<Series>::new);
    let selected = use_state_eq(|| None::<Id>);
    let error = use_state_eq(String::new);
    let pending = use_state_eq(|| false);
    let revision = use_state_eq(|| 0_u32);
    let cast = use_state_eq(|| None::<(Id, Catalog)>);
    {
        let projects = projects.clone();
        let error = error.clone();
        let cast = cast.clone();
        use_effect_with(
            (props.visible, *selected, *revision),
            move |&(visible, series, _)| {
                let active = Rc::new(Cell::new(true));
                if visible {
                    let current = active.clone();
                    error.set(String::new());
                    spawn_local(async move {
                        let result = async {
                            let board: Board = invoke("board", json!({})).await?;
                            let catalog = match series {
                                Some(id) => Some((
                                    id,
                                    invoke::<Catalog>("sound_project", json!({"series":id}))
                                        .await?,
                                )),
                                None => None,
                            };
                            Ok::<_, String>((board.projects, catalog))
                        }
                        .await;
                        if current.get() {
                            match result {
                                Ok((list, catalog)) => {
                                    projects.set(list);
                                    cast.set(catalog);
                                }
                                Err(message) => {
                                    cast.set(None);
                                    error.set(message);
                                }
                            }
                        }
                    });
                }
                move || active.set(false)
            },
        );
    }
    let choose = {
        let selected = selected.clone();
        move |ev: Event| {
            selected.set(
                ev.target_unchecked_into::<HtmlSelectElement>()
                    .value()
                    .parse()
                    .ok(),
            )
        }
    };
    html! {
        <section class="panel sound-project">
            <header class="toolbar">
                <strong>{lang.t("เสียงของโปรเจ้ค · CPU","Project audio · CPU")}</strong>
                <select aria-label={lang.t("โปรเจ้คเสียง","Audio project")} onchange={choose} disabled={*pending}>
                    <option value="" selected={selected.is_none()}>{lang.t("เลือกโปรเจ้ค…","Select a project…")}</option>
                    {for projects.iter().map(|p|html!{
                        <option value={p.id.to_string()} selected={Some(p.id)==*selected}>{format!("{} · #{}",p.title,p.id)}</option>
                    })}
                </select>
                <button type="button" disabled={*pending} onclick={move |_| revision.set(revision.wrapping_add(1))}>
                    {lang.t("โหลดรายชื่อและเทคใหม่","Refresh cast & takes")}</button>
            </header>
            if !error.is_empty(){<p role="alert" class="error-text">{&*error}</p>}
            if let Some((series,data)) = cast.as_ref().filter(|(series,_)|Some(*series)==*selected) {
                <div class="sound-modules" key={*series}>
                    <dialogue::Dialogue series={*series} actors={data.actors.clone()} {lang} pending={pending.clone()} ready={props.ready}/>
                    <inspect::Inspect series={*series} takes={data.takes.clone()} model={data.model.clone()} {lang} pending={pending.clone()} ready={props.ready}/>
                </div>
            }
        </section>
    }
}

#[derive(Clone, PartialEq)]
enum Output<T> {
    Empty,
    Busy,
    Failed(String),
    Done(T),
}

fn run<T: serde::de::DeserializeOwned + 'static>(
    command: &'static str,
    args: Value,
    output: &UseStateHandle<Output<T>>,
    pending: &UseStateHandle<bool>,
) {
    if **pending {
        return;
    }
    pending.set(true);
    output.set(Output::Busy);
    let (output, pending) = (output.clone(), pending.clone());
    spawn_local(async move {
        output.set(match invoke(command, args).await {
            Ok(value) => Output::Done(value),
            Err(message) => Output::Failed(message),
        });
        pending.set(false);
    });
}

fn show<T>(output: &Output<T>, lang: Lang, view: impl FnOnce(&T) -> Html) -> Html {
    match output {
        Output::Empty => Html::default(),
        Output::Busy => {
            html! {<p role="status">{lang.t("กำลังประมวลผลด้วย CPU…","Processing on CPU…")}</p>}
        }
        Output::Failed(error) => html! {<p role="alert" class="error-text">{error}</p>},
        Output::Done(result) => view(result),
    }
}

fn previews(output: &Output<Files>, lang: Lang) -> Html {
    show(output, lang, |files| {
        html! {
            <div class="sound-results">
                <p role="status">{lang.t("เพิ่ม WAV ในคลังอ้างอิง → สื่ออื่นแล้ว","WAVs saved in project references → Other media.")}</p>
                {for files.iter().map(|(title,path)|html!{
                    <div key={path.clone()}>
                        <a href={asset_url(path)} download={format!("{title}.wav")}>{title}</a>
                        <audio src={asset_url(path)} controls=true preload="none" aria-label={title.clone()}/>
                    </div>
                })}
            </div>
        }
    })
}
