//! Lightweight pure-Rust OpenAI-compatible HTTP/1.1 client (`Ollama`, `llama.cpp`,
//! `vLLM`, `LM Studio`, `OpenRouter`).
//!
//! Operates over any `AsyncRead + AsyncWrite + Unpin` stream so it works identically
//! over direct TCP, `rustls` TLS (`ring` only — no `aws-lc-rs` or `openssl-sys`),
//! and `russh` `direct-tcpip` SSH tunnels.

use pinas_protocol::AgentChatMessage;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

/// Parsed OpenAI-compatible base URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedEndpoint {
    /// True for `https://`, false for `http://`.
    pub https: bool,
    /// Hostname or IP address.
    pub host: String,
    /// TCP port (default 80 for HTTP, 443 for HTTPS).
    pub port: u16,
    /// Base path without trailing slash (e.g. `/v1`).
    pub base_path: String,
}

/// Errors returned by the OpenAI-compatible HTTP client.
#[derive(Debug, thiserror::Error)]
pub enum OpenAiError {
    /// Invalid URL format.
    #[error("invalid endpoint URL `{0}`")]
    InvalidUrl(String),
    /// Network or TLS failure.
    #[error("connection error: {0}")]
    Io(String),
    /// Non-2xx HTTP response.
    #[error("HTTP {status}: {body}")]
    Http {
        /// HTTP status code.
        status: u16,
        /// Response body preview.
        body: String,
    },
    /// Unexpected JSON payload.
    #[error("invalid API response: {0}")]
    Protocol(String),
}

/// Parse an `http://` or `https://` endpoint URL.
pub fn parse_endpoint_url(url: &str) -> Result<ParsedEndpoint, OpenAiError> {
    let trimmed = url.trim().trim_end_matches('/');
    let (https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(OpenAiError::InvalidUrl(url.to_owned()));
    };
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) => (a, format!("/{}", p.trim_matches('/'))),
        None => (rest, String::new()),
    };
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((h, tail)) = bracketed.split_once(']') else {
            return Err(OpenAiError::InvalidUrl(url.to_owned()));
        };
        let p = match tail.strip_prefix(':') {
            Some(ps) => ps.parse::<u16>().map_err(|_| OpenAiError::InvalidUrl(url.to_owned()))?,
            None => default_port(https),
        };
        (h.to_owned(), p)
    } else if let Some((h, ps)) = authority.rsplit_once(':') {
        let p = ps.parse::<u16>().map_err(|_| OpenAiError::InvalidUrl(url.to_owned()))?;
        (h.to_owned(), p)
    } else {
        (authority.to_owned(), default_port(https))
    };
    if host.is_empty() {
        return Err(OpenAiError::InvalidUrl(url.to_owned()));
    }
    let base_path = if path == "/" { String::new() } else { path };
    Ok(ParsedEndpoint { https, host, port, base_path })
}

fn default_port(https: bool) -> u16 {
    if https { 443 } else { 80 }
}

/// Connect directly over TCP, wrapping in `rustls` (`ring` provider) when `ep.https` is true.
pub async fn connect_direct(ep: &ParsedEndpoint) -> Result<Box<dyn AsyncStream + Send + Unpin>, OpenAiError> {
    let tcp =
        TcpStream::connect((ep.host.as_str(), ep.port)).await.map_err(|e| OpenAiError::Io(e.to_string()))?;
    if !ep.https {
        return Ok(Box::new(tcp));
    }
    let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    // ADR-0002: deliberately pin rustls to `ring` so Android/iOS cross-compile without CMake/aws-lc-rs.
    #[allow(deprecated)]
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let cfg = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| OpenAiError::Io(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(cfg));
    let server_name = ServerName::try_from(ep.host.clone())
        .map_err(|_| OpenAiError::InvalidUrl(format!("invalid TLS host `{}`", ep.host)))?;
    let tls = connector.connect(server_name, tcp).await.map_err(|e| OpenAiError::Io(e.to_string()))?;
    Ok(Box::new(tls))
}

/// Marker trait combining `AsyncRead + AsyncWrite`.
pub trait AsyncStream: AsyncRead + AsyncWrite {}
impl<T: AsyncRead + AsyncWrite + ?Sized> AsyncStream for T {}

/// Probe `GET <base>/models` over an already-connected stream and return model IDs.
pub async fn probe_models_over_stream<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    ep: &ParsedEndpoint,
    api_key: Option<&str>,
) -> Result<Vec<String>, OpenAiError> {
    let path = format!("{}/models", ep.base_path);
    let (status, body) = send_http(&mut stream, "GET", &ep.host, &path, api_key, None).await?;
    if !(200..300).contains(&status) {
        return Err(OpenAiError::Http { status, body: preview(&body) });
    }
    let json: Value =
        serde_json::from_str(&body).map_err(|e| OpenAiError::Protocol(format!("bad JSON: {e}")))?;
    let models = json
        .get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter().filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_owned)).collect()
        })
        .unwrap_or_default();
    Ok(models)
}

