use crate::icons::{Ico, Icon};
use crate::ipc;
use crate::pages::error_banner;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{DeviceId, ErrorInfo, ExecOutput, ServiceAction, ServiceInfo};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ControlArgs {
    device_id: DeviceId,
    unit: String,
    action: ServiceAction,
}

#[component]
pub fn ServicesTab(device_id: DeviceId, on_open_logs: Callback<String>) -> impl IntoView {
    let services: RwSignal<Option<Result<Vec<ServiceInfo>, ErrorInfo>>> = RwSignal::new(None);
    let filter = RwSignal::new(String::new());
    let state_filter = RwSignal::new("all".to_string());
    let busy_unit: RwSignal<Option<String>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let status_msg: RwSignal<Option<String>> = RwSignal::new(None);

    let load = move || {
        services.set(None);
        spawn_local(async move {
            let res: Result<Vec<ServiceInfo>, ErrorInfo> =
                ipc::invoke("list_services", &DeviceIdArgs { device_id }).await;
            services.set(Some(res));
        });
    };

    let run_action = move |unit: String, action: ServiceAction| {
        busy_unit.set(Some(unit.clone()));
        action_err.set(None);
        status_msg.set(None);
        spawn_local(async move {
            match ipc::invoke::<_, ExecOutput>(
                "control_service",
                &ControlArgs { device_id, unit: unit.clone(), action },
            )
            .await
            {
                Ok(_) => {
                    status_msg.set(Some(format!("{} succeeded for {unit}.", action.as_str())));
                    load();
                }
                Err(e) => action_err.set(Some(e)),
            }
            busy_unit.set(None);
        });
    };

    load();

    view! {
        <div class="card stack">
            <div class="row between">
                <div class="row">
                    <input
                        placeholder="Filter services (e.g. ssh, network)…"
                        prop:value=move || filter.get()
                        on:input=move |ev| filter.set(event_target_value(&ev))
                        style="min-width:240px"
                    />
                    <select on:change=move |ev| state_filter.set(event_target_value(&ev))>
                        <option value="all">"All states"</option>
                        <option value="active">"Active"</option>
                        <option value="failed">"Failed"</option>
                        <option value="inactive">"Inactive"</option>
                    </select>
                </div>
                <button class="icon-btn" title="Refresh" aria-label="Refresh" on:click=move |_| load()>
                    <Ico icon=Icon::Refresh size=15 />
                </button>
            </div>

            {move || status_msg.get().map(|m| view! { <div class="banner"><b>{m}</b></div> })}
            {move || action_err.get().map(error_banner)}

            {move || match services.get() {
                None => view! { <p class="muted">"Loading systemd services…"</p> }.into_any(),
                Some(Err(e)) => error_banner(e).into_any(),
                Some(Ok(list)) => {
                    let q = filter.get().to_lowercase();
                    let st = state_filter.get();
                    let filtered: Vec<ServiceInfo> = list
                        .into_iter()
                        .filter(|s| st == "all" || s.active_state == st)
                        .filter(|s| {
                            q.is_empty()
                                || s.unit.to_lowercase().contains(&q)
                                || s.description.to_lowercase().contains(&q)
                        })
                        .collect();

                    view! {
                        <div class="table-wrap">
                            <table>
                                <thead>
                                    <tr>
                                        <th>"Unit"</th>
                                        <th>"Status"</th>
                                        <th>"Description"</th>
                                        <th>"Actions"</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {filtered.into_iter().map(|s| {
                                        let cls = match s.active_state.as_str() {
                                            "active" => "ok",
                                            "failed" => "bad",
                                            "activating" | "reloading" => "info",
                                            _ => "",
                                        };
                                        let u_start = s.unit.clone();
                                        let u_stop = s.unit.clone();
                                        let u_restart = s.unit.clone();
                                        let u_enable = s.unit.clone();
                                        let u_disable = s.unit.clone();
                                        let u_logs = s.unit.clone();
                                        let is_busy = busy_unit.get().as_deref() == Some(s.unit.as_str());
                                        view! {
                                            <tr>
                                                <td><code>{s.unit.clone()}</code></td>
                                                <td><span class=format!("pill {cls}")>{format!("{} ({})", s.active_state, s.sub_state)}</span></td>
                                                <td class="muted" style="max-width:340px;white-space:normal">{s.description}</td>
                                                <td>
                                                    <div class="row">
                                                        <button class="btn ghost key-btn" disabled=is_busy on:click=move |_| run_action(u_start.clone(), ServiceAction::Start)>"Start"</button>
                                                        <button class="btn ghost key-btn" disabled=is_busy on:click=move |_| run_action(u_stop.clone(), ServiceAction::Stop)>"Stop"</button>
                                                        <button class="btn ghost key-btn" disabled=is_busy on:click=move |_| run_action(u_restart.clone(), ServiceAction::Restart)>"Restart"</button>
                                                        <button class="btn ghost key-btn" disabled=is_busy on:click=move |_| run_action(u_enable.clone(), ServiceAction::Enable)>"Enable"</button>
                                                        <button class="btn ghost key-btn" disabled=is_busy on:click=move |_| run_action(u_disable.clone(), ServiceAction::Disable)>"Disable"</button>
                                                        <button class="btn ghost key-btn" on:click=move |_| on_open_logs.run(u_logs.clone())>"Logs"</button>
                                                    </div>
                                                </td>
                                            </tr>
                                        }
                                    }).collect_view()}
                                </tbody>
                            </table>
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
}
