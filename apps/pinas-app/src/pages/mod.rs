//! Pages for PiNAS (Phase 2: Control + Pluggable AI Agents).

mod agents;
mod control;
mod device_detail;
mod devices;
mod wizard;

pub use agents::Agents;
pub use device_detail::DeviceDetail;
pub use devices::Devices;
pub use wizard::AddWizard;

use crate::ipc::{self, NoArgs};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    AppInfo, BoardSummary, Capability, CompatLevel, ConnectionState, EndpointKind, ErrorInfo, RecipeSummary,
    Support,
};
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
        None => view! { <p class="muted">"Loading…"</p> }.into_any(),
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

pub fn page_head(title: &'static str, subtitle: &'static str) -> impl IntoView {
    view! {
        <div>
            <h1>{title}</h1>
            <p>{subtitle}</p>
        </div>
    }
}

pub fn status_pill(state: &ConnectionState) -> (&'static str, String) {
    match state {
        ConnectionState::Connected { endpoint } => ("ok", format!("Connected ({})", endpoint.host)),
        ConnectionState::Probing | ConnectionState::Authenticating | ConnectionState::Reconnecting => {
            ("info", "Connecting…".into())
        }
        ConnectionState::Degraded => ("warn", "Unstable".into()),
        ConnectionState::Unreachable => ("bad", "Unreachable".into()),
        ConnectionState::HostKeyMismatch { .. } => ("bad", "Host key changed".into()),
        ConnectionState::AuthFailed => ("bad", "Login failed".into()),
        ConnectionState::Idle => ("", "Not connected".into()),
    }
}

pub fn endpoint_kind_label(kind: EndpointKind) -> &'static str {
    match kind {
        EndpointKind::Usb => "USB",
        EndpointKind::Lan => "Wi-Fi/LAN",
        EndpointKind::Ap => "Hotspot",
        EndpointKind::Remote => "Remote",
    }
}

// ───────────────────────────── Recipes ─────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListRecipesArgs {
    board_id: Option<String>,
}

#[component]
pub fn Recipes(initial_board: Option<String>) -> impl IntoView {
    let boards: Loaded<Vec<BoardSummary>> = fetch("list_boards", NoArgs {});
    let board = RwSignal::new(initial_board.or_else(|| Some("pi-zero-2-w".to_string())));
    let recipes: Loaded<Vec<RecipeSummary>> = RwSignal::new(None);

    Effect::new(move |_| {
        let board_id = board.get();
        recipes.set(None);
        spawn_local(async move {
            let r = ipc::invoke("list_recipes", &ListRecipesArgs { board_id }).await;
            recipes.set(Some(r));
        });
    });

    view! {
        <div class="page-head">
            {page_head("Recipes", "One-click, reversible setups. Compatibility is checked for your board.")}
            {move || {
                boards.get().and_then(Result::ok).map(|list| {
                    let current = board.get_untracked().unwrap_or_default();
                    view! {
                        <select on:change=move |ev| {
                            let v = event_target_value(&ev);
                            board.set((!v.is_empty()).then_some(v));
                        }>
                            <option value="" selected=current.is_empty()>"Any board"</option>
                            {list
                                .into_iter()
                                .map(|b| {
                                    let sel = b.id == current;
                                    view! { <option value=b.id.clone() selected=sel>{b.name}</option> }
                                })
                                .collect_view()}
                        </select>
                    }
                })
            }}
        </div>
        {render(recipes, |list| {
            view! { <div class="grid">{list.into_iter().map(recipe_card).collect_view()}</div> }
        })}
    }
}

pub fn recipe_card(r: RecipeSummary) -> impl IntoView {
    let compat = r.compat.map(|c| match c {
        CompatLevel::Compatible => ("ok", "Compatible"),
        CompatLevel::Uncertain => ("warn", "Depends on device"),
        CompatLevel::Incompatible => ("bad", "Not supported"),
    });
    let reasons = r.reasons;
    view! {
        <div class="card stack">
            <div class="row between">
                <div>
                    <h3>{r.name}</h3>
                    <div class="sub">{format!("{} · v{} · {}", r.id, r.version, r.category)}</div>
                </div>
                {compat.map(|(cls, label)| view! { <span class=format!("pill {cls}")>{label}</span> })}
            </div>
            <div>{r.summary}</div>
            <div class="row">
                {r.reboot_required.then(|| view! { <span class="pill warn plain">"Reboot required"</span> })}
                {r.high_connection_risk.then(|| view! { <span class="pill info plain">"Auto-rollback protected"</span> })}
            </div>
            {(!reasons.is_empty()).then(|| view! {
                <ul class="reasons">{reasons.into_iter().map(|w| view! { <li>{w}</li> }).collect_view()}</ul>
            })}
            <div class="row">
                <button class="btn ghost" disabled=true title="Recipe execution arrives in Phase 3">"Set up…"</button>
            </div>
        </div>
    }
}

