# ADR-0004: Pluggable AI Agent Backends

- **Status:** Accepted
- **Date:** 2026-12-24
- **Extends:** [ADR-0003](0003-zeroclaw-acp.md)

## Context
Originally, ADR-0003 designed PiNAS's AI Agent experience specifically around ZeroClaw (`zeroclaw acp`). In practice, users run very different Raspberry Pi hardware and prefer different agent runtimes:
- **Pi Zero 2 W (512 MB RAM)** works best with a tiny Rust binary like **ZeroClaw** calling a remote API provider.
- **Pi 4 / Pi 5 (4–16 GB RAM)** users often run **Ollama** locally, or **OpenClaw**, **Claude Code**, **Gemini CLI**, **Codex**, or another **ACP** (JSON-RPC 2.0 over stdio) agent.
- Power users may point PiNAS at an **OpenAI-compatible HTTP endpoint** (`llama.cpp`, `vLLM`, `LM Studio`, `OpenRouter`) or run their own **custom interactive CLI command** over SSH.

Hard-coding ZeroClaw would limit PiNAS to one ecosystem and prevent users from bringing their own assistant.

## Decision
Make the AI Agent backend **user-selectable and pluggable** through a small transport abstraction (`AgentTransportKind`) and an embedded preset registry in `pinas-agent`:

1. **Three transport kinds:**
   - `acp_stdio`: JSON-RPC 2.0 over an SSH exec channel's stdin/stdout (zero open ports on the Pi).
   - `openai_http`: OpenAI-compatible HTTP chat API (reaches local services via SSH local port-forward or directly over LAN/HTTPS).
   - `interactive_cli`: Any user-configured interactive CLI launched inside PiNAS's SSH PTY terminal.
2. **Five built-in presets** (users can also define custom profiles):
   - `zeroclaw` — ZeroClaw (`acp_stdio`, optional install recipe `zeroclaw-install`, 512 MB+).
   - `generic-acp` — Any ACP JSON-RPC 2.0 CLI (e.g. OpenClaw, Claude Code, Gemini CLI, Codex).
   - `ollama` — Local Ollama server on the Pi or LAN (`openai_http`, 4 GB+ recommended for local models).
   - `openai-compatible` — Any OpenAI-compatible endpoint (`llama.cpp`, `vLLM`, `LM Studio`, `OpenRouter`).
   - `custom-cli` — User-defined command launched via SSH PTY (`interactive_cli`).
3. **ZeroClaw stays a first-class preset:** all capabilities in [ADR-0003](0003-zeroclaw-acp.md) remain supported as optional ZeroClaw-specific enhancements (config schema form, service lifecycle, gateway tunnel) without coupling the core chat UI to ZeroClaw.

## Consequences
- ➕ Users choose the AI agent that fits their board's RAM, preferred provider, and workflow.
- ➕ Adding a new agent preset is just adding one `AgentPreset` entry (and optionally an install recipe).
- ➕ No mandatory agent runtime is installed on the Pi; users who never use AI pay zero overhead.
- ➖ Advanced runtime-specific features (like `zeroclaw config schema` forms or `service install`) live as optional preset extensions rather than universal guarantees.
