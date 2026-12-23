use super::{Loaded, fetch, page_head, render};
use crate::ipc::NoArgs;
use leptos::prelude::*;
use pinas_protocol::{AgentPreset, AgentTransportKind};

#[component]
pub fn Agents() -> impl IntoView {
    let presets: Loaded<Vec<AgentPreset>> = fetch("list_agent_presets", NoArgs {});
    view! {
        <div class="page-head">
            {page_head(
                "AI Agents",
                "Bring your own AI agent. ZeroClaw is one built-in preset alongside ACP agents, Ollama, OpenAI-compatible APIs, and custom CLI tools."
            )}
        </div>
        <div class="banner">
            <b>"Pluggable architecture (ADR-0004): "</b>
            "PiNAS does not lock you to a single agent. Interactive chat, profiles, and approval prompts arrive in Phase 4 — pick any backend below and keep full control over what runs on your Pi."
        </div>
        {render(presets, |list| {
            view! {
                <div class="grid">
                    {list.into_iter().map(agent_card).collect_view()}
                </div>
            }
        })}
    }
}

fn agent_card(p: AgentPreset) -> impl IntoView {
    let (badge_cls, badge_label) = match p.transport {
        AgentTransportKind::AcpStdio => ("ok", "ACP over SSH"),
        AgentTransportKind::OpenAiHttp => ("info", "OpenAI-compatible HTTP"),
        AgentTransportKind::InteractiveCli => ("warn", "Interactive CLI"),
    };
    let ram_label = if p.min_ram_mb == 0 {
        "Runs remotely / any Pi".to_owned()
    } else if p.min_ram_mb >= 1024 {
        format!("{} GB+ RAM", p.min_ram_mb / 1024)
    } else {
        format!("{} MB+ RAM", p.min_ram_mb)
    };
    view! {
        <div class="card stack">
            <div class="row between">
                <div>
                    <h3>{p.name}</h3>
                    <div class="sub">{p.id}</div>
                </div>
                <span class=format!("pill {badge_cls} plain")>{badge_label}</span>
            </div>
            <div>{p.summary}</div>
            <div class="row">
                <span class="chip"><b>"RAM"</b>{ram_label}</span>
                {p.install_recipe.map(|r| view! { <span class="chip"><b>"Recipe"</b>{r}</span> })}
            </div>
            <div class="sub">{p.recommended_for}</div>
            {p.default_command.map(|cmd| view! {
                <div class="chip" style="overflow-x:auto"><b>"Default cmd"</b><code>{cmd}</code></div>
            })}
            {p.default_endpoint.map(|ep| view! {
                <div class="chip" style="overflow-x:auto"><b>"Endpoint"</b><code>{ep}</code></div>
            })}
            <div class="row">
                <button class="btn ghost" disabled=true title="Agent chat & profile management arrive in Phase 4">
                    "Configure in Phase 4"
                </button>
            </div>
        </div>
    }
}
