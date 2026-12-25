//! Monochrome stroke SVG icons (1.75px stroke, 24x24 viewBox).

use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Devices,
    Flash,
    Catalog,
    Help,
    Sun,
    Moon,
    VolumeOn,
    VolumeOff,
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
        Icon::Catalog => {
            r#"<path d="m12 3 9 4.5-9 4.5-9-4.5Z"/><path d="m3 12 9 4.5 9-4.5"/><path d="m3 16.5 9 4.5 9-4.5"/>"#
        }
        Icon::Help => {
            r#"<circle cx="12" cy="12" r="9"/><path d="M9.5 9a2.5 2.5 0 0 1 4.9.8c0 1.7-2.4 2.1-2.4 3.4"/><path d="M12 17h.01"/>"#
        }
        Icon::Sun => {
            r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>"#
        }
        Icon::Moon => r#"<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z"/>"#,
        Icon::VolumeOn => {
            r#"<path d="M11 5 6 9H3v6h3l5 4Z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.8 5.8a9 9 0 0 1 0 12.4"/>"#
        }
        Icon::VolumeOff => r#"<path d="M11 5 6 9H3v6h3l5 4Z"/><path d="m16 9 6 6M22 9l-6 6"/>"#,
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
