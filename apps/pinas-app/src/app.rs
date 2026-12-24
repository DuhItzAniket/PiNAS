use crate::{ipc, pages, theme};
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
    About,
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
    Effect::new(move |_| theme::apply(theme.get()));

    view! {
        <div class="shell">
            <nav class="nav">
                <div class="brand">
                    <img src="public/logo.png" alt="PiNAS logo" />
                    <div>
                        <b>"PiNAS"</b>
                        <small>"Raspberry Pi control center"</small>
                    </div>
                </div>
                <button
                    class:active=move || route.get().is_devices_tab()
                    on:click=move |_| route.set(Route::Devices)
                    title="Devices"
                >
                    <span class="icon">"📟"</span>
                    <span>"Devices"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Flash
                    on:click=move |_| route.set(Route::Flash)
                    title="Flash SD"
                >
                    <span class="icon">"💾"</span>
                    <span>"Flash"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Agents
                    on:click=move |_| route.set(Route::Agents)
                    title="AI Agents"
                >
                    <span class="icon">"🤖"</span>
                    <span>"Agents"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Recipes
                    on:click=move |_| route.set(Route::Recipes)
                    title="Recipes"
                >
                    <span class="icon">"🧩"</span>
                    <span>"Recipes"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::Boards
                    on:click=move |_| route.set(Route::Boards)
                    title="Boards"
                >
                    <span class="icon">"🥧"</span>
                    <span>"Boards"</span>
                </button>
                <button
                    class:active=move || route.get() == Route::About
                    on:click=move |_| route.set(Route::About)
                    title="About"
                >
                    <span class="icon">"ℹ️"</span>
                    <span>"About"</span>
                </button>
                <div class="spacer"></div>
                <button on:click=move |_| theme.update(|t| *t = t.toggled()) title="Toggle theme">
                    <span class="icon">
                        {move || if theme.get() == theme::Theme::Dark { "☀️" } else { "🌙" }}
                    </span>
                    <span>{move || if theme.get() == theme::Theme::Dark { "Light mode" } else { "Dark mode" }}</span>
                </button>
            </nav>
            <main class="main">
                {move || (!ipc::in_tauri()).then(|| view! {
                    <div class="banner">
                        "Browser preview: the PiNAS backend isn't running. Start the full app with "
                        <code>"cargo tauri dev"</code>"."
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
                    Route::About => view! { <pages::About /> }.into_any(),
                }}
            </main>
        </div>
    }
}
