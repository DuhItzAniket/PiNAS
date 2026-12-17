//! Pages for the Phase 0 shell: Devices (demo data), Recipes, Boards, About.

use crate::ipc::{self, NoArgs};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    AppInfo, BoardSummary, Capability, CompatLevel, ConnectionState, DeviceSummary, EndpointKind, ErrorInfo,
    RecipeSummary, Support,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

type Loaded<T> = RwSignal<Option<Result<T, ErrorInfo>>>;

/// Fire a backend call once and expose the result as a signal.
fn fetch<T, A>(cmd: &'static str, args: A) -> Loaded<T>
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
fn render<T, V>(s: Loaded<T>, f: impl Fn(T) -> V + Send + Sync + 'static) -> impl IntoView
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

fn error_banner(e: ErrorInfo) -> impl IntoView {
    view! {
        <div class="banner error">
            <b>{e.message}</b>
            {e.hint.map(|h| view! { <div class="muted">{h}</div> })}
        </div>
    }
}

fn page_head(title: &'static str, subtitle: &'static str) -> impl IntoView {
    view! {
        <div>
            <h1>{title}</h1>
            <p>{subtitle}</p>
        </div>
    }
}

// ───────────────────────────── Devices ─────────────────────────────

#[component]
pub fn Devices() -> impl IntoView {
    let devices: Loaded<Vec<DeviceSummary>> = fetch("list_devices", NoArgs {});
    view! {
        <div class="page-head">
            {page_head("Devices", "Your Raspberry Pi boards and every way to reach them.")}
            <button class="btn" disabled=true title="Arrives in Phase 1">"＋ Add device"</button>
        </div>
        {render(devices, |list| {
            let demo = list.iter().any(|d| d.demo);
            view! {
                {demo.then(|| view! {
                    <div class="banner">
                        "Demo data. Adding and connecting to real devices arrives in "
                        <b>"Phase 1: Connect"</b>"."
                    </div>
                })}
                <div class="grid">{list.into_iter().map(device_card).collect_view()}</div>
            }
        })}
    }
}

fn device_card(d: DeviceSummary) -> impl IntoView {
    let (cls, label) = match &d.state {
        ConnectionState::Connected { .. } => ("ok", "Connected"),
        ConnectionState::Probing | ConnectionState::Authenticating | ConnectionState::Reconnecting => {
            ("info", "Connecting…")
        }
        ConnectionState::Degraded => ("warn", "Unstable"),
        ConnectionState::Unreachable => ("bad", "Unreachable"),
        ConnectionState::HostKeyMismatch { .. } => ("bad", "Host key changed"),
        ConnectionState::AuthFailed => ("bad", "Login failed"),
        ConnectionState::Idle => ("", "Not connected"),
    };
    view! {
        <div class="card stack">
            <div class="row between">
                <div>
                    <h3>{d.name}</h3>
                    <div class="sub">{d.board_name.unwrap_or_else(|| "Unknown board".into())}</div>
                </div>
                <span class=format!("pill {cls}")>{label}</span>
            </div>
            <dl class="kv">
                <dt>"Hostname"</dt>
                <dd>{d.hostname}</dd>
                <dt>"OS"</dt>
                <dd>{d.os.unwrap_or_else(|| "-".into())}</dd>
            </dl>
            <div class="row">
                {d.endpoints
                    .into_iter()
                    .map(|e| {
                        let kind = match e.kind {
                            EndpointKind::Usb => "USB",
                            EndpointKind::Lan => "Wi-Fi/LAN",
                            EndpointKind::Ap => "Hotspot",
                            EndpointKind::Remote => "Remote",
                        };
                        view! { <span class="chip"><b>{kind}</b>{e.host}</span> }
                    })
                    .collect_view()}
            </div>
        </div>
    }
}

// ───────────────────────────── Recipes ─────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListRecipesArgs {
    board_id: Option<String>,
}

#[component]
pub fn Recipes() -> impl IntoView {
    let boards: Loaded<Vec<BoardSummary>> = fetch("list_boards", NoArgs {});
    let board = RwSignal::new(Some("pi-zero-2-w".to_string()));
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

fn recipe_card(r: RecipeSummary) -> impl IntoView {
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
                <div class="sub">"Phase 0 · Foundations: you are here"</div>
                <div>
                    "Next: add real devices, secure SSH keys, discovery over USB / Wi-Fi / hotspot, and a built-in terminal."
                </div>
                <div class="chip">"github.com/DuhItzAniket/PiNAS"</div>
            </div>
        </div>
    }
}
