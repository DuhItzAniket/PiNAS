//! Light/dark theme, persisted in localStorage and defaulting to the OS preference.

use leptos::prelude::*;

const KEY: &str = "pinas-theme";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    fn as_str(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
    pub fn toggled(self) -> Self {
        match self {
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::Light,
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// Initial theme: saved choice, else OS preference.
pub fn initial() -> Theme {
    if let Some(saved) = storage().and_then(|s| s.get_item(KEY).ok().flatten()) {
        return if saved == "dark" { Theme::Dark } else { Theme::Light };
    }
    let prefers_dark = web_sys::window()
        .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
        .is_some_and(|m| m.matches());
    if prefers_dark { Theme::Dark } else { Theme::Light }
}

/// Apply to `<html data-theme=…>`, sync Android system bars, and persist.
pub fn apply(theme: Theme) {
    if let Some(el) = document().document_element() {
        let _ = el.set_attribute("data-theme", theme.as_str());
    }
    crate::ipc::android_set_system_bars(theme == Theme::Dark);
    if let Some(s) = storage() {
        let _ = s.set_item(KEY, theme.as_str());
    }
}
