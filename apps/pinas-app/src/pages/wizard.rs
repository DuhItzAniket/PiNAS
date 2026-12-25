use super::{endpoint_kind_label, error_banner};
use crate::app::Route;
use crate::i18n::{Lang, tr};
use crate::icons::{Ico, Icon};
use crate::ipc;
use crate::sound::{self, Sfx};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    AddDeviceRequest, DeviceSummary, DiscoveredCandidate, EndpointKind, ErrorInfo, ProbeHostResult,
};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiscoverArgs {
    hostname: Option<String>,
    subnet: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProbeArgs {
    host: String,
    port: Option<u16>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OnboardArgs {
    request: AddDeviceRequest,
}

#[component]
pub fn AddWizard(route: RwSignal<Route>) -> impl IntoView {
    let step = RwSignal::new(1u8);
    let lang = expect_context::<RwSignal<Lang>>();
    let selected_board: RwSignal<Option<String>> = RwSignal::new(Some("pi-zero-2-w".into()));
    let flashed: RwSignal<Option<bool>> = RwSignal::new(Some(true));

    // Step 3: Discovery & host
    let scan_host = RwSignal::new(String::new());
    let ap_ssid = RwSignal::new("RP-Zero-AP".to_string());
    let ap_pass = RwSignal::new(String::new());
    let ap_status: RwSignal<Option<String>> = RwSignal::new(None);
    let scanning = RwSignal::new(false);
    let candidates: RwSignal<Vec<DiscoveredCandidate>> = RwSignal::new(Vec::new());
    let host = RwSignal::new(String::new());
    let port = RwSignal::new("22".to_string());
    let kind = RwSignal::new(EndpointKind::Lan);

    // Step 4: Credentials & TOFU
    let display_name = RwSignal::new(String::new());
    let username = RwSignal::new("pi".to_string());
    let password = RwSignal::new(String::new());
    let save_sudo = RwSignal::new(true);
    let probing = RwSignal::new(false);
    let probe_res: RwSignal<Option<ProbeHostResult>> = RwSignal::new(None);
    let onboarding = RwSignal::new(false);
    let err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);

    let run_scan = move || {
        err.set(None);
        scanning.set(true);
        let h = scan_host.get();
        spawn_local(async move {
            let res: Result<Vec<DiscoveredCandidate>, ErrorInfo> = ipc::invoke(
                "discover_devices",
                &DiscoverArgs { hostname: (!h.trim().is_empty()).then_some(h), subnet: None },
            )
            .await;
            match res {
                Ok(list) => {
                    if !list.is_empty() {
                        sound::play(Sfx::Notify);
                    }
                    candidates.set(list);
                }
                Err(e) => {
                    sound::play(Sfx::Error);
                    err.set(Some(e));
                }
            }
            scanning.set(false);
        });
    };

    view! {
        <div class="page-head">
            <h1>{move || tr(lang.get(), "action.add_pi")}</h1>
            <button class="btn ghost" on:click=move |_| route.set(Route::Devices)>
                <Ico icon=Icon::ArrowLeft size=14 />
                <span>{move || tr(lang.get(), "action.back")}</span>
            </button>
        </div>

        <div class="stepper">
            {[(1u8, "1 Board"), (2, "2 OS"), (3, "3 Connect"), (4, "4 Login")]
                .into_iter()
                .map(|(n, label)| view! {
                    <button
                        class=move || {
                            let cur = step.get();
                            if cur == n {
                                "step-pill active"
                            } else if cur > n {
                                "step-pill done"
                            } else {
                                "step-pill"
                            }
                        }
                        on:click=move |_| { if n <= step.get() { step.set(n); } }
                    >{label}</button>
                })
                .collect_view()}
        </div>

        {move || err.get().map(error_banner)}

        {move || match step.get() {
            1 => {
                let choices = [
                    (Some("pi-zero-2-w"), "Pi Zero 2 W", "512M · Wi-Fi · USB · AP"),
                    (Some("pi-5"), "Raspberry Pi 5", "4–16G · Eth · Wi-Fi · NVMe"),
                    (Some("pi-4-b"), "Raspberry Pi 4 B", "1–8G · Eth · Wi-Fi · USB-C"),
                    (Some("pi-3-b"), "Raspberry Pi 3 B / B+", "1G · Eth · Wi-Fi"),
                    (None, "Auto-detect", "Detect on first login"),
                ];
                view! {
                    <div class="card stack">
                        <h3>"Board"</h3>
                        <div class="grid">
                            {choices.into_iter().map(|(id, title, sub)| {
                                let id_opt = id.map(str::to_owned);
                                let id_cmp = id_opt.clone();
                                view! {
                                    <button
                                        class="choice-card"
                                        class:selected=move || selected_board.get() == id_cmp
                                        on:click=move |_| selected_board.set(id_opt.clone())
                                    >
                                        <b>{title}</b>
                                        <span class="muted" style="font-size:12.5px">{sub}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                        <div class="row between">
                            <span></span>
                            <button class="btn" on:click=move |_| step.set(2)>
                                <span>{move || tr(lang.get(), "action.next")}</span>
                                <Ico icon=Icon::ArrowRight size=14 />
                            </button>
                        </div>
                    </div>
                }.into_any()
            }
            2 => view! {
                <div class="card stack">
                    <h3>"OS Image"</h3>
                    <div class="grid">
                        <button
                            class="choice-card"
                            class:selected=move || flashed.get() == Some(true)
                            on:click=move |_| flashed.set(Some(true))
                        >
                            <b>"Already flashed"</b>
                            <span class="muted" style="font-size:12.5px">"Running Pi OS"</span>
                        </button>
                        <button
                            class="choice-card"
                            class:selected=move || flashed.get() == Some(false)
                            on:click=move |_| flashed.set(Some(false))
                        >
                            <b>"Blank SD card"</b>
                            <span class="muted" style="font-size:12.5px">"Open Flash tool"</span>
                        </button>
                    </div>
                    {move || (flashed.get() == Some(false)).then(|| view! {
                        <div class="banner row between" style="margin-bottom:0">
                            <b>"Need to flash first?"</b>
                            <button class="btn" on:click=move |_| route.set(Route::Flash)>
                                <span>"Open Flash"</span>
                                <Ico icon=Icon::ArrowRight size=14 />
                            </button>
                        </div>
                    })}
                    <div class="row between">
                        <button class="btn ghost" on:click=move |_| step.set(1)>
                            <Ico icon=Icon::ArrowLeft size=14 />
                            <span>"Back"</span>
                        </button>
                        <button
                            class="btn"
                            disabled=move || flashed.get() != Some(true)
                            on:click=move |_| { step.set(3); run_scan(); }
                        >
                            <span>"Next"</span>
                            <Ico icon=Icon::ArrowRight size=14 />
                        </button>
                    </div>
                </div>
            }.into_any(),
            3 => view! {
                <div class="card stack">
                    <h3>"Connect"</h3>
                    <div class="row">
                        <input
                            style="flex:1;min-width:180px"
                            placeholder="Hostname or IP (optional)"
                            prop:value=move || scan_host.get()
                            on:input=move |ev| scan_host.set(event_target_value(&ev))
                        />
                        <button class="btn ghost" disabled=move || scanning.get() on:click=move |_| run_scan()>
                            <Ico icon=Icon::Refresh size=14 />
                            <span>{move || if scanning.get() { "…" } else { tr(lang.get(), "action.scan") }}</span>
                        </button>
                    </div>

                    {move || {
                        let list = candidates.get();
                        if list.is_empty() && !scanning.get() {
                            view! { <p class="muted" style="margin:0">"No devices found. Enter address below."</p> }.into_any()
                        } else {
                            view! {
                                <div class="stack">
                                    {list.into_iter().map(|c| {
                                        let chost = c.host.clone();
                                        let cport = c.port.to_string();
                                        let ckind = c.kind;
                                        let cname = c.name.clone().unwrap_or_else(|| c.host.clone());
                                        view! {
                                            <button
                                                class="choice-card"
                                                class:selected=move || host.get() == c.host
                                                on:click=move |_| {
                                                    host.set(chost.clone());
                                                    port.set(cport.clone());
                                                    kind.set(ckind);
                                                    if display_name.get_untracked().is_empty() {
                                                        display_name.set(cname.clone());
                                                    }
                                                    probe_res.set(None);
                                                }
                                            >
                                                <div class="row between" style="width:100%">
                                                    <b>{c.host.clone()}</b>
                                                    <span class="chip"><b>{endpoint_kind_label(c.kind)}</b>{c.source}</span>
                                                </div>
                                                {c.name.map(|n| view! { <span class="muted" style="font-size:12.5px">{n}</span> })}
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    }}

                    <div class="form-row">
                        <label>"Address"
                            <input
                                placeholder="RP or 10.55.0.1"
                                prop:value=move || host.get()
                                on:input=move |ev| { host.set(event_target_value(&ev)); probe_res.set(None); }
                            />
                        </label>
                        <label>"Port"
                            <input
                                style="width:84px"
                                prop:value=move || port.get()
                                on:input=move |ev| port.set(event_target_value(&ev))
                            />
                        </label>
                        <label>"Link"
                            <select on:change=move |ev| {
                                kind.set(match event_target_value(&ev).as_str() {
                                    "usb" => EndpointKind::Usb,
                                    "ap" => EndpointKind::Ap,
                                    _ => EndpointKind::Lan,
                                });
                            }>
                                <option value="lan" selected=move || kind.get() == EndpointKind::Lan>"LAN / Wi-Fi"</option>
                                <option value="usb" selected=move || kind.get() == EndpointKind::Usb>"USB"</option>
                                <option value="ap" selected=move || kind.get() == EndpointKind::Ap>"Hotspot"</option>
                            </select>
                        </label>
                    </div>

                    <details class="help-topic">
                        <summary>"Join Pi Hotspot"</summary>
                        <div class="stack" style="margin-top:8px">
                            <div class="form-grid">
                                <label>"Hotspot SSID"
                                    <input prop:value=move || ap_ssid.get() on:input=move |ev| ap_ssid.set(event_target_value(&ev)) />
                                </label>
                                <label>"Password"
                                    <input type="password" prop:value=move || ap_pass.get() on:input=move |ev| ap_pass.set(event_target_value(&ev)) />
                                </label>
                            </div>
                            <div class="row">
                                <button class="btn ghost" on:click=move |_| {
                                    let ssid = ap_ssid.get();
                                    let pw = ap_pass.get();
                                    if let Some(res) = ipc::android_suggest_hotspot(&ssid, &pw) {
                                        ap_status.set(Some(if res == "ok" {
                                            format!("Suggested {ssid}. Select it in Wi-Fi panel, then continue.")
                                        } else {
                                            res
                                        }));
                                    } else {
                                        ap_status.set(Some(format!("Join {ssid} in OS Wi-Fi settings, then continue.")));
                                    }
                                    host.set("192.168.4.1".into());
                                    port.set("22".into());
                                    kind.set(EndpointKind::Ap);
                                    probe_res.set(None);
                                }>"Connect to Hotspot"</button>
                            </div>
                            {move || ap_status.get().map(|m| view! { <div class="sub">{m}</div> })}
                        </div>
                    </details>

                    <div class="row between">
                        <button class="btn ghost" on:click=move |_| step.set(2)>
                            <Ico icon=Icon::ArrowLeft size=14 />
                            <span>"Back"</span>
                        </button>
                        <button
                            class="btn"
                            disabled=move || host.get().trim().is_empty()
                            on:click=move |_| {
                                err.set(None);
                                step.set(4);
                            }
                        >
                            <span>"Next"</span>
                            <Ico icon=Icon::ArrowRight size=14 />
                        </button>
                    </div>
                </div>
            }.into_any(),
            _ => view! {
                <div class="card stack">
                    <div class="row between">
                        <h3>"Login"</h3>
                        <span class="chip">{move || format!("{}:{}", host.get(), port.get())}</span>
                    </div>
                    <div class="form-grid">
                        <label>"Name"
                            <input
                                placeholder="Zero 2 W"
                                prop:value=move || display_name.get()
                                on:input=move |ev| display_name.set(event_target_value(&ev))
                            />
                        </label>
                        <label>"Username"
                            <input
                                placeholder="pi"
                                prop:value=move || username.get()
                                on:input=move |ev| username.set(event_target_value(&ev))
                            />
                        </label>
                        <label>"Password"
                            <input
                                type="password"
                                prop:value=move || password.get()
                                on:input=move |ev| password.set(event_target_value(&ev))
                            />
                        </label>
                    </div>
                    <label class="row" style="cursor:pointer">
                        <input
                            type="checkbox"
                            style="min-height:auto"
                            prop:checked=move || save_sudo.get()
                            on:change=move |ev| save_sudo.set(event_target_checked(&ev))
                        />
                        <span>"Save sudo password in keychain"</span>
                    </label>

                    {move || match probe_res.get() {
                        None => view! {
                            <div class="row">
                                <button
                                    class="btn"
                                    disabled=move || probing.get() || username.get().trim().is_empty() || password.get().is_empty()
                                    on:click=move |_| {
                                        err.set(None);
                                        probing.set(true);
                                        let h = host.get();
                                        let p = port.get().parse::<u16>().unwrap_or(22);
                                        spawn_local(async move {
                                            match ipc::invoke::<_, ProbeHostResult>("probe_host", &ProbeArgs { host: h, port: Some(p) }).await {
                                                Ok(res) => probe_res.set(Some(res)),
                                                Err(e) => err.set(Some(e)),
                                            }
                                            probing.set(false);
                                        });
                                    }
                                >{move || if probing.get() { "Checking…" } else { "Verify host key" }}</button>
                            </div>
                        }.into_any(),
                        Some(p) => {
                            let fp = p.sha256.clone();
                            view! {
                                <div class="banner stack" style="margin-bottom:0">
                                    <b>{p.algorithm}</b>
                                    <code class="chip">{p.sha256}</code>
                                </div>
                                <div class="row">
                                    <button
                                        class="btn"
                                        disabled=move || onboarding.get()
                                        on:click=move |_| {
                                            err.set(None);
                                            onboarding.set(true);
                                            let req = AddDeviceRequest {
                                                name: display_name.get(),
                                                board_id: selected_board.get(),
                                                host: host.get(),
                                                port: port.get().parse::<u16>().unwrap_or(22),
                                                endpoint_kind: kind.get(),
                                                username: username.get(),
                                                password: Some(password.get()),
                                                save_sudo_password: save_sudo.get(),
                                                expected_host_key: Some(fp.clone()),
                                            };
                                            spawn_local(async move {
                                                match ipc::invoke::<_, DeviceSummary>("onboard_device", &OnboardArgs { request: req }).await {
                                                    Ok(dev) => {
                                                        sound::play(Sfx::Success);
                                                        route.set(Route::Device(dev.id));
                                                    }
                                                    Err(e) => {
                                                        sound::play(Sfx::Error);
                                                        err.set(Some(e));
                                                    }
                                                }
                                                onboarding.set(false);
                                            });
                                        }
                                    >{move || if onboarding.get() { "Adding…" } else { "Trust & Add" }}</button>
                                </div>
                            }.into_any()
                        }
                    }}

                    <div class="row between">
                        <button class="btn ghost" on:click=move |_| step.set(3)>
                            <Ico icon=Icon::ArrowLeft size=14 />
                            <span>"Back"</span>
                        </button>
                        <span></span>
                    </div>
                </div>
            }.into_any(),
        }}
    }
}
