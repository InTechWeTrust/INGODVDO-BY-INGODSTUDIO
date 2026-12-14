// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;
use web_sys::HtmlMediaElement;

mod faces;

#[derive(Clone, Properties, PartialEq)]
pub(crate) struct VisualCheckProps {
    pub(crate) take: Id,
    pub(crate) artifact: String,
    pub(crate) player: NodeRef,
    pub(crate) lang: Lang,
}

#[function_component(VisualCheck)]
pub(crate) fn visual_check(props: &VisualCheckProps) -> Html {
    let lang = props.lang;
    let take = props.take;
    let busy = use_state(|| false);
    let result = use_state(|| None::<Result<VisualReport, String>>);
    let scan = {
        let busy = busy.clone();
        let result = result.clone();
        Callback::from(move |_| {
            if *busy {
                return;
            }
            busy.set(true);
            result.set(None);
            let busy = busy.clone();
            let result = result.clone();
            spawn_local(async move {
                let outcome = invoke("inspect_take", json!({ "take": take })).await;
                result.set(Some(outcome));
                busy.set(false);
            });
        })
    };
    html! {
        // Two small buttons side by side (check the clip, FaceFix); what they find opens under them.
        <section class="clip-check" aria-label={lang.t("ตรวจคลิป", "Check clip")}>
            <button type="button" class="small" disabled={*busy} onclick={scan}
                title={lang.t("ใช้ CPU ตรวจภาพมืด สว่างจัด สีเรียบ และภาพค้าง", "CPU scan for black, white, flat or static frames")}>
                {if *busy {lang.t("กำลังตรวจ…", "Checking…")} else {lang.t("🔍 ตรวจคลิป", "🔍 Check clip")}}
            </button>
            <faces::FaceCheck key={take} context={props.clone()} scanning={*busy}/>
            <div class="clip-check-result" aria-live="polite">
                {match result.as_ref() {
                    Some(Ok(report)) => evidence(props, report),
                    Some(Err(error)) => html!{<p role="alert">{error}</p>},
                    None => Html::default(),
                }}
            </div>
        </section>
    }
}

fn seek(player: &NodeRef, seconds: f64) {
    if let Some(media) = player.cast::<HtmlMediaElement>() {
        let _ = media.pause();
        media.set_current_time(seconds);
    }
}

fn evidence(props: &VisualCheckProps, report: &VisualReport) -> Html {
    let lang = props.lang;
    let message = if report.has_warnings() {
        lang.t("จุดที่ควรดูซ้ำ", "Check these samples")
    } else {
        lang.t("ไม่พบสัญญาณผิดปกติในตัวอย่าง", "No anomalies in sampled frames")
    };
    html! {
        <>
            <p>
                <strong>{message}</strong>
                {format!(" · {} {}", report.samples, lang.t("ภาพ", "samples"))}
                if report.interval_ms > 0 {
                    {format!(" · {} {:.2} {}", lang.t("ทุก", "every"), f64::from(report.interval_ms) / 1000.0, lang.t("วิ", "s"))}
                }
            </p>
            <div class="toolbar">
                {for report.findings.iter().map(|issue| finding(props, issue, report.interval_ms != 0))}
            </div>
        </>
    }
}

fn finding(props: &VisualCheckProps, issue: &VisualFinding, video: bool) -> Html {
    let lang = props.lang;
    let label = match issue.kind {
        VisualIssue::Black => lang.t("ภาพเกือบดำ", "Near black"),
        VisualIssue::White => lang.t("ภาพเกือบขาว", "Near white"),
        VisualIssue::Flat => lang.t("สีเรียบ", "Flat image"),
        VisualIssue::Static => lang.t("ภาพแทบไม่ขยับ", "Little motion"),
    };
    if !video {
        return html! {<strong>{label}</strong>};
    }
    let start = f64::from(issue.start_ms) / 1000.0;
    let range = if issue.end_ms == issue.start_ms {
        format!("{start:.2}")
    } else {
        format!("{start:.2}–{:.2}", f64::from(issue.end_ms) / 1000.0)
    };
    let player = props.player.clone();
    let jump = Callback::from(move |_| seek(&player, start));
    html! {
        <button type="button" onclick={jump} title={lang.t("ไปยังตัวอย่าง", "Seek to sample")}>
            {format!("{label} · {range} {}", lang.t("วิ", "s"))}
        </button>
    }
}
