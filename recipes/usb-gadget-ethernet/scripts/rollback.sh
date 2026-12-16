#!/bin/bash
set -uo pipefail
systemctl disable pinas-usb-gadget.service 2>/dev/null || true
G=/sys/kernel/config/usb_gadget/pinas
if [ -d "$G" ]; then
  echo "" > "$G/UDC" 2>/dev/null || true
  rm -f "$G"/os_desc/c.1 "$G"/configs/c.*/{rndis,ecm}.usb* 2>/dev/null || true
  rmdir "$G"/configs/c.*/strings/0x409 "$G"/configs/c.* "$G"/functions/* "$G"/strings/0x409 "$G" 2>/dev/null || true
fi
rm -f /etc/systemd/system/pinas-usb-gadget.service /usr/local/sbin/pinas-usb-gadget
systemctl daemon-reload
for c in pinas-usb-rndis pinas-usb-ecm; do nmcli con delete "$c" >/dev/null 2>&1 || true; done
rm -f /etc/NetworkManager/dnsmasq-shared.d/50-pinas-usb-no-gateway.conf /var/lib/pinas/recipes/usb-gadget-ethernet.json
# config.txt is restored from the snapshot by the engine.
exit 0
