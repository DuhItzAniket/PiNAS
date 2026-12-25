//! PiNAS UI: Leptos (client-side rendered) running inside the Tauri WebView.

mod app;
mod help;
mod i18n;
mod icons;
mod ipc;
mod pages;
mod sound;
mod theme;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
