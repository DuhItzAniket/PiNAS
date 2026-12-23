use crate::ipc;
use crate::pages::error_banner;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{BootConfig, BootToggle, DeviceId, ErrorInfo, SystemSettings};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveBootArgs {
    device_id: DeviceId,
    raw: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RestoreBootArgs {
    device_id: DeviceId,
    backup_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HostnameArgs {
    device_id: DeviceId,
    hostname: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimezoneArgs {
    device_id: DeviceId,
    timezone: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WifiCountryArgs {
    device_id: DeviceId,
    country_code: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PasswordArgs {
    device_id: DeviceId,
    new_password: String,
}

fn update_toggle_in_raw(raw: &str, toggle: &BootToggle, enabled: bool) -> String {
    let directive = match toggle.key.as_str() {
        "i2c" => "dtparam=i2c_arm=on",
        "spi" => "dtparam=spi=on",
        "uart" => "enable_uart=1",
        "audio" => "dtparam=audio=on",
        "camera" => "camera_auto_detect=1",
        "arm_boost" => "arm_boost=1",
        "usb_gadget" => "dtoverlay=dwc2,dr_mode=peripheral",
        _ => return raw.to_owned(),
    };
    let prefix = directive.split('=').take(2).collect::<Vec<_>>().join("=");
    let mut lines: Vec<String> = raw
        .lines()
        .filter(|l| {
            let t = l.trim();
            if t == directive {
                return false;
            }
            if toggle.key == "usb_gadget" && t.starts_with("dtoverlay=dwc2") {
                return false;
            }
            if (toggle.key == "i2c" || toggle.key == "spi" || toggle.key == "audio")
                && t.starts_with(&prefix)
                && !t.starts_with('#')
            {
                return false;
            }
            true
        })
        .map(str::to_owned)
        .collect();
    if enabled {
        let last_sec = lines.iter().map(|l| l.trim()).rfind(|l| l.starts_with('[') && l.ends_with(']'));
        if last_sec != Some("[all]") {
            lines.push("[all]".to_owned());
        }
        lines.push(directive.to_owned());
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

#[component]
pub fn SystemTab(device_id: DeviceId) -> impl IntoView {
    let boot: RwSignal<Option<Result<BootConfig, ErrorInfo>>> = RwSignal::new(None);
    let raw_edit = RwSignal::new(String::new());
    let toggles_edit: RwSignal<Vec<BootToggle>> = RwSignal::new(Vec::new());
    let settings: RwSignal<Option<Result<SystemSettings, ErrorInfo>>> = RwSignal::new(None);
    let hostname_in = RwSignal::new(String::new());
    let timezone_in = RwSignal::new(String::new());
    let wifi_cc_in = RwSignal::new(String::new());
    let pw_in = RwSignal::new(String::new());
    let pw_confirm = RwSignal::new(String::new());
    let status_msg: RwSignal<Option<String>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy = RwSignal::new(false);

    let load_all = move || {
        boot.set(None);
        settings.set(None);
        spawn_local(async move {
            let b: Result<BootConfig, ErrorInfo> =
                ipc::invoke("read_boot_config", &DeviceIdArgs { device_id }).await;
            if let Ok(ref cfg) = b {
                raw_edit.set(cfg.raw.clone());
                toggles_edit.set(cfg.toggles.clone());
            }
            boot.set(Some(b));
        });
        spawn_local(async move {
            let s: Result<SystemSettings, ErrorInfo> =
                ipc::invoke("read_system_settings", &DeviceIdArgs { device_id }).await;
            if let Ok(ref sys) = s {
                hostname_in.set(sys.hostname.clone());
                timezone_in.set(sys.timezone.clone());
                wifi_cc_in.set(sys.wifi_country.clone().unwrap_or_default());
            }
            settings.set(Some(s));
        });
    };

    load_all();

    let save_boot = move || {
        busy.set(true);
        action_err.set(None);
        status_msg.set(None);
        let raw = raw_edit.get();
        spawn_local(async move {
            match ipc::invoke::<_, BootConfig>("save_boot_config", &SaveBootArgs { device_id, raw }).await {
                Ok(cfg) => {
                    raw_edit.set(cfg.raw.clone());
                    toggles_edit.set(cfg.toggles.clone());
                    boot.set(Some(Ok(cfg)));
                    status_msg.set(Some(
                        "Saved config.txt (previous version backed up). Reboot to apply boot changes.".into(),
                    ));
                }
                Err(e) => action_err.set(Some(e)),
            }
            busy.set(false);
        });
    };

    view! {
        <div class="stack">
            {move || status_msg.get().map(|m| view! { <div class="banner"><b>{m}</b></div> })}
            {move || action_err.get().map(error_banner)}

            <div class="card stack">
                <div class="row between">
                    <div>
                        <h3>"OS Settings"</h3>
                        <div class="sub">"Hostname, timezone, Wi-Fi country, and login password."</div>
                    </div>
                    <button class="btn ghost" on:click=move |_| load_all()>"↻ Refresh"</button>
                </div>

                {move || match settings.get() {
                    None => view! { <p class="muted">"Reading OS settings…"</p> }.into_any(),
                    Some(Err(e)) => error_banner(e).into_any(),
                    Some(Ok(_)) => view! {
                        <div class="form-grid">
                            <div class="stack">
                                <label>"Hostname"
                                    <input prop:value=move || hostname_in.get() on:input=move |ev| hostname_in.set(event_target_value(&ev)) />
                                </label>
                                <button class="btn ghost" disabled=move || busy.get() on:click=move |_| {
                                    let h = hostname_in.get();
                                    busy.set(true);
                                    action_err.set(None);
                                    spawn_local(async move {
                                        match ipc::invoke::<_, SystemSettings>("set_hostname", &HostnameArgs { device_id, hostname: h }).await {
                                            Ok(s) => {
                                                status_msg.set(Some(format!("Hostname updated to {}.", s.hostname)));
                                                settings.set(Some(Ok(s)));
                                            }
                                            Err(e) => action_err.set(Some(e)),
                                        }
                                        busy.set(false);
                                    });
                                }>"Save hostname"</button>
                            </div>

                            <div class="stack">
                                <label>"Timezone (IANA)"
                                    <input placeholder="Asia/Kolkata" prop:value=move || timezone_in.get() on:input=move |ev| timezone_in.set(event_target_value(&ev)) />
                                </label>
                                <button class="btn ghost" disabled=move || busy.get() on:click=move |_| {
                                    let tz = timezone_in.get();
                                    busy.set(true);
                                    action_err.set(None);
                                    spawn_local(async move {
                                        match ipc::invoke::<_, SystemSettings>("set_timezone", &TimezoneArgs { device_id, timezone: tz }).await {
                                            Ok(s) => {
                                                status_msg.set(Some(format!("Timezone updated to {}.", s.timezone)));
                                                settings.set(Some(Ok(s)));
                                            }
                                            Err(e) => action_err.set(Some(e)),
                                        }
                                        busy.set(false);
                                    });
                                }>"Save timezone"</button>
                            </div>

                            <div class="stack">
                                <label>"Wi-Fi Country (ISO 2-letter)"
                                    <input placeholder="IN" maxlength="2" prop:value=move || wifi_cc_in.get() on:input=move |ev| wifi_cc_in.set(event_target_value(&ev)) />
                                </label>
                                <button class="btn ghost" disabled=move || busy.get() on:click=move |_| {
                                    let cc = wifi_cc_in.get();
                                    busy.set(true);
                                    action_err.set(None);
                                    spawn_local(async move {
                                        match ipc::invoke::<_, SystemSettings>("set_wifi_country", &WifiCountryArgs { device_id, country_code: cc }).await {
                                            Ok(s) => {
                                                status_msg.set(Some(format!("Wi-Fi country set to {}.", s.wifi_country.clone().unwrap_or_default())));
                                                settings.set(Some(Ok(s)));
                                            }
                                            Err(e) => action_err.set(Some(e)),
                                        }
                                        busy.set(false);
                                    });
                                }>"Save country"</button>
                            </div>
                        </div>
                    }.into_any(),
                }}

                <hr class="sep" />
                <div class="form-grid">
                    <label>"New login password"
                        <input type="password" prop:value=move || pw_in.get() on:input=move |ev| pw_in.set(event_target_value(&ev)) />
                    </label>
                    <label>"Confirm new password"
                        <input type="password" prop:value=move || pw_confirm.get() on:input=move |ev| pw_confirm.set(event_target_value(&ev)) />
                    </label>
                    <div class="row" style="align-items:flex-end">
                        <button class="btn ghost danger" disabled=move || busy.get() || pw_in.get().is_empty() on:click=move |_| {
                            let p1 = pw_in.get();
                            let p2 = pw_confirm.get();
                            if p1 != p2 {
                                action_err.set(Some(ErrorInfo::new(pinas_protocol::ErrorKind::InvalidInput, "Passwords do not match.", None)));
                                return;
                            }
                            busy.set(true);
                            action_err.set(None);
                            spawn_local(async move {
                                match ipc::invoke::<_, ()>("change_user_password", &PasswordArgs { device_id, new_password: p1 }).await {
                                    Ok(()) => {
                                        pw_in.set(String::new());
                                        pw_confirm.set(String::new());
                                        status_msg.set(Some("Password changed successfully (vault updated if sudo password was saved).".into()));
                                    }
                                    Err(e) => action_err.set(Some(e)),
                                }
                                busy.set(false);
                            });
                        }>"Change password"</button>
                    </div>
                </div>
            </div>

            <div class="card stack">
                <div class="row between">
                    <div>
                        <h3>"Boot config (config.txt)"</h3>
                        <div class="sub">"Every save automatically creates a timestamped backup under /var/lib/pinas/backups/."</div>
                    </div>
                    <button class="btn" disabled=move || busy.get() on:click=move |_| save_boot()>"Save config.txt"</button>
                </div>

                {move || match boot.get() {
                    None => view! { <p class="muted">"Reading config.txt…"</p> }.into_any(),
                    Some(Err(e)) => error_banner(e).into_any(),
                    Some(Ok(cfg)) => view! {
                        <div class="stack">
                            <div class="chip"><b>"Active file"</b>{cfg.path}</div>
                            <div class="grid">
                                {move || toggles_edit.get().into_iter().enumerate().map(|(idx, t)| {
                                    let t_clone = t.clone();
                                    view! {
                                        <label class="toggle-card row between">
                                            <div>
                                                <b>{t.label}</b>
                                                <div class="sub">{t.description}</div>
                                            </div>
                                            <input
                                                type="checkbox"
                                                prop:checked=t.enabled
                                                on:change=move |ev| {
                                                    let checked = event_target_checked(&ev);
                                                    raw_edit.update(|r| *r = update_toggle_in_raw(r, &t_clone, checked));
                                                    toggles_edit.update(|v| {
                                                        if let Some(item) = v.get_mut(idx) {
                                                            item.enabled = checked;
                                                        }
                                                    });
                                                }
                                            />
                                        </label>
                                    }
                                }).collect_view()}
                            </div>

                            <label>"Raw config.txt"
                                <textarea
                                    class="editor-box"
                                    prop:value=move || raw_edit.get()
                                    on:input=move |ev| raw_edit.set(event_target_value(&ev))
                                ></textarea>
                            </label>

                            {(!cfg.backups.is_empty()).then(|| view! {
                                <div class="stack">
                                    <div class="sub">"Saved backups (click to restore)"</div>
                                    <div class="row">
                                        {cfg.backups.into_iter().map(|bk| {
                                            let bk_c = bk.clone();
                                            view! {
                                                <button class="btn ghost key-btn" disabled=move || busy.get() on:click=move |_| {
                                                    let name = bk_c.clone();
                                                    busy.set(true);
                                                    action_err.set(None);
                                                    spawn_local(async move {
                                                        match ipc::invoke::<_, BootConfig>("restore_boot_config", &RestoreBootArgs { device_id, backup_name: name.clone() }).await {
                                                            Ok(new_cfg) => {
                                                                raw_edit.set(new_cfg.raw.clone());
                                                                toggles_edit.set(new_cfg.toggles.clone());
                                                                boot.set(Some(Ok(new_cfg)));
                                                                status_msg.set(Some(format!("Restored backup {name}.")));
                                                            }
                                                            Err(e) => action_err.set(Some(e)),
                                                        }
                                                        busy.set(false);
                                                    });
                                                }>{format!("Restore {bk}")}</button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            })}
                        </div>
                    }.into_any(),
                }}
            </div>
        </div>
    }
}
