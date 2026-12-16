# ADR-0002: Agentless SSH transport using `russh`

- **Status:** Accepted (planning)
- **Date:** 2026-12-16

## Context
Users arrive with a stock Raspberry Pi OS install where SSH is (usually) enabled. Requiring an on-device daemon before anything works would add a chicken-and-egg problem and an extra attack surface. The transport must also compile for Android and iOS.

## Decision
1. **All management happens over SSH** using the pure-Rust **`russh`** client (+ `russh-sftp`). No OpenSSL or libssh2, so the same code cross-compiles to every target.
2. **Agentless by default:** features run as short POSIX shell scripts uploaded over SFTP and executed through an exec channel. Privileged steps use `sudo -S` with the password on stdin and **no PTY** (with a PTY, the password gets echoed into the output).
3. **Optional `pinasd`** (Phase 2+): a tiny Rust companion launched *on demand* over SSH (`pinasd --stdio`) that speaks JSON-RPC over stdin/stdout. It never opens a listening socket.
4. **Per-device ed25519 keys** replace passwords after onboarding. Host keys use TOFU with explicit fingerprint confirmation.

## Consequences
- ➕ Works with any Debian-based Pi image out of the box. Nothing new is exposed on the network.
- ➕ The same transport carries telemetry, SFTP, the agent chat (ACP), and port forwards.
- ➖ Shell-script features need careful parsing and OS-version gating. Mitigated by JSON-emitting scripts and recipe tests.
- ➖ The sudo password may need to be stored (in the OS keychain) for privileged features. Users can opt instead for a scoped sudoers rule for `pinasd`.
