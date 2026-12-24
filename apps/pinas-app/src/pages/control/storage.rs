use super::format_bytes;
use crate::icons::{Ico, Icon};
use crate::ipc;
use crate::pages::error_banner;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    BlockDevice, DeviceId, ErrorInfo, FormatDiskRequest, FormatFilesystem, MountRequest, RecipeAction,
    RecipeRunOutcome, RecipeRunRequest, SmartHealth, StorageOverview,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FormatArgs {
    device_id: DeviceId,
    request: FormatDiskRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MountArgs {
    device_id: DeviceId,
    request: MountRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UnmountArgs {
    device_id: DeviceId,
    mountpoint: String,
    remove_fstab: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SmartArgs {
    device_id: DeviceId,
    device_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoveShareArgs {
    device_id: DeviceId,
    share_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RunRecipeArgs {
    device_id: DeviceId,
    request: RecipeRunRequest,
}

#[component]
pub fn StorageTab(device_id: DeviceId) -> impl IntoView {
    let overview: RwSignal<Option<Result<StorageOverview, ErrorInfo>>> = RwSignal::new(None);
    let smart_out: RwSignal<Option<SmartHealth>> = RwSignal::new(None);
    let status_msg: RwSignal<Option<String>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy = RwSignal::new(false);

    // Format drawer state (only reachable for non-system disks!)
    let format_target: RwSignal<Option<BlockDevice>> = RwSignal::new(None);
    let format_fs = RwSignal::new(FormatFilesystem::Ext4);
    let format_label = RwSignal::new("PiNAS".to_string());
    let format_confirm = RwSignal::new(String::new());

    // Mount inline state
    let mount_uuid = RwSignal::new(String::new());
    let mount_target = RwSignal::new("/mnt/nas".to_string());
    let mount_fstab = RwSignal::new(true);

    // Create Samba share state
    let share_name = RwSignal::new("public".to_string());
    let share_path = RwSignal::new("/srv/pinas/public".to_string());
    let share_guest = RwSignal::new(false);
    let share_ro = RwSignal::new(false);
    let share_tm = RwSignal::new(false);
    let share_pass = RwSignal::new(String::new());

    let load = move || {
        overview.set(None);
        spawn_local(async move {
            let res: Result<StorageOverview, ErrorInfo> =
                ipc::invoke("storage_overview", &DeviceIdArgs { device_id }).await;
            overview.set(Some(res));
        });
    };

    load();

    view! {
        <div class="stack">
            <div class="row between">
                <h3 style="margin:0">"Storage"</h3>
                <button class="icon-btn" title="Refresh" aria-label="Refresh" on:click=move |_| load()>
                    <Ico icon=Icon::Refresh size=15 />
                </button>
            </div>

            {move || status_msg.get().map(|m| view! { <div class="banner"><b>{m}</b></div> })}
            {move || action_err.get().map(error_banner)}

            {move || smart_out.get().map(|s| view! {
                <div class=if s.passed == Some(false) { "banner error" } else { "banner" }>
                    <b>{format!("SMART ({}): {}", s.device_path, s.summary)}</b>
                    {s.temperature_c.map(|t| view! { <span class="chip" style="margin-left:8px">{format!("{t} °C")}</span> })}
                    {s.power_on_hours.map(|h| view! { <span class="chip" style="margin-left:8px">{format!("{h} hrs")}</span> })}
                    {s.warning.map(|w| view! { <div class="sub" style="margin-top:4px">{w}</div> })}
                </div>
            })}

            {move || match overview.get() {
                None => view! { <div class="card"><p class="muted">"Scanning disks and shares…"</p></div> }.into_any(),
                Some(Err(e)) => error_banner(e).into_any(),
                Some(Ok(ov)) => {
                    let host_hint = ov.smb_host_hint.clone();
                    view! {
                        <div class="stack">
                            <div class="card stack">
                                <h3>"Disks & Partitions"</h3>
                                <div class="stack">
                                    {ov.disks.into_iter().map(|disk| {
                                        let is_sys = disk.is_system_disk;
                                        let d_smart = disk.path.clone();
                                        let d_fmt = disk.clone();
                                        view! {
                                            <div class="card stack" style="box-shadow:none;background:var(--surface-2)">
                                                <div class="row between">
                                                    <div>
                                                        <b>{format!("{} — {}", disk.path, disk.model.clone().unwrap_or_else(|| disk.name.clone()))}</b>
                                                        <div class="sub">
                                                            {format!(
                                                                "{} · {} · serial: {}",
                                                                format_bytes(disk.size_bytes),
                                                                disk.transport.clone().unwrap_or_else(|| "unknown".into()),
                                                                disk.serial.clone().unwrap_or_else(|| "n/a".into())
                                                            )}
                                                        </div>
                                                    </div>
                                                    <div class="row">
                                                        {if is_sys {
                                                            view! { <span class="pill ok plain">"System Disk (protected)"</span> }.into_any()
                                                        } else {
                                                            view! {
                                                                <button class="btn ghost danger key-btn" on:click=move |_| {
                                                                    format_confirm.set(String::new());
                                                                    format_target.set(Some(d_fmt.clone()));
                                                                }>"Format drive…"</button>
                                                            }.into_any()
                                                        }}
                                                        {disk.smart_capable.then(|| view! {
                                                            <button class="btn ghost key-btn" on:click=move |_| {
                                                                let path = d_smart.clone();
                                                                spawn_local(async move {
                                                                    match ipc::invoke::<_, SmartHealth>("smart_health", &SmartArgs { device_id, device_path: path }).await {
                                                                        Ok(sh) => smart_out.set(Some(sh)),
                                                                        Err(e) => action_err.set(Some(e)),
                                                                    }
                                                                });
                                                            }>"SMART check"</button>
                                                        })}
                                                    </div>
                                                </div>

                                                {(!disk.partitions.is_empty()).then(|| view! {
                                                    <div class="table-wrap">
                                                        <table>
                                                            <thead><tr><th>"Partition"</th><th>"FS"</th><th>"Size"</th><th>"Mount"</th><th>"Actions"</th></tr></thead>
                                                            <tbody>
                                                                {disk.partitions.into_iter().map(|p| {
                                                                    let mp_opt = p.mountpoint.clone();
                                                                    let uuid_opt = p.uuid.clone();
                                                                    let p_sys = p.is_system;
                                                                    view! {
                                                                        <tr>
                                                                            <td><code>{p.path}</code></td>
                                                                            <td>{p.fstype.unwrap_or_else(|| "-".into())}</td>
                                                                            <td>{format_bytes(p.size_bytes)}</td>
                                                                            <td>{p.mountpoint.unwrap_or_else(|| "unmounted".into())}</td>
                                                                            <td>
                                                                                {if p_sys {
                                                                                    view! { <span class="sub">"Protected"</span> }.into_any()
                                                                                } else if let Some(mp) = mp_opt {
                                                                                    view! {
                                                                                        <button class="btn ghost key-btn" disabled=move || busy.get() on:click=move |_| {
                                                                                            let mp = mp.clone();
                                                                                            busy.set(true);
                                                                                            spawn_local(async move {
                                                                                                match ipc::invoke::<_, ()>("unmount_partition", &UnmountArgs { device_id, mountpoint: mp.clone(), remove_fstab: false }).await {
                                                                                                    Ok(()) => { status_msg.set(Some(format!("Unmounted {mp}."))); load(); }
                                                                                                    Err(e) => action_err.set(Some(e)),
                                                                                                }
                                                                                                busy.set(false);
                                                                                            });
                                                                                        }>"Unmount"</button>
                                                                                    }.into_any()
                                                                                } else if let Some(u) = uuid_opt {
                                                                                    view! {
                                                                                        <button class="btn ghost key-btn" on:click=move |_| {
                                                                                            mount_uuid.set(u.clone());
                                                                                        }>"Mount…"</button>
                                                                                    }.into_any()
                                                                                } else {
                                                                                    view! { <span class="sub">"-"</span> }.into_any()
                                                                                }}
                                                                            </td>
                                                                        </tr>
                                                                    }
                                                                }).collect_view()}
                                                            </tbody>
                                                        </table>
                                                    </div>
                                                })}
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>

                                {move || (!mount_uuid.get().is_empty()).then(|| view! {
                                    <div class="banner stack">
                                        <b>{format!("Mount UUID {}", mount_uuid.get())}</b>
                                        <div class="row">
                                            <input prop:value=move || mount_target.get() on:input=move |ev| mount_target.set(event_target_value(&ev)) placeholder="/mnt/nas" />
                                            <label class="row" style="align-items:center">
                                                <input type="checkbox" prop:checked=move || mount_fstab.get() on:change=move |ev| mount_fstab.set(event_target_checked(&ev)) />
                                                <span>"Auto-mount at boot (nofail)"</span>
                                            </label>
                                            <button class="btn" disabled=move || busy.get() on:click=move |_| {
                                                let req = MountRequest {
                                                    uuid: mount_uuid.get(),
                                                    mountpoint: mount_target.get(),
                                                    fstype: "auto".into(),
                                                    owner: None,
                                                    persistent_fstab: mount_fstab.get(),
                                                };
                                                busy.set(true);
                                                spawn_local(async move {
                                                    match ipc::invoke::<_, ()>("mount_partition", &MountArgs { device_id, request: req }).await {
                                                        Ok(()) => {
                                                            status_msg.set(Some("Partition mounted safely.".into()));
                                                            mount_uuid.set(String::new());
                                                            load();
                                                        }
                                                        Err(e) => action_err.set(Some(e)),
                                                    }
                                                    busy.set(false);
                                                });
                                            }>"Mount"</button>
                                            <button class="btn ghost" on:click=move |_| mount_uuid.set(String::new())>"Cancel"</button>
                                        </div>
                                    </div>
                                })}

                                {move || format_target.get().map(|disk| {
                                    let expected_name = disk.name.clone();
                                    let expected_name_btn = disk.name.clone();
                                    let dev_path = disk.path.clone();
                                    let exp_serial = disk.serial.clone();
                                    let exp_size = disk.size_bytes;
                                    view! {
                                        <div class="banner error stack">
                                            <b>{format!("Danger: Erase & Format {} ({})", disk.path, format_bytes(disk.size_bytes))}</b>
                                            <div class="sub">"All data on this external drive will be permanently erased. Type the exact disk name below to confirm."</div>
                                            <div class="form-grid">
                                                <label>"Filesystem"
                                                    <select on:change=move |ev| {
                                                        format_fs.set(if event_target_value(&ev) == "exfat" { FormatFilesystem::Exfat } else { FormatFilesystem::Ext4 });
                                                    }>
                                                        <option value="ext4">"ext4 (recommended for Pi)"</option>
                                                        <option value="exfat">"exFAT (Windows/macOS direct)"</option>
                                                    </select>
                                                </label>
                                                <label>"Label"
                                                    <input prop:value=move || format_label.get() on:input=move |ev| format_label.set(event_target_value(&ev)) />
                                                </label>
                                                <label>{format!("Type `{expected_name}` to confirm")}
                                                    <input prop:value=move || format_confirm.get() on:input=move |ev| format_confirm.set(event_target_value(&ev)) />
                                                </label>
                                            </div>
                                            <div class="row">
                                                <button class="btn ghost" on:click=move |_| format_target.set(None)>"Cancel"</button>
                                                <button class="btn" disabled=move || busy.get() || format_confirm.get().trim() != expected_name_btn on:click=move |_| {
                                                    let req = FormatDiskRequest {
                                                        device_path: dev_path.clone(),
                                                        expected_serial: exp_serial.clone(),
                                                        expected_size_bytes: exp_size,
                                                        filesystem: format_fs.get(),
                                                        label: format_label.get(),
                                                        confirm_device_name: format_confirm.get(),
                                                    };
                                                    busy.set(true);
                                                    spawn_local(async move {
                                                        match ipc::invoke::<_, ()>("format_disk", &FormatArgs { device_id, request: req }).await {
                                                            Ok(()) => {
                                                                status_msg.set(Some("Drive formatted cleanly.".into()));
                                                                format_target.set(None);
                                                                load();
                                                            }
                                                            Err(e) => action_err.set(Some(e)),
                                                        }
                                                        busy.set(false);
                                                    });
                                                }>"Erase & Format"</button>
                                            </div>
                                        </div>
                                    }
                                })}
                            </div>

                            <div class="card stack">
                                <div class="row between">
                                    <div>
                                        <h3>"Samba & Time Machine Shares"</h3>
                                        <div class="sub">"Windows Explorer: \\\\host\\share · macOS Finder: smb://host/share"</div>
                                    </div>
                                    <div class="row">
                                        <span class=if ov.samba_active { "pill ok" } else { "pill" }>
                                            {if ov.samba_active { "smbd active" } else if ov.samba_installed { "smbd stopped" } else { "Samba not installed" }}
                                        </span>
                                        {ov.wsdd_active.then(|| view! { <span class="pill info plain">"wsdd2 discovery"</span> })}
                                    </div>
                                </div>

                                {(!ov.shares.is_empty()).then(|| view! {
                                    <div class="table-wrap">
                                        <table>
                                            <thead><tr><th>"Share"</th><th>"Path"</th><th>"Connect"</th><th>"Flags"</th><th></th></tr></thead>
                                            <tbody>
                                                {ov.shares.into_iter().map(|s| {
                                                    let rm = s.name.clone();
                                                    let win = format!("\\\\{}\\{}", host_hint, s.name);
                                                    let mac = format!("smb://{}/{}", host_hint, s.name);
                                                    view! {
                                                        <tr>
                                                            <td><b>{s.name}</b></td>
                                                            <td><code>{s.path}</code></td>
                                                            <td><code>{win}</code><div class="sub"><code>{mac}</code></div></td>
                                                            <td>
                                                                <div class="row">
                                                                    {s.read_only.then(|| view! { <span class="pill warn plain">"RO"</span> })}
                                                                    {s.guest_ok.then(|| view! { <span class="pill info plain">"Guest"</span> })}
                                                                    {s.time_machine.then(|| view! { <span class="pill ok plain">"Time Machine"</span> })}
                                                                </div>
                                                            </td>
                                                            <td>
                                                                <button class="btn ghost danger key-btn" disabled=move || busy.get() on:click=move |_| {
                                                                    let name = rm.clone();
                                                                    busy.set(true);
                                                                    spawn_local(async move {
                                                                        match ipc::invoke::<_, ()>("samba_remove_share", &RemoveShareArgs { device_id, share_name: name.clone() }).await {
                                                                            Ok(()) => { status_msg.set(Some(format!("Removed share {name}."))); load(); }
                                                                            Err(e) => action_err.set(Some(e)),
                                                                        }
                                                                        busy.set(false);
                                                                    });
                                                                }>"Remove"</button>
                                                            </td>
                                                        </tr>
                                                    }
                                                }).collect_view()}
                                            </tbody>
                                        </table>
                                    </div>
                                })}

                                <div class="form-grid" style="border-top:1px solid var(--border);padding-top:12px">
                                    <label>"Share name"
                                        <input prop:value=move || share_name.get() on:input=move |ev| share_name.set(event_target_value(&ev)) />
                                    </label>
                                    <label>"Folder path on Pi"
                                        <input prop:value=move || share_path.get() on:input=move |ev| share_path.set(event_target_value(&ev)) />
                                    </label>
                                    <label>"Samba password (optional)"
                                        <input type="password" prop:value=move || share_pass.get() on:input=move |ev| share_pass.set(event_target_value(&ev)) />
                                    </label>
                                </div>
                                <div class="row">
                                    <label class="row"><input type="checkbox" prop:checked=move || share_guest.get() on:change=move |ev| share_guest.set(event_target_checked(&ev)) /><span>"Guest access"</span></label>
                                    <label class="row"><input type="checkbox" prop:checked=move || share_ro.get() on:change=move |ev| share_ro.set(event_target_checked(&ev)) /><span>"Read-only"</span></label>
                                    <label class="row"><input type="checkbox" prop:checked=move || share_tm.get() on:change=move |ev| share_tm.set(event_target_checked(&ev)) /><span>"Time Machine"</span></label>
                                    <button class="btn" disabled=move || busy.get() on:click=move |_| {
                                        let mut params = BTreeMap::new();
                                        params.insert("share_name".into(), share_name.get());
                                        params.insert("share_path".into(), share_path.get());
                                        params.insert("guest_ok".into(), share_guest.get().to_string());
                                        params.insert("read_only".into(), share_ro.get().to_string());
                                        params.insert("time_machine".into(), share_tm.get().to_string());
                                        if !share_pass.get().is_empty() {
                                            params.insert("smb_password".into(), share_pass.get());
                                        }
                                        busy.set(true);
                                        action_err.set(None);
                                        spawn_local(async move {
                                            match ipc::invoke::<_, RecipeRunOutcome>(
                                                "run_recipe",
                                                &RunRecipeArgs {
                                                    device_id,
                                                    request: RecipeRunRequest {
                                                        recipe_id: "samba-share".into(),
                                                        action: RecipeAction::Apply,
                                                        params,
                                                    },
                                                },
                                            ).await {
                                                Ok(out) => {
                                                    status_msg.set(Some(out.summary));
                                                    share_pass.set(String::new());
                                                    load();
                                                }
                                                Err(e) => action_err.set(Some(e)),
                                            }
                                            busy.set(false);
                                        });
                                    }>
                                        <Ico icon=Icon::Plus size=14 />
                                        <span>"Save share"</span>
                                    </button>
                                </div>
                            </div>

                            <div class="card stack">
                                <h3>"NFS Exports"</h3>
                                {if ov.nfs_exports.is_empty() {
                                    view! { <div class="sub">"No managed NFS exports."</div> }.into_any()
                                } else {
                                    view! { <pre class="log-box">{ov.nfs_exports.join("\n")}</pre> }.into_any()
                                }}
                            </div>
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
}
