# Recipe Specification (v1, draft)

A **recipe** is a versioned, self-contained automation bundle that turns a multi-step CLI procedure (e.g. "make the Pi reachable over USB") into a safe, previewable, reversible GUI action.

Built-in recipes live in [`/recipes`](../recipes). Every manifest is parsed and validated in CI by `pinas-recipes` tests.

## Layout

```
recipes/<id>/
├── recipe.toml        # manifest
└── scripts/
    ├── check.sh       # is it already applied?
    ├── apply.sh       # make the change (idempotent)
    ├── verify.sh      # did it work?
    └── rollback.sh    # undo (best effort; snapshot restore runs first)
```

## Manifest

```toml
[recipe]
id = "wifi-access-point"            # kebab-case, unique
name = "Wi-Fi Hotspot"              # shown in UI
version = "1.0.0"                   # SemVer, independent of app version
category = "network"                # network | storage | system | agent | security
summary = "Let devices connect directly to your Pi's own Wi-Fi network."
reboot = "none"                     # none | recommended | required
connection_risk = "high"            # none | low | high  (high ⇒ watchdog auto-rollback)

[requires]
capabilities = ["wifi", "wifi_concurrent_ap"]   # from pinas-boards
arch = ["aarch64", "armv7", "armv6"]            # optional, defaults to all
network_stack = "networkmanager"                # optional
min_debian = 12                                 # optional (12 = bookworm, 13 = trixie)

[params.ssid]
type = "string"                     # string | secret | bool | int | enum | ipv4_cidr
label = "Hotspot name"
default = "{hostname}-AP"           # {hostname} is substituted at plan time
min_len = 1
max_len = 32

[params.password]
type = "secret"                     # never logged; passed via a 0600 env file, not argv
label = "Hotspot password"
min_len = 8
max_len = 63

[snapshot]
paths = ["/etc/NetworkManager/system-connections", "/etc/netplan"]
nm_connections = true

[steps.check]
script = "scripts/check.sh"
run_as = "root"                     # root | user

[steps.apply]
script = "scripts/apply.sh"
run_as = "root"
timeout_secs = 120

[steps.verify]
script = "scripts/verify.sh"
run_as = "root"

[steps.rollback]
script = "scripts/rollback.sh"
run_as = "root"

[[endpoints]]                       # endpoints registered on the device after commit
kind = "ap"
host = "{param.address_ip}"
priority = 30
```

## Script contract

| Aspect | Rule |
|---|---|
| Shell | `#!/bin/bash` with `set -euo pipefail`. Must run on Raspberry Pi OS Bookworm and Trixie unless `min_debian` says otherwise. |
| Parameters | Exported as `PINAS_PARAM_<NAME>` (upper snake case). Secrets arrive the same way, from a `0600` env file that is deleted after the run. |
| Context | `PINAS_RECIPE_ID`, `PINAS_RECIPE_VERSION`, `PINAS_RUN_ID`, `PINAS_STATE_DIR=/var/lib/pinas`, `PINAS_USER` (the login user) |
| Placeholders (manifest) | `{hostname}`, `{param.<name>}`, and for `ipv4_cidr` params `{param.<name>_ip}` (address without prefix) |
| `check.sh` exit codes | `0` = already applied, `1` = not applied, `2` = not applicable on this device (stdout explains why) |
| `apply.sh` | Must be **idempotent** (safe to re-run). Exit `0` on success. |
| `verify.sh` | Exit `0` if the desired state is live (or will be after the declared reboot). |
| `rollback.sh` | Best effort. Runs *after* the engine restores the snapshot. |
| Progress | Optional stdout lines: `::progress:: <0-100> <message>`, `::warn:: <message>`, `::result:: <json>` |
| Naming on the Pi | Files, units, and connections created by recipes are prefixed `pinas-` |

## Lifecycle

1. **Compatibility:** board capabilities, arch, OS, and network stack are checked. Incompatible recipes are hidden or shown with the reason.
2. **check:** if it exits `0`, the UI shows "Already set up" and offers **Reconfigure** / **Remove**.
3. **Plan & preview:** the user sees parameters, the scripts that will run, files touched, and whether a reboot is needed.
4. **Snapshot:** declared paths and NetworkManager connections are archived to `/var/lib/pinas/rollback/<run-id>/`.
5. **Watchdog** (if `connection_risk = "high"`): `systemd-run --on-active=<n>` arms an automatic restore.
6. **apply → verify → commit**, or **rollback** on failure or timeout.
7. **Audit:** run record + redacted output stored locally; a state marker is written to `/var/lib/pinas/recipes/<id>.json` on the Pi.

## Signing (Phase 8)
Built-in recipes are hashed into the app release and verified before execution. Third-party recipes are allowed only when the user opts in, and are labelled **unsigned**.
