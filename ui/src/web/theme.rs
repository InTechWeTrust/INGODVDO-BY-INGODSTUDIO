// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

/// White and blue by default, or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub(super) fn read(saved: Option<&str>) -> Self {
        match saved {
            Some("dark") => Self::Dark,
            _ => Self::Light,
        }
    }
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
    pub(super) fn next(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_by_default_and_dark_persists() {
        assert_eq!(Theme::read(None), Theme::Light);
        assert_eq!(Theme::read(Some("invalid")), Theme::Light);
        assert_eq!(Theme::read(Some("comfort")), Theme::Light);
        let dark = Theme::read(Some("dark"));
        assert_eq!(dark, Theme::Dark);
        assert_eq!(Theme::read(Some(dark.next().key())), Theme::Light);
        assert_eq!(Theme::Light.next(), Theme::Dark);
    }
}
