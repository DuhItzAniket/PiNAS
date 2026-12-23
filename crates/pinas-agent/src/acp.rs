//! Async ACP (JSON-RPC 2.0 over stdio) helpers compatible with ZeroClaw 0.9.x,
//! OpenClaw, and any generic ACP CLI agent.

use crate::{Incoming, Request, methods, parse_incoming};
use serde_json::{Value, json};
use std::future::Future;
use std::time::Duration;

/// Metadata returned by an ACP `initialize` handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpInitInfo {
    /// Negotiated protocol version (e.g. `1`).
    pub protocol_version: Option<u64>,
    /// Agent identifier or display name (e.g. `zeroclaw-acp`).
    pub agent_name: Option<String>,
    /// Agent version string (e.g. `0.9.1`).
    pub agent_version: Option<String>,
}

/// Errors produced by an ACP exchange.
#[derive(Debug, thiserror::Error)]
pub enum AcpError {
    /// Transport write or read failed.
    #[error("ACP transport error: {0}")]
    Transport(String),
    /// Remote agent returned a JSON-RPC error object.
    #[error("ACP error {code}: {message}")]
    Remote {
        /// JSON-RPC error code.
        code: i64,
        /// Human-readable message.
        message: String,
    },
    /// Timed out waiting for a matching response.
    #[error("ACP timed out waiting for `{0}` response")]
    Timeout(&'static str),
    /// Stream closed before a matching response arrived.
    #[error("ACP stream closed unexpectedly ({0})")]
    Closed(String),
    /// Unexpected response payload.
    #[error("unexpected ACP response: {0}")]
    Protocol(String),
}

/// Perform the ACP `initialize` handshake.
pub async fn acp_initialize<W, WFut, R, RFut>(
    mut write_line: W,
    mut next_line: R,
    timeout: Duration,
) -> Result<AcpInitInfo, AcpError>
where
    W: FnMut(String) -> WFut,
    WFut: Future<Output = Result<(), String>>,
    R: FnMut() -> RFut,
    RFut: Future<Output = Result<Option<String>, String>>,
{
    let req = Request::new(
        1,
        methods::INITIALIZE,
        json!({
            "protocolVersion": 1,
            "clientInfo": {
                "name": "pinas",
                "version": env!("CARGO_PKG_VERSION"),
            }
        }),
    );
    write_line(req.to_frame()).await.map_err(AcpError::Transport)?;

    let res = tokio::time::timeout(timeout, async {
        loop {
            let Some(line) = next_line().await.map_err(AcpError::Transport)? else {
                return Err(AcpError::Closed("during initialize".into()));
            };
            if line.trim().is_empty() {
                continue;
            }
            let Ok(msg) = parse_incoming(&line) else {
                continue;
            };
            match msg {
                Incoming::Response { id: 1, result } => return Ok(parse_init_info(&result)),
                Incoming::Error { id: Some(1) | None, error } => {
                    return Err(AcpError::Remote { code: error.code, message: error.message });
                }
                _ => {}
            }
        }
    })
    .await;

    res.map_err(|_| AcpError::Timeout("initialize"))?
}

fn parse_init_info(result: &Value) -> AcpInitInfo {
    let info = result.get("agentInfo");
    let agent_name = info
        .and_then(|i| i.get("name").or_else(|| i.get("title")))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let agent_version = info.and_then(|i| i.get("version")).and_then(Value::as_str).map(str::to_owned);
    let protocol_version = result.get("protocolVersion").and_then(Value::as_u64);
    AcpInitInfo { protocol_version, agent_name, agent_version }
}

/// Start a new ACP session (`session/new`) and return its session identifier.
pub async fn acp_session_new<W, WFut, R, RFut>(
    id: u64,
    mut write_line: W,
    mut next_line: R,
    timeout: Duration,
) -> Result<String, AcpError>
where
    W: FnMut(String) -> WFut,
    WFut: Future<Output = Result<(), String>>,
    R: FnMut() -> RFut,
    RFut: Future<Output = Result<Option<String>, String>>,
{
    let req = Request::new(id, methods::SESSION_NEW, json!({}));
    write_line(req.to_frame()).await.map_err(AcpError::Transport)?;

    let res = tokio::time::timeout(timeout, async {
        loop {
            let Some(line) = next_line().await.map_err(AcpError::Transport)? else {
                return Err(AcpError::Closed("during session/new".into()));
            };
            let Ok(msg) = parse_incoming(&line) else { continue };
            match msg {
                Incoming::Response { id: rid, result } if rid == id => {
                    let sid = result
                        .get("sessionId")
                        .or_else(|| result.get("session_id"))
                        .or_else(|| result.get("id"))
                        .and_then(Value::as_str)
                        .ok_or_else(|| AcpError::Protocol("session/new missing sessionId".into()))?;
                    return Ok(sid.to_owned());
                }
                Incoming::Error { id: Some(rid), error } if rid == id => {
                    return Err(AcpError::Remote { code: error.code, message: error.message });
                }
                _ => {}
            }
        }
    })
    .await;

    res.map_err(|_| AcpError::Timeout("session/new"))?
}

/// Outcome of one `session/prompt` turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpPromptOutput {
    /// Combined assistant response text.
    pub text: String,
    /// Individual streamed notification chunks collected.
    pub chunks: Vec<String>,
    /// Optional status/tool notes emitted during generation.
    pub notes: Vec<String>,
}

