# PiNAS Architecture

> Status: **Draft v0.1** (planning). This document describes the target architecture. Each part notes the phase that implements it. Decisions are recorded in [`docs/adr/`](adr/).

## Contents

1. [Goals & non-goals](#1-goals--non-goals)
2. [System context](#2-system-context)
3. [Technology stack](#3-technology-stack)
4. [Component architecture](#4-component-architecture)
5. [Crate map & dependency rules](#5-crate-map--dependency-rules)
6. [Connectivity model](#6-connectivity-model)
7. [Key flows (sequence diagrams)](#7-key-flows)
8. [Data model](#8-data-model)
9. [Recipe engine](#9-recipe-engine)
10. [ZeroClaw agent integration](#10-zeroclaw-agent-integration)
11. [Telemetry](#11-telemetry)
12. [On-Pi footprint](#12-on-pi-footprint)
13. [Security model](#13-security-model)
14. [Platform matrix](#14-platform-matrix)
15. [Error handling, logging & observability](#15-error-handling-logging--observability)
16. [Testing strategy](#16-testing-strategy)
17. [Build, release & distribution](#17-build-release--distribution)

---

## 1. Goals & non-goals

### Goals
- **G1 GUI-first Pi management** for people who aren't comfortable with the command line, with no feature that *requires* a terminal.
- **G2 One codebase, five platforms**: Windows, macOS, Linux, Android, iOS, all in Rust.
- **G3 Any Pi, stock OS**: work against an unmodified Raspberry Pi OS (Bookworm/Trixie) over SSH. No mandatory on-device install.
- **G4 Always reachable**: provide and manage several access paths (LAN, hotspot, USB) and fail over between them.
- **G5 Safe changes**: every risky operation is previewed, backed up, and auto-reverted on failure.
- **G6 Transparent & educational**: every action can show the exact shell commands it runs.
- **G7 Agent-ready**: first-class support for running and chatting with the ZeroClaw AI agent on the Pi.

### Non-goals (for 1.0)
- Cloud relay / remote access over the internet (planned post-1.0 via Tailscale/WireGuard integration).
- Managing non-Debian distros (Arch, Alpine). Generic mode may work but isn't supported.
- Replacing full NAS distros (OpenMediaVault, TrueNAS). PiNAS covers the 80% use case.
- Multi-user / team access control on the PiNAS side.

---

## 2. System context

```mermaid
flowchart TB
    user(["👤 User<br/>(GUI-first, not CLI-savvy)"])

    subgraph devices["User devices"]
        desk["PiNAS Desktop<br/>Windows · macOS · Linux"]
        mob["PiNAS Mobile<br/>Android · iOS"]
    end

    subgraph pis["Raspberry Pi fleet"]
        pi1["Pi Zero 2 W"]
        pi2["Pi 5 (NAS)"]
        pi3["Pi 4"]
    end

    ext1["Raspberry Pi image server<br/>(OS list + images)"]
    ext2["GitHub Releases<br/>(ZeroClaw, PiNAS updates)"]
    ext3["LLM providers<br/>(Anthropic · OpenAI · OpenRouter · Ollama)"]
    sd[("SD card / USB drive")]

    user --> desk & mob
    desk -->|"SSH: LAN / AP / USB"| pi1 & pi2 & pi3
    mob -->|"SSH: LAN / AP"| pi1 & pi2
    desk -->|"flash image"| sd
    desk -.->|"download OS images"| ext1
    desk & mob -.->|"app updates"| ext2
    pi1 & pi2 -.->|"install ZeroClaw"| ext2
    pi1 & pi2 -.->|"agent inference (HTTPS)"| ext3
```

---

## 3. Technology stack

| Concern | Choice | Notes / Alternatives |
|---|---|---|
| Language | **Rust (stable)** everywhere, backend and UI | Pi companion also Rust |
| App shell | **Tauri 2** | Desktop + Android + iOS from one project. See [ADR-0001](adr/0001-ui-stack.md) |
| UI framework | **Leptos** (CSR, compiled to WASM, built with Trunk) | Fine-grained reactivity. Alternative: Dioxus |
| Styling | Tailwind CSS (or UnoCSS) + a small design-system crate | Dark/light themes, large touch targets on mobile |
| Terminal widget | xterm.js (via `wasm-bindgen` interop) | The one JS dependency, for a full VT100 terminal |
| Charts | Lightweight SVG charts in Leptos (or uPlot via interop) | Dashboard sparklines |
| Async runtime | `tokio` | |
| SSH / SFTP | **`russh`** + `russh-sftp` (pure Rust) | No OpenSSL / libssh2, so it cross-compiles to mobile cleanly. See [ADR-0002](adr/0002-agentless-ssh.md) |
| Key generation | `ssh-key` (ed25519) | |
| mDNS discovery | `mdns-sd` | Android needs a `MulticastLock` (Tauri mobile plugin) |
| Local DB | SQLite via `rusqlite` (`bundled`) | Migrations with `refinery` or embedded SQL |
| Secrets | `keyring` (Win Credential Manager / macOS & iOS Keychain / Linux Secret Service); Android Keystore via a small Tauri plugin | Secrets **never** stored in SQLite |
| Serialization | `serde`, `serde_json`, `toml` | |
| Errors | `thiserror` (libs), `anyhow` (bins) | |
| Logging | `tracing` + `tracing-subscriber`, rolling file appender | Secrets redacted at the source |
| Image flashing | `pinas-flash` with platform raw-device writers | Desktop only; needs elevation |
| Updates | `tauri-plugin-updater` (signed) | Desktop; mobile via stores |
| CI | GitHub Actions (fmt, clippy, test, mobile build checks) | |

---

## 4. Component architecture

```mermaid
flowchart TB
    subgraph UI["Presentation: Leptos (WASM)"]
        direction LR
        P1["Devices & Onboarding Wizard"]
        P2["Dashboard"]
        P3["Network Center"]
        P4["Storage / NAS"]
        P5["System: services · packages · power"]
        P6["Files (SFTP)"]
        P7["Terminal"]
        P8["Agent Chat"]
        P9["Recipes & Activity Log"]
        P10["Settings"]
    end

    subgraph BRIDGE["Tauri IPC bridge (apps/pinas-app/src-tauri)"]
        CMD["tauri::command handlers<br/>(request/response)"]
        EVT["Event channels<br/>(streams: logs, telemetry, chat tokens, job progress)"]
    end

    subgraph CORE["Core (crates/pinas-core)"]
        DM["DeviceManager"]
        SP["SessionPool<br/>(endpoint failover, keep-alive)"]
        JR["JobRunner<br/>(progress · cancel · audit)"]
        TC["TelemetryCollector"]
        RE["RecipeEngine"]
        AGS["AgentService"]
        AL["AuditLog"]
    end

    subgraph ADAPTERS["Adapters"]
        SSH["pinas-ssh"]
        DISC["pinas-discovery"]
        ST["pinas-store"]
        BRD["pinas-boards"]
        REC["pinas-recipes"]
        AGT["pinas-agent"]
        FL["pinas-flash (desktop)"]
    end

    subgraph PLAT["Platform plugins (Tauri)"]
        K["Secure storage<br/>(Keychain / Keystore)"]
        ML["Android MulticastLock"]
        FP["File picker / share sheet"]
        EL["Elevation helper (desktop flash)"]
    end

    UI <--> CMD
    EVT --> UI
    CMD --> DM & JR & RE & AGS & TC
    DM --> ST & BRD & DISC
    SP --> SSH
    JR --> SP
    RE --> REC & SP
    AGS --> AGT --> SP
    TC --> SP
    JR --> AL --> ST
    ST --> K
    DISC --> ML
    FL --> EL
```

### Responsibilities

| Component | Responsibility |
|---|---|
| **DeviceManager** | CRUD for device profiles, endpoints, credentials (by vault reference), board detection & capability resolution. |
| **SessionPool** | One multiplexed SSH connection per device. Tries endpoints in priority order (e.g. USB → LAN → AP), handles keep-alive and reconnect, and exposes `exec`, `exec_sudo`, `sftp`, `forward_local`, `open_shell`. |
| **JobRunner** | Runs every mutating operation as a *Job* with typed progress events, cancellation, timeouts, and an audit record. Ensures one mutating job per device at a time. |
| **RecipeEngine** | Plans (check → diff → apply → verify → rollback) and executes [recipes](RECIPES.md). Handles *connection-safe apply* for network changes. |
| **TelemetryCollector** | Polls (agentless) or subscribes (`pinasd`) to metrics. Throttles when the UI isn't visible. |
| **AgentService** | Manages ZeroClaw: install, update, config (schema-driven forms), service lifecycle, ACP chat sessions. |
| **AuditLog** | Append-only record of who/what/when, plus commands run (secrets redacted). Feeds the Activity view. |

### UI ↔ backend contract
- All request/response and event payload types live in **`pinas-protocol`**, compiled both natively (backend) and to `wasm32-unknown-unknown` (Leptos). That gives type-safe IPC with no duplicated schema.
- Commands are **coarse-grained and intent-based** (`apply_recipe(device, recipe, params)`), not raw shell access. The one exception is the Terminal page, which is explicitly a raw shell.
- Long-running work returns a `JobId` immediately. Progress, logs, and the result arrive as events on `job://{id}`.

---

## 5. Crate map & dependency rules

```mermaid
flowchart BT
    proto["pinas-protocol<br/>(serde types, no I/O, wasm-safe)"]
    boards["pinas-boards<br/>(capability DB)"]
    store["pinas-store"]
    ssh["pinas-ssh"]
    disc["pinas-discovery"]
    rec["pinas-recipes"]
    agent["pinas-agent"]
    flash["pinas-flash"]
    core["pinas-core"]
    app["apps/pinas-app<br/>(Tauri + Leptos)"]
    cli["apps/pinas-cli"]
    pinasd["pi/pinasd"]

    boards --> proto
    store --> proto
    ssh --> proto
    disc --> proto
    rec --> proto & boards
    agent --> proto
    flash --> proto
    core --> proto & boards & store & ssh & disc & rec & agent
    app --> core & flash
    cli --> core
    pinasd --> proto
```

**Rules**
1. `pinas-protocol` has **no I/O** and must compile to `wasm32-unknown-unknown`.
2. Adapter crates never depend on each other except through `pinas-protocol` (and `pinas-recipes → pinas-boards` for compatibility checks).
3. Only `pinas-core` composes adapters. Apps depend on `pinas-core`, never on adapters directly (except `pinas-flash`, which is desktop-only and feature-gated).
4. Platform-specific code lives behind `cfg(target_os)` in adapters or in Tauri plugins, never in `pinas-core`.
5. `pinas-cli` shares 100% of behavior with the GUI. That makes it the primary integration-test harness.

---

## 6. Connectivity model

A device has **multiple endpoints**. The SessionPool picks the best one that's reachable and fails over transparently.

| Endpoint kind | Typical address | Platforms | Provisioned by |
|---|---|---|---|
| `Usb` | `10.55.0.1` (RNDIS) / `10.55.1.1` (ECM) | Desktop | Recipe `usb-gadget-ethernet` |
| `Lan` | `hostname.local`, `hostname`, or DHCP IP | All | Pi OS / onboarding |
| `AccessPoint` | `192.168.4.1` on SSID `<host>-AP` | All | Recipe `wifi-access-point` |
| `Remote` *(post-1.0)* | Tailscale/WireGuard IP | All | Future recipe |

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Probing: open(device)
    Probing --> Authenticating: TCP 22 reachable on best endpoint
    Probing --> Unreachable: all endpoints failed
    Authenticating --> HostKeyMismatch: fingerprint changed
    Authenticating --> Connected: key/password accepted
    Authenticating --> AuthFailed: rejected
    Connected --> Degraded: keep-alive missed
    Degraded --> Connected: keep-alive ok
    Degraded --> Reconnecting: timeout
    Reconnecting --> Probing: try next endpoint
    Unreachable --> Probing: retry (backoff) / user action
    HostKeyMismatch --> [*]: user must re-trust explicitly
    AuthFailed --> Idle: user edits credentials
    Connected --> Idle: close()
```

**Why these specific defaults?** They come from real-world testing on a Pi Zero 2 W running Pi OS Trixie:
- The stock `g_ether` gadget often fails to bind a driver on Windows. A **configfs composite gadget** (RNDIS config with Microsoft OS descriptors, plus a CDC-ECM config) gets Windows to load its built-in RNDIS driver automatically, while macOS/Linux use ECM.
- The Broadcom Wi-Fi chip supports **one managed + one AP interface on a single channel**. The AP is created as a virtual `uap0` interface, and a NetworkManager dispatcher keeps the AP's channel in sync with the upstream Wi-Fi.
- The USB DHCP server advertises **no default gateway or DNS**, so plugging in the Pi never hijacks the host's internet route.

---

## 7. Key flows

### 7.1 Add a device (onboarding wizard)

```mermaid
sequenceDiagram
    autonumber
    actor U as User
    participant UI as PiNAS UI
    participant C as pinas-core
    participant D as pinas-discovery
    participant S as pinas-ssh
    participant V as Secret vault
    participant Pi as Raspberry Pi

    U->>UI: Add device → choose board (e.g. Zero 2 W)
    UI->>U: "Is the SD card already flashed?"
    alt Not flashed (desktop)
        UI->>C: start flash flow (see 7.5)
    end
    UI->>D: discover()
    D-->>UI: candidates (mDNS _ssh._tcp, USB 10.55.0.1, hostname)
    U->>UI: select candidate, enter username + password
    UI->>C: connect(endpoint, password)
    C->>S: TCP + SSH handshake
    S-->>C: host key fingerprint (SHA256)
    C-->>UI: ask user to verify fingerprint (TOFU)
    U->>UI: Trust
    C->>S: auth(password)
    C->>C: generate per-device ed25519 key
    C->>S: append pubkey to ~/.ssh/authorized_keys
    C->>V: store private key (+ sudo password, if user opts in)
    C->>S: reconnect with key ✔
    C->>S: inventory script (model, OS, arch, RAM, disks, interfaces)
    S->>Pi: exec
    Pi-->>C: JSON inventory
    C->>C: resolve board capabilities
    C-->>UI: device ready + suggested setups (USB access, hotspot, NAS, agent)
```

### 7.2 Privileged command execution

```mermaid
sequenceDiagram
    participant J as JobRunner
    participant S as SessionPool
    participant Pi as Pi (sshd)

    J->>S: exec_sudo(script, env)
    S->>Pi: SFTP upload /tmp/pinas-{job}.sh (mode 0700)
    S->>Pi: exec sudo -S -p '' bash /tmp/pinas-{job}.sh (no PTY)
    S->>Pi: stdin ← sudo password (from vault), then EOF
    Pi-->>S: stdout/stderr stream
    S-->>J: progress events (secrets redacted)
    Pi-->>S: exit status
    S->>Pi: rm /tmp/pinas-{job}.sh
```

> **No PTY for sudo.** With a PTY, the password is echoed back into the output stream. Feeding it via stdin to `sudo -S` without a PTY avoids that. Optionally, users can install a scoped sudoers rule for `pinasd` (Phase 2+) and skip storing the password at all.

### 7.3 Connection-safe network change (auto-rollback)

```mermaid
sequenceDiagram
    autonumber
    participant UI
    participant R as RecipeEngine
    participant Pi

    UI->>R: apply "wifi-access-point" (preview approved)
    R->>Pi: snapshot NM connections + config files to /var/lib/pinas/rollback/{id}
    R->>Pi: arm watchdog (systemd-run --on-active=120 pinas-rollback {id})
    R->>Pi: apply changes
    Note over Pi: connection may drop here
    R->>R: reconnect via any endpoint (USB / LAN / AP)
    alt reconnected and verify() passes
        R->>Pi: disarm watchdog, mark committed
        R-->>UI: ✅ applied
    else no contact within 120 s
        Pi->>Pi: watchdog fires → restore snapshot → restart NetworkManager
        R->>R: reconnect on the original endpoint
        R-->>UI: ↩️ rolled back automatically (with logs)
    end
```

### 7.4 Agent chat (ZeroClaw over ACP)

```mermaid
sequenceDiagram
    participant UI as Chat page
    participant A as AgentService
    participant S as SSH channel
    participant Z as zeroclaw acp (on Pi)

    UI->>A: open chat(device, agent alias)
    A->>S: exec ~/.cargo/bin/zeroclaw acp --agent {alias}
    S->>Z: stdin/stdout = JSON-RPC 2.0
    A->>Z: initialize
    Z-->>A: capabilities
    A->>Z: session/new
    Z-->>A: sessionId
    UI->>A: user message
    A->>Z: session/prompt {sessionId, text}
    loop streaming
        Z-->>A: notification (delta / tool call / status)
        A-->>UI: event chat/{session} (render tokens)
    end
    UI->>A: stop
    A->>Z: session/stop
```

### 7.5 Flash & pre-configure (desktop, Phase 6)

```mermaid
flowchart LR
    A["Pick board"] --> B["Fetch OS list<br/>(filter by board/arch)"]
    B --> C["Download image<br/>(cache + SHA256 verify)"]
    C --> D["Choose target disk<br/>(removable only, confirm twice)"]
    D --> E["Write raw image<br/>(elevated helper)"]
    E --> F["Read-back verify"]
    F --> G["Mount FAT boot partition"]
    G --> H["Write cloud-init:<br/>user-data · network-config · meta-data"]
    H --> I["Optional: enable USB gadget<br/>(config.txt overlay + first-boot recipe)"]
    I --> J["Eject → boot Pi → auto-discover"]
```

Recent Raspberry Pi OS images (Trixie) boot with cloud-init `nocloud` data on the FAT partition (`user-data`, `network-config`, `meta-data`). PiNAS writes those files directly, so no ext4 access is needed from Windows/macOS. Older images fall back to the `firstrun.sh` / `custom.toml` mechanism.

---

## 8. Data model

```mermaid
erDiagram
    DEVICE ||--o{ ENDPOINT : "reachable via"
    DEVICE ||--|| CREDENTIAL : "authenticates with"
    DEVICE ||--o{ HOST_KEY : "trusts"
    DEVICE ||--o{ RECIPE_RUN : "has history"
    DEVICE ||--o{ AGENT_SESSION : "chats"
    DEVICE ||--o{ AUDIT_EVENT : "logs"
    BOARD ||--o{ DEVICE : "is model of"

    DEVICE {
        uuid id PK
        string name
        string board_id FK
        string os_release
        string arch
        string hostname
        json tags
        datetime created_at
        datetime last_seen
    }
    ENDPOINT {
        uuid id PK
        uuid device_id FK
        enum kind "usb|lan|ap|remote"
        string host
        int port
        int priority
        datetime last_ok
    }
    CREDENTIAL {
        uuid device_id PK
        string username
        enum auth "key|password"
        string vault_ref "keychain item id, never the secret"
        bool sudo_password_stored
    }
    HOST_KEY {
        uuid id PK
        uuid device_id FK
        string algorithm
        string sha256_fingerprint
        datetime first_seen
    }
    BOARD {
        string id PK
        string display_name
        string model_match "regex on /proc/device-tree/model"
        json capabilities
    }
    RECIPE_RUN {
        uuid id PK
        uuid device_id FK
        string recipe_id
        string recipe_version
        json params
        enum status "planned|running|committed|rolled_back|failed"
        datetime started_at
        datetime finished_at
    }
    AGENT_SESSION {
        uuid id PK
        uuid device_id FK
        string agent_alias
        string title
        datetime updated_at
    }
    AUDIT_EVENT {
        uuid id PK
        uuid device_id FK
        string action
        string commands_redacted
        int exit_code
        datetime at
    }
```

Storage locations follow OS conventions (`directories` crate): e.g. `%APPDATA%\PiNAS\` on Windows, `~/Library/Application Support/PiNAS/` on macOS, `~/.local/share/pinas/` on Linux, and app sandbox storage on mobile.

---

## 9. Recipe engine

Recipes are **declarative bundles** (TOML manifest + shell steps) that turn multi-step CLI procedures into safe GUI actions. Full spec: [RECIPES.md](RECIPES.md).

```mermaid
flowchart LR
    M["Manifest<br/>(params, requires, steps)"] --> CMP{"Board & OS<br/>compatible?"}
    CMP -- no --> X["Hide / explain why"]
    CMP -- yes --> CHK["check()<br/>already applied?"]
    CHK -- yes --> OK["Nothing to do"]
    CHK -- no --> PLAN["Plan + preview<br/>(commands, files, reboot?)"]
    PLAN --> SNAP["Snapshot"]
    SNAP --> APPLY["apply()"]
    APPLY --> VER["verify()"]
    VER -- pass --> COMMIT["Commit + audit"]
    VER -- fail --> RB["rollback()"]
```

Built-in recipes shipped at launch (seeded from the working Zero 2 W setup):
`usb-gadget-ethernet`, `wifi-access-point`, `wifi-client`, `static-ip`, `zeroclaw-install`, `samba-share`, `mount-disk`, `ssh-harden`.

---

## 10. ZeroClaw agent integration

ZeroClaw is a single-binary Rust AI agent runtime. PiNAS integrates with it through **its own documented interfaces only**:

| Capability | ZeroClaw interface | PiNAS feature |
|---|---|---|
| Install / update | Official `install.sh --prebuilt --skip-quickstart`, `zeroclaw update` | One-click install with arch detection (aarch64 / armv7; armv6 falls back to source build or is flagged unsupported) |
| First-time setup | `zeroclaw quickstart --model-provider … --model … --api-key …` | Provider picker form; the API key goes straight from the vault to the Pi over SSH stdin and is never logged |
| Settings | `zeroclaw config schema` (JSON Schema), `config get/set/list` | **Auto-generated settings forms** from the schema. Secrets use masked inputs |
| Run always-on | `zeroclaw service install/start/stop/status/logs` (systemd user service; PiNAS enables `loginctl enable-linger`) | Service toggle + live logs |
| Chat | `zeroclaw acp` (JSON-RPC 2.0 over stdio: `initialize`, `session/new`, `session/prompt`, `session/stop`) | Chat UI over an SSH exec channel, **no network port opened** |
| Health | `zeroclaw doctor`, `zeroclaw status` | Health card on the dashboard |
| Automation | `zeroclaw cron …`, `zeroclaw skills …` | Scheduled tasks & skills manager |
| Web dashboard | `zeroclaw gateway` (HTTP/WebSocket) | Optional: opened through an SSH local port-forward, bound to `127.0.0.1` on the Pi |

The `pinas-agent` crate wraps ACP as a typed async client (`AcpClient::prompt(..) -> impl Stream<Item = AgentEvent>`). The transport is generic over `AsyncRead + AsyncWrite`, so it's unit-testable without SSH.

---

## 11. Telemetry

| Mode | How | When |
|---|---|---|
| **Agentless** (default) | One SSH exec every *n* seconds of a tiny POSIX script that prints JSON (`/proc/stat`, `/proc/meminfo`, `/sys/class/thermal`, `vcgencmd get_throttled`, `df -P`, `/proc/net/dev`, uptime) | Works on any Pi, no install |
| **pinasd** (optional, Phase 2+) | `pinasd --stdio` launched over SSH, streams JSON-RPC notifications | Lower overhead, richer data (per-process, SMART, events) |

Polling backs off (e.g. 2 s → 30 s) when the dashboard isn't visible or the app is in the background (important on mobile).

---

## 12. On-Pi footprint

| Item | Required? | Location |
|---|---|---|
| SSH public key | Yes (installed at onboarding) | `~/.ssh/authorized_keys` |
| Rollback snapshots | During recipe runs | `/var/lib/pinas/rollback/` |
| Recipe state markers | Yes (for idempotency) | `/var/lib/pinas/recipes/*.json` |
| Helper scripts / units | Per recipe | `/usr/local/sbin/pinas-*`, `/etc/systemd/system/pinas-*` |
| `pinasd` | Optional | `/usr/local/bin/pinasd` (no listening socket; stdio only) |

Everything PiNAS creates is prefixed `pinas-` and listed by `pinas inventory`, so a user can see and uninstall all of it.

---

## 13. Security model

| Threat | Mitigation |
|---|---|
| Stolen device profile DB | No secrets in SQLite. Keys and passwords live in the OS keychain / Android Keystore. |
| MITM on first connect | TOFU with an explicit fingerprint display. Hard stop on a host-key change (requires explicit re-trust). |
| Password reuse / weak passwords | After onboarding, switch to per-device ed25519 keys. Offer to disable SSH password auth (`ssh-harden` recipe) once a key is verified. |
| Secrets in logs | `tracing` redaction layer. Sudo password and API keys only go through stdin. No PTY when using sudo. |
| Exposed services | No new listening ports. Agent chat, telemetry, and gateway access run through the SSH connection. Gateway is bound to localhost. |
| Bricking via bad config | Snapshots + watchdog rollback for network/boot changes. `config.txt` edits are validated and backed up. |
| Malicious recipes | Built-in recipes are signed with the release. Third-party recipes are opt-in, shown in full before running, and flagged as unsigned. |
| Destructive disk ops | Removable-only filter, device-identity check (serial + size), typed confirmation. |
| Supply chain | `cargo-deny` (licenses/advisories), `cargo-audit` in CI, pinned toolchain, signed release artifacts. |

See [SECURITY.md](../SECURITY.md) for vulnerability reporting.

---

## 14. Platform matrix

| Capability | Windows | macOS | Linux | Android | iOS |
|---|:-:|:-:|:-:|:-:|:-:|
| SSH over LAN / AP | ✅ | ✅ | ✅ | ✅ | ✅ |
| SSH over USB cable | ✅ (RNDIS) | ✅ (ECM) | ✅ (ECM) | ⚠️ experimental (OTG + ECM) | ❌ |
| mDNS discovery | ✅ | ✅ | ✅ | ✅ (MulticastLock) | ✅ (local-network permission) |
| Flash SD card | ✅ | ✅ | ✅ | ❌ | ❌ |
| Terminal | ✅ | ✅ | ✅ | ✅ | ✅ |
| SFTP files | ✅ | ✅ | ✅ | ✅ (SAF) | ✅ (Files app) |
| Agent chat | ✅ | ✅ | ✅ | ✅ | ✅ |
| Background telemetry | ✅ | ✅ | ✅ | Limited | Limited |

---

## 15. Error handling, logging & observability

- Library crates expose typed errors (`thiserror`). The UI maps them to **human-readable explanations plus a suggested fix** (e.g. `AuthFailed` → "Wrong username or password. On Pi OS the username is the one you chose in Raspberry Pi Imager.").
- Each job has a correlation ID that ties together UI events, backend logs, and audit entries.
- "Copy diagnostics" builds a redacted bundle (app logs, device inventory, recent job logs) for bug reports.
- No analytics or phone-home telemetry. Crash reporting, if ever added, will be opt-in.

---

## 16. Testing strategy

| Level | What | Tooling |
|---|---|---|
| Unit | Parsers (inventory JSON, `nmcli`, `lsblk`), state machines, recipe planner | `cargo test` |
| Protocol | ACP client against a scripted fake server | in-memory duplex streams |
| Integration | SSH, sudo, SFTP, recipes against a Debian (arm64/amd64) container running sshd + systemd | `testcontainers`, GitHub Actions |
| Recipe | `check → apply → verify → rollback → check` cycle must be idempotent | Container + QEMU arm64 Debian image |
| Hardware-in-the-loop | Real Pi boards (Zero 2 W, Pi 4, Pi 5) on a self-hosted runner | Nightly, optional |
| UI | Component tests + end-to-end smoke tests | `wasm-bindgen-test`, Tauri WebDriver |
| Mobile | Build checks on every PR, emulator smoke tests on release branches | Android emulator, Xcode simulator |

---

## 17. Build, release & distribution

```mermaid
flowchart LR
    PR["Pull request"] --> CI["CI: fmt · clippy · test<br/>wasm check · cargo-deny"]
    CI --> MAIN["main"]
    MAIN --> TAG["tag vX.Y.Z"]
    TAG --> REL["Release workflow"]
    REL --> W["Windows: MSI / NSIS (signed)"]
    REL --> M["macOS: DMG (universal, notarized)"]
    REL --> L["Linux: AppImage · .deb · .rpm"]
    REL --> A["Android: APK / AAB"]
    REL --> I["iOS: TestFlight / App Store"]
    REL --> P["pinasd: aarch64 · armv7 · armv6 binaries"]
    REL --> U["Signed updater manifest"]
```

Versioning follows SemVer. Recipes carry their own versions so they can be updated independently of the app.
