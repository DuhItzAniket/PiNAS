//! Typed bridge to the Tauri backend + `pinasTerm` (xterm.js) JS interop.

use pinas_protocol::{ErrorInfo, ErrorKind};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"], js_name = invoke)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "pinasTerm"], js_name = mount)]
    pub async fn term_mount(element_id: &str, device_id: &str) -> JsValue;

    #[wasm_bindgen(js_namespace = ["window", "pinasTerm"], js_name = unmount)]
    pub async fn term_unmount() -> JsValue;

    #[wasm_bindgen(js_namespace = ["window", "pinasTerm"], js_name = sendText)]
    pub fn term_send_text(text: &str);

    #[wasm_bindgen(js_namespace = ["window", "__PINAS_ANDROID__"], js_name = setSystemBarTheme)]
    fn android_set_bar_raw(is_dark: bool);

    #[wasm_bindgen(js_namespace = ["window", "__PINAS_ANDROID__"], js_name = openWifiSettings)]
    fn android_open_wifi_raw();

    #[wasm_bindgen(js_namespace = ["window", "__PINAS_ANDROID__"], js_name = suggestHotspot)]
    fn android_suggest_hotspot_raw(ssid: &str, passphrase: &str) -> String;
}

/// True when running inside the Android WebView with the native `PinasAndroidBridge`.
pub fn has_android_bridge() -> bool {
    web_sys::window()
        .and_then(|w| js_sys::Reflect::get(&w, &JsValue::from_str("__PINAS_ANDROID__")).ok())
        .is_some_and(|v| !v.is_undefined() && !v.is_null())
}

/// Sync Android system status/navigation bar icon contrast with the active theme.
pub fn android_set_system_bars(is_dark: bool) {
    if has_android_bridge() {
        android_set_bar_raw(is_dark);
    }
}

/// Suggest a Wi-Fi hotspot (API 29+) and open Android's internet panel.
pub fn android_suggest_hotspot(ssid: &str, passphrase: &str) -> Option<String> {
    if has_android_bridge() { Some(android_suggest_hotspot_raw(ssid, passphrase)) } else { None }
}

/// Open Android's Wi-Fi/internet settings panel.
#[allow(dead_code)]
pub fn android_open_wifi_settings() {
    if has_android_bridge() {
        android_open_wifi_raw();
    }
}

/// True when running inside the Tauri shell (false in a plain browser via `trunk serve`).
pub fn in_tauri() -> bool {
    web_sys::window()
        .and_then(|w| js_sys::Reflect::get(&w, &JsValue::from_str("__TAURI__")).ok())
        .is_some_and(|v| !v.is_undefined())
}

/// No-argument marker.
#[derive(Serialize)]
pub struct NoArgs {}

/// Call a backend command. Argument structs must use `#[serde(rename_all = "camelCase")]`
/// to match Tauri's argument naming.
pub async fn invoke<A: Serialize, R: DeserializeOwned>(cmd: &str, args: &A) -> Result<R, ErrorInfo> {
    if !in_tauri() {
        return Err(ErrorInfo::new(
            ErrorKind::Internal,
            "The PiNAS backend is not available.",
            Some("You're viewing the UI in a browser. Run `cargo tauri dev` to start the full app."),
        ));
    }
    let ser = serde_wasm_bindgen::Serializer::json_compatible();
    let js_args = args.serialize(&ser).map_err(|e| internal(e.to_string()))?;
    match tauri_invoke(cmd, js_args).await {
        Ok(v) => {
            serde_wasm_bindgen::from_value(v).map_err(|e| internal(format!("bad response from `{cmd}`: {e}")))
        }
        Err(e) => Err(serde_wasm_bindgen::from_value::<ErrorInfo>(e.clone())
            .unwrap_or_else(|_| internal(e.as_string().unwrap_or_else(|| format!("{e:?}"))))),
    }
}

fn internal(message: String) -> ErrorInfo {
    ErrorInfo { kind: ErrorKind::Internal, message, hint: None }
}
