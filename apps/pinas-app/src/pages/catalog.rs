//! Unified Catalog page combining read-only reference lists (`Agents | Recipes | Boards`)
//! with minimal, expandable rows (title + badges only; summary revealed on tap).

use super::{Loaded, fetch, render};
use crate::i18n::{Lang, tr};
use crate::icons::{Ico, Icon};
use crate::ipc::{self, NoArgs};
use crate::sound::{self, Sfx};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    AgentPreset, AgentTransportKind, BoardSummary, Capability, CompatLevel, RecipeSummary, Support,
};
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CatalogTab {
    Agents,
    Recipes,
    Boards,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListRecipesArgs {
    board_id: Option<String>,
}

#[component]
pub fn Catalog() -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let tab = RwSignal::new(CatalogTab::Agents);

    let set_tab = move |next: CatalogTab| {
        if tab.get_untracked() != next {
            sound::play(Sfx::Tap);
            tab.set(next);
        }
    };

    view! {
        <div class="page-head">
            <h1>{move || tr(lang.get(), "nav.catalog")}</h1>
            <div class="segmented" role="tablist" aria-label=move || tr(lang.get(), "nav.catalog")>
                <button
                    role="tab"
                    aria-selected=move || if tab.get() == CatalogTab::Agents { "true" } else { "false" }
                    class:active=move || tab.get() == CatalogTab::Agents
                    on:click=move |_| set_tab(CatalogTab::Agents)
                >{move || tr(lang.get(), "nav.agents")}</button>
                <button
                    role="tab"
                    aria-selected=move || if tab.get() == CatalogTab::Recipes { "true" } else { "false" }
                    class:active=move || tab.get() == CatalogTab::Recipes
                    on:click=move |_| set_tab(CatalogTab::Recipes)
                >{move || tr(lang.get(), "nav.recipes")}</button>
                <button
                    role="tab"
                    aria-selected=move || if tab.get() == CatalogTab::Boards { "true" } else { "false" }
                    class:active=move || tab.get() == CatalogTab::Boards
                    on:click=move |_| set_tab(CatalogTab::Boards)
                >{move || tr(lang.get(), "nav.boards")}</button>
            </div>
        </div>

        <div class="view-stage">
            {move || match tab.get() {
                CatalogTab::Agents => view! { <AgentsList /> }.into_any(),
                CatalogTab::Recipes => view! { <RecipesList /> }.into_any(),
                CatalogTab::Boards => view! { <BoardsTable /> }.into_any(),
            }}
        </div>
    }
}

#[component]
fn AgentsList() -> impl IntoView {
    let presets: Loaded<Vec<AgentPreset>> = fetch("list_agent_presets", NoArgs {});
    render(presets, |list| {
        view! {
            <div class="list-panel">
                {list.into_iter().map(agent_row).collect_view()}
            </div>
        }
    })
}

fn agent_row(p: AgentPreset) -> impl IntoView {
    let (badge_cls, badge_label) = match p.transport {
        AgentTransportKind::AcpStdio => ("ok", "ACP"),
        AgentTransportKind::OpenAiHttp => ("info", "HTTP"),
        AgentTransportKind::InteractiveCli => ("warn", "CLI"),
    };
    let ram_label = if p.min_ram_mb == 0 {
        "Any".to_owned()
    } else if p.min_ram_mb >= 1024 {
        format!("{}G+", p.min_ram_mb / 1024)
    } else {
        format!("{}M+", p.min_ram_mb)
    };
    let target = p.default_command.or(p.default_endpoint);
    view! {
        <details class="catalog-item">
            <summary class="catalog-summary">
                <div class="row between" style="flex:1;min-width:0">
                    <span class="list-row-title">{p.name}</span>
                    <div class="row" style="gap:6px">
                        <span class=format!("pill {badge_cls} plain")>{badge_label}</span>
                        <span class="chip">{ram_label}</span>
                    </div>
                </div>
            </summary>
            <div class="catalog-body">
                <div class="list-row-desc">{p.summary}</div>
                <div class="row" style="margin-top:6px">
                    {target.map(|t| view! { <code class="chip">{t}</code> })}
                    {p.install_recipe.map(|r| view! { <span class="chip">{r}</span> })}
                </div>
            </div>
        </details>
    }
}

