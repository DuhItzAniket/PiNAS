use crate::icons::{Ico, Icon};
use crate::ipc;
use crate::pages::error_banner;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{DeviceId, ErrorInfo, LogQuery};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FetchLogsArgs {
    device_id: DeviceId,
    query: LogQuery,
}

#[component]
pub fn LogsTab(device_id: DeviceId, unit_filter: RwSignal<String>) -> impl IntoView {
    let priority = RwSignal::new("all".to_string());
    let since = RwSignal::new("boot".to_string());
    let lines = RwSignal::new("150".to_string());
    let output: RwSignal<Option<Result<String, ErrorInfo>>> = RwSignal::new(None);

    let load = move || {
        output.set(None);
        let u = unit_filter.get();
        let p = priority.get();
        let s = since.get();
        let n = lines.get().parse::<u32>().unwrap_or(150);
        let query = LogQuery {
            unit: (!u.trim().is_empty()).then_some(u.trim().to_owned()),
            priority: (p != "all").then_some(p),
            since: (!s.trim().is_empty()).then_some(s),
            lines: n,
        };
        spawn_local(async move {
            let res: Result<String, ErrorInfo> =
                ipc::invoke("fetch_logs", &FetchLogsArgs { device_id, query }).await;
            output.set(Some(res));
        });
    };

    load();

    view! {
        <div class="card stack">
            <div class="row between">
                <div class="row">
                    <input
                        placeholder="Unit (optional, e.g. ssh.service)"
                        style="min-width:220px"
                        prop:value=move || unit_filter.get()
                        on:input=move |ev| unit_filter.set(event_target_value(&ev))
                        on:keydown=move |ev| { if ev.key() == "Enter" { load(); } }
                    />
                    <select on:change=move |ev| priority.set(event_target_value(&ev))>
                        <option value="all">"All levels"</option>
                        <option value="err">"Error+"</option>
                        <option value="warning">"Warning+"</option>
                        <option value="notice">"Notice+"</option>
                        <option value="info">"Info+"</option>
                    </select>
                    <select on:change=move |ev| since.set(event_target_value(&ev))>
                        <option value="boot" selected=true>"This boot"</option>
                        <option value="15 min ago">"Last 15 min"</option>
                        <option value="1 hour ago">"Last hour"</option>
                        <option value="today">"Today"</option>
                        <option value="">"All time"</option>
                    </select>
                    <input
                        style="width:84px"
                        prop:value=move || lines.get()
                        on:input=move |ev| lines.set(event_target_value(&ev))
                    />
                </div>
                <button class="icon-btn" title="Refresh" aria-label="Refresh" on:click=move |_| load()>
                    <Ico icon=Icon::Refresh size=15 />
                </button>
            </div>

            {move || match output.get() {
                None => view! { <p class="muted">"Querying journalctl…"</p> }.into_any(),
                Some(Err(e)) => error_banner(e).into_any(),
                Some(Ok(text)) => {
                    if text.trim().is_empty() {
                        view! { <p class="muted">"No log lines matched this filter."</p> }.into_any()
                    } else {
                        view! { <pre class="log-box">{text}</pre> }.into_any()
                    }
                }
            }}
        </div>
    }
}
