//! ZeroClaw ACP client.
//!
//! `zeroclaw acp` speaks newline-delimited JSON-RPC 2.0 on stdin/stdout. PiNAS
//! launches it inside an SSH exec channel, so the chat needs no network port.
//! Methods exposed by ZeroClaw v0.9.x: `initialize`, `session/new`,
//! `session/prompt`, `session/stop`. Streaming output arrives as notifications.
//!
//! This module implements the JSON-RPC framing layer. The typed ACP request and
//! notification payloads are added in Phase 4 alongside contract tests against a
//! real `zeroclaw acp` process.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// ACP method names supported by ZeroClaw.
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