#[component]
fn RecipesList() -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let boards: Loaded<Vec<BoardSummary>> = fetch("list_boards", NoArgs {});
    let board = RwSignal::new(Some("pi-zero-2-w".to_string()));
    let recipes: Loaded<Vec<RecipeSummary>> = RwSignal::new(None);

    Effect::new(move |_| {
        let board_id = board.get();
        recipes.set(None);
        spawn_local(async move {
            let r = ipc::invoke("list_recipes", &ListRecipesArgs { board_id }).await;
            recipes.set(Some(r));
        });
    });

    view! {
        <div class="stack">
            <div class="row">
                {move || {
                    boards.get().and_then(Result::ok).map(|list| {
                        let current = board.get_untracked().unwrap_or_default();
                        view! {
                            <select on:change=move |ev| {
                                sound::play(Sfx::Tap);
                                let v = event_target_value(&ev);
                                board.set((!v.is_empty()).then_some(v));
                            }>
                                <option value="" selected=current.is_empty()>{move || tr(lang.get(), "recipes.any_board")}</option>
                                {list
                                    .into_iter()
                                    .map(|b| {
                                        let sel = b.id == current;
                                        view! { <option value=b.id.clone() selected=sel>{b.name}</option> }
                                    })
                                    .collect_view()}
                            </select>
                        }
                    })
                }}
            </div>
            {render(recipes, |list| {
                view! { <div class="list-panel">{list.into_iter().map(recipe_row).collect_view()}</div> }
            })}
        </div>
    }
}

fn recipe_row(r: RecipeSummary) -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let compat = r.compat.map(|c| match c {
        CompatLevel::Compatible => ("ok", "compat.ok"),
        CompatLevel::Uncertain => ("warn", "compat.check"),
        CompatLevel::Incompatible => ("bad", "compat.no"),
    });
    let reasons = r.reasons;
    view! {
        <details class="catalog-item">
            <summary class="catalog-summary">
                <div class="row between" style="flex:1;min-width:0">
                    <div class="row" style="gap:6px">
                        <span class="list-row-title">{r.name}</span>
                        {r.reboot_required.then(|| view! { <span class="pill warn plain">{move || tr(lang.get(), "tag.reboot")}</span> })}
                        {r.high_connection_risk.then(|| view! { <span class="pill info plain">{move || tr(lang.get(), "tag.rollback")}</span> })}
                    </div>
                    {compat.map(|(cls, label_key)| view! { <span class=format!("pill {cls}")>{move || tr(lang.get(), label_key)}</span> })}
                </div>
            </summary>
            <div class="catalog-body">
                <div class="list-row-desc">{r.summary}</div>
                {(!reasons.is_empty()).then(|| view! {
                    <ul class="reasons">{reasons.into_iter().map(|w| view! { <li>{w}</li> }).collect_view()}</ul>
                })}
            </div>
        </details>
    }
}

#[component]
fn BoardsTable() -> impl IntoView {
    let boards: Loaded<Vec<BoardSummary>> = fetch("list_boards", NoArgs {});
    render(boards, |list| {
        view! {
            <div class="card table-wrap">
                <table>
                    <thead>
                        <tr>
                            <th>"Board"</th>
                            <th>"Arch"</th>
                            <th>"RAM"</th>
                            <th>"USB"</th>
                            <th>"Wi-Fi"</th>
                            <th>"AP"</th>
                            <th>"Eth"</th>
                            <th>"NVMe"</th>
                            <th>"Status"</th>
                        </tr>
                    </thead>
                    <tbody>{list.into_iter().map(board_row).collect_view()}</tbody>
                </table>
            </div>
        }
    })
}

fn board_row(b: BoardSummary) -> impl IntoView {
    let lang = expect_context::<RwSignal<Lang>>();
    let cell = move |c: Capability| {
        let s = b.capabilities.iter().find(|x| x.capability == c).map(|x| x.support).unwrap_or(Support::No);
        match s {
            Support::Yes => view! { <td class="yes"><Ico icon=Icon::Check size=14 /></td> }.into_any(),
            Support::No => view! { <td class="no">"-"</td> }.into_any(),
            Support::Depends => view! { <td class="maybe">"~"</td> }.into_any(),
        }
    };
    let arch = b.arch.iter().map(|a| a.as_str()).collect::<Vec<_>>().join(", ");
    let ram = b
        .ram_mb
        .iter()
        .map(|m| if *m >= 1024 { format!("{}G", m / 1024) } else { format!("{m}M") })
        .collect::<Vec<_>>()
        .join("/");
    view! {
        <tr>
            <td><b>{b.name}</b></td>
            <td class="muted">{arch}</td>
            <td>{ram}</td>
            {cell(Capability::UsbGadget)}
            {cell(Capability::Wifi)}
            {cell(Capability::WifiConcurrentAp)}
            {cell(Capability::Ethernet)}
            {cell(Capability::Nvme)}
            <td>{b.verified.then(|| view! { <span class="pill ok plain">{move || tr(lang.get(), "tag.verified")}</span> })}</td>
        </tr>
    }
}
