//! Pages for PiNAS.

mod catalog;
mod control;
mod device_detail;
mod devices;
mod flash;
mod wizard;

pub use catalog::Catalog;
pub use device_detail::DeviceDetail;
pub use devices::Devices;
pub use flash::Flash;
pub use wizard::AddWizard;

use crate::ipc;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{ConnectionState, EndpointKind, ErrorInfo};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub type Loaded<T> = RwSignal<Option<Result<T, ErrorInfo>>>;

/// Fire a backend call once and expose the result as a signal.
pub fn fetch<T, A>(cmd: &'static str, args: A) -> Loaded<T>
where
    T: DeserializeOwned + Send + Sync + 'static,
    A: Serialize + 'static,
{
    let s: Loaded<T> = RwSignal::new(None);
    spawn_local(async move {
        let r = ipc::invoke::<A, T>(cmd, &args).await;
        s.set(Some(r));
    });
    s
}

/// Loading / error / content switch.
pub fn render<T, V>(s: Loaded<T>, f: impl Fn(T) -> V + Send + Sync + 'static) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
    V: IntoView + 'static,
{
    move || match s.get() {
        None => view! {
            <div class="skel-stack">
                <div class="skel skel-line" style="width:45%"></div>
                <div class="skel skel-line" style="width:80%"></div>
                <div class="skel skel-line" style="width:65%"></div>
            </div>
        }
        .into_any(),
        Some(Err(e)) => error_banner(e).into_any(),
        Some(Ok(v)) => f(v).into_any(),
    }
}

pub fn error_banner(e: ErrorInfo) -> impl IntoView {
    view! {
        <div class="banner error">
            <b>{e.message}</b>
            {e.hint.map(|h| view! { <div class="muted" style="margin-top:4px">{h}</div> })}
        </div>
    }
}

pub fn status_pill(state: &ConnectionState) -> (&'static str, String) {
    match state {
        ConnectionState::Connected { endpoint } => ("ok", endpoint.host.clone()),
        ConnectionState::Probing | ConnectionState::Authenticating | ConnectionState::Reconnecting => {
            ("info", "Connecting…".into())
        }
        ConnectionState::Degraded => ("warn", "Unstable".into()),
        ConnectionState::Unreachable => ("bad", "Offline".into()),
        ConnectionState::HostKeyMismatch { .. } => ("bad", "Key changed".into()),
        ConnectionState::AuthFailed => ("bad", "Auth failed".into()),
        ConnectionState::Idle => ("", "Idle".into()),
    }
}

pub fn endpoint_kind_label(kind: EndpointKind) -> &'static str {
    match kind {
        EndpointKind::Usb => "USB",
        EndpointKind::Lan => "LAN",
        EndpointKind::Ap => "AP",
        EndpointKind::Remote => "Remote",
    }
}
