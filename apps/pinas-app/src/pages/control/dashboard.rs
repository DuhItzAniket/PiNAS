use super::{format_bytes, format_uptime, sleep_ms, sparkline_svg};
use crate::icons::{Ico, Icon};
use crate::ipc;
use crate::pages::{endpoint_kind_label, error_banner, render};
use crate::sound::{self, Sfx};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    ConnectionState, DeviceId, DeviceInventory, DeviceSummary, EndpointKind, ErrorInfo, PowerAction,
    TelemetrySnapshot,
};
use serde::Serialize;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;

const MAX_SAMPLES: usize = 30;

fn is_document_hidden() -> bool {
    web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PowerArgs {
    device_id: DeviceId,
    action: PowerAction,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WaitReconnectArgs {
    device_id: DeviceId,
    timeout_secs: Option<u64>,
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
pub fn DashboardTab(
    device_id: DeviceId,
    device: RwSignal<Option<Result<DeviceSummary, ErrorInfo>>>,
    inventory: RwSignal<Option<Result<DeviceInventory, ErrorInfo>>>,
    on_refresh_device: Callback<()>,
) -> impl IntoView {
    let telemetry: RwSignal<Option<Result<TelemetrySnapshot, ErrorInfo>>> = RwSignal::new(None);
    let cpu_hist: RwSignal<Vec<f32>> = RwSignal::new(Vec::new());
    let temp_hist: RwSignal<Vec<f32>> = RwSignal::new(Vec::new());
    let auto_refresh = RwSignal::new(true);
    let alive = RwSignal::new(true);
    let sampling = RwSignal::new(false);

    // Power action UI state
    let confirm_power: RwSignal<Option<PowerAction>> = RwSignal::new(None);
    let power_status: RwSignal<Option<String>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);

    // Add-endpoint inline form
    let new_ep_host = RwSignal::new(String::new());
    let new_ep_kind = RwSignal::new(EndpointKind::Usb);
    let new_ep_prio = RwSignal::new("10".to_string());

    let sample_once = move || {
        if sampling.get_untracked() {
            return;
        }
        sampling.set(true);
        spawn_local(async move {
            let res: Result<TelemetrySnapshot, ErrorInfo> =
                ipc::invoke("get_telemetry", &DeviceIdArgs { device_id }).await;
            if let Ok(ref t) = res {
                cpu_hist.update(|h| {
                    h.push(t.cpu_pct);
                    if h.len() > MAX_SAMPLES {
                        h.remove(0);
                    }
                });
                if let Some(temp) = t.temp_c {
                    temp_hist.update(|h| {
                        h.push(temp);
                        if h.len() > MAX_SAMPLES {
                            h.remove(0);
                        }
                    });
                }
                let is_connected = matches!(
                    device.get_untracked(),
                    Some(Ok(ref d)) if matches!(d.state, ConnectionState::Connected { .. })
                );
                if !is_connected {
                    on_refresh_device.run(());
                }
            }
            telemetry.set(Some(res));
            sampling.set(false);
        });
    };

    // Initial sample + 3-second polling loop paused when leaving tab or backgrounded.
    sample_once();
    spawn_local(async move {
        while alive.get_untracked() {
            sleep_ms(3000).await;
            if !alive.get_untracked() {
                break;
            }
            if auto_refresh.get_untracked() && !is_document_hidden() {
                sample_once();
            }
        }
    });

    // Resume telemetry immediately when returning from background.
    let vis_cb = Closure::<dyn FnMut()>::new(move || {
        if alive.get_untracked() && auto_refresh.get_untracked() && !is_document_hidden() {
            sample_once();
        }
    });
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        let _ = doc.add_event_listener_with_callback("visibilitychange", vis_cb.as_ref().unchecked_ref());
    }
    let vis_cb = StoredValue::new_local(vis_cb);
    on_cleanup(move || {
        alive.set(false);
        vis_cb.with_value(|cb| {
            if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                let _ =
                    doc.remove_event_listener_with_callback("visibilitychange", cb.as_ref().unchecked_ref());
            }
        });
    });

    let run_power = move |action: PowerAction| {
        confirm_power.set(None);
        action_err.set(None);
        auto_refresh.set(false);
        let label = match action {
            PowerAction::Reboot => "Rebooting Pi — waiting for reconnect…",
            PowerAction::Shutdown => {
                "Shutdown scheduled. Wait for the green LED to stop blinking before unplugging."
            }
        };
        power_status.set(Some(label.into()));
        spawn_local(async move {
            match ipc::invoke::<_, ()>("power_action", &PowerArgs { device_id, action }).await {
                Ok(()) => {
                    on_refresh_device.run(());
                    if action == PowerAction::Reboot {
                        sleep_ms(6000).await;
                        match ipc::invoke::<_, DeviceSummary>(
                            "wait_for_reconnect",
                            &WaitReconnectArgs { device_id, timeout_secs: Some(90) },
                        )
                        .await
                        {
                            Ok(dev) => {
                                device.set(Some(Ok(dev)));
                                power_status.set(Some("Pi is back online!".into()));
                                auto_refresh.set(true);
                                sample_once();
                            }
                            Err(e) => {
                                power_status.set(None);
                                action_err.set(Some(e));
                            }
                        }
                    }
                }
                Err(e) => {
                    power_status.set(None);
                    action_err.set(Some(e));
                }
            }
        });
    };

    view! {
        <div class="stack">
            <div class="row between">
                <div class="row">
                    <label class="row" style="cursor:pointer">
                        <input
                            type="checkbox"
                            prop:checked=move || auto_refresh.get()
                            on:change=move |ev| auto_refresh.set(event_target_checked(&ev))
                        />
                        <span>"Live · 3s"</span>
                    </label>
                    <button class="btn ghost key-btn" on:click=move |_| sample_once()>
                        <Ico icon=Icon::Refresh size=13 />
                        <span>"Sample"</span>
                    </button>
                </div>
                <div class="row">
                    <button class="btn ghost" on:click=move |_| confirm_power.set(Some(PowerAction::Reboot))>
                        "Reboot"
                    </button>
                    <button class="btn ghost danger" on:click=move |_| confirm_power.set(Some(PowerAction::Shutdown))>
                        "Shut down"
                    </button>
                </div>
            </div>

            {move || confirm_power.get().map(|act| {
                let text = match act {
                    PowerAction::Reboot => "Reboot this Raspberry Pi now? PiNAS will automatically wait for it to reconnect.",
                    PowerAction::Shutdown => "Safely shut down this Raspberry Pi now? You will need to replug power to turn it back on.",
                };
                view! {
                    <div class="banner warn-banner row between">
                        <span>{text}</span>
                        <div class="row">
                            <button class="btn ghost" on:click=move |_| confirm_power.set(None)>"Cancel"</button>
                            <button class="btn" on:click=move |_| run_power(act)>"Confirm"</button>
                        </div>
                    </div>
                }
            })}

            {move || power_status.get().map(|msg| view! {
                <div class="banner"><b>{msg}</b></div>
            })}

            {move || action_err.get().map(error_banner)}

            {move || match telemetry.get() {
                None => view! {
                    <div class="metrics-grid">
                        <div class="card skel-card"><div class="skel skel-line" style="width:45%"></div><div class="skel skel-block"></div></div>
                        <div class="card skel-card"><div class="skel skel-line" style="width:55%"></div><div class="skel skel-block"></div></div>
                        <div class="card skel-card"><div class="skel skel-line" style="width:40%"></div><div class="skel skel-line" style="width:100%"></div></div>
                        <div class="card skel-card"><div class="skel skel-line" style="width:50%"></div><div class="skel skel-line" style="width:70%"></div></div>
                    </div>
                }.into_any(),
                Some(Err(e)) => error_banner(e).into_any(),
                Some(Ok(t)) => {
                    let ram_pct = if t.ram_total_mb > 0 {
                        (t.ram_used_mb as f32 / t.ram_total_mb as f32 * 100.0).clamp(0.0, 100.0)
                    } else { 0.0 };
                    let swap_pct = if t.swap_total_mb > 0 {
                        (t.swap_used_mb as f32 / t.swap_total_mb as f32 * 100.0).clamp(0.0, 100.0)
                    } else { 0.0 };
                    let temp_cls = match t.temp_c {
                        Some(c) if c >= 75.0 => "bad",
                        Some(c) if c >= 65.0 => "warn",
                        _ => "ok",
                    };
                    let warnings = t.throttle_flags.warnings.clone();
                    let cpu_svg = sparkline_svg(&cpu_hist.get(), 0.0, 100.0, "var(--brand)");
                    let temp_svg = sparkline_svg(&temp_hist.get(), 25.0, 85.0, "var(--info)");

                    view! {
                        <div class="stack">
                            {(!warnings.is_empty()).then(|| view! {
                                <div class="banner error">
                                    <b>"Power / Thermal warning"</b>
                                    <ul class="reasons">
                                        {warnings.into_iter().map(|w| view! { <li>{w}</li> }).collect_view()}
                                    </ul>
                                </div>
                            })}

                            <div class="metrics-grid">
                                <div class="card stack metric-card">
                                    <div class="row between">
                                        <span class="sub">"CPU Usage"</span>
                                        <span class="metric-val">{format!("{:.1}%", t.cpu_pct)}</span>
                                    </div>
                                    <div class="spark-wrap" inner_html=cpu_svg></div>
                                    <div class="sub">{format!("Load {:.2} · {:.2} · {:.2}", t.load_1m, t.load_5m, t.load_15m)}</div>
                                </div>

                                <div class="card stack metric-card">
                                    <div class="row between">
                                        <span class="sub">"SoC Temperature"</span>
                                        <span class=format!("pill {temp_cls} plain")>
                                            {t.temp_c.map(|c| format!("{c:.1} °C")).unwrap_or_else(|| "n/a".into())}
                                        </span>
                                    </div>
                                    <div class="spark-wrap" inner_html=temp_svg></div>
                                    <div class="sub">
                                        {if t.throttled_raw == Some(0) {
                                            "Healthy".to_owned()
                                        } else {
                                            t.throttled_raw.map(|r| format!("0x{r:x}")).unwrap_or_else(|| "n/a".into())
                                        }}
                                    </div>
                                </div>

                                <div class="card stack metric-card">
                                    <div class="row between">
                                        <span class="sub">"Memory"</span>
                                        <span class="metric-val">{format!("{} / {} MiB", t.ram_used_mb, t.ram_total_mb)}</span>
                                    </div>
                                    <div class="bar"><div class="bar-fill" style=format!("width:{ram_pct:.0}%")></div></div>
                                    <div class="sub">{format!("Swap: {} / {} MiB ({swap_pct:.0}%)", t.swap_used_mb, t.swap_total_mb)}</div>
                                </div>

                                <div class="card stack metric-card">
                                    <div class="row between">
                                        <span class="sub">"Uptime & Network"</span>
                                        <span class="metric-val">{format_uptime(t.uptime_secs)}</span>
                                    </div>
                                    <div class="chip"><b>"RX"</b>{format_bytes(t.net_rx_bytes)}</div>
                                    <div class="chip"><b>"TX"</b>{format_bytes(t.net_tx_bytes)}</div>
                                </div>
                            </div>

                            {(!t.disks.is_empty()).then(|| view! {
                                <div class="card stack">
                                    <h3>"Storage"</h3>
                                    <div class="stack">
                                        {t.disks.into_iter().map(|d| view! {
                                            <div>
                                                <div class="row between" style="margin-bottom:4px">
                                                    <span><b>{d.mount}</b>" "<code>{d.filesystem}</code></span>
                                                    <span class="sub">{format!("{:.1} / {:.1} GiB ({}%)", d.used_gb, d.total_gb, d.used_pct)}</span>
                                                </div>
                                                <div class="bar"><div class="bar-fill" style=format!("width:{}%", d.used_pct)></div></div>
                                            </div>
                                        }).collect_view()}
                                    </div>
                                </div>
                            })}
                        </div>
                    }.into_any()
                }
            }}

            <details class="card">
                <summary style="cursor:pointer;font-weight:600">"Inventory & Endpoints"</summary>
                <div class="stack" style="margin-top:14px">
                    {render(inventory, |inv| {
                        view! {
                            <div class="grid">
                                <dl class="kv">
                                    <dt>"Model"</dt><dd>{inv.model.unwrap_or_else(|| "-".into())}</dd>
                                    <dt>"OS"</dt><dd>{inv.os_pretty.unwrap_or_else(|| "-".into())}</dd>
                                    <dt>"Kernel"</dt><dd>{inv.kernel}</dd>
                                    <dt>"Arch"</dt><dd>{inv.arch.map(|a| a.as_str().to_owned()).unwrap_or_else(|| "-".into())}</dd>
                                </dl>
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

                    <div class="stack">
                        <h3>"Endpoints"</h3>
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
                                            sound::play(Sfx::Success);
                                            device.set(Some(Ok(updated)));
                                            new_ep_host.set(String::new());
                                        }
                                        Err(e) => {
                                            sound::play(Sfx::Error);
                                            action_err.set(Some(e));
                                        }
                                    }
                                });
                            }>
                                <Ico icon=Icon::Plus size=14 />
                                <span>"Add endpoint"</span>
                            </button>
                        </div>
                    </div>
                </div>
            </details>
        </div>
    }
}
