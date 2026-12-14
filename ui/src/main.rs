// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(target_arch = "wasm32")]
fn main() {
    yew::Renderer::<web::App>::new().render();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "web/theme.rs"]
mod theme;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "web/standby.rs"]
mod standby;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "web/views/setup/brain.rs"]
mod brain;
