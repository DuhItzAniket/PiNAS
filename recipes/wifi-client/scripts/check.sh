#!/bin/bash
# exit 0 = applied, 1 = not applied, 2 = not applicable
set -uo pipefail
command -v nmcli >/dev/null || { echo "NetworkManager (nmcli) not installed"; exit 2; }
nmcli -t -f DEVICE,TYPE dev status | grep -q ':wifi$' || { echo "No Wi-Fi interface found"; exit 2; }
if nmcli -t -f NAME con show | grep -q '^pinas-wifi-'; then
  echo "PiNAS-managed Wi-Fi client profile exists"
  exit 0
fi
SSID="${PINAS_PARAM_SSID:-}"
if [ -n "$SSID" ] && nmcli -t -f NAME con show | grep -qx "$SSID"; then
  echo "Wi-Fi profile '$SSID' already exists"
  exit 0
fi
exit 1
