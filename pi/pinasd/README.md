# pinasd (optional on-Pi companion), Phase 2+

A tiny Rust binary that PiNAS can install on the Pi for richer, lower-overhead telemetry and events.

- **Launched on demand over SSH** as `pinasd --stdio`. It speaks JSON-RPC on stdin/stdout and **never opens a listening socket**.
- Targets: `aarch64-unknown-linux-gnu`, `armv7-unknown-linux-gnueabihf`, `arm-unknown-linux-gnueabihf` (armv6).
- Budget: < 5 MB RSS on a Pi Zero 2 W.
- Fully optional. Every PiNAS feature also works agentless (see [ADR-0002](../../docs/adr/0002-agentless-ssh.md)).
