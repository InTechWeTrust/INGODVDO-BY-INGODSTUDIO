// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::Result;
use std::time::{Duration, Instant};

const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(super) enum IdleLease {
    #[default]
    Released,
    Busy,
    Waiting(Instant),
}

impl IdleLease {
    pub(super) fn apply(
        &mut self,
        now: Instant,
        mode: ingod_contracts::StandbyMode,
        busy: bool,
        release: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        use ingod_contracts::StandbyMode::*;
        match mode {
            Off if !busy && !matches!(self, Self::Released) => {
                release()?;
                *self = Self::Released;
                Ok(())
            }
            On if !busy => {
                if matches!(self, Self::Waiting(_)) {
                    *self = Self::Busy;
                }
                Ok(())
            }
            _ => self.tick(now, busy, release),
        }
    }

    pub(super) fn tick(
        &mut self,
        now: Instant,
        busy: bool,
        release: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        if busy {
            *self = Self::Busy;
        } else {
            match self {
                Self::Busy => *self = Self::Waiting(now),
                Self::Waiting(since) if now.duration_since(*since) >= IDLE_TIMEOUT => {
                    // Back off on a temporarily busy pool instead of retrying every tick.
                    *since = now;
                    release()?;
                    *self = Self::Released;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn frees_once_after_continuous_inactivity_and_rearms_for_new_work() {
        let mut idle = IdleLease::default();
        let t = Instant::now();
        let freed = Cell::new(0);
        let release = || {
            freed.set(freed.get() + 1);
            Ok(())
        };
        for (seconds, busy) in [
            (0, true),
            (2, false),
            (30, false),
            (31, true),
            (35, false),
            (64, false),
        ] {
            idle.tick(t + Duration::from_secs(seconds), busy, release)
                .unwrap();
        }
        assert_eq!(freed.get(), 0);
        for (seconds, busy) in [
            (65, false),
            (90, false),
            (120, false),
            (121, true),
            (125, false),
            (155, false),
        ] {
            idle.tick(t + Duration::from_secs(seconds), busy, release)
                .unwrap();
        }
        assert_eq!(freed.get(), 2);
    }

    #[test]
    fn idle_release_errors_back_off_then_retry() {
        let mut idle = IdleLease::default();
        let t = Instant::now();
        idle.tick(t, true, || panic!("busy")).unwrap();
        idle.tick(t, false, || panic!("early")).unwrap();
        assert!(
            idle.tick(t + Duration::from_secs(30), false, || anyhow::bail!(
                "locked"
            ))
            .is_err()
        );
        idle.tick(t + Duration::from_secs(32), false, || panic!("no backoff"))
            .unwrap();
        let mut called = false;
        idle.tick(t + Duration::from_secs(60), false, || {
            called = true;
            Ok(())
        })
        .unwrap();
        assert!(called);
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;
    use ingod_contracts::StandbyMode::*;
    #[test]
    fn on_keeps_auto_expires_and_off_waits_for_current_job() {
        let mut idle = IdleLease::default();
        let t = Instant::now();
        let calls = std::cell::Cell::new(0);
        let release = || {
            calls.set(calls.get() + 1);
            Ok(())
        };
        for (s, mode, busy, count) in [
            (0, On, true, 0),
            (1, On, false, 0),
            (120, On, false, 0),
            (121, Auto, false, 0),
            (150, Auto, false, 0),
            (151, Auto, false, 1),
            (160, On, true, 1),
            (170, Off, true, 1),
            (172, Off, false, 2),
            (173, Off, false, 2),
        ] {
            idle.apply(t + Duration::from_secs(s), mode, busy, release)
                .unwrap();
            assert_eq!(calls.get(), count, "{mode:?} at {s}");
        }
    }
}

#[cfg(test)]
mod settings_tests {
    use crate::{commands, desktop::Desktop};
    use ingod_contracts::{MemoryBudget, StandbyMode};
    #[test]
    fn global_selector_keeps_other_preferences_and_never_starts_a_server() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let desktop = Desktop::open(dir.path().to_owned())?;
        let mut settings = desktop.settings()?;
        settings.budget = MemoryBudget::Compact;
        commands::update_settings(&desktop, &settings)?;
        for mode in [StandbyMode::On, StandbyMode::Auto, StandbyMode::Off] {
            commands::change_standby(&desktop, mode)?;
            let saved = desktop.settings()?;
            assert_eq!(saved.model_standby, mode);
            assert_eq!(saved.budget, MemoryBudget::Compact);
            assert!(desktop.warm.snapshot()?.is_empty());
        }
        Ok(())
    }
}
