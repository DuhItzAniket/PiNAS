//! Monochrome stroke SVG icons (1.75px stroke, 24x24 viewBox).

use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Devices,
    Flash,
    Agents,
    Recipes,
    Boards,
    Help,
    Sun,
    Moon,
    Plus,
    Refresh,
    ArrowLeft,
    ArrowRight,
    Close,
    Folder,
    File,
    Check,
    Trash,
}

fn path_markup(icon: Icon) -> &'static str {
    match icon {
        Icon::Devices => {
            r#"<rect x="3" y="4" width="18" height="6" rx="1.5"/><rect x="3" y="14" width="18" height="6" rx="1.5"/><path d="M7 7h.01M7 17h.01M11 7h6M11 17h6"/>"#
        }
        Icon::Flash => {
            r#"<path d="M6 3h9l3 3v15H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z"/><path d="M9 3v4M12 3v4M8 14h8v4H8z"/>"#
        }
        Icon::Agents => {
            r#"<polyline points="5 8 9 12 5 16"/><line x1="12" y1="16" x2="19" y2="16"/><rect x="2.5" y="4" width="19" height="16" rx="2"/>"#
        }
        Icon::Recipes => {
            r#"<line x1="4" y1="7" x2="20" y2="7"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="17" x2="20" y2="17"/><circle cx="9" cy="7" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="10" cy="17" r="2"/>"#
        }
        Icon::Boards => {
            r#"<rect x="7" y="7" width="10" height="10" rx="1.5"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/>"#
        }
        Icon::Help => {
            r#"<circle cx="12" cy="12" r="9"/><path d="M9.5 9a2.5 2.5 0 0 1 4.9.8c0 1.7-2.4 2.1-2.4 3.4"/><path d="M12 17h.01"/>"#
        }
        Icon::Sun => {
            r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>"#
        }
        Icon::Moon => r#"<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z"/>"#,
        Icon::Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
        Icon::Refresh => r#"<path d="M21 12a9 9 0 1 1-2.6-6.4L21 8"/><path d="M21 3v5h-5"/>"#,
        Icon::ArrowLeft => r#"<path d="M19 12H5M11 6l-6 6 6 6"/>"#,
        Icon::ArrowRight => r#"<path d="M5 12h14M13 6l6 6-6 6"/>"#,
        Icon::Close => r#"<path d="M18 6 6 18M6 6l12 12"/>"#,
        Icon::Folder => {
            r#"<path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2h8.5A1.5 1.5 0 0 1 21 8.5v9A1.5 1.5 0 0 1 19.5 19h-15A1.5 1.5 0 0 1 3 17.5Z"/>"#
        }
        Icon::File => {
            r#"<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9Z"/><path d="M14 3v6h6"/>"#
        }
        Icon::Check => r#"<path d="M5 13l4 4L19 7"/>"#,
        Icon::Trash => r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>"#,
    }
}

#[component]
pub fn Ico(icon: Icon, #[prop(optional)] size: Option<u32>) -> impl IntoView {
    let sz = size.unwrap_or(16);
    let inner = path_markup(icon);
    let svg = format!(
        r#"<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"#
    );
    view! { <span class="ico" aria-hidden="true" inner_html=svg></span> }
}
