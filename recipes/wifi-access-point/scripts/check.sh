#!/bin/bash
set -uo pipefail
command -v iw >/dev/null || { echo "iw not installed"; exit 1; }
iw list 2>/dev/null | grep -q '#{ AP }' || { echo "Wi-Fi chip cannot run a hotspot alongside client mode"; exit 2; }
systemctl is-enabled --quiet pinas-uap0.service 2>/dev/null || exit 1
nmcli -t -f NAME con show | grep -qx 'pinas-ap' || exit 1
echo "Hotspot is configured"
exit 0
