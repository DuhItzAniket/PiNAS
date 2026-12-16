#!/bin/bash
# Uses ZeroClaw's official installer in non-interactive prebuilt mode.
# Provider/API-key setup is a separate step (PiNAS Agent page -> `zeroclaw quickstart`).
set -euo pipefail
echo "::progress:: 10 Downloading official installer"
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
curl -fsSL https://raw.githubusercontent.com/zeroclaw-labs/zeroclaw/master/install.sh -o "$TMP/install.sh"

echo "::progress:: 30 Installing prebuilt binary (this can take a minute on Zero-class boards)"
bash "$TMP/install.sh" --prebuilt --skip-quickstart </dev/null >"$TMP/log" 2>&1 || {
  sed 's/\x1b\[[0-9;]*m//g' "$TMP/log" | tail -n 30; exit 1; }
sed 's/\x1b\[[0-9;]*m//g' "$TMP/log" | grep -E '✓|Installed|Error' || true

echo "::progress:: 85 Enabling user services to run without an active login"
# Requires the sudo-capable login user; PiNAS runs this line via exec_sudo.
if sudo -n true 2>/dev/null; then sudo loginctl enable-linger "$USER"; else
  echo "::warn:: run 'sudo loginctl enable-linger $USER' to keep the agent running after logout"; fi

echo "::progress:: 100 $("$HOME/.cargo/bin/zeroclaw" --version) installed"
