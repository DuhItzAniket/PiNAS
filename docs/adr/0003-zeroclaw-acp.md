# ADR-0003: Integrate ZeroClaw via ACP over SSH stdio

- **Status:** Accepted — extended by [ADR-0004](0004-pluggable-agent-backends.md) (ZeroClaw is now one built-in ACP preset among several)
- **Date:** 2026-12-16

## Context
PiNAS should let users chat with and manage the ZeroClaw agent running on the Pi. ZeroClaw (v0.9.x) exposes:
- `zeroclaw acp`: a JSON-RPC 2.0 server over **stdin/stdout** (methods `initialize`, `session/new`, `session/prompt`, `session/stop`; responses stream back as notifications)
- `zeroclaw gateway` / `daemon`: an HTTP/WebSocket server (webhooks, dashboard, pairing code)
- `zeroclaw config schema`: a JSON Schema of the full configuration
- `zeroclaw service …`: systemd user-service lifecycle

## Decision
- **Chat** uses `zeroclaw acp` launched in an SSH exec channel. The channel's stdio *is* the JSON-RPC transport.
- **Settings UI** is generated from `zeroclaw config schema`, so new ZeroClaw options appear without PiNAS releases.
- **Gateway/dashboard** access (optional) goes through an SSH local port-forward to `127.0.0.1` on the Pi, never exposed on the LAN.
- Secrets (provider API keys) are sent over SSH stdin, never as command-line arguments (which are visible in `ps`).

## Consequences
- ➕ No ports opened on the Pi, and authentication reuses SSH.
- ➕ The ACP client is transport-agnostic (`AsyncRead + AsyncWrite`) and testable with an in-memory fake.
- ➖ Coupled to ZeroClaw's CLI surface. Mitigated by version pinning, capability probing via `initialize`, and contract tests per supported version.
