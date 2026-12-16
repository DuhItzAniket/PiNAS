#!/bin/bash
# Concurrent Wi-Fi client (wlan0) + hotspot (virtual uap0) on one radio.
# The Broadcom/Cypress chip allows 1 managed + 1 AP on a single channel,
# so the AP follows the client's channel via a NetworkManager dispatcher.
set -euo pipefail
SSID="${PINAS_PARAM_SSID:?}"
PASS="${PINAS_PARAM_PASSWORD:?}"
ADDR="${PINAS_PARAM_ADDRESS:-192.168.4.1/24}"
SHARE="${PINAS_PARAM_SHARE_INTERNET:-true}"

echo "::progress:: 5 Installing iw"
command -v iw >/dev/null || DEBIAN_FRONTEND=noninteractive apt-get install -y -q iw >/dev/null

echo "::progress:: 15 Pinning Wi-Fi client profiles to wlan0"
# netplan-generated NM profiles use 'match: {}' (any interface), which would
# let them grab uap0. Bind them to wlan0 instead.
for y in /etc/netplan/*.yaml; do
  [ -f "$y" ] || continue
  if grep -q '^  wifis:' "$y"; then sed -i '/^      match: {}$/d' "$y"; fi
done
command -v netplan >/dev/null && netplan generate 2>/dev/null || true
nmcli con reload
nmcli -t -f UUID,TYPE con show | awk -F: '$2=="802-11-wireless"{print $1}' | while read -r u; do
  [ "$(nmcli -g 802-11-wireless.mode con show "$u")" = "ap" ] && continue
  [ -n "$(nmcli -g connection.interface-name con show "$u")" ] || nmcli con modify "$u" connection.interface-name wlan0 || true
done

echo "::progress:: 35 Creating uap0 virtual interface"
cat > /usr/local/sbin/pinas-uap0 <<'EOF'
#!/bin/bash
for _ in $(seq 1 20); do [ -e /sys/class/net/wlan0 ] && break; sleep 1; done
[ -e /sys/class/net/uap0 ] || iw dev wlan0 interface add uap0 type __ap
M=$(cat /sys/class/net/wlan0/address)
ip link set uap0 address "$(printf '%02x' $(( 0x${M:0:2} | 0x02 )))${M:2}"
EOF
chmod 755 /usr/local/sbin/pinas-uap0
cat > /etc/systemd/system/pinas-uap0.service <<'EOF'
[Unit]
Description=PiNAS virtual Wi-Fi AP interface (uap0)
After=sys-subsystem-net-devices-wlan0.device
Wants=sys-subsystem-net-devices-wlan0.device
Before=NetworkManager.service
[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/usr/local/sbin/pinas-uap0
[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable --now pinas-uap0.service

echo "::progress:: 60 Creating hotspot profile"
CH=$(iw dev wlan0 info | awk '/channel/{print $2; exit}'); CH=${CH:-6}
# NM 'shared' = DHCP server + NAT; when sharing is disabled, gateway/DNS are not advertised (below)
nmcli con delete pinas-ap >/dev/null 2>&1 || true
nmcli con add type wifi ifname uap0 con-name pinas-ap autoconnect yes ssid "$SSID" \
  802-11-wireless.mode ap 802-11-wireless.band bg 802-11-wireless.channel "$CH" \
  802-11-wireless.powersave 2 \
  wifi-sec.key-mgmt wpa-psk wifi-sec.proto rsn wifi-sec.pairwise ccmp wifi-sec.group ccmp \
  wifi-sec.pmf disable wifi-sec.psk "$PASS" \
  ipv4.method shared ipv4.addresses "$ADDR" ipv6.method disabled >/dev/null
if [ "$SHARE" != "true" ]; then
  mkdir -p /etc/NetworkManager/dnsmasq-shared.d
  printf 'dhcp-option=tag:uap0,option:router\ndhcp-option=tag:uap0,option:dns-server\n' \
    > /etc/NetworkManager/dnsmasq-shared.d/50-pinas-ap-no-gateway.conf
else
  rm -f /etc/NetworkManager/dnsmasq-shared.d/50-pinas-ap-no-gateway.conf
fi

echo "::progress:: 75 Installing channel-follow dispatcher"
cat > /etc/NetworkManager/dispatcher.d/90-pinas-ap-follow-channel <<'EOF'
#!/bin/bash
[ "$1" = "wlan0" ] && [ "$2" = "up" ] || exit 0
sleep 2
CH=$(iw dev wlan0 info | awk '/channel/{print $2; exit}')
[ -n "$CH" ] || exit 0
CUR=$(nmcli -g 802-11-wireless.channel con show pinas-ap)
APCH=$(iw dev uap0 info 2>/dev/null | awk '/channel/{print $2; exit}')
if [ "$CH" != "$CUR" ] || [ "$CH" != "$APCH" ]; then
  logger -t pinas-ap "moving hotspot to channel $CH"
  nmcli con modify pinas-ap 802-11-wireless.channel "$CH"
  nmcli con up pinas-ap
fi
EOF
chmod 755 /etc/NetworkManager/dispatcher.d/90-pinas-ap-follow-channel

echo "::progress:: 90 Starting hotspot"
nmcli con up pinas-ap >/dev/null
mkdir -p /var/lib/pinas/recipes
echo "{\"id\":\"wifi-access-point\",\"version\":\"${PINAS_RECIPE_VERSION:-1.0.0}\"}" > /var/lib/pinas/recipes/wifi-access-point.json
echo "::progress:: 100 Hotspot '$SSID' is up on channel $CH"