/// Send one user prompt (`session/prompt`) and collect streaming update chunks plus final reply.
pub async fn acp_session_prompt<W, WFut, R, RFut>(
    id: u64,
    session_id: &str,
    prompt_text: &str,
    mut write_line: W,
    mut next_line: R,
    timeout: Duration,
) -> Result<AcpPromptOutput, AcpError>
where
    W: FnMut(String) -> WFut,
    WFut: Future<Output = Result<(), String>>,
    R: FnMut() -> RFut,
    RFut: Future<Output = Result<Option<String>, String>>,
{
    let req = Request::new(
        id,
        methods::SESSION_PROMPT,
        json!({
            "sessionId": session_id,
            "prompt": [{ "type": "text", "text": prompt_text }],
        }),
    );
    write_line(req.to_frame()).await.map_err(AcpError::Transport)?;

    let res = tokio::time::timeout(timeout, async {
        let mut chunks = Vec::new();
        let mut notes = Vec::new();
        loop {
            let Some(line) = next_line().await.map_err(AcpError::Transport)? else {
                return Err(AcpError::Closed("during session/prompt".into()));
            };
            let Ok(msg) = parse_incoming(&line) else { continue };
            match msg {
                Incoming::Notification { method, params } => {
                    if method.contains("update") || method.contains("delta") || method.contains("chunk") {
                        if let Some(delta) = extract_delta(&params) {
                            chunks.push(delta);
                        } else if let Some(note) = params.get("status").and_then(Value::as_str) {
                            notes.push(note.to_owned());
                        }
                    }
                }
                Incoming::Response { id: rid, result } if rid == id => {
                    let final_text = extract_final_text(&result);
                    let text = if !chunks.is_empty() && final_text.is_empty() {
                        chunks.join("")
                    } else if !final_text.is_empty() {
                        final_text
                    } else {
                        String::new()
                    };
                    return Ok(AcpPromptOutput { text, chunks, notes });
                }
                Incoming::Error { id: Some(rid), error } if rid == id => {
                    return Err(AcpError::Remote { code: error.code, message: error.message });
                }
                _ => {}
            }
        }
    })
    .await;

    res.map_err(|_| AcpError::Timeout("session/prompt"))?
}

