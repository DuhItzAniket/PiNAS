//! Phase 2 Control tabs for an active Raspberry Pi device.

mod agent;
mod dashboard;
mod files;
mod logs;
mod network;
mod packages;
mod recipes;
mod services;
mod storage;
mod system;

pub use agent::AgentTab;
pub use dashboard::DashboardTab;
pub use files::FilesTab;
pub use logs::LogsTab;
pub use network::NetworkTab;
pub use packages::PackagesTab;
pub use recipes::DeviceRecipesTab;
pub use services::ServicesTab;
pub use storage::StorageTab;
pub use system::SystemTab;

/// Sleep for `ms` milliseconds on `wasm32` using `window.setTimeout`.
pub async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        if let Some(win) = web_sys::window() {
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// Format bytes in human-readable IEC/SI units.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GiB", b / GB)
    } else if b >= MB {
        format!("{:.1} MiB", b / MB)
    } else if b >= KB {
        format!("{:.1} KiB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Format seconds as `Xd Xh Xm Xs`.
pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hrs = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hrs}h {mins}m")
    } else if hrs > 0 {
        format!("{hrs}h {mins}m")
    } else {
        format!("{mins}m {}s", secs % 60)
    }
}

/// Inline SVG sparkline over `values` mapped to `[min_v, max_v]`.
pub fn sparkline_svg(values: &[f32], min_v: f32, max_v: f32, stroke: &str) -> String {
    let w = 220.0_f32;
    let h = 44.0_f32;
    if values.is_empty() {
        return String::new();
    }
    let span = (max_v - min_v).max(1.0);
    let n = values.len();
    let step = if n > 1 { w / (n - 1) as f32 } else { 0.0 };
    let pts: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = i as f32 * step;
            let norm = ((*v - min_v) / span).clamp(0.0, 1.0);
            let y = h - 4.0 - norm * (h - 8.0);
            format!("{x:.1},{y:.1}")
        })
        .collect();
    let path_pts = pts.join(" ");
    format!(
        "<svg class=\"sparkline\" viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"none\"><polyline fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\" stroke-linejoin=\"round\" stroke-linecap=\"round\" points=\"{path_pts}\" /></svg>"
    )
}
