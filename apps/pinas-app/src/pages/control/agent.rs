use crate::ipc::{self, NoArgs};
use crate::pages::{Loaded, error_banner, fetch};
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{
    AgentChatMessage, AgentChatReply, AgentChatRequest, AgentPreset, AgentProbeResult, AgentProfile,
    AgentTransportKind, DeviceId, ErrorInfo, SaveAgentProfileRequest,
};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceIdArgs {
    device_id: DeviceId,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveArgs {
    request: SaveAgentProfileRequest,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileArgs {
    device_id: DeviceId,
    profile_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatArgs {
    device_id: DeviceId,
    request: AgentChatRequest,
}

#[component]
pub fn AgentTab(device_id: DeviceId, on_open_terminal: Callback<()>) -> impl IntoView {
    let presets: Loaded<Vec<AgentPreset>> = fetch("list_agent_presets", NoArgs {});
    let profiles: RwSignal<Option<Result<Vec<AgentProfile>, ErrorInfo>>> = RwSignal::new(None);
    let selected_id = RwSignal::new("zeroclaw".to_string());
    let probe_res: RwSignal<Option<Result<AgentProbeResult, ErrorInfo>>> = RwSignal::new(None);
    let status_out: RwSignal<Option<String>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);
    let busy = RwSignal::new(false);

    // Add / edit profile drawer state
    let show_form = RwSignal::new(false);
    let form_preset = RwSignal::new("zeroclaw".to_string());
    let form_name = RwSignal::new("ZeroClaw".to_string());
    let form_transport = RwSignal::new(AgentTransportKind::AcpStdio);
    let form_command = RwSignal::new("~/.cargo/bin/zeroclaw acp".to_string());
    let form_endpoint = RwSignal::new("http://127.0.0.1:11434/v1".to_string());
    let form_model = RwSignal::new(String::new());
    let form_tunnel = RwSignal::new(false);
    let form_key = RwSignal::new(String::new());

    // Unified chat state
    let messages: RwSignal<Vec<AgentChatMessage>> = RwSignal::new(Vec::new());
    let session_id: RwSignal<Option<String>> = RwSignal::new(None);
    let prompt_in = RwSignal::new(String::new());
    let sending = RwSignal::new(false);

    let load_profiles = move || {
        spawn_local(async move {
            let res: Result<Vec<AgentProfile>, ErrorInfo> =
                ipc::invoke("list_agent_profiles", &DeviceIdArgs { device_id }).await;
            if let Ok(ref list) = res
                && let Some(first) = list.first()
                && selected_id.get_untracked() == "zeroclaw"
            {
                selected_id.set(first.id.clone());
            }
            profiles.set(Some(res));
        });
    };

    load_profiles();

    let send_chat = move || {
        let text = prompt_in.get().trim().to_owned();
        if text.is_empty() || sending.get_untracked() {
            return;
        }
        prompt_in.set(String::new());
        action_err.set(None);
        messages.update(|m| m.push(AgentChatMessage { role: "user".into(), content: text }));
        let hist = messages.get_untracked();
        let pid = selected_id.get_untracked();
        let sid = session_id.get_untracked();
        sending.set(true);
        spawn_local(async move {
            match ipc::invoke::<_, AgentChatReply>(
                "agent_chat",
                &ChatArgs {
                    device_id,
                    request: AgentChatRequest { profile_id: pid, session_id: sid, messages: hist },
                },
            )
            .await
            {
                Ok(reply) => {
                    session_id.set(Some(reply.session_id));
                    messages.update(|m| {
                        m.push(AgentChatMessage { role: "assistant".into(), content: reply.reply })
                    });
                }
                Err(e) => action_err.set(Some(e)),
            }
            sending.set(false);
        });
    };

    let apply_preset_to_form = move |pid: String| {
        if let Some(Ok(list)) = presets.get_untracked()
            && let Some(p) = list.into_iter().find(|x| x.id == pid)
        {
            form_preset.set(p.id.clone());
            form_name.set(p.name);
            form_transport.set(p.transport);
            form_command.set(p.default_command.unwrap_or_default());
            form_endpoint.set(p.default_endpoint.unwrap_or_default());
            form_tunnel.set(p.id == "ollama");
        }
    };

    view! {
        <div class="stack">
            <div class="card stack">
                <div class="row between">
                    <div>
                        <h3 style="margin:0">"AI Agent Selector"</h3>
                        <div class="sub">"Choose ZeroClaw, any ACP agent, Ollama, an OpenAI-compatible API, or a custom CLI."</div>
                    </div>
                    <button class="btn ghost" on:click=move |_| show_form.update(|v| *v = !*v)>
                        {move || if show_form.get() { "Close editor" } else { "＋ Add profile" }}
                    </button>
                </div>

                <div class="row">
                    <select
                        style="min-width:240px"
                        prop:value=move || selected_id.get()
                        on:change=move |ev| {
                            selected_id.set(event_target_value(&ev));
                            session_id.set(None);
                            probe_res.set(None);
                        }
                    >
                        <option value="zeroclaw">"ZeroClaw (built-in preset)"</option>
                        <option value="generic-acp">"Generic ACP Agent (preset)"</option>
                        <option value="ollama">"Ollama via SSH tunnel (preset)"</option>
                        <option value="openai-compatible">"OpenAI-Compatible API (preset)"</option>
                        <option value="custom-cli">"Custom CLI (preset)"</option>
                        {move || profiles.get().and_then(Result::ok).unwrap_or_default().into_iter().map(|p| {
                            let label = format!("{} (saved{})", p.name, if p.is_default { ", default" } else { "" });
                            view! { <option value=p.id>{label}</option> }
                        }).collect_view()}
                    </select>

                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| {
                        busy.set(true);
                        probe_res.set(None);
                        action_err.set(None);
                        let pid = selected_id.get();
                        spawn_local(async move {
                            let res: Result<AgentProbeResult, ErrorInfo> =
                                ipc::invoke("agent_probe", &ProfileArgs { device_id, profile_id: pid }).await;
                            probe_res.set(Some(res));
                            busy.set(false);
                        });
                    }>"Test connection"</button>

                    <button class="btn ghost" on:click=move |_| {
                        let pid = selected_id.get();
                        spawn_local(async move {
                            match ipc::invoke::<_, String>("zeroclaw_status", &DeviceIdArgs { device_id }).await {
                                Ok(txt) => status_out.set(Some(txt)),
                                Err(e) => action_err.set(Some(e)),
                            }
                            let _ = pid;
                        });
                    }>"ZeroClaw status"</button>

                    <button class="btn ghost" on:click=move |_| on_open_terminal.run(())>"Open Terminal"</button>
                </div>

                {move || probe_res.get().map(|r| match r {
                    Ok(p) => view! {
                        <div class=if p.ok { "banner" } else { "banner error" }>
                            <b>{if p.ok { "Connected: " } else { "Probe failed: " }}</b>
                            <span>{p.details}</span>
                        </div>
                    }.into_any(),
                    Err(e) => error_banner(e).into_any(),
                })}

                {move || status_out.get().map(|txt| view! {
                    <pre class="log-box">{txt}</pre>
                })}

                {move || show_form.get().then(|| view! {
                    <div class="stack" style="border-top:1px solid var(--border);padding-top:12px">
                        <div class="form-grid">
                            <label>"Preset"
                                <select on:change=move |ev| apply_preset_to_form(event_target_value(&ev))>
                                    {move || presets.get().and_then(Result::ok).unwrap_or_default().into_iter().map(|p| {
                                        let sel = form_preset.get_untracked() == p.id;
                                        view! { <option value=p.id selected=sel>{p.name}</option> }
                                    }).collect_view()}
                                </select>
                            </label>
                            <label>"Profile name"
                                <input prop:value=move || form_name.get() on:input=move |ev| form_name.set(event_target_value(&ev)) />
                            </label>
                            <label>"Model (optional)"
                                <input placeholder="e.g. llama3.2:1b" prop:value=move || form_model.get() on:input=move |ev| form_model.set(event_target_value(&ev)) />
                            </label>
                        </div>

                        {move || match form_transport.get() {
                            AgentTransportKind::AcpStdio | AgentTransportKind::InteractiveCli => view! {
                                <label>"Command run over SSH"
                                    <input prop:value=move || form_command.get() on:input=move |ev| form_command.set(event_target_value(&ev)) />
                                </label>
                            }.into_any(),
                            AgentTransportKind::OpenAiHttp => view! {
                                <div class="form-grid">
                                    <label>"OpenAI-compatible base URL"
                                        <input prop:value=move || form_endpoint.get() on:input=move |ev| form_endpoint.set(event_target_value(&ev)) />
                                    </label>
                                    <label>"API key (stored in OS keychain)"
                                        <input type="password" prop:value=move || form_key.get() on:input=move |ev| form_key.set(event_target_value(&ev)) />
                                    </label>
                                    <label class="row" style="align-items:center">
                                        <input type="checkbox" prop:checked=move || form_tunnel.get() on:change=move |ev| form_tunnel.set(event_target_checked(&ev)) />
                                        <span>"Tunnel through SSH (0 open ports)"</span>
                                    </label>
                                </div>
                            }.into_any(),
                        }}

                        <div class="row">
                            <button class="btn" disabled=move || busy.get() on:click=move |_| {
                                busy.set(true);
                                action_err.set(None);
                                let req = SaveAgentProfileRequest {
                                    id: None,
                                    device_id,
                                    preset_id: form_preset.get(),
                                    name: form_name.get(),
                                    transport: form_transport.get(),
                                    command: (!form_command.get().trim().is_empty()).then_some(form_command.get()),
                                    endpoint: (!form_endpoint.get().trim().is_empty()).then_some(form_endpoint.get()),
                                    model: (!form_model.get().trim().is_empty()).then_some(form_model.get()),
                                    via_ssh_tunnel: form_tunnel.get(),
                                    api_key: (!form_key.get().trim().is_empty()).then_some(form_key.get()),
                                    is_default: true,
                                };
                                spawn_local(async move {
                                    match ipc::invoke::<_, AgentProfile>("save_agent_profile", &SaveArgs { request: req }).await {
                                        Ok(saved) => {
                                            selected_id.set(saved.id);
                                            form_key.set(String::new());
                                            show_form.set(false);
                                            load_profiles();
                                        }
                                        Err(e) => action_err.set(Some(e)),
                                    }
                                    busy.set(false);
                                });
                            }>"Save profile"</button>
                        </div>
                    </div>
                })}

                {move || action_err.get().map(error_banner)}
            </div>

            <div class="card stack">
                <div class="row between">
                    <h3>"Chat"</h3>
                    <button class="btn ghost key-btn" on:click=move |_| {
                        messages.set(Vec::new());
                        session_id.set(None);
                    }>"Clear"</button>
                </div>

                <div class="chat-box">
                    {move || {
                        let list = messages.get();
                        if list.is_empty() {
                            view! { <p class="muted" style="margin:auto">"Pick an agent above and send a message. ACP agents communicate over SSH stdio with zero open ports."</p> }.into_any()
                        } else {
                            view! {
                                <div class="stack">
                                    {list.into_iter().map(|m| {
                                        let cls = if m.role == "user" { "chat-msg user" } else { "chat-msg assistant" };
                                        view! { <div class=cls>{m.content}</div> }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    }}
                </div>

                <div class="row">
                    <input
                        placeholder="Ask your Pi's agent anything…"
                        style="flex:1;min-width:200px"
                        prop:value=move || prompt_in.get()
                        on:input=move |ev| prompt_in.set(event_target_value(&ev))
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" { send_chat(); }
                        }
                    />
                    <button class="btn" disabled=move || sending.get() on:click=move |_| send_chat()>
                        {move || if sending.get() { "Thinking…" } else { "Send" }}
                    </button>
                </div>
            </div>
        </div>
    }
}
