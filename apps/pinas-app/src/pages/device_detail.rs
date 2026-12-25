use super::control::{
    AgentTab, DashboardTab, DeviceRecipesTab, FilesTab, LogsTab, NetworkTab, PackagesTab, ServicesTab,
    StorageTab, SystemTab,
};
use super::{error_banner, render, status_pill};
use crate::app::Route;
use crate::icons::{Ico, Icon};
use crate::ipc;
use crate::sound::{self, Sfx};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    AuditEntry, ConnectionState, DeviceId, DeviceInventory, DeviceSummary, ErrorInfo, PairingExport,
};
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Dashboard,
    Network,
    Storage,
    Agent,
    Services,
    Packages,
    Files,
    Logs,
    System,
    Terminal,
    Recipes,
    Activity,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditArgs {
    device_id: Option<DeviceId>,
    limit: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportPairArgs {
    device_id: DeviceId,
    ttl_secs: Option<u64>,
}

#[component]
pub fn DeviceDetail(device_id: DeviceId, route: RwSignal<Route>) -> impl IntoView {
    let tab = RwSignal::new(Tab::Dashboard);
    let device: RwSignal<Option<Result<DeviceSummary, ErrorInfo>>> = RwSignal::new(None);
    let inventory: RwSignal<Option<Result<DeviceInventory, ErrorInfo>>> = RwSignal::new(None);
    let audits: RwSignal<Option<Result<Vec<AuditEntry>, ErrorInfo>>> = RwSignal::new(None);
    let log_unit_filter = RwSignal::new(String::new());
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy = RwSignal::new(false);
    let pair_data: RwSignal<Option<PairingExport>> = RwSignal::new(None);
    let pairing_busy = RwSignal::new(false);

    let load_device = move || {
        spawn_local(async move {
            let list: Result<Vec<DeviceSummary>, ErrorInfo> =
                ipc::invoke("list_devices", &ipc::NoArgs {}).await;
            match list {
                Ok(v) => {
                    if let Some(found) = v.into_iter().find(|d| d.id == device_id) {
                        device.set(Some(Ok(found)));
                    } else {
                        route.set(Route::Devices);
                    }
                }
                Err(e) => device.set(Some(Err(e))),
            }
        });
    };

    let load_inventory = move || {
        inventory.set(None);
        spawn_local(async move {
            let res: Result<DeviceInventory, ErrorInfo> =
                ipc::invoke("get_inventory", &DeviceIdArgs { device_id }).await;
            inventory.set(Some(res));
            load_device();
        });
    };

    let load_audits = move || {
        audits.set(None);
        spawn_local(async move {
            let res: Result<Vec<AuditEntry>, ErrorInfo> =
                ipc::invoke("list_audit", &AuditArgs { device_id: Some(device_id), limit: Some(50) }).await;
            audits.set(Some(res));
        });
    };

    load_device();
    load_inventory();
    load_audits();

    // Unmount xterm.js cleanly whenever leaving the Terminal tab or closing DeviceDetail
    Effect::new(move |_| {
        if tab.get() != Tab::Terminal {
            spawn_local(async {
                let _ = ipc::term_unmount().await;
            });
        }
    });
    on_cleanup(|| {
        spawn_local(async {
            let _ = ipc::term_unmount().await;
        });
    });

    view! {
        <div class="page-head">
            <div>
                <button class="btn ghost" style="margin-bottom:8px" on:click=move |_| route.set(Route::Devices)>
                    <Ico icon=Icon::ArrowLeft size=14 />
                    <span>"Devices"</span>
                </button>
                {move || match device.get() {
                    Some(Ok(d)) => {
                        let (cls, label) = status_pill(&d.state);
                        view! {
                            <div class="row">
                                <h1 style="margin:0">{d.name}</h1>
                                <span class=format!("pill {cls}")>{label}</span>
                            </div>
                            <p class="muted">{format!("{} · {}@{}", d.board_name.unwrap_or_else(|| "Raspberry Pi".into()), d.username, d.hostname)}</p>
                        }.into_any()
                    }
                    _ => view! { <h1>"Device"</h1> }.into_any(),
                }}
            </div>
            <div class="row">
                <button
                    class="btn ghost"
                    disabled=move || pairing_busy.get()
                    on:click=move |_| {
                        if pair_data.get().is_some() {
                            pair_data.set(None);
                            return;
                        }
                        action_err.set(None);
                        pairing_busy.set(true);
                        spawn_local(async move {
                            match ipc::invoke::<_, PairingExport>(
                                "export_pairing",
                                &ExportPairArgs { device_id, ttl_secs: Some(300) },
                            )
                            .await
                            {
                                Ok(exp) => {
                                    sound::play(Sfx::Notify);
                                    pair_data.set(Some(exp));
                                }
                                Err(e) => {
                                    sound::play(Sfx::Error);
                                    action_err.set(Some(e));
                                }
                            }
                            pairing_busy.set(false);
                        });
                    }
                >{move || if pairing_busy.get() { "Pairing…" } else { "Pair" }}</button>
                <button class="icon-btn" title="Refresh" aria-label="Refresh" on:click=move |_| load_inventory()>
                    <Ico icon=Icon::Refresh size=15 />
                </button>
                {move || {
                    let is_conn = matches!(device.get(), Some(Ok(ref d)) if matches!(d.state, ConnectionState::Connected { .. }));
                    if is_conn {
                        view! {
                            <button class="btn ghost" disabled=move || busy.get() on:click=move |_| {
                                busy.set(true);
                                action_err.set(None);
                                spawn_local(async move {
                                    if let Err(e) = ipc::invoke::<_, DeviceSummary>("disconnect_device", &DeviceIdArgs { device_id }).await {
                                        action_err.set(Some(e));
                                    }
                                    busy.set(false);
                                    load_device();
                                });
                            }>"Disconnect"</button>
                        }.into_any()
                    } else {
                        view! {
                            <button class="btn" disabled=move || busy.get() on:click=move |_| {
                                busy.set(true);
                                action_err.set(None);
                                spawn_local(async move {
                                    if let Err(e) = ipc::invoke::<_, DeviceSummary>("connect_device", &DeviceIdArgs { device_id }).await {
                                        action_err.set(Some(e));
                                    }
                                    busy.set(false);
                                    load_device();
                                });
                            }>"Connect"</button>
                        }.into_any()
                    }
                }}
            </div>
        </div>

        <div class="tabs" role="tablist" aria-label="Device sections">
            {[
                (Tab::Dashboard, "Dashboard"),
                (Tab::Network, "Network"),
                (Tab::Storage, "Storage"),
                (Tab::Agent, "Agent"),
                (Tab::Services, "Services"),
                (Tab::Packages, "Packages"),
                (Tab::Files, "Files"),
                (Tab::Logs, "Logs"),
                (Tab::System, "System"),
                (Tab::Terminal, "Terminal"),
                (Tab::Recipes, "Recipes"),
                (Tab::Activity, "Activity"),
            ]
                .into_iter()
                .map(|(t, label)| view! {
                    <button
                        role="tab"
                        aria-selected=move || if tab.get() == t { "true" } else { "false" }
                        class:active=move || tab.get() == t
                        on:click=move |_| {
                            if tab.get_untracked() != t {
                                sound::play(Sfx::Tap);
                            }
                            tab.set(t);
                            if t == Tab::Activity { load_audits(); }
                        }
                    >{label}</button>
                })
                .collect_view()}
        </div>

        {move || action_err.get().map(error_banner)}

        {move || pair_data.get().map(|exp| view! {
            <div class="card stack" style="margin-bottom:16px">
                <div class="row between">
                    <h3>{format!("Pair · {}", exp.device_name)}</h3>
                    <button class="btn ghost key-btn" on:click=move |_| pair_data.set(None)>"Close"</button>
                </div>
                <div class="qr-box-lg" inner_html=exp.qr_svg></div>
                <div class="pin-display">{exp.pin}</div>
                <input readonly=true prop:value=exp.token style="font-family:var(--mono);font-size:12px" />
                <div class="sub" style="text-align:center">{format!("Expires in {} min", exp.expires_in_secs / 60)}</div>
            </div>
        })}

        {move || match tab.get() {
            Tab::Dashboard => {
                let on_refresh = Callback::new(move |()| load_device());
                view! {
                    <DashboardTab
                        device_id=device_id
                        device=device
                        inventory=inventory
                        on_refresh_device=on_refresh
                    />
                }.into_any()
            }

            Tab::Network => view! { <NetworkTab device_id=device_id /> }.into_any(),

            Tab::Storage => view! { <StorageTab device_id=device_id /> }.into_any(),

            Tab::Agent => {
                let on_term = Callback::new(move |()| tab.set(Tab::Terminal));
                view! { <AgentTab device_id=device_id on_open_terminal=on_term /> }.into_any()
            }

            Tab::Services => {
                let on_open_logs = Callback::new(move |unit: String| {
                    log_unit_filter.set(unit);
                    tab.set(Tab::Logs);
                });
                view! { <ServicesTab device_id=device_id on_open_logs=on_open_logs /> }.into_any()
            }

            Tab::Packages => view! { <PackagesTab device_id=device_id /> }.into_any(),

            Tab::Files => {
                let home = device
                    .get_untracked()
                    .and_then(Result::ok)
                    .map(|d| if d.username == "root" { "/root".into() } else if !d.username.is_empty() { format!("/home/{}", d.username) } else { ".".into() })
                    .unwrap_or_else(|| ".".into());
                view! { <FilesTab device_id=device_id default_home=home /> }.into_any()
            }

            Tab::Logs => view! { <LogsTab device_id=device_id unit_filter=log_unit_filter /> }.into_any(),

            Tab::System => view! { <SystemTab device_id=device_id /> }.into_any(),

            Tab::Terminal => view! { <TerminalPane device_id=device_id /> }.into_any(),

            Tab::Recipes => {
                let d = device.get_untracked().and_then(Result::ok);
                let b = d.as_ref().and_then(|x| x.board_id.clone());
                let host = d.map(|x| x.hostname).unwrap_or_else(|| "pi".into());
                view! { <DeviceRecipesTab device_id=device_id board_id=b hostname=host /> }.into_any()
            }

            Tab::Activity => view! {
                <div class="card stack">
                    <div class="row between">
                        <h3>"Activity"</h3>
                        <button class="icon-btn" title="Refresh" aria-label="Refresh" on:click=move |_| load_audits()>
                            <Ico icon=Icon::Refresh size=15 />
                        </button>
                    </div>
                    {render(audits, |entries| {
                        if entries.is_empty() {
                            view! { <p class="muted">"No activity recorded yet."</p> }.into_any()
                        } else {
                            view! {
                                <div class="table-wrap">
                                    <table>
                                        <thead><tr><th>"Time"</th><th>"Action"</th><th>"Command"</th><th>"Exit"</th></tr></thead>
                                        <tbody>
                                            {entries.into_iter().map(|a| view! {
                                                <tr>
                                                    <td class="muted">{a.created_at}</td>
                                                    <td><span class="chip">{a.action}</span></td>
                                                    <td><code>{a.command}</code></td>
                                                    <td>{a.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "-".into())}</td>
                                                </tr>
                                            }).collect_view()}
                                        </tbody>
                                    </table>
                                </div>
                            }.into_any()
                        }
                    })}
                </div>
            }.into_any(),
        }}
    }
}

#[component]
fn TerminalPane(device_id: DeviceId) -> impl IntoView {
    Effect::new(move |_| {
        let id_str = device_id.0.to_string();
        spawn_local(async move {
            let _ = ipc::term_mount("pinas-xterm", &id_str).await;
        });
    });

    view! {
        <div class="card stack" style="padding:12px">
            <div class="row between">
                <div class="term-keys">
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x03")>"Ctrl+C"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x04")>"Ctrl+D"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\t")>"Tab"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x1b")>"Esc"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x1b[A")>"↑"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x1b[B")>"↓"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x1b[D")>"←"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x1b[C")>"→"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("|")>"|"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("/")>"/"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("~")>"~"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("clear\n")>"Clear"</button>
                </div>
                <button class="btn ghost key-btn" on:click=move |_| {
                    let id_str = device_id.0.to_string();
                    spawn_local(async move {
                        let _ = ipc::term_mount("pinas-xterm", &id_str).await;
                    });
                }>
                    <Ico icon=Icon::Refresh size=13 />
                    <span>"Reconnect"</span>
                </button>
            </div>
            <div id="pinas-xterm" class="term-box"></div>
        </div>
    }
}
