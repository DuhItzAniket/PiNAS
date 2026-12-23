#!/bin/bash
set -uo pipefail
SSID="${PINAS_PARAM_SSID:-}"
if [ -n "$SSID" ]; then
  SAFE_SSID=$(printf '%s' "$SSID" | tr -c 'A-Za-z0-9._-' '_' | sed 's/^_*//; s/_*$//')
  [ -n "$SAFE_SSID" ] || SAFE_SSID="network"
  CON_NAME="pinas-wifi-${SAFE_SSID}"
  nmcli -t -f NAME con show --active | grep -qx "$CON_NAME" || { echo "Profile '$CON_NAME' is not active"; exit 1; }
  echo "Wi-Fi client connected via $CON_NAME"
  exit 0
fi
nmcli -t -f NAME con show --active | grep -q '^pinas-wifi-' || { echo "No active pinas-wifi profile"; exit 1; }
echo "Wi-Fi client profile is active"
exit 0
