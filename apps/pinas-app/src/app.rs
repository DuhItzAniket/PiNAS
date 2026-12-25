use crate::i18n::{self, tr};
use crate::icons::{Ico, Icon};
use crate::sound::{self, Sfx};
use crate::{help, ipc, pages, theme};
use leptos::prelude::*;
use pinas_protocol::DeviceId;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    Devices,
    AddDevice,
    Device(DeviceId),
    Flash,
    Catalog,
}

impl Route {
    fn is_devices_tab(self) -> bool {
        matches!(self, Route::Devices | Route::AddDevice | Route::Device(_))
    }
}

#[component]
pub fn App() -> impl IntoView {
    let route = RwSignal::new(Route::Devices);
    let theme = RwSignal::new(theme::initial());
    let lang = RwSignal::new(i18n::initial());
    let sound_on = RwSignal::new(sound::initial());
    let help_open = RwSignal::new(false);

    provide_context(lang);
    provide_context(sound_on);
    Effect::new(move |_| theme::apply(theme.get()));
    Effect::new(move |_| i18n::apply(lang.get()));
    Effect::new(move |_| sound::apply(sound_on.get()));

    // Global `?` shortcut to open Help when not typing in an input.
    let q_cb = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "?" && !ev.ctrl_key() && !ev.meta_key() && !ev.alt_key() {
            let typing = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .map(|el| matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"))
                .unwrap_or(false);
            if !typing {
                sound::play(Sfx::Tap);
                help_open.update(|v| *v = !*v);
            }
        }
    });
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        let _ = doc.add_event_listener_with_callback("keydown", q_cb.as_ref().unchecked_ref());
    }
    let q_cb = StoredValue::new_local(q_cb);
    on_cleanup(move || {
        q_cb.with_value(|cb| {
            if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                let _ = doc.remove_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
            }
        });
    });

    let nav_to = move |target: Route| {
        if route.get_untracked() != target {
            sound::play(Sfx::Tap);
            route.set(target);
        }
    };
    let toggle_theme = move |_| {
        sound::play(Sfx::Toggle);
        theme.update(|t| *t = t.toggled());
    };
    let toggle_sound = move |_| {
        let next = !sound_on.get_untracked();
        sound_on.set(next);
        sound::apply(next);
        if next {
            sound::play(Sfx::Toggle);
        }
    };
    let open_help = move |_| {
        sound::play(Sfx::Tap);
        help_open.set(true);
    };

    let theme_icon = move || {
        if theme.get() == theme::Theme::Dark { Icon::Sun } else { Icon::Moon }
    };
    let sound_icon = move || {
        if sound_on.get() { Icon::VolumeOn } else { Icon::VolumeOff }
    };

    view! {
        <div class="shell">
            <header class="mobile-bar">
                <div class="mobile-brand">
                    <img src="public/logo.png" alt="PiNAS" />
                    <b>"PiNAS"</b>
                </div>
                <div class="mobile-actions">
                    <button
                        class="icon-btn"
                        title=move || if sound_on.get() { tr(lang.get(), "sound.on") } else { tr(lang.get(), "sound.off") }
                        aria-label=move || if sound_on.get() { tr(lang.get(), "sound.on") } else { tr(lang.get(), "sound.off") }
                        on:click=toggle_sound
                    >
                        {move || view! { <Ico icon=sound_icon() size=16 /> }}
                    </button>
                    <button
                        class="icon-btn"
                        title=move || tr(lang.get(), "nav.help")
                        aria-label=move || tr(lang.get(), "nav.help")
                        on:click=open_help
                    >
                        <Ico icon=Icon::Help size=16 />
                    </button>
                    <button
                        class="icon-btn"
                        title=move || if theme.get() == theme::Theme::Dark { tr(lang.get(), "theme.light") } else { tr(lang.get(), "theme.dark") }
                        aria-label=move || if theme.get() == theme::Theme::Dark { tr(lang.get(), "theme.light") } else { tr(lang.get(), "theme.dark") }
                        on:click=toggle_theme
                    >
                        {move || view! { <Ico icon=theme_icon() size=16 /> }}
                    </button>
                </div>
            </header>

            <nav class="nav" aria-label="Main navigation">
                <div class="brand">
                    <img src="public/logo.png" alt="PiNAS" />
                    <b>"PiNAS"</b>
                </div>
                <button
                    class:active=move || route.get().is_devices_tab()
                    aria-current=move || route.get().is_devices_tab().then_some("page")
                    on:click=move |_| nav_to(Route::Devices)
                    title=move || tr(lang.get(), "nav.devices")
                >
                    <Ico icon=Icon::Devices size=18 />
                    <span>{move || tr(lang.get(), "nav.devices")}</span>
                </button>
                <button
                    class="nav-desktop-only"
                    class:active=move || route.get() == Route::Flash
                    aria-current=move || (route.get() == Route::Flash).then_some("page")
                    on:click=move |_| nav_to(Route::Flash)
                    title=move || tr(lang.get(), "nav.flash")
                >
                    <Ico icon=Icon::Flash size=18 />
                    <span>{move || tr(lang.get(), "nav.flash")}</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Catalog
                    aria-current=move || (route.get() == Route::Catalog).then_some("page")
                    on:click=move |_| nav_to(Route::Catalog)
                    title=move || tr(lang.get(), "nav.catalog")
                >
                    <Ico icon=Icon::Catalog size=18 />
                    <span>{move || tr(lang.get(), "nav.catalog")}</span>
                </button>
                <div class="spacer"></div>
                <div class="nav-footer">
                    <button on:click=open_help title=move || tr(lang.get(), "nav.help")>
                        <Ico icon=Icon::Help size=16 />
                        <span>{move || tr(lang.get(), "nav.help")}</span>
                    </button>
                    <button on:click=toggle_sound title=move || if sound_on.get() { tr(lang.get(), "sound.on") } else { tr(lang.get(), "sound.off") }>
                        {move || view! { <Ico icon=sound_icon() size=16 /> }}
                        <span>{move || if sound_on.get() { tr(lang.get(), "sound.on") } else { tr(lang.get(), "sound.off") }}</span>
                    </button>
                    <button
                        on:click=toggle_theme
                        title=move || if theme.get() == theme::Theme::Dark { tr(lang.get(), "theme.light") } else { tr(lang.get(), "theme.dark") }
                    >
                        {move || view! { <Ico icon=theme_icon() size=16 /> }}
                        <span>{move || if theme.get() == theme::Theme::Dark { tr(lang.get(), "theme.light") } else { tr(lang.get(), "theme.dark") }}</span>
                    </button>
                </div>
            </nav>

            <main class="main">
                {move || (!ipc::in_tauri()).then(|| view! {
                    <div class="banner">
                        "Preview mode — run "<code>"cargo tauri dev"</code>" for backend."
                    </div>
                })}
                {move || match route.get() {
                    Route::Devices => view! { <div class="view-stage"><pages::Devices route=route /></div> }.into_any(),
                    Route::AddDevice => view! { <div class="view-stage"><pages::AddWizard route=route /></div> }.into_any(),
                    Route::Device(id) => view! { <div class="view-stage"><pages::DeviceDetail device_id=id route=route /></div> }.into_any(),
                    Route::Flash => view! { <div class="view-stage"><pages::Flash route=route /></div> }.into_any(),
                    Route::Catalog => view! { <div class="view-stage"><pages::Catalog /></div> }.into_any(),
                }}
            </main>

            <help::HelpDrawer open=help_open route=route />
        </div>
    }
}
