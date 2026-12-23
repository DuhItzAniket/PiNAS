#!/bin/bash
set -uo pipefail
SSID="${PINAS_PARAM_SSID:-}"
if [ -n "$SSID" ]; then
  SAFE_SSID=$(printf '%s' "$SSID" | tr -c 'A-Za-z0-9._-' '_' | sed 's/^_*//; s/_*$//')
  [ -n "$SAFE_SSID" ] || SAFE_SSID="network"
  nmcli con delete "pinas-wifi-${SAFE_SSID}" >/dev/null 2>&1 || true
else
  nmcli -t -f NAME con show | grep '^pinas-wifi-' | while read -r c; do
    nmcli con delete "$c" >/dev/null 2>&1 || true
  done
fi
rm -f /var/lib/pinas/recipes/wifi-client.json
exit 0
