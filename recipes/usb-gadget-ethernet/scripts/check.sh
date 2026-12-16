#!/bin/bash
# exit 0 = applied, 1 = not applied, 2 = not applicable
set -uo pipefail
CFG=/boot/firmware/config.txt; [ -f "$CFG" ] || CFG=/boot/config.txt
systemctl is-enabled --quiet pinas-usb-gadget.service 2>/dev/null || exit 1
grep -qs '^dtoverlay=dwc2,dr_mode=peripheral$' "$CFG" || exit 1
nmcli -t -f NAME con show | grep -qx 'pinas-usb-rndis' || exit 1
nmcli -t -f NAME con show | grep -qx 'pinas-usb-ecm' || exit 1
echo "USB cable access is configured"
exit 0