// ───────────────────────────── Boards ─────────────────────────────

#[component]
pub fn Boards() -> impl IntoView {
    let boards: Loaded<Vec<BoardSummary>> = fetch("list_boards", NoArgs {});
    view! {
        <div class="page-head">
            {page_head("Boards", "What each Raspberry Pi model can do. PiNAS only offers what your board supports.")}
        </div>
        {render(boards, |list| {
            view! {
                <div class="card table-wrap">
                    <table>
                        <thead>
                            <tr>
                                <th>"Board"</th>
                                <th>"Arch"</th>
                                <th>"RAM"</th>
                                <th>"USB cable"</th>
                                <th>"Wi-Fi"</th>
                                <th>"Wi-Fi + hotspot"</th>
                                <th>"Ethernet"</th>
                                <th>"NVMe"</th>
                                <th>"Verified"</th>
                            </tr>
                        </thead>
                        <tbody>{list.into_iter().map(board_row).collect_view()}</tbody>
                    </table>
                </div>
            }
        })}
    }
}

fn board_row(b: BoardSummary) -> impl IntoView {
    let cell = move |c: Capability| {
        let s = b.capabilities.iter().find(|x| x.capability == c).map(|x| x.support).unwrap_or(Support::No);
        match s {
            Support::Yes => view! { <td class="yes">"✓"</td> },
            Support::No => view! { <td class="no">"-"</td> },
            Support::Depends => view! { <td class="maybe">"depends"</td> },
        }
    };
    let arch = b.arch.iter().map(|a| a.as_str()).collect::<Vec<_>>().join(", ");
    let ram = b
        .ram_mb
        .iter()
        .map(|m| if *m >= 1024 { format!("{}G", m / 1024) } else { format!("{m}M") })
        .collect::<Vec<_>>()
        .join(" / ");
    view! {
        <tr>
            <td>
                <b>{b.name.clone()}</b>
                <div class="muted" style="font-size:12px">{b.id.clone()}</div>
            </td>
            <td>{arch}</td>
            <td>{ram}</td>
            {cell(Capability::UsbGadget)}
            {cell(Capability::Wifi)}
            {cell(Capability::WifiConcurrentAp)}
            {cell(Capability::Ethernet)}
            {cell(Capability::Nvme)}
            <td>{b.verified.then_some("🧪")}</td>
        </tr>
    }
}

// ───────────────────────────── About ─────────────────────────────

#[component]
pub fn About() -> impl IntoView {
    let info: Loaded<AppInfo> = fetch("app_info", NoArgs {});
    view! {
        <div class="page-head">{page_head("About PiNAS", "A friendly control center for Raspberry Pi.")}</div>
        <div class="grid">
            <div class="card stack">
                <h3>"This build"</h3>
                {render(info, |i| {
                    view! {
                        <dl class="kv">
                            <dt>"Version"</dt>
                            <dd>{i.version}</dd>
                            <dt>"Platform"</dt>
                            <dd>{i.platform}</dd>
                            <dt>"Architecture"</dt>
                            <dd>{i.arch}</dd>
                        </dl>
                    }
                })}
            </div>
            <div class="card stack">
                <h3>"Roadmap"</h3>
                <div class="sub">"Phases 2–4 · Control, Network/Recipes & Pluggable AI Agents"</div>
                <div>
                    "Live telemetry & throttling alerts, Network Center (USB/Wi-Fi/Hotspot QR), connection-safe recipe engine with 3-min auto-rollback, systemd services, apt packages, SFTP browser, journalctl logs, config.txt backups, and pluggable AI agents (ZeroClaw, Generic ACP, Ollama, OpenAI-compatible, Custom CLI)."
                </div>
                <div class="chip">"github.com/DuhItzAniket/PiNAS"</div>
            </div>
        </div>
    }
}
