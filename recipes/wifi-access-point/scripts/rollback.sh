#!/bin/bash
set -uo pipefail
nmcli con down pinas-ap >/dev/null 2>&1 || true
nmcli con delete pinas-ap >/dev/null 2>&1 || true
systemctl disable --now pinas-uap0.service 2>/dev/null || true
iw dev uap0 del 2>/dev/null || true
rm -f /etc/systemd/system/pinas-uap0.service /usr/local/sbin/pinas-uap0 \
      /etc/NetworkManager/dispatcher.d/90-pinas-ap-follow-channel \
      /etc/NetworkManager/dnsmasq-shared.d/50-pinas-ap-no-gateway.conf \
      /var/lib/pinas/recipes/wifi-access-point.json
systemctl daemon-reload
# netplan / NM client profiles are restored from the snapshot by the engine.
exit 0