/// Request graceful stop of an ACP session (`session/stop`).
pub async fn acp_session_stop<W, WFut>(id: u64, session_id: &str, mut write_line: W) -> Result<(), AcpError>
where
    W: FnMut(String) -> WFut,
    WFut: Future<Output = Result<(), String>>,
{
    let req = Request::new(id, methods::SESSION_STOP, json!({ "sessionId": session_id }));
    write_line(req.to_frame()).await.map_err(AcpError::Transport)
}

fn extract_delta(params: &Value) -> Option<String> {
    if let Some(s) = params.get("delta").and_then(Value::as_str) {
        return Some(s.to_owned());
    }
    if let Some(s) = params.get("text").and_then(Value::as_str) {
        return Some(s.to_owned());
    }
    if let Some(upd) = params.get("update") {
        if let Some(s) = upd.get("content").and_then(|c| c.get("text")).and_then(Value::as_str) {
            return Some(s.to_owned());
        }
        if let Some(s) = upd.get("delta").and_then(Value::as_str) {
            return Some(s.to_owned());
        }
    }
    None
}

fn extract_final_text(result: &Value) -> String {
    for key in ["text", "content", "output", "response", "reply"] {
        if let Some(s) = result.get(key).and_then(Value::as_str) {
            return s.to_owned();
        }
    }
    if let Some(arr) = result.get("content").and_then(Value::as_array) {
        let joined: Vec<&str> = arr.iter().filter_map(|v| v.get("text").and_then(Value::as_str)).collect();
        if !joined.is_empty() {
            return joined.join("");
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn initializes_matching_zeroclaw_091_shape() {
        let written = Arc::new(Mutex::new(Vec::<String>::new()));
        let w_clone = Arc::clone(&written);
        let rx = Arc::new(Mutex::new(VecDeque::from(vec![
            r#"{"jsonrpc":"2.0","result":{"_meta":{"zeroclaw":{"maxSessions":10,"sessionTimeoutSecs":3600}},"agentCapabilities":{"loadSession":true},"agentInfo":{"name":"zeroclaw-acp","title":"ZeroClaw ACP","version":"0.9.1"},"authMethods":[],"protocolVersion":1},"id":1}"#.to_owned(),
        ])));
        let r_clone = Arc::clone(&rx);

        let info = acp_initialize(
            move |line| {
                w_clone.lock().unwrap().push(line);
                async { Ok(()) }
            },
            move || {
                let next = r_clone.lock().unwrap().pop_front();
                async move { Ok(next) }
            },
            Duration::from_secs(2),
        )
        .await
        .unwrap();

        assert_eq!(info.agent_name.as_deref(), Some("zeroclaw-acp"));
        assert_eq!(info.agent_version.as_deref(), Some("0.9.1"));
        assert_eq!(info.protocol_version, Some(1));
        assert!(written.lock().unwrap()[0].contains("\"method\":\"initialize\""));
    }

    #[tokio::test]
    async fn collects_streaming_prompt_deltas() {
        let rx = Arc::new(Mutex::new(VecDeque::from(vec![
            r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"sess-42"}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"delta":"Hello "}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"content":{"text":"PiNAS!"}}}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}"#.to_owned(),
        ])));
        let r1 = Arc::clone(&rx);
        let r2 = Arc::clone(&rx);

        let sid = acp_session_new(
            2,
            |_| async { Ok(()) },
            move || {
                let n = r1.lock().unwrap().pop_front();
                async move { Ok(n) }
            },
            Duration::from_secs(2),
        )
        .await
        .unwrap();
        assert_eq!(sid, "sess-42");

        let out = acp_session_prompt(
            3,
            &sid,
            "hi",
            |_| async { Ok(()) },
            move || {
                let n = r2.lock().unwrap().pop_front();
                async move { Ok(n) }
            },
            Duration::from_secs(2),
        )
        .await
        .unwrap();
        assert_eq!(out.text, "Hello PiNAS!");
        assert_eq!(out.chunks.len(), 2);
    }
}
