use super::{endpoint_kind_label, error_banner, page_head};
use crate::app::Route;
use crate::ipc;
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
    let selected_board: RwSignal<Option<String>> = RwSignal::new(Some("pi-zero-2-w".into()));
    let flashed: RwSignal<Option<bool>> = RwSignal::new(Some(true));

    // Step 3: Discovery & host
    let scan_host = RwSignal::new(String::new());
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
                Ok(list) => candidates.set(list),
                Err(e) => err.set(Some(e)),
            }
            scanning.set(false);
        });
    };

    view! {
        <div class="page-head">
            {page_head("Add a Raspberry Pi", "Four quick steps — no SSH commands needed.")}
            <button class="btn ghost" on:click=move |_| route.set(Route::Devices)>"← Back to Devices"</button>
        </div>

        <div class="stepper">
            {[(1u8, "1. Board"), (2, "2. OS status"), (3, "3. Find Pi"), (4, "4. Login & Trust")]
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
                    (Some("pi-zero-2-w"), "Pi Zero 2 W", "512 MB · Wi-Fi + USB cable + Hotspot"),
                    (Some("pi-5"), "Raspberry Pi 5", "4–16 GB · Gigabit + Wi-Fi + NVMe"),
                    (Some("pi-4-b"), "Raspberry Pi 4 B", "1–8 GB · Gigabit + Wi-Fi + USB-C gadget"),
                    (Some("pi-3-b"), "Raspberry Pi 3 B / B+", "1 GB · Ethernet + Wi-Fi"),
                    (None, "Other / Auto-detect", "PiNAS detects your board automatically on login"),
                ];
                view! {
                    <div class="card stack">
                        <h3>"Which Raspberry Pi are you adding?"</h3>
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
                                        <span class="muted">{sub}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                        <div class="row between">
                            <span></span>
                            <button class="btn" on:click=move |_| step.set(2)>"Next →"</button>
                        </div>
                    </div>
                }.into_any()
            }
            2 => view! {
                <div class="card stack">
                    <h3>"Is Raspberry Pi OS already flashed onto the SD card?"</h3>
                    <div class="grid">
                        <button
                            class="choice-card"
                            class:selected=move || flashed.get() == Some(true)
                            on:click=move |_| flashed.set(Some(true))
                        >
                            <b>"Yes, my Pi is already running"</b>
                            <span class="muted">"Connect over Wi-Fi, USB cable, or hotspot."</span>
                        </button>
                        <button
                            class="choice-card"
                            class:selected=move || flashed.get() == Some(false)
                            on:click=move |_| flashed.set(Some(false))
                        >
                            <b>"No, blank SD card"</b>
                            <span class="muted">"Open PiNAS's SD Flasher & cloud-init setup."</span>
                        </button>
                    </div>
                    {move || (flashed.get() == Some(false)).then(|| view! {
                        <div class="banner row between">
                            <div>
                                <b>"Ready to flash Raspberry Pi OS?"</b>
                                <div class="muted" style="margin-top:4px">
                                    "Use PiNAS Flash SD (desktop) to download official OS images, guard against system drives, and bake in Wi-Fi + USB cable access."
                                </div>
                            </div>
                            <button class="btn" on:click=move |_| route.set(Route::Flash)>"Open SD Flasher →"</button>
                        </div>
                    })}
                    <div class="row between">
                        <button class="btn ghost" on:click=move |_| step.set(1)>"← Back"</button>
                        <button
                            class="btn"
                            disabled=move || flashed.get() != Some(true)
                            on:click=move |_| { step.set(3); run_scan(); }
                        >"Find my Pi →"</button>
                    </div>
                </div>
            }.into_any(),
            3 => view! {
                <div class="card stack">
                    <h3>"Find your Raspberry Pi"</h3>
                    <div class="row">
                        <input
                            style="flex:1;min-width:200px"
                            placeholder="Optional hostname or IP (e.g. RP)"
                            prop:value=move || scan_host.get()
                            on:input=move |ev| scan_host.set(event_target_value(&ev))
                        />
                        <button class="btn ghost" disabled=move || scanning.get() on:click=move |_| run_scan()>
                            {move || if scanning.get() { "Scanning…" } else { "↻ Scan network & USB" }}
                        </button>
                    </div>

                    {move || {
                        let list = candidates.get();
                        if list.is_empty() && !scanning.get() {
                            view! { <p class="muted">"No devices auto-detected yet. Enter the hostname or IP below, or make sure SSH is enabled."</p> }.into_any()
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
                                                {c.name.map(|n| view! { <span class="muted">{n}</span> })}
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    }}

                    <div class="form-row">
                        <label>"Address / Hostname"
                            <input
                                placeholder="RP or 10.55.0.1"
                                prop:value=move || host.get()
                                on:input=move |ev| { host.set(event_target_value(&ev)); probe_res.set(None); }
                            />
                        </label>
                        <label>"Port"
                            <input
                                style="width:90px"
                                prop:value=move || port.get()
                                on:input=move |ev| port.set(event_target_value(&ev))
                            />
                        </label>
                        <label>"Connection"
                            <select on:change=move |ev| {
                                kind.set(match event_target_value(&ev).as_str() {
                                    "usb" => EndpointKind::Usb,
                                    "ap" => EndpointKind::Ap,
                                    _ => EndpointKind::Lan,
                                });
                            }>
                                <option value="lan" selected=move || kind.get() == EndpointKind::Lan>"Wi-Fi / LAN"</option>
                                <option value="usb" selected=move || kind.get() == EndpointKind::Usb>"USB Cable"</option>
                                <option value="ap" selected=move || kind.get() == EndpointKind::Ap>"Pi Hotspot"</option>
                            </select>
                        </label>
                    </div>

                    <div class="row between">
                        <button class="btn ghost" on:click=move |_| step.set(2)>"← Back"</button>
                        <button
                            class="btn"
                            disabled=move || host.get().trim().is_empty()
                            on:click=move |_| {
                                err.set(None);
                                step.set(4);
                            }
                        >"Next: Login →"</button>
                    </div>
                </div>
            }.into_any(),
            _ => view! {
                <div class="card stack">
                    <h3>"Login & verify Pi identity"</h3>
                    <div class="sub">{move || format!("Connecting to {}:{}", host.get(), port.get())}</div>
                    <div class="form-grid">
                        <label>"Friendly name"
                            <input
                                placeholder="My Zero 2 W"
                                prop:value=move || display_name.get()
                                on:input=move |ev| display_name.set(event_target_value(&ev))
                            />
                        </label>
                        <label>"Username"
                            <input
                                placeholder="aniket"
                                prop:value=move || username.get()
                                on:input=move |ev| username.set(event_target_value(&ev))
                            />
                        </label>
                        <label>"Password"
                            <input
                                type="password"
                                placeholder="Your Pi login password"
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
                        <span>"Save password in the OS keychain for admin (sudo) actions — login switches to an SSH key automatically."</span>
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
                                >{move || if probing.get() { "Checking Pi…" } else { "Verify Pi Fingerprint" }}</button>
                            </div>
                        }.into_any(),
                        Some(p) => {
                            let fp = p.sha256.clone();
                            view! {
                                <div class="banner">
                                    <b>{format!("Host identity ({})", p.algorithm)}</b>
                                    <div class="chip" style="margin-top:6px;display:inline-block">{p.sha256}</div>
                                    <div class="muted" style="margin-top:6px">
                                        "PiNAS saves this fingerprint and stops if it ever changes unexpectedly."
                                    </div>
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
                                                    Ok(dev) => route.set(Route::Device(dev.id)),
                                                    Err(e) => err.set(Some(e)),
                                                }
                                                onboarding.set(false);
                                            });
                                        }
                                    >{move || if onboarding.get() { "Setting up SSH key…" } else { "Trust & Add Pi" }}</button>
                                </div>
                            }.into_any()
                        }
                    }}

                    <div class="row between">
                        <button class="btn ghost" on:click=move |_| step.set(3)>"← Back"</button>
                        <span></span>
                    </div>
                </div>
            }.into_any(),
        }}
    }
}
