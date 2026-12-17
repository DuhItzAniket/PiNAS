use super::{Recipes, endpoint_kind_label, error_banner, render, status_pill};
use crate::app::Route;
use crate::ipc;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    AuditEntry, ConnectionState, DeviceId, DeviceInventory, DeviceSummary, EndpointKind, ErrorInfo,
};
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Overview,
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
struct AddEndpointArgs {
    device_id: DeviceId,
    kind: EndpointKind,
    host: String,
    port: Option<u16>,
    priority: i32,
}

#[component]
pub fn DeviceDetail(device_id: DeviceId, route: RwSignal<Route>) -> impl IntoView {
    let tab = RwSignal::new(Tab::Overview);
    let device: RwSignal<Option<Result<DeviceSummary, ErrorInfo>>> = RwSignal::new(None);
    let inventory: RwSignal<Option<Result<DeviceInventory, ErrorInfo>>> = RwSignal::new(None);
    let audits: RwSignal<Option<Result<Vec<AuditEntry>, ErrorInfo>>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy = RwSignal::new(false);

    // Add-endpoint inline form
    let new_ep_host = RwSignal::new(String::new());
    let new_ep_kind = RwSignal::new(EndpointKind::Usb);
    let new_ep_prio = RwSignal::new("10".to_string());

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
                    "← Devices"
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
                <button class="btn ghost" on:click=move |_| load_inventory()>"↻ Refresh"</button>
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

        <div class="tabs">
            {[(Tab::Overview, "Overview"), (Tab::Terminal, "Terminal"), (Tab::Recipes, "Recipes"), (Tab::Activity, "Activity")]
                .into_iter()
                .map(|(t, label)| view! {
                    <button class:active=move || tab.get() == t on:click=move |_| {
                        tab.set(t);
                        if t == Tab::Activity { load_audits(); }
                    }>{label}</button>
                })
                .collect_view()}
        </div>

        {move || action_err.get().map(error_banner)}

        {move || match tab.get() {
            Tab::Overview => view! {
                <div class="stack">
                    {render(inventory, |inv| {
                        let used = (inv.disk_root_total_gb - inv.disk_root_avail_gb).max(0.0);
                        let pct = if inv.disk_root_total_gb > 0.0 {
                            ((used / inv.disk_root_total_gb) * 100.0).clamp(0.0, 100.0)
                        } else { 0.0 };
                        view! {
                            <div class="grid">
                                <div class="card stack">
                                    <h3>"System"</h3>
                                    <dl class="kv">
                                        <dt>"Model"</dt><dd>{inv.model.unwrap_or_else(|| "-".into())}</dd>
                                        <dt>"OS"</dt><dd>{inv.os_pretty.unwrap_or_else(|| "-".into())}</dd>
                                        <dt>"Kernel"</dt><dd>{inv.kernel}</dd>
                                        <dt>"Arch"</dt><dd>{inv.arch.map(|a| a.as_str().to_owned()).unwrap_or_else(|| "-".into())}</dd>
                                    </dl>
                                </div>
                                <div class="card stack">
                                    <h3>"Resources"</h3>
                                    <dl class="kv">
                                        <dt>"RAM"</dt><dd>{format!("{} MiB", inv.ram_total_mb)}</dd>
                                        <dt>"Root disk"</dt><dd>{format!("{:.1} / {:.1} GiB used", used, inv.disk_root_total_gb)}</dd>
                                    </dl>
                                    <div class="bar"><div class="bar-fill" style=format!("width:{pct:.0}%")></div></div>
                                </div>
                            </div>
                            <div class="card stack">
                                <h3>"Network interfaces on Pi"</h3>
                                <div class="table-wrap">
                                    <table>
                                        <thead><tr><th>"Interface"</th><th>"IPv4"</th><th>"State"</th></tr></thead>
                                        <tbody>
                                            {inv.interfaces.into_iter().map(|i| view! {
                                                <tr>
                                                    <td><code>{i.name}</code></td>
                                                    <td>{i.ipv4.unwrap_or_else(|| "-".into())}</td>
                                                    <td>{i.state}</td>
                                                </tr>
                                            }).collect_view()}
                                        </tbody>
                                    </table>
                                </div>
                            </div>
                        }
                    })}

                    <div class="card stack">
                        <h3>"Access endpoints (tried in priority order)"</h3>
                        {move || device.get().and_then(Result::ok).map(|d| view! {
                            <div class="row">
                                {d.endpoints.into_iter().map(|e| view! {
                                    <span class="chip"><b>{format!("[p{}] {}", e.priority, endpoint_kind_label(e.kind))}</b>{format!("{}:{}", e.host, e.port)}</span>
                                }).collect_view()}
                            </div>
                        })}
                        <div class="row">
                            <select on:change=move |ev| {
                                new_ep_kind.set(match event_target_value(&ev).as_str() {
                                    "usb" => EndpointKind::Usb,
                                    "ap" => EndpointKind::Ap,
                                    _ => EndpointKind::Lan,
                                });
                            }>
                                <option value="usb" selected=move || new_ep_kind.get() == EndpointKind::Usb>"USB Cable (e.g. 10.55.0.1)"</option>
                                <option value="lan" selected=move || new_ep_kind.get() == EndpointKind::Lan>"Wi-Fi / LAN"</option>
                                <option value="ap" selected=move || new_ep_kind.get() == EndpointKind::Ap>"Pi Hotspot (e.g. 192.168.4.1)"</option>
                            </select>
                            <input
                                placeholder="10.55.0.1"
                                prop:value=move || new_ep_host.get()
                                on:input=move |ev| new_ep_host.set(event_target_value(&ev))
                            />
                            <input
                                style="width:88px"
                                placeholder="Priority"
                                prop:value=move || new_ep_prio.get()
                                on:input=move |ev| new_ep_prio.set(event_target_value(&ev))
                            />
                            <button class="btn ghost" disabled=move || new_ep_host.get().trim().is_empty() on:click=move |_| {
                                action_err.set(None);
                                let args = AddEndpointArgs {
                                    device_id,
                                    kind: new_ep_kind.get(),
                                    host: new_ep_host.get(),
                                    port: Some(22),
                                    priority: new_ep_prio.get().parse::<i32>().unwrap_or(20),
                                };
                                spawn_local(async move {
                                    match ipc::invoke::<_, DeviceSummary>("add_device_endpoint", &args).await {
                                        Ok(updated) => {
                                            device.set(Some(Ok(updated)));
                                            new_ep_host.set(String::new());
                                        }
                                        Err(e) => action_err.set(Some(e)),
                                    }
                                });
                            }>"＋ Add endpoint"</button>
                        </div>
                    </div>
                </div>
            }.into_any(),

            Tab::Terminal => view! { <TerminalPane device_id=device_id /> }.into_any(),

            Tab::Recipes => {
                let b = device.get().and_then(Result::ok).and_then(|d| d.board_id);
                view! { <Recipes initial_board=b /> }.into_any()
            }

            Tab::Activity => view! {
                <div class="card stack">
                    <div class="row between">
                        <h3>"Activity log (secrets redacted)"</h3>
                        <button class="btn ghost" on:click=move |_| load_audits()>"↻ Refresh"</button>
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
                <div class="row">
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x03")>"Ctrl+C"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\t")>"Tab"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("\x1b")>"Esc"</button>
                    <button class="btn ghost key-btn" on:click=move |_| ipc::term_send_text("clear\n")>"Clear"</button>
                </div>
                <button class="btn ghost key-btn" on:click=move |_| {
                    let id_str = device_id.0.to_string();
                    spawn_local(async move {
                        let _ = ipc::term_mount("pinas-xterm", &id_str).await;
                    });
                }>"↻ Reconnect shell"</button>
            </div>
            <div id="pinas-xterm" class="term-box"></div>
        </div>
    }
}