/// Send `POST <base>/chat/completions` over an already-connected stream and return the assistant reply.
pub async fn chat_completions_over_stream<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    ep: &ParsedEndpoint,
    api_key: Option<&str>,
    model: &str,
    messages: &[AgentChatMessage],
) -> Result<String, OpenAiError> {
    let path = format!("{}/chat/completions", ep.base_path);
    let payload = json!({
        "model": model,
        "messages": messages,
        "stream": false,
    });
    let body_str = payload.to_string();
    let (status, body) = send_http(&mut stream, "POST", &ep.host, &path, api_key, Some(&body_str)).await?;
    if !(200..300).contains(&status) {
        return Err(OpenAiError::Http { status, body: preview(&body) });
    }
    let json: Value =
        serde_json::from_str(&body).map_err(|e| OpenAiError::Protocol(format!("bad JSON: {e}")))?;
    let reply = json
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(Value::as_str)
        .ok_or_else(|| OpenAiError::Protocol("response missing choices[0].message.content".into()))?;
    Ok(reply.to_owned())
}

async fn send_http<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    method: &str,
    host: &str,
    path: &str,
    api_key: Option<&str>,
    body: Option<&str>,
) -> Result<(u16, String), OpenAiError> {
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    req.push_str("Accept: application/json\r\n");
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        req.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    if let Some(b) = body {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
        req.push_str("\r\n");
        req.push_str(b);
    } else {
        req.push_str("\r\n");
    }
    stream.write_all(req.as_bytes()).await.map_err(|e| OpenAiError::Io(e.to_string()))?;
    stream.flush().await.map_err(|e| OpenAiError::Io(e.to_string()))?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.map_err(|e| OpenAiError::Io(e.to_string()))?;
    parse_http_response(&raw)
}

/// Parse an HTTP/1.1 response supporting `Content-Length`, `Transfer-Encoding: chunked`, and EOF framing.
pub fn parse_http_response(raw: &[u8]) -> Result<(u16, String), OpenAiError> {
    let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(OpenAiError::Protocol("missing HTTP header terminator".into()));
    };
    let head = String::from_utf8_lossy(&raw[..split]);
    let body_raw = &raw[split + 4..];
    let mut lines = head.lines();
    let status_line = lines.next().ok_or_else(|| OpenAiError::Protocol("empty HTTP response".into()))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| OpenAiError::Protocol(format!("bad status line `{status_line}`")))?;
    let is_chunked = lines.any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let body_bytes = if is_chunked { decode_chunked(body_raw)? } else { body_raw.to_vec() };
    Ok((status, String::from_utf8_lossy(&body_bytes).into_owned()))
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>, OpenAiError> {
    let mut out = Vec::new();
    while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
        let size_s = String::from_utf8_lossy(&data[..pos]);
        let size_hex = size_s.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| OpenAiError::Protocol(format!("bad chunk size `{size_hex}`")))?;
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            return Err(OpenAiError::Protocol("truncated HTTP chunk".into()));
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

fn preview(s: &str) -> String {
    let t = s.trim();
    if t.len() <= 240 { t.to_owned() } else { format!("{}…", &t[..240]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_endpoint_urls() {
        let ep = parse_endpoint_url("http://127.0.0.1:11434/v1/").unwrap();
        assert!(!ep.https);
        assert_eq!(ep.host, "127.0.0.1");
        assert_eq!(ep.port, 11434);
        assert_eq!(ep.base_path, "/v1");

        let ep2 = parse_endpoint_url("https://openrouter.ai/api/v1").unwrap();
        assert!(ep2.https);
        assert_eq!(ep2.port, 443);
        assert_eq!(ep2.base_path, "/api/v1");
    }

    #[test]
    fn decodes_chunked_http() {
        let raw =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let (st, body) = parse_http_response(raw).unwrap();
        assert_eq!(st, 200);
        assert_eq!(body, "hello world");
    }

    #[tokio::test]
    async fn duplex_models_and_chat_roundtrip() {
        let ep = parse_endpoint_url("http://127.0.0.1:11434/v1").unwrap();
        let (client, mut server) = tokio::io::duplex(4096);
        let srv = tokio::spawn(async move {
            let mut buf = vec![0u8; 1024];
            let _ = server.read(&mut buf).await.unwrap();
            let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 31\r\n\r\n{\"data\":[{\"id\":\"llama3.2:1b\"}]}";
            server.write_all(resp.as_bytes()).await.unwrap();
            server.shutdown().await.unwrap();
        });
        let models = probe_models_over_stream(client, &ep, None).await.unwrap();
        srv.await.unwrap();
        assert_eq!(models, vec!["llama3.2:1b"]);

        let (client2, mut server2) = tokio::io::duplex(4096);
        let srv2 = tokio::spawn(async move {
            let mut buf = vec![0u8; 1024];
            let n = server2.read(&mut buf).await.unwrap();
            assert!(String::from_utf8_lossy(&buf[..n]).contains("Bearer secret-k"));
            let body = r#"{"choices":[{"message":{"role":"assistant","content":"Hi from Ollama!"}}]}"#;
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            server2.write_all(resp.as_bytes()).await.unwrap();
            server2.shutdown().await.unwrap();
        });
        let reply = chat_completions_over_stream(
            client2,
            &ep,
            Some("secret-k"),
            "llama3.2:1b",
            &[AgentChatMessage { role: "user".into(), content: "hi".into() }],
        )
        .await
        .unwrap();
        srv2.await.unwrap();
        assert_eq!(reply, "Hi from Ollama!");
    }
}
