use super::{Loaded, endpoint_kind_label, error_banner, page_head, render, status_pill};
use crate::app::Route;
use crate::ipc::{self, NoArgs};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{ConnectionState, DeviceId, DeviceSummary, ErrorInfo};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[component]
pub fn Devices(route: RwSignal<Route>) -> impl IntoView {
    let devices: Loaded<Vec<DeviceSummary>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy: RwSignal<Option<DeviceId>> = RwSignal::new(None);

    let reload = move || {
        devices.set(None);
        spawn_local(async move {
            devices.set(Some(ipc::invoke("list_devices", &NoArgs {}).await));
        });
    };
    reload();

    view! {
        <div class="page-head">
            {page_head("Devices", "Your Raspberry Pi boards and every way to reach them.")}
            <div class="row">
                <button class="btn ghost" on:click=move |_| reload()>"↻ Refresh"</button>
                <button class="btn" on:click=move |_| route.set(Route::AddDevice)>"＋ Add device"</button>
            </div>
        </div>
        {move || action_err.get().map(error_banner)}
        {render(devices, move |list| {
            if list.is_empty() {
                view! {
                    <div class="card empty-state">
                        <div style="font-size:38px">"🥧"</div>
                        <h3>"No Raspberry Pis added yet"</h3>
                        <p class="muted">
                            "Plug your Pi in over USB or connect it to your Wi-Fi. PiNAS will find it, swap your password for a secure SSH key, and give you a clean control window."
                        </p>
                        <button class="btn" on:click=move |_| route.set(Route::AddDevice)>"＋ Add your first Pi"</button>
                    </div>
                }.into_any()
            } else {
                view! {
                    <div class="grid">
                        {list.into_iter().map(|d| {
                            let id = d.id;
                            let connected = matches!(d.state, ConnectionState::Connected { .. });
                            let (cls, label) = status_pill(&d.state);
                            view! {
                                <div class="card stack">
                                    <div class="row between">
                                        <div>
                                            <h3>{d.name}</h3>
                                            <div class="sub">{d.board_name.unwrap_or_else(|| "Raspberry Pi".into())}</div>
                                        </div>
                                        <span class=format!("pill {cls}")>{label}</span>
                                    </div>
                                    <dl class="kv">
                                        <dt>"User / Host"</dt>
                                        <dd>{format!("{}@{}", d.username, d.hostname)}</dd>
                                        <dt>"OS"</dt>
                                        <dd>{d.os.unwrap_or_else(|| "-".into())}</dd>
                                    </dl>
                                    <div class="row">
                                        {d.endpoints
                                            .into_iter()
                                            .map(|e| view! { <span class="chip"><b>{endpoint_kind_label(e.kind)}</b>{e.host}</span> })
                                            .collect_view()}
                                    </div>
                                    <div class="row between" style="margin-top:4px">
                                        <div class="row">
                                            <button class="btn" on:click=move |_| route.set(Route::Device(id))>"Open"</button>
                                            {if connected {
                                                view! {
                                                    <button
                                                        class="btn ghost"
                                                        disabled=move || busy.get() == Some(id)
                                                        on:click=move |_| {
                                                            action_err.set(None);
                                                            busy.set(Some(id));
                                                            spawn_local(async move {
                                                                if let Err(e) = ipc::invoke::<_, DeviceSummary>("disconnect_device", &DeviceIdArgs { device_id: id }).await {
                                                                    action_err.set(Some(e));
                                                                }
                                                                busy.set(None);
                                                                devices.set(Some(ipc::invoke("list_devices", &NoArgs {}).await));
                                                            });
                                                        }
                                                    >"Disconnect"</button>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <button
                                                        class="btn ghost"
                                                        disabled=move || busy.get() == Some(id)
                                                        on:click=move |_| {
                                                            action_err.set(None);
                                                            busy.set(Some(id));
                                                            spawn_local(async move {
                                                                if let Err(e) = ipc::invoke::<_, DeviceSummary>("connect_device", &DeviceIdArgs { device_id: id }).await {
                                                                    action_err.set(Some(e));
                                                                }
                                                                busy.set(None);
                                                                devices.set(Some(ipc::invoke("list_devices", &NoArgs {}).await));
                                                            });
                                                        }
                                                    >{move || if busy.get() == Some(id) { "Connecting…" } else { "Connect" }}</button>
                                                }.into_any()
                                            }}
                                        </div>
                                        <button
                                            class="btn ghost danger"
                                            title="Remove device from PiNAS"
                                            disabled=move || busy.get() == Some(id)
                                            on:click=move |_| {
                                                action_err.set(None);
                                                busy.set(Some(id));
                                                spawn_local(async move {
                                                    if let Err(e) = ipc::invoke::<_, bool>("delete_device", &DeviceIdArgs { device_id: id }).await {
                                                        action_err.set(Some(e));
                                                    }
                                                    busy.set(None);
                                                    devices.set(Some(ipc::invoke("list_devices", &NoArgs {}).await));
                                                });
                                            }
                                        >"Remove"</button>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }.into_any()
            }
        })}
    }
}
