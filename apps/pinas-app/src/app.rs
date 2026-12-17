use crate::{ipc, pages, theme};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Devices,
    Recipes,
    Boards,
    About,
}

impl Page {
    const ALL: [Page; 4] = [Page::Devices, Page::Recipes, Page::Boards, Page::About];

    fn label(self) -> &'static str {
        match self {
            Page::Devices => "Devices",
            Page::Recipes => "Recipes",
            Page::Boards => "Boards",
            Page::About => "About",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Page::Devices => "📟",
            Page::Recipes => "🧩",
            Page::Boards => "🥧",
            Page::About => "ℹ️",
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let page = RwSignal::new(Page::Devices);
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
                {Page::ALL
                    .into_iter()
                    .map(|p| {
                        view! {
                            <button
                                class:active=move || page.get() == p
                                on:click=move |_| page.set(p)
                                title=p.label()
                            >
                                <span class="icon">{p.icon()}</span>
                                <span>{p.label()}</span>
                            </button>
                        }
                    })
                    .collect_view()}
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
                {move || match page.get() {
                    Page::Devices => view! { <pages::Devices /> }.into_any(),
                    Page::Recipes => view! { <pages::Recipes /> }.into_any(),
                    Page::Boards => view! { <pages::Boards /> }.into_any(),
                    Page::About => view! { <pages::About /> }.into_any(),
                }}
            </main>
        </div>
    }
}
