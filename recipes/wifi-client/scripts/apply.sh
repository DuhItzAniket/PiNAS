#!/bin/bash
set -euo pipefail
SSID="${PINAS_PARAM_SSID:?SSID is required}"
PASS="${PINAS_PARAM_PASSWORD:-}"
HIDDEN="${PINAS_PARAM_HIDDEN:-false}"
PRIO="${PINAS_PARAM_PRIORITY:-10}"

SAFE_SSID=$(printf '%s' "$SSID" | tr -c 'A-Za-z0-9._-' '_' | sed 's/^_*//; s/_*$//')
[ -n "$SAFE_SSID" ] || SAFE_SSID="network"
CON_NAME="pinas-wifi-${SAFE_SSID}"

echo "::progress:: 15 Configuring Wi-Fi profile '$CON_NAME'"
nmcli con delete "$CON_NAME" >/dev/null 2>&1 || true

ARGS=(
  con add type wifi ifname wlan0 con-name "$CON_NAME"
  autoconnect yes
  connection.autoconnect-priority "$PRIO"
  ssid "$SSID"
  802-11-wireless.mode infrastructure
)
if [ "$HIDDEN" = "true" ]; then
  ARGS+=(802-11-wireless.hidden yes)
fi
if [ -n "$PASS" ]; then
  ARGS+=(wifi-sec.key-mgmt wpa-psk wifi-sec.psk "$PASS")
fi
nmcli "${ARGS[@]}" >/dev/null

echo "::progress:: 60 Connecting to '$SSID'"
nmcli con up "$CON_NAME" >/dev/null

mkdir -p /var/lib/pinas/recipes
printf '{"id":"wifi-client","version":"%s","connection":"%s"}\n' "${PINAS_RECIPE_VERSION:-1.0.0}" "$CON_NAME" > /var/lib/pinas/recipes/wifi-client.json
echo "::progress:: 100 Connected to '$SSID'"
