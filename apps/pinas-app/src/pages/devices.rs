use super::{Loaded, endpoint_kind_label, error_banner, render, status_pill};
use crate::app::Route;
use crate::i18n::{Lang, tr};
use crate::icons::{Ico, Icon};
use crate::ipc::{self, NoArgs};
use crate::sound::{self, Sfx};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{ConnectionState, DeviceId, DeviceSummary, ErrorInfo, PairingImportRequest};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportPairArgs {
    request: PairingImportRequest,
}

#[component]
pub fn Devices(route: RwSignal<Route>) -> impl IntoView {
    let devices: Loaded<Vec<DeviceSummary>> = RwSignal::new(None);
    let lang = expect_context::<RwSignal<Lang>>();
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy: RwSignal<Option<DeviceId>> = RwSignal::new(None);
    let show_pair = RwSignal::new(false);
    let pair_token = RwSignal::new(String::new());
    let pair_pin = RwSignal::new(String::new());
    let pair_busy = RwSignal::new(false);

    let reload = move || {
        devices.set(None);
        spawn_local(async move {
            devices.set(Some(ipc::invoke("list_devices", &NoArgs {}).await));
        });
    };
    reload();

    view! {
        <div class="page-head">
            <h1>{move || tr(lang.get(), "nav.devices")}</h1>
            <div class="row">
                <button class="btn ghost" on:click=move |_| show_pair.update(|v| *v = !*v)>{move || tr(lang.get(), "action.pair")}</button>
                <button class="icon-btn" title="Refresh" aria-label="Refresh" on:click=move |_| reload()>
                    <Ico icon=Icon::Refresh size=15 />
                </button>
                <button class="btn" on:click=move |_| route.set(Route::AddDevice)>
                    <Ico icon=Icon::Plus size=15 />
                    <span>{move || tr(lang.get(), "action.add_pi")}</span>
                </button>
            </div>
        </div>
        {move || show_pair.get().then(|| view! {
            <div class="card stack" style="margin-bottom:14px">
                <div class="row between">
                    <h3>{move || tr(lang.get(), "devices.import_title")}</h3>
                    <button class="btn ghost key-btn" on:click=move |_| show_pair.set(false)>{move || tr(lang.get(), "action.close")}</button>
                </div>
                <div class="form-grid">
                    <label>"Pairing code"
                        <input
                            placeholder="pinas-pair://v1/..."
                            autocapitalize="none"
                            autocomplete="off"
                            spellcheck="false"
                            prop:value=move || pair_token.get()
                            on:input=move |ev| pair_token.set(event_target_value(&ev))
                        />
                    </label>
                    <label>"6-digit PIN"
                        <input
                            placeholder="000000"
                            maxlength="6"
                            style="font-family:var(--mono)"
                            prop:value=move || pair_pin.get()
                            on:input=move |ev| pair_pin.set(event_target_value(&ev))
                        />
                    </label>
                </div>
                <div class="row">
                    <button
                        class="btn"
                        disabled=move || pair_busy.get() || pair_token.get().trim().is_empty() || pair_pin.get().trim().len() != 6
                        on:click=move |_| {
                            action_err.set(None);
                            pair_busy.set(true);
                            let req = PairingImportRequest { token: pair_token.get(), pin: pair_pin.get() };
                            spawn_local(async move {
                                match ipc::invoke::<_, DeviceSummary>("import_pairing", &ImportPairArgs { request: req }).await {
                                    Ok(dev) => {
                                        sound::play(Sfx::Success);
                                        pair_token.set(String::new());
                                        pair_pin.set(String::new());
                                        show_pair.set(false);
                                        route.set(Route::Device(dev.id));
                                    }
                                    Err(e) => {
                                        sound::play(Sfx::Error);
                                        action_err.set(Some(e));
                                    }
                                }
                                pair_busy.set(false);
                            });
                        }
                    >{move || if pair_busy.get() { "…" } else { tr(lang.get(), "action.import") }}</button>
                </div>
            </div>
        })}
        {move || action_err.get().map(error_banner)}
        {render(devices, move |list| {
            if list.is_empty() {
                view! {
                    <div class="card empty-state">
                        <div class="empty-ico">
                            <Ico icon=Icon::Devices size=26 />
                        </div>
                        <h3>{move || tr(lang.get(), "devices.empty")}</h3>
                        <div class="row">
                            <button class="btn" on:click=move |_| route.set(Route::AddDevice)>
                                <Ico icon=Icon::Plus size=15 />
                                <span>{move || tr(lang.get(), "action.add_pi")}</span>
                            </button>
                            <button class="btn ghost" on:click=move |_| show_pair.set(true)>{move || tr(lang.get(), "action.pair")}</button>
                        </div>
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
                                        <div class="row">
                                            <h3>{d.name}</h3>
                                            {d.board_name.map(|b| view! { <span class="sub">{b}</span> })}
                                        </div>
                                        <span class=format!("pill {cls}")>{label}</span>
                                    </div>
                                    <div class="row">
                                        <span class="chip">{format!("{}@{}", d.username, d.hostname)}</span>
                                        {d.endpoints
                                            .into_iter()
                                            .map(|e| view! { <span class="chip"><b>{endpoint_kind_label(e.kind)}</b>{e.host}</span> })
                                            .collect_view()}
                                    </div>
                                    <div class="row between">
                                        <div class="row">
                                            <button class="btn" on:click=move |_| route.set(Route::Device(id))>{move || tr(lang.get(), "action.open")}</button>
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
                                                    >{move || tr(lang.get(), "action.disconnect")}</button>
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
                                                                match ipc::invoke::<_, DeviceSummary>("connect_device", &DeviceIdArgs { device_id: id }).await {
                                                                    Ok(_) => sound::play(Sfx::Success),
                                                                    Err(e) => {
                                                                        sound::play(Sfx::Error);
                                                                        action_err.set(Some(e));
                                                                    }
                                                                }
                                                                busy.set(None);
                                                                devices.set(Some(ipc::invoke("list_devices", &NoArgs {}).await));
                                                            });
                                                        }
                                                    >{move || if busy.get() == Some(id) { "…" } else { tr(lang.get(), "action.connect") }}</button>
                                                }.into_any()
                                            }}
                                        </div>
                                        <button
                                            class="icon-btn"
                                            title="Remove device"
                                            aria-label="Remove device"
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
                                        >
                                            <Ico icon=Icon::Trash size=14 />
                                        </button>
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
