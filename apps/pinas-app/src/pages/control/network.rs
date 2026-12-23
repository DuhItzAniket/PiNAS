use crate::ipc;
use crate::pages::error_banner;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{DeviceId, ErrorInfo, NetworkOverview, RecipeRunOutcome, WifiNetwork};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WifiConnectArgs {
    device_id: DeviceId,
    ssid: String,
    password: Option<String>,
    hidden: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WifiForgetArgs {
    device_id: DeviceId,
    name: String,
}

#[component]
pub fn NetworkTab(device_id: DeviceId) -> impl IntoView {
    let overview: RwSignal<Option<Result<NetworkOverview, ErrorInfo>>> = RwSignal::new(None);
    let scan_results: RwSignal<Option<Result<Vec<WifiNetwork>, ErrorInfo>>> = RwSignal::new(None);
    let scanning = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let status_msg: RwSignal<Option<String>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);

    let connect_ssid = RwSignal::new(String::new());
    let connect_pw = RwSignal::new(String::new());
    let connect_hidden = RwSignal::new(false);

    let load = move || {
        overview.set(None);
        spawn_local(async move {
            let res: Result<NetworkOverview, ErrorInfo> =
                ipc::invoke("network_overview", &DeviceIdArgs { device_id }).await;
            overview.set(Some(res));
        });
    };

    let run_scan = move || {
        scanning.set(true);
        action_err.set(None);
        spawn_local(async move {
            let res: Result<Vec<WifiNetwork>, ErrorInfo> =
                ipc::invoke("wifi_scan", &DeviceIdArgs { device_id }).await;
            scan_results.set(Some(res));
            scanning.set(false);
        });
    };

    load();

    view! {
        <div class="stack">
            <div class="row between">
                <div>
                    <h3 style="margin:0">"Network Center"</h3>
                    <div class="sub">"USB cable gadget, Wi-Fi client networks, and concurrent hotspot with QR pairing."</div>
                </div>
                <button class="btn ghost" on:click=move |_| load()>"↻ Refresh"</button>
            </div>

            {move || status_msg.get().map(|m| view! { <div class="banner"><b>{m}</b></div> })}
            {move || action_err.get().map(error_banner)}

            {move || match overview.get() {
                None => view! { <div class="card"><p class="muted">"Inspecting network interfaces…"</p></div> }.into_any(),
                Some(Err(e)) => error_banner(e).into_any(),
                Some(Ok(net)) => view! {
                    <div class="stack">
                        <div class="grid">
                            <div class="card stack">
                                <div class="row between">
                                    <h3>"USB Cable Link"</h3>
                                    <span class=if net.usb_gadget_up { "pill ok" } else { "pill" }>
                                        {if net.usb_gadget_up { "Active" } else { "Inactive" }}
                                    </span>
                                </div>
                                <div class="chip"><b>"IP"</b>{net.usb_gadget_ip.unwrap_or_else(|| "Not connected".into())}</div>
                                <div class="sub">"Plug a data cable into the Pi's USB port (not PWR) to connect directly with no Wi-Fi required."</div>
                            </div>

                            {match net.hotspot {
                                Some(ap) => view! {
                                    <div class="card stack">
                                        <div class="row between">
                                            <div>
                                                <h3>{format!("Hotspot: {}", ap.ssid)}</h3>
                                                <div class="sub">{format!("{} · {} · ch {}", ap.interface, ap.connection_name, ap.channel.map(|c| c.to_string()).unwrap_or_else(|| "?".into()))}</div>
                                            </div>
                                            <span class="pill ok">"Broadcasting"</span>
                                        </div>
                                        <div class="row" style="align-items:flex-start;gap:14px">
                                            {ap.qr_svg.map(|svg| view! {
                                                <div class="qr-box" inner_html=svg></div>
                                            })}
                                            <div class="stack">
                                                <div class="chip"><b>"IP"</b>{ap.ip.unwrap_or_else(|| "-".into())}</div>
                                                <div class="chip"><b>"Clients"</b>{ap.clients.len().to_string()}</div>
                                                {(!ap.clients.is_empty()).then(|| view! {
                                                    <div class="stack">
                                                        {ap.clients.into_iter().map(|c| view! {
                                                            <div class="sub">{format!("{} ({})", c.mac, c.signal_dbm.map(|d| format!("{d} dBm")).unwrap_or_else(|| "-".into()))}</div>
                                                        }).collect_view()}
                                                    </div>
                                                })}
                                            </div>
                                        </div>
                                    </div>
                                }.into_any(),
                                None => view! {
                                    <div class="card stack">
                                        <div class="row between">
                                            <h3>"Wi-Fi Hotspot"</h3>
                                            <span class="pill">"Off"</span>
                                        </div>
                                        <div class="sub">"Enable the Wi-Fi Hotspot recipe in the Recipes tab to broadcast a direct AP."</div>
                                    </div>
                                }.into_any(),
                            }}
                        </div>

                        <div class="card stack">
                            <h3>"Saved Wi-Fi Profiles"</h3>
                            {if net.wifi_profiles.is_empty() {
                                view! { <p class="muted">"No saved Wi-Fi profiles yet."</p> }.into_any()
                            } else {
                                view! {
                                    <div class="table-wrap">
                                        <table>
                                            <thead><tr><th>"Profile"</th><th>"Status"</th><th>"Action"</th></tr></thead>
                                            <tbody>
                                                {net.wifi_profiles.into_iter().map(|p| {
                                                    let name_del = p.name.clone();
                                                    view! {
                                                        <tr>
                                                            <td><b>{p.name}</b></td>
                                                            <td>
                                                                {if p.active {
                                                                    view! { <span class="pill ok">{p.device.unwrap_or_else(|| "Active".into())}</span> }.into_any()
                                                                } else {
                                                                    view! { <span class="pill plain">"Saved"</span> }.into_any()
                                                                }}
                                                            </td>
                                                            <td>
                                                                <button class="btn ghost danger key-btn" disabled=move || busy.get() on:click=move |_| {
                                                                    let name = name_del.clone();
                                                                    busy.set(true);
                                                                    action_err.set(None);
                                                                    spawn_local(async move {
                                                                        match ipc::invoke::<_, ()>("wifi_forget", &WifiForgetArgs { device_id, name: name.clone() }).await {
                                                                            Ok(()) => {
                                                                                status_msg.set(Some(format!("Forgot profile {name}.")));
                                                                                load();
                                                                            }
                                                                            Err(e) => action_err.set(Some(e)),
                                                                        }
                                                                        busy.set(false);
                                                                    });
                                                                }>"Forget"</button>
                                                            </td>
                                                        </tr>
                                                    }
                                                }).collect_view()}
                                            </tbody>
                                        </table>
                                    </div>
                                }.into_any()
                            }}
                        </div>
                    </div>
                }.into_any(),
            }}

            <div class="card stack">
                <div class="row between">
                    <div>
                        <h3>"Connect to Wi-Fi"</h3>
                        <div class="sub">"Uses the connection-safe wifi-client recipe with a 3-minute auto-rollback watchdog."</div>
                    </div>
                    <button class="btn ghost" disabled=move || scanning.get() on:click=move |_| run_scan()>
                        {move || if scanning.get() { "Scanning…" } else { "Scan networks" }}
                    </button>
                </div>

                {move || scan_results.get().map(|res| match res {
                    Err(e) => error_banner(e).into_any(),
                    Ok(nets) if nets.is_empty() => view! { <p class="muted">"No Wi-Fi networks visible right now."</p> }.into_any(),
                    Ok(nets) => view! {
                        <div class="table-wrap">
                            <table>
                                <thead><tr><th>"SSID"</th><th>"Signal"</th><th>"Security"</th><th>"Freq"</th><th></th></tr></thead>
                                <tbody>
                                    {nets.into_iter().map(|n| {
                                        let pick = n.ssid.clone();
                                        view! {
                                            <tr>
                                                <td><b>{n.ssid}</b>{n.in_use.then(|| view! { <span class="pill ok plain" style="margin-left:8px">"Connected"</span> })}</td>
                                                <td>{format!("{}%", n.signal)}</td>
                                                <td class="muted">{n.security}</td>
                                                <td class="muted">{n.freq}</td>
                                                <td><button class="btn ghost key-btn" on:click=move |_| connect_ssid.set(pick.clone())>"Select"</button></td>
                                            </tr>
                                        }
                                    }).collect_view()}
                                </tbody>
                            </table>
                        </div>
                    }.into_any(),
                })}

                <div class="form-grid">
                    <label>"SSID"
                        <input prop:value=move || connect_ssid.get() on:input=move |ev| connect_ssid.set(event_target_value(&ev)) />
                    </label>
                    <label>"Password (blank for open)"
                        <input type="password" prop:value=move || connect_pw.get() on:input=move |ev| connect_pw.set(event_target_value(&ev)) />
                    </label>
                    <label class="row" style="align-items:center">
                        <input type="checkbox" prop:checked=move || connect_hidden.get() on:change=move |ev| connect_hidden.set(event_target_checked(&ev)) />
                        <span>"Hidden network"</span>
                    </label>
                </div>
                <div class="row">
                    <button
                        class="btn"
                        disabled=move || busy.get() || connect_ssid.get().trim().is_empty()
                        on:click=move |_| {
                            busy.set(true);
                            action_err.set(None);
                            status_msg.set(None);
                            let ssid = connect_ssid.get();
                            let pw = connect_pw.get();
                            let hidden = connect_hidden.get();
                            spawn_local(async move {
                                match ipc::invoke::<_, RecipeRunOutcome>(
                                    "wifi_connect",
                                    &WifiConnectArgs {
                                        device_id,
                                        ssid: ssid.clone(),
                                        password: (!pw.is_empty()).then_some(pw),
                                        hidden: Some(hidden),
                                    },
                                ).await {
                                    Ok(out) => {
                                        status_msg.set(Some(out.summary));
                                        connect_pw.set(String::new());
                                        load();
                                    }
                                    Err(e) => action_err.set(Some(e)),
                                }
                                busy.set(false);
                            });
                        }
                    >"Connect safely"</button>
                </div>
            </div>
        </div>
    }
}
