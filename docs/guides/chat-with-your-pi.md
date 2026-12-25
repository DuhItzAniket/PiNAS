# Chat with Your Pi (Pluggable AI Agents)

PiNAS does **not** lock you into one AI agent. Open any device → **Agent** tab to configure and chat with your preferred backend.

## Built-In Presets

| Preset | Transport | Notes |
|---|---|---|
| **ZeroClaw** | ACP over SSH stdio | Lightweight Rust agent ideal for 512 MB Pis (`zeroclaw-install` recipe available). Zero open ports. |
| **Generic ACP Agent** | ACP over SSH stdio | Any JSON-RPC 2.0 ACP CLI (OpenClaw, Claude Code, Gemini CLI, Codex, etc.). |
| **Ollama** | OpenAI-compatible HTTP | Connect to local Ollama on a Pi 5 or tunnel to another machine over SSH. |
| **OpenAI-Compatible API** | HTTP / HTTPS | Works with `llama.cpp`, `vLLM`, LM Studio, OpenRouter, or any `/v1` API. |
| **Custom CLI Agent** | Interactive PTY | Launches any terminal assistant directly inside PiNAS's **Terminal** tab. |

## Quick Start (ZeroClaw)

1. Open your Pi in PiNAS and select **Agent**.
2. Choose **ZeroClaw** (or add a custom profile with **+ Profile**).
3. Click **Test connection** to verify ACP handshake over SSH stdio.
4. Type a message in **Chat** and press Enter.

All API keys are stored exclusively in your OS keychain (Desktop Keyring, Android Keystore, or iOS Keychain) — never in SQLite.
