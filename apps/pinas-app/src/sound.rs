//! Subtle procedural UI sound effects backed by `public/vendor/pinas-sfx.js`.
//!
//! Preference persisted in `localStorage` under `pinas-sfx` (`"on"` by default).

use wasm_bindgen::JsValue;

const KEY: &str = "pinas-sfx";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Tap,
    Toggle,
    Success,
    Error,
    Notify,
}

impl Sfx {
    pub fn as_str(self) -> &'static str {
        match self {
            Sfx::Tap => "tap",
            Sfx::Toggle => "toggle",
            Sfx::Success => "success",
            Sfx::Error => "error",
            Sfx::Notify => "notify",
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn initial() -> bool {
    match storage().and_then(|s| s.get_item(KEY).ok().flatten()) {
        Some(v) => v != "off",
        None => true,
    }
}

pub fn apply(enabled: bool) {
    if let Some(s) = storage() {
        let _ = s.set_item(KEY, if enabled { "on" } else { "off" });
    }
}

pub fn is_enabled() -> bool {
    initial()
}

/// Play a subtle UI sound if sound effects are enabled.
pub fn play(kind: Sfx) {
    if !is_enabled() {
        return;
    }
    let Some(win) = web_sys::window() else { return };
    let Ok(sfx) = js_sys::Reflect::get(&win, &JsValue::from_str("pinasSfx")) else { return };
    if sfx.is_undefined() || sfx.is_null() {
        return;
    }
    let Ok(func) = js_sys::Reflect::get(&sfx, &JsValue::from_str("play")) else { return };
    if let Some(f) = func.dyn_ref::<js_sys::Function>() {
        let _ = f.call1(&sfx, &JsValue::from_str(kind.as_str()));
    }
}

use wasm_bindgen::JsCast as _;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfx_names_are_valid() {
        let all = [Sfx::Tap, Sfx::Toggle, Sfx::Success, Sfx::Error, Sfx::Notify];
        for s in all {
            assert!(!s.as_str().is_empty());
        }
        assert_eq!(Sfx::Tap.as_str(), "tap");
        assert_eq!(Sfx::Success.as_str(), "success");
        assert_eq!(Sfx::Error.as_str(), "error");
    }
}
