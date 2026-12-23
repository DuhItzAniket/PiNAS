//! Phase 4 pluggable AI agent manager (`PiNasCore` methods).
//!
//! Supports `acp_stdio` (ZeroClaw, OpenClaw, Claude Code, Gemini CLI, Codex, etc.),
//! `openai_http` (Ollama, llama.cpp, vLLM, LM Studio, OpenRouter — direct or via SSH
//! `direct-tcpip` tunnel), and `interactive_cli` (launched inside the SSH PTY terminal).

use crate::PiNasCore;
use crate::manager::map_store_err;
use crate::session_pool::map_ssh_err;
use pinas_agent::acp::{acp_initialize, acp_session_new, acp_session_prompt, acp_session_stop};
use pinas_agent::builtin_presets;
use pinas_agent::openai::{
    chat_completions_over_stream, connect_direct, parse_endpoint_url, probe_models_over_stream,
};
use pinas_protocol::{
    AgentChatReply, AgentChatRequest, AgentProbeResult, AgentProfile, AgentTransportKind, DeviceId,
    ErrorInfo, ErrorKind, SaveAgentProfileRequest,
};
use pinas_ssh::{StdioEvent, shell_quote};
use pinas_store::SecretRef;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use uuid::Uuid;
use zeroize::Zeroizing;

impl PiNasCore {
    /// List saved AI agent profiles for `device_id` (default first).
    pub fn list_agent_profiles(&self, device_id: &DeviceId) -> Result<Vec<AgentProfile>, ErrorInfo> {
        self.store.list_agent_profiles(device_id).map_err(map_store_err)
    }

