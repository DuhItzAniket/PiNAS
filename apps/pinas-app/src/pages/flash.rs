use super::{Loaded, error_banner, fetch, page_head};
use crate::app::Route;
use crate::ipc::{self, NoArgs};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    CloudInitBundle, ErrorInfo, FlashSupportInfo, FlashWriteOutcome, FlashWriteRequest, OsImageEntry,
    PreconfigOptions, RemovableDisk,
};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogArgs {
    board_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewArgs {
    options: PreconfigOptions,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApplyPreconfigArgs {
    boot_dir: String,
    options: PreconfigOptions,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WriteDiskArgs {
    request: FlashWriteRequest,
}

#[component]
pub fn Flash(route: RwSignal<Route>) -> impl IntoView {
    let support: Loaded<FlashSupportInfo> = fetch("flash_support", NoArgs {});
    let board = RwSignal::new("pi-zero-2-w".to_string());
    let catalog: Loaded<(Vec<OsImageEntry>, bool)> = RwSignal::new(None);
    let selected_url = RwSignal::new(String::new());
    let selected_sha = RwSignal::new(Option::<String>::None);
    let disks: RwSignal<Option<Result<Vec<RemovableDisk>, ErrorInfo>>> = RwSignal::new(None);
    let selected_disk: RwSignal<Option<RemovableDisk>> = RwSignal::new(None);
    let confirm_id = RwSignal::new(String::new());

    // Pre-configuration form
    let hostname = RwSignal::new("pinas".to_string());
    let username = RwSignal::new("pi".to_string());
    let password = RwSignal::new(String::new());
    let wifi_ssid = RwSignal::new(String::new());
    let wifi_pass = RwSignal::new(String::new());
    let wifi_country = RwSignal::new("IN".to_string());
    let timezone = RwSignal::new("Asia/Kolkata".to_string());
    let usb_gadget = RwSignal::new(true);
    let boot_dir = RwSignal::new(String::new());

    let preview: RwSignal<Option<CloudInitBundle>> = RwSignal::new(None);
    let outcome: RwSignal<Option<FlashWriteOutcome>> = RwSignal::new(None);
    let err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy = RwSignal::new(false);

    let build_opts = move || PreconfigOptions {
        hostname: hostname.get(),
        username: username.get(),
        password: (!password.get().is_empty()).then_some(password.get()),
        ssh_public_key: None,
        wifi_ssid: (!wifi_ssid.get().trim().is_empty()).then_some(wifi_ssid.get()),
        wifi_password: (!wifi_pass.get().is_empty()).then_some(wifi_pass.get()),
        wifi_country: (!wifi_country.get().trim().is_empty()).then_some(wifi_country.get()),
        timezone: timezone.get(),
        locale: "en_US.UTF-8".into(),
        enable_usb_gadget: usb_gadget.get(),
        enable_hotspot: false,
        hotspot_ssid: None,
        hotspot_password: None,
    };

    let load_catalog = move |bid: String| {
        catalog.set(None);
        spawn_local(async move {
            let res: Result<(Vec<OsImageEntry>, bool), ErrorInfo> =
                ipc::invoke("flash_os_catalog", &CatalogArgs { board_id: (!bid.is_empty()).then_some(bid) })
                    .await;
            if let Ok((ref list, _)) = res
                && let Some(first) = list.first()
            {
                selected_url.set(first.url.clone());
                selected_sha.set(first.extract_sha256.clone());
            }
            catalog.set(Some(res));
        });
    };

    let load_disks = move || {
        disks.set(None);
        spawn_local(async move {
            let res: Result<Vec<RemovableDisk>, ErrorInfo> =
                ipc::invoke("flash_removable_disks", &NoArgs {}).await;
            disks.set(Some(res));
        });
    };

    load_catalog(board.get_untracked());
    load_disks();

    view! {
        <div class="page-head">
            {page_head(
                "Flash & Provision SD Card",
                "Download official Raspberry Pi OS, write to a removable SD card safely, and bake in cloud-init Wi-Fi + USB cable access."
            )}
            <button class="btn ghost" on:click=move |_| route.set(Route::AddDevice)>
                "Pi booted? Find & Onboard →"
            </button>
        </div>

        {move || match support.get() {
            Some(Ok(info)) if !info.supported => view! {
                <div class="card stack">
                    <h3>"Desktop Feature"</h3>
                    <p>{info.reason.unwrap_or_else(|| "SD-card flashing is desktop-only.".into())}</p>
                    <div class="row">
                        <button class="btn" on:click=move |_| route.set(Route::AddDevice)>
                            "Add an already-flashed Pi →"
                        </button>
                    </div>
                </div>
            }.into_any(),
            _ => view! {
                <div class="stack">
                    {move || err.get().map(error_banner)}
                    {move || outcome.get().map(|o| view! {
                        <div class="banner">
                            <b>{o.summary}</b>
                            <div class="row" style="margin-top:8px">
                                <button class="btn" on:click=move |_| route.set(Route::AddDevice)>
                                    "Find & Onboard Pi →"
                                </button>
                            </div>
                        </div>
                    })}

                    <div class="card stack">
                        <div class="row between">
                            <h3>"1. Choose Operating System"</h3>
                            <select on:change=move |ev| {
                                let v = event_target_value(&ev);
                                board.set(v.clone());
                                load_catalog(v);
                            }>
                                <option value="pi-zero-2-w" selected=true>"Raspberry Pi Zero 2 W"</option>
                                <option value="pi-5">"Raspberry Pi 5"</option>
                                <option value="pi-4-b">"Raspberry Pi 4 B"</option>
                                <option value="pi-3-b">"Raspberry Pi 3 B / B+"</option>
                                <option value="pi-zero">"Raspberry Pi Zero / Zero W"</option>
                            </select>
                        </div>
                        {move || match catalog.get() {
                            None => view! { <p class="muted">"Loading official Raspberry Pi OS catalog…"</p> }.into_any(),
                            Some(Err(e)) => error_banner(e).into_any(),
                            Some(Ok((list, is_live))) => view! {
                                <div class="stack">
                                    <div class="sub">
                                        {if is_live { "Live official catalog (downloads.raspberrypi.com)" } else { "Offline fallback catalog" }}
                                    </div>
                                    <div class="grid">
                                        {list.into_iter().take(6).map(|img| {
                                            let u_set = img.url.clone();
                                            let u_cmp = img.url.clone();
                                            let sha = img.extract_sha256.clone();
                                            view! {
                                                <button
                                                    class="choice-card"
                                                    class:selected=move || selected_url.get() == u_cmp
                                                    on:click=move |_| {
                                                        selected_url.set(u_set.clone());
                                                        selected_sha.set(sha.clone());
                                                    }
                                                >
                                                    <div class="row between" style="width:100%">
                                                        <b>{img.name}</b>
                                                        {img.recommended.then(|| view! { <span class="pill ok plain">"Recommended"</span> })}
                                                    </div>
                                                    <span class="muted">{img.description}</span>
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            }.into_any(),
                        }}
                    </div>

                    <div class="card stack">
                        <div class="row between">
                            <h3>"2. First-Boot Setup (cloud-init)"</h3>
                            <button class="btn ghost key-btn" on:click=move |_| {
                                let opts = build_opts();
                                err.set(None);
                                spawn_local(async move {
                                    match ipc::invoke::<_, CloudInitBundle>("flash_preview_cloud_init", &PreviewArgs { options: opts }).await {
                                        Ok(b) => preview.set(Some(b)),
                                        Err(e) => err.set(Some(e)),
                                    }
                                });
                            }>"Preview YAML"</button>
                        </div>

                        <div class="form-grid">
                            <label>"Hostname"<input prop:value=move || hostname.get() on:input=move |ev| hostname.set(event_target_value(&ev)) /></label>
                            <label>"Username"<input prop:value=move || username.get() on:input=move |ev| username.set(event_target_value(&ev)) /></label>
                            <label>"Password"<input type="password" prop:value=move || password.get() on:input=move |ev| password.set(event_target_value(&ev)) /></label>
                            <label>"Wi-Fi SSID (optional)"<input prop:value=move || wifi_ssid.get() on:input=move |ev| wifi_ssid.set(event_target_value(&ev)) /></label>
                            <label>"Wi-Fi Password"<input type="password" prop:value=move || wifi_pass.get() on:input=move |ev| wifi_pass.set(event_target_value(&ev)) /></label>
                            <label>"Wi-Fi Country (ISO)"<input maxlength="2" prop:value=move || wifi_country.get() on:input=move |ev| wifi_country.set(event_target_value(&ev)) /></label>
                            <label>"Timezone"<input prop:value=move || timezone.get() on:input=move |ev| timezone.set(event_target_value(&ev)) /></label>
                        </div>
                        <label class="row">
                            <input type="checkbox" prop:checked=move || usb_gadget.get() on:change=move |ev| usb_gadget.set(event_target_checked(&ev)) />
                            <span>"Enable USB cable networking (`dtoverlay=dwc2,dr_mode=peripheral`) on first boot"</span>
                        </label>

                        {move || preview.get().map(|b| view! {
                            <div class="stack">
                                <div class="sub">"user-data"</div>
                                <pre class="log-box">{b.user_data}</pre>
                                {b.network_config.map(|nc| view! {
                                    <div class="sub">"network-config"</div>
                                    <pre class="log-box">{nc}</pre>
                                })}
                            </div>
                        })}

                        <div class="row" style="border-top:1px solid var(--border);padding-top:12px">
                            <input
                                style="flex:1;min-width:220px"
                                placeholder="Mounted boot partition path (e.g. E:\\ or /media/bootfs)"
                                prop:value=move || boot_dir.get()
                                on:input=move |ev| boot_dir.set(event_target_value(&ev))
                            />
                            <button class="btn ghost" disabled=move || busy.get() || boot_dir.get().trim().is_empty() on:click=move |_| {
                                busy.set(true);
                                err.set(None);
                                let bd = boot_dir.get();
                                let opts = build_opts();
                                spawn_local(async move {
                                    match ipc::invoke::<_, FlashWriteOutcome>("flash_apply_preconfig", &ApplyPreconfigArgs { boot_dir: bd, options: opts }).await {
                                        Ok(o) => outcome.set(Some(o)),
                                        Err(e) => err.set(Some(e)),
                                    }
                                    busy.set(false);
                                });
                            }>"Write pre-config to bootfs"</button>
                        </div>
                    </div>

                    <div class="card stack">
                        <div class="row between">
                            <div>
                                <h3>"3. Select Removable SD Card (optional raw flash)"</h3>
                                <div class="sub">"Internal system and boot drives are automatically excluded and blocked."</div>
                            </div>
                            <button class="btn ghost" on:click=move |_| load_disks()>"↻ Refresh drives"</button>
                        </div>
                        {move || match disks.get() {
                            None => view! { <p class="muted">"Scanning removable drives…"</p> }.into_any(),
                            Some(Err(e)) => error_banner(e).into_any(),
                            Some(Ok(list)) if list.is_empty() => view! {
                                <p class="muted">"No removable SD/USB drives detected. Insert an SD card reader and refresh, or apply pre-config to a mounted boot partition above."</p>
                            }.into_any(),
                            Some(Ok(list)) => view! {
                                <div class="grid">
                                    {list.into_iter().map(|d| {
                                        let d_set = d.clone();
                                        let d_cmp = d.id.clone();
                                        let gb = d.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                                        view! {
                                            <button
                                                class="choice-card"
                                                class:selected=move || selected_disk.get().as_ref().map(|x| x.id.as_str()) == Some(d_cmp.as_str())
                                                on:click=move |_| { confirm_id.set(String::new()); selected_disk.set(Some(d_set.clone())); }
                                            >
                                                <b>{format!("{} ({:.1} GiB)", d.name, gb)}</b>
                                                <span class="chip"><b>{d.bus}</b>{format!("{} · id={}", d.path, d.id)}</span>
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any(),
                        }}

                        {move || selected_disk.get().map(|d| {
                            let expected = d.id.clone();
                            let expected_btn = d.id.clone();
                            let path = d.path.clone();
                            view! {
                                <div class="banner error stack">
                                    <b>{format!("Confirm raw flash to {} ({})", d.name, d.path)}</b>
                                    <div class="row">
                                        <input
                                            placeholder=format!("Type `{expected}` to unlock")
                                            prop:value=move || confirm_id.get()
                                            on:input=move |ev| confirm_id.set(event_target_value(&ev))
                                        />
                                        <button
                                            class="btn"
                                            disabled=move || busy.get() || confirm_id.get().trim() != expected_btn || selected_url.get().is_empty()
                                            on:click=move |_| {
                                                busy.set(true);
                                                err.set(None);
                                                let req = FlashWriteRequest {
                                                    image_url: selected_url.get(),
                                                    extract_sha256: selected_sha.get(),
                                                    disk_path: path.clone(),
                                                    confirm_disk_id: confirm_id.get(),
                                                    preconfig: Some(build_opts()),
                                                };
                                                spawn_local(async move {
                                                    match ipc::invoke::<_, FlashWriteOutcome>("flash_write_disk", &WriteDiskArgs { request: req }).await {
                                                        Ok(o) => outcome.set(Some(o)),
                                                        Err(e) => err.set(Some(e)),
                                                    }
                                                    busy.set(false);
                                                });
                                            }
                                        >{move || if busy.get() { "Flashing…" } else { "Flash SD Card" }}</button>
                                    </div>
                                </div>
                            }
                        })}
                    </div>
                </div>
            }.into_any(),
        }}
    }
}
