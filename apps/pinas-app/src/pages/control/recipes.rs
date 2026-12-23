use crate::ipc;
use crate::pages::error_banner;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    CompatLevel, DeviceId, ErrorInfo, JobEvent, RecipeAction, RecipeCheckResult, RecipeCheckState,
    RecipeDetail, RecipeParamType, RecipeRunOutcome, RecipeRunRequest, RecipeSummary,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListRecipesArgs {
    board_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DetailArgs {
    recipe_id: String,
    board_id: Option<String>,
    hostname: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckArgs {
    device_id: DeviceId,
    recipe_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RunArgs {
    device_id: DeviceId,
    request: RecipeRunRequest,
}

#[component]
pub fn DeviceRecipesTab(device_id: DeviceId, board_id: Option<String>, hostname: String) -> impl IntoView {
    let recipes: RwSignal<Option<Result<Vec<RecipeSummary>, ErrorInfo>>> = RwSignal::new(None);
    let checks: RwSignal<BTreeMap<String, RecipeCheckResult>> = RwSignal::new(BTreeMap::new());
    let selected: RwSignal<Option<RecipeDetail>> = RwSignal::new(None);
    let param_values: RwSignal<BTreeMap<String, String>> = RwSignal::new(BTreeMap::new());
    let last_outcome: RwSignal<Option<RecipeRunOutcome>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy = RwSignal::new(false);

    let board_for_load = board_id.clone();
    let load_list = move || {
        let bid = board_for_load.clone();
        spawn_local(async move {
            let res: Result<Vec<RecipeSummary>, ErrorInfo> =
                ipc::invoke("list_recipes", &ListRecipesArgs { board_id: bid }).await;
            if let Ok(ref list) = res {
                for r in list {
                    let rid = r.id.clone();
                    spawn_local(async move {
                        if let Ok(chk) = ipc::invoke::<_, RecipeCheckResult>(
                            "check_recipe",
                            &CheckArgs { device_id, recipe_id: rid.clone() },
                        )
                        .await
                        {
                            checks.update(|m| {
                                m.insert(rid, chk);
                            });
                        }
                    });
                }
            }
            recipes.set(Some(res));
        });
    };

    load_list();

    let open_recipe = move |rid: String, bid: Option<String>, host: String| {
        action_err.set(None);
        last_outcome.set(None);
        spawn_local(async move {
            match ipc::invoke::<_, RecipeDetail>(
                "recipe_detail",
                &DetailArgs { recipe_id: rid, board_id: bid, hostname: Some(host) },
            )
            .await
            {
                Ok(detail) => {
                    let mut init = BTreeMap::new();
                    for p in &detail.params {
                        init.insert(p.name.clone(), p.default.clone().unwrap_or_default());
                    }
                    param_values.set(init);
                    selected.set(Some(detail));
                }
                Err(e) => action_err.set(Some(e)),
            }
        });
    };

    let execute = move |recipe_id: String, action: RecipeAction| {
        busy.set(true);
        action_err.set(None);
        let params = param_values.get();
        spawn_local(async move {
            match ipc::invoke::<_, RecipeRunOutcome>(
                "run_recipe",
                &RunArgs {
                    device_id,
                    request: RecipeRunRequest { recipe_id: recipe_id.clone(), action, params },
                },
            )
            .await
            {
                Ok(out) => {
                    last_outcome.set(Some(out));
                    if let Ok(chk) = ipc::invoke::<_, RecipeCheckResult>(
                        "check_recipe",
                        &CheckArgs { device_id, recipe_id: recipe_id.clone() },
                    )
                    .await
                    {
                        checks.update(|m| {
                            m.insert(recipe_id, chk);
                        });
                    }
                }
                Err(e) => action_err.set(Some(e)),
            }
            busy.set(false);
        });
    };

    view! {
        <div class="stack">
            {move || action_err.get().map(error_banner)}

            {move || match recipes.get() {
                None => view! { <p class="muted">"Loading recipes and checking live status on Pi…"</p> }.into_any(),
                Some(Err(e)) => error_banner(e).into_any(),
                Some(Ok(list)) => {
                    let bid_outer = board_id.clone();
                    let host_outer = hostname.clone();
                    view! {
                        <div class="grid">
                            {list.into_iter().map(|r| {
                                let rid_open = r.id.clone();
                                let rid_chk = r.id.clone();
                                let bid_c = bid_outer.clone();
                                let host_c = host_outer.clone();
                                let compat = r.compat.map(|c| match c {
                                    CompatLevel::Compatible => ("ok", "Compatible"),
                                    CompatLevel::Uncertain => ("warn", "Depends on device"),
                                    CompatLevel::Incompatible => ("bad", "Not supported"),
                                });
                                let incompatible = r.compat == Some(CompatLevel::Incompatible);
                                view! {
                                    <div class="card stack">
                                        <div class="row between">
                                            <div>
                                                <h3>{r.name}</h3>
                                                <div class="sub">{format!("{} · v{} · {}", r.id, r.version, r.category)}</div>
                                            </div>
                                            {compat.map(|(cls, label)| view! { <span class=format!("pill {cls}")>{label}</span> })}
                                        </div>
                                        <div>{r.summary}</div>
                                        <div class="row">
                                            {move || checks.get().get(&rid_chk).map(|chk| {
                                                let (cls, label) = match chk.state {
                                                    RecipeCheckState::Applied => ("ok", "Applied"),
                                                    RecipeCheckState::NotApplied => ("", "Not applied"),
                                                    RecipeCheckState::NotApplicable => ("warn", "N/A on this Pi"),
                                                };
                                                view! { <span class=format!("pill {cls} plain")>{label}</span> }
                                            })}
                                            {r.reboot_required.then(|| view! { <span class="pill warn plain">"Reboot required"</span> })}
                                            {r.high_connection_risk.then(|| view! { <span class="pill info plain">"Auto-rollback armed"</span> })}
                                        </div>
                                        <div class="row">
                                            <button class="btn ghost" disabled=incompatible on:click=move |_| open_recipe(rid_open.clone(), bid_c.clone(), host_c.clone())>
                                                "Configure & Run…"
                                            </button>
                                        </div>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                }
            }}

            {move || selected.get().map(|detail| {
                let rid_apply = detail.summary.id.clone();
                let rid_rb = detail.summary.id.clone();
                view! {
                    <div class="card stack">
                        <div class="row between">
                            <div>
                                <h3>{format!("Configure: {}", detail.summary.name)}</h3>
                                <div class="sub">
                                    {format!(
                                        "Snapshot paths: {} · Watchdog: {}",
                                        if detail.snapshot_paths.is_empty() && !detail.snapshots_nm { "none".into() } else { format!("{} path(s){}", detail.snapshot_paths.len(), if detail.snapshots_nm { " + NM profiles" } else { "" }) },
                                        if detail.watchdog_armed { "3-min auto-rollback enabled" } else { "not needed" }
                                    )}
                                </div>
                            </div>
                            <button class="btn ghost" on:click=move |_| selected.set(None)>"Close"</button>
                        </div>

                        <div class="form-grid">
                            {detail.params.into_iter().map(|p| {
                                let name = p.name.clone();
                                let name_in = p.name.clone();
                                let label = p.label.clone();
                                match p.kind {
                                    RecipeParamType::Bool => view! {
                                        <label class="toggle-card row between">
                                            <span>{label}</span>
                                            <input
                                                type="checkbox"
                                                prop:checked=move || param_values.get().get(&name).map(|v| v == "true").unwrap_or(false)
                                                on:change=move |ev| {
                                                    let checked = event_target_checked(&ev);
                                                    param_values.update(|m| { m.insert(name_in.clone(), checked.to_string()); });
                                                }
                                            />
                                        </label>
                                    }.into_any(),
                                    RecipeParamType::Secret => view! {
                                        <label>{label}
                                            <input
                                                type="password"
                                                prop:value=move || param_values.get().get(&name).cloned().unwrap_or_default()
                                                on:input=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    param_values.update(|m| { m.insert(name_in.clone(), v); });
                                                }
                                            />
                                        </label>
                                    }.into_any(),
                                    RecipeParamType::Enum => view! {
                                        <label>{label}
                                            <select on:change=move |ev| {
                                                let v = event_target_value(&ev);
                                                param_values.update(|m| { m.insert(name_in.clone(), v); });
                                            }>
                                                {p.options.into_iter().map(|opt| {
                                                    let sel = param_values.get_untracked().get(&name).map(|v| v == &opt).unwrap_or(false);
                                                    let val = opt.clone();
                                                    view! { <option value=val selected=sel>{opt}</option> }
                                                }).collect_view()}
                                            </select>
                                        </label>
                                    }.into_any(),
                                    _ => view! {
                                        <label>{label}
                                            <input
                                                prop:value=move || param_values.get().get(&name).cloned().unwrap_or_default()
                                                on:input=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    param_values.update(|m| { m.insert(name_in.clone(), v); });
                                                }
                                            />
                                        </label>
                                    }.into_any(),
                                }
                            }).collect_view()}
                        </div>

                        <div class="row">
                            <button class="btn" disabled=move || busy.get() on:click=move |_| execute(rid_apply.clone(), RecipeAction::Apply)>
                                {move || if busy.get() { "Running…" } else { "Apply recipe" }}
                            </button>
                            <button class="btn ghost danger" disabled=move || busy.get() on:click=move |_| execute(rid_rb.clone(), RecipeAction::Rollback)>
                                "Rollback"
                            </button>
                        </div>

                        {move || last_outcome.get().map(|out| {
                            let lines: Vec<String> = out.events.into_iter().map(|ev| match ev {
                                JobEvent::Progress { percent, message } => format!("[{percent}%] {message}"),
                                JobEvent::Log { line } => line,
                                JobEvent::Warn { message } => format!("WARN: {message}"),
                                JobEvent::Result { json } => format!("RESULT: {json}"),
                                JobEvent::Finished { ok } => format!("--- finished (ok={ok}) ---"),
                            }).collect();
                            view! {
                                <div class="stack">
                                    <div class=if out.ok { "banner" } else { "banner error" }>
                                        <b>{out.summary}</b>
                                        {out.reboot_required.then(|| view! { <div class="sub">"Reboot the Pi from Dashboard to activate this change."</div> })}
                                    </div>
                                    <pre class="log-box">{lines.join("\n")}</pre>
                                </div>
                            }
                        })}
                    </div>
                }
            })}
        </div>
    }
}
