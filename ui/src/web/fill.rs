// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! A work area that fills the window below whatever sits above it, so its columns scroll on their
//! own and the page itself does not.

use wasm_bindgen::{JsCast, closure::Closure};
use yew::prelude::*;

/// Sets the element's height to the room left in `main` under its top edge (on wide windows only).
fn fill(node: &NodeRef) {
    let Some(area) = node.cast::<web_sys::Element>() else { return };
    let Some(main) = area.closest("main").ok().flatten() else { return };
    let wide = web_sys::window()
        .and_then(|window| window.inner_width().ok())
        .and_then(|width| width.as_f64())
        .is_some_and(|width| width > 900.0);
    if !wide || area.client_width() == 0 {
        let _ = area.remove_attribute("style");
        return;
    }
    let top = area.get_bounding_client_rect().top() - main.get_bounding_client_rect().top() + f64::from(main.scroll_top());
    // Leave main's own bottom padding (it differs between pages), at least 12 px.
    let padding = web_sys::window()
        .and_then(|window| window.get_computed_style(&main).ok().flatten())
        .and_then(|style| style.get_property_value("padding-bottom").ok())
        .and_then(|value| value.trim_end_matches("px").parse::<f64>().ok())
        .unwrap_or(12.0)
        .max(12.0);
    let height = (f64::from(main.client_height()) - top - padding).max(420.0).round();
    let _ = area.set_attribute("style", &format!("height:{height}px"));
}

/// Keeps `node` filling the window: after every render and on every resize.
#[hook]
pub(crate) fn use_fill(node: &NodeRef) {
    {
        let node = node.clone();
        use_effect(move || fill(&node));
    }
    let node = node.clone();
    use_effect_with((), move |_| {
        let window = web_sys::window();
        let resize = Closure::<dyn Fn()>::new(move || fill(&node));
        if let Some(window) = &window {
            let _ = window.add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
        }
        move || {
            if let Some(window) = window {
                let _ = window.remove_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
            }
        }
    });
}
