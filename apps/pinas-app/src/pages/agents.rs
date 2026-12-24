use super::{Loaded, fetch, page_head, render};
use crate::ipc::NoArgs;
use leptos::prelude::*;
use pinas_protocol::{AgentPreset, AgentTransportKind};

#[component]
pub fn Agents() -> impl IntoView {
    let presets: Loaded<Vec<AgentPreset>> = fetch("list_agent_presets", NoArgs {});
    view! {
        <div class="page-head">{page_head("Agents")}</div>
        {render(presets, |list| {
            view! {
                <div class="list-panel">
                    {list.into_iter().map(agent_row).collect_view()}
                </div>
            }
        })}
    }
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
        <div class="list-row">
            <div class="row between">
                <div class="row">
                    <span class="list-row-title">{p.name}</span>
                    <span class=format!("pill {badge_cls} plain")>{badge_label}</span>
                    <span class="chip"><b>"RAM"</b>{ram_label}</span>
                </div>
                {p.install_recipe.map(|r| view! { <span class="chip">{r}</span> })}
            </div>
            <div class="list-row-desc">{p.summary}</div>
            {target.map(|t| view! {
                <div class="row"><code class="chip">{t}</code></div>
            })}
        </div>
    }
}
