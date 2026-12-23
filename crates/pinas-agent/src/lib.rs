//! Pluggable AI agent registry and ACP JSON-RPC 2.0 framing.
//!
//! PiNAS does not lock users into one AI agent (see `docs/adr/0004-pluggable-agent-backends.md`).
//! Users can pick from built-in presets ([`builtin_presets`]):
//! - **ZeroClaw** (`acp_stdio`, tiny Rust binary suited to 512 MB Zero-class boards),
//! - **Generic ACP** (`acp_stdio`, works with OpenClaw, Claude Code, Gemini CLI, Codex, etc.),
//! - **Ollama** (`openai_http`, local models on Pi 5 or a LAN PC),
//! - **OpenAI-compatible** (`openai_http`, `llama.cpp`, `vLLM`, `LM Studio`, `OpenRouter`),
//! - **Custom CLI** (`interactive_cli`, any command run inside the SSH PTY terminal).
//!
//! The JSON-RPC 2.0 framing layer below supports any `acp_stdio` agent launched
//! inside an SSH exec channel with zero open network ports on the Pi.

pub mod acp;
pub mod openai;

use pinas_protocol::{AgentPreset, AgentTransportKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Return the built-in catalog of pluggable AI agent presets.
pub fn builtin_presets() -> Vec<AgentPreset> {
    vec![
        AgentPreset {
            id: "zeroclaw".into(),
            name: "ZeroClaw".into(),
            summary: "Lightweight Rust AI agent speaking ACP over SSH stdio — ideal for low-RAM Pis.".into(),
            transport: AgentTransportKind::AcpStdio,
            default_command: Some("~/.cargo/bin/zeroclaw acp".into()),
            default_endpoint: None,
            install_recipe: Some("zeroclaw-install".into()),
            min_ram_mb: 512,
            recommended_for: "Pi Zero 2 W, Pi 3, Pi 4, Pi 5 (uses cloud API or remote Ollama)".into(),
        },
        AgentPreset {
            id: "generic-acp".into(),
            name: "Generic ACP Agent".into(),
            summary: "Any CLI speaking JSON-RPC 2.0 ACP over stdio (OpenClaw, Claude Code, Gemini CLI, Codex, etc.).".into(),
            transport: AgentTransportKind::AcpStdio,
            default_command: Some("agent acp".into()),
            default_endpoint: None,
            install_recipe: None,
            min_ram_mb: 512,
            recommended_for: "Any board with your preferred ACP-compatible agent installed".into(),
        },
        AgentPreset {
            id: "ollama".into(),
            name: "Ollama".into(),
            summary: "Run open models locally on a Pi 5 or connect to Ollama on another PC via SSH tunnel.".into(),
            transport: AgentTransportKind::OpenAiHttp,
            default_command: None,
            default_endpoint: Some("http://127.0.0.1:11434/v1".into()),
            install_recipe: None,
            min_ram_mb: 4096,
            recommended_for: "Pi 5 (4–16 GB) for local models, or any Pi pointing at a LAN PC".into(),
        },
        AgentPreset {
            id: "openai-compatible".into(),
            name: "OpenAI-Compatible API".into(),
            summary: "Connect to any OpenAI-compatible server: llama.cpp, vLLM, LM Studio, or OpenRouter.".into(),
            transport: AgentTransportKind::OpenAiHttp,
            default_command: None,
            default_endpoint: Some("http://127.0.0.1:8080/v1".into()),
            install_recipe: None,
            min_ram_mb: 512,
            recommended_for: "Custom self-hosted inference servers or hosted APIs".into(),
        },
        AgentPreset {
            id: "custom-cli".into(),
            name: "Custom CLI Agent".into(),
            summary: "Launch any interactive terminal assistant directly inside PiNAS's SSH PTY.".into(),
            transport: AgentTransportKind::InteractiveCli,
            default_command: Some("bash".into()),
            default_endpoint: None,
            install_recipe: None,
            min_ram_mb: 512,
            recommended_for: "Power users bringing their own tool or script".into(),
        },
    ]
}

/// Look up a built-in agent preset by id.
pub fn preset_by_id(id: &str) -> Option<AgentPreset> {
    builtin_presets().into_iter().find(|p| p.id == id)
}

/// ACP method names (JSON-RPC 2.0 over stdio).
pub mod methods {
    /// Handshake / capability negotiation.
    pub const INITIALIZE: &str = "initialize";
    /// Create a chat session.
    pub const SESSION_NEW: &str = "session/new";
    /// Send a user prompt to a session.
    pub const SESSION_PROMPT: &str = "session/prompt";
    /// Stop an in-flight prompt / close a session.
    pub const SESSION_STOP: &str = "session/stop";
}

/// Errors in the JSON-RPC layer.
#[derive(Debug, thiserror::Error)]
pub enum RpcError {
    /// The line is not valid JSON or not a JSON-RPC 2.0 message.
    #[error("malformed JSON-RPC message: {0}")]
    Malformed(String),
}

/// Outgoing request.
#[derive(Debug, Clone, Serialize)]
pub struct Request<'a> {
    jsonrpc: &'static str,
    /// Correlation id.
    pub id: u64,
    /// Method name.
    pub method: &'a str,
    /// Parameters.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl<'a> Request<'a> {
    /// Build a request.
    pub fn new(id: u64, method: &'a str, params: Value) -> Self {
        Self { jsonrpc: "2.0", id, method, params }
    }

    /// Serialize as one newline-terminated frame.
    pub fn to_frame(&self) -> String {
        let mut s = serde_json::to_string(self).expect("request serializes");
        s.push('\n');
        s
    }
}

