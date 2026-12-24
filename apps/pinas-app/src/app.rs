use crate::icons::{Ico, Icon};
use crate::{help, ipc, pages, theme};
use leptos::prelude::*;
use pinas_protocol::DeviceId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    Devices,
    AddDevice,
    Device(DeviceId),
    Flash,
    Agents,
    Recipes,
    Boards,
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
    let help_open = RwSignal::new(false);
    Effect::new(move |_| theme::apply(theme.get()));

    let theme_icon = move || {
        if theme.get() == theme::Theme::Dark { Icon::Sun } else { Icon::Moon }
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
                        title="Help"
                        aria-label="Help"
                        on:click=move |_| help_open.set(true)
                    >
                        <Ico icon=Icon::Help size=16 />
                    </button>
                    <button
                        class="icon-btn"
                        title="Toggle theme"
                        aria-label="Toggle theme"
                        on:click=move |_| theme.update(|t| *t = t.toggled())
                    >
                        {move || view! { <Ico icon=theme_icon() size=16 /> }}
                    </button>
                </div>
            </header>

            <nav class="nav">
                <div class="brand">
                    <img src="public/logo.png" alt="PiNAS" />
                    <b>"PiNAS"</b>
                </div>
                <button
                    class:active=move || route.get().is_devices_tab()
                    on:click=move |_| route.set(Route::Devices)
                    title="Devices"
                >
                    <Ico icon=Icon::Devices size=18 />
                    <span>"Devices"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Flash
                    on:click=move |_| route.set(Route::Flash)
                    title="Flash"
                >
                    <Ico icon=Icon::Flash size=18 />
                    <span>"Flash"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Agents
                    on:click=move |_| route.set(Route::Agents)
                    title="Agents"
                >
                    <Ico icon=Icon::Agents size=18 />
                    <span>"Agents"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Recipes
                    on:click=move |_| route.set(Route::Recipes)
                    title="Recipes"
                >
                    <Ico icon=Icon::Recipes size=18 />
                    <span>"Recipes"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Boards
                    on:click=move |_| route.set(Route::Boards)
                    title="Boards"
                >
                    <Ico icon=Icon::Boards size=18 />
                    <span>"Boards"</span>
                </button>
                <div class="spacer"></div>
                <div class="nav-footer">
                    <button on:click=move |_| help_open.set(true) title="Help">
                        <Ico icon=Icon::Help size=16 />
                        <span>"Help"</span>
                    </button>
                    <button on:click=move |_| theme.update(|t| *t = t.toggled()) title="Toggle theme">
                        {move || view! { <Ico icon=theme_icon() size=16 /> }}
                        <span>{move || if theme.get() == theme::Theme::Dark { "Light" } else { "Dark" }}</span>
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
                    Route::Devices => view! { <pages::Devices route=route /> }.into_any(),
                    Route::AddDevice => view! { <pages::AddWizard route=route /> }.into_any(),
                    Route::Device(id) => view! { <pages::DeviceDetail device_id=id route=route /> }.into_any(),
                    Route::Flash => view! { <pages::Flash route=route /> }.into_any(),
                    Route::Agents => view! { <pages::Agents /> }.into_any(),
                    Route::Recipes => view! { <pages::Recipes initial_board=None /> }.into_any(),
                    Route::Boards => view! { <pages::Boards /> }.into_any(),
                }}
            </main>

            <help::HelpDrawer open=help_open route=route />
        </div>
    }
}
