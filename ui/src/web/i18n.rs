// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Th,
    En,
}

impl Lang {
    pub fn t<'a>(self, th: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Th => th,
            Self::En => en,
        }
    }

    pub fn code(self) -> &'static str {
        self.t("th", "en")
    }

    pub fn load() -> Self {
        match super::theme_storage()
            .and_then(|store| store.get_item("language").ok().flatten())
            .as_deref()
        {
            Some("en") => Self::En,
            _ => Self::Th,
        }
    }
}
