#!/bin/bash
set -uo pipefail
iw dev uap0 info 2>/dev/null | grep -q 'type AP' || { echo "uap0 is not in AP mode"; exit 1; }
nmcli -t -f NAME con show --active | grep -qx 'pinas-ap' || { echo "hotspot profile not active"; exit 1; }
nmcli -t -f DEVICE,STATE dev | grep -q '^wlan0:connected' || echo "::warn:: home Wi-Fi (wlan0) is not connected"
echo "hotspot active: $(iw dev uap0 info | awk '/ssid/{$1="";print substr($0,2)}') on channel $(iw dev uap0 info | awk '/channel/{print $2}')"
exit 0