/// JSON-RPC error object.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ErrorObject {
    /// Error code.
    pub code: i64,
    /// Message.
    pub message: String,
    /// Optional data.
    #[serde(default)]
    pub data: Option<Value>,
}

/// A message received from the server.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// Successful response to request `id`.
    Response {
        /// Correlation id.
        id: u64,
        /// Result payload.
        result: Value,
    },
    /// Error response to request `id`.
    Error {
        /// Correlation id (absent if the server couldn't parse the request).
        id: Option<u64>,
        /// Error details.
        error: ErrorObject,
    },
    /// Server-initiated notification (e.g. streamed agent output).
    Notification {
        /// Method name.
        method: String,
        /// Parameters.
        params: Value,
    },
}

#[derive(Deserialize)]
struct Raw {
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: Option<String>,
    #[serde(default)]
    params: Value,
    result: Option<Value>,
    error: Option<ErrorObject>,
}

/// Parse one frame (one line) from the server.
pub fn parse_incoming(line: &str) -> Result<Incoming, RpcError> {
    let raw: Raw = serde_json::from_str(line.trim()).map_err(|e| RpcError::Malformed(e.to_string()))?;
    if raw.jsonrpc.as_deref() != Some("2.0") {
        return Err(RpcError::Malformed("missing jsonrpc: \"2.0\"".into()));
    }
    let id = raw.id.as_ref().and_then(Value::as_u64);
    match (raw.method, raw.result, raw.error) {
        (Some(method), None, None) if raw.id.is_none() => {
            Ok(Incoming::Notification { method, params: raw.params })
        }
        (None, Some(result), None) => Ok(Incoming::Response {
            id: id.ok_or_else(|| RpcError::Malformed("response without id".into()))?,
            result,
        }),
        (None, None, Some(error)) => Ok(Incoming::Error { id, error }),
        _ => Err(RpcError::Malformed("unrecognized message shape".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn presets_are_unique_and_well_formed() {
        let presets = builtin_presets();
        assert!(presets.len() >= 5);
        let mut seen = HashSet::new();
        for p in &presets {
            assert!(seen.insert(p.id.clone()), "duplicate preset {}", p.id);
            match p.transport {
                AgentTransportKind::AcpStdio | AgentTransportKind::InteractiveCli => {
                    assert!(p.default_command.is_some(), "{} missing command", p.id);
                }
                AgentTransportKind::OpenAiHttp => {
                    assert!(p.default_endpoint.is_some(), "{} missing endpoint", p.id);
                }
            }
        }
        assert_eq!(preset_by_id("zeroclaw").unwrap().transport, AgentTransportKind::AcpStdio);
        assert_eq!(preset_by_id("ollama").unwrap().transport, AgentTransportKind::OpenAiHttp);
        assert!(preset_by_id("missing").is_none());
    }

    #[test]
    fn request_frame() {
        let f = Request::new(1, methods::INITIALIZE, Value::Null).to_frame();
        assert_eq!(f, "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n");
        let f = Request::new(2, methods::SESSION_PROMPT, json!({"text":"hi"})).to_frame();
        assert!(f.contains("\"params\":{\"text\":\"hi\"}"));
    }

    #[test]
    fn parses_all_shapes() {
        assert_eq!(
            parse_incoming(r#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#).unwrap(),
            Incoming::Response { id: 1, result: json!({"ok":true}) }
        );
        assert!(matches!(
            parse_incoming(r#"{"jsonrpc":"2.0","method":"session/update","params":{"delta":"Hel"}}"#).unwrap(),
            Incoming::Notification { method, .. } if method == "session/update"
        ));
        assert!(matches!(
            parse_incoming(r#"{"jsonrpc":"2.0","id":3,"error":{"code":-32601,"message":"nope"}}"#).unwrap(),
            Incoming::Error { id: Some(3), .. }
        ));
        assert!(parse_incoming("not json").is_err());
        assert!(parse_incoming(r#"{"id":1,"result":1}"#).is_err());
    }
}
