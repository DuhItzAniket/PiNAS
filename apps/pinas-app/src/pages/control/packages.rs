use crate::ipc::{self, NoArgs};
use crate::pages::{Loaded, error_banner, fetch};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{DeviceId, ErrorInfo, ExecOutput, PackageSummary, RecommendedApp};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchArgs {
    device_id: DeviceId,
    query: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PkgArgs {
    device_id: DeviceId,
    package: String,
}

#[component]
pub fn PackagesTab(device_id: DeviceId) -> impl IntoView {
    let recommended: Loaded<Vec<RecommendedApp>> = fetch("recommended_apps", NoArgs {});
    let query = RwSignal::new(String::new());
    let results: RwSignal<Option<Result<Vec<PackageSummary>, ErrorInfo>>> = RwSignal::new(None);
    let busy = RwSignal::new(false);
    let output_title = RwSignal::new(String::new());
    let output_text = RwSignal::new(String::new());
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);

    let run_search = move || {
        let q = query.get();
        if q.trim().is_empty() {
            return;
        }
        results.set(None);
        spawn_local(async move {
            let res: Result<Vec<PackageSummary>, ErrorInfo> =
                ipc::invoke("apt_search", &SearchArgs { device_id, query: q }).await;
            results.set(Some(res));
        });
    };

    let run_cmd = move |title: String, cmd: &'static str, package: Option<String>| {
        busy.set(true);
        action_err.set(None);
        output_title.set(title);
        output_text.set("Running…".into());
        spawn_local(async move {
            let res: Result<ExecOutput, ErrorInfo> = match package {
                Some(pkg) => ipc::invoke(cmd, &PkgArgs { device_id, package: pkg }).await,
                None => ipc::invoke(cmd, &DeviceIdArgs { device_id }).await,
            };
            match res {
                Ok(out) => {
                    let combined = format!("{}\n{}", out.stdout.trim(), out.stderr.trim()).trim().to_owned();
                    output_text.set(if combined.is_empty() {
                        format!("Finished with exit code {}.", out.exit_code)
                    } else {
                        combined
                    });
                }
                Err(e) => {
                    output_text.set(String::new());
                    action_err.set(Some(e));
                }
            }
            busy.set(false);
        });
    };

    view! {
        <div class="stack">
            <div class="card stack">
                <div class="row between">
                    <div>
                        <h3>"System updates (apt)"</h3>
                        <div class="sub">"Refresh package lists and install Debian/Raspberry Pi OS security updates."</div>
                    </div>
                    <div class="row">
                        <button
                            class="btn ghost"
                            disabled=move || busy.get()
                            on:click=move |_| run_cmd("apt-get update".into(), "apt_update", None)
                        >"Check updates"</button>
                        <button
                            class="btn"
                            disabled=move || busy.get()
                            on:click=move |_| run_cmd("apt-get upgrade -y".into(), "apt_upgrade", None)
                        >"Upgrade packages"</button>
                    </div>
                </div>
                {move || action_err.get().map(error_banner)}
                {move || (!output_text.get().is_empty()).then(|| view! {
                    <div class="stack">
                        <div class="sub">{output_title.get()}</div>
                        <pre class="log-box">{output_text.get()}</pre>
                    </div>
                })}
            </div>

            <div class="card stack">
                <h3>"Search packages"</h3>
                <div class="row">
                    <input
                        placeholder="Search apt (e.g. nginx, htop, samba)…"
                        style="flex:1;min-width:220px"
                        prop:value=move || query.get()
                        on:input=move |ev| query.set(event_target_value(&ev))
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" { run_search(); }
                        }
                    />
                    <button class="btn ghost" on:click=move |_| run_search()>"Search"</button>
                </div>
                {move || match results.get() {
                    None => view! { <div></div> }.into_any(),
                    Some(Err(e)) => error_banner(e).into_any(),
                    Some(Ok(list)) => {
                        if list.is_empty() {
                            view! { <p class="muted">"No matching packages found."</p> }.into_any()
                        } else {
                            view! {
                                <div class="table-wrap">
                                    <table>
                                        <thead><tr><th>"Package"</th><th>"Status"</th><th>"Summary"</th><th>"Action"</th></tr></thead>
                                        <tbody>
                                            {list.into_iter().map(|p| {
                                                let pkg_i = p.name.clone();
                                                let pkg_r = p.name.clone();
                                                view! {
                                                    <tr>
                                                        <td><code>{p.name}</code></td>
                                                        <td>
                                                            {if p.installed {
                                                                view! { <span class="pill ok">{p.version.unwrap_or_else(|| "installed".into())}</span> }.into_any()
                                                            } else {
                                                                view! { <span class="pill plain">"Available"</span> }.into_any()
                                                            }}
                                                        </td>
                                                        <td class="muted" style="white-space:normal">{p.summary}</td>
                                                        <td>
                                                            {if p.installed {
                                                                view! {
                                                                    <button class="btn ghost danger key-btn" disabled=move || busy.get()
                                                                        on:click=move |_| run_cmd(format!("Remove {pkg_r}"), "apt_remove", Some(pkg_r.clone()))>
                                                                        "Remove"
                                                                    </button>
                                                                }.into_any()
                                                            } else {
                                                                view! {
                                                                    <button class="btn key-btn" disabled=move || busy.get()
                                                                        on:click=move |_| run_cmd(format!("Install {pkg_i}"), "apt_install", Some(pkg_i.clone()))>
                                                                        "Install"
                                                                    </button>
                                                                }.into_any()
                                                            }}
                                                        </td>
                                                    </tr>
                                                }
                                            }).collect_view()}
                                        </tbody>
                                    </table>
                                </div>
                            }.into_any()
                        }
                    }
                }}
            </div>

            <div class="stack">
                <h3>"Recommended apps"</h3>
                {move || match recommended.get() {
                    None => view! { <p class="muted">"Loading…"</p> }.into_any(),
                    Some(Err(e)) => error_banner(e).into_any(),
                    Some(Ok(list)) => view! {
                        <div class="grid">
                            {list.into_iter().map(|app| {
                                let pkg = app.package.clone();
                                let label = app.name.clone();
                                view! {
                                    <div class="card stack">
                                        <div class="row between">
                                            <div>
                                                <h3>{app.name}</h3>
                                                <div class="sub">{app.category}</div>
                                            </div>
                                            <span class="chip">{app.package}</span>
                                        </div>
                                        <div>{app.summary}</div>
                                        <div class="row">
                                            <button class="btn ghost" disabled=move || busy.get()
                                                on:click=move |_| run_cmd(format!("Install {label}"), "apt_install", Some(pkg.clone()))>
                                                "Install"
                                            </button>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any(),
                }}
            </div>
        </div>
    }
}
