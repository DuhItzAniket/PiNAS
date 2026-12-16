# Security Policy

PiNAS handles SSH keys, passwords, and root access to your devices, so security reports are taken seriously.

## Reporting a vulnerability
Please **do not open a public issue**. Use GitHub's [private vulnerability reporting](https://github.com/DuhItzAniket/PiNAS/security/advisories/new) instead. You'll get an acknowledgement within 7 days.

## Supported versions
PiNAS is pre-1.0. Only the latest release / `main` receives fixes.

## Design commitments
- Secrets live only in the OS keychain / Android Keystore, never in the PiNAS database or logs.
- Host keys are verified (trust on first use with fingerprint display). A changed key blocks the connection.
- No listening ports are added on the Pi by PiNAS. Agent chat, telemetry, and file transfer run over SSH.
- Privileged commands receive the sudo password over stdin without a PTY.
- Risky changes are snapshotted and auto-reverted on failure.

See [ARCHITECTURE.md §13](docs/ARCHITECTURE.md#13-security-model) for the threat model.
