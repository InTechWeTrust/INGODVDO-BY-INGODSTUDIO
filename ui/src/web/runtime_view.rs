// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

pub(super) struct RuntimeView {
    pub settings: UseStateHandle<Settings>,
    pub saved_mode: UseStateHandle<Option<StandbyMode>>,
    pub status: UseStateHandle<Option<RuntimeStatus>>,
}

#[hook]
pub(super) fn use_runtime(reload: u64, refresh_count: Rc<std::cell::RefCell<u64>>) -> RuntimeView {
    let settings = use_state(Settings::default);
    let saved_mode = use_state_eq(|| None::<StandbyMode>);
    let status = use_state(|| None::<RuntimeStatus>);
    {
        let status = status.clone();
        let saved_mode = saved_mode.clone();
        let refresh_count = refresh_count.clone();
        use_effect_with((), move |_| {
            let pending = Rc::new(Cell::new(false));
            let refresh = move || {
                if pending.replace(true) {
                    return;
                }
                let pending = pending.clone();
                let status = status.clone();
                let saved_mode = saved_mode.clone();
                let refresh_count = refresh_count.clone();
                let generation = *refresh_count.borrow();
                spawn_local(async move {
                    if let Ok(state) = invoke::<RuntimeStatus>("runtime_status", json!({})).await {
                        // Ignore a mode sampled before an intervening save.
                        if generation == *refresh_count.borrow() {
                            saved_mode.set(Some(state.model_standby));
                        }
                        status.set(Some(state));
                    }
                    pending.set(false);
                });
            };
            refresh();
            let interval = Interval::new(3000, refresh);
            move || drop(interval)
        });
    }

    {
        let settings = settings.clone();
        let saved_mode = saved_mode.clone();
        let refresh_count = refresh_count.clone();
        use_effect_with(reload, move |&generation| {
            let active = Rc::new(Cell::new(true));
            let current = active.clone();
            spawn_local(async move {
                if let Ok(saved) = invoke::<Settings>("get_settings", json!({})).await
                    && current.get()
                    && generation == *refresh_count.borrow()
                {
                    saved_mode.set(Some(saved.model_standby));
                    settings.set(saved);
                }
            });
            move || active.set(false)
        });
    }

    RuntimeView {
        settings,
        saved_mode,
        status,
    }
}