    /// Create or update a per-device AI agent profile.
    /// API keys are stored strictly in the OS secret vault — never in SQLite or audit logs.
    pub fn save_agent_profile(&self, req: SaveAgentProfileRequest) -> Result<AgentProfile, ErrorInfo> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err(ErrorInfo::new(ErrorKind::InvalidInput, "Profile name is required.", None));
        }
        let command = req.command.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let endpoint = req.endpoint.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let model = req.model.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);

        match req.transport {
            AgentTransportKind::AcpStdio | AgentTransportKind::InteractiveCli => {
                if command.is_none() {
                    return Err(ErrorInfo::new(
                        ErrorKind::InvalidInput,
                        "A command is required for CLI / ACP agents.",
                        None,
                    ));
                }
            }
            AgentTransportKind::OpenAiHttp => {
                let Some(ref ep) = endpoint else {
                    return Err(ErrorInfo::new(
                        ErrorKind::InvalidInput,
                        "An HTTP/HTTPS base URL is required for OpenAI-compatible agents.",
                        None,
                    ));
                };
                parse_endpoint_url(ep)
                    .map_err(|e| ErrorInfo::new(ErrorKind::InvalidInput, e.to_string(), None))?;
            }
        }

        let id = req.id.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| Uuid::new_v4().to_string());
        let existing = self
            .store
            .list_agent_profiles(&req.device_id)
            .map_err(map_store_err)?
            .into_iter()
            .find(|p| p.id == id);
        let mut api_key_stored = existing.is_some_and(|p| p.api_key_stored);

        if let Some(ref key) = req.api_key
            && !key.trim().is_empty()
        {
            let trimmed = key.trim();
            self.redactor.register(trimmed);
            let sref = SecretRef::for_device(&req.device_id, &format!("agent-key-{id}"));
            self.vault.set(&sref, trimmed.as_bytes()).map_err(|e| {
                ErrorInfo::new(ErrorKind::Internal, format!("Could not save API key in vault: {e}"), None)
            })?;
            api_key_stored = true;
        }

        let profile = AgentProfile {
            id,
            device_id: Some(req.device_id),
            preset_id: req.preset_id,
            name: name.to_owned(),
            transport: req.transport,
            command,
            endpoint,
            model,
            via_ssh_tunnel: req.via_ssh_tunnel,
            api_key_stored,
            is_default: req.is_default,
        };
        self.store.upsert_agent_profile(&profile).map_err(map_store_err)?;
        self.audit(Some(&req.device_id), "agent_save", &profile.name, Some(0));
        Ok(profile)
    }

    /// Delete an agent profile and remove any stored API key from the vault.
    pub fn delete_agent_profile(&self, device_id: &DeviceId, profile_id: &str) -> Result<bool, ErrorInfo> {
        let _ = self.vault.delete(&SecretRef::for_device(device_id, &format!("agent-key-{profile_id}")));
        let deleted = self.store.delete_agent_profile(device_id, profile_id).map_err(map_store_err)?;
        if deleted {
            self.audit(Some(device_id), "agent_delete", profile_id, Some(0));
        }
        Ok(deleted)
    }

    fn resolve_agent_profile(
        &self,
        device_id: &DeviceId,
        profile_id: &str,
    ) -> Result<AgentProfile, ErrorInfo> {
        let saved = self.store.list_agent_profiles(device_id).map_err(map_store_err)?;
        if let Some(p) = saved.iter().find(|p| p.id == profile_id) {
            return Ok(p.clone());
        }
        if let Some(preset) = builtin_presets().into_iter().find(|p| p.id == profile_id) {
            let via_ssh_tunnel = preset.id == "ollama";
            return Ok(AgentProfile {
                id: preset.id.clone(),
                device_id: Some(*device_id),
                preset_id: preset.id,
                name: preset.name,
                transport: preset.transport,
                command: preset.default_command,
                endpoint: preset.default_endpoint,
                model: None,
                via_ssh_tunnel,
                api_key_stored: false,
                is_default: false,
            });
        }
        if profile_id.is_empty()
            && let Some(first) = saved.into_iter().next()
        {
            return Ok(first);
        }
        Err(ErrorInfo::new(
            ErrorKind::InvalidInput,
            format!("Agent profile `{profile_id}` not found."),
            Some("Create a profile or choose a built-in preset."),
        ))
    }

    fn load_agent_api_key(
        &self,
        device_id: &DeviceId,
        profile_id: &str,
    ) -> Result<Option<Zeroizing<String>>, ErrorInfo> {
        let sref = SecretRef::for_device(device_id, &format!("agent-key-{profile_id}"));
        let Some(bytes) =
            self.vault.get(&sref).map_err(|e| ErrorInfo::new(ErrorKind::Internal, e.to_string(), None))?
        else {
            return Ok(None);
        };
        let key = Zeroizing::new(
            String::from_utf8(bytes)
                .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "Corrupt API key in vault.", None))?,
        );
        self.redactor.register(&key);
        Ok(Some(key))
    }

    /// Probe connectivity, capabilities, and version for an agent profile (zero open ports for ACP).
    pub async fn agent_probe(
        &self,
        device_id: &DeviceId,
        profile_id: &str,
    ) -> Result<AgentProbeResult, ErrorInfo> {
        let profile = self.resolve_agent_profile(device_id, profile_id)?;
        match profile.transport {
            AgentTransportKind::AcpStdio => {
                let cmd = profile.command.as_deref().ok_or_else(|| {
                    ErrorInfo::new(ErrorKind::InvalidInput, "Agent profile has no command.", None)
                })?;
                let (sess, _) = self.connected_session(device_id).await?;
                let proc = Arc::new(sess.spawn_stdio(cmd).await.map_err(map_ssh_err)?);
                let rx = proc.take_events().ok_or_else(|| {
                    ErrorInfo::new(ErrorKind::Internal, "ACP stdout stream unavailable.", None)
                })?;
                let rx = Arc::new(Mutex::new(rx));
                let proc_w = Arc::clone(&proc);
                let rx_r = Arc::clone(&rx);

                let init_res = acp_initialize(
                    move |line| {
                        let p = Arc::clone(&proc_w);
                        async move { p.write_line(&line).await.map_err(|e| e.to_string()) }
                    },
                    move || {
                        let r = Arc::clone(&rx_r);
                        async move {
                            let mut guard = r.lock().await;
                            loop {
                                match guard.recv().await {
                                    Some(StdioEvent::StdoutLine(s)) => return Ok(Some(s)),
                                    Some(StdioEvent::StderrLine(_)) => continue,
                                    Some(StdioEvent::Closed(_)) | None => return Ok(None),
                                }
                            }
                        }
                    },
                    Duration::from_secs(12),
                )
                .await;
                let _ = proc.close().await;

                match init_res {
                    Ok(info) => {
                        let name = info.agent_name.clone().unwrap_or_else(|| profile.name.clone());
                        let ver = info.agent_version.clone().unwrap_or_else(|| "unknown".into());
                        Ok(AgentProbeResult {
                            ok: true,
                            agent_name: info.agent_name,
                            agent_version: info.agent_version,
                            transport: AgentTransportKind::AcpStdio,
                            details: format!("{name} v{ver} responded over SSH stdio (0 open ports)."),
                        })
                    }
                    Err(e) => Ok(AgentProbeResult {
                        ok: false,
                        agent_name: None,
                        agent_version: None,
                        transport: AgentTransportKind::AcpStdio,
                        details: self.redactor.scrub(&e.to_string()),
                    }),
                }
            }
            AgentTransportKind::OpenAiHttp => {
                let raw_url = profile.endpoint.as_deref().ok_or_else(|| {
                    ErrorInfo::new(ErrorKind::InvalidInput, "Agent profile has no endpoint URL.", None)
                })?;
                let ep = parse_endpoint_url(raw_url)
                    .map_err(|e| ErrorInfo::new(ErrorKind::InvalidInput, e.to_string(), None))?;
                let key = self.load_agent_api_key(device_id, &profile.id)?;
                let models_res = if profile.via_ssh_tunnel {
                    let (sess, _) = self.connected_session(device_id).await?;
                    let stream = sess.open_direct_tcpip(&ep.host, ep.port).await.map_err(map_ssh_err)?;
                    probe_models_over_stream(stream, &ep, key.as_deref().map(String::as_str)).await
                } else {
                    let stream = connect_direct(&ep)
                        .await
                        .map_err(|e| ErrorInfo::new(ErrorKind::Unreachable, e.to_string(), None))?;
                    probe_models_over_stream(stream, &ep, key.as_deref().map(String::as_str)).await
                };
                match models_res {
                    Ok(models) => {
                        let summary = if models.is_empty() {
                            "Endpoint reachable (no model list returned).".into()
                        } else {
                            let preview: Vec<_> = models.iter().take(5).cloned().collect();
                            format!("Models ({}): {}", models.len(), preview.join(", "))
                        };
                        Ok(AgentProbeResult {
                            ok: true,
                            agent_name: Some(profile.name),
                            agent_version: None,
                            transport: AgentTransportKind::OpenAiHttp,
                            details: summary,
                        })
                    }
                    Err(e) => Ok(AgentProbeResult {
                        ok: false,
                        agent_name: None,
                        agent_version: None,
                        transport: AgentTransportKind::OpenAiHttp,
                        details: self.redactor.scrub(&e.to_string()),
                    }),
                }
            }
            AgentTransportKind::InteractiveCli => {
                let cmd = profile.command.as_deref().unwrap_or("");
                let bin = cmd.split_whitespace().next().unwrap_or("");
                let out = self.exec(device_id, &format!("command -v {} || true", shell_quote(bin))).await?;
                let found = !out.stdout.trim().is_empty();
                Ok(AgentProbeResult {
                    ok: found,
                    agent_name: Some(profile.name),
                    agent_version: None,
                    transport: AgentTransportKind::InteractiveCli,
                    details: if found {
                        format!("Found `{}` — open the Terminal tab to interact.", out.stdout.trim())
                    } else {
                        format!("Command `{bin}` was not found in PATH on the Pi.")
                    },
                })
            }
        }
    }

    /// Execute one unified chat turn against the selected agent profile.
    pub async fn agent_chat(
        &self,
        device_id: &DeviceId,
        req: AgentChatRequest,
    ) -> Result<AgentChatReply, ErrorInfo> {
        let profile = self.resolve_agent_profile(device_id, &req.profile_id)?;
        let last_user = req
            .messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.content.clone())
            .unwrap_or_default();
        if last_user.trim().is_empty() {
            return Err(ErrorInfo::new(ErrorKind::InvalidInput, "Enter a message first.", None));
        }

        match profile.transport {
            AgentTransportKind::AcpStdio => {
                let cmd = profile.command.as_deref().ok_or_else(|| {
                    ErrorInfo::new(ErrorKind::InvalidInput, "Agent profile has no command.", None)
                })?;
                let (sess, _) = self.connected_session(device_id).await?;
                let proc = Arc::new(sess.spawn_stdio(cmd).await.map_err(map_ssh_err)?);
                let rx = proc.take_events().ok_or_else(|| {
                    ErrorInfo::new(ErrorKind::Internal, "ACP stdout stream unavailable.", None)
                })?;
                let rx = Arc::new(Mutex::new(rx));

                let next_stdout = || {
                    let r = Arc::clone(&rx);
                    async move {
                        let mut guard = r.lock().await;
                        loop {
                            match guard.recv().await {
                                Some(StdioEvent::StdoutLine(s)) => return Ok(Some(s)),
                                Some(StdioEvent::StderrLine(_)) => continue,
                                Some(StdioEvent::Closed(_)) | None => return Ok(None),
                            }
                        }
                    }
                };
                let write_fn = |line: String| {
                    let p = Arc::clone(&proc);
                    async move { p.write_line(&line).await.map_err(|e| e.to_string()) }
                };

                let _init =
                    acp_initialize(write_fn, next_stdout, Duration::from_secs(15)).await.map_err(|e| {
                        ErrorInfo::new(ErrorKind::CommandFailed, self.redactor.scrub(&e.to_string()), None)
                    })?;
                let session_id = match req.session_id.filter(|s| !s.is_empty()) {
                    Some(sid) => sid,
                    None => acp_session_new(2, write_fn, next_stdout, Duration::from_secs(15))
                        .await
                        .map_err(|e| {
                            ErrorInfo::new(
                                ErrorKind::CommandFailed,
                                self.redactor.scrub(&e.to_string()),
                                None,
                            )
                        })?,
                };
                let out = acp_session_prompt(
                    3,
                    &session_id,
                    &last_user,
                    write_fn,
                    next_stdout,
                    Duration::from_secs(90),
                )
                .await
                .map_err(|e| {
                    ErrorInfo::new(ErrorKind::CommandFailed, self.redactor.scrub(&e.to_string()), None)
                })?;
                let _ = acp_session_stop(4, &session_id, write_fn).await;
                let _ = proc.close().await;

                self.audit(Some(device_id), "agent_chat", &profile.name, Some(0));
                Ok(AgentChatReply {
                    session_id,
                    reply: self.redactor.scrub(&out.text),
                    chunks: out.chunks.into_iter().map(|c| self.redactor.scrub(&c)).collect(),
                    tool_notes: out.notes.into_iter().map(|n| self.redactor.scrub(&n)).collect(),
                })
            }
            AgentTransportKind::OpenAiHttp => {
                let raw_url = profile.endpoint.as_deref().ok_or_else(|| {
                    ErrorInfo::new(ErrorKind::InvalidInput, "Agent profile has no endpoint URL.", None)
                })?;
                let ep = parse_endpoint_url(raw_url)
                    .map_err(|e| ErrorInfo::new(ErrorKind::InvalidInput, e.to_string(), None))?;
                let model = profile.model.clone().unwrap_or_else(|| "llama3.2".into());
                let key = self.load_agent_api_key(device_id, &profile.id)?;
                let reply = if profile.via_ssh_tunnel {
                    let (sess, _) = self.connected_session(device_id).await?;
                    let stream = sess.open_direct_tcpip(&ep.host, ep.port).await.map_err(map_ssh_err)?;
                    chat_completions_over_stream(
                        stream,
                        &ep,
                        key.as_deref().map(String::as_str),
                        &model,
                        &req.messages,
                    )
                    .await
                } else {
                    let stream = connect_direct(&ep)
                        .await
                        .map_err(|e| ErrorInfo::new(ErrorKind::Unreachable, e.to_string(), None))?;
                    chat_completions_over_stream(
                        stream,
                        &ep,
                        key.as_deref().map(String::as_str),
                        &model,
                        &req.messages,
                    )
                    .await
                }
                .map_err(|e| {
                    ErrorInfo::new(ErrorKind::CommandFailed, self.redactor.scrub(&e.to_string()), None)
                })?;

                self.audit(Some(device_id), "agent_chat", &profile.name, Some(0));
                Ok(AgentChatReply {
                    session_id: req.session_id.unwrap_or_else(|| Uuid::new_v4().to_string()),
                    reply: self.redactor.scrub(&reply),
                    chunks: Vec::new(),
                    tool_notes: Vec::new(),
                })
            }
            AgentTransportKind::InteractiveCli => Err(ErrorInfo::new(
                ErrorKind::Unsupported,
                "Interactive CLI agents run inside the Terminal tab.",
                Some("Click Open Terminal to launch this agent interactively."),
            )),
        }
    }

    /// Read ZeroClaw's status output (read-only diagnostic for the ZeroClaw preset).
    pub async fn zeroclaw_status(&self, device_id: &DeviceId) -> Result<String, ErrorInfo> {
        let out = self.exec(device_id, "~/.cargo/bin/zeroclaw status 2>&1 || true").await?;
        Ok(self.redactor.scrub(&out.stdout))
    }
}
